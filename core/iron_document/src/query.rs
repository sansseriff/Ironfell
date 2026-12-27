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
//! A program (`code:js`) is asked when it is **ready**: nothing it reads
//! through Rust is still to be answered in this frame (`hold`). So it never
//! runs on a mix of new and old, and a chain of them settles in one frame.
//!
//! Session state under `ProducerId::QUERIES`: never saved, never undone.
//! `query.initial` (a constant or a formula) is what readers see before the
//! first answer.

pub mod live;

use crate::Tree;
use std::collections::BTreeMap;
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
    /// A code model's program (`code:js`): the host runs it on `input`.
    /// Empty for a Model named by a URL.
    pub source: Arc<str>,
    pub input: Value,
    /// A call to one of the model's actions (bitter-lesson `BL-5`), run
    /// before what it changes is drawn.
    pub action: Option<Action>,
}

/// A code model's action, called by a press or a stroke (`BL-5`): the host
/// runs `actions[name](args, inputs, state)`, then the model, and answers
/// with what it draws now and the inputs the action set (`writes`).
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub name: String,
    pub args: serde_json::Value,
    /// A stroke's move: what it sets is not written (its end is).
    pub preview: bool,
}

/// `field` of a code model's input is `node`'s data, at `path` inside it: the
/// host reads it there, so it never crosses.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub field: String,
    pub node: NodeId,
    pub path: Vec<String>,
    /// What stands for it where that program has no such output, as the
    /// formula says.
    pub or: Option<Value>,
}

/// The links in a code model's input formula, as the SDK writes it:
/// `record(k: get(#a.query.value, 'data', …), j: get(get(#a.query.value, 'data', …), 'x', …))`.
pub fn links(input: &crate::expr::Expr) -> Vec<Link> {
    use crate::expr::Expr;
    let data_of = |e: &Expr| match e {
        Expr::Call(f, args) if f == "get" && args.len() >= 2 => match (&args[0], &args[1]) {
            (Expr::Ref(l), Expr::Lit(Value::Str(k))) if l.path.facet == FacetKind::Query && l.path.field == "value" && k == "data" => Some(l.node),
            _ => None,
        },
        _ => None,
    };
    let Expr::Call(f, args) = input else { return Vec::new() };
    if f != "record" || args.len() % 2 != 0 {
        return Vec::new();
    }
    args.chunks(2)
        .filter_map(|p| {
            let Expr::Lit(Value::Str(field)) = &p[0] else { return None };
            if let Some(node) = data_of(&p[1]) {
                return Some(Link { field: field.clone(), node, path: Vec::new(), or: None });
            }
            match &p[1] {
                Expr::Call(g, a) if g == "get" && a.len() >= 2 => match (data_of(&a[0]), &a[1]) {
                    (Some(node), Expr::Lit(Value::Str(k))) => {
                        let or = match a.get(2) {
                            None => None,
                            Some(Expr::Lit(v)) => Some(v.clone()),
                            // One that is worked out is Rust's to follow.
                            Some(_) => return None,
                        };
                        Some(Link { field: field.clone(), node, path: vec![k.clone()], or })
                    }
                    _ => None,
                },
                _ => None,
            }
        })
        .collect()
}

/// What a request asks: the model, its source, its input, and what of that
/// it follows in the worker, which can be another though the value is not.
type Ask = (Arc<str>, Arc<str>, Value, Arc<[Link]>);

/// A code model: a program written with signals, in the host's sandbox. It
/// stays set up, is told only what changed, and answers with what that changed
/// (`live`). It is always wanted on a page that is shown, since its scene is
/// drawn whether or not a binding reads its value.
pub const CODE: &str = "code:js";
pub fn is_code(model: &str) -> bool {
    model == CODE
}

/// What a code model is told.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub node: NodeId,
    pub seq: u64,
    /// Its program, when it is to be set up: `input` is then all of it.
    pub source: Option<Arc<str>>,
    /// The fields that changed, without those `links` name.
    pub input: Value,
    /// The fields it follows in another live model.
    pub links: Vec<Link>,
    pub data: Data,
    pub action: Option<Action>,
    /// The seconds since it was last given time, when its clock runs.
    pub dt: Option<f64>,
}

/// Whether a live model sends its outputs, which cost what they hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    /// Something here reads them.
    Always,
    Never,
    /// Nothing moves: whoever looks sees them as they are.
    Once,
}

/// How long nothing has moved when outputs nobody follows are asked for.
const QUIET: f64 = 0.1;

/// A frame, in seconds.
const FRAME: f64 = 1. / 60.;

#[derive(Clone, Default)]
pub(crate) struct Live {
    /// The program, inputs and links the worker has. `None`: it holds nothing.
    told: Option<(Arc<str>, Value, Vec<Link>)>,
    /// Whether it sends its outputs, or they may have changed unsent, or
    /// someone asked to see them once.
    data: bool,
    unsent: bool,
    look: bool,
    /// When it was last given time, while its clock runs.
    ticked: Option<f64>,
    /// The ask that set it up, until its first picture comes: until then it
    /// can only fail, and what comes from before is an earlier setup's.
    setting: Option<u64>,
    /// It was held back while what it follows ran, so it is to run.
    owed: bool,
    pub(crate) picture: live::Picture,
}

impl Live {
    /// The time to give it at `now`, once a frame, if its clock runs.
    fn tick(&mut self, runs: bool, now: f64) -> Option<f64> {
        if !runs {
            self.ticked = None;
            return None;
        }
        let last = self.ticked.replace(now);
        // The first step is a frame's.
        last.map_or(Some(FRAME), |t| Some(now - t).filter(|dt| *dt > 0.))
    }
}

#[derive(Clone, Default)]
pub(crate) struct State {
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
    /// Why its last action came to nothing, until another is called or an
    /// input changes: its picture is good all the same.
    refused: Option<String>,
    /// The frame (`advance` call) the input last changed in, and whether its
    /// answer is still to be published (bitter-lesson BL-11's latency count).
    changed_frame: u64,
    lag_open: bool,
    /// Kernel-reported size (`BL-17`): epoch of the last external change and
    /// how many layout-changing size updates landed in it (capped at 2).
    size_epoch: u64,
    size_passes: u8,
    /// The request the newest answer replied to, and that answer once
    /// published (the SDK's `settled`).
    answered_seq: u64,
    published_seq: u64,
    /// The frame of the newest request.
    asked_frame: u64,
    /// It did not answer in the frame it was last asked in: nothing waits
    /// for it until it does again.
    behind: bool,
    pub(crate) live: Option<Box<Live>>,
}

impl State {
    /// Take in what query `n` asks for now, and say of which model.
    fn see(&mut self, doc: Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, n: NodeId, now: f64, frame: u64) -> Arc<str> {
        // The same text as before is the same one, not another copy.
        let text = |f: &'static str, was: Option<&Arc<str>>| {
            let v = read(leaf(n, f));
            let now = v.as_ref().and_then(Value::as_str).unwrap_or_default();
            was.filter(|was| ***was == *now).cloned().unwrap_or_else(|| now.into())
        };
        let model = text("model", self.seen.as_ref().map(|s| &s.0));
        // A failed input asks nothing: the query keeps what it has.
        let Some(input) = read(leaf(n, "input")) else { return model };
        let source = text("source", self.seen.as_ref().map(|s| &s.1));
        let was = self.seen.as_ref().map(|s| s.3.clone()).unwrap_or_default();
        let links = if is_code(&model) { doc.leaf(n, leaf(n, "input").path).and_then(|s| s.expr()).map(links).unwrap_or_default() } else { Vec::new() };
        let links = if *links == *was { was } else { links.into() };
        let seen = Some((model.clone(), source, input, links));
        if self.seen != seen {
            self.seen = seen;
            self.changed_at = now;
            self.changed_frame = frame;
            self.lag_open = is_code(&model);
            self.refused = None;
        }
        model
    }

    /// Keep an answer's value. A size it reports settles (`BL-17`).
    fn keep(&mut self, mut v: Value, epoch: u64) {
        if self.size_epoch != epoch {
            self.size_epoch = epoch;
            self.size_passes = 0;
        }
        if let Some(next) = size_of(&v) {
            match self.value.as_ref().and_then(size_of) {
                Some(prev) if ((next[0] - prev[0]).abs() <= 2.0 && (next[1] - prev[1]).abs() <= 2.0) || self.size_passes >= 2 => {
                    v = with_size(v, prev);
                }
                _ => self.size_passes += 1,
            }
        }
        self.value = Some(v);
        self.error = None;
    }
}

#[derive(Clone, Default)]
pub struct Queries {
    pub(crate) states: crate::work::Counted<BTreeMap<NodeId, State>, { crate::work::QUERIES }>,
    /// Where the shapes of live models stand (`drawn.rs`).
    pub(crate) places: crate::drawn::Places,
    seq: u64,
    /// The actions called and not answered yet, by sequence number.
    acting: BTreeMap<u64, Called>,
    /// The queries to visit at the next advance: an input changed, an
    /// answer arrived, or the document's structure changed (DS-2: a query
    /// at rest is not visited each frame).
    dirty: std::collections::BTreeSet<NodeId>,
    /// The queries waiting: a request out, or one to go once the input
    /// rests. Only the latter stays dirty while awaiting its deadline.
    waiting: std::collections::BTreeSet<NodeId>,
    /// Permission for one dispatch. Subscriptions renew it on the next read.
    requested: std::collections::BTreeSet<NodeId>,
    /// What the queries last published, by leaf.
    shown: BTreeMap<Leaf, Value>,
    /// Frames so far: `advance` calls with a new `now` (the host may ask
    /// more than once a frame, at one time).
    frame: u64,
    last_now: Option<f64>,
    /// For each code model whose answer was published: frames from the one
    /// its input changed in to the one its answer was published in (0: the
    /// same frame). The newest 256, until taken.
    lags: std::collections::VecDeque<(NodeId, u64)>,
    /// Requests made by a second pass in a frame (`Store::ask_queries`),
    /// until taken: evidence that a late input was asked in its own frame.
    late: u64,
    /// Bumped on every authored or gesture change, resetting per-query
    /// size-change budgets (`BL-17`: at most 2 layout passes per change).
    epoch: u64,
    /// The live models the worker holds, those it is to let go, and when one
    /// was last told anything if its outputs may since have changed unsent.
    held: std::collections::BTreeSet<NodeId>,
    /// Those of them whose clock runs.
    running: std::collections::BTreeSet<NodeId>,
    /// By program: those that follow it in the worker.
    followers: crate::tables::NodeMap<std::collections::BTreeSet<NodeId>>,
    /// Those told something, or given time, since the last `stir`.
    ran: Vec<NodeId>,
    rest: Vec<NodeId>,
    unsent: Option<f64>,
    /// Those the worker is not to run yet, whatever they follow there.
    back: std::collections::BTreeSet<NodeId>,
    /// Whether one that would have been asked was kept back.
    waits: bool,
    /// The frame running clocks were last given their time in.
    ticked_frame: u64,
    /// How often in this frame programs were asked though each reads another
    /// of them, and one that still was after `LOOPS`.
    loops: u32,
    pub(crate) unsettled: Option<NodeId>,
}

/// What the queries show now, and the leaves they no longer say.
type Published = (BTreeMap<Leaf, Value>, Vec<Leaf>);

/// An action as it was called: of which program, with what input, and where
/// each field of that came from.
#[derive(Clone)]
pub(crate) struct Called {
    node: NodeId,
    source: Arc<str>,
    input: Value,
    binding: Option<crate::Expr>,
}
impl Called {
    /// Whether what it sets of `field` is still its to set: the field comes
    /// from where it did, and holds what it did.
    pub(crate) fn holds(&self, field: &str, input: &Value, binding: Option<&crate::Expr>) -> bool {
        let from = |e: Option<&crate::Expr>| match e {
            Some(crate::Expr::Call(_, args)) => args.chunks(2).find(|p| matches!(&p[0], crate::Expr::Lit(Value::Str(k)) if k == field)).and_then(|p| p.get(1)).cloned(),
            _ => None,
        };
        input.field(field) == self.input.field(field) && from(self.binding.as_ref()) == from(binding)
    }
    /// The program it was called of is the one there now.
    pub(crate) fn is_of(&self, source: Option<&str>) -> bool {
        source == Some(&*self.source)
    }
}

/// How often in a frame programs that read each other go round.
const LOOPS: u32 = 8;

/// A query that is visited, and whether it asks.
struct Look {
    node: NodeId,
    code: bool,
    explicit: bool,
    wanted: bool,
    asks: bool,
}

fn leaf(node: NodeId, field: &'static str) -> Leaf {
    Leaf { node, path: LeafPath { facet: FacetKind::Query, field } }
}

/// The leaves a reader of a query binds to.
pub const OUTPUTS: [&str; 5] = ["value", "status", "error", "stale", "size"];

impl Queries {
    /// What changed to publish at `now` (seconds on the host's clock), and
    /// the requests that became due. A request in flight has no work
    /// until an input changes or its host responds.
    pub(crate) fn advance(&mut self, doc: Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, wanted: &dyn Fn(NodeId, bool) -> bool, after: &dyn Fn(&std::collections::BTreeSet<NodeId>) -> std::collections::BTreeSet<NodeId>, now: f64, mut trace: Option<&mut crate::graph::frame_trace::FrameTrace>) -> (Published, Vec<Request>) {
        if self.last_now != Some(now) {
            self.last_now = Some(now);
            self.frame += 1;
            if std::mem::take(&mut self.loops) <= LOOPS {
                self.unsettled = None;
            }
        }
        let visit = std::mem::take(&mut self.dirty);
        let (mut out, mut gone) = (BTreeMap::new(), Vec::new());
        let mut due = Vec::new();
        let mut looks = Vec::with_capacity(visit.len());
        for n in visit {
            if !doc.is_live(n) {
                continue;
            }
            let st = self.states.entry(n).or_default();
            let model = st.see(doc, read, n, now, self.frame);
            let explicit = self.requested.remove(&n);
            let wanted = explicit || wanted(n, is_code(&model));
            if explicit && let Some(live) = &mut st.live {
                live.look = true;
            }
            let debounce = read(leaf(n, "debounce")).and_then(|v| v.as_f64()).filter(|d| d.is_finite()).unwrap_or(0.0).max(0.0);
            // A one-shot read cannot wait indefinitely for a moving
            // input to rest, or keep requesting after its reader leaves.
            let rested = explicit || st.asked.is_none() || now - st.changed_at >= debounce;
            let asks = st.asked != st.seen && rested && wanted && st.seen.as_ref().is_some_and(|(m, ..)| !m.is_empty());
            looks.push(Look { node: n, code: is_code(&model), explicit, wanted, asks });
        }
        self.hold(&mut looks, wanted, after);
        for Look { node: n, code, explicit, wanted, asks } in looks {
            let st = self.states.get_mut(&n).expect("looked at");
            if asks {
                let (model, source, input, _) = st.seen.clone().expect("it asks");
                self.seq += 1;
                st.behind |= st.pending.is_some() && st.asked_frame != self.frame;
                st.pending = Some(self.seq);
                st.asked_frame = self.frame;
                st.asked = st.seen.clone();
                due.push(Request { node: n, seq: self.seq, model, source, input, action: None });
            }
            if !wanted && st.pending.is_none() && self.let_go(n) {
                // Its picture stands until an input moves. Outputs it never
                // sent are worked out when it is next wanted.
                let st = self.states.get_mut(&n).expect("looked at");
                let live = st.live.as_mut().expect("held");
                if std::mem::take(&mut live.unsent) {
                    st.asked = None;
                }
                self.rest.push(n);
            }
            let st = self.states.get_mut(&n).expect("looked at");
            let debouncing = st.asked != st.seen && st.seen.as_ref().is_some_and(|(m, ..)| !m.is_empty()) && wanted;
            if debouncing { self.dirty.insert(n); }
            // Someone waits to see its outputs: `tell_data` asks for them.
            let looked = explicit && st.live.as_ref().is_some_and(|l| l.look && l.unsent);
            if st.pending.is_some() || debouncing || looked {
                self.waiting.insert(n);
            } else {
                self.waiting.remove(&n);
            }
            let error = st.error.as_ref().or(st.refused.as_ref());
            let status = match (&st.pending, error, &st.value) {
                _ if looked => "pending",
                (Some(_), _, _) => "pending",
                (None, Some(_), _) => "error",
                (None, None, Some(_)) => "ready",
                _ => "idle",
            };
            let mut put = |l: Leaf, v: Value| {
                if self.shown.get(&l) != Some(&v) {
                    self.shown.insert(l, v.clone());
                    out.insert(l, v);
                }
            };
            put(leaf(n, "error"), Value::Str(error.cloned().unwrap_or_default()));
            if code && st.pending.is_some() && st.asked_frame == self.frame && !explicit {
                // Its answer is waited for: say it is late only once it is,
                // or to whoever asked, who hears when that changes.
                self.dirty.insert(n);
            } else {
                put(leaf(n, "status"), Value::Enum(status.into()));
                put(leaf(n, "stale"), Value::Bool(st.value.is_some() && st.answers != st.seen));
            }
            let mut unsized_ = false;
            // Before the first answer, the placeholder: readers always
            // have a value of the answer's shape.
            if let Some(v) = st.value.clone().or_else(|| read(leaf(n, "initial"))) {
                // Its size apart: a layout reads that, and not the rest.
                match v.field("size") {
                    Some(size) => put(leaf(n, "size"), size.clone()),
                    None => unsized_ = true,
                }
                put(leaf(n, "value"), v);
            }
            if unsized_ && self.shown.remove(&leaf(n, "size")).is_some() {
                gone.push(leaf(n, "size"));
            }
            if st.published_seq != st.answered_seq && let Some(t) = trace.as_deref_mut() {
                let outcome = if st.error.is_some() { "error" } else if out.contains_key(&leaf(n, "value")) || st.live.as_ref().is_some_and(|l| l.picture.has_said()) { "changed" } else { "equal" };
                t.model(doc, n, "answer", st.answered_seq, outcome);
            }
            st.published_seq = st.answered_seq;
            if st.lag_open && st.pending.is_none() && st.value.is_some() && st.answers == st.seen {
                st.lag_open = false;
                if self.lags.len() == 256 {
                    self.lags.pop_front();
                }
                self.lags.push_back((n, self.frame - st.changed_frame));
            }
        }
        ((out, gone), due)
    }

    /// Of the programs that would be asked, keep back those that read, through
    /// Rust, what another has still to answer in this frame, and bring those
    /// that waited and now need not. What only follows another in the worker
    /// is run there after it, unless it is kept back too.
    fn hold(&mut self, looks: &mut Vec<Look>, wanted: &dyn Fn(NodeId, bool) -> bool, after: &dyn Fn(&std::collections::BTreeSet<NodeId>) -> std::collections::BTreeSet<NodeId>) {
        let asking = |l: &Look| l.code && l.asks;
        self.waits = false;
        if self.back.is_empty() && !looks.iter().any(asking) {
            return;
        }
        let state = |n: &NodeId| self.states.get(n).filter(|s| !s.behind && (s.pending.is_none() || s.asked_frame == self.frame));
        // Still to answer, or its answer is only now to be shown.
        let now = |n: &NodeId| state(n).is_some_and(|s| s.pending.is_some() && s.asked.as_ref().is_some_and(|a| is_code(&a.0)));
        let shows = |l: &&Look| l.code && state(&l.node).is_some_and(|s| s.published_seq != s.answered_seq);
        let ticks = |n: &NodeId| self.ticked_frame != self.frame && state(n).is_some_and(|s| s.pending.is_none());
        let out: Vec<_> = self.waiting.iter().filter(|n| now(n)).chain(self.running.iter().filter(|n| ticks(n))).copied().chain(looks.iter().filter(shows).map(|l| l.node)).collect();
        let coming = looks.iter().filter(|l| asking(l)).map(|l| l.node).filter(|n| state(n).is_some()).chain(out.iter().copied()).collect();
        let mut later = after(&coming);
        // Each reads another of them: all go on, so many times in a frame.
        if out.is_empty() && !coming.is_empty() && coming.is_subset(&later) {
            self.loops += 1;
            if self.loops <= LOOPS {
                later.clear();
            } else {
                self.unsettled = coming.first().copied();
            }
        }
        for l in looks.iter_mut().filter(|l| l.code && later.contains(&l.node)) {
            self.waits |= std::mem::take(&mut l.asks);
        }
        let kept = later.into_iter().filter(|n| self.held.contains(n) && (self.running.contains(n) || state(n).and_then(|s| s.live.as_ref()).is_some_and(|l| l.told.as_ref().is_some_and(|t| !t.2.is_empty())))).collect();
        for node in std::mem::replace(&mut self.back, kept) {
            if self.back.contains(&node) || !wanted(node, true) {
                continue;
            }
            let Some(live) = self.states.get_mut(&node).and_then(|s| s.live.as_mut()) else { continue };
            live.owed = true;
            match looks.iter_mut().find(|l| l.node == node) {
                Some(l) => l.asks = true,
                None => looks.push(Look { node, code: true, explicit: false, wanted: true, asks: true }),
            }
        }
    }

    /// Whether any program was kept back at the last visit.
    pub(crate) fn waits(&self) -> bool {
        self.waits || !self.back.is_empty()
    }

    /// Those the worker is not to run yet.
    pub(crate) fn back(&self) -> Vec<NodeId> {
        self.back.iter().copied().collect()
    }

    /// Call one of code model `n`'s actions on the input it has now (`BL-5`).
    /// `None` when it has asked nothing yet.
    /// `binding` is its input's formula, which says where each field comes from.
    pub(crate) fn act(&mut self, doc: Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, n: NodeId, action: Action, binding: Option<crate::Expr>) -> Option<Request> {
        let st = self.states.get_mut(&n)?;
        // It may have been edited since the last frame.
        st.see(doc, read, n, self.last_now.unwrap_or_default(), self.frame);
        let (model, source, input, _) = st.seen.clone().filter(|s| is_code(&s.0))?;
        self.seq += 1;
        st.pending = Some(self.seq);
        st.asked_frame = self.frame;
        st.asked = st.seen.clone();
        self.dirty.insert(n); // publish the new pending status once
        self.waiting.insert(n);
        st.refused = None;
        // A stroke's move sets nothing.
        if !action.preview {
            self.acting.insert(self.seq, Called { node: n, source: source.clone(), input: input.clone(), binding });
        }
        Some(Request { node: n, seq: self.seq, model, source, input, action: Some(action) })
    }

    /// What request `r` of a live model tells the worker, whose links are
    /// `links`: nothing, if it knows all of it.
    pub(crate) fn tell(&mut self, r: Request, links: Vec<Link>, data: bool, now: f64) -> Option<Told> {
        let st = self.states.get_mut(&r.node)?;
        let live = st.live.get_or_insert_default();
        let linked = |k: &str| links.iter().any(|l| l.field == k);
        let none = Value::record("record", [] as [(&str, Value); 0]);
        let (now_shape, now_vals) = match &r.input {
            Value::Record { shape, vals } => (shape, vals),
            _ => return self.tell(Request { input: none, ..r }, links, data, now),
        };
        let was = match &live.told {
            Some((source, Value::Record { shape, vals }, was)) if *source == r.source && *was == links && shape == now_shape => Some(vals),
            _ => None,
        };
        let input: Vec<_> = now_shape.keys().iter().zip(now_vals.iter()).enumerate().filter(|(i, (k, v))| !linked(k) && was.is_none_or(|w| w[*i] != **v)).map(|(_, (k, v))| (*k, v.clone())).collect();
        let fresh = was.is_none();
        let dt = live.tick(self.running.contains(&r.node), now).filter(|_| !fresh);
        let owed = std::mem::take(&mut live.owed);
        if !fresh && input.is_empty() && r.action.is_none() && data == live.data && dt.is_none() && !owed {
            live.told = Some((r.source, r.input, links));
            st.answers = st.asked.clone();
            st.pending = st.pending.filter(|p| *p != r.seq);
            self.dirty.insert(r.node);
            return None;
        }
        let look = std::mem::take(&mut live.look);
        let ask = Told { node: r.node, seq: r.seq, source: fresh.then(|| r.source.clone()), input: Value::record("record", input), links: links.clone(), data: if data { Data::Always } else if look { Data::Once } else { Data::Never }, action: r.action, dt };
        let source = r.source.clone();
        let was_links = live.told.replace((r.source, r.input, links.clone())).map(|t| t.2);
        live.data = data;
        if fresh {
            live.setting = Some(r.seq);
        }
        // What was called of another program in its place is not run.
        let lost: Vec<u64> = self.acting.iter().filter(|(_, a)| fresh && a.node == r.node && a.source != source).map(|a| *a.0).collect();
        self.held.insert(r.node);
        live.unsent = !data && !look;
        if !lost.is_empty() {
            lost.iter().for_each(|seq| drop(self.acting.remove(seq)));
            self.refuse(r.node, "the program was changed before its action ran".into());
        }
        self.ran.push(r.node);
        let was = was_links.unwrap_or_default();
        if was != links {
            self.follow(r.node, &was, &links);
        }
        Some(ask)
    }

    /// What the worker is told of `n` it follows from now on: `None` when it
    /// holds nothing of it.
    fn follow(&mut self, n: NodeId, was: &[Link], now: &[Link]) {
        for l in was {
            if let Some(all) = self.followers.get_mut(&l.node) {
                all.remove(&n);
                if all.is_empty() {
                    self.followers.remove(&l.node);
                }
            }
        }
        for l in now {
            self.followers.entry(l.node).or_default().insert(n);
        }
    }

    /// The worker holds nothing of `n` any more.
    fn let_go(&mut self, n: NodeId) -> bool {
        let was = self.states.get_mut(&n).and_then(|s| s.live.as_mut()).and_then(|l| l.told.take());
        if let Some((_, _, links)) = was {
            self.follow(n, &links, &[]);
        }
        self.running.remove(&n);
        self.held.remove(&n)
    }

    /// What follows the programs that ran, one through another, may have
    /// changed too: each is looked at once, however many it follows.
    pub(crate) fn stir(&mut self, now: f64) {
        let mut moved = std::mem::take(&mut self.ran);
        if moved.is_empty() {
            return;
        }
        let mut seen: crate::tables::NodeSet = moved.iter().copied().collect();
        while let Some(up) = moved.pop() {
            for &n in self.followers.get(&up).into_iter().flatten() {
                if seen.insert(n) {
                    let live = self.states.get_mut(&n).and_then(|s| s.live.as_mut()).expect("held");
                    live.unsent = !live.data;
                    moved.push(n);
                }
            }
        }
        self.unsent = Some(now);
    }

    /// The held live models whose clock runs.
    pub(crate) fn ticking(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.running.iter().copied()
    }

    /// Ask held live models for their outputs: those `wants` says are read
    /// now and were not, and once nothing moves the others too. And give
    /// those whose clock runs their time, unless they are still at the last:
    /// one that is slow gets one longer step, not many.
    pub(crate) fn tell_data(&mut self, wants: &dyn Fn(NodeId) -> bool, now: f64) -> Vec<Told> {
        let quiet = self.unsent.is_some_and(|t| now - t >= QUIET);
        let mut out = Vec::new();
        let mut ran = Vec::new();
        self.ticked_frame = self.frame;
        for &n in self.held.difference(&self.back) {
            let st = self.states.get_mut(&n).expect("held");
            let live = st.live.as_mut().expect("held");
            let want = wants(n);
            let data = match (want, live.data) {
                (true, false) => Data::Always,
                (false, true) => Data::Never,
                (false, false) if live.unsent && (quiet || live.look) => Data::Once,
                (true, true) => Data::Always,
                (false, false) => Data::Never,
            };
            let dt = if st.pending.is_none() { live.tick(self.running.contains(&n), now) } else { None };
            if dt.is_none() && want == live.data && data != Data::Once {
                continue;
            }
            live.data = want;
            live.look = false;
            live.unsent = data == Data::Never;
            if dt.is_some() {
                ran.push(n);
            }
            self.seq += 1;
            if st.pending.is_none() {
                st.asked_frame = self.frame;
            }
            st.pending = Some(self.seq);
            self.waiting.insert(n);
            self.dirty.insert(n);
            out.push(Told { node: n, seq: self.seq, source: None, input: Value::record("record", [] as [(&str, Value); 0]), links: Vec::new(), data, action: None, dt });
        }
        if quiet {
            self.unsent = None;
        }
        self.ran.extend(ran);
        self.stir(now);
        out
    }

    pub(crate) fn picture_mut(&mut self, n: NodeId) -> Option<&mut live::Picture> {
        self.states.get_mut(&n).and_then(|s| s.live.as_mut()).map(|l| &mut l.picture)
    }

    pub(crate) fn take_rest(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.rest)
    }

    /// A live model's part of an answer. It is kept whatever it answers: the
    /// next builds on it. Whether anything was held for it.
    pub(crate) fn answer(&mut self, node: NodeId, mut a: live::Answer) -> bool {
        let Some(st) = self.states.get_mut(&node) else { return false };
        let Some(live) = st.live.as_mut().filter(|l| l.told.is_some()) else { return false };
        if let Some(s) = live.setting {
            // Nobody asked for one that is 0: what it follows moved.
            if a.seq != 0 && a.seq < s || !a.fresh && a.failed.is_none() {
                return false;
            }
        }
        if a.fresh {
            live.setting = None;
        }
        if a.runs {
            self.running.insert(node);
        } else {
            self.running.remove(&node);
        }
        let mut lost = false;
        let failed = match a.failed.take() {
            Some(why) => Err(why),
            None => live.picture.apply(&mut a, node),
        };
        match failed {
            Ok(()) => {
                let (v, wrong) = (live.picture.value().cloned().expect("applied"), live.picture.wrong().cloned());
                if live.picture.has_said() {
                    self.places.said(node);
                }
                st.keep(v, self.epoch);
                st.error = wrong;
            }
            Err(why) => {
                if a.fresh {
                    // What it was told since is lost with it: asked anew, whole.
                    if st.pending.is_some_and(|p| p > a.seq) {
                        st.pending = None;
                        st.asked = None;
                    }
                }
                st.error = Some(why);
                lost = a.fresh;
            }
        }
        if st.pending == Some(a.seq) {
            st.pending = None;
            st.behind = st.asked_frame != self.frame;
            st.answered_seq = a.seq;
            if st.error.is_none() {
                st.answers = st.asked.clone();
            }
        }
        if lost {
            self.let_go(node);
        }
        self.dirty.insert(node);
        true
    }

    /// Live model `n`'s outputs, as it last sent them.
    pub(crate) fn data(&self, n: NodeId) -> Option<Value> {
        self.states.get(&n)?.live.as_ref()?.picture.value()?.field("data").cloned()
    }

    /// What live model `n` follows changed. The worker saw to it if it holds
    /// `n`; else `n` is asked when it is next wanted.
    pub(crate) fn outdate(&mut self, n: NodeId) {
        if !self.held.contains(&n) && let Some(st) = self.states.get_mut(&n) {
            st.asked = None;
            self.dirty.insert(n);
        }
    }

    /// How action `seq` was called, once: it is answered now.
    pub(crate) fn take_action(&mut self, seq: u64) -> Option<Called> {
        self.acting.remove(&seq)
    }

    /// An action of `n` wrote `fields`, which are what they are in `input`
    /// now: those called after it count on that.
    pub(crate) fn wrote<'a>(&mut self, n: NodeId, fields: impl Iterator<Item = &'a String>, input: &Value) {
        let wrote: Vec<_> = fields.collect();
        for Called { input: had, .. } in self.acting.values_mut().filter(|a| a.node == n) {
            let Value::Record { shape, vals } = &*had else { continue };
            let new = shape.keys().iter().zip(vals.iter()).map(|(k, v)| (*k, if wrote.iter().any(|w| w == k) { input.field(k).unwrap_or(v) } else { v }.clone()));
            *had = Value::record("record", new.collect::<Vec<_>>());
        }
    }

    /// Say why an action of `n` came to nothing.
    pub(crate) fn refuse(&mut self, n: NodeId, why: String) {
        if let Some(st) = self.states.get_mut(&n) {
            st.refused = Some(why);
            self.dirty.insert(n);
        }
    }

    /// Set live model `n` up anew, from the document's inputs and its own
    /// state: what an action set there was refused here.
    pub(crate) fn again(&mut self, n: NodeId) {
        self.let_go(n);
        if let Some(st) = self.states.get_mut(&n) {
            st.pending = None;
            st.asked = None;
            self.dirty.insert(n);
        }
    }

    /// Ask live model `n` whatever it was asked last, if the worker holds
    /// nothing of it and it is not asked already: one that is asked follows it.
    /// `look`: for its outputs too, as that one is.
    pub(crate) fn wake(&mut self, n: NodeId, look: bool) -> Option<Request> {
        if self.held.contains(&n) {
            return None;
        }
        let st = self.states.get_mut(&n).filter(|s| s.pending.is_none())?;
        let (model, source, input, _) = st.seen.clone().filter(|s| is_code(&s.0))?;
        self.seq += 1;
        st.pending = Some(self.seq);
        st.asked_frame = self.frame;
        st.asked = st.seen.clone();
        st.live.get_or_insert_default().look |= look;
        self.dirty.insert(n);
        self.waiting.insert(n);
        Some(Request { node: n, seq: self.seq, model, source, input, action: None })
    }

    /// A replacement host has no outstanding jobs. Reissue unanswered
    /// reads with fresh sequence numbers, never replay an action.
    pub(crate) fn disconnect(&mut self) {
        self.acting.clear();
        for n in std::mem::take(&mut self.held) {
            let st = self.states.get_mut(&n).expect("held");
            st.live.as_mut().expect("held").told = None;
            st.asked = None;
            self.dirty.insert(n);
        }
        self.followers.clear();
        self.ran.clear();
        self.back.clear();
        self.running.clear();
        self.unsent = None;
        for n in &self.waiting {
            if let Some(state) = self.states.get_mut(n)
                && state.pending.take().is_some()
            {
                state.asked = None;
                self.dirty.insert(*n);
            }
        }
    }

    pub(crate) fn requested(&self, n: NodeId) -> bool {
        self.requested.contains(&n)
    }

    pub(crate) fn busy(&self, n: NodeId) -> bool {
        self.dirty.contains(&n) || self.waiting.contains(&n)
    }

    /// Whether `n`'s outputs may have changed since it last sent them.
    pub(crate) fn unsent(&self, n: NodeId) -> bool {
        self.states.get(&n).and_then(|s| s.live.as_ref()).is_some_and(|l| l.unsent)
    }

    /// `settled` can be polled. A current answer must not schedule another frame.
    pub(crate) fn request(&mut self, n: NodeId, read: impl Fn(Leaf) -> Option<Value>) {
        if self.requested(n) { return; }
        // A failed input or absent model has no answer to wait for. A
        // subsequent change wakes it through the usual input watches.
        let Some(input) = read(leaf(n, "input")) else { return };
        let model = read(leaf(n, "model"));
        if model.as_ref().and_then(Value::as_str).is_none_or(str::is_empty) { return; }
        if self.states.get(&n).and_then(|s| s.asked.as_ref()).is_some_and(|(m, s, v, _)| {
            &input == v
                && read(leaf(n, "source")).as_ref().and_then(Value::as_str) == Some(&**s)
                && model.as_ref().and_then(Value::as_str) == Some(&**m)
        }) && !self.unsent(n) { return; }
        self.requested.insert(n);
        self.dirty.insert(n);
    }

    /// The queries the next advance visits.
    pub fn to_visit(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.dirty.iter().copied()
    }

    /// Visit `nodes` at the next advance.
    pub fn touch(&mut self, nodes: impl IntoIterator<Item = NodeId>) {
        self.dirty.extend(nodes);
    }

    /// The leaves a query is visited again when they change.
    pub fn input_leaves(n: NodeId) -> [Leaf; 5] {
        ["model", "source", "input", "debounce", "initial"].map(|f| leaf(n, f))
    }

    /// Forget one deleted query node in O(1), returning any leaves it
    /// published so the caller withdraws them (`EN-8b`, replacing O(all) `prune`).
    pub fn forget(&mut self, n: NodeId) -> Vec<Leaf> {
        if self.let_go(n) {
            self.rest.push(n);
        }
        self.states.remove(&n);
        self.requested.remove(&n);
        self.waiting.remove(&n);
        self.back.remove(&n);
        self.dirty.remove(&n);
        OUTPUTS.map(|f| leaf(n, f)).into_iter().filter(|l| self.shown.remove(l).is_some()).collect()
    }

    /// Note an authored or gesture change so kernel-driven layout sizing may
    /// take up to two passes again (`BL-17`).
    pub fn bump_epoch(&mut self) {
        self.epoch += 1;
    }

    /// The host's answer to request `seq` of `node`. False when it was not
    /// the node's newest request, and so is dropped.
    pub fn resolve(&mut self, node: NodeId, seq: u64, result: Result<Value, String>) -> bool {
        let Some(st) = self.states.get_mut(&node).filter(|s| s.pending == Some(seq)) else { return false };
        st.pending = None;
        st.answered_seq = seq;
        self.dirty.insert(node);
        match result {
            Ok(v) => {
                st.keep(v, self.epoch);
                st.answers = st.asked.clone();
            }
            Err(e) => st.error = Some(e),
        }
        true
    }

    /// The latencies recorded since the last take (see `lags`), and how many
    /// requests a second pass in a frame made.
    pub fn take_lags(&mut self) -> (Vec<(NodeId, u64)>, u64) {
        (self.lags.drain(..).collect(), std::mem::take(&mut self.late))
    }

    /// Count requests made by a second pass in a frame.
    pub fn note_late(&mut self, n: usize) {
        self.late += n as u64;
    }

    /// The newest request made, and the newest request query `n` has
    /// published an answer to (`None` before it was ever visited). A code
    /// model fed by a clock is never at rest, but has caught up with a commit
    /// once it publishes an answer to a request made after it.
    pub fn seq(&self) -> u64 {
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

    /// Debounced or unsent work still needs time, an in-flight request can wake the host on completion.
    pub(crate) fn tick_due(&self) -> bool {
        !self.dirty.is_empty() || self.unsent.is_some()
    }

    /// Whether any request is unanswered: the host keeps frames coming.
    pub fn pending(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.waiting.iter().copied()
    }
}

/// Size reported by a kernel (`{ size: { w, h } }`, bitter-lesson `BL-17`).
fn size_of(v: &Value) -> Option<[f64; 2]> {
    width_height(v.field("size")?)
}
/// Such a size, when both are numbers above nothing.
pub fn width_height(s: &Value) -> Option<[f64; 2]> {
    let w = s.field("w")?.as_f64().filter(|x| x.is_finite() && *x > 0.0)?;
    let h = s.field("h")?.as_f64().filter(|x| x.is_finite() && *x > 0.0)?;
    Some([w, h])
}

/// Replace `v`'s `size` field with `keep` (hysteresis / 2-pass cap).
fn with_size(v: Value, [w, h]: [f64; 2]) -> Value {
    let Value::Record { shape, vals } = v else { return v };
    let size = Value::record("record", [("w", Value::Number(w)), ("h", Value::Number(h))]);
    Value::record(shape.kind(), shape.keys().iter().zip(vals.iter()).map(|(&k, x)| (k, if k == "size" { size.clone() } else { x.clone() })))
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
        Value::List(items) => J::Array(items.iter().map(to_plain).collect()),
        Value::Record { shape, vals } => J::Object(shape.keys().iter().zip(vals.iter()).map(|(k, v)| ((*k).to_owned(), to_plain(v))).collect()),
        Value::Geometry(_) | Value::Fn(_) => J::Null,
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
