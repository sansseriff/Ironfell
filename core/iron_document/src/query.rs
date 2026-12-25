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
//! Session state under `ProducerId::QUERIES`: never saved, never undone.
//! `query.initial` (a constant or a formula) is what readers see before the
//! first answer.

pub mod live;

use crate::Tree;
use std::collections::BTreeMap;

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
    pub model: String,
    /// A code model's program (`code:js`): the host runs it on `input`.
    /// Empty for a Model named by a URL.
    pub source: String,
    pub input: Value,
    /// Input fields that are another code model's data (bitter-lesson
    /// `BL-4`): when that model runs in the same batch, the host uses its
    /// new answer for the field instead of the value sent, so a chain of
    /// code models runs in one round trip.
    pub links: Vec<Link>,
    /// A call to one of the model's actions (bitter-lesson `BL-5`), run
    /// before the model runs again on the same input.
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

/// `field` of a code model's input is `node`'s data, at `path` inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub field: String,
    pub node: NodeId,
    pub path: Vec<String>,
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
                return Some(Link { field: field.clone(), node, path: Vec::new() });
            }
            match &p[1] {
                Expr::Call(g, a) if g == "get" && a.len() >= 2 => match (data_of(&a[0]), &a[1]) {
                    (Some(node), Expr::Lit(Value::Str(k))) => Some(Link { field: field.clone(), node, path: vec![k.clone()] }),
                    _ => None,
                },
                _ => None,
            }
        })
        .collect()
}

/// What a request asks: the model, its source, its input.
type Ask = (String, String, Value);

/// A code model (`code:…`) runs in the host's sandbox, cheaply and often:
/// it is always wanted, since its scene is drawn whether or not a binding
/// reads its value.
pub fn is_code(model: &str) -> bool {
    model.starts_with("code:")
}

/// A code model written with signals: it stays set up, is told only what
/// changed, and answers with what that changed (`live`).
pub const LIVE: &str = "code:live";

/// What a live model is told.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub node: NodeId,
    pub seq: u64,
    /// Its program, when it is to be set up: `input` is then all of it.
    pub source: Option<String>,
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
struct Live {
    /// The program, inputs and links the worker has. `None`: it holds nothing.
    told: Option<(String, Value, Vec<Link>)>,
    /// Whether it sends its outputs, or they may have changed unsent, or
    /// someone asked to see them once.
    data: bool,
    unsent: bool,
    look: bool,
    /// Its clock runs, and when it was last given time.
    runs: bool,
    ticked: Option<f64>,
    picture: live::Picture,
}

impl Live {
    /// The time to give it at `now`, once a frame.
    fn tick(&mut self, now: f64) -> Option<f64> {
        if !self.runs {
            self.ticked = None;
            return None;
        }
        let last = self.ticked.replace(now);
        // The first step is a frame's.
        last.map_or(Some(FRAME), |t| Some(now - t).filter(|dt| *dt > 0.))
    }
}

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
    /// Exact upstream requests whose data the host substitutes into this ask.
    linked: Vec<(Link, u64)>,
    /// The frame of the newest request.
    asked_frame: u64,
    live: Option<Box<Live>>,
}

impl State {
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
    states: crate::work::Counted<BTreeMap<NodeId, State>, { crate::work::QUERIES }>,
    seq: u64,
    /// The actions called and not answered yet, by sequence number.
    acting: std::collections::BTreeSet<u64>,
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
    rest: Vec<NodeId>,
    unsent: Option<f64>,
}

fn leaf(node: NodeId, field: &'static str) -> Leaf {
    Leaf { node, path: LeafPath { facet: FacetKind::Query, field } }
}

/// The leaves a reader of a query binds to.
pub const OUTPUTS: [&str; 4] = ["value", "status", "error", "stale"];

impl Queries {
    pub(crate) fn pending_seq(&self, node: NodeId) -> Option<u64> {
        self.states.get(&node)?.pending
    }

    pub(crate) fn link_batch(&mut self, requests: &[Request]) {
        let mut earlier = BTreeMap::new();
        for r in requests {
            if let Some(st) = self.states.get_mut(&r.node).filter(|s| s.pending == Some(r.seq)) {
                st.linked = r.links.iter().filter_map(|l| Some((l.clone(), *earlier.get(&l.node)?))).collect();
            }
            if is_code(&r.model) {
                earlier.insert(r.node, r.seq);
            }
        }
    }

    // The worker used fresh data, while the dispatched input still held
    // the previous publication. Account for just those fields when they
    // arrive in the graph. Any other input change still needs a new ask.
    fn reconcile_links(&mut self, n: NodeId, input: &Value) {
        let Some(st) = self.states.get_mut(&n) else { return };
        if st.linked.is_empty() || st.seen.as_ref().is_some_and(|a| a.2 == *input) { return; }
        let mut linked = std::mem::take(&mut st.linked);
        let mut updates = Vec::new();
        linked.retain(|(link, seq)| {
            let Some(up) = self.states.get(&link.node) else { return false };
            if up.pending == Some(*seq) || up.published_seq != up.answered_seq { return true; }
            if up.published_seq == *seq && up.error.is_none()
                && let Some(data) = up.value.as_ref().and_then(|v| v.field("data"))
                && let Some(value) = link.path.iter().try_fold(data, |v, k| v.field(k))
                && input.field(&link.field) == Some(value)
            {
                updates.push((link.field.clone(), value.clone()));
            }
            false
        });
        let st = self.states.get_mut(&n).unwrap();
        st.linked = linked;
        if let Some((_, _, Value::Record { shape, vals })) = &mut st.asked {
            for (field, value) in updates {
                if let Some(i) = shape.index(&field) {
                    std::sync::Arc::make_mut(vals)[i] = value;
                }
            }
            if st.pending.is_none() && st.error.is_none() {
                st.answers = st.asked.clone();
            }
        }
    }

    /// What changed to publish at `now` (seconds on the host's clock), and
    /// the requests that became due. A request in flight has no work
    /// until an input changes or its host responds.
    pub(crate) fn advance(&mut self, doc: Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, wanted: &dyn Fn(NodeId, bool) -> bool, now: f64, mut trace: Option<&mut crate::graph::frame_trace::FrameTrace>) -> (BTreeMap<Leaf, Value>, Vec<Request>) {
        if self.last_now != Some(now) {
            self.last_now = Some(now);
            self.frame += 1;
        }
        let visit = std::mem::take(&mut self.dirty);
        let mut out = BTreeMap::new();
        let mut due = Vec::new();
        for n in visit {
            if !doc.is_live(n) {
                continue;
            }
            let input = read(leaf(n, "input"));
            if let Some(value) = &input {
                self.reconcile_links(n, value);
            }
            let st = self.states.entry(n).or_default();
            let model = read(leaf(n, "model")).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
            let source = read(leaf(n, "source")).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
            let explicit = self.requested.remove(&n);
            let wanted = explicit || wanted(n, is_code(&model));
            // A failed input asks nothing: the query keeps what it has.
            if let Some(input) = input {
                let now_seen = Some((model.clone(), source, input));
                if st.seen != now_seen {
                    st.seen = now_seen;
                    st.changed_at = now;
                    st.changed_frame = self.frame;
                    st.lag_open = is_code(&model);
                }
            }
            if explicit && let Some(live) = &mut st.live {
                live.look = true;
            }
            let debounce = read(leaf(n, "debounce")).and_then(|v| v.as_f64()).filter(|d| d.is_finite()).unwrap_or(0.0).max(0.0);
            // A one-shot read cannot wait indefinitely for a moving
            // input to rest, or keep requesting after its reader leaves.
            let rested = explicit || st.asked.is_none() || now - st.changed_at >= debounce;
            if let Some((model, source, input)) = &st.seen
                && !model.is_empty()
                && st.asked != st.seen
                && rested
                && wanted
            {
                self.seq += 1;
                st.linked.clear();
                st.pending = Some(self.seq);
                st.asked_frame = self.frame;
                st.asked = st.seen.clone();
                due.push(Request { node: n, seq: self.seq, model: model.clone(), source: source.clone(), input: input.clone(), links: Vec::new(), action: None });
            }
            if !wanted && st.pending.is_none() && self.held.remove(&n) {
                // Its picture stands until an input moves. Outputs it never
                // sent are worked out when it is next wanted.
                let live = st.live.as_mut().expect("held");
                live.told = None;
                if std::mem::take(&mut live.unsent) {
                    st.asked = None;
                }
                self.rest.push(n);
            }
            let debouncing = st.asked != st.seen && st.seen.as_ref().is_some_and(|(m, ..)| !m.is_empty()) && wanted;
            if debouncing { self.dirty.insert(n); }
            if st.pending.is_some() || debouncing {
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
            let mut put = |l: Leaf, v: Value| {
                if self.shown.get(&l) != Some(&v) {
                    self.shown.insert(l, v.clone());
                    out.insert(l, v);
                }
            };
            put(leaf(n, "error"), Value::Str(st.error.clone().unwrap_or_default()));
            if model == LIVE && st.pending.is_some() && st.asked_frame == self.frame {
                // Its answer is waited for: say it is late only once it is.
                self.dirty.insert(n);
            } else {
                put(leaf(n, "status"), Value::Enum(status.into()));
                put(leaf(n, "stale"), Value::Bool(st.value.is_some() && st.answers != st.seen));
            }
            // Before the first answer, the placeholder: readers always
            // have a value of the answer's shape.
            if let Some(v) = st.value.clone().or_else(|| read(leaf(n, "initial"))) {
                put(leaf(n, "value"), v);
            }
            if st.published_seq != st.answered_seq && let Some(t) = trace.as_deref_mut() {
                let outcome = if st.error.is_some() { "error" } else if out.contains_key(&leaf(n, "value")) { "changed" } else { "equal" };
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
        (out, due)
    }

    /// Ask code model `n` again with the input it has now, as part of a
    /// batch an upstream model's run makes stale (`BL-4`): its answer is
    /// published with the upstream's, in the same round trip. `None` when it
    /// has asked nothing yet.
    pub fn ask_again(&mut self, n: NodeId) -> Option<Request> {
        let st = self.states.get_mut(&n)?;
        let (model, source, input) = st.seen.clone()?;
        if !is_code(&model) {
            return None;
        }
        self.seq += 1;
        st.linked.clear();
        st.pending = Some(self.seq);
        st.asked_frame = self.frame;
        st.asked = st.seen.clone();
        self.dirty.insert(n); // publish the new pending status once
        self.waiting.insert(n);
        Some(Request { node: n, seq: self.seq, model, source, input, links: Vec::new(), action: None })
    }

    /// Call one of code model `n`'s actions on the input it has now (`BL-5`).
    /// `None` when it has asked nothing yet.
    pub fn act(&mut self, n: NodeId, action: Action) -> Option<Request> {
        let mut r = self.ask_again(n)?;
        // A stroke's move sets nothing.
        if !action.preview {
            self.acting.insert(r.seq);
        }
        r.action = Some(action);
        Some(r)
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
        let dt = live.tick(now).filter(|_| !fresh);
        if !fresh && input.is_empty() && r.action.is_none() && data == live.data && dt.is_none() {
            live.told = Some((r.source, r.input, links));
            st.answers = st.asked.clone();
            st.pending = st.pending.filter(|p| *p != r.seq);
            self.dirty.insert(r.node);
            return None;
        }
        let look = std::mem::take(&mut live.look);
        let ask = Told { node: r.node, seq: r.seq, source: fresh.then(|| r.source.clone()), input: Value::record("record", input), links: links.clone(), data: if data { Data::Always } else if look { Data::Once } else { Data::Never }, action: r.action, dt };
        live.told = Some((r.source, r.input, links));
        live.data = data;
        self.held.insert(r.node);
        live.unsent = !data && !look;
        self.stir(r.node, now);
        Some(ask)
    }

    /// Live model `n` may change what follows it too.
    fn stir(&mut self, n: NodeId, now: f64) {
        let mut moved = vec![n];
        let mut next = 0;
        while let Some(&up) = moved.get(next) {
            next += 1;
            for n in &self.held {
                let live = self.states.get_mut(n).and_then(|s| s.live.as_mut()).expect("held");
                if !moved.contains(n) && live.told.as_ref().is_some_and(|t| t.2.iter().any(|l| l.node == up)) {
                    live.unsent = !live.data;
                    moved.push(*n);
                }
            }
        }
        self.unsent = Some(now);
    }

    /// The held live models whose clock runs.
    pub(crate) fn ticking(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.held.iter().copied().filter(|n| self.states.get(n).and_then(|s| s.live.as_ref()).is_some_and(|l| l.runs))
    }

    /// Ask held live models for their outputs: those `wants` says are read
    /// now and were not, and once nothing moves the others too. And give
    /// those whose clock runs their time, unless they are still at the last:
    /// one that is slow gets one longer step, not many.
    pub(crate) fn tell_data(&mut self, wants: &dyn Fn(NodeId) -> bool, now: f64) -> Vec<Told> {
        let quiet = self.unsent.is_some_and(|t| now - t >= QUIET);
        let mut out = Vec::new();
        let mut ran = Vec::new();
        for &n in &self.held {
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
            let dt = if st.pending.is_none() { live.tick(now) } else { None };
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
        for n in ran {
            self.stir(n, now);
        }
        out
    }

    pub(crate) fn take_rest(&mut self) -> Vec<NodeId> {
        std::mem::take(&mut self.rest)
    }

    /// A live model's part of an answer. It is kept whatever it answers: the
    /// next builds on it. Whether anything was held for it.
    pub(crate) fn answer(&mut self, node: NodeId, mut a: live::Answer) -> bool {
        let Some(st) = self.states.get_mut(&node) else { return false };
        let Some(live) = st.live.as_mut().filter(|l| l.told.is_some()) else { return false };
        live.runs = a.runs;
        let failed = match a.failed.take() {
            Some(why) => Err(why),
            None => live.picture.apply(&mut a),
        };
        match failed {
            Ok(()) => {
                let v = live.picture.value().cloned().expect("applied");
                st.keep(v, self.epoch);
            }
            Err(why) => {
                if a.fresh {
                    live.told = None;
                    self.held.remove(&node);
                    // What it was told since is lost with it: asked anew, whole.
                    if st.pending.is_some_and(|p| p > a.seq) {
                        st.pending = None;
                        st.asked = None;
                    }
                }
                st.error = Some(why);
            }
        }
        if st.pending == Some(a.seq) {
            st.pending = None;
            st.answered_seq = a.seq;
            if st.error.is_none() {
                st.answers = st.asked.clone();
            }
        }
        self.dirty.insert(node);
        true
    }

    /// What live model `n` follows changed. The worker saw to it if it holds
    /// `n`; else `n` is asked when it is next wanted.
    pub(crate) fn outdate(&mut self, n: NodeId) {
        if !self.held.contains(&n) && let Some(st) = self.states.get_mut(&n) {
            st.asked = None;
            self.dirty.insert(n);
        }
    }

    pub fn take_action(&mut self, seq: u64) -> bool {
        self.acting.remove(&seq)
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

    /// `settled` can be polled. A current answer must not schedule another frame.
    pub(crate) fn request(&mut self, n: NodeId, read: impl Fn(Leaf) -> Option<Value>) {
        if self.requested(n) { return; }
        // A failed input or absent model has no answer to wait for. A
        // subsequent change wakes it through the usual input watches.
        let Some(input) = read(leaf(n, "input")) else { return };
        let model = read(leaf(n, "model"));
        if model.as_ref().and_then(Value::as_str).is_none_or(str::is_empty) { return; }
        if self.states.get(&n).and_then(|s| s.asked.as_ref()).is_some_and(|(m, s, v)| {
            &input == v
                && read(leaf(n, "source")).as_ref().and_then(Value::as_str) == Some(s.as_str())
                && model.as_ref().and_then(Value::as_str) == Some(m.as_str())
        }) && !self.states[&n].live.as_ref().is_some_and(|l| l.unsent) { return; }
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
        self.states.remove(&n);
        if self.held.remove(&n) {
            self.rest.push(n);
        }
        self.requested.remove(&n);
        self.waiting.remove(&n);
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

    /// Show `why` as the query's error (an action's write was refused), its
    /// value kept.
    pub fn fail(&mut self, node: NodeId, why: String) {
        if let Some(st) = self.states.get_mut(&node) {
            // Redraw from authored inputs after a refused action. Otherwise
            // its proposed values can remain on screen indefinitely.
            if st.pending.is_none() {
                st.asked = None;
            }
            st.error = Some(why);
            self.dirty.insert(node);
        }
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
pub fn size_of(v: &Value) -> Option<[f64; 2]> {
    let s = v.field("size")?;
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
