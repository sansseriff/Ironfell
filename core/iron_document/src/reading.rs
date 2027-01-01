//! Reading a narrative (plans/notes/steps-and-time.md, plans/specs/steps-in-the-document.md): its words tell the steps of a line, one after
//! another. The line is the order; it knows of no seconds. What it comes to is a `Story` (`line.rs`).
//!
//! What stands at a place in the text is worked out and never stored: the changes are layers over what
//! is seen without the text, each with the weight it has there: it comes in its step, and goes in the one that ends it. So the steps can be put in another
//! order, and going back is exact. It is published as a producer's signals (`ProducerId::READING`):
//! session state, above what the document says and beneath a hand. What a person changes meanwhile,
//! where the text has set any of it, is *tried*: it lies over the text's, in the run and not in the
//! document, until a later change takes it from there or the reader goes back (`Tried`). The time of a
//! page is the same: what is tried, or what the text says, or that of the page it is shown in, or its
//! own (`StoreCore::playhead`). Its own is not touched, and is what it has again afterwards.
//!
//! A story is made once and kept, with the nodes it was made of (`Story::reads`). A transaction that
//! touches one of them has it made again, with the reader where they were in it.

use crate::expr::Leaf;
use crate::facet::{FacetKind, LeafPath};
use crate::graph::ProducerId;
use crate::id::NodeId;
use crate::line::{Change, Key, Step, Story, story};
use crate::op::Op;
use crate::value::{Slot, Value};
use crate::{SolverSummary, StoreCore, TransactionInput, Tree, time};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// How long a step is shown to happen, where nothing in it says how fast it can go.
const STEP: f64 = 0.9;

/// Where someone is: so far through a step, wherever that is in the line now. `None`: before all of them.
#[derive(Clone, Debug, PartialEq)]
struct At {
    step: Option<NodeId>,
    far: f64,
    /// What lay before it then. If the step is gone, they stand at the end of the last of these that is there.
    before: Arc<[NodeId]>,
}

/// The same as a number, in the line as it is: so far through step `n`. The end of one step comes before the beginning of the
/// next, for one that takes no time may stand between them.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
struct Place {
    n: usize,
    far: f64,
}

/// Before the first step.
const START: Place = Place { n: 0, far: -1. };

#[derive(Clone, Debug)]
pub(crate) struct Reading {
    narrative: NodeId,
    /// Another each time a text is taken up.
    run: u64,
    /// What the programs had said before.
    said: Arc<BTreeMap<Leaf, Value>>,
    story: Arc<Story>,
    at: At,
    /// From where to where it is being read, in how many seconds, and since when by the host's clock: the first frame after it was asked for.
    going: Option<(At, At, f64, Option<f64>)>,
    /// What someone tried, the latest last.
    tried: Vec<Tried>,
    /// The pages someone let play from where the text has them.
    plays: BTreeSet<NodeId>,
    /// The story may be another by now, or what lies beneath it: it is looked at when the transaction has closed.
    stale: bool,
}

/// All that was read when an action began. Whether it is tried or saved is decided by this alone, whenever it ends.
#[derive(Clone, Debug)]
pub(crate) struct Began {
    read: Reading,
    /// The pages whose time the text said.
    pages: Vec<NodeId>,
    /// What the rest of this action was tried over, if that was done before.
    over: BTreeSet<Key>,
}

/// What one action of a person changed where the text had set any of it: all of it, and nothing in the document.
#[derive(Clone, Debug)]
struct Tried {
    /// Where the reader was.
    at: At,
    values: BTreeMap<Key, Value>,
    /// What the text had set of it there, or of what was tried and this was done to: it ends when the text sets none of that there any more.
    over: BTreeSet<Key>,
    /// By a page that plays, and not by a hand: nothing to take back.
    motor: bool,
    /// Since the last thing this person saved, so undo takes it back first.
    fresh: bool,
}

/// Whether there is something between one value of this kind and another.
fn graded(v: &Value) -> bool {
    matches!(v, Value::Number(_) | Value::Vec2(_) | Value::Vec3(_) | Value::Quantity { .. } | Value::Color(_))
}

/// How to come to a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// From its beginning.
    Play,
    /// From where the reader stands: they were quicker.
    On,
    /// At once, this far through it: a hand goes along the words, or the reader comes back.
    At(f64),
}

/// The nodes an op touches.
pub(crate) fn touched(op: &Op) -> [Option<NodeId>; 2] {
    match op {
        Op::Create { id, parent, .. } | Op::Reparent { id, parent, .. } => [Some(*id), *parent],
        Op::Delete { id } | Op::Reorder { id, .. } | Op::Set { id, .. } | Op::AddFacet { id, .. } | Op::RemoveFacet { id, .. } => [Some(*id), None],
        Op::Solve { leaf, .. } => [Some(leaf.node), None],
        Op::Link { .. } | Op::Unlink { .. } => [None, None],
    }
}

impl Story {
    /// How many steps that take their time lie before step `n`: what a reader counts.
    pub fn count(&self, n: usize) -> usize {
        self.counts[n]
    }

    fn cut(&self, n: usize) -> bool {
        self.steps.get(n).is_some_and(|s| s.cut)
    }

    /// A place as one number, along all steps that take their time.
    fn along(&self, p: Place) -> f64 {
        self.count(p.n) as f64 + if self.cut(p.n) { 0. } else { p.far.max(0.) }
    }

    /// The place at `x`, with all that takes no time there done.
    fn there(&self, x: f64) -> Place {
        let mut p = START;
        for n in (0..self.steps.len()).take_while(|&n| self.count(n) as f64 <= x) {
            p = Place { n, far: if self.cut(n) { 1. } else { (x - self.count(n) as f64).min(1.) } };
        }
        p
    }

    fn at(&self, p: Place) -> At {
        let step = self.steps.get(p.n).filter(|_| p != START).map(|s| s.id);
        At { step, far: p.far, before: self.steps[..p.n.min(self.steps.len())].iter().map(|s| s.id).collect() }
    }

    fn place(&self, at: &At) -> Place {
        // One with others in it is as long as they are.
        let now = |s: &NodeId, far: f64| self.spans.get(s).map(|&(a, b)| {
            let (x, y) = (self.count(a) as f64, self.count(b) as f64);
            if a + 1 == b || far >= 1. { Place { n: b - 1, far: if self.cut(b - 1) { 1. } else { far } } } else { self.there(x + (y - x) * far) }
        });
        let Some(step) = at.step else { return START };
        now(&step, at.far).or_else(|| at.before.iter().rev().find_map(|s| now(s, 1.))).unwrap_or(START)
    }

    /// Whether step `n` has begun at `at`: once the reader is in it.
    fn begun(&self, n: usize, at: Place) -> bool {
        n < at.n || n == at.n && (at.far > 0. || at.far == 0. && self.cut(n))
    }

    /// How far the reader has come at `at` across steps `a` up to `b`, from 0 to 1, as `c` moves.
    fn come(&self, c: &Change, (a, b): (usize, usize), at: Place) -> f64 {
        let (from, to) = (self.count(a) as f64, self.count(b) as f64);
        let u = if !self.begun(a, at) { 0. } else if from == to { 1. } else { ((self.along(at) - from) / (to - from)).clamp(0., 1.) };
        if c.pace > 0. { u } else { time::ease("ease_in_out", u) }
    }

    /// The weight of a change at `at`: it comes, and goes. What has nothing between is so from its beginning, and until its end begins.
    fn weight(&self, c: &Change, at: Place) -> f64 {
        if graded(&c.value) { self.come(c, (c.start, c.end), at) * self.stays(c, at) } else if self.begun(c.start, at) { self.stays(c, at) } else { 0. }
    }

    fn stays(&self, c: &Change, at: Place) -> f64 {
        c.back.map_or(1., |b| if graded(&c.value) { 1. - self.come(c, b, at) } else if self.begun(b.0, at) { 0. } else { 1. })
    }

    fn of(&self, key: Key) -> impl DoubleEndedIterator<Item = &Change> {
        self.of.get(&key).into_iter().flatten().map(|&i| &self.changes[i])
    }

    /// The change of `key` that is uppermost at `at`.
    fn top(&self, key: Key, at: Place) -> Option<&Change> {
        self.of(key).rev().find(|c| self.weight(c, at) > 0.)
    }

    /// What `key` is at `at`: the changes are layers in the order of the line, each over what is beneath it by its weight. What was tried lies over
    /// those that had begun by then, in the place of the uppermost of them, and goes with it. `None`: nothing says anything of it.
    fn worth(&self, key: Key, at: Place, tried: Option<(Place, &Value)>, beneath: &dyn Fn() -> Option<Value>) -> Option<Value> {
        let mut v = None;
        let mut lay = |top: &Value, w: f64| if w > 0. {
            v = match v.take().or_else(beneath).filter(|_| w < 1. && graded(top)) {
                Some(under) => time::lerp(&under, top, w).or(Some(under)),
                None => Some(top.clone()),
            }
        };
        let instead = tried.and_then(|(p, _)| self.top(key, p));
        let mut hand = tried.map(|(p, t)| (p, t, instead.map_or(1., |c| self.stays(c, at) / self.stays(c, p))));
        for c in self.of(key).filter(|c| instead.is_none_or(|i| i.id != c.id)) {
            if let Some((_, t, w)) = hand.take_if(|(p, ..)| !self.begun(c.start, *p)) {
                lay(t, w);
            }
            lay(&c.value, self.weight(c, at));
        }
        if let Some((_, t, w)) = hand {
            lay(t, w);
        }
        v
    }

    /// Whether the text says at `at` what `key` is. Of a page's time it always does, if it does anywhere: it is 0 until then.
    fn sets(&self, key: Key, at: Place) -> bool {
        self.of.contains_key(&key) && (matches!(key, Key::Time(_)) || self.top(key, at).is_some())
    }

    /// Whether what was tried is still what is seen at `at`: not before it was, nor where a later change has taken it, or the one it lies over is gone.
    fn holds(&self, t: &Tried, at: Place) -> bool {
        let then = self.place(&t.at);
        then <= at && t.values.keys().all(|k| self.top(*k, then).is_none_or(|c| self.stays(c, at) > 0.)
            && !self.of(*k).any(|c| !self.begun(c.start, then) && self.come(c, (c.start, c.end), at) >= 1.))
    }

    /// How long step `n` is shown to happen: as long as what is slowest in it.
    fn seconds(&self, n: usize, seen: &dyn Fn(Key, Place) -> Option<Value>) -> f64 {
        let moves = || self.changes.iter().filter(|c| !self.cut(n) && ((c.start..c.end).contains(&n) || c.back.is_some_and(|b| (b.0..b.1).contains(&n))));
        let slow = moves().filter(|c| c.pace > 0.).filter_map(|c| {
            let at = |far| seen(c.key, Place { n, far })?.as_f64();
            Some((at(1.)? - at(0.)?).abs() / c.pace)
        });
        slow.fold(0., f64::max).max(if moves().any(|c| c.pace <= 0.) { STEP } else { 0. })
    }
}

impl StoreCore {
    /// What stands without the text: what a clip gives, or the document. A page's time is 0 there: where its playhead happens to be is not the text's.
    fn unread(&self, key: Key) -> Option<Value> {
        match key {
            Key::Leaf(l) => self.reactive.beneath(l, ProducerId::READING).or_else(|| match Tree::of(&self.docs).leaf(l.node, l.path) {
                Some(s) => s.constant().cloned(),
                // A facet it has not got: as it would be with it.
                None => l.path.facet.default_facet().get(l.path.field).and_then(|s| s.constant().cloned()),
            }),
            Key::Time(_) => Some(Value::Number(0.)),
        }
    }

    /// What is seen of `key` at a place, by the text and what was tried.
    fn seen(&self, r: &Reading, key: Key, at: Place) -> Option<Value> {
        r.story.worth(key, at, r.last(key), &|| self.unread(key)).or_else(|| self.unread(key))
    }

    /// Come to a step that `narrative`'s line has; `None`: to before the first that takes its time. The step, and how many seconds it takes.
    pub fn read_to(&mut self, narrative: NodeId, step: Option<NodeId>, how: How) -> Result<(Option<Step>, f64), String> {
        let new = match &self.reading {
            Some(r) if r.narrative == narrative => None,
            _ => Some(story(Tree::of(&self.docs), narrative)),
        };
        let story = new.as_ref().or(self.reading.as_ref().map(|r| &*r.story)).expect("one of them");
        let (n, how) = match step {
            None => (story.steps.iter().take_while(|s| s.cut).count().checked_sub(1), How::At(1.)),
            Some(id) => (Some(story.spans.get(&id).ok_or_else(|| format!("{id} is no step that {narrative} speaks of"))?.0), how),
        };
        let place = match (n, how) {
            (None, _) => START,
            (Some(n), How::At(far)) => story.place(&At { step: Some(story.steps[n].id).filter(|_| step.is_none()).or(step), far: far.clamp(0., 1.), before: Arc::new([]) }),
            (Some(n), _) => Place { n, far: 0. },
        };
        let (at, end) = (story.at(place), n.map(|n| story.at(Place { n, far: 1. })));
        let found = story.steps.get(place.n).filter(|_| place != START).cloned();
        if let Some(story) = new {
            self.stop_reading();
            self.reads += 1;
            let said = Arc::new(self.reactive.published_by(ProducerId::QUERIES));
            self.reading = Some(Reading { narrative, run: self.reads, said, story: Arc::new(story), at: at.clone(), going: None, tried: Vec::new(), plays: BTreeSet::new(), stale: false });
        }
        let r = self.reading.as_mut().expect("just set");
        if !(how == How::On && end.as_ref().is_some_and(|end| r.story.place(&r.at) < r.story.place(end))) {
            r.at = at;
        }
        r.going = None;
        r.settle();
        let r = self.reading.as_ref().expect("just set");
        let secs = n.map_or(0., |_| r.story.seconds(place.n, &|k, at| self.seen(r, k, at)));
        if let Some(end) = end.filter(|_| !matches!(how, How::At(_))) {
            let r = self.reading.as_mut().expect("just set");
            if secs > 0. { r.going = Some((r.at.clone(), end, secs, None)) } else { r.at = end }
        }
        self.show_reading();
        Ok((found, secs))
    }

    /// Nothing is read any more: the pages are as the document has them, and stand at their own time.
    pub fn stop_reading(&mut self) {
        if self.reading.take().is_some() {
            self.lay_times(BTreeMap::new());
            self.lay(BTreeMap::new());
        }
    }

    /// What a leaf that the text holds is without it. `None`: the text does not hold it. For what is to be saved.
    pub fn beneath_text(&self, l: Leaf) -> Option<Option<Value>> {
        self.reactive.driven_by(l, ProducerId::READING).then(|| self.unread(Key::Leaf(l)))
    }

    /// The text's values, and what the constraints make of them from where the document has things: not from what was shown before.
    fn lay(&mut self, leaves: BTreeMap<Leaf, Value>) {
        if self.gesture.is_none() && self.reactive.published_by(ProducerId::READING) != leaves {
            self.reactive.clear_live_solve(Tree::of(&self.docs));
        }
        self.program_event();
        self.reactive.publish(Tree::of(&self.docs), ProducerId::READING, leaves);
        self.settle(crate::SettleMode::Live { clusters: true });
    }

    /// What the constraints come to by this transaction, if a text is read: worked out on a store that is as if no one read. There the programs have not yet
    /// said anything else of what they are given now; those that the text had given something else are as they were before it.
    /// `None`: nothing is read, and it is worked out as ever.
    pub(crate) fn unread_solve(&self, input: &TransactionInput) -> Option<(Vec<Op>, Option<SolverSummary>)> {
        let said = self.reading.as_ref()?.said.clone();
        let mut s = self.scratch();
        s.reactive.due.clear();
        s.stop_reading();
        while let due = std::mem::take(&mut s.reactive.due) && !due.is_empty() {
            let before = said.iter().filter(|(l, _)| due.contains_key(&l.node) && Tree::of(&s.docs).is_live(l.node));
            let before: BTreeMap<Leaf, Value> = before.filter(|(l, v)| s.reactive.read(Tree::of(&s.docs), **l).as_ref() != Some(v)).map(|(l, v)| (*l, v.clone())).collect();
            if before.is_empty() {
                break;
            }
            s.publish_delta(ProducerId::QUERIES, before, &[]);
        }
        // What a hand holds is solved from where it was held.
        let doc = Tree::of(&self.docs);
        s.fingers = self.fingers.clone();
        for (l, v) in self.reactive.live_solve_preview() {
            if self.clusters.by_node.get(&l.node).is_some_and(|c| s.fingers.iter().any(|f| self.clusters.by_node.get(&f.node) == Some(c))) {
                s.reactive.preview_live_solve(doc, *l, v.clone());
            }
        }
        // As it stands there it has been solved: only what this transaction moves is solved again.
        for c in s.clusters.list.to_vec() {
            s.pose(&c);
        }
        let input = TransactionInput { idempotency_key: None, exact: false, ..input.clone() };
        // What only the text brings in is not there: then nothing is solved.
        let Ok(done) = s.apply_now(input) else { return Some(Default::default()) };
        Some((s.history.past.pop().map(|tx| tx.derived_ops).unwrap_or_default(), done.solver))
    }

    /// Which narrative is read.
    pub fn read_now(&self) -> Option<NodeId> {
        self.reading.as_ref().map(|r| r.narrative)
    }

    /// Where its reader is, or is on the way to, as they count: through how many steps, and how far through the next.
    pub fn read_place(&self, narrative: NodeId) -> Option<(usize, f64)> {
        let r = self.reading.as_ref().filter(|r| r.narrative == narrative)?;
        let p = r.story.place(r.going.as_ref().map_or(&r.at, |(_, to, ..)| to));
        Some((r.story.count(p.n), if r.story.cut(p.n) { 0. } else { p.far.max(0.) }))
    }

    pub fn is_reading(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| r.going.is_some())
    }

    /// The whole of what the text lays over the pages where the reader is: first their times, for the clips are what some of it lies over, then the values.
    pub(crate) fn show_reading(&mut self) {
        let Some(laid) = self.times_read() else { return };
        self.lay_times(laid);
        self.lay(self.leaves_read());
    }

    /// What the text says and what was tried over it, from what lies beneath now, and the clocks of the pages it drives.
    fn leaves_read(&self) -> BTreeMap<Leaf, Value> {
        let r = self.reading.as_ref().expect("it is read");
        let doc = Tree::of(&self.docs);
        let (mut leaves, at) = (BTreeMap::new(), r.place());
        for key in r.story.of.keys().chain(r.tried.iter().flat_map(|t| t.values.keys())) {
            if let Key::Leaf(l) = *key && doc.is_live(l.node) && !leaves.contains_key(&l) {
                leaves.extend(r.story.worth(*key, at, r.last(*key), &|| self.unread(*key)).map(|v| (l, v)));
            }
        }
        for (&p, &t) in &self.laid {
            if let Some(c) = self.clock_of(p) {
                leaves.insert(Leaf { node: c, path: clock("t") }, Value::Number(t));
                leaves.insert(Leaf { node: c, path: clock("playing") }, Value::Bool(r.plays.contains(&p)));
            }
        }
        leaves
    }

    /// Whoever changes what a text lies over shows the text again: after each call, what is shown is what it comes to now.
    #[cfg(feature = "differential")]
    pub(crate) fn check_reading(&self, after: &str) {
        if self.reading.is_some() && !self.batch {
            assert_eq!(Some(&self.laid), self.times_read().as_ref(), "the times are as before `{after}`");
            assert_eq!(self.reactive.published_by(ProducerId::READING), self.leaves_read(), "the text is laid as before `{after}`");
        }
    }

    /// The time of each page the text drives, where the reader is.
    fn times_read(&self) -> Option<BTreeMap<NodeId, f64>> {
        let r = self.reading.as_ref()?;
        let doc = Tree::of(&self.docs);
        // A ruler that is dragged now says it itself.
        let hand = |p: NodeId| self.clock_of(p).and_then(|c| self.reactive.gesture_preview().get(&Leaf { node: c, path: clock("t") })?.as_f64());
        let (mut laid, mut todo) = (BTreeMap::new(), Vec::new());
        // The pages in the order the text drives them.
        for key in r.story.changes.iter().map(|c| c.key).chain(r.tried.iter().flat_map(|t| t.values.keys().copied())) {
            if let Key::Time(p) = key && doc.is_live(p) && !laid.contains_key(&p) && let Some(t) = hand(p).or_else(|| self.seen(r, key, r.place())?.as_f64()) {
                laid.insert(p, t);
                todo.push(p);
            }
        }
        // What a page shows goes with it, but for what has a time of its own here.
        todo.reverse();
        while let Some(p) = todo.pop() {
            for q in self.embed_topology.shows(p) {
                if !laid.contains_key(&q) {
                    laid.insert(q, hand(q).unwrap_or(laid[&p]));
                    todo.push(q);
                }
            }
        }
        Some(laid)
    }

    /// The pages stand at these times and not at their own.
    fn lay_times(&mut self, laid: BTreeMap<NodeId, f64>) {
        let was = std::mem::replace(&mut self.laid, laid);
        let own = |p: &NodeId| self.times.get(p).copied().unwrap_or(0.);
        let moved: Vec<NodeId> = was.keys().chain(self.laid.keys()).copied().collect::<BTreeSet<_>>().into_iter().filter(|p| was.get(p).copied().unwrap_or_else(|| own(p)) != self.playhead(*p)).collect();
        if !moved.is_empty() {
            self.program_event();
            self.playhead_epoch += 1;
            self.resample_running(Some(&moved));
            self.settle(crate::SettleMode::Live { clusters: true });
        }
    }

    /// Whether the text says what time it is on `page`.
    pub fn time_is_read(&self, page: NodeId) -> bool {
        self.laid.contains_key(&page)
    }

    /// Someone put `page` at `t` while the text says its time, or it plays (`motor`).
    pub(crate) fn try_time(&mut self, page: NodeId, t: f64, motor: bool) {
        let Some(r) = self.reading.as_mut() else { return };
        let key = Key::Time(page);
        match r.tried.iter_mut().rfind(|l| l.values.contains_key(&key)).filter(|l| motor && l.motor) {
            Some(last) => *last.values.get_mut(&key).expect("it has it") = Value::Number(t),
            None => self.tried_now([(key, Value::Number(t))].into(), motor),
        }
        self.show_reading();
    }

    fn tried_now(&mut self, values: BTreeMap<Key, Value>, motor: bool) {
        let Some(r) = &self.reading else { return };
        let (over, at) = (self.over(&r.story, r.place(), &r.tried, &values), r.at.clone());
        self.reading.as_mut().expect("read").tried.push(Tried { at, values, over, motor, fresh: !motor });
    }

    /// What `story` has set at `at` of these, or of what was `tried` and any of them were part of.
    fn over(&self, story: &Story, at: Place, tried: &[Tried], values: &BTreeMap<Key, Value>) -> BTreeSet<Key> {
        let mut over: BTreeSet<Key> = tried.iter().filter(|t| values.keys().any(|k| t.values.contains_key(k))).flat_map(|t| t.over.iter().copied()).collect();
        for k in values.keys() {
            match k {
                Key::Leaf(_) => over.extend(story.sets(*k, at).then_some(*k)),
                // Its own, or that of a page it is shown from.
                Key::Time(p) => over.extend(story.of.keys().filter(|k| matches!(k, Key::Time(q) if q == p || self.embed_topology.shown_from(*q).contains(p)))),
            }
        }
        over
    }

    /// Let `page` play from where the text has it or from `t`, or hold it there.
    pub(crate) fn play_read(&mut self, page: NodeId, on: bool, from: Option<f64>) {
        let t = from.unwrap_or_else(|| self.playhead(page));
        let Some(r) = self.reading.as_mut() else { return };
        if (if on { r.plays.insert(page) } else { r.plays.remove(&page) }) || from.is_some() {
            self.try_time(page, t, true);
        }
    }

    /// For an action that begins now and ends later.
    pub(crate) fn began(&self) -> Option<Began> {
        self.reading.as_ref().map(|r| Began { read: r.clone(), pages: self.laid.keys().copied().collect(), over: BTreeSet::new() })
    }

    /// For what is still to come of an action that was tried just now: it is tried too.
    pub(crate) fn began_tried(&self) -> Option<Began> {
        self.began().map(|b| Began { over: b.read.tried.last().map(|t| t.over.clone()).unwrap_or_default(), ..b })
    }

    /// Whether an action that began then is tried, if it changes these.
    pub(crate) fn is_said(&self, b: &Began, leaves: impl Iterator<Item = Leaf>) -> bool {
        !self.over(&b.read.story, b.read.place(), &b.read.tried, &leaves.map(|l| (Key::Leaf(l), Value::Bool(true))).collect()).is_empty()
    }

    /// What a person changes in one action, before any of it is written. Where the text has set any of these, all of it is tried and nothing is
    /// written: whether that is so.
    pub fn try_values(&mut self, values: impl IntoIterator<Item = (Leaf, Value)>) -> bool {
        self.try_since(self.began(), values)
    }

    /// `try_values`, of an action that began then. If that text is no longer read, or the reader is where it would not be seen, nothing comes of it.
    pub(crate) fn try_since(&mut self, began: Option<Began>, values: impl IntoIterator<Item = (Leaf, Value)>) -> bool {
        let Some(b) = began else { return false };
        let clocks: BTreeMap<NodeId, NodeId> = b.pages.iter().filter_map(|&p| Some((self.clock_of(p)?, p))).collect();
        let key = |l: Leaf| match clocks.get(&l.node) {
            Some(&p) if l.path == clock("t") => Some(Key::Time(p)),
            _ => (!l.node.is_session()).then_some(Key::Leaf(l)),
        };
        let values: BTreeMap<Key, Value> = values.into_iter().filter_map(|(l, v)| Some((key(l)?, v))).collect();
        let mut over = self.over(&b.read.story, b.read.place(), &b.read.tried, &values);
        over.extend(b.over);
        if over.is_empty() {
            return false;
        }
        self.program_event();
        self.edited(values.keys().filter_map(|k| match k { Key::Leaf(l) => Some(*l), _ => None }).collect::<Vec<_>>().into_iter());
        if let Some(r) = self.reading.as_mut().filter(|r| r.run == b.read.run) {
            r.tried.push(Tried { at: b.read.at, values, over, motor: false, fresh: true });
            r.settle();
        }
        self.show_reading();
        true
    }

    /// `try_values`, of ops that would do nothing but write values, and could. To take a formula away is more than that.
    pub(crate) fn tries(&mut self, ops: &[Op]) -> bool {
        if self.reading.is_none() {
            return false;
        }
        let doc = Tree::of(&self.docs);
        let value = |op: &Op| match op {
            Op::Set { id, path, slot: Slot::Const(v) } if doc.leaf(*id, *path).is_some_and(|s| s.expr().is_none()) => Some((Leaf { node: *id, path: *path }, v.clone())),
            _ => None,
        };
        let Some(values) = ops.iter().map(value).collect::<Option<Vec<_>>>() else { return false };
        let version = self.docs.authored.version();
        self.docs.begin();
        let good = ops.iter().enumerate().all(|(i, op)| crate::op::apply_op(&mut self.docs, i, op, version).is_ok());
        self.docs.rollback();
        good && self.try_values(values)
    }

    pub fn can_untry(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| r.tried.iter().any(|t| t.fresh))
    }

    /// Take back what was tried last, if nothing was saved since, with what a page that played went on to from there. Undo asks this first.
    pub fn untry(&mut self) -> bool {
        let Some((r, i)) = self.reading.as_mut().and_then(|r| { let i = r.tried.iter().rposition(|t| t.fresh)?; Some((r, i)) }) else { return false };
        let last = r.tried.remove(i);
        let mut n = 0..;
        r.tried.retain(|t| n.next() < Some(i) || !(t.motor && t.values.keys().any(|k| last.values.contains_key(k))));
        r.settle();
        self.show_reading();
        true
    }

    /// What is being read, a frame on.
    pub(crate) fn advance_reading(&mut self, now: f64) {
        let Some(r) = self.reading.as_mut() else { return };
        let Some((from, to, secs, began)) = r.going.as_mut() else { return };
        let u = ((now - *began.get_or_insert(now)) / *secs).clamp(0., 1.);
        let (a, b) = (r.story.along(r.story.place(from)), r.story.along(r.story.place(to)));
        r.at = if u >= 1. { to.clone() } else { r.story.at(r.story.there(a + (b - a) * u)) };
        if u >= 1. {
            r.going = None;
        }
        r.settle();
        self.show_reading();
    }

    /// A person here saved something, or did it again: that is what they did last.
    pub(crate) fn saved_reading(&mut self) {
        self.reading.iter_mut().flat_map(|r| &mut r.tried).for_each(|t| t.fresh = false);
    }

    /// A transaction did this, within it.
    pub(crate) fn note_reading<'a>(&mut self, mut ops: impl Iterator<Item = &'a Op>) {
        let Some(r) = self.reading.as_mut() else { return };
        r.stale |= ops.any(|op| touched(op).into_iter().flatten().any(|n| r.story.reads.contains(&n)));
    }

    /// The transaction has closed, or the last of a batch. If the text that is read was made of any of it, it is made again, and the reader stays where they
    /// were in it; and what lies beneath it may be another.
    pub(crate) fn read_again(&mut self) {
        let Some(r) = self.reading.as_mut().filter(|_| !self.batch) else { return };
        if std::mem::take(&mut r.stale) {
            let doc = Tree::of(&self.docs);
            if !doc.is_live(r.narrative) {
                return self.stop_reading();
            }
            let new = story(doc, r.narrative);
            // On its way to a step that is still there, it goes on from where it is, in the time that is left.
            let along = |at: &At| r.story.along(r.story.place(at));
            r.going = r.going.take().filter(|(_, to, ..)| to.step.is_some_and(|s| new.spans.contains_key(&s)) && new.place(&r.at) < new.place(to)).map(|(from, to, secs, _)| {
                let left = (along(&to) - along(&r.at)) / (along(&to) - along(&from)).max(1e-9);
                (r.at.clone(), to, secs * left, None)
            });
            r.story = Arc::new(new);
            r.settle();
        }
        self.show_reading();
    }
}

impl Reading {
    /// What was tried last of `key`, and where.
    fn last(&self, key: Key) -> Option<(Place, &Value)> {
        self.tried.iter().rev().find_map(|t| Some((self.story.place(&t.at), t.values.get(&key)?)))
    }

    fn place(&self) -> Place {
        self.story.place(&self.at)
    }

    /// What was tried and is not seen here any more, or lies over nothing that the text sets, is let go of, whole.
    fn settle(&mut self) {
        let (story, at) = (&self.story, self.place());
        self.tried.retain(|t| story.holds(t, at) && t.over.iter().any(|k| story.sets(*k, story.place(&t.at))));
        let tried = &self.tried;
        self.plays.retain(|p| tried.iter().any(|t| t.values.contains_key(&Key::Time(*p))));
    }
}

fn clock(field: &'static str) -> LeafPath {
    LeafPath { facet: FacetKind::Clock, field: field }
}
