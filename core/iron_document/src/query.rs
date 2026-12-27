//! Queries (plans/specs/reactivity.md §8): a `query` node asks a Model,
//! something slow or remote, for a value, and the picture binds to how the
//! asking stands. Tier 1 of plans/specs/model-interop.md: a job from a
//! snapshot of inputs to one result.
//!
//! The store never calls out. Each frame `Store::advance_queries` says
//! which requests are due; the host carries them out however it can and
//! answers with `Store::resolve_query`. A query:
//!
//! - asks only while something reads it (a binding on `value`, `status`,
//!   `error` or `stale`);
//! - waits until its input has been still for `debounce` seconds, so a
//!   drag asks once it rests, not on every frame (the first request is
//!   immediate);
//! - keeps its last good value while a newer request is pending or has
//!   failed, with `stale` true while the value answers older input;
//! - drops an answer to anything but its newest request.
//!
//! A **feed** (`shared-memory.md` §4) is a query whose Model goes on answering:
//! the program in `query.source`, which the host runs beside the engine. It is
//! asked once for each change of its inputs and gives any number of frames
//! (`Store::take_frame`), also while it is behind them. It is told its inputs
//! as a program is, so what is in them stays the kind it is.
//!
//! A program (a `code_model`) has the same leaves and is no query: it is a cell of
//! the graph (`programs.rs`).
//!
//! Session state under `ProducerId::QUERIES`: never saved, never undone.
//! `query.initial` (a constant or a formula) is what readers see before the
//! first answer.

pub mod live;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::expr::Leaf;
use crate::facet::{FacetKind, LeafPath};
use crate::id::NodeId;
use crate::value::Value;

/// A request the host is to carry out.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub node: NodeId,
    /// Names this request among the node's: answer with it.
    pub seq: u64,
    pub model: Arc<str>,
    /// A feed's program, else nothing.
    pub source: Arc<str>,
    pub input: Value,
}

/// What `query.model` is for a feed.
pub const FEED: &str = "feed:js";

/// A code model's action, called by a press or a stroke (`BL-5`): it changes
/// the program's state, or says which inputs to set.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub name: String,
    pub args: serde_json::Value,
}

/// The output of another program that `field` of an input is, no more and no
/// less, as the SDK writes it: `get(get(#a.query.value, 'data', …), 'x', 0)`.
pub(crate) fn link(field: &crate::expr::Expr) -> Option<(NodeId, &'static str)> {
    use crate::expr::Expr;
    let of = |e: &Expr| match e {
        Expr::Call(f, args) if f == "get" => match &args[..] {
            [Expr::Ref(l), Expr::Lit(Value::Str(k)), ..] if l.path.facet == FacetKind::Query && l.path.field == "value" && k == "data" => Some(l.node),
            _ => None,
        },
        _ => None,
    };
    match field {
        Expr::Call(f, args) if f == "get" => match &args[..] {
            [data, Expr::Lit(Value::Str(k)), or @ ..] if or.iter().all(|e| matches!(e, Expr::Lit(_))) => Some((of(data)?, crate::sym::intern(k))),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `n` is a program, written with signals and run in the host's
/// sandbox (`programs.rs`).
pub(crate) fn is_code(doc: crate::Tree<'_>, n: NodeId) -> bool {
    doc.ty_of(n).is_some_and(|t| t.name() == "code_model")
}

/// What a request asks: the model, a feed's source, and the input.
type Ask = (Arc<str>, Arc<str>, Value);

#[derive(Clone, Default)]
struct State {
    /// The model and input last seen, and when they last changed.
    seen: Option<Ask>,
    changed_at: f64,
    /// What the newest request asked.
    asked: Option<Ask>,
    pending: Option<u64>,
    value: Option<Value>,
    /// What `value` answers.
    answers: Option<Ask>,
    error: Option<String>,
    /// The request the newest answer replied to, and that answer once
    /// published (the SDK's `settled`).
    answered_seq: u64,
    published_seq: u64,
    /// The newest request, and for a feed the first that its source was asked
    /// in: a frame of an older source is dropped.
    newest: u64,
    since: Option<u64>,
    /// A feed's source, once it has said something: a frame, that it rests, or why it has none.
    told: Option<Arc<str>>,
    /// Someone asked for its answer, whoever sees it: until it has one.
    looked: bool,
    /// A feed's source.
    linked: crate::imports::Linked,
}

/// A source with what it imports (`StoreCore::with_imports`).
type Link<'a> = dyn Fn(&str, Option<&crate::imports::Linked>) -> crate::imports::Linked + 'a;

impl State {
    /// Take in what query `n` asks for now.
    fn see(&mut self, read: &dyn Fn(Leaf) -> Option<Value>, link: &Link<'_>, n: NodeId, now: f64) {
        // A failed input asks nothing: the query keeps what it has.
        let Some(input) = read(leaf(n, "input")) else { return };
        let v = read(leaf(n, "model"));
        let model = v.as_ref().and_then(Value::as_str).unwrap_or_default();
        let v = read(leaf(n, "source")).filter(|_| model == FEED);
        self.linked = link(v.as_ref().and_then(Value::as_str).unwrap_or_default(), Some(&self.linked));
        let source = &self.linked.text;
        if self.seen.as_ref().is_none_or(|s| *s.0 != *model || s.1 != *source || s.2 != input) {
            self.seen = Some((model.into(), source.clone(), input));
            self.changed_at = now;
        }
    }
}

#[derive(Clone, Default)]
pub struct Queries {
    states: crate::work::Counted<BTreeMap<NodeId, State>, { crate::work::QUERIES }>,
    seq: u64,
    /// The queries to visit at the next advance: an input changed, an
    /// answer arrived, or the document's structure changed (DS-2: a query
    /// at rest is not visited each frame).
    dirty: BTreeSet<NodeId>,
    /// The queries waiting: a request out, or one to go once the input
    /// rests. Only the latter stays dirty while awaiting its deadline.
    waiting: BTreeSet<NodeId>,
    /// What the queries last published, by leaf.
    shown: BTreeMap<Leaf, Value>,
    /// Whether a feed's frame was published at the last advance.
    pub(crate) streams: bool,
    /// Those that are feeds no more since the host was told.
    ended: Vec<NodeId>,
}

/// What the queries show now, and the leaves they no longer say.
type Published = (BTreeMap<Leaf, Value>, Vec<Leaf>);

fn leaf(node: NodeId, field: &'static str) -> Leaf {
    Leaf { node, path: LeafPath { facet: FacetKind::Query, field } }
}

/// The leaves a reader of a query binds to.
pub const OUTPUTS: [&str; 5] = ["value", "status", "error", "stale", "size"];

impl Queries {
    /// What changed to publish at `now` (seconds on the host's clock), and
    /// the requests that became due. A request in flight has no work
    /// until an input changes or its host responds.
    pub(crate) fn advance(&mut self, doc: crate::Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, link: &Link<'_>, wanted: &dyn Fn(NodeId) -> bool, early: &dyn Fn(NodeId) -> bool, now: f64, mut trace: Option<&mut crate::graph::frame_trace::FrameTrace>) -> (Published, Vec<Request>) {
        let (mut out, mut gone) = (BTreeMap::new(), Vec::new());
        let mut due = Vec::new();
        self.streams = false;
        for n in std::mem::take(&mut self.dirty) {
            if !doc.is_live(n) {
                continue;
            }
            let st = self.states.entry(n).or_default();
            st.see(read, link, n, now);
            // It is a feed no more: the host ends it, and it is asked anew if it is one again.
            if st.since.is_some() && st.seen.as_ref().is_none_or(|s| *s.0 != *FEED) {
                (st.since, st.pending, st.asked, st.told) = (None, None, None, None);
                self.ended.push(n);
            }
            let debounce = read(leaf(n, "debounce")).and_then(|v| v.as_f64()).filter(|d| d.is_finite()).unwrap_or(0.0).max(0.0);
            let looked = std::mem::take(&mut st.looked);
            let asks = st.asked != st.seen && st.seen.as_ref().is_some_and(|(m, ..)| !m.is_empty()) && (looked || wanted(n));
            // Asked too early, it would begin with the placeholder of a program that has not answered yet.
            let rested = (st.asked.is_none() || now - st.changed_at >= debounce) && !(asks && early(n));
            if asks && rested {
                let (model, source, input) = st.seen.clone().expect("it asks");
                self.seq += 1;
                let same = st.asked.as_ref().is_some_and(|a| a.0 == model && a.1 == source);
                st.since = st.since.filter(|_| same).or((*model == *FEED).then_some(self.seq));
                if !same { st.told = None; }
                (st.pending, st.newest) = (Some(self.seq), self.seq);
                st.asked = st.seen.clone();
                due.push(Request { node: n, seq: self.seq, model, source, input });
            }
            if asks && !rested {
                st.looked = looked;
                self.dirty.insert(n);
            }
            if st.pending.is_some() || asks && !rested {
                self.waiting.insert(n);
            } else {
                self.waiting.remove(&n);
            }
            let status = match (&st.pending, &st.error, &st.value) {
                (Some(_), _, _) => "pending",
                (None, Some(_), _) => "error",
                (None, None, Some(_)) => "ready",
                _ => "idle",
            };
            let mut put = |field, v: Value| {
                let l = leaf(n, field);
                if self.shown.get(&l) != Some(&v) {
                    self.shown.insert(l, v.clone());
                    out.insert(l, v);
                }
            };
            put("error", Value::Str(st.error.clone().unwrap_or_default()));
            put("status", Value::Enum(status.into()));
            put("stale", Value::Bool(st.value.is_some() && st.answers != st.seen));
            let mut unsized_ = false;
            // Before the first answer, the placeholder: readers always
            // have a value of the answer's shape.
            if let Some(v) = st.value.clone().or_else(|| read(leaf(n, "initial"))) {
                // Its size apart: a layout reads that, and not the rest.
                match v.field("size") {
                    Some(size) => put("size", size.clone()),
                    None => unsized_ = true,
                }
                put("value", v);
                self.streams |= st.since.is_some() && out.contains_key(&leaf(n, "value"));
            }
            if unsized_ && self.shown.remove(&leaf(n, "size")).is_some() {
                gone.push(leaf(n, "size"));
            }
            if st.published_seq != st.answered_seq && let Some(t) = trace.as_deref_mut() {
                t.model(doc, n, "answer", st.answered_seq, if st.error.is_some() { "error" } else if out.contains_key(&leaf(n, "value")) { "changed" } else { "equal" });
            }
            st.published_seq = st.answered_seq;
            if st.since.is_some_and(|first| st.published_seq >= first) {
                st.told = st.asked.as_ref().map(|a| a.1.clone());
            }
        }
        ((out, gone), due)
    }

    /// A replacement host has no outstanding jobs. Reissue unanswered
    /// reads with fresh sequence numbers.
    pub(crate) fn disconnect(&mut self) {
        for n in &self.waiting {
            if let Some(state) = self.states.get_mut(n)
                && state.pending.take().is_some()
            {
                state.asked = None;
                self.dirty.insert(*n);
            }
        }
    }

    /// Someone asks for `n`'s answer to its input as it is, if it is not the one it has or waits for;
    /// `woken`, its input is another than was last seen.
    pub(crate) fn look(&mut self, n: NodeId, woken: bool) {
        let st = self.states.entry(n).or_default();
        if !st.looked && (woken || st.asked.is_none() || st.asked != st.seen) {
            st.looked = true;
            self.touch([n]);
        }
    }

    pub(crate) fn sources(&self) -> impl Iterator<Item = (NodeId, &crate::imports::Linked)> {
        self.states.iter().map(|(n, s)| (*n, &s.linked))
    }

    pub(crate) fn linked(&self, n: NodeId) -> Option<&crate::imports::Linked> { self.states.get(&n).map(|s| &s.linked) }

    /// Whether an answer to what it was last asked is still to come.
    pub(crate) fn owed(&self, n: NodeId) -> bool {
        self.states.get(&n).is_some_and(|s| s.pending.is_some())
    }

    pub(crate) fn busy(&self, n: NodeId) -> bool {
        self.dirty.contains(&n) || self.waiting.contains(&n)
    }

    /// Whether feed `n` has said something, in what was published, from `source`.
    pub(crate) fn told(&self, n: NodeId, source: &str) -> bool {
        self.states.get(&n).is_some_and(|s| s.told.as_deref() == Some(source))
    }

    /// Visit `nodes` at the next advance.
    pub fn touch(&mut self, nodes: impl IntoIterator<Item = NodeId>) {
        self.dirty.extend(nodes);
    }

    /// The queries the next advance visits.
    pub fn to_visit(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.dirty.iter().copied()
    }

    /// The leaves a query, or a program, is looked at again when they change.
    pub fn input_leaves(n: NodeId) -> [Leaf; 5] {
        ["model", "source", "input", "debounce", "initial"].map(|f| leaf(n, f))
    }

    /// Forget one deleted query node in O(1), returning any leaves it
    /// published so the caller withdraws them (`EN-8b`, replacing O(all) `prune`).
    pub fn forget(&mut self, n: NodeId) -> Vec<Leaf> {
        if self.states.remove(&n).is_some_and(|s| s.since.is_some()) {
            self.ended.push(n);
        }
        self.waiting.remove(&n);
        self.dirty.remove(&n);
        OUTPUTS.map(|f| leaf(n, f)).into_iter().filter(|l| self.shown.remove(l).is_some()).collect()
    }

    /// Those that are feeds no more since this was last asked.
    pub(crate) fn take_ended(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.ended)
    }

    /// The host's answer to request `seq` of `node`: a value, or that the one
    /// it has stays. False when it was not the node's newest request, and so
    /// is dropped. A feed answers as often as it likes, also to older ones.
    pub fn resolve(&mut self, node: NodeId, seq: u64, result: Result<Option<Value>, String>) -> bool {
        let Some(st) = self.states.get_mut(&node).filter(|s| s.pending == Some(seq) || s.since.is_some_and(|first| (first..=s.newest).contains(&seq))) else { return false };
        self.dirty.insert(node);
        let newest = seq == st.newest;
        st.answered_seq = st.answered_seq.max(seq);
        if newest { st.pending = None; }
        match result {
            Ok(v) => {
                st.value = v.or(st.value.take());
                st.error = None;
                if newest { st.answers = st.asked.clone(); }
            }
            Err(e) => {
                st.error = Some(e);
                // The last frame of a feed that stands still.
                if st.since.is_some() { st.answers = None; }
            }
        }
        true
    }

    /// The newest request made, and the newest request query `n` has
    /// published an answer to (`None` before it was ever visited). A code
    /// model fed by a clock is never at rest, but has caught up with a commit
    /// once it publishes an answer to a request made after it.
    pub fn seq(&self) -> u64 {
        self.seq
    }
    /// The next of those numbers, which the batches for programs share.
    pub(crate) fn number(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }
    /// Number requests after `floor`: a store replacing another continues
    /// its sequence, so an answer to the old store's request never matches one
    /// of this store's.
    pub fn continue_after(&mut self, floor: u64) {
        self.seq = self.seq.max(floor);
    }
    pub fn published(&self, n: NodeId) -> Option<u64> {
        self.states.get(&n).map(|s| s.published_seq)
    }

    /// Debounced work still needs time, an in-flight request can wake the host on completion.
    pub(crate) fn tick_due(&self) -> bool {
        !self.dirty.is_empty()
    }

    /// Whether any request is unanswered: the host keeps frames coming.
    pub fn pending(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.waiting.iter().copied()
    }
}

/// Size reported by a kernel (`{ size: { w, h } }`, bitter-lesson `BL-17`).
pub(crate) fn size_of(v: &Value) -> Option<[f64; 2]> {
    width_height(v.field("size")?)
}
/// Such a size, when both are numbers above nothing.
pub fn width_height(s: &Value) -> Option<[f64; 2]> {
    let w = s.field("w")?.as_f64().filter(|x| x.is_finite() && *x > 0.0)?;
    let h = s.field("h")?.as_f64().filter(|x| x.is_finite() && *x > 0.0)?;
    Some([w, h])
}

/// A value as plain JSON, for a Model that knows nothing of Iron: a
/// number (a quantity in SI units), text, a bool, an array (a series or a
/// list), an object (a record). Anything else is null.
pub fn to_plain(v: &Value) -> serde_json::Value {
    use serde_json::Value as J;
    let num = |x: f64| serde_json::Number::from_f64(x).map_or(J::Null, J::Number);
    match v {
        Value::Number(x) => num(*x),
        Value::Quantity { si, .. } => num(*si),
        Value::Bool(b) => J::Bool(*b),
        Value::Str(s) | Value::Enum(s) => J::String(s.clone()),
        Value::Ref(id) => J::String(id.to_string()),
        Value::Asset(a) => a.hash().map_or(J::Null, |h| J::String(h.to_owned())),
        Value::Color(c) => J::Array(c.iter().map(|x| num(*x as f64)).collect()),
        Value::Vec2(a) => J::Array(a.iter().map(|x| num(*x)).collect()),
        Value::Vec3(a) => J::Array(a.iter().map(|x| num(*x)).collect()),
        Value::Series { data, .. } => J::Array(data.iter().map(|x| num(*x)).collect()),
        Value::Array(a) => J::Array(a.numbers().iter().map(|x| num(*x)).collect()),
        Value::List(items) => J::Array(items.iter().map(to_plain).collect()),
        Value::Record { shape, vals } => J::Object(shape.keys().iter().zip(vals.iter()).map(|(k, v)| ((*k).to_owned(), to_plain(v))).collect()),
        Value::Geometry(_) | Value::Fn(_) | Value::Away(_) => J::Null,
    }
}

/// A Model's plain JSON as a value: an array of numbers is a series, any
/// other array a list, an object a record, null not a number.
pub fn from_plain(j: &serde_json::Value) -> Value {
    use serde_json::Value as J;
    match j {
        J::Null => Value::Number(f64::NAN),
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
        J::String(s) => Value::Str(s.clone()),
        // JSON has no NaN: a null among numbers is one (a gap in a path's points).
        J::Array(items) if items.iter().any(|i| i.is_number()) && items.iter().all(|i| i.is_number() || i.is_null()) => {
            Value::series(items.iter().map(|i| i.as_f64().unwrap_or(f64::NAN)).collect::<Vec<f64>>(), crate::units::Dim::NONE)
        }
        J::Array(items) => Value::list(items.iter().map(from_plain).collect::<Vec<_>>()),
        J::Object(fields) => Value::record("record", fields.iter().map(|(k, v)| (k.as_str(), from_plain(v)))),
    }
}
