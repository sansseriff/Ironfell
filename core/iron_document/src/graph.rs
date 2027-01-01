//! The reactive graph: bound leaves, the engine's own computations, and
//! what they read, as cells joined by direct links
//! (plans/specs/one-graph.md §2).
//!
//! Every cell knows who reads it and what it reads, by number, so a change
//! goes straight to its readers and nothing is looked up, sorted or
//! collected beforehand. A cell stands higher than all it reads. A pass
//! runs what is queued from the lowest height up, so a diamond evaluates
//! each cell once, and a value that comes out the same wakes nobody. After
//! FSharp.Data.Adaptive, Solid 2 and Jane Street's Incremental.
//!
//! The graph also holds the *gesture overlay*: values previewed during a
//! drag, read in place of authored constants by every evaluation, and turned
//! into one transaction on commit. This is doc 04 §3.5's coalescing buffer
//! living in the store, so the manipulation loop never leaves the process
//! (doc 02 invariant 8).
//!
//! What a formula reads is what its text names (`Expr::deps`), with one
//! exception: a **tracked read**, `deref(node, 'facet.field')`, whose target
//! is a value (plans/specs/reactivity.md §2). A formula that holds one, and
//! every rule of the engine, finds its reads by running, and they are its
//! links until it runs again. Heights follow the links up and down. A read
//! that would close a loop is never linked: it is an error on the cell that
//! made it, tried again whenever any link goes.

use crate::expr::{Expr, Leaf};
use crate::facet::FacetKind;
use crate::small_set::SmallSet;
use crate::value::Slot;
use crate::value::Value;
use crate::{NodeId, Tree};
use crate::tables::HashMap;
use std::collections::{BTreeMap, BTreeSet};

/// Who publishes a runtime signal. Three producers are built in; a host
/// registers more through `Store::register_producer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProducerId(pub u32);

impl ProducerId {
    /// Clips sampled at the playhead (`time.rs`).
    pub const CLIPS: ProducerId = ProducerId(0);
    /// The across/through network's solution (`Store::resolve_physics`).
    pub const NETWORK: ProducerId = ProducerId(1);
    /// Where groups' layouts place their children (`layout.rs`).
    pub const LAYOUT: ProducerId = ProducerId(2);
    /// Component state machines' channels (`machine.rs`).
    pub const MACHINES: ProducerId = ProducerId(3);
    /// Colour tokens' values for the theme in use (palette.rs).
    pub const THEME: ProducerId = ProducerId(4);
    /// Repeat items' values and indices (`Store::settle_repeats`).
    pub const ITEMS: ProducerId = ProducerId(5);
    /// Session state cells (`let.keep = session`; `Store::set_state`).
    pub const STATE: ProducerId = ProducerId(6);
    /// What is selected, on nodes that ask (`selection` facet).
    pub const SELECTION: ProducerId = ProducerId(7);
    /// The first id a host producer receives.
    /// Traces and accumulators (step.rs).
    pub const STEPS: ProducerId = ProducerId(8);
    /// Queries' status and answers (query.rs).
    pub const QUERIES: ProducerId = ProducerId(9);
    /// Items entering and leaving (`Store::advance_presence`).
    pub const PRESENCE: ProducerId = ProducerId(10);
    /// What the last drag or wheel event carried, on its `on` nodes.
    pub const EVENTS: ProducerId = ProducerId(11);
    /// What code models say of the shapes they draw (drawn.rs).
    pub const PROGRAMS: ProducerId = ProducerId(12);
    /// What reading a narrative changes (reading.rs).
    pub const READING: ProducerId = ProducerId(13);
    pub const FIRST_HOST: ProducerId = ProducerId(14);
}

/// Which of two producers asking for one leaf drives it: the lower rank
/// (DS-10a, a fixed order instead of whichever asked first). What the
/// document's structure decides comes first: layout (decided by the user:
/// a laid-out child stays in its stack, and a clip on it waits), then the
/// network and items; then what runs in time; then hosts, in the
/// order they registered. A producer added here takes a rank on purpose,
/// not by its id.
fn rank(p: ProducerId) -> (u8, u32) {
    let r = match p {
        ProducerId::LAYOUT => 0,
        ProducerId::NETWORK => 1,
        ProducerId::ITEMS => 2,
        ProducerId::SELECTION => 3,
        ProducerId::THEME => 4,
        ProducerId::MACHINES => 5,
        ProducerId::STEPS => 6,
        ProducerId::PRESENCE => 7,
        // Who reads is told what a page does by the text, over its clips and what was pressed on it.
        ProducerId::READING => 8,
        ProducerId::STATE => 9,
        ProducerId::CLIPS => 10,
        ProducerId::QUERIES => 11,
        ProducerId::EVENTS => 12,
        _ => return (13, p.0),
    };
    (r, 0)
}

/// One published value, and who published it.
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub value: Value,
    pub producer: ProducerId,
}

/// A cell of the graph (reactive-engine.md §5.1; handoff §4.10): what the
/// pass queues, orders by height, and rests with its owner. A `Leaf` cell
/// is a Formula, a binding's expression on that leaf (`BoundNode`); a
/// `Native` cell is an engine computation (`Native`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CellId {
    Leaf(Leaf),
    Native(NativeKey),
}

impl CellId {
    /// The node the cell belongs to.
    pub fn node(self) -> NodeId {
        match self {
            CellId::Leaf(l) => l.node,
            CellId::Native(k) => k.node(),
        }
    }
}

/// What a native cell computes for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NativeKey {
    /// An island of the across/through network, by its lowest unknown.
    Island(Leaf),
    /// The layout of a structural root (`layout::make_root`).
    Layout(NodeId),
    /// The parts pinned in resized pictures (`layout::constrained_of`) not
    /// held by any layout root, scoped to one top-level root.
    Pins(NodeId),
    /// A drawn repeat or conditional: what its items are settled from
    /// (`Store::settle_repeats`).
    Repeat(NodeId),
    /// One structural candidate component of constraints and implied mates,
    /// by its lowest constraint or connection id (`solve::ComponentNative`).
    Component(NodeId),
    /// One effective constraint cluster watcher, by its lowest constraint
    /// (`solve::ClusterNative`).
    Cluster(NodeId),
    /// A native for the graph's own tests.
    #[cfg(test)]
    Test(NodeId, u32),
}

impl NativeKey {
    pub(crate) fn node(self) -> NodeId {
        match self {
            NativeKey::Island(l) => l.node,
            NativeKey::Layout(n) | NativeKey::Pins(n) | NativeKey::Repeat(n) | NativeKey::Component(n) | NativeKey::Cluster(n) => n,
            #[cfg(test)]
            NativeKey::Test(n, _) => n,
        }
    }
}

/// An engine computation in the graph (handoff §4.10): it reads values
/// through a `Cx`, which tracks every read, and writes its outputs as
/// claims in the runtime layer under its producer, inside the pass, with
/// `publish`'s rules. Its output set is fixed when it is made: a value
/// change never adds a leaf it writes.
pub(crate) trait Native: Send + Sync + std::fmt::Debug {
    fn producer(&self) -> ProducerId;
    /// Every leaf it may write.
    fn outputs(&self) -> &BTreeSet<Leaf>;
    fn compute(&self, cx: &mut Cx<'_>) -> Result<BTreeMap<Leaf, Value>, Failure>;
    /// For the store to tell whether a native it would make is the one it
    /// has (`native`).
    fn as_any(&self) -> &dyn std::any::Any;
    /// Whether it reads the tree through a recording one, and runs again
    /// when a key it recorded is touched, with no rule to prime it
    /// (engine.md §3.2).
    fn keyed(&self) -> bool {
        false
    }
    /// Whether this native carries history and may read `Cx::previous()` as a
    /// warm start (engine.md §3.5).
    fn history(&self) -> bool {
        false
    }
}

/// Graph wiring queries, implemented directly by `Reactive` and with
/// `Key::Wiring` recording by `Cx` (engine.md §3.2).
pub(crate) trait Wiring {
    fn is_bound(&self, leaf: Leaf) -> bool;
    fn is_driven(&self, leaf: Leaf) -> bool;
    fn transitive_deps(&self, leaf: Leaf) -> BTreeSet<Leaf>;
}

/// Why a native gave no result.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Failure {
    /// Its outputs fail, and what reads them: "depends on …".
    Error(String),
    /// Its claims stand as they were (a solve that did not converge); the
    /// reason is a problem on the native.
    KeepLast(String),
}

/// Something a native consults that is not a leaf (handoff §4.10): the
/// store sets it, and the natives that read it run again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InputKey {
    /// The text engine's font generation: text measures again when a font
    /// arrives.
    Fonts,
    /// The container laid out in a previewed order (`layout::Preview`).
    LayoutPreview,
    /// The contexts library, when the document has contexts of its own.
    Contexts,
}

/// An input's value, or a native's side output, shared and immutable.
#[derive(Clone)]
pub(crate) struct Held(pub std::sync::Arc<dyn std::any::Any + Send + Sync>);

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Held(..)")
    }
}

/// What a rule read: the leaves that have cells, and those that have none
/// yet.
#[derive(Default)]
struct Seen {
    cells: Vec<u32>,
    fresh: Vec<Leaf>,
}

/// What a native reads through: every read is recorded.
pub(crate) struct Cx<'a> {
    doc: Tree<'a>,
    graph: &'a Reactive,
    me: u32,
    producer: ProducerId,
    /// Marks the leaves this run has read (`LeafCell::seen`).
    run: u32,
    reads: std::cell::RefCell<Seen>,
    base: std::cell::RefCell<Seen>,
    inputs: std::cell::RefCell<Vec<InputKey>>,
    /// Leaves to report changed with no change of value (`Reactive::mark`).
    marks: std::cell::RefCell<Vec<Leaf>>,
    /// What it hands the store beside its claims (a table's grid).
    extra: std::cell::RefCell<Option<Held>>,
    /// Whether it reads through a recording tree (`Native::keyed`), and
    /// what that noted.
    keyed: bool,
    keys: crate::structure::Recorder,
}

impl Cx<'_> {
    /// A leaf's node read for its existence: what a leaf read depends on
    /// beyond the leaf (it may come into being), for a keyed native.
    fn note_leaf(&self, leaf: Leaf) {
        if self.keyed {
            let mut keys = self.keys.borrow_mut();
            // A node's leaves are read one after another: note it once.
            if keys.last() == Some(&crate::structure::Key::FacetSet(leaf.node)) {
                return;
            }
            keys.push(crate::structure::Key::Node(leaf.node));
            keys.push(crate::structure::Key::FacetSet(leaf.node));
        }
    }

    fn record(&self, leaf: Leaf, at: Option<u32>, lane: Lane) {
        let mut seen = if lane == Lane::Above { &self.reads } else { &self.base }.borrow_mut();
        match at {
            Some(l) => {
                let s = &self.graph.leaf(l).seen[lane as usize];
                if s.get() != self.run {
                    s.set(self.run);
                    seen.cells.push(l);
                }
            }
            None => {
                if seen.fresh.last() != Some(&leaf) {
                    seen.fresh.push(leaf);
                }
            }
        }
    }

    /// A leaf as any reader sees it. One this native owns reads beneath
    /// its own claim: the authored constant, or the facet's default (as
    /// `layout::base` reads), recorded apart so that it is no cycle.
    pub fn read(&self, leaf: Leaf) -> Option<Value> {
        self.note_leaf(leaf);
        let at = self.graph.find(leaf);
        if let Some(l) = at {
            let x = self.graph.leaf(l);
            if x.owner == self.me && x.formula.is_none() {
                // Beneath its own claim; where it holds none, the leaf reads
                // as it would without this native (an overlay, a constant).
                self.record(leaf, at, Lane::Beneath);
                return if x.by == Some(self.producer) { beneath(self.doc, leaf) } else { self.graph.shown(self.doc, l) };
            }
        }
        self.record(leaf, at, Lane::Above);
        match at {
            Some(l) => self.graph.known(self.doc, l),
            None => stored(self.doc, leaf),
        }
    }

    /// A leaf's authored constant, or its facet's default, beneath every
    /// claim and binding; tracked, so a change of it runs this again.
    pub fn constant(&self, leaf: Leaf) -> Option<Value> {
        self.note_leaf(leaf);
        self.record(leaf, self.graph.find(leaf), Lane::Beneath);
        beneath(self.doc, leaf)
    }

    /// The tree it reads: a recording one for a keyed native, so what it
    /// reads of structure runs it again when written (engine.md §3.2).
    pub fn tree(&self) -> Tree<'_> {
        if self.keyed { self.doc.recording(&self.keys) } else { self.doc }
    }

    /// Where a layout is taking `leaf`, if it is on its way.
    fn target(&self, leaf: Leaf) -> Option<Value> {
        let g = self.graph.glide.as_ref()?;
        self.graph.driven_by(leaf, ProducerId::LAYOUT).then(|| g.targets.get(&leaf).cloned()).flatten()
    }

    /// `leaf` as it settles (`Reactive::settled`), read and tracked.
    pub fn settled(&self, leaf: Leaf) -> Option<Value> {
        let v = self.read(leaf);
        self.target(leaf).or(v)
    }

    /// What this native last wrote on `leaf`, if it holds it: a warm start
    /// (engine.md §3.5), allowed only on natives that declare `history()`.
    pub fn previous(&self, leaf: Leaf) -> Option<Value> {
        let r = self.graph.rule(self.me);
        debug_assert!(r.rule.history(), "{:?} called previous() without declaring history()", r.key);
        self.graph.signal(leaf).filter(|s| s.producer == self.producer).map(|s| s.value)
    }

    /// An input's value, if the store set one; tracked.
    pub fn input<T: 'static>(&self, key: InputKey) -> Option<&T> {
        let mut inputs = self.inputs.borrow_mut();
        if !inputs.contains(&key) {
            inputs.push(key);
        }
        self.graph.inputs.get(&key).and_then(|h| h.0.downcast_ref::<T>())
    }

    /// Report `leaf` changed with no change of value, once this run is kept.
    pub fn mark(&self, leaf: Leaf) {
        self.marks.borrow_mut().push(leaf);
    }

    /// What it handed the store at its last run.
    pub fn previous_extra<T: 'static>(&self) -> Option<&T> {
        self.graph.rule(self.me).extra.as_ref().and_then(|h| h.0.downcast_ref::<T>())
    }

    /// Hand the store `extra` beside its claims.
    pub fn set_extra(&self, extra: std::sync::Arc<dyn std::any::Any + Send + Sync>) {
        *self.extra.borrow_mut() = Some(Held(extra));
    }
}

impl Wiring for Cx<'_> {
    fn is_bound(&self, leaf: Leaf) -> bool {
        self.keys.borrow_mut().push(crate::structure::Key::Wiring(leaf));
        self.graph.is_bound(leaf)
    }

    fn is_driven(&self, leaf: Leaf) -> bool {
        self.keys.borrow_mut().push(crate::structure::Key::Wiring(leaf));
        self.graph.is_driven(leaf)
    }

    fn transitive_deps(&self, leaf: Leaf) -> BTreeSet<Leaf> {
        let out = self.graph.transitive_deps(leaf);
        self.keys.borrow_mut().extend(out.iter().chain([&leaf]).map(|l| crate::structure::Key::Wiring(*l)));
        out
    }
}

impl Wiring for Reactive {
    fn is_bound(&self, leaf: Leaf) -> bool {
        Reactive::is_bound(self, leaf)
    }

    fn is_driven(&self, leaf: Leaf) -> bool {
        Reactive::is_driven(self, leaf)
    }

    fn transitive_deps(&self, leaf: Leaf) -> BTreeSet<Leaf> {
        Reactive::transitive_deps(self, leaf)
    }
}

/// Layout reads through a native's `Cx` as through the store, every value
/// tracked (handoff §4.10, RE-5.4).
impl crate::reads::Reads for Cx<'_> {
    fn tree(&self) -> Tree<'_> {
        Cx::tree(self)
    }
    fn resolved(&self, id: NodeId, path: crate::facet::LeafPath) -> Option<Value> {
        let leaf = Leaf { node: id, path };
        let v = self.read(leaf);
        // Another layout's placement as it targets, not as it is drawn
        // mid-glide: a layout reads where its neighbours are going.
        if self.graph.glide.is_some() && self.graph.find(leaf).is_none_or(|l| self.graph.leaf(l).owner != self.me) {
            return self.target(leaf).or(v);
        }
        v
    }
    fn layout_base(&self, id: NodeId, path: crate::facet::LeafPath) -> Option<Value> {
        let leaf = Leaf { node: id, path };
        if self.graph.driven_by(leaf, ProducerId::LAYOUT) { self.constant(leaf) } else { self.read(leaf) }
    }
    fn layout_preview(&self) -> Option<&crate::layout::Preview> {
        self.input::<crate::layout::Preview>(InputKey::LayoutPreview)
    }
    fn constant(&self, id: NodeId, path: crate::facet::LeafPath) -> Option<Value> {
        Cx::constant(self, Leaf { node: id, path })
    }
}

/// Glides (reactive-engine handoff §4.10, RE-5.4): where layout's
/// placements are drawn while a declared transition runs. A layout native's
/// claim starts a transition for each node whose target moved and then
/// claims the eased place, so what reads it sees what is drawn, as when the
/// store eased layout's values before publishing them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Glide {
    /// The host's clock, seconds.
    pub clock: f64,
    /// What each node may glide by (milliseconds, easing), as its
    /// placement's context declares; the store keeps it current.
    pub specs: BTreeMap<NodeId, (f64, &'static str)>,
    /// A dragged item floating at the pointer: it does not ease.
    pub floating: Option<NodeId>,
    /// Where layout last put each placement.
    targets: BTreeMap<Leaf, Value>,
    /// The target leaves recorded for each layout native, so replacing or
    /// dropping one updates `targets` in O(|native|) instead of sweeping the
    /// whole map.
    targets_by: BTreeMap<NativeKey, Vec<Leaf>>,
    anims: BTreeMap<NodeId, Anim>,
}

#[derive(Clone, Debug)]
struct Anim {
    from: [f64; 2],
    to: [f64; 2],
    t0: f64,
    ms: f64,
    ease: &'static str,
}

fn xy() -> (crate::facet::LeafPath, crate::facet::LeafPath) {
    ("transform2d.x".parse().expect("declared leaf"), "transform2d.y".parse().expect("declared leaf"))
}

impl Glide {
    pub(crate) fn new(clock: f64, floating: Option<NodeId>) -> Glide {
        Glide { clock, floating, ..Default::default() }
    }

    /// Put each node of `values` in flight where its transition has got to;
    /// drop the finished ones.
    fn apply(&mut self, values: &mut BTreeMap<Leaf, Value>, only: &dyn Fn(NodeId) -> bool) {
        let (xp, yp) = xy();
        let clock = self.clock;
        self.anims.retain(|&node, a| {
            if !only(node) {
                return true;
            }
            let u = ((clock - a.t0) * 1000.0 / a.ms).clamp(0.0, 1.0);
            if u >= 1.0 {
                return false;
            }
            let name = match a.ease {
                "in" => "ease_in",
                "out" => "ease_out",
                "in_out" => "ease_in_out",
                _ => "linear",
            };
            let e = crate::time::ease(name, u);
            values.insert(Leaf { node, path: xp }, Value::Number(a.from[0] + (a.to[0] - a.from[0]) * e));
            values.insert(Leaf { node, path: yp }, Value::Number(a.from[1] + (a.to[1] - a.from[1]) * e));
            true
        });
    }
}

/// A leaf beneath every claim and binding: its authored constant, or its
/// facet's default when the node lacks it.
fn beneath(doc: Tree<'_>, leaf: Leaf) -> Option<Value> {
    doc.live(leaf.node)?;
    if let Some(slot) = doc.solve_leaf(leaf) {
        return slot.constant().cloned();
    }
    match doc.leaf(leaf.node, leaf.path) {
        Some(slot) => slot.constant().cloned(),
        None => leaf.path.facet.default_facet().get(leaf.path.field).and_then(|s| s.constant().cloned()),
    }
}

/// The failed bindings, by leaf, with why ([`Reactive::errors`]). Reads go
/// to the map; every write that changes it takes a new `revision` from one
/// counter for the whole process, so two stores never share a revision and a
/// host that compares revisions notices a reload as well as an edit.
#[derive(Clone, Debug, Default)]
pub struct Errors {
    map: BTreeMap<Leaf, String>,
    /// Index only failing bindings. A healthy repeat can have thousands of copies.
    by_row: BTreeMap<NodeId, BTreeSet<Leaf>>,
    revision: u64,
}

static ERRORS_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Errors {
    /// Changes whenever the set or a message changes; 0 for a set never written.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        self.revision = ERRORS_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub(crate) fn on_row(&self, id: NodeId) -> impl Iterator<Item = (Leaf, &str)> {
        self.by_row.get(&id).into_iter().flatten().map(|&l| (l, self.map[&l].as_str()))
    }

    pub fn insert(&mut self, leaf: Leaf, message: String) -> Option<String> {
        let old = self.map.insert(leaf, message);
        if old.is_none() {
            self.by_row.entry(crate::expand::row(leaf.node)).or_default().insert(leaf);
        }
        if old.as_ref() != self.map.get(&leaf) {
            self.touch();
        }
        old
    }

    pub fn remove(&mut self, leaf: &Leaf) -> Option<String> {
        let old = self.map.remove(leaf);
        if old.is_some() {
            let row = crate::expand::row(leaf.node);
            let leaves = self.by_row.get_mut(&row).unwrap();
            leaves.remove(leaf);
            if leaves.is_empty() { self.by_row.remove(&row); }
            self.touch();
        }
        old
    }
}

impl std::ops::Deref for Errors {
    type Target = BTreeMap<Leaf, String>;
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl<'a> IntoIterator for &'a Errors {
    type Item = (&'a Leaf, &'a String);
    type IntoIter = std::collections::btree_map::Iter<'a, Leaf, String>;
    fn into_iter(self) -> Self::IntoIter {
        self.map.iter()
    }
}

pub(crate) mod frame_trace;
mod shown;

/// The unneeded cells read from outside the graph since the store last
/// took them, and how deep the store is in code whose reads it records.
/// Behind a lock because `read` takes `&self` and the store is shared
/// across threads.
#[derive(Debug, Default)]
struct Escaped {
    /// Each with whether its value was old when read: a stale cell is
    /// upstream of it.
    read: std::sync::Mutex<BTreeMap<Leaf, bool>>,
    depth: std::sync::atomic::AtomicUsize,
    /// While something asks (`Store::current`): every node it read, resting
    /// or not, so the store brings their resting owners up to date.
    asked: std::sync::Mutex<BTreeSet<NodeId>>,
    asking: std::sync::atomic::AtomicUsize,
}

impl Clone for Escaped {
    fn clone(&self) -> Self {
        let n = |a: &std::sync::atomic::AtomicUsize| std::sync::atomic::AtomicUsize::new(a.load(std::sync::atomic::Ordering::Relaxed));
        Self { read: std::sync::Mutex::new(self.read.lock().expect("escaped lock").clone()), depth: n(&self.depth), asked: std::sync::Mutex::new(self.asked.lock().expect("asked lock").clone()), asking: n(&self.asking) }
    }
}

/// For the picture of the graph's inside (`shown.rs`, `map/`): what it does, one thing after another. It is in no build but the tests'.
macro_rules! told {
    ($g:expr, $what:literal, $c:expr, $n:expr) => {{
        #[cfg(test)]
        $g.said.push(($what, $c, $n as u32));
    }};
}

/// No cell.
const NONE: u32 = u32::MAX;

/// A cell's reading of a leaf: the leaf's cell, and the reader's place in
/// that leaf's list. `at` is `NONE` while the link would close a loop.
#[derive(Clone, Copy, Debug)]
struct In {
    cell: u32,
    at: u32,
    /// What a program is told of its own box: it carries need and says when
    /// it is another, but makes no height, and so no loop.
    loose: bool,
}

/// The other end: who reads, and which of its inputs this is.
#[derive(Clone, Copy, Debug)]
struct Out {
    cell: u32,
    slot: u32,
    loose: bool,
}

/// Which of a cell's lists a link is in: what it reads as any reader does,
/// or what a rule reads beneath its own claim, which orders nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lane {
    Above,
    Beneath,
}

const QUEUED: u32 = 1;
/// No demand reaches it (engine spec §4.1): marked when what it reads
/// changes, not run.
const ASLEEP: u32 = 1 << 1;
/// Asleep, and something it reads directly has changed.
const CHANGED: u32 = 1 << 2;
/// Asleep, and something further up may have changed what it reads.
const MAYBE: u32 = 1 << 3;
/// Failed on a loop, and tried again when a link goes.
const BLOCKED: u32 = 1 << 4;
/// Put off once in this pass, until what waited had run.
const LATER: u32 = 1 << 5;
/// A rule that runs whether or not anything needs it.
const ROOTED: u32 = 1 << 6;
/// The leaf's owner asks for it, holding it or waiting.
const CLAIMED: u32 = 1 << 7;
/// The leaf is in `errors`.
const FAILED: u32 = 1 << 8;
/// The leaf is in a preview.
const PREVIEWED: u32 = 1 << 9;
/// The leaf is in `changed` already, or in `moved`.
const IN_CHANGED: u32 = 1 << 10;
const IN_MOVED: u32 = 1 << 11;

/// Past this many runs in one pass a cell has not settled.
const RUNS: u16 = 100;

/// A number read and written while a rule runs with the graph borrowed.
#[derive(Debug, Default)]
struct Stamp(std::sync::atomic::AtomicU32);

impl Stamp {
    fn get(&self) -> u32 {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
    fn set(&self, v: u32) {
        self.0.store(v, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Clone for Stamp {
    fn clone(&self) -> Self {
        Stamp(std::sync::atomic::AtomicU32::new(self.get()))
    }
}

#[derive(Clone, Debug)]
struct Cell {
    flags: u32,
    /// More than the height of every cell it reads.
    height: u32,
    /// The most programs that stand one behind another beneath it.
    stage: u32,
    /// When it last ran, by `clock`.
    ran: u32,
    /// How often it ran in pass `pass`.
    pass: u32,
    runs: u16,
    /// Marks a walk has been here (`reaches`).
    walk: u32,
    body: Body,
}

#[derive(Clone, Debug)]
enum Body {
    Free,
    Leaf(Box<LeafCell>),
    Rule(Box<RuleCell>),
}

/// A leaf something binds, drives, previews or reads.
#[derive(Clone, Debug)]
struct LeafCell {
    leaf: Leaf,
    /// The formula's last good value, or the claim that holds the leaf.
    value: Option<Value>,
    /// Whose claim `value` is.
    by: Option<ProducerId>,
    formula: Option<Box<Formula>>,
    /// Requests a formula or a higher-ranked producer holds off, by producer.
    waiting: Vec<(ProducerId, Value)>,
    /// What the document stores, once read; forgotten when it is written.
    stored: Option<Option<Value>>,
    /// The rule that may write it.
    owner: u32,
    /// The input of the program whose output it is: what computes it, though
    /// the program itself runs elsewhere (`programs.rs`).
    program: u32,
    readers: Vec<Out>,
    beneath: Vec<Out>,
    /// How many formulas name it, though a loop may keep them from the lists.
    named: u32,
    /// When what a reader sees last changed, by `clock`.
    moved: u32,
    /// The run of a rule that last read it, above and beneath.
    seen: [Stamp; 2],
}

#[derive(Clone, Debug)]
struct Formula {
    /// Shared, so an evaluation borrows it for the price of a count.
    expr: std::sync::Arc<Expr>,
    /// Lazily compiled register bytecode (`plans/specs/formula-vm.md`).
    compiled: crate::vm::EvalCache,
    /// What each `@name` it reads resolved to when it was made.
    ctx: BTreeMap<String, Leaf>,
    /// Whether it finds some of its reads by running (`deref`).
    tracks: bool,
    /// The type its leaf was declared with, which its value is checked
    /// against, and whose arguments `like(…)` reads (`types::declared`).
    declared: Option<Box<(crate::types::Type, NodeId)>>,
    /// How many of `inputs` its text names; the rest are tracked.
    fixed: usize,
    /// For each of those, what it reads inside a record, if it reads no more.
    fields: Vec<Option<crate::expr::Paths>>,
    inputs: Vec<In>,
    /// For the input of a program (`code:js`): its fields, each worked out by
    /// itself.
    program: Option<Box<Input>>,
}

/// What a program reads (plans/specs/crossing.md §2).
#[derive(Clone, Debug)]
pub(crate) struct Input {
    /// `ui` is in two parts, so that a resize does not send the theme.
    pub(crate) fields: Vec<Field>,
    /// The cells of its outputs.
    outs: Vec<u32>,
    /// The fields are others than there were.
    other: bool,
    /// When it last looked at them, by `clock`.
    seen: u32,
}
#[derive(Clone, Debug)]
pub(crate) struct Field {
    pub(crate) name: &'static str,
    expr: Expr,
    compiled: crate::vm::EvalCache,
    /// Which of the formula's inputs it reads.
    slots: Vec<u32>,
    /// The output of another program it is, no more and no less.
    link: Option<(NodeId, &'static str)>,
    pub(crate) value: Option<Value>,
    pub(crate) error: Option<String>,
    /// The first batch that is to have this value.
    pub(crate) batch: u64,
    /// The program's own box: what it is another for, and what it was last
    /// told for, and how often.
    of: (u64, u64),
    told: ((u64, u64), u8),
    /// It is another than was said (`Reactive::capped`).
    kept: bool,
}
/// How often in what follows from one event a program is told its box: once
/// for each program in a chain above it that moves it, and one whose box
/// follows from its own answers, and never rests, ends here.
const BOXES: u8 = 8;

impl Input {
    /// The input `expr` is, whose formula reads `reads`: a field that was in
    /// `old` is still what it was, until it is worked out again.
    fn new(expr: &Expr, reads: &[Leaf], ctx: &BTreeMap<String, Leaf>, mut old: Vec<Field>) -> Input {
        let had: Vec<_> = old.iter().map(|f| f.name).collect();
        let fields: Vec<_> = fields_of_input(expr).into_iter().map(|(name, e)| {
            let mut leaves = e.deps();
            leaves.extend(e.tokens().into_iter().filter_map(|t| ctx.get(&t).copied()));
            let slots = (0..reads.len() as u32).filter(|i| leaves.contains(&reads[*i as usize])).collect();
            let was = old.iter().position(|f| f.name == name).map(|i| old.swap_remove(i));
            let (value, batch) = was.map_or((None, 0), |f| (f.value, f.batch));
            Field { name, link: crate::query::link(e).filter(|_| !name.is_empty()), expr: e.clone(), compiled: Default::default(), slots, value, error: None, batch, of: (0, 0), told: ((0, 0), 0), kept: false }
        }).collect();
        Input { other: !fields.iter().map(|f| f.name).eq(had), fields, outs: Vec::new(), seen: 0 }
    }
    /// All of it as one record.
    fn whole(&self) -> Option<Value> {
        if let [Field { name: "", value, .. }] = &self.fields[..] {
            return value.clone();
        }
        let ui: Vec<_> = self.fields.iter().filter_map(|f| Some((f.name.strip_prefix("_ui.")?, f.value.clone()?))).collect();
        let own = self.fields.iter().filter(|f| !f.name.starts_with("_ui.")).filter_map(|f| Some((f.name, f.value.clone()?)));
        let ui = (!ui.is_empty()).then(|| ("_ui", Value::record("record", ui)));
        Some(Value::record("record", own.chain(ui)))
    }
}
/// Why a part of `v` cannot be told to a program. All of it may be what
/// another program has where it runs (`there`).
fn away(v: &Value, there: bool) -> Option<String> {
    match v {
        Value::Away(a) if there && matches!(**a, crate::value::Away::There { .. }) => None,
        Value::Away(a) => Some(a.to_string()),
        Value::Record { vals, .. } => vals.iter().find_map(|v| away(v, false)),
        Value::List(vals) => vals.iter().find_map(|v| away(v, false)),
        _ => None,
    }
}
/// A leaf of a query, or of a program.
fn output(node: NodeId, field: &'static str) -> Leaf {
    Leaf { node, path: crate::facet::LeafPath { facet: FacetKind::Query, field } }
}

/// The fields of a program's input: of `_ui` its own.
fn fields_of_input(input: &Expr) -> Vec<(&'static str, &Expr)> {
    let Expr::Call(f, args) = input else { return vec![("", input)] };
    if f != "record" || args.len() % 2 != 0 || !args.chunks(2).all(|p| matches!(&p[0], Expr::Lit(Value::Str(_)))) {
        return vec![("", input)];
    }
    args.chunks(2).flat_map(|p| {
        let Expr::Lit(Value::Str(name)) = &p[0] else { unreachable!("checked") };
        match &p[1] {
            ui @ Expr::Call(f, _) if name == "_ui" && f == "record" => fields_of_input(ui).into_iter().map(|(k, e)| (crate::sym::intern(&format!("_ui.{k}")), e)).collect(),
            e => vec![(crate::sym::intern(name), e)],
        }
    }).collect()
}

/// Whether two values hold the same at `path`, or both end before it at the
/// same field: a `get` within a `get` has something else to say at each.
fn same_at(mut a: &Value, mut b: &Value, path: &[&'static str]) -> bool {
    for k in path {
        match (a.field(k), b.field(k)) {
            (Some(x), Some(y)) => (a, b) = (x, y),
            (None, None) => return true,
            _ => return false,
        }
    }
    a == b
}

#[derive(Clone, Debug)]
struct RuleCell {
    key: NativeKey,
    rule: std::sync::Arc<dyn Native>,
    /// Its outputs' cells, in their order.
    outs: Vec<u32>,
    reads: Vec<In>,
    base: Vec<In>,
    /// How many times it has run.
    runs: u64,
    /// Whether its last run failed with `Failure::Error`.
    errored: bool,
    inputs: Vec<InputKey>,
    /// What it handed the store at its last run (`Cx::set_extra`).
    extra: Option<Held>,
    /// The structural and wiring keys it read at its last run, sorted.
    keys: Vec<crate::structure::Key>,
}

impl Cell {
    fn new(body: Body) -> Cell {
        Cell { flags: 0, height: 0, stage: 0, ran: 0, pass: 0, runs: 0, walk: 0, body }
    }
    fn is(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

type ByNode = HashMap<NodeId, Vec<(crate::facet::LeafPath, u32)>>;

#[derive(Clone, Debug, Default)]
pub struct Reactive {
    pub(crate) frame_trace: Option<frame_trace::FrameTrace>,
    #[cfg(test)]
    pub(crate) said: Vec<(&'static str, u32, u32)>,
    cells: Vec<Cell>,
    free: Vec<u32>,
    /// Names, for the edges of the system: a link never goes through here.
    by_node: ByNode,
    rules: BTreeMap<NativeKey, u32>,
    /// The cells to run, by height. An entry whose cell is not queued, or
    /// not at that height any more, is passed over.
    buckets: Vec<Vec<u32>>,
    queued: usize,
    lowest: usize,
    highest: usize,
    /// Scratch for `relevel`.
    fix: Vec<Vec<u32>>,
    fixing: usize,
    asleep: usize,
    clock: u32,
    pass: u32,
    walk: u32,
    /// Put off until the rest of the pass has run (`LATER`).
    later: Vec<u32>,
    blocked: Vec<u32>,
    /// Whether a link went since the blocked cells were last tried.
    edge_gone: bool,
    /// Previews an active user gesture owns (`EN-12`).
    gesture_preview: BTreeMap<Leaf, Value>,
    /// Previews `resolve_clusters_live` writes (`EN-12`), kept apart so a live
    /// solve never passes for a user's gesture.
    live_solve_preview: BTreeMap<Leaf, Value>,
    /// The leaves each producer asks for, driving or waiting.
    held: BTreeMap<ProducerId, BTreeSet<Leaf>>,
    /// The leaves asked for by more than one producer, or bound and asked for
    /// (`conflict`).
    signal_errors: BTreeMap<Leaf, String>,
    /// Leaves whose resolved value moved since `take_changed`, and since
    /// `take_moved`, which feeds the store's geometry revisions: two readers
    /// that never starve each other.
    changed: Vec<(Leaf, u32)>,
    moved: Vec<(Leaf, u32)>,
    /// Leaves a player waits on, and those of them changed since it last
    /// looked (`watch_leaf`, `take_woken`).
    watched: crate::tables::HashSet<Leaf>,
    woken: BTreeSet<Leaf>,
    watched_nodes: BTreeSet<NodeId>,
    woken_nodes: BTreeSet<NodeId>,
    /// Leaves reported as changed on request with no change of value
    /// (`mark`): `Changes::marks`.
    marked: BTreeSet<Leaf>,
    /// Bindings that failed, by leaf, with why. A leaf in error keeps its
    /// last good value for whoever draws it (`read`), but a binding that
    /// reads it fails too, "depends on …, which failed" (reactivity.md
    /// §4.1): nothing is computed from a failed input as if it were good.
    pub errors: Errors,
    /// Expressions evaluated since construction. Tests use it to check that
    /// the schedule is glitch-free and the cutoff works.
    pub evaluations: u64,
    /// The signals connections and anchors derive, maintained incrementally
    /// by Stage 2 `DerivedBindingMakers` (EN-2c).
    derived: BTreeMap<Leaf, std::sync::Arc<Expr>>,
    /// Theme token readers indexed by `@name`, woken only when `ThemeMaker`
    /// reports that token name changed (EN-7).
    token_readers_by: BTreeMap<String, BTreeSet<Leaf>>,
    /// The structural keys read while resolving a binding's `@name` providers
    /// (`palette::provided`) and boundary type (`types::declared`), and back
    /// (EN-7).
    cell_keys: HashMap<Leaf, SmallSet<crate::structure::Key>>,
    cells_by_key: HashMap<crate::structure::Key, SmallSet<Leaf>>,
    /// Resting cells the store read from outside the graph (`read`, while
    /// `recording`): the store pulls them (`need`). The host's reads are not
    /// recorded: what it draws of a hidden composition may be stale.
    escaped: Escaped,
    /// While a pull runs: every cell it woke, to rest again after it.
    pulled: Option<Vec<u32>>,
    /// Cells a read woke outside a pull, for the store to rest or keep awake
    /// with their owner (`take_woke`).
    woke: Vec<u32>,
    /// Derived nodes a binding read that do not exist: a resting page's
    /// repeat may not have made them yet (`take_missing`).
    missing: BTreeSet<NodeId>,
    /// The cluster natives whose last run found a constraint that does not
    /// hold (`solve::Violated`, not empty): what `Store::cluster_problems`
    /// visits, rather than every cluster (`EN-9`).
    violated: BTreeSet<NativeKey>,
    /// Natives whose last run kept their claims and why (`Failure::KeepLast`).
    pub native_problems: BTreeMap<NativeKey, String>,
    /// Cells whose links changed since `take_edge_changes`, for demand.
    edge_changed: BTreeSet<CellId>,
    /// True after `rebuild` until `take_edge_changes` drains it.
    edges_rebuilt: bool,
    /// Query nodes whose output leaves gained or lost a reader since
    /// `take_query_dep_changed` (`EN-8b`).
    query_dep_changed: BTreeSet<NodeId>,
    /// The inputs the store set (`set_input`), and who reads each.
    inputs: BTreeMap<InputKey, Held>,
    input_readers: BTreeMap<InputKey, BTreeSet<NativeKey>>,
    /// The natives that read each structural or wiring key at their last run
    /// (engine.md §3.2).
    key_readers: BTreeMap<crate::structure::Key, BTreeSet<NativeKey>>,
    /// Repeat and cluster natives that ran since the store last took them.
    ran: BTreeSet<NativeKey>,
    /// Bumped whenever a `NativeKey::Component(_)` is made, dropped or run.
    components_rev: u64,
    /// Glides, while the host runs transitions (`None`: it does not).
    pub(crate) glide: Option<Glide>,
    /// What programs have given, by output: the how-manieth value it is.
    pub(crate) given: HashMap<(NodeId, &'static str), u64>,
    /// The next batch for the programs, and the event what is worked out now
    /// follows from; none of a clock's step has a number (`u64::MAX`). With
    /// the frame, so that what a clock moves is told in each.
    pub(crate) batch: u64,
    pub(crate) event: u64,
    pub(crate) latest: u64,
    pub(crate) frame: u64,
    /// The programs whose input is another, or fails for another reason, with
    /// the oldest and the newest event that made it so.
    pub(crate) due: BTreeMap<NodeId, (u64, u64)>,
    /// Programs that were not told their box, having been told it often
    /// enough for the event it last followed from.
    capped: Vec<(u32, (u64, u64))>,
}

/// What the document stores for a leaf nothing binds, drives or previews.
fn stored(doc: Tree<'_>, leaf: Leaf) -> Option<Value> {
    // A node that went has no stored value: a tombstone's facets are kept
    // for undo, and a copy removed outright has none (handoff §4.6).
    doc.live(leaf.node)?;
    let base = doc.leaf(leaf.node, leaf.path)?;
    match doc.solve_leaf(leaf) {
        Some(s) => s.constant().cloned(),
        None => base.constant().cloned(),
    }
}

/// The binding `leaf` should have.
fn wanted(derived: &BTreeMap<Leaf, std::sync::Arc<Expr>>, doc: Tree<'_>, leaf: Leaf) -> Option<std::sync::Arc<Expr>> {
    derived.get(&leaf).cloned().or_else(|| doc.is_live(leaf.node).then(|| doc.leaf(leaf.node, leaf.path).and_then(Slot::shared_expr).cloned()).flatten())
}

// Cells, links and heights.
impl Reactive {
    fn find(&self, leaf: Leaf) -> Option<u32> {
        self.by_node.get(&leaf.node)?.iter().find(|(p, _)| *p == leaf.path).map(|(_, i)| *i)
    }

    /// The cell of `leaf`, made if it has none.
    fn cell(&mut self, leaf: Leaf) -> u32 {
        if let Some(i) = self.find(leaf) {
            return i;
        }
        let i = self.add(Body::Leaf(Box::new(LeafCell {
            leaf,
            value: None,
            by: None,
            formula: None,
            waiting: Vec::new(),
            stored: None,
            owner: NONE,
            program: NONE,
            readers: Vec::new(),
            beneath: Vec::new(),
            named: 0,
            moved: 0,
            seen: Default::default(),
        })));
        self.by_node.entry(leaf.node).or_default().push((leaf.path, i));
        i
    }

    fn add(&mut self, body: Body) -> u32 {
        match self.free.pop() {
            Some(i) => {
                self.cells[i as usize] = Cell::new(body);
                i
            }
            None => {
                self.cells.push(Cell::new(body));
                self.cells.len() as u32 - 1
            }
        }
    }

    fn leaf(&self, i: u32) -> &LeafCell {
        match &self.cells[i as usize].body {
            Body::Leaf(l) => l,
            _ => unreachable!("cell {i} is not a leaf"),
        }
    }

    fn leaf_mut(&mut self, i: u32) -> &mut LeafCell {
        match &mut self.cells[i as usize].body {
            Body::Leaf(l) => l,
            _ => unreachable!("cell {i} is not a leaf"),
        }
    }

    fn rule(&self, i: u32) -> &RuleCell {
        match &self.cells[i as usize].body {
            Body::Rule(r) => r,
            _ => unreachable!("cell {i} is not a rule"),
        }
    }

    fn rule_mut(&mut self, i: u32) -> &mut RuleCell {
        match &mut self.cells[i as usize].body {
            Body::Rule(r) => r,
            _ => unreachable!("cell {i} is not a rule"),
        }
    }

    fn is(&self, i: u32, flag: u32) -> bool {
        self.cells[i as usize].flags & flag != 0
    }

    fn flag(&mut self, i: u32, flag: u32, on: bool) {
        let f = &mut self.cells[i as usize].flags;
        if on { *f |= flag } else { *f &= !flag }
    }

    fn height(&self, i: u32) -> u32 {
        self.cells[i as usize].height
    }

    /// The number of a cell the rest of the crate names.
    fn number(&self, c: CellId) -> Option<u32> {
        match c {
            CellId::Leaf(l) => self.find(l).filter(|i| self.leaf(*i).formula.is_some()),
            CellId::Native(k) => self.rules.get(&k).copied(),
        }
    }

    fn name(&self, i: u32) -> CellId {
        match &self.cells[i as usize].body {
            Body::Leaf(l) => CellId::Leaf(l.leaf),
            Body::Rule(r) => CellId::Native(r.key),
            Body::Free => unreachable!("cell {i} is free"),
        }
    }

    /// Every cell that runs: the formulas, then the rules, in no order.
    fn runners(&self) -> impl Iterator<Item = u32> + '_ {
        self.cells.iter().enumerate().filter(|(_, c)| matches!(&c.body, Body::Leaf(l) if l.formula.is_some()) || matches!(c.body, Body::Rule(_))).map(|(i, _)| {
            crate::work::visit_map(crate::work::GRAPH_NODES, 1);
            i as u32
        })
    }

    /// Who computes leaf cell `l`: its formula, or the rule that claims it. A
    /// rule writes a leaf only while it claims it: one it may write but does
    /// not (a fixed width a layout does not publish) reads as what is
    /// beneath, and is no link to it.
    fn runner(&self, l: u32) -> u32 {
        let c = &self.cells[l as usize];
        match &c.body {
            Body::Leaf(x) if x.formula.is_some() => l,
            Body::Leaf(x) if x.program != NONE => x.program,
            Body::Leaf(x) if c.is(CLAIMED) => x.owner,
            _ => NONE,
        }
    }

    fn inputs(&self, c: u32) -> &[In] {
        match &self.cells[c as usize].body {
            Body::Leaf(l) => l.formula.as_ref().map_or(&[], |f| &f.inputs),
            Body::Rule(r) => &r.reads,
            Body::Free => &[],
        }
    }

    fn lane(&mut self, c: u32, lane: Lane) -> &mut Vec<In> {
        match (&mut self.cells[c as usize].body, lane) {
            (Body::Leaf(l), _) => &mut l.formula.as_mut().expect("a formula reads").inputs,
            (Body::Rule(r), Lane::Above) => &mut r.reads,
            (Body::Rule(r), Lane::Beneath) => &mut r.base,
            (Body::Free, _) => unreachable!("cell {c} is free"),
        }
    }

    fn readers(&mut self, l: u32, lane: Lane) -> &mut Vec<Out> {
        let l = self.leaf_mut(l);
        match lane {
            Lane::Above => &mut l.readers,
            Lane::Beneath => &mut l.beneath,
        }
    }

    /// Have `c` read `l`. The heights are the caller's to put right.
    fn link(&mut self, c: u32, l: u32, lane: Lane) {
        let slot = self.lane(c, lane).len() as u32;
        self.lane(c, lane).push(In { cell: l, at: NONE, loose: false });
        self.attach(c, slot, lane);
    }

    /// Put input `slot` of `c` in its leaf's list.
    fn attach(&mut self, c: u32, slot: u32, lane: Lane) {
        let In { cell: l, loose, .. } = self.lane(c, lane)[slot as usize];
        let readers = self.readers(l, lane);
        let at = readers.len() as u32;
        readers.push(Out { cell: c, slot, loose });
        self.lane(c, lane)[slot as usize].at = at;
        if lane == Lane::Above {
            self.note_link(l, c);
        }
    }

    /// Take input `slot` of `c` out of its leaf's list, keeping its place.
    fn detach(&mut self, c: u32, slot: u32, lane: Lane) -> u32 {
        let In { cell: l, at, .. } = self.lane(c, lane)[slot as usize];
        if at != NONE {
            self.lane(c, lane)[slot as usize].at = NONE;
            let readers = self.readers(l, lane);
            readers.swap_remove(at as usize);
            if let Some(&o) = readers.get(at as usize) {
                self.lane(o.cell, lane)[o.slot as usize].at = at;
            }
            if lane == Lane::Above {
                self.note_link(l, c);
            }
        }
        l
    }

    /// Have `c` no longer read its input `slot`; the last takes its place.
    fn unlink(&mut self, c: u32, slot: u32, lane: Lane) {
        let l = self.detach(c, slot, lane);
        let list = self.lane(c, lane);
        list.swap_remove(slot as usize);
        if let Some(&m) = list.get(slot as usize)
            && m.at != NONE
        {
            self.readers(m.cell, lane)[m.at as usize].slot = slot;
        }
        self.release(l);
    }

    fn note_link(&mut self, l: u32, c: u32) {
        self.edge_changed.insert(self.name(c));
        let leaf = self.leaf(l).leaf;
        if leaf.path.facet == FacetKind::Query {
            self.query_dep_changed.insert(leaf.node);
        }
    }

    /// Drop leaf cell `l` if nothing is left that needs it.
    fn release(&mut self, l: u32) {
        let c = &self.cells[l as usize];
        let Body::Leaf(x) = &c.body else { return };
        if x.formula.is_some() || x.by.is_some() || !x.waiting.is_empty() || x.owner != NONE || x.program != NONE || x.named > 0 || !x.readers.is_empty() || !x.beneath.is_empty() || c.is(PREVIEWED | FAILED) {
            return;
        }
        let leaf = x.leaf;
        if let Some(on) = self.by_node.get_mut(&leaf.node) {
            on.retain(|(_, i)| *i != l);
            if on.is_empty() {
                self.by_node.remove(&leaf.node);
            }
        }
        self.cells[l as usize] = Cell::new(Body::Free);
        self.free.push(l);
    }

    /// One more than the highest cell `c` reads, and its stage: one more than
    /// that of a program whose output it reads, or as high as another's.
    fn wants(&self, c: u32) -> (u32, u32) {
        let mut out = (0, 0);
        for i in self.inputs(c).iter().filter(|i| i.at != NONE && !i.loose) {
            let r = self.runner(i.cell);
            if r != NONE && r != c {
                let behind = matches!(&self.cells[i.cell as usize].body, Body::Leaf(x) if x.program == r);
                out = (out.0.max(self.height(r) + 1), out.1.max(self.cells[r as usize].stage + behind as u32));
            }
        }
        out
    }
    fn stands(&self, c: u32) -> (u32, u32) {
        let c = &self.cells[c as usize];
        (c.height, c.stage)
    }

    fn input_at(&self, c: u32) -> Option<&Input> {
        self.leaf_of(c)?.formula.as_ref()?.program.as_deref()
    }
    fn input_mut(&mut self, c: u32) -> &mut Input {
        self.leaf_mut(c).formula.as_mut().and_then(|f| f.program.as_mut()).expect("a program's")
    }

    /// The leaves that `c` computes: its own, and what else it says.
    fn computes(&self, c: u32) -> impl Iterator<Item = &LeafCell> {
        let outs: &[u32] = match &self.cells[c as usize].body {
            Body::Rule(r) => &r.outs,
            _ => self.input_at(c).map_or(&[], |p| &p.outs),
        };
        self.leaf_of(c).into_iter().chain(outs.iter().filter(move |o| self.runner(**o) == c).map(|o| self.leaf(*o)))
    }
    /// The cells that read what `c` computes, one entry for each reading: of
    /// those that stand above it, or with `loose` of all.
    fn downstream(&self, c: u32, loose: bool, out: &mut Vec<u32>) {
        out.extend(self.computes(c).flat_map(|l| &l.readers).filter(|o| (loose || !o.loose) && o.cell != c).map(|o| o.cell));
    }

    /// Put `c` where its inputs have it, up or down, and then what reads it,
    /// lowest first.
    fn relevel(&mut self, c: u32) {
        if self.wants(c) == self.stands(c) {
            return;
        }
        let mut lo = self.height(c) as usize;
        self.fix_at(lo, c);
        let mut down = Vec::new();
        while self.fixing > 0 {
            let Some(x) = self.fix[lo].pop() else {
                lo += 1;
                continue;
            };
            self.fixing -= 1;
            let want = self.wants(x);
            if self.stands(x) == want {
                continue;
            }
            (self.cells[x as usize].height, self.cells[x as usize].stage) = want;
            told!(self, "height", x, want.0);
            if self.is(x, QUEUED) {
                self.bucket(x);
            }
            down.clear();
            self.downstream(x, false, &mut down);
            for &r in &down {
                let at = self.height(r).max(want.0 + 1) as usize;
                self.fix_at(at, r);
                lo = lo.min(at);
            }
        }
    }

    fn fix_at(&mut self, h: usize, c: u32) {
        if self.fix.len() <= h {
            self.fix.resize_with(h + 1, Vec::new);
        }
        self.fix[h].push(c);
        self.fixing += 1;
    }

    /// Whether `to` reads what `from` computes, directly or through others.
    /// Only cells no higher than `to` can lie between.
    fn reaches(&mut self, from: u32, to: u32) -> bool {
        let top = self.height(to);
        self.walk += 1;
        let walk = self.walk;
        let mut stack = vec![from];
        while let Some(c) = stack.pop() {
            if c == to {
                return true;
            }
            let x = &mut self.cells[c as usize];
            if x.walk == walk || x.height > top {
                continue;
            }
            x.walk = walk;
            self.downstream(c, false, &mut stack);
        }
        false
    }

    /// Whether having `c` read `l` would have it read itself.
    fn closes(&mut self, c: u32, l: u32) -> bool {
        let r = self.runner(l);
        if r == NONE {
            return false;
        }
        if r == c {
            return matches!(self.cells[c as usize].body, Body::Leaf(_));
        }
        self.height(r) >= self.height(c) && self.reaches(c, r)
    }

    /// Cut a link found by running on the way from `from` to `to`, and have
    /// its reader run again, to find the loop itself: that reader, for the
    /// caller to put at its height once no loop is left. None if the way is
    /// all links the document fixes.
    fn cut(&mut self, from: u32, to: u32) -> Option<u32> {
        let mut came: HashMap<u32, (u32, u32)> = HashMap::default();
        let mut stack = vec![from];
        while let Some(c) = stack.pop() {
            if c == to {
                break;
            }
            let outs: Vec<Out> = self.computes(c).flat_map(|l| l.readers.iter().copied()).filter(|o| !o.loose).collect();
            for o in outs {
                if o.cell != from && o.cell != c && !came.contains_key(&o.cell) {
                    came.insert(o.cell, (c, o.slot));
                    stack.push(o.cell);
                }
            }
        }
        let mut c = to;
        while let Some(&(up, slot)) = came.get(&c) {
            let found = match &self.cells[c as usize].body {
                Body::Leaf(l) => l.formula.as_ref().is_some_and(|f| slot as usize >= f.fixed),
                _ => true,
            };
            if found {
                self.unlink(c, slot, Lane::Above);
                self.note_edge_gone();
                self.poke(c);
                return Some(c);
            }
            c = up;
        }
        None
    }

    /// Have `c` read its fixed input `slot`, cutting links found by running
    /// if they would make it a loop. False if it is a loop regardless.
    fn attach_fixed(&mut self, c: u32, slot: u32) -> bool {
        let In { cell: l, loose, .. } = self.inputs(c)[slot as usize];
        while !loose && self.closes(c, l) {
            let r = self.runner(l);
            let Some(cut) = (if r == c { None } else { self.cut(c, r) }) else { return false };
            self.relevel(cut);
        }
        self.attach(c, slot, Lane::Above);
        self.relevel(c);
        true
    }

    /// Someone else computes leaf cell `l` now: put its readers above them.
    /// Heights wait until every loop through it is open, or they would climb
    /// for ever.
    fn rewired(&mut self, l: u32) {
        if !self.blocked.is_empty() {
            self.note_edge_gone();
        }
        let Body::Leaf(x) = &self.cells[l as usize].body else { return };
        let readers = x.readers.clone();
        let r = self.runner(l);
        let mut moved: Vec<u32> = readers.iter().map(|o| o.cell).collect();
        for o in readers.into_iter().filter(|o| !o.loose) {
            while r != NONE && o.cell != r && self.height(r) >= self.height(o.cell) && self.reaches(o.cell, r) {
                // The way may be this very link's: it is looked for each time.
                let Some(slot) = self.inputs(o.cell).iter().position(|i| i.cell == l && i.at != NONE) else { break };
                match self.cut(o.cell, r) {
                    Some(c) => moved.push(c),
                    None => {
                        self.detach(o.cell, slot as u32, Lane::Above);
                        self.poke(o.cell);
                        break;
                    }
                }
            }
        }
        for c in moved {
            self.relevel(c);
        }
    }

    /// Give every cell its height at once, for a graph just built, cutting
    /// what makes a loop.
    fn level_all(&mut self) {
        let mut left: HashMap<u32, u32> = HashMap::default();
        let mut ready: Vec<u32> = Vec::new();
        let ups = |g: &Self, c: u32| g.inputs(c).iter().filter(|i| i.at != NONE && !i.loose).map(|i| g.runner(i.cell)).filter(|r| *r != NONE && *r != c).count() as u32;
        let all: Vec<u32> = self.runners().collect();
        for &c in &all {
            match ups(self, c) {
                0 => ready.push(c),
                n => {
                    left.insert(c, n);
                }
            }
        }
        let mut down = Vec::new();
        loop {
            while let Some(c) = ready.pop() {
                (self.cells[c as usize].height, self.cells[c as usize].stage) = self.wants(c);
                down.clear();
                self.downstream(c, false, &mut down);
                for r in &down {
                    if let Some(n) = left.get_mut(r) {
                        *n -= 1;
                        if *n == 0 {
                            left.remove(r);
                            ready.push(*r);
                        }
                    }
                }
            }
            // What is left is on a loop or behind one. A link found by running
            // goes first, then the document's.
            let mut on: Vec<(bool, CellId, u32)> = left.keys().map(|c| (matches!(self.cells[*c as usize].body, Body::Leaf(_)), self.name(*c), *c)).collect();
            on.sort_unstable();
            let Some(&(_, _, c)) = on.first() else { break };
            let slot = self.inputs(c).iter().position(|i| i.at != NONE && !i.loose && left.contains_key(&self.runner(i.cell))).expect("something holds it") as u32;
            let fixed = matches!(&self.cells[c as usize].body, Body::Leaf(l) if (slot as usize) < l.formula.as_ref().map_or(0, |f| f.fixed));
            if fixed {
                self.detach(c, slot, Lane::Above);
            } else {
                self.unlink(c, slot, Lane::Above);
            }
            match ups(self, c) {
                0 => {
                    left.remove(&c);
                    ready.push(c);
                }
                n => {
                    left.insert(c, n);
                }
            }
        }
    }
}

// The queue, sleep and the pass.
impl Reactive {
    fn bucket(&mut self, c: u32) {
        let h = self.height(c) as usize;
        if self.buckets.len() <= h {
            self.buckets.resize_with(h + 1, Vec::new);
        }
        self.buckets[h].push(c);
        told!(self, "bucket", c, h);
        self.lowest = self.lowest.min(h);
        self.highest = self.highest.max(h);
    }

    fn queue(&mut self, c: u32) {
        if !self.is(c, QUEUED) {
            self.flag(c, QUEUED, true);
            self.queued += 1;
            self.bucket(c);
        } else {
            told!(self, "is queued", c, 0);
        }
    }

    fn unqueue(&mut self, c: u32) {
        if self.is(c, QUEUED) {
            self.flag(c, QUEUED, false);
            self.queued -= 1;
        }
    }

    /// Something `c` reads changed: run it in the next pass, or if it sleeps
    /// note that it must run when it wakes.
    fn poke(&mut self, c: u32) {
        let f = self.cells[c as usize].flags;
        if f & ASLEEP == 0 {
            self.queue(c);
        } else if f & CHANGED == 0 {
            self.flag(c, CHANGED, true);
            told!(self, "CHANGED", c, 0);
            if f & MAYBE == 0 {
                self.spread(c);
            }
        }
    }

    /// Mark the sleeping cells beyond `c`. Each is marked once, however long
    /// a drag goes on.
    fn spread(&mut self, c: u32) {
        let mut stack = Vec::new();
        self.downstream(c, true, &mut stack);
        while let Some(r) = stack.pop() {
            if self.is(r, ASLEEP) && !self.is(r, CHANGED | MAYBE) {
                self.flag(r, MAYBE, true);
                told!(self, "MAYBE", r, 0);
                self.downstream(r, true, &mut stack);
            }
        }
    }

    /// What leaf cell `l` reads as has changed: poke its readers.
    fn touch(&mut self, l: u32, but: u32) {
        self.touch_from(l, but, None);
    }

    /// `touch`, for a cell whose value was `was`. When one record follows
    /// another of its shape, a formula that reads only fields that are the
    /// same is left alone.
    fn touch_from(&mut self, l: u32, but: u32, was: Option<&Value>) {
        self.clock += 1;
        let clock = self.clock;
        self.leaf_mut(l).moved = clock;
        told!(self, "readers", l, 0);
        let n = self.leaf(l).readers.len();
        crate::work::visit_map(crate::work::GRAPH_READERS, n);
        for i in 0..n {
            let Out { cell: r, slot, .. } = self.leaf(l).readers[i];
            if r != but && !was.is_some_and(|was| self.same_to(l, was, r, slot)) {
                self.poke(r);
            }
        }
    }

    /// Whether input `slot` of `r`, leaf cell `l`, is to it what it was when
    /// `l` held `was`.
    fn same_to(&self, l: u32, was: &Value, r: u32, slot: u32) -> bool {
        let Body::Leaf(x) = &self.cells[r as usize].body else { return false };
        let Some(f) = x.formula.as_ref().filter(|f| !f.tracks) else { return false };
        let Some(Some(fields)) = f.fields.get(slot as usize) else { return false };
        match (was, &self.leaf(l).value) {
            (Value::Record { shape: a, .. }, Some(now @ Value::Record { shape: b, .. })) if std::sync::Arc::ptr_eq(a, b) || a == b => {
                fields.iter().all(|p| same_at(was, now, p))
            }
            _ => false,
        }
    }

    /// Record that a link went: every blocked cell is tried again.
    fn note_edge_gone(&mut self) {
        self.edge_gone = true;
        for c in self.blocked.clone() {
            if self.is(c, ASLEEP) {
                self.poke(c);
            }
        }
    }

    fn block(&mut self, c: u32) {
        if !self.is(c, BLOCKED) {
            self.flag(c, BLOCKED, true);
            self.blocked.push(c);
        }
    }

    fn unblock(&mut self, c: u32) {
        if self.is(c, BLOCKED) {
            self.flag(c, BLOCKED, false);
            self.blocked.retain(|b| *b != c);
        }
    }

    fn sleep(&mut self, c: u32) {
        if self.is(c, ASLEEP | ROOTED) {
            return;
        }
        self.flag(c, ASLEEP, true);
        self.asleep += 1;
        if self.is(c, QUEUED) {
            self.unqueue(c);
            self.poke(c);
        } else if self.behind_above(c) {
            self.flag(c, MAYBE, true);
            self.spread(c);
        }
    }

    /// Whether something `c` reads sleeps and may be out of date.
    fn behind_above(&self, c: u32) -> bool {
        self.asleep > 0 && self.inputs(c).iter().filter(|i| i.at != NONE).map(|i| self.runner(i.cell)).any(|r| r != NONE && r != c && self.is(r, ASLEEP) && self.is(r, CHANGED | MAYBE))
    }

    /// End `c`'s sleep. Whether something beyond it may have changed it.
    fn rouse(&mut self, c: u32) -> bool {
        let f = self.cells[c as usize].flags;
        debug_assert!(f & ASLEEP != 0);
        self.flag(c, ASLEEP | CHANGED | MAYBE, false);
        told!(self, "wake", c, 0);
        self.asleep -= 1;
        if f & CHANGED != 0 {
            self.queue(c);
        }
        f & MAYBE != 0
    }

    /// Wake `from` and every sleeping cell they read, directly or through
    /// others. Whether any must run.
    fn rouse_with(&mut self, from: impl IntoIterator<Item = u32>) -> bool {
        let before = self.queued;
        let mut stack: Vec<u32> = from.into_iter().collect();
        while let Some(c) = stack.pop() {
            if !self.is(c, ASLEEP) {
                continue;
            }
            self.rouse(c);
            self.pulled.as_mut().unwrap_or(&mut self.woke).push(c);
            stack.extend(self.inputs(c).iter().filter(|i| i.at != NONE).map(|i| self.runner(i.cell)).filter(|r| *r != NONE));
        }
        self.queued > before
    }

    /// Wake what `c` reads that sleeps: whether any of it must run first.
    fn rouse_inputs(&mut self, c: u32) -> bool {
        if self.asleep == 0 {
            return false;
        }
        let asleep: Vec<u32> = self.inputs(c).iter().map(|i| self.runner(i.cell)).filter(|r| *r != NONE && self.is(*r, ASLEEP)).collect();
        !asleep.is_empty() && self.rouse_with(asleep)
    }

    fn next(&mut self) -> Option<u32> {
        while self.queued > 0 && self.lowest < self.buckets.len() {
            let h = self.lowest;
            let Some(c) = self.buckets[h].pop() else {
                self.lowest += 1;
                continue;
            };
            if self.is(c, QUEUED) && self.height(c) as usize == h {
                self.unqueue(c);
                told!(self, "take", c, h);
                return Some(c);
            }
        }
        for b in self.buckets.iter_mut().take(self.highest + 1).skip(self.lowest) {
            b.clear();
        }
        self.lowest = usize::MAX;
        self.highest = 0;
        None
    }

    /// Whether a cell lower than `c` waits: what `c` read may yet change.
    fn waits_below(&self, c: u32) -> bool {
        let top = (self.height(c) as usize).min(self.buckets.len());
        (self.lowest..top).any(|h| self.buckets[h].iter().any(|&x| self.is(x, QUEUED) && self.height(x) as usize == h))
    }

    /// Run what is queued, lowest first. A cell runs only if something it
    /// reads changed, and what reads it only if its own value or error did.
    fn run(&mut self, doc: Tree<'_>) {
        if self.queued == 0 && !(self.edge_gone && !self.blocked.is_empty()) {
            self.edge_gone = false;
            return;
        }
        self.pass += 1;
        let mut put_off: Vec<u32> = Vec::new();
        // How many were blocked before the last retry: retries go on while
        // one frees something.
        let mut last: Option<usize> = None;
        loop {
            while let Some(c) = self.next() {
                let pass = self.pass;
                let x = &mut self.cells[c as usize];
                if x.pass != pass {
                    x.pass = pass;
                    x.runs = 0;
                }
                x.runs += 1;
                let settled = x.runs <= RUNS;
                match &x.body {
                    Body::Leaf(l) if l.formula.is_some() => self.run_formula(doc, c, settled),
                    Body::Rule(_) => self.run_rule(doc, c, settled),
                    _ => {}
                }
            }
            if !self.later.is_empty() {
                for c in std::mem::take(&mut self.later) {
                    put_off.push(c);
                    if !matches!(self.cells[c as usize].body, Body::Free) {
                        self.poke(c);
                    }
                }
                continue;
            }
            if self.edge_gone && !self.blocked.is_empty() && last.is_none_or(|n| self.blocked.len() < n) {
                self.edge_gone = false;
                last = Some(self.blocked.len());
                for c in self.blocked.clone() {
                    self.poke(c);
                }
                if self.queued > 0 {
                    continue;
                }
            }
            break;
        }
        self.edge_gone = false;
        for c in put_off {
            self.flag(c, LATER, false);
        }
    }

    /// What seems to read itself through `leaves` may only do so by links a
    /// sleeping cell has not had the chance to drop: wake it.
    fn rouse_loop(&mut self, leaves: &[u32]) {
        let up: Vec<u32> = leaves.iter().map(|l| self.runner(*l)).filter(|r| *r != NONE).collect();
        self.rouse_with(up);
    }

    /// Put `c` off until the rest of the pass has run, once: a loop it found
    /// may run through a link a waiting cell drops.
    fn put_off(&mut self, c: u32) -> bool {
        if self.queued == 0 || self.is(c, LATER) {
            return false;
        }
        self.flag(c, LATER, true);
        self.later.push(c);
        true
    }

    /// Leaf cell `l` as a reader sees it.
    fn shown(&self, doc: Tree<'_>, l: u32) -> Option<Value> {
        let c = &self.cells[l as usize];
        let x = self.leaf(l);
        if c.is(PREVIEWED)
            && let Some(v) = self.gesture_preview.get(&x.leaf).or_else(|| self.live_solve_preview.get(&x.leaf))
        {
            return Some(v.clone());
        }
        if x.formula.is_some() || x.by.is_some() {
            return x.value.clone();
        }
        stored(doc, x.leaf)
    }

    /// As `shown`, with what the document stores remembered (`remember`).
    fn known(&self, doc: Tree<'_>, l: u32) -> Option<Value> {
        let x = self.leaf(l);
        match &x.stored {
            Some(v) if x.formula.is_none() && x.by.is_none() && !self.is(l, PREVIEWED) => v.clone(),
            _ => self.shown(doc, l),
        }
    }

    /// Read what `c` reads of the document into its cells.
    fn remember(&mut self, doc: Tree<'_>, c: u32) {
        for i in 0..self.inputs(c).len() {
            let l = self.inputs(c)[i].cell;
            let x = self.leaf_mut(l);
            if x.formula.is_none() && x.by.is_none() {
                debug_assert!(x.stored.as_ref().is_none_or(|v| *v == stored(doc, x.leaf)), "{} was written and nobody said so", x.leaf);
                if x.stored.is_none() {
                    x.stored = Some(stored(doc, x.leaf));
                }
            }
        }
    }

    fn run_formula(&mut self, doc: Tree<'_>, c: u32, settled: bool) {
        let leaf = self.leaf(c).leaf;
        if !settled {
            self.finish_formula(c, Err("did not settle: tracked reads keep changing each other".into()));
            self.block(c);
            return;
        }
        if self.rouse_inputs(c) {
            self.queue(c);
            return;
        }
        // Inputs left out for a loop: it may be gone.
        let mut looped = None;
        for slot in 0..self.leaf(c).formula.as_ref().expect("a formula").fixed {
            if self.inputs(c)[slot].at == NONE && !self.attach_fixed(c, slot as u32) {
                looped = Some(self.leaf(self.inputs(c)[slot].cell).leaf);
                break;
            }
        }
        if let Some(own) = looped {
            if !self.put_off(c) {
                self.finish_formula(c, Err(format!("reads {own}, which depends on this leaf: a cycle")));
                self.block(c);
            }
            return;
        }
        if self.waits_below(c) {
            self.queue(c);
            return;
        }
        self.remember(doc, c);
        if self.input_at(c).is_some() {
            return self.run_input(doc, c);
        }
        self.evaluations += 1;
        let tracing = self.tracing();
        let (result, reads, missing) = self.evaluate(doc, c, tracing);
        if tracing {
            self.trace_run(doc, c, &reads);
        }
        self.missing.extend(missing);
        let mut result = result;
        if self.leaf(c).formula.as_ref().is_some_and(|f| f.tracks) {
            // What it found by reading becomes what it depends on, beyond
            // what its text names.
            let f = self.leaf(c).formula.as_ref().expect("a formula");
            let fixed: Vec<u32> = f.inputs[..f.fixed].iter().map(|i| i.cell).collect();
            let old: Vec<u32> = f.inputs[f.fixed..].iter().map(|i| i.cell).collect();
            let mut now: Vec<u32> = Vec::new();
            for l in reads {
                let l = self.cell(l);
                if !fixed.contains(&l) && !now.contains(&l) {
                    now.push(l);
                }
            }
            if now.len() != old.len() || now.iter().any(|l| !old.contains(l)) {
                let looped: Vec<u32> = now.iter().copied().filter(|l| *l == c || (!old.contains(l) && self.closes(c, *l))).collect();
                let own = looped.iter().map(|l| self.leaf(*l).leaf).min();
                if let Some(own) = own {
                    self.rouse_loop(&looped);
                    for l in now {
                        self.release(l);
                    }
                    if self.put_off(c) {
                        return;
                    }
                    result = Err(format!("reads {own} through deref, which depends on this leaf: a cycle"));
                    self.block(c);
                } else {
                    for slot in (fixed.len()..fixed.len() + old.len()).rev() {
                        if !now.contains(&self.inputs(c)[slot].cell) {
                            self.unlink(c, slot as u32, Lane::Above);
                            self.note_edge_gone();
                        }
                    }
                    for l in now {
                        if !old.contains(&l) {
                            self.link(c, l, Lane::Above);
                        }
                    }
                    self.prime_key(crate::structure::Key::Wiring(leaf));
                    self.relevel(c);
                    // A newly read cell may sleep, or wait in this pass: read
                    // it again once it has run.
                    if self.rouse_inputs(c) || self.waits_below(c) {
                        self.queue(c);
                        return;
                    }
                }
            }
        }
        let changed = self.finish_formula(c, result);
        if tracing {
            self.trace_result(if changed { "changed" } else { "equal" }, self.is(c, FAILED));
        }
    }

    /// Run `c`'s formula: its value or why not, what it read if that is asked
    /// for, and the derived nodes it read that do not exist.
    fn evaluate(&self, doc: Tree<'_>, c: u32, tracing: bool) -> (Result<Value, String>, Vec<Leaf>, Vec<NodeId>) {
        let x = self.leaf(c);
        let (leaf, f) = (x.leaf, x.formula.as_ref().expect("a formula"));
        self.evaluate_as(doc, c, tracing, (&f.expr, &f.compiled), &|v, read| {
            let v = as_leaf_kind(leaf.path, v, x.value.as_ref())?;
            if leaf.path.is_structural() {
                return Err(crate::expr::EvalError::Type(format!("{} decides structure and is read as its set value; a formula here is not used yet", leaf.path)));
            }
            match f.declared.as_deref() {
                // A boundary leaf with a declared type checks what it
                // computes or receives (types-and-units.md §3.3, §3.5).
                Some((ty, owner)) => ty
                    .check(&v, &|name| crate::facet::LeafPath::new(crate::facet::FacetKind::Args, name).ok().and_then(|path| read(Leaf { node: *owner, path })))
                    .map_err(|e| crate::expr::EvalError::Type(format!("{}: {e}", boundary_name(doc, leaf)))),
                None => Ok(v),
            }
        })
    }

    /// Work out `what` for `c`, whose formula it is or is in.
    #[allow(clippy::type_complexity)]
    fn evaluate_as(&self, doc: Tree<'_>, c: u32, tracing: bool, what: (&Expr, &crate::vm::EvalCache), then: &dyn Fn(Value, &dyn Fn(Leaf) -> Option<Value>) -> Result<Value, crate::expr::EvalError>) -> (Result<Value, String>, Vec<Leaf>, Vec<NodeId>) {
        let f = self.leaf(c).formula.as_ref().expect("a formula");
        let reads: std::cell::RefCell<Vec<Leaf>> = Default::default();
        let missing: std::cell::RefCell<Vec<NodeId>> = Default::default();
        let next = std::cell::Cell::new(0);
        // The first failed input this binding read, if any.
        let upstream: std::cell::Cell<Option<Leaf>> = std::cell::Cell::new(None);
        let read = |l: Leaf| {
            if f.tracks || tracing {
                reads.borrow_mut().push(l);
            }
            // It reads its inputs in their order, so the next is at hand.
            let near = f.inputs[next.get().min(f.inputs.len())..].iter().chain(&f.inputs).take(f.inputs.len().min(4)).position(|i| self.leaf(i.cell).leaf == l);
            let near = near.map(|k| {
                let slot = (next.get().min(f.inputs.len()) + k) % f.inputs.len();
                next.set(slot + 1);
                f.inputs[slot].cell
            });
            let at = near.or_else(|| self.find(l));
            let v = match at {
                Some(i) => {
                    if self.is(i, FAILED) && !self.is(i, PREVIEWED) {
                        if upstream.get().is_none() {
                            upstream.set(Some(l));
                        }
                        return None;
                    }
                    self.known(doc, i)
                }
                None => stored(doc, l),
            };
            if v.is_none() && self.asleep > 0 && l.node.is_expanded() && !doc.is_live(l.node) {
                missing.borrow_mut().push(l.node);
            }
            v
        };
        let out = what.1.eval(what.0, &read, Some(&f.ctx)).and_then(|v| then(v, &read));
        let out = match (out, upstream.get()) {
            (Err(_), Some(failed)) => {
                // Name the input at the root of the failure.
                let why = self.errors.get(&failed).map(String::as_str).unwrap_or("");
                let root = why.strip_prefix("depends on ").unwrap_or("");
                Err(if root.is_empty() { format!("depends on {failed}, which failed: {why}") } else { format!("depends on {root}") })
            }
            (Err(e), None) => Err(e.to_string()),
            (Ok(v), _) => Ok(v),
        };
        (out, reads.into_inner(), missing.into_inner())
    }

    /// Work out `field`, the `k`th of program input `c`.
    fn field(&self, doc: Tree<'_>, c: u32, k: usize) -> (Result<Value, String>, Vec<NodeId>) {
        let field = &self.input_at(c).expect("a program's").fields[k];
        // One that was deleted is read as any deleted node, though the worker may have it still.
        if let Some((node, output)) = field.link && let Some(&nth) = self.given.get(&(node, output)) && doc.is_live(node) {
            return (Ok(Value::Away(std::sync::Arc::new(crate::value::Away::There { node, output, nth }))), Vec::new());
        }
        let (v, _, missing) = self.evaluate_as(doc, c, false, (&field.expr, &field.compiled), &|v, _| Ok(v));
        // Nothing of it may be away: it would be nothing at all where it is told.
        let v = v.and_then(|v| {
            let away = match &v {
                Value::Record { vals, .. } if field.name.is_empty() => vals.iter().find_map(|v| away(v, true)),
                v => away(v, true),
            };
            away.map_or(Ok(v), Err)
        });
        (v.map_err(|why| if field.name.is_empty() { why } else { format!("{}: {why}", field.name) }), missing)
    }

    /// Work out those fields of program input `c` that may be others now, and
    /// note that the program has work if one is.
    fn run_input(&mut self, doc: Tree<'_>, c: u32) {
        let f = self.leaf(c).formula.as_ref().expect("a formula");
        let input = f.program.as_ref().expect("a program's");
        let (seen, n, tracks) = (input.seen, input.fields.len(), f.tracks);
        let tracing = self.tracing();
        let (mut changed, now) = (input.other, (self.event, if self.event == u64::MAX { self.frame } else { 0 }));
        if tracing {
            let reads: Vec<Leaf> = self.inputs(c).iter().map(|i| self.leaf(i.cell).leaf).collect();
            self.trace_run(doc, c, &reads);
        }
        for k in 0..n {
            let f = self.leaf(c).formula.as_ref().expect("a formula");
            let field = &f.program.as_ref().expect("a program's").fields[k];
            if seen != 0 && !tracks && !field.kept && !field.slots.iter().any(|s| self.leaf(f.inputs[*s as usize].cell).moved > seen) {
                continue;
            }
            self.evaluations += 1;
            let (value, missing) = self.field(doc, c, k);
            self.missing.extend(missing);
            let batch = self.batch;
            let mut capped = false;
            let field = &mut self.input_mut(c).fields[k];
            field.kept = false;
            match value {
                Ok(v) if field.value.as_ref() == Some(&v) && field.error.is_none() => {}
                Ok(v) => {
                    if field.name == "_ui.size" && field.value.is_some() {
                        capped = field.told.0 == now && field.told.1 >= BOXES;
                        (field.of, field.kept) = (now, capped);
                    }
                    if !capped {
                        (field.value, field.error, field.batch, changed) = (Some(v), None, batch, true);
                    }
                }
                Err(why) if field.error.as_ref() == Some(&why) => {}
                Err(why) => (field.error, changed) = (Some(why), true),
            }
            if capped {
                self.capped.push((c, now));
            }
        }
        self.clock += 1;
        let clock = self.clock;
        self.cells[c as usize].ran = clock;
        let input = self.input_mut(c);
        (input.seen, input.other) = (clock, false);
        self.unblock(c);
        if tracing {
            self.trace_result(if changed { "changed" } else { "equal" }, false);
        }
        if !changed && !self.is(c, FAILED) {
            return;
        }
        let input = self.input_at(c).expect("a program's");
        let why = input.fields.iter().find_map(|f| f.error.clone());
        let whole = input.whole();
        let again = match why {
            Some(why) => self.set_error(c, why),
            None => self.clear_error(c),
        };
        if !changed && !again {
            return;
        }
        let leaf = self.leaf(c).leaf;
        let was = std::mem::replace(&mut self.leaf_mut(c).value, whole);
        self.note(leaf, c);
        self.note_due(leaf.node);
        self.touch_from(c, NONE, was.as_ref());
    }

    fn note_due(&mut self, program: NodeId) {
        let (oldest, newest) = (self.event, self.latest);
        let e = self.due.entry(program).or_insert((oldest, newest));
        *e = (e.0.min(oldest), e.1.max(newest));
    }

    /// What is worked out from here on follows from these events, the oldest
    /// and the newest, in this frame.
    pub(crate) fn follow(&mut self, event: u64, latest: u64, frame: u64) {
        (self.event, self.latest, self.frame) = (event, latest, frame);
        let now = (event, if event == u64::MAX { frame } else { 0 });
        // What was enough for the last one is not for this.
        for (c, of) in std::mem::take(&mut self.capped) {
            if of == now {
                self.capped.push((c, of));
            } else if self.input_at(c).is_some() {
                self.poke(c);
            }
        }
    }
    fn leaf_of(&self, c: u32) -> Option<&LeafCell> {
        match &self.cells.get(c as usize)?.body {
            Body::Leaf(x) => Some(x),
            _ => None,
        }
    }

    /// What program `n` reads, if a formula says it.
    pub(crate) fn input_of(&self, n: NodeId) -> Option<&Input> {
        self.formula(output(n, "input"))?.program.as_deref()
    }
    /// Program `n`, which had batch `handed`, is told its box if that is another.
    pub(crate) fn tell_box(&mut self, n: NodeId, handed: u64) {
        let Some(c) = self.find(output(n, "input")).filter(|c| self.input_at(*c).is_some()) else { return };
        for f in self.input_mut(c).fields.iter_mut().filter(|f| f.name == "_ui.size" && f.batch > handed) {
            f.told = (f.of, if f.told.0 == f.of { f.told.1 + 1 } else { 1 });
        }
    }
    /// After how many others program `n` stands.
    pub(crate) fn stage(&self, n: NodeId) -> u32 {
        self.find(output(n, "input")).map_or(0, |c| self.cells[c as usize].stage)
    }
    /// All that read `leaf` look at it again.
    pub(crate) fn look_again(&mut self, leaf: Leaf) {
        if let Some(l) = self.find(leaf) {
            self.touch(l, NONE);
        }
    }

    /// What is read of program `n`'s outputs, by name (`*`: each): 2 where it
    /// is needed here, 1 where only programs read it, which have it where they
    /// run.
    pub(crate) fn wanted_of(&self, n: NodeId) -> BTreeMap<&'static str, u8> {
        let value = output(n, "value");
        let Some(l) = self.find(value) else { return BTreeMap::new() };
        let mut all: Vec<(&'static str, u8)> = Vec::new();
        let read = |paths: Option<&crate::expr::Paths>, all: &mut Vec<_>| match paths {
            Some(paths) => all.extend(paths.iter().filter(|p| p[0] == "data").map(|p| (p.get(1).copied().unwrap_or("*"), 2))),
            None => all.push(("*", 2)),
        };
        for o in &self.leaf(l).readers {
            let Some(f) = self.leaf_of(o.cell).and_then(|x| x.formula.as_ref()) else { read(None, &mut all); continue };
            match &f.program {
                Some(input) => for field in input.fields.iter().filter(|x| x.slots.contains(&o.slot) || f.tracks) {
                    match field.link {
                        Some((of, name)) if of == n => all.push((name, 1)),
                        _ => read(field.expr.fields_of([value].into_iter()).remove(0).as_ref(), &mut all),
                    }
                },
                None => read(if f.tracks { None } else { f.fields.get(o.slot as usize).and_then(|p| p.as_ref()) }, &mut all),
            }
        }
        let mut out = BTreeMap::new();
        for (name, how) in all {
            let h = out.entry(name).or_insert(how);
            *h = (*h).max(how);
        }
        out
    }

    /// Keep what `c`'s formula gave. Its readers run again when its value
    /// changes, and when it starts or stops failing or fails for another
    /// reason. Whether they do.
    fn finish_formula(&mut self, c: u32, result: Result<Value, String>) -> bool {
        self.clock += 1;
        self.cells[c as usize].ran = self.clock;
        let leaf = self.leaf(c).leaf;
        let mut was = None;
        let changed = match result {
            Ok(v) => {
                self.unblock(c);
                let recovered = self.clear_error(c);
                if self.leaf(c).value.as_ref() != Some(&v) {
                    was = self.leaf_mut(c).value.replace(v).filter(|_| !recovered);
                    self.note(leaf, c);
                    true
                } else {
                    recovered
                }
            }
            Err(e) => {
                if let Some(input) = self.leaf_mut(c).formula.as_mut().and_then(|f| f.program.as_mut()) {
                    // All of it is looked at again once it can be.
                    input.seen = 0;
                    self.note_due(leaf.node);
                }
                self.set_error(c, e)
            }
        };
        told!(self, "ran", c, changed);
        if changed {
            self.touch_from(c, NONE, was.as_ref());
        }
        changed
    }

    /// Whether the message is new.
    fn set_error(&mut self, l: u32, why: String) -> bool {
        self.flag(l, FAILED, true);
        let leaf = self.leaf(l).leaf;
        self.errors.insert(leaf, why.clone()).as_ref() != Some(&why)
    }

    fn clear_error(&mut self, l: u32) -> bool {
        if !self.is(l, FAILED) {
            return false;
        }
        self.flag(l, FAILED, false);
        let leaf = self.leaf(l).leaf;
        self.errors.remove(&leaf).is_some()
    }

    /// The cells a run recorded, each once, those that had none made.
    fn gather(&mut self, seen: Seen, lane: Lane, run: u32) -> Vec<u32> {
        let Seen { mut cells, fresh } = seen;
        for l in fresh {
            let i = self.cell(l);
            let s = &self.leaf(i).seen[lane as usize];
            if s.get() != run {
                s.set(run);
                cells.push(i);
            }
        }
        cells
    }

    /// Whether `now` is, in order, what `c` read before.
    fn as_before(&mut self, c: u32, lane: Lane, now: &[u32]) -> bool {
        let old = self.lane(c, lane);
        old.len() == now.len() && old.iter().zip(now).all(|(a, b)| a.cell == *b)
    }

    /// Have rule `c` read `now` too. The places of what it no longer reads,
    /// last first, for `unlink` once every list has what is new.
    fn relink(&mut self, c: u32, lane: Lane, now: &[u32], run: u32) -> Vec<u32> {
        // `run` marks what it read; `run + 1`, of those, what it read before.
        let mut gone = Vec::new();
        for slot in (0..self.lane(c, lane).len()).rev() {
            let l = self.lane(c, lane)[slot].cell;
            let s = &self.leaf(l).seen[lane as usize];
            if s.get() == run { s.set(run + 1) } else { gone.push(slot as u32) }
        }
        for &l in now {
            if self.leaf(l).seen[lane as usize].get() == run {
                self.link(c, l, lane);
            }
        }
        gone
    }

    /// Run a rule: what it read becomes its links, its result its claims
    /// (handoff §4.10). It is queued again instead when what it read was out
    /// of date or still waits in this pass: its result would be provisional.
    fn run_rule(&mut self, doc: Tree<'_>, c: u32, settled: bool) {
        let k = self.rule(c).key;
        if !settled {
            self.native_problems.insert(k, "did not settle: tracked reads keep changing each other".into());
            self.block(c);
            return;
        }
        if self.rouse_inputs(c) {
            self.queue(c);
            return;
        }
        let rule = self.rule(c).rule.clone();
        // `evaluations` counts expressions; a rule counts its own runs.
        self.rule_mut(c).runs += 1;
        if matches!(k, NativeKey::Repeat(_) | NativeKey::Cluster(_)) {
            self.ran.insert(k);
        }
        if matches!(k, NativeKey::Component(_)) {
            self.components_rev += 1;
        }
        self.walk += 2;
        let run = self.walk;
        let (result, reads, base, inputs, marks, extra, mut keys) = {
            let mut cx = Cx {
                doc,
                graph: &*self,
                me: c,
                producer: rule.producer(),
                run,
                reads: Default::default(),
                base: Default::default(),
                inputs: Default::default(),
                marks: Default::default(),
                extra: Default::default(),
                keyed: rule.keyed(),
                keys: Default::default(),
            };
            let result = rule.compute(&mut cx);
            (result, cx.reads.into_inner(), cx.base.into_inner(), cx.inputs.into_inner(), cx.marks.into_inner(), cx.extra.into_inner(), cx.keys.into_inner())
        };
        let mut reads = self.gather(reads, Lane::Above, run);
        let base = self.gather(base, Lane::Beneath, run);
        let tracing = self.tracing();
        if tracing {
            let read: Vec<Leaf> = reads.iter().chain(&base).map(|l| self.leaf(*l).leaf).collect();
            self.trace_run(doc, c, &read);
        }
        let mut result = result;
        let mut looped = false;
        if !self.as_before(c, Lane::Above, &reads) {
            // A read that would close a loop is checked before any link is
            // made (spec §6.3), and only a new one can.
            let old: crate::tables::HashSet<u32> = self.inputs(c).iter().map(|i| i.cell).collect();
            let closing: Vec<u32> = reads.iter().copied().filter(|l| !old.contains(l)).collect::<Vec<_>>().into_iter().filter(|l| self.closes(c, *l)).collect();
            // `closes` walks with the stamps the reads are marked with.
            if let Some(own) = closing.iter().map(|l| self.leaf(*l).leaf).min() {
                self.rouse_loop(&closing);
                if self.put_off(c) {
                    for l in reads.into_iter().chain(base) {
                        self.release(l);
                    }
                    return;
                }
                result = Err(Failure::Error(format!("reads {own}, which depends on this: a cycle")));
                self.block(c);
                looped = true;
                reads.retain(|l| !closing.contains(l));
                for l in closing {
                    self.leaf(l).seen[0].set(0);
                    self.release(l);
                }
            }
        }
        let above = if self.as_before(c, Lane::Above, &reads) { Vec::new() } else { self.relink(c, Lane::Above, &reads, run) };
        let beneath = if self.as_before(c, Lane::Beneath, &base) { Vec::new() } else { self.relink(c, Lane::Beneath, &base, run) };
        if !above.is_empty() {
            self.note_edge_gone();
        }
        for slot in above {
            self.unlink(c, slot, Lane::Above);
        }
        for slot in beneath {
            self.unlink(c, slot, Lane::Beneath);
        }
        self.relevel(c);
        if self.rule(c).inputs != inputs {
            let old = std::mem::take(&mut self.rule_mut(c).inputs);
            for i in old {
                if let Some(ns) = self.input_readers.get_mut(&i) {
                    ns.remove(&k);
                }
            }
            for i in &inputs {
                self.input_readers.entry(*i).or_default().insert(k);
            }
            self.rule_mut(c).inputs = inputs;
        }
        // What it read of structure and wiring, kept only when it differs from
        // its last run's (an exact comparison, engine.md §3.2).
        keys.sort_unstable();
        keys.dedup();
        if self.rule(c).keys != keys {
            // Only the difference: a child added to a long stack changes a
            // few of its keys, not all of them (both lists are sorted).
            let old = std::mem::take(&mut self.rule_mut(c).keys);
            let (mut i, mut j) = (0, 0);
            let mut gone = Vec::new();
            while i < old.len() || j < keys.len() {
                match (old.get(i), keys.get(j)) {
                    (Some(a), Some(b)) if a == b => {
                        i += 1;
                        j += 1;
                    }
                    (Some(a), b) if b.is_none_or(|b| a < b) => {
                        gone.push(*a);
                        i += 1;
                    }
                    (_, Some(b)) => {
                        self.key_readers.entry(*b).or_default().insert(k);
                        j += 1;
                    }
                    (_, None) => unreachable!("one list has more"),
                }
            }
            self.unkey(k, &gone);
            self.rule_mut(c).keys = keys;
        }
        if !looped && (self.rouse_inputs(c) || self.waits_below(c)) {
            self.queue(c);
            return;
        }
        // Its result: claims, or a failure.
        let outs = self.rule(c).outs.clone();
        let mut changed: Vec<u32> = Vec::new();
        let failed = matches!(result, Err(Failure::Error(_)));
        if std::mem::replace(&mut self.rule_mut(c).errored, failed) && !failed {
            // Out of error: its outputs no longer carry it.
            for &o in &outs {
                if self.leaf(o).formula.is_none() && self.clear_error(o) {
                    changed.push(o);
                }
            }
        }
        match result {
            Ok(values) => {
                self.unblock(c);
                self.native_problems.remove(&k);
                changed.extend(self.claim(doc, c, values));
                if extra.as_ref().is_some_and(|h| h.0.downcast_ref::<crate::solve::Violated>().is_some_and(|v| !v.0.is_empty())) {
                    self.violated.insert(k);
                } else {
                    self.violated.remove(&k);
                }
                self.rule_mut(c).extra = extra;
                for l in marks {
                    self.mark(l);
                }
            }
            Err(Failure::Error(e)) => {
                self.native_problems.remove(&k);
                for &o in &outs {
                    if self.leaf(o).formula.is_none() && self.set_error(o, e.clone()) {
                        changed.push(o);
                    }
                }
            }
            Err(Failure::KeepLast(e)) => {
                self.unblock(c);
                self.native_problems.insert(k, e);
            }
        }
        if tracing {
            let outcome = if !changed.is_empty() { "outputs changed" } else if outs.is_empty() { "no outputs" } else { "outputs equal" };
            self.trace_result(outcome, failed || self.native_problems.contains_key(&k));
        }
        self.clock += 1;
        self.cells[c as usize].ran = self.clock;
        changed.sort_unstable();
        changed.dedup();
        for o in changed {
            self.touch(o, c);
        }
    }

    /// Replace what rule `c` claims with `values`, with `publish`'s rules (the
    /// higher rank holds it, a bound leaf is refused, a leaf left out is
    /// released). The leaves whose readable value moved.
    fn claim(&mut self, doc: Tree<'_>, c: u32, values: BTreeMap<Leaf, Value>) -> Vec<u32> {
        let producer = self.rule(c).rule.producer();
        let (values, settled_changed) = if producer == ProducerId::LAYOUT { self.glided(c, values) } else { (values, Vec::new()) };
        let mut changed: Vec<u32> = Vec::new();
        let outs = self.rule(c).outs.clone();
        let mut values = values.into_iter().peekable();
        for &o in &outs {
            let leaf = self.leaf(o).leaf;
            while values.peek().is_some_and(|(l, _)| *l < leaf) {
                let (l, _) = values.next().expect("peeked");
                debug_assert!(false, "{:?} wrote {l}, outside its outputs", self.rule(c).key);
            }
            let was = self.is(o, CLAIMED);
            if values.peek().is_some_and(|(l, _)| *l == leaf) {
                let (_, value) = values.next().expect("peeked");
                if !was {
                    self.flag(o, CLAIMED, true);
                    self.held.entry(producer).or_default().insert(leaf);
                    self.rewired(o);
                }
                if self.offer(o, producer, value).0 {
                    changed.push(o);
                }
            } else if was {
                self.flag(o, CLAIMED, false);
                self.unhold(producer, leaf);
                self.rewired(o);
                if self.withdraw(o, producer) {
                    changed.push(o);
                }
            }
        }
        debug_assert!(values.next().is_none(), "{:?} wrote outside its outputs", self.rule(c).key);
        for &o in &changed {
            if !self.is(o, PREVIEWED) && self.shown(doc, o).is_some() {
                let leaf = self.leaf(o).leaf;
                self.note(leaf, o);
            }
        }
        // Readers of `Cx::settled` (constraint watchers, neighbour layouts)
        // read `g.targets`, so wake them when a target moves even if the
        // eased value at `t0` still equals the previous drawn value.
        changed.extend(settled_changed.into_iter().filter_map(|l| self.find(l)));
        changed
    }

    fn unhold(&mut self, producer: ProducerId, leaf: Leaf) {
        if let Some(h) = self.held.get_mut(&producer) {
            h.remove(&leaf);
            if h.is_empty() {
                self.held.remove(&producer);
            }
        }
    }

    /// `producer` asks to drive leaf cell `l` with `value`. The higher ranked
    /// of it and the leaf's holder drives it, whichever asked first; the other
    /// waits. A bound leaf is the binding's: every request on it waits.
    /// Whether the driven value changed, and whether it had not asked before.
    fn offer(&mut self, l: u32, producer: ProducerId, value: Value) -> (bool, bool, Option<Value>) {
        let x = self.leaf_mut(l);
        let wait = |x: &mut LeafCell, p: ProducerId, v: Value| match x.waiting.binary_search_by_key(&p, |w| w.0) {
            Ok(i) => {
                x.waiting[i].1 = v;
                false
            }
            Err(i) => {
                x.waiting.insert(i, (p, v));
                true
            }
        };
        if x.formula.is_none() && x.by == Some(producer) {
            let was = if x.value.as_ref() != Some(&value) { x.value.replace(value) } else { None };
            return (was.is_some(), false, was);
        }
        let out = match x.by {
            _ if x.formula.is_some() => (false, wait(x, producer, value), None),
            Some(by) if rank(by) < rank(producer) => (false, wait(x, producer, value), None),
            by => {
                let asked = x.waiting.iter().position(|w| w.0 == producer).map(|i| x.waiting.remove(i)).is_some();
                let old = x.value.replace(value);
                x.by = Some(producer);
                if let Some(by) = by {
                    wait(x, by, old.expect("held"));
                } else {
                    let leaf = x.leaf;
                    self.prime_key(crate::structure::Key::Wiring(leaf));
                }
                (true, !asked, None)
            }
        };
        self.conflict(l);
        out
    }

    /// `producer` no longer asks for leaf cell `l`. If it drove it, the best
    /// waiting request is promoted at once (DS-10a). Whether the driven value
    /// changed.
    fn withdraw(&mut self, l: u32, producer: ProducerId) -> bool {
        let x = self.leaf_mut(l);
        let changed = if x.formula.is_none() && x.by == Some(producer) {
            x.by = None;
            x.value = None;
            let leaf = x.leaf;
            if !self.promote(l) {
                self.prime_key(crate::structure::Key::Wiring(leaf));
            }
            true
        } else {
            x.waiting.retain(|w| w.0 != producer);
            false
        };
        self.conflict(l);
        changed
    }

    /// Drive an undriven, unbound leaf with its best waiting request, if it
    /// has one.
    fn promote(&mut self, l: u32) -> bool {
        let x = self.leaf_mut(l);
        if x.formula.is_some() || x.by.is_some() {
            return false;
        }
        let Some(i) = (0..x.waiting.len()).min_by_key(|i| rank(x.waiting[*i].0)) else { return false };
        let (best, value) = x.waiting.remove(i);
        x.by = Some(best);
        x.value = Some(value);
        let owner = x.owner;
        // A rule's request may be an old sample (a glide moved on while it
        // waited): it runs again and claims afresh.
        if owner != NONE && self.rule(owner).rule.producer() == best {
            self.poke(owner);
        }
        true
    }

    /// The leaf's claim error, from who drives it and who waits: none, or one
    /// naming them.
    fn conflict(&mut self, l: u32) {
        let x = self.leaf(l);
        if x.waiting.is_empty() {
            if !self.signal_errors.is_empty() {
                let leaf = x.leaf;
                self.signal_errors.remove(&leaf);
            }
            return;
        }
        let (leaf, names) = (x.leaf, x.waiting.iter().map(|w| w.0.0.to_string()).collect::<Vec<_>>().join(", "));
        let message = if x.formula.is_some() {
            format!("{leaf} is bound; producer {names} cannot drive it")
        } else {
            format!("{leaf} is already driven by producer {}; producer {names} cannot also drive it", x.by.map(|p| p.0).unwrap_or_default())
        };
        self.signal_errors.insert(leaf, message);
    }

    /// Make or replace the formula on `leaf`. It waits to run.
    fn set_formula(&mut self, doc: Tree<'_>, leaf: Leaf, expr: std::sync::Arc<Expr>, tokens: &BTreeMap<String, Leaf>, level: bool) -> u32 {
        let c = self.cell(leaf);
        // Its last good value stays while the new one is worked out.
        let last = if self.leaf(c).formula.is_some() { self.leaf_mut(c).value.take() } else { None };
        let had = self.leaf_mut(c).formula.as_mut().and_then(|f| f.program.take()).map_or(Vec::new(), |p| p.fields);
        self.drop_formula(c);
        for n in expr.tokens() {
            self.token_readers_by.entry(n).or_default().insert(leaf);
        }
        let (ctx, tracks, declared, rec_keys) = resolve_cell_structure(doc, leaf, &expr, tokens);
        let mut deps = expr.deps();
        deps.extend(ctx.values().copied());
        self.index_cell_keys(leaf, rec_keys);
        let fields = expr.fields_of(deps.iter().copied());
        let code = leaf == output(leaf.node, "input") && crate::query::is_code(doc, leaf.node);
        let reads: Vec<Leaf> = deps.into_iter().collect();
        let program = code.then(|| Box::new(Input::new(&expr, &reads, &ctx, had)));
        let boxes = |i: usize| program.as_ref().is_some_and(|p| {
            let mut by = p.fields.iter().filter(|f| f.slots.contains(&(i as u32))).peekable();
            by.peek().is_some() && by.all(|f| f.name == "_ui.size")
        });
        let inputs: Vec<In> = reads.iter().enumerate().map(|(i, l)| In { cell: self.cell(*l), at: NONE, loose: boxes(i) }).collect();
        for i in &inputs {
            self.leaf_mut(i.cell).named += 1;
        }
        // A bound leaf is the binding's: a producer driving it waits, as it
        // would had it asked after the binding came (DS-10a).
        let x = self.leaf_mut(c);
        if let Some(by) = x.by.take() {
            let v = x.value.take().expect("held");
            let i = x.waiting.binary_search_by_key(&by, |w| w.0).unwrap_or_else(|i| i);
            x.waiting.insert(i, (by, v));
        }
        x.value = last;
        let fixed = inputs.len();
        x.formula = Some(Box::new(Formula { expr, compiled: crate::vm::EvalCache::new(), ctx, tracks, declared, fixed, fields, inputs, program }));
        self.prime_key(crate::structure::Key::Wiring(leaf));
        self.conflict(c);
        self.edge_changed.insert(CellId::Leaf(leaf));
        self.cells[c as usize].ran = 0;
        if code {
            let outs = crate::query::OUTPUTS.map(|f| self.cell(output(leaf.node, f)));
            for o in outs {
                self.leaf_mut(o).program = c;
                if level { self.rewired(o); }
            }
            self.input_mut(c).outs = outs.into();
        }
        if level {
            (self.cells[c as usize].height, self.cells[c as usize].stage) = (0, 0);
            self.rewired(c);
            for slot in 0..fixed as u32 {
                self.attach_fixed(c, slot);
            }
        } else {
            for slot in 0..fixed as u32 {
                self.attach(c, slot, Lane::Above);
            }
            return c;
        }
        self.queue(c);
        c
    }

    /// Remove the formula of leaf cell `c` and its links. A request it held
    /// off drives the leaf now (DS-10a).
    fn drop_formula(&mut self, c: u32) {
        if self.leaf(c).formula.is_none() {
            return;
        }
        let leaf = self.leaf(c).leaf;
        self.note_edge_gone();
        let fixed = self.leaf(c).formula.as_ref().expect("checked").fixed;
        for slot in (0..self.inputs(c).len()).rev() {
            if slot < fixed {
                let l = self.inputs(c)[slot].cell;
                self.leaf_mut(l).named -= 1;
            }
            self.unlink(c, slot as u32, Lane::Above);
        }
        self.unindex_cell_keys(leaf);
        self.prime_key(crate::structure::Key::Wiring(leaf));
        self.edge_changed.insert(CellId::Leaf(leaf));
        self.unblock(c);
        self.unqueue(c);
        if self.is(c, ASLEEP) {
            self.asleep -= 1;
            self.flag(c, ASLEEP | CHANGED | MAYBE, false);
        }
        for o in self.input_at(c).map_or(Vec::new(), |p| p.outs.clone()) {
            self.leaf_mut(o).program = NONE;
            self.rewired(o);
            self.release(o);
        }
        let x = self.leaf_mut(c);
        let old = x.formula.take().expect("checked");
        x.value = None;
        for n in old.expr.tokens() {
            if let Some(set) = self.token_readers_by.get_mut(&n) {
                set.remove(&leaf);
                if set.is_empty() {
                    self.token_readers_by.remove(&n);
                }
            }
        }
        if self.promote(c) {
            self.prime_key(crate::structure::Key::Wiring(leaf));
        }
        self.conflict(c);
    }

    /// The leaf is no longer bound: it reads as what drives it, or as its
    /// constant. Say so.
    fn unbind(&mut self, doc: Tree<'_>, c: u32) {
        self.drop_formula(c);
        self.clear_error(c);
        self.rewired(c);
        self.leaf_mut(c).stored = None;
        if self.shown(doc, c).is_some() {
            let leaf = self.leaf(c).leaf;
            self.note(leaf, c);
        }
        self.touch(c, NONE);
        self.release(c);
    }

    /// Bind, bind anew or unbind `leaf` if what it has is not what it should
    /// have. Whether it was.
    fn rebind(&mut self, doc: Tree<'_>, leaf: Leaf, tokens: &BTreeMap<String, Leaf>) -> bool {
        let want = wanted(&self.derived, doc, leaf);
        let has = self.find(leaf).filter(|c| self.leaf(*c).formula.is_some());
        match (has, want) {
            (Some(c), Some(e)) if { let old = &self.leaf(c).formula.as_ref().expect("bound").expr; std::sync::Arc::ptr_eq(old, &e) || **old == *e } => false,
            (_, Some(e)) => {
                self.set_formula(doc, leaf, e, tokens, true);
                true
            }
            (Some(c), None) => {
                self.unbind(doc, c);
                true
            }
            (None, None) => false,
        }
    }
}

// What the store asks of the graph.
impl Reactive {
    /// Part of `StoreCore::drop_in_parts`.
    #[doc(hidden)]
    pub fn drop_in_parts(self, after: &mut dyn FnMut(&'static str)) {
        let Reactive { cells, by_node, derived, cell_keys, cells_by_key, inputs, input_readers, key_readers, .. } = self;
        drop(cells);
        after("graph: cells and links");
        drop(by_node);
        after("graph: names");
        drop(derived);
        after("graph: derived exprs");
        drop((cell_keys, cells_by_key));
        after("graph: cell keys");
        drop((inputs, input_readers, key_readers));
        after("graph: inputs, input/key readers");
    }

    /// Drain cells whose reactive edges changed since the last take, plus
    /// whether a full `rebuild` occurred (`EN-8b`).
    pub(crate) fn take_edge_changes(&mut self) -> (BTreeSet<CellId>, bool) {
        (std::mem::take(&mut self.edge_changed), std::mem::take(&mut self.edges_rebuilt))
    }

    /// Drain query nodes whose output leaves gained or lost a reactive reader.
    pub(crate) fn take_query_dep_changed(&mut self) -> BTreeSet<NodeId> {
        std::mem::take(&mut self.query_dep_changed)
    }

    /// Whether `c` is currently a live cell in the graph.
    pub(crate) fn cell_exists(&self, c: CellId) -> bool {
        self.number(c).is_some()
    }

    /// Every live cell id (used only on initial `OwnerIndex::rebuild`).
    pub(crate) fn all_cell_ids(&self) -> Vec<CellId> {
        let mut out: Vec<CellId> = self.runners().map(|c| self.name(c)).collect();
        out.sort_unstable();
        out
    }

    fn leaves_read(&self, c: u32) -> impl Iterator<Item = Leaf> + '_ {
        self.inputs(c).iter().map(|i| self.leaf(i.cell).leaf)
    }

    /// The leaves cell `c` reads (for `OwnerIndex` cross-owner edge accounting).
    pub(crate) fn cell_read_leaves(&self, c: CellId) -> Vec<Leaf> {
        self.number(c).map(|c| self.leaves_read(c).collect()).unwrap_or_default()
    }

    /// The leaf cells on `node`, in leaf order.
    fn on_node(&self, node: NodeId) -> Vec<u32> {
        let mut on = self.by_node.get(&node).cloned().unwrap_or_default();
        on.sort_unstable_by_key(|(p, _)| *p);
        on.into_iter().map(|(_, i)| i).collect()
    }

    /// Collect every cell on `nodes` (bindings + owned natives) and every cell
    /// that reads a leaf on `nodes` (used only when a subtree changes owner).
    pub(crate) fn cells_for_nodes(&self, nodes: &[NodeId], out: &mut BTreeSet<CellId>) {
        for &n in nodes {
            for &(_, i) in self.by_node.get(&n).into_iter().flatten() {
                let l = self.leaf(i);
                if l.formula.is_some() {
                    out.insert(CellId::Leaf(l.leaf));
                }
                if l.owner != NONE {
                    out.insert(self.name(l.owner));
                }
                out.extend(l.readers.iter().map(|o| self.name(o.cell)));
            }
        }
    }

    /// Value of any leaf as a reader sees it: the gesture overlay first, then
    /// the resolved value of a binding, then the authored constant.
    pub fn read(&self, doc: Tree<'_>, leaf: Leaf) -> Option<Value> {
        if self.escaped.asking.load(std::sync::atomic::Ordering::Relaxed) > 0 {
            self.escaped.asked.lock().expect("asked lock").insert(leaf.node);
        }
        let Some(l) = self.find(leaf) else { return stored(doc, leaf) };
        if self.asleep > 0 && self.escaped.depth.load(std::sync::atomic::Ordering::Relaxed) > 0 {
            let r = self.runner(l);
            if r != NONE && self.is(r, ASLEEP) {
                *self.escaped.read.lock().expect("escaped lock").entry(leaf).or_default() |= self.is(r, CHANGED | MAYBE);
            }
        }
        self.shown(doc, l)
    }

    /// Whether `leaf`'s cell sleeps and something it reads may have changed.
    pub fn is_stale(&self, leaf: Leaf) -> bool {
        self.find(leaf).map(|l| self.runner(l)).is_some_and(|r| r != NONE && self.is(r, ASLEEP) && self.is(r, CHANGED | MAYBE))
    }

    /// The sleeping inputs of a live host subscription. An always-running
    /// layout, repeat or constraint watcher can have sleeping inputs even
    /// though the watcher itself never rests. Include unclaimed outputs
    /// (a layout may start placing a child), and absent repeat items.
    pub(crate) fn stale_inputs(
        &self,
        leaves: &[Leaf],
        clusters: &crate::solve::Clusters,
        follow: impl Fn(NodeId) -> bool,
    ) -> (Vec<CellId>, BTreeSet<NodeId>) {
        let mut models = BTreeSet::new();
        let mut stack = leaves.to_vec();
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        let mut stale = false;
        while let Some(l) = stack.pop() {
            if !follow(l.node.expanded_root().unwrap_or(l.node)) { continue; }
            // Query outputs come from the host. Their input bindings can
            // themselves read another sleeping model.
            if l.path.facet == FacetKind::Query && crate::query::OUTPUTS.contains(&l.path.field)
                && models.insert(l.node)
            {
                stack.extend(crate::query::Queries::input_leaves(l.node));
            }
            let mut visit = |c: u32| {
                if !seen.insert(c) { return; }
                stale |= self.is(c, ASLEEP) && self.is(c, CHANGED);
                stack.extend(self.leaves_read(c));
                if let Body::Rule(r) = &self.cells[c as usize].body {
                    stack.extend(r.base.iter().map(|i| self.leaf(i.cell).leaf));
                }
            };
            if let Some(i) = self.find(l) {
                let x = self.leaf(i);
                if x.formula.is_some() { visit(i); }
                if x.owner != NONE { visit(x.owner); }
            }
            if clusters.var_cluster.contains_key(&l) && let Some(&k) = clusters.by_node.get(&l.node)
                && let Some(&c) = self.rules.get(&NativeKey::Cluster(k)) {
                visit(c);
            }
            let mut id = l.node;
            while let Some((owner, _)) = id.expanded_parts() {
                if id.is_item_scope() && let Some(&c) = self.rules.get(&NativeKey::Repeat(owner)) { visit(c); }
                id = owner;
            }
        }
        // Keep resting readers on the path awake for the same evaluation.
        let cells = if stale { seen.into_iter().filter(|c| self.is(*c, ASLEEP)).map(|c| self.name(c)).collect() } else { vec![] };
        (cells, models)
    }

    /// Whether `from` reads, directly or through the cells it reads, a leaf
    /// of a node `inside` names (a repeat reading its own items' layout).
    pub(crate) fn reaches_into(&self, from: CellId, inside: &dyn Fn(NodeId) -> bool) -> bool {
        let mut stack: Vec<u32> = self.number(from).into_iter().collect();
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        while let Some(c) = stack.pop() {
            if !seen.insert(c) {
                continue;
            }
            for i in self.inputs(c) {
                if inside(self.leaf(i.cell).leaf.node) {
                    return true;
                }
                let r = self.runner(i.cell);
                if r != NONE {
                    stack.push(r);
                }
            }
        }
        false
    }

    /// How many sleeping cells may be out of date (diagnostics and tests).
    pub fn stale_count(&self) -> usize {
        self.cells.iter().filter(|c| c.is(ASLEEP) && c.is(CHANGED | MAYBE)).count()
    }

    /// Let `cells` rest: the store's owner-level demand no longer reaches
    /// them (`EN-8c`). Natives that always run (`rooted`) never rest.
    pub(crate) fn rest(&mut self, cells: impl IntoIterator<Item = CellId>) {
        for c in cells {
            if let Some(c) = self.number(c) {
                self.sleep(c);
            }
        }
    }

    /// Under the differential harness: the resting cells, which of
    /// `cells` can rest (not a rooted native), and whether edge changes or
    /// wakes wait for the store to take them (`Store::check_demand`).
    #[cfg(feature = "differential")]
    pub(crate) fn resting_state(&self, cells: Vec<CellId>) -> (BTreeSet<CellId>, BTreeSet<CellId>, bool) {
        let resting = self.runners().filter(|c| self.is(*c, ASLEEP)).map(|c| self.name(c)).collect();
        let can_rest = cells.into_iter().filter(|c| self.number(*c).is_some_and(|c| !self.is(c, ROOTED))).collect();
        (resting, can_rest, !self.edge_changed.is_empty() || self.edges_rebuilt || !self.woke.is_empty())
    }

    /// Under the differential harness: awake cells that read a resting one,
    /// each with whether it is a rooted native (`Store::check_demand`).
    #[cfg(feature = "differential")]
    pub(crate) fn awake_reading_resting(&self) -> Vec<(CellId, CellId, bool)> {
        let mut out = Vec::new();
        for c in self.runners().filter(|c| !self.is(*c, ASLEEP)) {
            for r in self.inputs(c).iter().map(|i| self.runner(i.cell)).filter(|r| *r != NONE && *r != c && self.is(*r, ASLEEP)) {
                out.push((self.name(c), self.name(r), self.is(c, ROOTED)));
            }
        }
        out.sort_unstable();
        out
    }

    /// Wake `cells` (those of owners demand reaches again), evaluating the
    /// ones whose inputs moved while they rested. Whether it evaluated
    /// anything.
    pub(crate) fn wake_cells(&mut self, doc: Tree<'_>, cells: impl IntoIterator<Item = CellId>) -> bool {
        let before = self.queued;
        let mut maybe: Vec<u32> = Vec::new();
        for c in cells {
            let Some(c) = self.number(c).filter(|c| self.is(*c, ASLEEP)) else { continue };
            if self.rouse(c) {
                maybe.push(c);
            }
            if let Some(pulled) = &mut self.pulled {
                pulled.push(c);
            }
        }
        // What may have changed one of them must run too, if it still sleeps.
        for c in maybe {
            if self.behind_above(c) {
                self.rouse_inputs(c);
            }
        }
        if self.queued == before {
            return false;
        }
        self.run(doc);
        true
    }

    /// Wake every resting cell: observe-all, and an edit plan's `scratch()`
    /// copy (the last until `EN-18`'s structure-sharing store).
    pub(crate) fn wake_all(&mut self, doc: Tree<'_>) -> bool {
        if self.asleep == 0 {
            return false;
        }
        let all: Vec<CellId> = self.runners().filter(|c| self.is(*c, ASLEEP)).map(|c| self.name(c)).collect();
        self.wake_cells(doc, all)
    }

    /// The leaf cells of `nodes`, and the natives writing any of them: what
    /// rests and wakes with the unit `nodes` make up.
    pub(crate) fn cells_of(&self, nodes: &BTreeSet<NodeId>) -> Vec<CellId> {
        let mut out: Vec<CellId> = Vec::new();
        let mut natives: BTreeSet<CellId> = BTreeSet::new();
        for &n in nodes {
            for i in self.on_node(n) {
                let x = self.leaf(i);
                if x.formula.is_some() {
                    out.push(CellId::Leaf(x.leaf));
                }
                if x.owner != NONE {
                    natives.insert(self.name(x.owner));
                }
            }
        }
        // A native writing into several units is each one's: the caller
        // rests it only once none of them is in demand (`Store::rests`).
        out.extend(natives);
        out
    }

    /// Whether `cell` is a native that writes no leaf (a cluster's watcher).
    pub(crate) fn writes_nothing(&self, cell: CellId) -> bool {
        matches!(cell, CellId::Native(k) if self.rules.get(&k).is_some_and(|c| self.rule(*c).outs.is_empty()))
    }

    /// The nodes a cell belongs to, for its unit (`demand.rs`, rule 3): a
    /// leaf's node, a native's outputs', or for a native that writes nothing
    /// (a cluster's watcher) the nodes it reads, else its key's node.
    pub(crate) fn cell_nodes(&self, cell: CellId) -> Vec<NodeId> {
        match cell {
            CellId::Leaf(l) => vec![l.node],
            CellId::Native(k) => {
                let Some(&c) = self.rules.get(&k) else { return Vec::new() };
                let r = self.rule(c);
                let mut nodes: Vec<NodeId> = if !r.outs.is_empty() {
                    r.outs.iter().map(|o| self.leaf(*o).leaf.node).collect()
                } else if !r.reads.is_empty() {
                    self.leaves_read(c).map(|l| l.node).collect()
                } else {
                    vec![k.node()]
                };
                nodes.sort_unstable();
                nodes.dedup();
                nodes
            }
        }
    }

    /// The derived nodes bindings read that did not exist, since the last
    /// take (`missing`).
    pub(crate) fn take_missing(&mut self) -> BTreeSet<NodeId> {
        std::mem::take(&mut self.missing)
    }

    /// The cells woken outside a pull and an owner's wake since the last
    /// take (`woke`).
    pub(crate) fn take_woke(&mut self) -> BTreeSet<CellId> {
        std::mem::take(&mut self.woke).into_iter().filter(|c| !matches!(self.cells[*c as usize].body, Body::Free)).map(|c| self.name(c)).collect()
    }

    /// The unneeded cells read from outside the graph since the last take.
    pub(crate) fn take_escaped(&self) -> BTreeMap<Leaf, bool> {
        std::mem::take(&mut *self.escaped.read.lock().expect("escaped lock"))
    }

    /// Start (`true`) or end recording every node read: something asks
    /// (`Store::current`). Nests.
    pub(crate) fn asking(&self, on: bool) {
        if on {
            self.escaped.asking.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        } else {
            self.escaped.asking.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Whether something is asking (`asking`).
    pub(crate) fn is_asking(&self) -> bool {
        self.escaped.asking.load(std::sync::atomic::Ordering::Relaxed) > 0
    }

    /// The nodes read while asking since the last take.
    pub(crate) fn take_asked(&self) -> BTreeSet<NodeId> {
        std::mem::take(&mut *self.escaped.asked.lock().expect("asked lock"))
    }

    /// Start (`true`) or end recording reads of unneeded cells: the store's
    /// own code that reads outside the graph runs between the two. Nests.
    pub(crate) fn recording(&self, on: bool) {
        if on {
            self.escaped.depth.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        } else {
            self.escaped.depth.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Bring `leaves` and what they read up to date if they rest:
    /// something outside the graph read them (`take_escaped`). Whether
    /// anything was brought up to date, so that what read them may have
    /// read an old value.
    pub(crate) fn need(&mut self, doc: Tree<'_>, leaves: &BTreeSet<Leaf>) -> bool {
        let cells: Vec<CellId> = leaves.iter().filter_map(|l| self.find(*l)).map(|l| self.runner(l)).filter(|r| *r != NONE).map(|r| self.name(r)).collect();
        self.pull(doc, cells)
    }

    /// Bring `cells` and every resting cell they read up to date, and let
    /// them rest again: a pull never keeps a hidden owner's cells running
    /// (council review of EN-8c). Whether anything was evaluated.
    pub(crate) fn pull(&mut self, doc: Tree<'_>, cells: Vec<CellId>) -> bool {
        let (ran, pulled) = self.pull_awake(doc, cells);
        for c in pulled {
            self.sleep(c);
        }
        ran
    }

    /// As `pull`, but what it takes stays awake: `cells` and every resting
    /// cell they read, directly or through others, are brought up to date
    /// and returned, for the caller to rest again (`Store::rest_reached`).
    pub(crate) fn wake_held(&mut self, doc: Tree<'_>, cells: Vec<CellId>) -> Vec<CellId> {
        self.pull_awake(doc, cells).1.into_iter().map(|c| self.name(c)).collect()
    }

    fn pull_awake(&mut self, doc: Tree<'_>, cells: Vec<CellId>) -> (bool, Vec<u32>) {
        self.pulled = Some(Vec::new());
        let cells: Vec<u32> = cells.into_iter().filter_map(|c| self.number(c)).collect();
        let ran = self.rouse_with(cells);
        if ran {
            self.run(doc);
        }
        (ran, self.pulled.take().unwrap_or_default())
    }

    /// The runtime layer: every leaf a producer drives, and with what.
    pub fn signals(&self) -> BTreeMap<Leaf, Signal> {
        self.held.values().flatten().filter_map(|l| self.signal(*l).map(|s| (*l, s))).collect()
    }

    /// The signal on a leaf, if a producer holds it.
    pub fn signal(&self, leaf: Leaf) -> Option<Signal> {
        let x = self.leaf(self.find(leaf)?);
        x.by.map(|producer| Signal { value: x.value.clone().expect("held"), producer })
    }

    fn held_by(&self, leaf: Leaf) -> Option<ProducerId> {
        self.find(leaf).and_then(|l| self.leaf(l).by)
    }

    /// What a leaf is without `producer`: what the best of those beneath it gives.
    pub(crate) fn beneath(&self, leaf: Leaf, producer: ProducerId) -> Option<Value> {
        let x = self.leaf(self.find(leaf)?);
        let under = |p: ProducerId| rank(p) > rank(producer);
        match x.by {
            Some(p) if under(p) => x.value.clone(),
            _ => x.waiting.iter().filter(|w| under(w.0)).min_by_key(|w| rank(w.0)).map(|w| w.1.clone()),
        }
    }

    /// Whether some producer currently drives this leaf.
    pub fn is_driven(&self, leaf: Leaf) -> bool {
        self.held_by(leaf).is_some()
    }

    /// Whether this producer currently drives this leaf.
    pub fn driven_by(&self, leaf: Leaf, producer: ProducerId) -> bool {
        self.held_by(leaf) == Some(producer)
    }

    /// The leaves a producer holds, with their values.
    pub fn published_by(&self, producer: ProducerId) -> BTreeMap<Leaf, Value> {
        // Its own requests, driving or waiting: never another's value
        // (review of DS-10a: freezing a losing host wrote the winner's).
        let own = |l: Leaf| {
            let x = self.leaf(self.find(l)?);
            if x.by == Some(producer) { x.value.clone() } else { x.waiting.iter().find(|w| w.0 == producer).map(|w| w.1.clone()) }
        };
        let held = self.held.get(&producer);
        crate::work::visit_map(crate::work::PRODUCER_PUBLISHED, held.map_or(0, BTreeSet::len));
        held.into_iter().flatten().filter_map(|l| own(*l).map(|v| (*l, v))).collect()
    }

    /// Whether the graph holds `leaf` against `producer`: bound, or driven
    /// by a higher-ranked producer.
    pub(crate) fn refuses(&self, leaf: Leaf, producer: ProducerId) -> bool {
        self.find(leaf).map(|l| self.leaf(l)).is_some_and(|x| x.formula.is_some() || x.by.is_some_and(|p| p != producer && rank(p) < rank(producer)))
    }

    /// A leaf as it settles: a layout's placement at its target rather than
    /// eased mid-glide, as a layout reads its neighbours'. What a
    /// transaction's solve and the constraints' problems read, so neither
    /// depends on how far a glide has got (review of DS-7, Sol).
    pub(crate) fn settled(&self, doc: Tree<'_>, leaf: Leaf) -> Option<Value> {
        if let Some(g) = &self.glide
            && self.driven_by(leaf, ProducerId::LAYOUT)
            && let Some(t) = g.targets.get(&leaf)
        {
            return Some(t.clone());
        }
        self.read(doc, leaf)
    }

    /// Leaves a producer asked for while another held them, with why.
    pub fn signal_errors(&self) -> &BTreeMap<Leaf, String> {
        &self.signal_errors
    }

    /// Replace everything `producer` publishes with `values`: leaves it no
    /// longer names are released, leaves another producer holds are refused
    /// and reported. Leaves whose readable value moved are noted and their
    /// dependents re-evaluated, as for a constant that was set.
    pub fn publish(&mut self, doc: Tree<'_>, producer: ProducerId, values: BTreeMap<Leaf, Value>) {
        let was = self.held.remove(&producer).unwrap_or_default();
        let same = was.len() == values.len() && was.iter().eq(values.keys());
        let now: BTreeSet<Leaf> = if same { was.clone() } else { values.keys().copied().collect() };
        let mut changed: Vec<(Leaf, Option<Value>)> = Vec::new();
        for (leaf, value) in values {
            let l = self.cell(leaf);
            if let (true, _, was) = self.offer(l, producer, value) {
                changed.push((leaf, was));
            }
        }
        if !same {
            for leaf in was.difference(&now) {
                if let Some(l) = self.find(*leaf) && self.withdraw(l, producer) {
                    changed.push((*leaf, None));
                }
            }
        }
        if !now.is_empty() {
            self.held.insert(producer, now);
        }
        self.driven(doc, changed);
    }

    /// Change part of what `producer` publishes: `set` publishes those
    /// leaves (as `publish` does each), `unset` withdraws those it held;
    /// everything else it publishes stands. What a stepper that changes a
    /// few leaves a frame uses, rather than replacing its whole map (DS-2).
    pub fn publish_delta(&mut self, doc: Tree<'_>, producer: ProducerId, set: BTreeMap<Leaf, Value>, unset: &[Leaf]) {
        let mut changed: Vec<(Leaf, Option<Value>)> = Vec::new();
        for (leaf, value) in set {
            let l = self.cell(leaf);
            let (moved, new, was) = self.offer(l, producer, value);
            if new {
                self.held.entry(producer).or_default().insert(leaf);
            }
            if moved {
                changed.push((leaf, was));
            }
        }
        for &leaf in unset {
            if self.held.get(&producer).is_some_and(|h| h.contains(&leaf)) {
                self.unhold(producer, leaf);
                if let Some(l) = self.find(leaf) && self.withdraw(l, producer) {
                    changed.push((leaf, None));
                }
            }
        }
        self.driven(doc, changed);
    }

    /// The number of `leaf`'s cell, for `publish_cells`: it holds while the
    /// producer drives or waits for the leaf.
    pub(crate) fn cell_of(&mut self, leaf: Leaf) -> u32 {
        self.cell(leaf)
    }

    /// `publish_delta`, of cells known by their number.
    pub(crate) fn publish_cells(&mut self, doc: Tree<'_>, producer: ProducerId, set: Vec<(u32, Value)>, unset: Vec<u32>) {
        let mut changed: Vec<(u32, Option<Value>)> = Vec::with_capacity(set.len() + unset.len());
        for l in unset {
            let leaf = self.leaf(l).leaf;
            self.unhold(producer, leaf);
            if self.withdraw(l, producer) {
                changed.push((l, None));
            } else {
                self.release(l);
            }
        }
        for (l, value) in set {
            let (moved, new, was) = self.offer(l, producer, value);
            if new {
                let leaf = self.leaf(l).leaf;
                self.held.entry(producer).or_default().insert(leaf);
            }
            if moved {
                changed.push((l, was));
            }
        }
        for (l, _) in &changed {
            if !self.is(*l, PREVIEWED) && self.shown(doc, *l).is_some() {
                self.note(self.leaf(*l).leaf, *l);
            }
        }
        for (l, was) in changed {
            self.wake(self.leaf(l).leaf);
            self.leaf_mut(l).stored = None;
            self.touch_all(l, was.as_ref());
            self.release(l);
        }
        self.run(doc);
    }

    /// What drives `leaves` changed from what each held, if that is known:
    /// say so, and run what reads them.
    fn driven(&mut self, doc: Tree<'_>, leaves: Vec<(Leaf, Option<Value>)>) {
        if leaves.is_empty() {
            return;
        }
        for &(leaf, _) in &leaves {
            if let Some(l) = self.find(leaf)
                && !self.is(l, PREVIEWED)
                // Also where nothing lies beneath what was let go: who draws it has to take it away.
                && doc.is_live(leaf.node)
            {
                self.note(leaf, l);
            }
        }
        self.moved_from(doc, leaves);
    }

    /// Release everything `producer` publishes.
    pub fn retract(&mut self, doc: Tree<'_>, producer: ProducerId) {
        self.publish(doc, producer, BTreeMap::new());
    }

    /// Whether any binding reads `leaf`.
    pub fn is_read(&self, leaf: Leaf) -> bool {
        self.find(leaf).is_some_and(|l| !self.leaf(l).readers.is_empty())
    }

    fn formula(&self, leaf: Leaf) -> Option<&Formula> {
        self.find(leaf).and_then(|l| self.leaf(l).formula.as_deref())
    }

    pub fn is_bound(&self, leaf: Leaf) -> bool {
        self.formula(leaf).is_some()
    }

    /// The expression a leaf resolves through: its binding, or the signal a
    /// connection derives for it.
    pub fn expr_of(&self, leaf: Leaf) -> Option<&Expr> {
        self.formula(leaf).map(|f| &*f.expr)
    }

    /// Each bound leaf that reads context, with the provider each `@name`
    /// resolved to.
    pub fn contexts(&self) -> impl Iterator<Item = (Leaf, &BTreeMap<String, Leaf>)> {
        let mut out: Vec<_> = self.cells.iter().filter_map(|c| match &c.body {
            Body::Leaf(l) => l.formula.as_ref().filter(|f| !f.ctx.is_empty()).map(|f| (l.leaf, &f.ctx)),
            _ => None,
        }).collect();
        out.sort_unstable_by_key(|(l, _)| *l);
        out.into_iter()
    }

    /// Context providers for bindings on one node of the inspected figure.
    pub(crate) fn contexts_on(&self, id: NodeId) -> impl Iterator<Item = &BTreeMap<String, Leaf>> {
        self.on_node(id).into_iter().filter_map(|i| self.leaf(i).formula.as_ref()).map(|f| &f.ctx).filter(|c| !c.is_empty())
    }

    /// What `leaf`'s binding reads, directly (`inspect`, `EN-14`).
    pub(crate) fn deps_of(&self, leaf: Leaf) -> Vec<Leaf> {
        self.cell_read_leaves(CellId::Leaf(leaf))
    }

    pub(crate) fn readers_of_leaf(&self, leaf: Leaf) -> Vec<CellId> {
        let mut out: Vec<CellId> = self.find(leaf).into_iter().flat_map(|l| &self.leaf(l).readers).map(|o| self.name(o.cell)).collect();
        out.sort_unstable();
        out
    }

    /// The code models whose input reads `from`, directly or through
    /// bindings, engine computations and other code models' answers, needed
    /// or resting (the SDK's `settled`, after a commit's writes). Each cell is visited once.
    pub(crate) fn code_models_reading(&self, from: impl IntoIterator<Item = Leaf>) -> BTreeSet<NodeId> {
        let (mut models, mut stack, mut seen) = (BTreeSet::new(), Vec::new(), crate::tables::HashSet::<u32>::default());
        for l in from {
            // One whose input is no formula has no cell, and its answer feeds others all the same.
            let own = l == output(l.node, "input");
            models.extend(own.then_some(l.node));
            let leaves = crate::query::OUTPUTS.into_iter().filter(|_| own).map(|f| output(l.node, f)).chain([l]);
            stack.extend(leaves.filter_map(|l| self.find(l)).flat_map(|l| &self.leaf(l).readers).map(|o| o.cell));
        }
        while let Some(c) = stack.pop() {
            if seen.insert(c) {
                models.extend(self.input_at(c).map(|_| self.leaf(c).leaf.node));
                self.downstream(c, true, &mut stack);
            }
        }
        models
    }

    /// `roots`, and the programs that any of them reads something through.
    pub(crate) fn programs_beneath(&self, mut roots: BTreeSet<NodeId>) -> BTreeSet<NodeId> {
        let mut stack: Vec<u32> = roots.iter().filter_map(|n| self.find(output(*n, "input"))).collect();
        let mut seen: crate::tables::HashSet<u32> = stack.iter().copied().collect();
        while let Some(c) = stack.pop() {
            roots.extend(self.input_at(c).map(|_| self.leaf(c).leaf.node));
            for i in self.inputs(c) {
                match self.runner(i.cell) {
                    // One whose input is no formula has no cell.
                    NONE => roots.extend(self.leaf_of(i.cell).map(|l| l.leaf).filter(|l| l.path.facet == FacetKind::Query && crate::query::OUTPUTS.contains(&l.path.field)).map(|l| l.node)),
                    r => stack.extend(seen.insert(r).then_some(r)),
                }
            }
        }
        roots
    }

    /// The producers asking for `leaf` that do not drive it.
    pub(crate) fn waiting_on(&self, leaf: Leaf) -> Vec<ProducerId> {
        self.find(leaf).map(|l| self.leaf(l).waiting.iter().map(|w| w.0).collect()).unwrap_or_default()
    }

    /// Every leaf `leaf` reads, directly or through other bindings.
    pub fn transitive_deps(&self, leaf: Leaf) -> BTreeSet<Leaf> {
        let mut out = BTreeSet::new();
        let mut stack = vec![leaf];
        while let Some(l) = stack.pop() {
            if let Some(c) = self.number(CellId::Leaf(l)) {
                stack.extend(self.leaves_read(c).filter(|d| out.insert(*d)));
            }
        }
        out
    }

    pub fn gesture_preview(&self) -> &BTreeMap<Leaf, Value> {
        &self.gesture_preview
    }

    pub fn live_solve_preview(&self) -> &BTreeMap<Leaf, Value> {
        &self.live_solve_preview
    }

    /// Seed the initial derived bindings before `rebuild` (EN-2c).
    pub(crate) fn set_initial_derived(&mut self, derived: BTreeMap<Leaf, std::sync::Arc<Expr>>) {
        self.derived = derived;
    }

    #[cfg(feature = "structure-oracle")]
    pub(crate) fn derived_bindings(&self) -> &BTreeMap<Leaf, std::sync::Arc<Expr>> {
        &self.derived
    }

    /// Reconcile derived bindings from Stage 2 `DerivedBindingMakers` (EN-2c),
    /// running what changed now, or in the pass about to come (`run == false`).
    pub(crate) fn sync_derived(&mut self, doc: Tree<'_>, diff: Vec<(Leaf, Option<std::sync::Arc<Expr>>)>, tokens: &BTreeMap<String, Leaf>, run: bool) {
        let mut changed = Vec::new();
        for (leaf, want) in diff {
            let moved = match want {
                Some(e) => self.derived.get(&leaf) != Some(&e) && { self.derived.insert(leaf, e); true },
                None => self.derived.remove(&leaf).is_some(),
            };
            if moved {
                changed.push(leaf);
            }
        }
        if changed.is_empty() {
            return;
        }
        for leaf in changed {
            self.rebind(doc, leaf, tokens);
        }
        if run {
            self.run(doc);
        }
    }

    /// Rebuild the structure from the document and evaluate every binding.
    /// Called on initial load, after `set_initial_derived` populates `self.derived`.
    pub fn rebuild(&mut self, doc: Tree<'_>) {
        // Everything is evaluated below; the store rests hidden owners
        // again (`take_edge_changes` reports the rebuild).
        for i in 0..self.cells.len() as u32 {
            self.flag(i, ASLEEP | CHANGED | MAYBE, false);
            self.unqueue(i);
            if let Body::Leaf(l) = &mut self.cells[i as usize].body {
                l.stored = None;
            }
        }
        self.asleep = 0;
        // Stored bindings, then the derived bindings seeded by Stage 2
        // `DerivedBindingMakers` (derived takes precedence over stored).
        let tokens = crate::palette::leaves(doc);
        let mut want: BTreeMap<Leaf, std::sync::Arc<Expr>> = doc.bound_slots().map(|(l, e)| (l, e.clone())).collect();
        want.extend(self.derived.iter().map(|(l, e)| (*l, e.clone())));
        // A slot that stopped being bound reads as its constant again.
        let gone: Vec<u32> = self.runners().filter(|c| matches!(self.name(*c), CellId::Leaf(l) if !want.contains_key(&l))).collect();
        for c in gone {
            self.unbind(doc, c);
        }
        for (leaf, expr) in want {
            self.set_formula(doc, leaf, expr, &tokens, false);
        }
        self.edges_rebuilt = true;
        self.edge_changed.clear();
        self.level_all();
        for c in self.runners().collect::<Vec<_>>() {
            self.queue(c);
        }
        self.run(doc);
    }

    /// Single recorded-read graph update driven directly by touched
    /// `structure::Key`s and changed theme token names (engine.md §3.2, §3.6;
    /// EN-7).
    ///
    /// Reconciles bound slots on touched nodes/facets/leaves, re-resolves
    /// `@name` providers and boundary `types::declared` checks for any binding
    /// cell whose recorded structural keys were touched, primes keyed natives
    /// and value readers, retries blocked cells when edges drop, and evaluates.
    /// Returns the deduplicated `Key::Leaf` entries touched (for session mark).
    pub(crate) fn sync_from_keys(
        &mut self,
        doc: Tree<'_>,
        keys: &[crate::structure::Key],
        tokens: &BTreeMap<String, Leaf>,
        changed_tokens: &[String],
    ) -> Vec<Leaf> {
        use crate::structure::Key;
        let mut touched_leaves: Vec<Leaf> = Vec::new();
        let mut touched_nodes: BTreeSet<NodeId> = BTreeSet::new();
        let mut touched_facets: BTreeSet<(NodeId, FacetKind)> = BTreeSet::new();
        let mut recheck: BTreeSet<Leaf> = BTreeSet::new();
        for &key in keys {
            match key {
                Key::Leaf(l) => touched_leaves.push(l),
                Key::Node(n) | Key::FacetSet(n) => {
                    touched_nodes.insert(n);
                }
                Key::Facet(n, kind) => {
                    touched_facets.insert((n, kind));
                }
                _ => {}
            }
            self.prime_key(key);
            if let Some(cs) = self.cells_by_key.get(&key) {
                recheck.extend(cs.iter().copied());
            }
        }
        for name in changed_tokens {
            if let Some(cs) = self.token_readers_by.get(name) {
                recheck.extend(cs.iter().copied());
            }
        }
        touched_leaves.sort_unstable();
        touched_leaves.dedup();

        // What the document stores is read afresh, and leaves that may have
        // gained, changed or lost a binding are looked at.
        let mut look: BTreeSet<Leaf> = BTreeSet::new();
        for &l in &touched_leaves {
            if let Some(i) = self.find(l) {
                self.leaf_mut(i).stored = None;
            }
            if self.is_bound(l) || (doc.is_live(l.node) && doc.leaf(l.node, l.path).and_then(Slot::expr).is_some()) {
                look.insert(l);
            }
        }
        for (n, kind) in touched_nodes.iter().map(|n| (*n, None)).chain(touched_facets.iter().filter(|(n, _)| !touched_nodes.contains(n)).map(|(n, k)| (*n, Some(*k)))) {
            for i in self.on_node(n) {
                let x = self.leaf_mut(i);
                if kind.is_none_or(|k| x.leaf.path.facet == k) {
                    x.stored = None;
                    if x.formula.is_some() {
                        look.insert(x.leaf);
                    }
                }
            }
            if doc.is_live(n) {
                for f in doc.facets_of(n).filter(|f| kind.is_none_or(|k| f.kind() == k)) {
                    for field in f.field_names() {
                        if f.get(field).and_then(Slot::expr).is_some() {
                            look.insert(Leaf { node: n, path: crate::facet::LeafPath::new(f.kind(), field).expect("declared field") });
                        }
                    }
                }
            }
        }
        for leaf in look {
            if self.rebind(doc, leaf, tokens) {
                recheck.remove(&leaf);
            }
        }

        // Re-check bindings whose recorded `@name` provider keys, theme token,
        // or boundary `types::declared` keys were touched.
        let mut again: Vec<u32> = Vec::new();
        for leaf in recheck {
            let Some(f) = self.formula(leaf) else { continue };
            let expr = f.expr.clone();
            let (ctx, tracks, declared, rec_keys) = resolve_cell_structure(doc, leaf, &expr, tokens);
            if ctx != self.formula(leaf).expect("bound").ctx {
                self.set_formula(doc, leaf, expr, tokens, true);
                continue;
            }
            let c = self.find(leaf).expect("bound");
            let f = self.leaf_mut(c).formula.as_mut().expect("bound");
            // One that has a type is checked again: `like(…)` may read others.
            let again_for = f.tracks != tracks || declared.is_some() || f.declared.is_some();
            (f.tracks, f.declared) = (tracks, declared);
            self.index_cell_keys(leaf, rec_keys);
            if again_for {
                self.poke(c);
                again.push(c);
            }
        }

        // The readers of every touched leaf, and the rule that may write it.
        for &leaf in &touched_leaves {
            self.wake(leaf);
            let Some(l) = self.find(leaf) else { continue };
            self.touch_all(l, None);
            again.extend(self.leaf(l).readers.iter().map(|o| o.cell));
        }

        // A formula that finds its reads by running forgets them now, so an
        // edit that points a `deref` elsewhere frees what its loop blocked.
        for c in again {
            let Body::Leaf(x) = &self.cells[c as usize].body else { continue };
            let Some(f) = x.formula.as_ref().filter(|f| f.inputs.len() > f.fixed) else { continue };
            let (leaf, fixed) = (x.leaf, f.fixed);
            if self.is(c, ASLEEP) {
                continue;
            }
            while self.inputs(c).len() > fixed {
                self.unlink(c, self.inputs(c).len() as u32 - 1, Lane::Above);
            }
            self.relevel(c);
            self.note_edge_gone();
            self.prime_key(Key::Wiring(leaf));
        }
        if self.edge_gone {
            for c in self.blocked.clone() {
                self.poke(c);
            }
        }
        self.run(doc);
        touched_leaves
    }

    fn index_cell_keys(&mut self, leaf: Leaf, raw: Vec<crate::structure::Key>) {
        if raw.is_empty() {
            self.unindex_cell_keys(leaf);
            return;
        }
        let next: SmallSet<crate::structure::Key> = raw.into_iter().collect();
        if let Some(old) = self.cell_keys.get(&leaf) {
            if *old == next {
                return;
            }
            for k in old.difference(&next) {
                if let Some(set) = self.cells_by_key.get_mut(k) {
                    set.remove(&leaf);
                    if set.is_empty() {
                        self.cells_by_key.remove(k);
                    }
                }
            }
            for &k in next.difference(old) {
                self.cells_by_key.entry(k).or_default().insert(leaf);
            }
        } else {
            for &k in &next {
                self.cells_by_key.entry(k).or_default().insert(leaf);
            }
        }
        self.cell_keys.insert(leaf, next);
    }

    fn unindex_cell_keys(&mut self, leaf: Leaf) {
        if let Some(old) = self.cell_keys.remove(&leaf) {
            for k in old {
                if let Some(set) = self.cells_by_key.get_mut(&k) {
                    set.remove(&leaf);
                    if set.is_empty() {
                        self.cells_by_key.remove(&k);
                    }
                }
            }
        }
    }

    /// Everything that hangs on leaf cell `l` from outside the graph: its
    /// readers, the rules that read it beneath their claim, and the rule that
    /// may write it but does not (a claim another producer held may have
    /// been released, and it claims the leaf again).
    fn touch_all(&mut self, l: u32, was: Option<&Value>) {
        self.touch_from(l, NONE, was);
        for i in 0..self.leaf(l).beneath.len() {
            self.poke(self.leaf(l).beneath[i].cell);
        }
        let owner = self.leaf(l).owner;
        if owner != NONE && !self.is(l, CLAIMED) {
            self.poke(owner);
        }
    }

    /// The values of `changed` leaves moved (a constant was set, or the
    /// overlay changed): run what reads them.
    pub fn invalidate(&mut self, doc: Tree<'_>, changed: impl IntoIterator<Item = Leaf>) {
        self.moved_from(doc, changed.into_iter().map(|l| (l, None)));
    }

    fn moved_from(&mut self, doc: Tree<'_>, changed: impl IntoIterator<Item = (Leaf, Option<Value>)>) {
        for (leaf, was) in changed {
            // A player waiting on it (a query's constant input, a trace's
            // delay) hears of it as of a value a cell wrote (council review
            // of DS-2).
            self.wake(leaf);
            if let Some(l) = self.find(leaf) {
                self.leaf_mut(l).stored = None;
                self.touch_all(l, was.as_ref());
                self.release(l);
            }
        }
        self.run(doc);
    }

    fn previewed(&self, leaf: Leaf) -> bool {
        self.gesture_preview.contains_key(&leaf) || self.live_solve_preview.contains_key(&leaf)
    }

    /// Preview a value for an active user gesture without writing the document.
    pub fn preview(&mut self, doc: Tree<'_>, leaf: Leaf, value: Value) {
        let l = self.cell(leaf);
        let before = self.shown(doc, l);
        // What reads a failed leaf hears even if it shows its last value.
        let same = before.as_ref() == Some(&value) && (self.is(l, PREVIEWED) || !self.is(l, FAILED));
        self.flag(l, PREVIEWED, true);
        self.gesture_preview.insert(leaf, value);
        if !same {
            self.note(leaf, l);
            self.invalidate(doc, [leaf]);
        }
    }

    /// `leaves` lost a preview: they read as what is beneath. A leaf of a
    /// facet the node lacks (a gesture that would have added it) reads nothing
    /// now: report its default if still live, so whatever drew the preview
    /// redraws without it.
    fn unpreviewed(&mut self, doc: Tree<'_>, leaves: Vec<Leaf>) {
        for &leaf in &leaves {
            let Some(l) = self.find(leaf) else { continue };
            let still = self.previewed(leaf);
            self.flag(l, PREVIEWED, still);
            if self.shown(doc, l).is_some() || (doc.live(leaf.node).is_some() && leaf.path.facet.default_facet().get(leaf.path.field).is_some_and(|s| s.constant().is_some())) {
                self.note(leaf, l);
            }
        }
        self.invalidate(doc, leaves);
    }

    /// Drop one leaf's user-gesture preview; it falls back to live solve / document.
    pub fn unpreview(&mut self, doc: Tree<'_>, leaf: Leaf) {
        if self.gesture_preview.remove(&leaf).is_some() {
            self.unpreviewed(doc, vec![leaf]);
        }
    }

    /// Drop every user-gesture preview without touching `live_solve_preview`.
    pub fn clear_gesture_preview(&mut self, doc: Tree<'_>) {
        if !self.gesture_preview.is_empty() {
            let leaves = std::mem::take(&mut self.gesture_preview).into_keys().collect();
            self.unpreviewed(doc, leaves);
        }
    }

    /// Preview a live constraint-solve pose (`resolve_clusters_live`, EN-12).
    pub fn preview_live_solve(&mut self, doc: Tree<'_>, leaf: Leaf, value: Value) {
        let l = self.cell(leaf);
        let before = self.shown(doc, l);
        let failed = self.is(l, FAILED) && !self.is(l, PREVIEWED);
        self.live_solve_preview.insert(leaf, value);
        self.flag(l, PREVIEWED, true);
        let after = self.shown(doc, l);
        if before != after || failed {
            self.note(leaf, l);
            self.invalidate(doc, [leaf]);
        }
    }

    /// Drop every live-solve preview without touching `gesture_preview`.
    pub fn clear_live_solve(&mut self, doc: Tree<'_>) {
        if self.live_solve_preview.is_empty() {
            return;
        }
        let leaves: Vec<Leaf> = std::mem::take(&mut self.live_solve_preview).into_keys().collect();
        for &leaf in &leaves {
            let Some(l) = self.find(leaf) else { continue };
            let still = self.previewed(leaf);
            self.flag(l, PREVIEWED, still);
            if !still && self.shown(doc, l).is_some() {
                self.note(leaf, l);
            }
        }
        self.invalidate(doc, leaves);
    }

    /// Drop both gesture and live-solve previews; values fall back to the document.
    pub fn clear_previews(&mut self, doc: Tree<'_>) {
        let mut leaves: BTreeSet<Leaf> = std::mem::take(&mut self.gesture_preview).into_keys().collect();
        leaves.extend(std::mem::take(&mut self.live_solve_preview).into_keys());
        if !leaves.is_empty() {
            self.unpreviewed(doc, leaves.into_iter().collect());
        }
    }

    /// Whether a value change or a mark is waiting to be taken.
    pub(crate) fn has_pending(&self) -> bool {
        !self.changed.is_empty() || !self.marked.is_empty()
    }

    /// Report a leaf as changed with no change to its value: something it
    /// derives (a text's glyphs, when a font arrives) moved.
    pub(crate) fn mark(&mut self, leaf: Leaf) {
        self.wake(leaf);
        let l = self.find(leaf).unwrap_or(NONE);
        self.log(leaf, l, IN_MOVED);
        self.marked.insert(leaf);
    }

    /// What `take_changed`, `take_marks` and `take_moved` would return,
    /// without taking them.
    #[cfg_attr(not(feature = "differential"), allow(dead_code))]
    pub(crate) fn peek(&self) -> (BTreeSet<Leaf>, BTreeSet<Leaf>, BTreeSet<Leaf>) {
        (self.changed.iter().map(|c| c.0).collect(), self.marked.clone(), self.moved.iter().map(|c| c.0).collect())
    }

    /// The leaves marked since the last take.
    pub(crate) fn take_marks(&mut self) -> BTreeSet<Leaf> {
        std::mem::take(&mut self.marked)
    }

    /// The one place a resolved change is recorded. `l` is the leaf's cell.
    fn note(&mut self, leaf: Leaf, l: u32) {
        self.wake(leaf);
        self.log(leaf, l, IN_MOVED);
        self.log(leaf, l, IN_CHANGED);
    }

    /// Add a leaf to one of the two lists, once.
    fn log(&mut self, leaf: Leaf, l: u32, list: u32) {
        if l != NONE {
            if self.is(l, list) {
                return;
            }
            self.flag(l, list, true);
        }
        if list == IN_MOVED { &mut self.moved } else { &mut self.changed }.push((leaf, l));
    }

    fn drain(&mut self, list: u32) -> BTreeSet<Leaf> {
        let log = std::mem::take(if list == IN_MOVED { &mut self.moved } else { &mut self.changed });
        for &(_, l) in &log {
            if l != NONE {
                self.flag(l, list, false);
            }
        }
        log.into_iter().map(|c| c.0).collect()
    }

    /// Leaves whose resolved value moved since the last take.
    pub(crate) fn take_moved(&mut self) -> BTreeSet<Leaf> {
        self.drain(IN_MOVED)
    }

    /// The leaves whose resolved value moved since the last take.
    pub(crate) fn take_changed(&mut self) -> BTreeSet<Leaf> {
        self.drain(IN_CHANGED)
    }

    /// A leaf changed: the watched leaf, and the watched node that owns it
    /// (itself, or the instance an expanded copy belongs to), are woken.
    fn wake(&mut self, leaf: Leaf) {
        // Playhead scrubs, their cancellation and session writes follow
        // this same path. Only clocks whose inputs moved need resampling.
        if (leaf.path.facet == FacetKind::Clock && matches!(leaf.path.field, "t" | "page")) || (!self.watched.is_empty() && self.watched.contains(&leaf)) {
            self.woken.insert(leaf);
        }
        if !self.watched_nodes.is_empty() {
            let owner = leaf.node.expanded_parts().map_or(leaf.node, |(o, _)| o);
            if self.watched_nodes.contains(&owner) {
                self.woken_nodes.insert(owner);
            }
        }
    }

    /// Incrementally watch or unwatch one entity node (`EN-8b`).
    pub(crate) fn watch_node(&mut self, node: NodeId) {
        self.watched_nodes.insert(node);
    }

    pub(crate) fn unwatch_node(&mut self, node: NodeId) {
        self.watched_nodes.remove(&node);
        self.woken_nodes.remove(&node);
    }

    /// Clear and replace watched nodes (only on `rebuild_owners`).
    pub(crate) fn set_watched_nodes(&mut self, nodes: BTreeSet<NodeId>) {
        self.woken_nodes.retain(|n| nodes.contains(n));
        self.watched_nodes = nodes;
    }

    /// The watched nodes woken since the last take.
    pub(crate) fn take_woken_nodes(&mut self) -> BTreeSet<NodeId> {
        std::mem::take(&mut self.woken_nodes)
    }

    /// Incrementally watch or unwatch one leaf (a held trace's or query's input, `EN-8b`).
    pub(crate) fn watch_leaf(&mut self, leaf: Leaf) {
        self.watched.insert(leaf);
    }

    pub(crate) fn unwatch_leaf(&mut self, leaf: Leaf) {
        self.watched.remove(&leaf);
        self.woken.remove(&leaf);
    }

    /// Clear and replace watched leaves (only on `rebuild_owners` / mode switch).
    pub(crate) fn set_watched_leaves(&mut self, leaves: BTreeSet<Leaf>) {
        self.woken.retain(|l| l.path.facet == FacetKind::Clock || leaves.contains(l));
        self.watched = leaves.into_iter().collect();
    }

    /// Whether a watched leaf of `node`'s `kind` facet moved since the last take.
    pub(crate) fn is_woken(&self, node: NodeId, kind: FacetKind) -> bool {
        self.woken.range(first_leaf(node)..).take_while(|l| l.node == node).any(|l| l.path.facet == kind) || (kind == FacetKind::Query && self.query_dep_changed.contains(&node))
    }

    /// The nodes whose watched leaves of `kind` changed since the last
    /// take; those of other kinds stay for their own player.
    pub(crate) fn take_woken(&mut self, kind: FacetKind) -> Vec<NodeId> {
        let mut out: Vec<NodeId> = self.woken.iter().filter(|l| l.path.facet == kind).map(|l| l.node).collect();
        self.woken.retain(|l| l.path.facet != kind);
        out.dedup();
        out
    }

    /// How many times the native that writes `leaf` has run, if one does:
    /// tests use it to check that a change runs only what it reaches.
    pub fn native_runs(&self, leaf: Leaf) -> Option<u64> {
        self.find(leaf).map(|l| self.leaf(l).owner).filter(|o| *o != NONE).map(|o| self.rule(o).runs)
    }

    /// How many times native `k` has run.
    pub fn runs_of(&self, k: NativeKey) -> Option<u64> {
        self.rules.get(&k).map(|c| self.rule(*c).runs)
    }

    /// A layout native's targets as drawn: transitions started for the nodes
    /// whose target moved, from where they are drawn, and every node in
    /// flight eased. Also returns the leaves whose settled target (`g.targets`)
    /// changed, so `Cx::settled` readers wake even at `t == t0`.
    fn glided(&mut self, c: u32, mut values: BTreeMap<Leaf, Value>) -> (BTreeMap<Leaf, Value>, Vec<Leaf>) {
        let Some(mut g) = self.glide.take() else { return (values, Vec::new()) };
        let k = self.rule(c).key;
        let (xp, yp) = xy();
        let mine: BTreeSet<NodeId> = self.rule(c).outs.iter().map(|o| self.leaf(*o).leaf.node).collect();
        let num = |m: &BTreeMap<Leaf, Value>, node: NodeId, path| m.get(&Leaf { node, path }).and_then(|v| v.as_f64());
        let nodes: Vec<NodeId> = values.keys().filter(|l| l.path == xp).map(|l| l.node).collect();
        for node in nodes {
            let (Some(tx), Some(ty)) = (num(&values, node, xp), num(&values, node, yp)) else { continue };
            if (num(&g.targets, node, xp), num(&g.targets, node, yp)) == (Some(tx), Some(ty)) || Some(node) == g.floating {
                continue;
            }
            let shown = |path| self.signal(Leaf { node, path }).filter(|s| s.producer == ProducerId::LAYOUT).and_then(|s| s.value.as_f64());
            let (Some(sx), Some(sy)) = (shown(xp), shown(yp)) else { continue };
            let Some(&(ms, ease)) = g.specs.get(&node) else { continue };
            g.anims.insert(node, Anim { from: [sx, sy], to: [tx, ty], t0: g.clock, ms, ease });
        }
        let mut settled_changed: Vec<Leaf> = values.iter().filter(|(l, v)| g.targets.get(l) != Some(*v)).map(|(l, _)| *l).collect();
        let prev = g.targets_by.remove(&k).unwrap_or_default();
        for l in prev {
            if !values.contains_key(&l)
                && self.find(l).is_none_or(|i| matches!(self.leaf(i).owner, o if o == NONE || o == c))
                && g.targets.remove(&l).is_some()
            {
                settled_changed.push(l);
            }
        }
        let mut next = Vec::with_capacity(values.len());
        for (l, v) in &values {
            g.targets.insert(*l, v.clone());
            next.push(*l);
        }
        if !next.is_empty() {
            g.targets_by.insert(k, next);
        }
        g.apply(&mut values, &|n| mine.contains(&n));
        self.glide = Some(g);
        (values, settled_changed)
    }

    /// Take back the transitions a round trip of layout's targets restarted
    /// since `was` (a gesture set aside around a transaction and put back):
    /// one whose target is where it was goes on as it was, not from where it
    /// is drawn.
    pub(crate) fn glide_keep(&mut self, doc: Tree<'_>, was: Option<Glide>) {
        let (Some(g), Some(was)) = (self.glide.as_mut(), was) else { return };
        let (xp, yp) = xy();
        let mut kept = false;
        for (n, anim) in was.anims {
            let same = [xp, yp].iter().all(|&path| g.targets.get(&Leaf { node: n, path }) == was.targets.get(&Leaf { node: n, path }));
            if same && g.anims.contains_key(&n) {
                g.anims.insert(n, anim);
                kept = true;
            }
        }
        if kept {
            let now = g.clock;
            self.glide_to(doc, now);
        }
    }

    /// Move the transitions in flight to `now` and draw them there. The
    /// nodes in flight before.
    pub(crate) fn glide_to(&mut self, doc: Tree<'_>, now: f64) -> Vec<NodeId> {
        let Some(g) = self.glide.as_mut() else { return Vec::new() };
        g.clock = now;
        let moving: Vec<NodeId> = g.anims.keys().copied().collect();
        if moving.is_empty() {
            return moving;
        }
        let (xp, yp) = xy();
        let mut values: BTreeMap<Leaf, Value> = BTreeMap::new();
        for &n in &moving {
            for p in [xp, yp] {
                let l = Leaf { node: n, path: p };
                if let Some(v) = g.targets.get(&l) {
                    values.insert(l, v.clone());
                }
            }
        }
        g.apply(&mut values, &|_| true);
        let mut changed = Vec::new();
        for (leaf, v) in values {
            if let Some(l) = self.find(leaf)
                && self.leaf(l).by == Some(ProducerId::LAYOUT)
                && self.leaf(l).value.as_ref() != Some(&v)
            {
                let was = self.leaf_mut(l).value.replace(v);
                changed.push((leaf, was));
            }
        }
        self.driven(doc, changed);
        moving
    }

    /// Whether a transition is in flight.
    pub(crate) fn gliding(&self) -> bool {
        self.glide.as_ref().is_some_and(|g| !g.anims.is_empty())
    }

    /// Set an input (`None` clears it) and run the natives that read it.
    pub(crate) fn set_input(&mut self, doc: Tree<'_>, key: InputKey, value: Option<std::sync::Arc<dyn std::any::Any + Send + Sync>>) {
        self.set_input_run(doc, key, value, true);
    }

    /// Set an input (`None` clears it); with `run == false`, its readers wait
    /// for the pass about to come.
    pub(crate) fn set_input_run(&mut self, doc: Tree<'_>, key: InputKey, value: Option<std::sync::Arc<dyn std::any::Any + Send + Sync>>, run: bool) {
        match value {
            Some(v) => {
                self.inputs.insert(key, Held(v));
            }
            None => {
                self.inputs.remove(&key);
            }
        }
        let before = self.queued;
        for k in self.input_readers.get(&key).cloned().unwrap_or_default() {
            if let Some(&c) = self.rules.get(&k) {
                self.poke(c);
            }
        }
        if run && self.queued > before {
            self.run(doc);
        }
    }

    /// Monotonic revision bumped whenever any `NativeKey::Component(_)` is
    /// added, replaced, removed, or finishes running.
    pub(crate) fn components_rev(&self) -> u64 {
        self.components_rev
    }

    /// The cluster natives whose last run found a violated constraint.
    pub(crate) fn violated(&self) -> impl Iterator<Item = NativeKey> + '_ {
        self.violated.iter().copied()
    }

    /// What native `k` handed the store at its last run.
    pub(crate) fn native_extra(&self, k: NativeKey) -> Option<&(dyn std::any::Any + Send + Sync)> {
        self.rules.get(&k).and_then(|c| self.rule(*c).extra.as_ref()).map(|h| &*h.0)
    }

    /// Run the natives `keys` in the next pass (their structure changed).
    pub(crate) fn prime_natives(&mut self, keys: impl IntoIterator<Item = NativeKey>) {
        for k in keys {
            if let Some(&c) = self.rules.get(&k) {
                self.poke(c);
            }
        }
    }

    fn prime_key(&mut self, key: crate::structure::Key) {
        if let Some(ks) = self.key_readers.get(&key) {
            let cells: Vec<u32> = ks.iter().filter_map(|k| self.rules.get(k)).copied().collect();
            for c in cells {
                self.poke(c);
            }
        }
    }

    /// Whether native `k` is up to date: needed, not waiting to run. What the
    /// structure oracle compares (§3.5).
    #[cfg(feature = "structure-oracle")]
    pub(crate) fn native_current(&self, k: NativeKey) -> bool {
        self.rules.get(&k).is_some_and(|c| !self.is(*c, ASLEEP | QUEUED))
    }

    /// The leaves native `k` holds a claim on.
    #[cfg(feature = "structure-oracle")]
    pub(crate) fn claims_of(&self, k: NativeKey) -> BTreeSet<Leaf> {
        self.rules.get(&k).map(|c| self.rule(*c).outs.iter().filter(|o| self.is(**o, CLAIMED)).map(|o| self.leaf(*o).leaf).collect()).unwrap_or_default()
    }

    /// What native `k` handed the store at its last run.
    #[cfg(feature = "structure-oracle")]
    pub(crate) fn native_extra_of(&self, k: NativeKey) -> Option<&(dyn std::any::Any + Send + Sync)> {
        self.native_extra(k)
    }

    /// Drop `k` as a reader of `keys`.
    fn unkey(&mut self, k: NativeKey, keys: &[crate::structure::Key]) {
        for key in keys {
            if let Some(ks) = self.key_readers.get_mut(key) {
                ks.remove(&k);
                if ks.is_empty() {
                    self.key_readers.remove(key);
                }
            }
        }
    }

    /// Drop what waits on the leaves of nodes that went (review of DS-10a,
    /// Sol): nothing is promoted onto a deleted leaf, and producers' `held`
    /// sets do not retain dead leaves. Called before the bindings of those
    /// nodes are dropped.
    pub(crate) fn forget_waiting(&mut self, gone: impl Iterator<Item = NodeId>) {
        for n in gone {
            for l in self.on_node(n) {
                if self.leaf(l).waiting.is_empty() {
                    continue;
                }
                let leaf = self.leaf(l).leaf;
                let owner = self.leaf(l).owner;
                for (p, _) in std::mem::take(&mut self.leaf_mut(l).waiting) {
                    self.unhold(p, leaf);
                    // A rule that outlives this must ask again.
                    if owner != NONE && self.rule(owner).rule.producer() == p {
                        self.flag(l, CLAIMED, false);
                        self.poke(owner);
                    }
                }
                self.conflict(l);
                self.release(l);
            }
        }
    }

    /// Run what waits.
    pub(crate) fn flush(&mut self, doc: Tree<'_>) {
        if self.queued > 0 {
            self.run(doc);
        }
    }

    /// Turn glides off. What is in flight stays where it is drawn until its
    /// layout runs next, and then lands at its target: its layout runs
    /// then.
    pub(crate) fn glide_off(&mut self) {
        let Some(g) = self.glide.take() else { return };
        let (xp, _) = xy();
        for &node in g.anims.keys() {
            let owner = self.find(Leaf { node, path: xp }).map_or(NONE, |l| self.leaf(l).owner);
            if owner != NONE {
                self.poke(owner);
            }
        }
    }

    /// The repeat natives that ran since the last take: a repeat's inputs
    /// changed.
    pub(crate) fn take_ran_repeats(&mut self) -> Vec<NodeId> {
        let ran: Vec<NodeId> = self.ran.iter().filter_map(|k| match k {
            NativeKey::Repeat(r) => Some(*r),
            _ => None,
        }).collect();
        self.ran.retain(|k| !matches!(k, NativeKey::Repeat(_)));
        ran
    }

    /// The cluster natives that ran since their cluster last solved
    /// (`clear_ran`): the clusters something of which changed.
    pub(crate) fn ran_clusters(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.ran.iter().filter_map(|k| match k {
            NativeKey::Cluster(c) => Some(*c),
            _ => None,
        })
    }

    pub(crate) fn ran(&self, k: NativeKey) -> bool {
        self.ran.contains(&k)
    }

    pub(crate) fn clear_ran(&mut self, k: NativeKey) {
        self.ran.remove(&k);
    }

    /// The native cells' keys.
    pub(crate) fn native_keys(&self) -> impl Iterator<Item = NativeKey> + '_ {
        crate::work::visit_map(crate::work::GRAPH_NATIVES, self.rules.len());
        self.rules.keys().copied()
    }

    /// The rule of native `k`, if there is one.
    pub(crate) fn native(&self, k: NativeKey) -> Option<&dyn Native> {
        self.rules.get(&k).map(|c| &*self.rule(*c).rule)
    }

    /// Make, replace or drop native cells as one batch (`None` drops), then
    /// run the ones made and what read what was dropped (handoff §4.10:
    /// natives are made where structure changes, not inside a pass). A
    /// native kept with the same rule is left as it is; `rooted` ones run
    /// whether or not anything observed needs them. Without `run` they wait
    /// for the next pass: one about to run over the same change.
    pub(crate) fn set_natives(&mut self, doc: Tree<'_>, batch: Vec<(NativeKey, Option<(std::sync::Arc<dyn Native>, bool)>)>, run: bool) {
        // The leaves the natives made in this batch will write: a claim a
        // dropped native held on one passes to its new owner, so what it
        // last wrote stands (a warm start, and what a first solve that does
        // not converge keeps) when islands merge or split.
        let incoming: BTreeMap<Leaf, ProducerId> = batch.iter().filter_map(|(_, n)| n.as_ref()).flat_map(|(r, _)| r.outputs().iter().map(move |o| (*o, r.producer()))).collect();
        let mut released: Vec<u32> = Vec::new();
        // The outputs of both, held until the end: a loop cut on the way may
        // take the last reader of one.
        let mut loose: Vec<u32> = Vec::new();
        let mut runs_of: BTreeMap<NativeKey, u64> = BTreeMap::new();
        if batch.iter().any(|(k, _)| matches!(k, NativeKey::Component(_))) {
            self.components_rev += 1;
        }
        for (k, new) in &batch {
            let Some(&c) = self.rules.get(k) else { continue };
            self.violated.remove(k);
            self.edge_changed.insert(CellId::Native(*k));
            let producer = self.rule(c).rule.producer();
            if new.is_none()
                && producer == ProducerId::LAYOUT
                && let Some(g) = self.glide.as_mut()
                && let Some(prev) = g.targets_by.remove(k)
            {
                for l in prev {
                    if !incoming.contains_key(&l) {
                        g.targets.remove(&l);
                    }
                }
            }
            if !self.rule(c).reads.is_empty() {
                self.note_edge_gone();
            }
            for lane in [Lane::Above, Lane::Beneath] {
                while let n @ 1.. = self.lane(c, lane).len() as u32 {
                    self.unlink(c, n - 1, lane);
                }
            }
            let r = self.rule_mut(c);
            let (keys, inputs, outs, errored) = (std::mem::take(&mut r.keys), std::mem::take(&mut r.inputs), std::mem::take(&mut r.outs), r.errored);
            runs_of.insert(*k, r.runs);
            self.unkey(*k, &keys);
            for i in inputs {
                if let Some(ns) = self.input_readers.get_mut(&i) {
                    ns.remove(k);
                }
            }
            for o in outs {
                let leaf = self.leaf(o).leaf;
                self.leaf_mut(o).owner = NONE;
                // Only an error it wrote: a binding's own stays.
                if errored && self.leaf(o).formula.is_none() && self.clear_error(o) {
                    self.touch(o, NONE);
                }
                if self.is(o, CLAIMED) && incoming.get(&leaf) != Some(&producer) {
                    self.flag(o, CLAIMED, false);
                    self.unhold(producer, leaf);
                    if self.withdraw(o, producer) {
                        released.push(o);
                    }
                }
                self.leaf_mut(o).named += 1;
                loose.push(o);
            }
            self.unblock(c);
            self.unqueue(c);
            if self.is(c, ASLEEP) {
                self.asleep -= 1;
            }
            self.native_problems.remove(k);
            self.rules.remove(k);
            self.cells[c as usize] = Cell::new(Body::Free);
            self.free.push(c);
        }
        for (k, new) in batch {
            let Some((rule, rooted)) = new else { continue };
            self.edge_changed.insert(CellId::Native(k));
            let outs: Vec<u32> = rule.outputs().iter().map(|o| self.cell(*o)).collect();
            let c = self.add(Body::Rule(Box::new(RuleCell {
                key: k,
                rule,
                outs: outs.clone(),
                reads: Vec::new(),
                base: Vec::new(),
                runs: runs_of.get(&k).copied().unwrap_or(0),
                errored: false,
                inputs: Vec::new(),
                extra: None,
                keys: Vec::new(),
            })));
            self.flag(c, ROOTED, rooted);
            self.rules.insert(k, c);
            for o in outs {
                let x = self.leaf_mut(o);
                debug_assert!(x.owner == NONE || x.owner == c, "{} owned twice", x.leaf);
                x.owner = c;
                x.named += 1;
                // Readers of its outputs now read through it.
                self.touch(o, c);
                loose.push(o);
            }
            self.queue(c);
        }
        for &o in &loose {
            self.rewired(o);
        }
        // Released leaves read as they would without a native: say so.
        for o in released {
            if !self.is(o, PREVIEWED) && self.shown(doc, o).is_some() {
                let leaf = self.leaf(o).leaf;
                self.note(leaf, o);
            }
            self.touch(o, NONE);
        }
        for o in loose {
            self.leaf_mut(o).named -= 1;
            self.release(o);
        }
        if run {
            self.run(doc);
        }
    }
}

#[cfg(any(test, feature = "differential"))]
impl Reactive {
    /// What is not as it should be: links whose ends disagree, a cell no
    /// higher than what it reads, a formula or rule that would give something
    /// else if it ran now, and a loop reported where there is none.
    pub(crate) fn audit(&mut self, doc: Tree<'_>) -> Vec<String> {
        let mut out = Vec::new();
        if self.queued > 0 {
            return out;
        }
        for c in self.runners().collect::<Vec<_>>() {
            let name = self.name(c);
            for (slot, i) in self.inputs(c).iter().enumerate() {
                if i.at == NONE {
                    if !self.is(c, BLOCKED | ASLEEP) {
                        out.push(format!("{name:?} leaves out {} and is not blocked", self.leaf(i.cell).leaf));
                    }
                    continue;
                }
                let o = self.leaf(i.cell).readers[i.at as usize];
                if (o.cell, o.slot as usize) != (c, slot) {
                    out.push(format!("{name:?} and {} disagree", self.leaf(i.cell).leaf));
                }
                let r = self.runner(i.cell);
                if r != NONE && r != c && !i.loose && self.height(r) >= self.height(c) {
                    out.push(format!("{name:?} at {} reads {:?} at {}", self.height(c), self.name(r), self.height(r)));
                }
            }
            if !self.is(c, BLOCKED) && self.stands(c).1 != self.wants(c).1 {
                out.push(format!("{name:?} is at stage {} and should be at {}", self.stands(c).1, self.wants(c).1));
            }
            if self.is(c, ASLEEP) || self.behind_above(c) {
                continue;
            }
            if let Some(input) = self.input_at(c) {
                for (k, f) in input.fields.iter().enumerate().filter(|(_, f)| !f.kept) {
                    let (now, _) = self.field(doc, c, k);
                    let same = match &now {
                        Ok(v) => f.error.is_none() && f.value.as_ref() == Some(v),
                        Err(why) => f.error.as_ref() == Some(why),
                    };
                    if !same && !self.is(c, BLOCKED) {
                        out.push(format!("{name:?}: {} is {:?} {:?} and should be {now:?}", f.name, f.value, f.error));
                    }
                }
                continue;
            }
            let reads: Vec<u32> = if let CellId::Leaf(leaf) = name {
                self.remember(doc, c);
                let (now, reads, _) = self.evaluate(doc, c, true);
                let same = match (&now, self.errors.get(&leaf)) {
                    (Ok(v), None) => self.leaf(c).value.as_ref() == Some(v),
                    (Err(e), Some(was)) => e == was,
                    _ => false,
                };
                if !same && !self.is(c, BLOCKED) {
                    out.push(format!("{name:?} is {:?} {:?} and should be {now:?}", self.leaf(c).value, self.errors.get(&leaf)));
                }
                reads.into_iter().filter_map(|l| self.find(l)).collect()
            } else {
                let rule = self.rule(c).rule.clone();
                self.walk += 2;
                let mut cx = Cx { doc, graph: &*self, me: c, producer: rule.producer(), run: self.walk, reads: Default::default(), base: Default::default(), inputs: Default::default(), marks: Default::default(), extra: Default::default(), keyed: rule.keyed(), keys: Default::default() };
                let now = rule.compute(&mut cx);
                let reads = cx.reads.into_inner().cells;
                if let Ok(values) = &now
                    && !self.is(c, BLOCKED)
                    && !rule.history()
                    && self.glide.is_none()
                {
                    for &o in &self.rule(c).outs {
                        let x = self.leaf(o);
                        let held = if x.by == Some(rule.producer()) { x.value.clone() } else { x.waiting.iter().find(|w| w.0 == rule.producer()).map(|w| w.1.clone()) };
                        if held.as_ref() != values.get(&x.leaf) {
                            out.push(format!("{name:?} holds {} at {held:?} and should at {:?}", x.leaf, values.get(&x.leaf)));
                        }
                    }
                }
                reads
            };
            if self.is(c, BLOCKED) {
                let settled = self.cells[c as usize].runs <= RUNS;
                if settled && !reads.iter().any(|l| *l == c || self.closes(c, *l)) {
                    out.push(format!("{name:?} says it is on a loop and is not: {:?}", self.errors.get(&match name { CellId::Leaf(l) => l, CellId::Native(_) => self.rule(c).outs.first().map(|o| self.leaf(*o).leaf).unwrap_or(self.leaf(reads[0]).leaf) })));
                }
            }
        }
        out
    }
}

/// The least leaf of `node`, where its cells start in leaf order.
fn first_leaf(node: NodeId) -> Leaf {
    let first = *FacetKind::ALL.iter().min().expect("facet kinds");
    Leaf { node, path: crate::facet::LeafPath { facet: first, field: "" } }
}

/// Resolve a binding cell's `@name` context providers and boundary type
/// through a recording `Tree`, returning `(ctx, tracks, declared, keys)` so
/// any future touch on a recorded key re-checks this cell automatically (EN-7).
fn resolve_cell_structure(
    doc: Tree<'_>,
    leaf: Leaf,
    expr: &Expr,
    tokens: &BTreeMap<String, Leaf>,
) -> (BTreeMap<String, Leaf>, bool, Option<Box<(crate::types::Type, NodeId)>>, Vec<crate::structure::Key>) {
    let rec = crate::structure::Recorder::default();
    let rdoc = doc.recording(&rec);
    let ctx: BTreeMap<String, Leaf> = expr
        .tokens()
        .into_iter()
        .filter_map(|n| crate::palette::provided(rdoc, leaf.node, &n, tokens).map(|l| (n, l)))
        .collect();
    let mut has_deref = false;
    expr.walk(&mut |e| has_deref |= matches!(e, Expr::Call(name, _) if name == "deref"));
    // Always call `types::declared(rdoc, leaf)` unconditionally so `args.*` and
    // `port.signal` cells record their boundary type keys even when `has_deref`.
    let declared = crate::types::declared(rdoc, leaf).map(Box::new);
    (ctx, has_deref || declared.is_some(), declared, rec.into_inner())
}

/// A bound value as its leaf holds it: SVG path data on a geometry leaf
/// (`path.d`) becomes geometry (plans/specs/plot.md §2), and a quoted word
/// on a text leaf is text.
pub(crate) fn as_leaf_kind(path: crate::facet::LeafPath, v: Value, last: Option<&Value>) -> Result<Value, crate::expr::EvalError> {
    // What draws a typed array draws its numbers. What holds many has it as it is.
    let many = |v: &Value| v.field("series").is_some() || v.field("dots").is_some();
    let kept = path.kind() == crate::value::ValueKind::Any || path.kind() == crate::value::ValueKind::Geometry && many(&v);
    let v = if kept { v } else { crate::array::listed(v) };
    match v {
        Value::Record { .. } if path.kind() == crate::value::ValueKind::Geometry && many(&v) => {
            let previous = match last {
                Some(Value::Geometry(g)) => g.series().map(|s| s.as_ref()),
                _ => None,
            };
            crate::retained::Series::resolve(&v, previous)
                .map(|s| Value::Geometry(std::sync::Arc::new(crate::geometry::Geometry::from_series(s))))
                .ok_or_else(|| crate::expr::EvalError::Type(if v.field("dots").is_some() { "points are a Float32Array of x and y in turn, 1,000,000 of them at most" } else { "Invalid series columns or projection" }.into()))
        }
        // Text on a path is SVG path data.
        Value::Str(text) | Value::Enum(text) if path.kind() == crate::value::ValueKind::Geometry => crate::geometry::Geometry::from_svg_path(&text)
            .map(|g| Value::Geometry(std::sync::Arc::new(g)))
            .map_err(crate::expr::EvalError::Type),
        // Numbers on a path are its points, x and y interleaved (a code
        // model's `xy`, bitter-lesson BL-6): one polyline; a NaN pair breaks it.
        Value::Series { data, .. } if path.kind() == crate::value::ValueKind::Geometry => {
            let mut path = kurbo::BezPath::new();
            let mut open = false;
            for p in data.chunks_exact(2) {
                if !(p[0].is_finite() && p[1].is_finite()) {
                    open = false;
                } else if open {
                    path.line_to((p[0], p[1]));
                } else {
                    path.move_to((p[0], p[1]));
                    open = true;
                }
            }
            Ok(Value::Geometry(std::sync::Arc::new(crate::geometry::Geometry::from_bez(&path))))
        }
        // Text on a choice leaf names the option (`{= 'evenodd'}`), and a
        // choice on a text leaf is its word.
        Value::Str(text) if path.kind() == crate::value::ValueKind::Enum => Ok(Value::Enum(text)),
        Value::Enum(text) if path.kind() == crate::value::ValueKind::Str => Ok(Value::Str(text)),
        // `#rrggbb[aa]` on a colour leaf is that colour (a code model's
        // scene says its colours in text).
        Value::Str(text) if path.kind() == crate::value::ValueKind::Color => crate::compose::hex_color(&text).ok_or_else(|| crate::expr::EvalError::Type(format!("\"{text}\" is not a #rrggbb colour"))),
        // Three numbers on a vector leaf are that vector (a code model's
        // scene gives 3D poses as arrays).
        Value::Series { data, .. } if path.kind() == crate::value::ValueKind::Vec3 && data.len() == 3 => Ok(Value::Vec3([data[0], data[1], data[2]])),
        v => Ok(v),
    }
}

/// How a boundary leaf is named in its type error: an argument by its
/// name, a port's signal by the port's name.
fn boundary_name(doc: Tree<'_>, leaf: Leaf) -> String {
    match leaf.path.facet {
        crate::facet::FacetKind::Port => doc.get::<crate::facet::Name>(leaf.node).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).unwrap_or("port").to_owned(),
        _ => leaf.path.field.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    //! Native cells (handoff §4.10, RE-5.3 step 2), with test natives over
    //! a small document.
    use super::*;
    use crate::{Actor, Op, Slot, StoreCore, TransactionInput};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn leaf(node: NodeId, path: &str) -> Leaf {
        Leaf { node, path: path.parse().expect("declared") }
    }

    fn tx(ops: Vec<Op>) -> TransactionInput {
        TransactionInput { label: "t".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops, exact: false }
    }

    fn set(store: &mut StoreCore, l: Leaf, slot: Slot) {
        store.apply(tx(vec![Op::Set { id: l.node, path: l.path, slot }])).expect("applies");
    }

    fn num(store: &StoreCore, l: Leaf) -> Option<f64> {
        store.reactive.read(Tree::of(&store.docs), l).and_then(|v| v.as_f64())
    }

    /// A document of rects named in `xml` (`<rect id="$a" …/>`), by name.
    fn doc(xml: &str) -> (StoreCore, BTreeMap<String, NodeId>) {
        let mut store = StoreCore::new();
        let src = format!(r#"<edit><composition name="c" dims="2d">{xml}</composition></edit>"#);
        let plan = crate::edit::plan(&store, &src, None).unwrap_or_else(|f| panic!("{}", f.message()));
        let names = plan.aliases.clone();
        store.apply(tx(plan.ops)).expect("applies");
        (store, names)
    }

    /// `to = f(the values of from)`, counting its runs. `pick` chooses
    /// which of `from` it reads, by the value of its first: a read that
    /// changes with values.
    #[derive(Debug)]
    struct Test {
        outputs: BTreeSet<Leaf>,
        from: Vec<Leaf>,
        to: Vec<Leaf>,
        runs: Arc<AtomicUsize>,
        mode: Mode,
    }

    #[derive(Debug, Clone, Copy)]
    enum Mode {
        /// Each output is the sum of `from`, times its position plus one.
        Sum,
        /// Reads `from[0]`, then `from[1 + that value]`: the output is it.
        Pick,
        /// Fails.
        Fail(bool),
        /// The first output only, from the second `from` alone.
        Partial,
        /// The sum, failing with Error at 10 or more and KeepLast below 0.
        Cond,
    }

    impl Native for Test {
        fn producer(&self) -> ProducerId {
            TEST
        }
        fn outputs(&self) -> &BTreeSet<Leaf> {
            &self.outputs
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn compute(&self, cx: &mut Cx<'_>) -> Result<BTreeMap<Leaf, Value>, Failure> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            let n = |v: Option<Value>| v.and_then(|v| v.as_f64()).unwrap_or(0.0);
            match self.mode {
                Mode::Sum => {
                    let sum: f64 = self.from.iter().map(|l| n(cx.read(*l))).sum();
                    Ok(self.to.iter().enumerate().map(|(i, l)| (*l, Value::Number(sum * (i + 1) as f64))).collect())
                }
                Mode::Pick => {
                    let i = n(cx.read(self.from[0])) as usize;
                    let v = n(cx.read(self.from[1 + i]));
                    Ok(self.to.iter().map(|l| (*l, Value::Number(v))).collect())
                }
                Mode::Fail(keep) => {
                    let _ = cx.read(self.from[0]);
                    Err(if keep { Failure::KeepLast("did not converge".into()) } else { Failure::Error("broken".into()) })
                }
                Mode::Partial => Ok(BTreeMap::from([(self.to[0], Value::Number(n(cx.read(self.from[1]))))])),
                Mode::Cond => {
                    let sum: f64 = self.from.iter().map(|l| n(cx.read(*l))).sum();
                    if sum >= 10.0 {
                        Err(Failure::Error("too big".into()))
                    } else if sum < 0.0 {
                        Err(Failure::KeepLast("below zero".into()))
                    } else {
                        Ok(self.to.iter().map(|l| (*l, Value::Number(sum))).collect())
                    }
                }
            }
        }
    }

    /// The test natives' producer: not one the store's pipeline publishes.
    const TEST: ProducerId = ProducerId(900);

    fn native(store: &mut StoreCore, key: u32, from: Vec<Leaf>, to: Vec<Leaf>, mode: Mode, rooted: bool) -> Arc<AtomicUsize> {
        let runs = Arc::new(AtomicUsize::new(0));
        let rule = Arc::new(Test { outputs: to.iter().copied().collect(), from, to: to.clone(), runs: runs.clone(), mode });
        let k = NativeKey::Test(to[0].node, key);
        store.reactive.set_natives(Tree::of(&store.docs), vec![(k, Some((rule as Arc<dyn Native>, rooted)))], true);
        runs
    }

    #[test]
    fn a_reader_of_a_native_runs_once_per_pass_after_it() {
        // c.w reads both a.w and the native's b.h, which reads a.w: a
        // diamond through the native.
        let (mut s, n) = doc(r#"<rect id="$a" w="10" h="1"/><rect id="$b" w="1" h="1"/><rect id="$c" w="{= $b.size.h + $a.size.w}" h="1"/>"#);
        let (a, b, c) = (n["$a"], n["$b"], n["$c"]);
        let runs = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Sum, true);
        assert_eq!(num(&s, leaf(b, "size.h")), Some(10.0));
        assert_eq!(num(&s, leaf(c, "size.w")), Some(20.0));
        let (r0, e0) = (runs.load(Ordering::SeqCst), s.reactive.evaluations);
        // A constant-only transaction re-runs it.
        set(&mut s, leaf(a, "size.w"), Slot::Const(Value::Number(7.0)));
        assert_eq!(num(&s, leaf(b, "size.h")), Some(7.0));
        assert_eq!(num(&s, leaf(c, "size.w")), Some(14.0));
        assert_eq!(runs.load(Ordering::SeqCst) - r0, 1, "the native runs once");
        assert_eq!(s.reactive.evaluations - e0, 1, "c once (a native counts its own runs)");
    }

    #[test]
    fn only_the_readers_of_an_output_that_moved_run_and_a_released_one_falls_back() {
        let (mut s, n) = doc(r#"<rect id="$a" w="0" h="1"/><rect id="$z" w="3" h="1"/><rect id="$b" w="5" h="6"/><rect id="$c" w="{= $b.size.w + 1}" h="{= $b.size.h + 1}"/>"#);
        let (a, z, b, c) = (n["$a"], n["$z"], n["$b"], n["$c"]);
        // b.w = 0·1, b.h = 0·2: both 0 at first.
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.w"), leaf(b, "size.h")], Mode::Sum, true);
        assert_eq!((num(&s, leaf(c, "size.w")), num(&s, leaf(c, "size.h"))), (Some(1.0), Some(1.0)));
        // Replaced by one that writes only b.w, from z: b.h is released and
        // reads its constant again.
        let _ = native(&mut s, 0, vec![leaf(a, "size.w"), leaf(z, "size.w")], vec![leaf(b, "size.w"), leaf(b, "size.h")], Mode::Partial, true);
        assert_eq!(num(&s, leaf(b, "size.h")), Some(6.0));
        assert_eq!(num(&s, leaf(c, "size.h")), Some(7.0));
        assert_eq!(num(&s, leaf(c, "size.w")), Some(4.0));
        // z moves b.w only: c.h does not run.
        let e0 = s.reactive.evaluations;
        set(&mut s, leaf(z, "size.w"), Slot::Const(Value::Number(8.0)));
        assert_eq!(num(&s, leaf(c, "size.w")), Some(9.0));
        assert_eq!(s.reactive.evaluations - e0, 1, "c.w (a native counts its own runs)");
        // It no longer reads a: a change there does not run it.
        let e0 = s.reactive.evaluations;
        set(&mut s, leaf(a, "size.w"), Slot::Const(Value::Number(4.0)));
        assert_eq!(s.reactive.evaluations - e0, 0, "its reads are what it read last");
        // Dropped, its claim goes and b.w reads its constant.
        s.reactive.set_natives(Tree::of(&s.docs), vec![(NativeKey::Test(b, 0), None)], true);
        assert_eq!(num(&s, leaf(c, "size.w")), Some(6.0));
        assert!(s.reactive.published_by(TEST).is_empty());
    }

    #[test]
    fn a_native_reads_beneath_its_own_claim_without_a_cycle() {
        // b.w = b.w (beneath) + a.w: it reads the leaf it writes.
        let (mut s, n) = doc(r#"<rect id="$a" w="2" h="1"/><rect id="$b" w="10" h="1"/>"#);
        let (a, b) = (n["$a"], n["$b"]);
        let runs = native(&mut s, 0, vec![leaf(b, "size.w"), leaf(a, "size.w")], vec![leaf(b, "size.w")], Mode::Sum, true);
        assert_eq!(num(&s, leaf(b, "size.w")), Some(12.0));
        assert!(s.reactive.native_problems.is_empty() && s.reactive.errors.is_empty());
        // Its own claim does not feed it back.
        let r0 = runs.load(Ordering::SeqCst);
        set(&mut s, leaf(a, "size.w"), Slot::Const(Value::Number(3.0)));
        assert_eq!(num(&s, leaf(b, "size.w")), Some(13.0));
        assert_eq!(runs.load(Ordering::SeqCst) - r0, 1);
        // The author's constant beneath it still reaches it.
        set(&mut s, leaf(b, "size.w"), Slot::Const(Value::Number(20.0)));
        assert_eq!(num(&s, leaf(b, "size.w")), Some(23.0));
    }

    #[test]
    fn a_cycle_through_a_native_is_an_error_and_recovers_when_it_goes() {
        let (mut s, n) = doc(r#"<rect id="$a" w="1" h="1"/><rect id="$b" w="1" h="1"/>"#);
        let (a, b) = (n["$a"], n["$b"]);
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Sum, true);
        // a.w reads the native's output: a cycle.
        set(&mut s, leaf(a, "size.w"), Slot::bound(crate::expr::Expr::parse(&format!("{b}.size.h + 1")).unwrap()));
        let failed = s.reactive.errors.contains_key(&leaf(a, "size.w")) || s.reactive.errors.contains_key(&leaf(b, "size.h"));
        assert!(failed, "a cycle is reported: {:?}", s.reactive.errors);
        // Unbound again, it settles.
        set(&mut s, leaf(a, "size.w"), Slot::Const(Value::Number(5.0)));
        assert_eq!(num(&s, leaf(b, "size.h")), Some(5.0));
        assert!(s.reactive.errors.is_empty(), "{:?}", s.reactive.errors);
    }

    #[test]
    fn a_native_raised_over_a_cell_still_queued_runs_again_after_it() {
        // The native reads sel, then from[1 + sel]: at first a.w, then the
        // top of a chain of bindings that a.w also feeds. One transaction
        // moves both: the native must not keep the chain's old value.
        let (mut s, n) = doc(r#"<rect id="$sel" w="0" h="1"/><rect id="$a" w="1" h="1"/><rect id="$p" w="{= $a.size.w + 1}" h="1"/><rect id="$q" w="{= $p.size.w + 1}" h="1"/><rect id="$r" w="{= $q.size.w + 1}" h="1"/><rect id="$out" w="0" h="1"/>"#);
        let (sel, a, r, out) = (n["$sel"], n["$a"], n["$r"], n["$out"]);
        let _ = native(&mut s, 0, vec![leaf(sel, "size.w"), leaf(a, "size.w"), leaf(r, "size.w")], vec![leaf(out, "size.w")], Mode::Pick, true);
        assert_eq!(num(&s, leaf(out, "size.w")), Some(1.0));
        // A second native reads its output: it must see one value, not a
        // provisional one first.
        let reader = native(&mut s, 1, vec![leaf(out, "size.w")], vec![leaf(out, "size.h")], Mode::Sum, true);
        let r0 = reader.load(Ordering::SeqCst);
        s.apply(tx(vec![
            Op::Set { id: sel, path: "size.w".parse().unwrap(), slot: Slot::Const(Value::Number(1.0)) },
            Op::Set { id: a, path: "size.w".parse().unwrap(), slot: Slot::Const(Value::Number(10.0)) },
        ]))
        .expect("applies");
        assert_eq!(num(&s, leaf(r, "size.w")), Some(13.0));
        assert_eq!(num(&s, leaf(out, "size.w")), Some(13.0), "the native read the chain once it was current");
        assert_eq!(reader.load(Ordering::SeqCst) - r0, 1, "its reader ran once, on the final value");
    }

    #[test]
    fn a_binding_blocked_on_a_cycle_recovers_when_another_drops_the_edge() {
        // x reads y through px, y reads x through py: a cycle. Pointing py
        // elsewhere is a value change at y alone; x's read of y was never
        // made an edge, so only the retry (the kernel's R6) frees it.
        // y runs first and reads x; x then finds the cycle and is blocked.
        let (mut s, n) = doc(r#"<rect id="$y" w="{= deref($py.let.value, 'size.w', 0) + 1}" h="1"/><rect id="$x" w="{= deref($px.let.value, 'size.w', 0)}" h="1"/><rect id="$z" w="5" h="1"/><let id="$px" value="0"/><let id="$py" value="0"/>"#);
        let (x, y, z, px, py) = (n["$x"], n["$y"], n["$z"], n["$px"], n["$py"]);
        s.apply(tx(vec![
            Op::Set { id: px, path: "let.value".parse().unwrap(), slot: Slot::Const(Value::Ref(y)) },
            Op::Set { id: py, path: "let.value".parse().unwrap(), slot: Slot::Const(Value::Ref(x)) },
        ]))
        .expect("applies");
        assert!(s.reactive.errors.contains_key(&leaf(x, "size.w")), "x is blocked on the cycle: {:?}", s.reactive.errors);
        s.reactive.preview(Tree::of(&s.docs), leaf(py, "let.value"), Value::Ref(z));
        assert_eq!(num(&s, leaf(y, "size.w")), Some(6.0));
        assert_eq!(num(&s, leaf(x, "size.w")), Some(6.0), "x recovered: {:?}", s.reactive.errors);
        assert!(s.reactive.errors.is_empty(), "{:?}", s.reactive.errors);
    }

    #[test]
    fn a_native_nothing_needs_rests_and_runs_when_read() {
        let (mut s, n) = doc(r#"<rect id="$a" w="1" h="1"/><rect id="$b" w="1" h="1"/>"#);
        let (a, b) = (n["$a"], n["$b"]);
        let runs = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Sum, false);
        let unneeded: BTreeSet<CellId> = s.reactive.cells_of(&BTreeSet::from([b])).into_iter().collect();
        assert!(unneeded.contains(&CellId::Native(NativeKey::Test(b, 0))));
        s.reactive.rest(unneeded);
        let r0 = runs.load(Ordering::SeqCst);
        s.reactive.preview(Tree::of(&s.docs), leaf(a, "size.w"), Value::Number(4.0));
        assert_eq!(runs.load(Ordering::SeqCst), r0, "not run while nothing needs it");
        assert!(s.reactive.is_stale(leaf(b, "size.h")));
        // Read from outside the graph, it is needed and brought up to date.
        s.reactive.need(Tree::of(&s.docs), &BTreeSet::from([leaf(b, "size.h")]));
        assert_eq!(num(&s, leaf(b, "size.h")), Some(4.0));
        // A rooted one runs regardless.
        let rooted = native(&mut s, 1, vec![leaf(a, "size.w")], vec![leaf(b, "size.w")], Mode::Sum, true);
        s.reactive.rest(s.reactive.cells_of(&BTreeSet::from([b])));
        let c = s.reactive.rules[&NativeKey::Test(b, 1)];
        assert!(!s.reactive.is(c, ASLEEP), "a rooted native never rests");
        let _ = rooted;
    }

    #[test]
    fn a_failing_native_fails_its_readers_or_keeps_its_last_claims() {
        let (mut s, n) = doc(r#"<rect id="$a" w="1" h="1"/><rect id="$b" w="1" h="1"/><rect id="$c" w="{= $b.size.h + 1}" h="1"/>"#);
        let (a, b, c) = (n["$a"], n["$b"], n["$c"]);
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Sum, true);
        assert_eq!(num(&s, leaf(c, "size.w")), Some(2.0));
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Fail(true), true);
        assert_eq!(num(&s, leaf(c, "size.w")), Some(2.0), "KeepLast: the claim stands");
        assert!(s.reactive.native_problems.contains_key(&NativeKey::Test(b, 0)));
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Fail(false), true);
        assert!(s.reactive.errors.get(&leaf(c, "size.w")).is_some_and(|e| e.contains("depends on")), "{:?}", s.reactive.errors);
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Sum, true);
        assert!(s.reactive.errors.is_empty(), "{:?}", s.reactive.errors);
    }

    #[test]
    fn a_formula_reruns_when_the_fields_it_reads_change() {
        let (mut s, n) = doc(
            r#"<let id="$i" value="0"/><rect id="$x" w="{= $i.let.value.x + 1}" h="{= $i.let.value.at.y}"/><rect id="$g" w="{= get($i.let.value, 'x', 5) + get($i.let.value, 'z', 7)}" h="{= with(v = $i.let.value, v.x + v.y)}"/>"#,
        );
        let (i, x, g) = (n["$i"], n["$x"], n["$g"]);
        let host = s.register_producer("host");
        let rec = |fields: &[(&str, f64)], at: f64| {
            let mut f: Vec<(&str, Value)> = fields.iter().map(|(k, v)| (*k, Value::Number(*v))).collect();
            f.push(("at", Value::record("record", vec![("y", Value::Number(at))])));
            BTreeMap::from([(leaf(i, "let.value"), Value::record("record", f))])
        };
        let all = |s: &StoreCore| [num(s, leaf(x, "size.w")), num(s, leaf(x, "size.h")), num(s, leaf(g, "size.w")), num(s, leaf(g, "size.h"))];
        let mut step = |s: &mut StoreCore, v, runs: u64| {
            let before = s.reactive.evaluations;
            s.publish(host, v);
            assert_eq!(s.reactive.evaluations - before, runs);
            all(s)
        };
        step(&mut s, rec(&[("x", 1.0), ("y", 2.0)], 3.0), 4);
        assert_eq!(step(&mut s, rec(&[("x", 1.0), ("y", 9.0)], 3.0), 1), [Some(2.0), Some(3.0), Some(8.0), Some(10.0)], "only the one that reads it whole");
        assert_eq!(step(&mut s, rec(&[("x", 1.0), ("y", 9.0)], 4.0), 2)[1], Some(4.0));
        assert_eq!(step(&mut s, rec(&[("x", 2.0), ("y", 9.0)], 4.0), 3)[0], Some(3.0));
        // Another shape: everything looks again.
        assert_eq!(step(&mut s, rec(&[("x", 2.0), ("y", 9.0), ("z", 1.0)], 4.0), 4)[2], Some(3.0));
        // Asleep, it hears of the same changes and of no others.
        let c = s.reactive.cells_of(&BTreeSet::from([x]));
        s.reactive.rest(c.clone());
        step(&mut s, rec(&[("x", 2.0), ("y", 8.0), ("z", 1.0)], 4.0), 1);
        assert!(!s.reactive.is_stale(leaf(x, "size.w")));
        step(&mut s, rec(&[("x", 3.0), ("y", 8.0), ("z", 1.0)], 4.0), 2);
        assert!(s.reactive.is_stale(leaf(x, "size.w")) && !s.reactive.is_stale(leaf(x, "size.h")));
        s.reactive.wake_cells(Tree::of(&s.docs), c);
        assert_eq!(all(&s)[0], Some(4.0));
    }

    #[test]
    fn a_formula_follows_a_field_of_a_record_in_a_record() {
        let (mut s, n) = doc(
            r#"<let id="$i" value="0"/><rect id="$x" w="{= get(get($i.let.value, 'data', record()), 'a', 0)}" h="{= $i.let.value.data.b + get(get($i.let.value, 'data', 0), 'a', 0)}"/><rect id="$g" w="{= with(d = get($i.let.value, 'data', record()), d.b + $i.let.value.data.a)}"/>"#,
        );
        let i = n["$i"];
        let host = s.register_producer("host");
        let mut step = |s: &mut StoreCore, [a, b, c]: [f64; 3], runs: u64| {
            let data = Value::record("record", [("a", a), ("b", b), ("c", c)].map(|(k, v)| (k, Value::Number(v))));
            let before = s.reactive.evaluations;
            s.publish(host, BTreeMap::from([(leaf(i, "let.value"), Value::record("record", [("data", data)]))]));
            assert_eq!(s.reactive.evaluations - before, runs);
            [num(s, leaf(n["$x"], "size.w")), num(s, leaf(n["$x"], "size.h")), num(s, leaf(n["$g"], "size.w"))]
        };
        assert_eq!(step(&mut s, [1., 2., 3.], 3), [Some(1.), Some(3.), Some(3.)]);
        step(&mut s, [1., 2., 4.], 1);
        assert_eq!(step(&mut s, [1., 5., 4.], 2), [Some(1.), Some(6.), Some(6.)]);
        assert_eq!(step(&mut s, [7., 5., 4.], 3), [Some(7.), Some(12.), Some(12.)]);
    }

    #[test]
    fn a_native_claims_a_leaf_again_when_a_host_releases_it() {
        let (mut s, n) = doc(r#"<rect id="$a" w="3" h="1"/><rect id="$b" w="1" h="1"/>"#);
        let (a, b) = (n["$a"], n["$b"]);
        let host = s.register_producer("host");
        s.publish(host, BTreeMap::from([(leaf(b, "size.h"), Value::Number(9.0))]));
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Sum, true);
        assert_eq!(num(&s, leaf(b, "size.h")), Some(9.0));
        s.publish(host, BTreeMap::new());
        assert_eq!(num(&s, leaf(b, "size.h")), Some(3.0), "the native's claim, once the host's is gone");
        assert!(s.reactive.driven_by(leaf(b, "size.h"), TEST));
    }

    #[test]
    fn a_reader_queued_on_its_own_runs_after_a_native_its_input_raised() {
        // As in the R5 test, the native is raised over the chain; its reader
        // is also queued by an input of its own and must wait for it.
        let (mut s, n) = doc(r#"<rect id="$sel" w="0" h="1"/><rect id="$a" w="1" h="1"/><rect id="$p" w="{= $a.size.w + 1}" h="1"/><rect id="$q" w="{= $p.size.w + 1}" h="1"/><rect id="$r" w="{= $q.size.w + 1}" h="1"/><rect id="$x" w="0" h="1"/><rect id="$out" w="0" h="1"/>"#);
        let (sel, a, r, x, out) = (n["$sel"], n["$a"], n["$r"], n["$x"], n["$out"]);
        let _ = native(&mut s, 0, vec![leaf(sel, "size.w"), leaf(a, "size.w"), leaf(r, "size.w")], vec![leaf(out, "size.w")], Mode::Pick, true);
        let reader = native(&mut s, 1, vec![leaf(x, "size.w"), leaf(out, "size.w")], vec![leaf(out, "size.h")], Mode::Sum, true);
        let r0 = reader.load(Ordering::SeqCst);
        s.apply(tx(vec![
            Op::Set { id: sel, path: "size.w".parse().unwrap(), slot: Slot::Const(Value::Number(1.0)) },
            Op::Set { id: a, path: "size.w".parse().unwrap(), slot: Slot::Const(Value::Number(10.0)) },
            Op::Set { id: x, path: "size.w".parse().unwrap(), slot: Slot::Const(Value::Number(100.0)) },
        ]))
        .expect("applies");
        assert_eq!(num(&s, leaf(out, "size.h")), Some(113.0));
        assert_eq!(reader.load(Ordering::SeqCst) - r0, 1, "its reader ran once, on the final value");
    }

    #[test]
    fn a_binding_made_after_a_native_sits_above_it() {
        let (mut s, n) = doc(r#"<rect id="$a" w="10" h="1"/><rect id="$b" w="1" h="1"/><rect id="$c" w="0" h="1"/>"#);
        let (a, b, c) = (n["$a"], n["$b"], n["$c"]);
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Sum, true);
        set(&mut s, leaf(c, "size.w"), Slot::bound(crate::expr::Expr::parse(&format!("{b}.size.h + {a}.size.w")).unwrap()));
        let e0 = s.reactive.evaluations;
        set(&mut s, leaf(a, "size.w"), Slot::Const(Value::Number(7.0)));
        assert_eq!(num(&s, leaf(c, "size.w")), Some(14.0));
        assert_eq!(s.reactive.evaluations - e0, 1, "c once (a native counts its own runs)");
    }

    #[test]
    fn a_structural_transaction_reaches_what_a_native_reads_beneath_its_claim() {
        let (mut s, n) = doc(r#"<rect id="$a" w="2" h="1"/><rect id="$b" w="10" h="1"/>"#);
        let (a, b) = (n["$a"], n["$b"]);
        let _ = native(&mut s, 0, vec![leaf(b, "size.w"), leaf(a, "size.w")], vec![leaf(b, "size.w")], Mode::Sum, true);
        assert_eq!(num(&s, leaf(b, "size.w")), Some(12.0));
        // The constant beneath the claim, and a node made: one transaction
        // that restructures.
        let fresh = s.authored().next_ids(1)[0];
        let comp = s.tree().live(b).and_then(|x| x.parent).expect("in a composition");
        s.apply(tx(vec![
            Op::Set { id: b, path: "size.w".parse().unwrap(), slot: Slot::Const(Value::Number(20.0)) },
            Op::Create { id: fresh, ty: crate::TypeId::lookup("group").unwrap(), parent: Some(comp), order: crate::OrderKey::first(), facets: vec![crate::facet::LeafStruct::wrap(crate::facet::Transform2d::default())] },
        ]))
        .expect("applies");
        assert_eq!(num(&s, leaf(b, "size.w")), Some(22.0));
    }

    #[test]
    fn a_native_closing_a_cycle_fails_and_leaves_no_cycle_in_the_graph() {
        let (mut s, n) = doc(r#"<rect id="$a" w="1" h="1"/><rect id="$b" w="1" h="1"/>"#);
        let (a, b) = (n["$a"], n["$b"]);
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Sum, true);
        set(&mut s, leaf(a, "size.w"), Slot::bound(crate::expr::Expr::parse(&format!("{b}.size.h + 1")).unwrap()));
        assert!(s.reactive.errors.get(&leaf(b, "size.h")).is_some_and(|e| e.contains("cycle")), "{:?}", s.reactive.errors);
        assert!(s.reactive.errors.get(&leaf(a, "size.w")).is_some_and(|e| e.contains("depends on")), "{:?}", s.reactive.errors);
        // The read that closed it is no edge: the graph remains acyclic.
        assert!(!s.reactive.cell_read_leaves(CellId::Native(NativeKey::Test(b, 0))).contains(&leaf(a, "size.w")));
        let (from, to) = (s.reactive.find(leaf(a, "size.w")).unwrap(), s.reactive.rules[&NativeKey::Test(b, 0)]);
        assert!(!s.reactive.reaches(from, to));
    }

    #[test]
    fn a_native_clears_only_the_errors_it_wrote() {
        let (mut s, n) = doc(r#"<rect id="$a" w="1" h="1"/><rect id="$b" w="1" h="1"/><rect id="$c" w="{= $b.size.h + 1}" h="1"/>"#);
        let (a, b, c) = (n["$a"], n["$b"], n["$c"]);
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Cond, true);
        assert_eq!(num(&s, leaf(c, "size.w")), Some(2.0));
        // Error, then KeepLast in the same rule: the error goes, the last
        // good claim stands.
        set(&mut s, leaf(a, "size.w"), Slot::Const(Value::Number(20.0)));
        assert!(s.reactive.errors.contains_key(&leaf(b, "size.h")));
        set(&mut s, leaf(a, "size.w"), Slot::Const(Value::Number(-1.0)));
        assert!(s.reactive.errors.is_empty(), "{:?}", s.reactive.errors);
        assert_eq!(num(&s, leaf(c, "size.w")), Some(2.0));
        // A binding of its own on an output: dropping the native keeps the
        // binding's error.
        set(&mut s, leaf(b, "size.h"), Slot::bound(crate::expr::Expr::parse("1 + 'x'").unwrap()));
        let own = s.reactive.errors.get(&leaf(b, "size.h")).cloned();
        assert!(own.is_some(), "the binding fails on its own");
        s.reactive.set_natives(Tree::of(&s.docs), vec![(NativeKey::Test(b, 0), None)], true);
        assert_eq!(s.reactive.errors.get(&leaf(b, "size.h")).cloned(), own);
    }

    #[test]
    fn a_contested_leaf_goes_to_the_higher_rank_whichever_asked_first() {
        let (mut s, n) = doc(r#"<rect id="$a" w="1" h="1"/><rect id="$b" w="1" h="1"/><rect id="$d" w="1" h="1"/>"#);
        let (a, b, d) = (n["$a"], n["$b"], n["$d"]);
        // The host registered first ranks above the test native's producer
        // (900): it drives the leaf in either order (DS-10a).
        let host = s.register_producer("host");
        // Host first.
        s.publish(host, BTreeMap::from([(leaf(b, "size.h"), Value::Number(9.0))]));
        let _ = native(&mut s, 0, vec![leaf(a, "size.w")], vec![leaf(b, "size.h")], Mode::Sum, true);
        assert_eq!(num(&s, leaf(b, "size.h")), Some(9.0));
        assert!(s.reactive.signal_errors().contains_key(&leaf(b, "size.h")));
        // Native first: the same.
        let _ = native(&mut s, 1, vec![leaf(a, "size.w")], vec![leaf(d, "size.h")], Mode::Sum, true);
        assert_eq!(num(&s, leaf(d, "size.h")), Some(1.0));
        s.publish(host, BTreeMap::from([(leaf(b, "size.h"), Value::Number(9.0)), (leaf(d, "size.h"), Value::Number(9.0))]));
        assert_eq!(num(&s, leaf(d, "size.h")), Some(9.0));
        assert!(s.reactive.signal_errors().contains_key(&leaf(d, "size.h")));
        // The host lets go: the native's waiting request drives both at
        // once, not on its next run, and the conflicts clear.
        s.publish(host, BTreeMap::new());
        assert!(s.reactive.driven_by(leaf(b, "size.h"), TEST) && s.reactive.driven_by(leaf(d, "size.h"), TEST));
        assert_eq!(num(&s, leaf(d, "size.h")), Some(1.0));
        assert!(s.reactive.signal_errors().is_empty(), "{:?}", s.reactive.signal_errors());
    }

    #[test]
    #[should_panic(expected = "called previous() without declaring history()")]
    fn reading_previous_without_history_panics_in_debug() {
        #[derive(Debug)]
        struct BadPrev(BTreeSet<Leaf>);
        impl Native for BadPrev {
            fn producer(&self) -> ProducerId { TEST }
            fn outputs(&self) -> &BTreeSet<Leaf> { &self.0 }
            fn as_any(&self) -> &dyn std::any::Any { self }
            fn compute(&self, cx: &mut Cx<'_>) -> Result<BTreeMap<Leaf, Value>, Failure> {
                let l = *self.0.iter().next().unwrap();
                let _ = cx.previous(l);
                Ok(BTreeMap::new())
            }
        }
        let (mut s, n) = doc(r#"<rect id="$a" w="1" h="1"/>"#);
        let out = leaf(n["$a"], "size.h");
        s.reactive.set_natives(Tree::of(&s.docs), vec![(NativeKey::Test(n["$a"], 9), Some((std::sync::Arc::new(BadPrev(BTreeSet::from([out]))), true)))], true);
    }

    #[test]
    fn epoch_stamps_skip_clean_cells_and_preserve_equality_cutoff_on_wake() {
        let (mut s, n) = doc(
            r#"<rect id="$src" w="1" h="1"/>
               <rect id="$other" w="1" h="1"/>
               <rect id="$clamp" w="{= $src.size.w > 10 ? 1 : 0}" h="1"/>
               <rect id="$down" w="{= $clamp.size.w + 5}" h="1"/>
               <rect id="$indep" w="{= $other.size.w + 1}" h="1"/>"#,
        );
        let (src, other, clamp, down, indep) = (n["$src"], n["$other"], n["$clamp"], n["$down"], n["$indep"]);
        let unneeded: BTreeSet<CellId> = s.reactive.cells_of(&BTreeSet::from([clamp, down, indep])).into_iter().collect();
        assert_eq!(unneeded.len(), 3);
        s.reactive.rest(unneeded.clone());

        // Move `src` within the cutoff threshold (1 -> 2, clamp still 0); leave `other` untouched.
        let e0 = s.reactive.evaluations;
        s.reactive.preview(Tree::of(&s.docs), leaf(src, "size.w"), Value::Number(2.0));
        assert_eq!(s.reactive.evaluations, e0, "resting cells do not run");
        assert!(s.reactive.is_stale(leaf(clamp, "size.w")));
        assert!(s.reactive.is_stale(leaf(down, "size.w")));
        assert!(!s.reactive.is_stale(leaf(indep, "size.w")));

        // Waking all three evaluates ONLY `clamp` (equality cutoff skips `down`, clean stamps skip `indep`).
        let e1 = s.reactive.evaluations;
        s.reactive.wake_all(Tree::of(&s.docs));
        assert_eq!(s.reactive.evaluations - e1, 1, "only clamp ran; down cut off and indep was clean");
        assert_eq!(num(&s, leaf(down, "size.w")), Some(5.0));

        // Now move `src` across the threshold while resting -> waking evaluates both `clamp` and `down`, still not `indep`.
        s.reactive.rest(unneeded);
        s.reactive.preview(Tree::of(&s.docs), leaf(src, "size.w"), Value::Number(20.0));
        let e2 = s.reactive.evaluations;
        s.reactive.wake_all(Tree::of(&s.docs));
        assert_eq!(s.reactive.evaluations - e2, 2, "clamp and down ran; indep still clean");
        assert_eq!(num(&s, leaf(down, "size.w")), Some(6.0));
        assert_eq!(num(&s, leaf(indep, "size.w")), Some(2.0));
        let _ = other;
    }

    #[test]
    fn resting_native_wakes_on_input_key_stamp() {
        #[derive(Debug)]
        struct InputReader {
            outputs: BTreeSet<Leaf>,
            out: Leaf,
            runs: Arc<AtomicUsize>,
        }
        impl Native for InputReader {
            fn producer(&self) -> ProducerId {
                TEST
            }
            fn outputs(&self) -> &BTreeSet<Leaf> {
                &self.outputs
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn compute(&self, cx: &mut Cx<'_>) -> Result<BTreeMap<Leaf, Value>, Failure> {
                self.runs.fetch_add(1, Ordering::SeqCst);
                let v = cx.input::<u64>(InputKey::Fonts).copied().unwrap_or(0) as f64;
                Ok(BTreeMap::from([(self.out, Value::Number(v))]))
            }
        }
        let (mut s, n) = doc(r#"<rect id="$a" w="1" h="1"/>"#);
        let a = n["$a"];
        let out = leaf(a, "size.h");
        let runs = Arc::new(AtomicUsize::new(0));
        let rule = Arc::new(InputReader { outputs: BTreeSet::from([out]), out, runs: runs.clone() });
        let k = NativeKey::Test(a, 11);
        s.reactive.set_natives(Tree::of(&s.docs), vec![(k, Some((rule as Arc<dyn Native>, false)))], true);
        assert_eq!(num(&s, out), Some(0.0));

        // Park the native in `unneeded`, then bump `InputKey::Fonts`.
        let unneeded: BTreeSet<CellId> = s.reactive.cells_of(&BTreeSet::from([a])).into_iter().collect();
        assert!(unneeded.contains(&CellId::Native(k)));
        s.reactive.rest(unneeded);
        let r0 = runs.load(Ordering::SeqCst);
        s.reactive.set_input(Tree::of(&s.docs), InputKey::Fonts, Some(Arc::new(7u64)));
        assert_eq!(runs.load(Ordering::SeqCst), r0, "resting native does not run on input change");
        assert!(s.reactive.is_stale(out));

        // Waking sees `input_changed_at > verified_at` and updates the output.
        s.reactive.wake_all(Tree::of(&s.docs));
        assert_eq!(runs.load(Ordering::SeqCst) - r0, 1);
        assert_eq!(num(&s, out), Some(7.0));
        assert!(!s.reactive.is_stale(out));
    }
}

