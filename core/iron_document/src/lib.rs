//! `iron_document`: the authored store.
//!
//! One identity-stable, renderer-neutral document holds all authored intent.
//! Everything downstream is derived and rebuildable. This crate is that
//! document: nodes with stable ids, typed facets, first-class relations,
//! an operation log with computed inverses, undo/redo, canonical JSON, and
//! elided views. It depends on nothing renderer-shaped and tests natively.
//!
//! The design record is `plans/specs/document-spine.md`.
//!
//! ```text
//!   TransactionInput ──apply──▶ Store ──▶ Transaction (with inverse) ──▶ log
//!                                  │
//!                                  ├── document(): reads, indexes, leaves
//!                                  ├── view(): elided tree for a reader
//!                                  └── save()/load(): canonical JSON
//! ```

pub mod facet;
pub mod array;
pub mod tell;
pub mod raster;
pub mod assets;
pub mod crop;
pub mod agent_api;
pub mod library;
#[doc(hidden)]
pub mod work;
pub mod small_set;
mod structure;
mod imports;
mod remote;
#[cfg(any(test, feature = "structure-oracle"))]
pub use structure::silence_for_canary;
pub mod reads;
mod engine;
mod clocks;
mod demand;
mod drawn;
pub mod analysis;
pub mod composition;
pub mod compose;
pub mod constraint;
pub mod changes;
pub mod commands;
pub mod contexts;
pub mod contour;
pub mod copy;
pub mod definition;
pub mod document;
pub mod edit;
pub mod expand;
pub mod machine;
pub mod markup;
pub mod make;
pub mod expr;
pub mod vm;
pub mod geom;
pub mod slider;
mod presentation;
pub mod geometry;
pub mod retained;
pub mod interaction;
pub mod gesture;
pub mod anchor;
pub mod author;
pub mod attachment;
pub mod appearance;
pub mod graph;
pub mod inspect;
pub mod handle;
pub mod scenes;
pub mod id;
pub mod op;
pub mod order;
pub mod parts;
pub mod port;
pub mod registry;
pub mod serial;
pub mod series;
pub mod shape;
pub mod plug;
pub mod solve;
pub mod standard;
mod starter;
pub mod sym;
pub mod text;
pub mod layers;
pub mod layout;
pub mod list;
pub mod step;
pub mod programs;
pub mod query;
pub mod line;
pub mod narrative;
pub mod variation;
pub mod promote;
pub mod table;
pub mod tables;
pub mod reading;
pub mod time;
pub mod palette;
pub mod types;
pub mod timeline_view;
pub mod tree;
pub mod units;
pub mod value;
pub mod view;
#[cfg(feature = "differential")]
pub mod differential;

pub use facet::{Facet, FacetKind, LeafError, LeafPath, LeafStruct};
pub use document::{Document, Node, RelKind, Relation};
pub use expr::{Expr, Leaf};
pub use geom::{Affine2, Affine3};
pub use gesture::{GestureId, GestureStatus};
pub use changes::Changes;
pub use graph::{ProducerId, Signal};
pub use handle::Handle;
pub use id::{NodeId, RelationId, ScopeId, Version};
pub use op::{Actor, ApplyError, ErrorKind, Op, Transaction, TransactionInput};
pub use order::OrderKey;
pub use registry::{ChildPolicy, Host, TypeId, TypeSpec};
pub use serial::LoadError;
pub use starter::starter;
pub use solve::{Finger, SolverProblem, SolverSummary, Unmet};
pub use units::Dim;
pub use value::{AssetRef, Slot, Value, ValueKind};
pub use view::{Fidelity, ViewError, ViewQuery, ViewRelation};
pub use tree::Tree;

/// The store. With the `differential` feature it is a facade over two
/// `StoreCore`s compared after every call (`differential.rs`); without, the
/// one store itself.
#[cfg(not(feature = "differential"))]
pub type Store = StoreCore;
#[cfg(feature = "differential")]
pub use differential::Store;

use crate::tables::HashSet;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Result of a successful apply.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    pub version: Version,
    /// True when an idempotency key matched an earlier transaction and nothing
    /// was applied.
    pub replayed: bool,
    /// What the solver did, when constraints were involved (CS §9.2).
    pub solver: Option<SolverSummary>,
}

/// A drag in progress on one node (constraint-system.md §8.1).
#[derive(Clone, Debug, PartialEq)]
pub struct DragHandle {
    pub node: NodeId,
    /// The grab point in the node's local space.
    pub anchor: [f64; 2],
    pub mode: DragMode,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DragMode {
    /// The node is a cluster operand: a finger on the anchor drives the solve.
    Cluster(NodeId),
    /// No constraints: each axis previews through its own handle; a locked
    /// axis holds still, with the reason.
    Axes { free: [bool; 2], locked: Vec<String> },
    /// Nothing may move; the reasons say why.
    Locked(Vec<String>),
}

impl DragHandle {
    pub fn is_locked(&self) -> bool {
        matches!(self.mode, DragMode::Locked(_))
    }
}

/// A plug drag in progress (component-model.md §4.3), from
/// `Store::begin_plug`: a port dragged to connect or disconnect it.
#[derive(Clone, Debug, PartialEq)]
pub struct Plugging {
    /// The port dragged from, as it was when the drag began.
    pub from: plug::PortAnchor,
    /// What follows the pointer: the loose end itself, or the instance a
    /// rigid port belongs to.
    pub moved: NodeId,
    pub drag: DragHandle,
    /// `moved`'s rotation when the drag began.
    pub rot0: f64,
    /// The port it was connected to, and the unplug applied for the drag.
    pub was: Option<NodeId>,
    unplugged: Option<Version>,
}

/// What one frame of a drag cost (CS phase 3 exit 9).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SolveReport {
    pub clusters: usize,
    pub vars: usize,
    pub iterations: u32,
    pub evaluations: u64,
    pub converged: bool,
}

/// Whether a replayed transaction joins undo (`Store::replay`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Replayed {
    Local,
    Silent,
}

/// Undo/redo stacks plus the log of everything applied, in order.
#[derive(Clone, Debug, Default)]
pub struct History {
    past: Vec<Transaction>,
    future: Vec<Transaction>,
    log: VecDeque<Transaction>,
    horizon: usize,
}

impl History {
    pub fn past(&self) -> &[Transaction] {
        &self.past
    }

    pub fn future(&self) -> &[Transaction] {
        &self.future
    }

    /// Every applied transaction, including undo and redo ones, oldest first.
    /// Bounded by the horizon; the append-only file is the durable log.
    pub fn log(&self) -> impl Iterator<Item = &Transaction> {
        self.log.iter()
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    fn record(&mut self, tx: Transaction) {
        self.log.push_back(tx);
        while self.log.len() > self.horizon {
            self.log.pop_front();
        }
    }
}

/// The document's journal, open from `run` until the transaction is kept.
/// Nothing after `run` refuses (DS-7), so it is consumed exactly once, by
/// `commit`.
#[must_use]
struct Rollback(bool);

impl Rollback {
    fn take(mut self) {
        assert!(std::mem::take(&mut self.0), "a rollback token is used once");
    }
}

impl Drop for Rollback {
    fn drop(&mut self) {
        // While unwinding, a second panic would abort the test binary and
        // hide the first.
        debug_assert!(!self.0 || std::thread::panicking(), "a transaction was not committed");
    }
}

/// How `StoreCore::settle` runs derived stages (engine.md §3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettleMode {
    /// A live update (drag preview, playhead, publish, stepper, observer).
    Live { clusters: bool },
    /// A non-document input changed (theme, fonts, layout preview): flush
    /// pending/touched cells and fall through to `Live` only if escaped reads
    /// woke.
    Flush,
    /// A new transaction: solve constraint clusters and record derived writes.
    Transaction,
    /// Undo: apply recorded solver inverses, release unheld copies, no solve.
    Undo,
    /// Redo or replay: keep solved inverses, apply recorded writes, release,
    /// no solve.
    Replay,
}

/// Typed read-only context for Stage 2 makers (engine.md §3.3). Holds only a
/// recording `Tree` and the contexts library — by type, a maker cannot read
/// evaluated leaves from `Reactive`.
pub(crate) struct MakerCx<'a> {
    doc: Tree<'a>,
    #[allow(dead_code)]
    contexts: &'a contexts::Library,
}

impl<'a> MakerCx<'a> {
    pub(crate) fn new(doc: Tree<'a>, rec: &'a structure::Recorder, contexts: &'a contexts::Library) -> MakerCx<'a> {
        MakerCx { doc: doc.recording(rec), contexts }
    }

    pub(crate) fn tree(&self) -> Tree<'a> {
        self.doc
    }

    #[allow(dead_code)]
    pub(crate) fn contexts(&self) -> &'a contexts::Library {
        self.contexts
    }
}

/// Per-top-level-root Stage 2 maker state (engine.md §3.3, EN-2a..2c). Each
/// root's maker runs through `MakerCx`, recording `structure::Key` dependencies
/// so future edits only re-run roots whose read keys were touched.
#[derive(Clone, Debug)]
struct PerRootMakers<T> {
    init: bool,
    roots_dirty: bool,
    dirty: BTreeSet<NodeId>,
    keys_of: BTreeMap<NodeId, Vec<structure::Key>>,
    readers: BTreeMap<structure::Key, crate::small_set::SmallSet<NodeId>>,
    per_root: BTreeMap<NodeId, T>,
    runs_of: BTreeMap<NodeId, u64>,
}

impl<T> Default for PerRootMakers<T> {
    fn default() -> Self {
        Self {
            init: false,
            roots_dirty: false,
            dirty: BTreeSet::new(),
            keys_of: BTreeMap::new(),
            readers: BTreeMap::new(),
            per_root: BTreeMap::new(),
            runs_of: BTreeMap::new(),
        }
    }
}

impl<T> PerRootMakers<T> {
    fn note_touched(&mut self, keys: &[structure::Key]) {
        if !self.init {
            return;
        }
        for &key in keys {
            if key == structure::Key::Roots {
                self.roots_dirty = true;
            }
            if let Some(roots) = self.readers.get(&key) {
                self.dirty.extend(roots.iter().copied());
            }
        }
    }

    fn unindex(&mut self, root: NodeId) {
        if let Some(old) = self.keys_of.remove(&root) {
            for k in old {
                if let Some(set) = self.readers.get_mut(&k) {
                    set.remove(&root);
                    if set.is_empty() {
                        self.readers.remove(&k);
                    }
                }
            }
        }
    }

    fn set_keys(&mut self, root: NodeId, mut keys: Vec<structure::Key>) {
        keys.sort();
        keys.dedup();
        if self.keys_of.get(&root).is_some_and(|old| *old == keys) {
            return;
        }
        self.unindex(root);
        for &k in &keys {
            self.readers.entry(k).or_default().insert(root);
        }
        if !keys.is_empty() {
            self.keys_of.insert(root, keys);
        }
    }
}

/// Stage 2 maker for document `context` nodes (engine.md §3.6, EN-2b).
/// Records `Key::Roots`, `Key::In(root, context)`, and `Key::Facet(n, ContextDef)`
/// so non-context edits never scan for `context` nodes.
#[derive(Clone, Debug, Default)]
struct ContextMaker {
    init: bool,
    dirty: bool,
    keys: BTreeSet<structure::Key>,
    runs: u64,
}

impl ContextMaker {
    fn note_touched(&mut self, keys: &[structure::Key]) {
        if !self.init || self.dirty {
            return;
        }
        if keys.iter().any(|k| self.keys.contains(k)) {
            self.dirty = true;
        }
    }
}

/// Stage 2 maker for theme `token` nodes (engine.md §3.6, EN-7; replaces
/// `Docs::tokens_shaped`, `op::retokens`, `theme_at`, and `token_leaves`).
#[derive(Clone, Debug, Default)]
struct ThemeMaker {
    init: bool,
    dirty: bool,
    keys: BTreeSet<structure::Key>,
    tokens: BTreeMap<String, Leaf>,
    light: BTreeMap<Leaf, Value>,
    dark_colors: BTreeMap<Leaf, Value>,
    dark: Option<bool>,
}

impl ThemeMaker {
    fn note_touched(&mut self, keys: &[structure::Key]) {
        if !self.init || self.dirty {
            return;
        }
        if keys.iter().any(|k| self.keys.contains(k)) {
            self.dirty = true;
        }
    }
}

/// How many times one pass solves a cluster whose inputs another
/// cluster's write changed (through a binding or a layout): enough for a
/// chain, bounded for a loop.
const RESOLVES: usize = 4;

/// Settles that read every drawn repeat's inputs, since the process
/// started: what RE-5.4's demonstrations count.
static SETTLE_SCANS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[doc(hidden)]
pub fn settle_scan_count() -> u64 {
    SETTLE_SCANS.load(std::sync::atomic::Ordering::Relaxed)
}

/// How many times `resolve_physics` settles repeats again after what the
/// rest of the derivation published.
const LAYOUT_ROUNDS: usize = 4;

/// How many times one repeat's items may change in one `resolve_physics`
/// before the store asks whether what it repeats over reads its own items.
/// One that does never rests, and would grow to `repeat.max`, since layout
/// runs in the settle's own passes (handoff §4.10, RE-5.6): its items are
/// held, and it is a problem (decision D6). One that reads a chain of
/// others changes once per link, and goes on.
const REPEAT_CHANGES: usize = LAYOUT_ROUNDS + 1;

/// What a host shows (reactive-engine.md §8.2): the store keeps running
/// what an observer reaches, and lets the rest rest.
#[derive(Clone, Debug, PartialEq)]
pub enum Interest {
    /// A 2D view of a composition: what is drawn in `rect` (x, y, w, h, in
    /// the composition's units) at `zoom`. A view reaches the compositions
    /// its embeds show, on an open path.
    Region { composition: NodeId, rect: [f64; 4], zoom: f64 },
    /// Nodes named by id: an inspector, a selection, open rows.
    Nodes(Vec<NodeId>),
}

/// A problem and what fails because of it (`Store::problem_causes`).
#[derive(Clone, Debug, PartialEq)]
pub struct ProblemCause {
    /// `binding`, or another problem kind (`expand::Problem::kind`).
    pub kind: &'static str,
    /// The node it is on, and the authored node that stands for it (an
    /// instance's, for a part of its expansion).
    pub node: NodeId,
    pub shown: NodeId,
    /// For a binding, the leaf that failed (`args.xs`).
    pub leaf: Option<String>,
    pub message: String,
    /// Nodes whose bindings fail because they read it.
    pub readers: Vec<NodeId>,
}

/// An observer, as `observe` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObserverId(pub u64);

/// What `advance` asks of the host (reactive-engine.md §10.2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wake {
    /// Time itself is an input. Hosts with completion callbacks can sleep
    /// through an in-flight query, but must still revisit a debounced ask.
    pub continuous: bool,
    /// Call `advance` again by this host time: `now` while anything moves
    /// continuously; `None` when nothing is due.
    pub next: Option<f64>,
    /// The compositions something moving is drawn in: they redraw.
    pub live: BTreeSet<NodeId>,
}

/// What one `advance` did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Advanced {
    pub wake: Wake,
    /// The query requests that became due, for the host to carry out and
    /// answer with `resolve_query`.
    pub queries: Vec<query::Request>,
    /// Whether anything moved, published or came to rest: the host
    /// redraws.
    pub changed: bool,
}

/// What `run` returns on success.
struct Run {
    tx: Transaction,
    /// What virtual view reconciliation changed for it: derived, never history.
    expanded: engine::views::ViewDelta,
    /// The whole inverse, for `Changes`.
    full_inverse: Vec<Op>,
    /// What owner derivation found, when `run` synced owners; `None` leaves
    /// the store's as they were.
    problems: Option<engine::owners::Delta>,
    /// Whether it edited parts a pinned machine state shares, to count once
    /// the transaction is accepted.
    shared: bool,
    rollback: Rollback,
    /// Copy leaves edited by this transaction before `expand::translate`
    /// (EN-12: clear their `Document::solved` entries and feed them as drivers).
    edited_copy_leaves: BTreeSet<Leaf>,
    copy_drivers: Vec<solve::Driver>,
}

/// Rounds a catch-up may take: each is one resting page a read reached
/// that could not be predicted (the user, 2026-11-28).
pub const CATCH_UP_ROUNDS: usize = 4;

pub struct StoreCore {
    /// Session-only. A failed replica cannot accept edits until replaced.
    writes_frozen: bool,
    /// Session-only. It follows others' edits and takes none of its own.
    viewing: bool,
    /// The authored document plus lean lexical virtual views (`EN-13`).
    docs: tree::Docs,
    /// Recorded-read owners and shared template cache (`EN-13`).
    owners: engine::owners::Owners,
    /// Under `--features differential`, the reference store runs full
    /// from-scratch owner derivation on every update to verify incremental
    /// recorded-read `Owners` + `VirtualViews`.
    #[cfg(feature = "differential")]
    full_views: bool,
    history: History,
    recent_keys: VecDeque<(String, Version)>,
    reactive: graph::Reactive,
    /// What reading a narrative changes, and how far that is (reading.rs):
    /// session state, never saved.
    reading: Option<reading::Reading>,
    /// Each page's playhead, in seconds (`EN-20`), as its clock last
    /// read: what its clips were sampled at. Runtime state, never saved.
    times: BTreeMap<NodeId, f64>,
    /// The time each page stands at instead, while a text is read that says
    /// so (`StoreCore::lay_times`).
    laid: BTreeMap<NodeId, f64>,
    /// More transactions are to come before anything is looked at again.
    batch: bool,
    /// What the constraints come to by the transaction that is made, worked out where no one reads (`reading::unread_solve`).
    solved_unread: Option<(Vec<Op>, Option<SolverSummary>)>,
    /// How many times a text was taken up (`reading::Began`).
    reads: u64,
    /// Bumped whenever a playhead moves: what the machines compare to
    /// revisit states keyed on the timeline.
    playhead_epoch: u64,
    time_errors: std::collections::BTreeMap<NodeId, String>,
    /// Constraint clusters, rebuilt after every transaction.
    clusters: solve::Clusters,
    /// The clusters, by key, whose last solve converged and whose change
    /// native has not run since: not solved again (§9.4, A6).
    committed: BTreeSet<NodeId>,
    /// The `Reactive::components_rev` when `clusters` was last assembled.
    clusters_rev: Option<u64>,
    /// Stage 2 keyed makers for `context` nodes and constraint partitions.
    context_maker: ContextMaker,
    constraint_makers: PerRootMakers<solve::RootCandidates>,
    /// Leaves the current gesture explicitly moved (as opposed to leaves the
    /// solver moved for it): what a commit writes.
    drivers: std::collections::BTreeSet<Leaf>,
    /// Active drag drivers.
    fingers: Vec<Finger>,
    /// Bumped by every session-tier change (`apply_session`), which leaves
    /// the document's version alone.
    session_version: u64,
    machines_unsettled: Option<expand::Problem>,
    /// The built-in contexts with this document's `context` nodes over
    /// them, and the markups they were made from; `None` while it has none.
    contexts: Option<(Vec<(NodeId, String)>, contexts::Library)>,
    /// A reorder being dragged (affordances.md §6): its container laid out
    /// in a previewed order, the dragged item where the pointer holds it.
    /// Session state, never saved; a release commits one `Reorder`.
    layout_preview: Option<layout::Preview>,
    /// Catch-ups that ran out of rounds (`catch_up_overruns`).
    catch_up_overruns: u64,
    /// The composition the timeline shows (`EN-18`; the user, 2026-11-26):
    /// session state, set by the host from the view last used.
    timeline_focus: Option<NodeId>,
    /// The theme colour tokens resolve for (`set_theme`; palette.rs).
    dark: bool,
    /// Declared transitions in flight (affordances.md §8.2), and what layout
    /// last asked for, which they ease towards. Off until a host with a
    /// clock turns it on (`set_motion`): a document read without one sees
    /// where things are, never part-way.
    motion: Motion,
    /// Component state machines' player (machine.rs): presentation state.
    machines: machine::Player,
    /// Traces and accumulators (step.rs): presentation state.
    steps: step::Steps,
    /// The traces and accumulators on running clocks, maintained incrementally
    /// by `sync_owners` / `sync_gate` (`EN-8b`).
    running_steps: (BTreeSet<NodeId>, BTreeSet<NodeId>),
    /// The queries and programs that someone was told are busy (`request_models`), until `take_rested` says they are no more.
    awaited: BTreeSet<NodeId>,
    /// Accumulators the store has learned of and not yet given a value:
    /// until one steps, its `value` reads `initial` (`seed_accumulators`).
    unseeded_accs: BTreeSet<NodeId>,
    /// The machine player visits every instance at its next advance (only on
    /// load or when a definition/machine/state/transition/tween/channel changes).
    machines_full: bool,
    /// Specific entities to visit at the next `advance_machines` (`EN-8b`).
    machines_dirty: BTreeSet<NodeId>,
    /// The clips animating something on a running clock, and the
    /// compositions they animate, maintained incrementally (`EN-8b`).
    running_clips: BTreeSet<NodeId>,
    /// By page, the compositions its running clips animate (what redraws
    /// while its playhead moves).
    animated: BTreeMap<NodeId, BTreeSet<NodeId>>,
    /// Where each page's last clip ends, kept until the clips or keys change.
    clips_end: BTreeMap<NodeId, f64>,
    /// Stage 2 recorded-read maker for theme `token` nodes (EN-7).
    theme_maker: ThemeMaker,
    /// Queries to Models (query.rs): presentation state.
    queries: query::Queries,
    programs: programs::Programs,
    /// How often the library's code has been another (`imports.rs`).
    library: u64,
    /// Items entering and leaving, by owner (a repeat or a conditional):
    /// presentation state (reactivity.md §13, phase 7).
    presence: work::Counted<BTreeMap<NodeId, Presence>, { work::STORE_PRESENCE }>,
    /// The repeats in `presence` with an item entering or leaving: what the
    /// presence stepper visits each frame (DS-2), not every repeat.
    presence_moving: BTreeSet<NodeId>,
    presence_at: Option<f64>,
    /// Each composition's and entity's clock, which the gate
    /// pauses while nothing shows or reads it (clocks.rs).
    clocks: clocks::Clocks,
    /// Incremental owner & cross-owner read index (`EN-8b`).
    owner_index: clocks::OwnerIndex,
    /// Currently active owners as last decided by `sync_gate` (`EN-8b`).
    active_owners: BTreeSet<demand::Unit>,
    /// Whether `sync_gate` must recompute `active_owners` (observers, embeds,
    /// `composition.run`, `Figures`, or accumulators changed).
    gate_dirty: bool,
    /// True after `set_observe_all` flips so `sync_gate` does a mode-switch sync.
    gate_mode_switched: bool,
    /// True once `sync_gate` has run at least once.
    gate_initialized: bool,
    /// Newly created compositions or entities not yet gated.
    new_owners: BTreeSet<demand::Unit>,
    /// Cells whose unit changed (an entity made or gone, or a reparent across units).
    owner_dirty_cells: BTreeSet<graph::CellId>,
    /// The host time of the last `advance`: the playhead player's step.
    advanced_at: Option<f64>,
    /// What the host shows (§8.2), and whether everything counts as shown
    /// (`observe_all`: the default, and the differential reference).
    observers: work::Counted<BTreeMap<ObserverId, Interest>, { work::STORE_OBSERVERS }>,
    next_observer: u64,
    observe_all: bool,
    /// What the last `advance` found live, and the queries then waiting:
    /// the frame something comes to rest still redraws.
    advanced: (BTreeSet<NodeId>, Vec<NodeId>),
    /// Nodes' interaction states, as the host last reported them (session;
    /// read by rules that match `state:`).
    interaction: BTreeMap<NodeId, Vec<&'static str>>,
    /// What the last expansion could not derive (component-model.md §3).
    expansion_problems: Vec<expand::Problem>,
    /// The items each drawn repeat and conditional has, by key
    /// (plans/specs/repeat.md), as last settled from its inputs.
    repeats: work::Counted<expand::Items, { work::STORE_REPEATS }>,
    /// What each repeat without enter or exit timing settled
    /// to last, and from what: a cache, a pure function of its key.
    item_memo: work::Counted<BTreeMap<NodeId, (ItemsKey, std::sync::Arc<ItemsOf>)>, { work::STORE_ITEM_MEMO }>,
    /// Per-root Stage 2 makers for layouts/pins, across/through network
    /// islands, derived connection/anchor bindings, and drawn repeats (EN-2a..2c, EN-7),
    /// plus the x-placed nodes of each layout root (for glide specs).
    layout_makers: PerRootMakers<Vec<graph::NativeKey>>,
    network_makers: PerRootMakers<port::RootNetwork>,
    derived_makers: PerRootMakers<BTreeMap<Leaf, std::sync::Arc<Expr>>>,
    repeat_makers: PerRootMakers<BTreeSet<NodeId>>,
    /// Per-root runtime summaries the owner index is the sum of (`EN-8c.0`).
    owner_makers: PerRootMakers<clocks::RootRuntime>,
    /// The owners whose cells are evaluated (`EN-8c`); `None` while
    /// everything is (observing all, or before the first decision).
    demand: Option<BTreeSet<demand::Unit>>,
    /// Whether demand must be decided again: clusters changed, or every
    /// cell was woken.
    demand_dirty: bool,
    /// Cells to rest or wake with their owner: they moved owner, or were
    /// made or read anew, since they were last placed.
    to_place: BTreeSet<graph::CellId>,
    /// How many live settles are running: only the outermost reconciles
    /// rest, never one nested in another's stages.
    settle_depth: u32,
    /// An edit plan's `scratch` clone: it keeps the store's demand, never
    /// deciding it again while it plans.
    planning: bool,
    glide_nodes: BTreeMap<NodeId, Vec<NodeId>>,
    /// Each drawn repeat/conditional's settled inputs (`each`, `count`, `key`,
    /// `when.is`, `max`, `enter_ms`, `exit_ms`), compared before doing work.
    repeat_inputs: BTreeMap<NodeId, [Option<Value>; 8]>,
    /// Repeats queued to re-settle, per-repeat problems, and published item leaves.
    repeat_dirty: BTreeSet<NodeId>,
    repeat_problems: BTreeMap<NodeId, Vec<expand::Problem>>,
    item_shown: BTreeMap<NodeId, Vec<Leaf>>,
    /// Session state cells (`let.keep = session`) that differ from their
    /// initial value (reactivity.md §5.1): published over the constant,
    /// never saved, dropped with their node.
    session_state: BTreeMap<Leaf, Value>,
    /// Events actions emitted for the host (`take_emitted`); the newest
    /// `EMITTED_KEPT`, as no host drains them yet.
    emitted: Vec<(NodeId, String)>,
    /// Repeats that asked for more items than `repeat.max` allows.
    /// Repeats whose inputs read their own items' layout, so that they did
    /// not come to rest (decision D6), as of the last `resolve_physics`.
    feedback: Vec<expand::Problem>,
    truncated: Vec<expand::Problem>,
    /// Derived structure made outside a transaction (a repeat that grew
    /// during a drag, or when a producer published), for the host to
    /// materialise. Never history.
    /// What moved since the last `take_changes`, from the ops applied
    /// (reactive-engine.md §12.2); the values, marks and geometry are added
    /// when it is taken.
    pending: Changes,
    settling: bool,
    /// How many times each repeat's items changed in this `resolve_physics`
    /// (`REPEAT_CHANGES`).
    repeat_changes: BTreeMap<NodeId, usize>,
    /// The repeats found reading their own items: their items are held as
    /// they are, and are the `feedback` problems, until the next
    /// transaction lets them try again.
    restless: BTreeSet<NodeId>,
    /// The gesture whose previews are in the overlay (`gesture`).
    gesture: Option<gesture::ActiveGesture>,
    /// How the last gesture ended, for its tool to find out.
    ended: Option<(GestureId, GestureStatus)>,
    next_gesture: u64,
    /// What moved, for spatial consumers (`geom::Moves`).
    geometry: geom::Moves,
    /// Canonical post-commit embed topology across 2D and 3D compositions (`EN-13+EN-7`).
    embed_topology: composition::EmbedTopology,
    /// Host producers of runtime signals, by id (vision 10 §4). The two
    /// built-in producers (clips, the network) are not listed.
    producers: std::collections::BTreeMap<ProducerId, String>,
    /// Bumped on every publish: the stamp signals carry.
    /// The text engine generation text was last measured under
    /// (`refresh_text`).
    text_generation: u64,
}

impl Default for StoreCore {
    fn default() -> Self {
        StoreCore::new()
    }
}

/// Declared transitions (affordances.md §8.2): the one interpolator.
#[derive(Clone, Default)]
struct Motion {
    enabled: bool,
    /// The host's clock, seconds, as of its last frame.
    clock: f64,
    values: BTreeMap<Leaf, presentation::Tween>,
}

const DEFAULT_HORIZON: usize = 200;
const RECENT_KEYS: usize = 64;

impl StoreCore {
    /// A memory probe (`instance_cost::memory_by_part`, `EN-17`): drops
    /// the store one part at a time, calling `after` with each part's name
    /// once it is gone. Shared `Arc`s count against the last part to drop them.
    #[doc(hidden)]
    pub fn drop_in_parts(self, after: &mut dyn FnMut(&'static str)) {
        let StoreCore { docs, owners, history, reactive, owner_index, clocks, owner_makers, layout_makers, network_makers, derived_makers, repeat_makers, constraint_makers, geometry, repeats, item_memo, .. } = self;
        drop(history);
        after("history");
        reactive.drop_in_parts(after);
        drop((owner_index, clocks, owner_makers));
        after("owner index, clocks, owner makers");
        drop(layout_makers);
        after("layout makers");
        drop(derived_makers);
        after("derived makers");
        drop((network_makers, repeat_makers, constraint_makers));
        after("network, repeat, constraint makers");
        drop((geometry, repeats, item_memo));
        after("geometry, repeats, item memo");
        drop(owners);
        after("owners (template cache, recorded reads)");
        docs.drop_in_parts(after);
    }

    /// A scratch store for planning an edit (`edit`, `compose`, `parts`):
    /// this one as it stands, both documents and everything derived from
    /// them copied rather than derived again, which re-expanded every owner
    /// on each plan (115 ms at 700 meters). It has no history, gesture,
    /// previews or pending changes of its own, and no motion: its layout is
    /// settled, never part-way through a transition or a reorder's preview.
    pub(crate) fn scratch(&self) -> StoreCore {
        let mut docs = self.docs.clone();
        docs.gone.clear();
        let mut reactive = self.reactive.clone();
        reactive.clear_previews(Tree::of(&docs));
        let mut scratch = StoreCore {
            docs,
            owners: self.owners.clone(),
            #[cfg(feature = "differential")]
            full_views: self.full_views,
            history: History { horizon: DEFAULT_HORIZON, ..Default::default() },
            writes_frozen: false,
            viewing: false,
            recent_keys: VecDeque::new(),
            reactive,
            times: self.times.clone(),
            reading: self.reading.clone(),
            laid: self.laid.clone(),
            batch: false,
            solved_unread: None,
            reads: self.reads,
            playhead_epoch: self.playhead_epoch,
            time_errors: self.time_errors.clone(),
            clusters: self.clusters.clone(),
            committed: self.committed.clone(),
            clusters_rev: self.clusters_rev,
            context_maker: self.context_maker.clone(),
            constraint_makers: self.constraint_makers.clone(),
            drivers: Default::default(),
            fingers: Vec::new(),
            session_version: self.session_version,
            machines_unsettled: self.machines_unsettled.clone(),
            contexts: self.contexts.clone(),
            layout_preview: None,
            timeline_focus: self.timeline_focus,
            catch_up_overruns: 0,
            dark: self.dark,
            motion: Motion::default(),
            machines: self.machines.clone(),
            steps: self.steps.clone(),
            running_steps: self.running_steps.clone(),
            awaited: Default::default(),
            unseeded_accs: self.unseeded_accs.clone(),
            machines_full: true,
            machines_dirty: self.machines_dirty.clone(),
            // What runs, as the gate decided (it is copied): a plan that
            // edits a key samples the clips it runs (council review of DS-2).
            running_clips: self.running_clips.clone(),
            animated: self.animated.clone(),
            clips_end: BTreeMap::new(),
            theme_maker: self.theme_maker.clone(),
            queries: self.queries.clone(),
            programs: self.programs.clone(),
            library: self.library,
            presence: self.presence.clone(),
            presence_moving: self.presence_moving.clone(),
            presence_at: self.presence_at,
            clocks: self.clocks.clone(),
            owner_index: self.owner_index.clone(),
            active_owners: self.active_owners.clone(),
            gate_dirty: self.gate_dirty,
            gate_mode_switched: self.gate_mode_switched,
            gate_initialized: self.gate_initialized,
            new_owners: self.new_owners.clone(),
            owner_dirty_cells: self.owner_dirty_cells.clone(),
            advanced_at: self.advanced_at,
            advanced: self.advanced.clone(),
            observers: self.observers.clone(),
            next_observer: self.next_observer,
            observe_all: self.observe_all,
            interaction: self.interaction.clone(),
            expansion_problems: self.expansion_problems.clone(),
            repeats: self.repeats.clone(),
            item_memo: self.item_memo.clone(),
            layout_makers: self.layout_makers.clone(),
            network_makers: self.network_makers.clone(),
            derived_makers: self.derived_makers.clone(),
            repeat_makers: self.repeat_makers.clone(),
            owner_makers: self.owner_makers.clone(),
            // What rests here rests in the clone (`EN-18b`): a plan computes
            // what it reads, pulled on ask as views are, and its edits wake
            // what they change as the store's own do. Demand is not decided
            // again while it plans.
            demand: self.demand.clone(),
            demand_dirty: false,
            to_place: self.to_place.clone(),
            settle_depth: 0,
            planning: true,
            glide_nodes: self.glide_nodes.clone(),
            repeat_inputs: self.repeat_inputs.clone(),
            repeat_dirty: self.repeat_dirty.clone(),
            repeat_problems: self.repeat_problems.clone(),
            item_shown: self.item_shown.clone(),
            session_state: self.session_state.clone(),
            emitted: Vec::new(),
            truncated: self.truncated.clone(),
            feedback: self.feedback.clone(),
            pending: Changes::default(),
            settling: false,
            repeat_changes: BTreeMap::new(),
            restless: BTreeSet::new(),
            gesture: None,
            ended: None,
            next_gesture: self.next_gesture,
            geometry: self.geometry.clone(),
            embed_topology: self.embed_topology.clone(),
            producers: self.producers.clone(),
            text_generation: self.text_generation,
        };
        // What this store published for layout is eased while a transition
        // runs, previewed, or computed from a gesture's previews (cleared
        // above); the scratch publishes the targets then.
        if self.layout_preview.is_some() {
            scratch.reactive.set_input(Tree::of(&scratch.docs), graph::InputKey::LayoutPreview, None);
        }
        // No glides: what is in flight is put at its target.
        let glided = scratch.reactive.gliding();
        if glided {
            scratch.reactive.glide = None;
            let keys: Vec<graph::NativeKey> = scratch.reactive.native_keys().filter(|k| matches!(k, graph::NativeKey::Layout(_))).collect();
            scratch.reactive.prime_natives(keys);
        } else {
            scratch.reactive.glide = None;
        }
        if glided {
            scratch.reactive.flush(Tree::of(&scratch.docs));
        }
        scratch
    }

    /// Record what `ops`, `inverse`, and virtual view `views` changed in the
    /// pending changes.
    fn note_changes<'a>(&mut self, ops: impl IntoIterator<Item = &'a Op>, inverse: &[Op], views: Option<&engine::views::ViewDelta>) {
        let ops: Vec<&Op> = ops.into_iter().collect();
        self.library_changed(&ops, inverse);
        self.pending.note(Tree::of(&self.docs), &self.docs.gone, ops, inverse);
        if let Some(vd) = views {
            self.pending.note_views(vd);
        }
    }

    fn store_found(&mut self, delta: engine::owners::Delta) {
        self.owners.apply(delta);
        self.expansion_problems = self.owners.problems();
    }

    /// Under the differential harness with `IRON_OWNER_CHECK=1`: verify virtual
    /// views in `Tree` match the legacy whole-document expansion oracle.
    #[cfg(feature = "differential")]
    fn check_owners(&self, after: &str) {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("IRON_OWNER_CHECK").is_some()) {
            return;
        }
        if let Err(e) = expand::verify_tree(Tree::of(&self.docs), &self.repeats, &self.expansion_problems) {
            panic!("virtual views and legacy expansion oracle differ after {after}: {e}");
        }
    }

    #[cfg(not(feature = "differential"))]
    fn check_owners(&self, _after: &str) {}

    /// Keep what `run` applied.
    fn commit(&mut self, r: Rollback) {
        r.take();
        self.owners.commit_tx();
        self.docs.commit();
    }

    pub fn new() -> StoreCore {
        StoreCore::with_document(Document::new())
    }

    /// A store over an authored document: it derives virtual views itself.
    /// Panics on a document holding derived content (`derived_content`);
    /// `load` reports the same as an error.
    pub fn with_document(doc: Document) -> StoreCore {
        if let Some(why) = doc.derived_content() {
            panic!("with_document takes an authored document: {why}");
        }
        StoreCore::build(doc, false)
    }

    /// Differential reference store: rebuilds all virtual views from scratch
    /// on every update (verifying incremental recorded-read `Owners`).
    #[cfg(feature = "differential")]
    pub(crate) fn with_full_views(doc: Document) -> StoreCore {
        if let Some(why) = doc.derived_content() {
            panic!("with_full_views takes an authored document: {why}");
        }
        StoreCore::build(doc, true)
    }

    pub(crate) fn build(doc: Document, #[allow(unused_variables)] full_views: bool) -> StoreCore {
        let mut store = StoreCore {
            docs: tree::Docs::new(doc),
            owners: Default::default(),
            #[cfg(feature = "differential")]
            full_views,
            history: History {
                horizon: DEFAULT_HORIZON,
                ..Default::default()
            },
            writes_frozen: false,
            viewing: false,
            recent_keys: VecDeque::new(),
            reactive: graph::Reactive::default(),
            times: BTreeMap::new(),
            laid: BTreeMap::new(),
            batch: false,
            solved_unread: None,
            reads: 0,
            reading: None,
            playhead_epoch: 0,
            time_errors: Default::default(),
            clusters: Default::default(),
            committed: BTreeSet::new(),
            clusters_rev: None,
            context_maker: ContextMaker::default(),
            constraint_makers: PerRootMakers::default(),
            drivers: Default::default(),
            fingers: Vec::new(),
            session_version: 0,
            machines_unsettled: None,
            contexts: None,
            layout_preview: None,
            timeline_focus: None,
            catch_up_overruns: 0,
            dark: false,
            motion: Motion::default(),
            machines: machine::Player::default(),
            steps: step::Steps::default(),
            running_steps: Default::default(),
            awaited: Default::default(),
            unseeded_accs: BTreeSet::new(),
            machines_full: true,
            machines_dirty: BTreeSet::new(),
            running_clips: BTreeSet::new(),
            animated: BTreeMap::new(),
            clips_end: BTreeMap::new(),
            theme_maker: ThemeMaker::default(),
            queries: query::Queries::default(),
            programs: programs::Programs::default(),
            library: 0,
            presence: Default::default(),
            presence_moving: BTreeSet::new(),
            presence_at: None,
            clocks: clocks::Clocks::default(),
            owner_index: clocks::OwnerIndex::default(),
            active_owners: BTreeSet::new(),
            gate_dirty: false,
            gate_mode_switched: false,
            gate_initialized: false,
            new_owners: BTreeSet::new(),
            owner_dirty_cells: BTreeSet::new(),
            advanced_at: None,
            advanced: (BTreeSet::new(), Vec::new()),
            observers: Default::default(),
            next_observer: 0,
            observe_all: true,
            interaction: BTreeMap::new(),
            expansion_problems: Vec::new(),
            repeats: Default::default(),
            repeat_inputs: BTreeMap::new(),
            repeat_dirty: BTreeSet::new(),
            repeat_problems: BTreeMap::new(),
            item_shown: BTreeMap::new(),
            item_memo: Default::default(),
            layout_makers: PerRootMakers::default(),
            network_makers: PerRootMakers::default(),
            derived_makers: PerRootMakers::default(),
            repeat_makers: PerRootMakers::default(),
            owner_makers: PerRootMakers::default(),
            demand: None,
            demand_dirty: true,
            to_place: BTreeSet::new(),
            settle_depth: 0,
            planning: false,
            glide_nodes: BTreeMap::new(),
            session_state: BTreeMap::new(),
            emitted: Vec::new(),
            truncated: Vec::new(),
            feedback: Vec::new(),
            pending: Changes::default(),
            settling: false,
            repeat_changes: BTreeMap::new(),
            restless: BTreeSet::new(),
            gesture: None,
            ended: None,
            next_gesture: 1,
            geometry: geom::Moves::default(),
            embed_topology: composition::EmbedTopology::default(),
            producers: Default::default(),
            text_generation: iron_text::engine().generation(),
        };
        // What writes touch is handed to the graph from here on (§3.3 of
        // structure-in-the-graph.md): a load is a clean baseline.
        store.docs.log_touched();
        // A loaded document holds only authored nodes: derive its virtual views.
        let (_, delta) = store.owners.sync_all(&mut store.docs, &BTreeMap::new());
        if let Some(delta) = delta {
            store.store_found(delta);
        }
        store.geometry.note_structure();
        store.sync_theme_maker();
        store.init_derived_makers();
        store.reactive.rebuild(Tree::of(&store.docs));
        store.resample();
        store.settle_repeats();
        store.pending = Changes::default();
        store.docs.gone.clear();
        store.sync_contexts(false);
        store.sync_constraint_makers(false);
        store.sync_network_makers(false);
        store.sync_repeat_makers(false);
        store.sync_clusters();
        store.resolve_physics();
        store.embed_topology.rebuild(Tree::of(&store.docs));
        store.docs.cyclic_embeds = Some(store.embed_topology.cyclic_embeds().clone());
        store.rebuild_owners();
        // Initial load already ran rebuild and resolve_physics from scratch;
        // leave the touched log empty before the first transaction.
        let _ = store.docs.take_touched();
        store
    }

    /// The constraint clusters as last built, in solve order.
    pub fn clusters(&self) -> &solve::Clusters {
        &self.clusters
    }

    /// Under the differential check: the clusters assembled from per-component
    /// cells match grouping from scratch.
    #[cfg(feature = "differential")]
    fn check_grouping(&self) {
        let fresh = solve::clusters(Tree::of(&self.docs), &self.reactive, self.contexts());
        assert!(fresh == self.clusters, "structure oracle: the grouping was not run, but grouping from scratch differs:\n kept {:?}\n fresh {:?}", self.clusters.list.iter().map(|c| (c.id, &c.nodes)).collect::<Vec<_>>(), fresh.list.iter().map(|c| (c.id, &c.nodes)).collect::<Vec<_>>());
    }

    /// Assemble `self.clusters` from the per-candidate-component Stage 3 cells
    /// (`NativeKey::Component(_)`) whenever any component cell was added,
    /// removed, or ran (`Reactive::components_rev`), and reconcile per-cluster
    /// watchers (`NativeKey::Cluster(_)`). O(1) when nothing changed.
    fn sync_clusters(&mut self) {
        self.sync_contexts(false);
        self.sync_constraint_makers(false);
        self.reactive.flush(Tree::of(&self.docs));
        let rev = self.reactive.components_rev();
        if self.clusters_rev == Some(rev) {
            #[cfg(feature = "differential")]
            self.check_grouping();
            return;
        }
        let mut entries: Vec<(solve::Cluster, BTreeMap<Leaf, Leaf>)> = Vec::new();
        let mut problems: Vec<(NodeId, String)> = Vec::new();
        for k in self.reactive.native_keys() {
            if !matches!(k, graph::NativeKey::Component(_)) {
                continue;
            }
            if let Some(out) = self.reactive.native_extra(k).and_then(|e| e.downcast_ref::<solve::ComponentOut>()) {
                entries.extend(out.clusters.iter().cloned());
                problems.extend(out.problems.iter().cloned());
            }
        }
        let c = solve::assemble_clusters(entries, problems);
        self.clusters_rev = Some(rev);
        if c != self.clusters {
            // Which units a cluster ties together changed (`demand.rs`).
            self.demand_dirty = true;
            // `committed` names current clusters only: `resolve_clusters_live`
            // counts on it.
            self.committed.retain(|k| c.at.contains_key(k));
            // A cluster in a cycle is never solved: count it as posed, so
            // `to_solve` doesn't look at every cluster for it (review of
            // DS-7, Opus).
            self.committed.extend(c.failed.iter().copied());
            let want: BTreeMap<graph::NativeKey, &solve::Cluster> = c.list.iter().map(|cl| (graph::NativeKey::Cluster(cl.key()), cl)).collect();
            let mut batch: Vec<(graph::NativeKey, Option<(std::sync::Arc<dyn graph::Native>, bool)>)> = self
                .reactive
                .native_keys()
                .filter(|k| matches!(k, graph::NativeKey::Cluster(_)) && !want.contains_key(k))
                .map(|k| (k, None))
                .collect();
            for (k, cl) in &want {
                let n = solve::ClusterNative::new((*cl).clone());
                if self.reactive.native(*k).and_then(|x| x.as_any().downcast_ref::<solve::ClusterNative>()) != Some(&n) {
                    batch.push((*k, Some((std::sync::Arc::new(n), true))));
                }
            }
            if !batch.is_empty() {
                self.reactive.set_natives(Tree::of(&self.docs), batch, true);
            }
            self.clusters = c;
        }
    }

    /// The first cluster in solve order whose solve could move something
    /// and that this pass hasn't solved, asked again after each solve,
    /// with the grouping taken again first: a cluster's write can wake a
    /// later one that reads it (council review of DS-9, Sol), or make a
    /// cluster cyclic, which is then not solved (review of DS-7, Sol).
    fn next_to_solve(&mut self, drivers: &[solve::Driver], solved: &BTreeMap<NodeId, usize>) -> Option<solve::Cluster> {
        self.sync_clusters();
        // Once each; again only if what it reads changed since (its
        // watcher ran), as through a layout another cluster's write moved
        // (review of DS-7, Sol), up to `RESOLVES` times.
        self.to_solve(drivers)
            .into_iter()
            .map(|i| &self.clusters.list[i])
            .find(|c| match solved.get(&c.key()) {
                None => true,
                Some(&n) => n < RESOLVES && self.reactive.ran(graph::NativeKey::Cluster(c.key())),
            })
            .cloned()
    }

    /// The clusters, in solve order, whose solve could move something: a
    /// driver is one of their variables or a finger holds one, their
    /// watching native ran since their last committed solve, or they have
    /// none. The rest are as their last solve left them (`unmoved`), found
    /// by index, not by a pass over every cluster (DS-3a, DS-3b).
    fn to_solve(&self, drivers: &[solve::Driver]) -> Vec<usize> {
        let mut keys: BTreeSet<NodeId> = self.reactive.ran_clusters().collect();
        keys.extend(self.fingers.iter().filter_map(|f| self.clusters.by_node.get(&f.node).copied()));
        keys.extend(drivers.iter().filter_map(|d| self.clusters.by_node.get(&d.leaf.node).copied()));
        if self.committed.len() < self.clusters.list.len() {
            keys.extend(self.clusters.at.keys().filter(|k| !self.committed.contains(k)).copied());
        }
        // A cluster in a cycle through bindings is never solved (DS-7).
        let mut order: Vec<usize> = keys.iter().filter(|k| !self.clusters.failed.contains(k)).filter_map(|k| self.clusters.at.get(k).copied()).collect();
        order.sort_unstable();
        #[cfg(feature = "differential")]
        for (i, c) in self.clusters.list.iter().enumerate() {
            assert!(order.contains(&i) || self.clusters.failed.contains(&c.key()) || self.unmoved(c, drivers), "cluster {} could move but is not solved", c.id);
        }
        order
    }

    /// Re-solve every cluster from the current resolved values, with the
    /// active fingers, previewing the results. Used during gestures and when
    /// the playhead moves a cluster's input.
    fn resolve_clusters_live(&mut self) -> SolveReport {
        let mut report = SolveReport { converged: true, ..Default::default() };
        if self.clusters.list.is_empty() {
            return report;
        }
        // The clusters that could have moved: their watching native ran,
        // a finger holds them, or they have not been committed; the rest
        // are as their last solve left them (DS-3a: no pass over all).
        let mut solved = BTreeMap::new();
        while let Some(c) = self.next_to_solve(&[], &solved) {
            *solved.entry(c.key()).or_insert(0) += 1;
            let c = &c;
            if self.unmoved(c, &[]) {
                continue;
            }
            let result = {
                let read = |l: Leaf| self.reactive.read(Tree::of(&self.docs), l);
                solve::solve_cluster(Tree::of(&self.docs), &read, c, &[], &self.fingers)
            };
            report.clusters += 1;
            report.vars += c.vars.len();
            report.iterations += result.iterations;
            report.evaluations += result.evaluations;
            if !solve::holds(&result) {
                // Keep the previous pose rather than show a jump (CS §5.5),
                // and pose it, so that only a change to its inputs tries
                // again, not every frame (review of DS-7, Sol).
                report.converged = false;
                self.pose(c);
                continue;
            }
            for (leaf, v) in result.values {
                let value = Value::Number(v);
                if self.reactive.read(Tree::of(&self.docs), leaf) != Some(value.clone()) {
                    self.reactive.preview_live_solve(Tree::of(&self.docs), leaf, value);
                }
            }
            // Its own previews ran its watcher: not a reason to solve it
            // again in this pass (a change that comes back through another
            // cluster's write does mark it again). A preview is not
            // committed: the next transaction still solves and writes it.
            self.reactive.clear_ran(graph::NativeKey::Cluster(c.key()));
            self.committed.remove(&c.key());
        }
        report
    }

    /// Whether cluster `c` can be left as it is: no driver or finger moves
    /// it, and everything its solve could read is as its last committed
    /// solve left it (§9.4, A6: such a solve returns the pose it starts
    /// from). Only `post_apply`'s solves record what they left (`pose`): a
    /// live solve's answer is a preview, which the next commit must still
    /// write. Under the owners' check, a cluster left is solved anyway and
    /// must come out where it is.
    fn unmoved(&self, c: &solve::Cluster, drivers: &[solve::Driver]) -> bool {
        if drivers.iter().any(|d| c.vars.contains(&d.leaf)) || self.fingers.iter().any(|f| c.nodes.contains(&f.node)) {
            return false;
        }
        // Its watching native ran since its last committed solve:
        // something of it changed (RE-5.5).
        if !self.committed.contains(&c.key()) || self.reactive.ran(graph::NativeKey::Cluster(c.key())) {
            return false;
        }
        #[cfg(feature = "differential")]
        self.check_unmoved(c);
        true
    }

    /// Record what cluster `c`'s converged solve left for its next one to
    /// compare with (`unmoved`).
    pub(crate) fn pose(&mut self, c: &solve::Cluster) {
        self.committed.insert(c.key());
        self.reactive.clear_ran(graph::NativeKey::Cluster(c.key()));
    }

    /// Under the owners' check: a cluster left unsolved solves to where it is.
    #[cfg(feature = "differential")]
    fn check_unmoved(&self, c: &solve::Cluster) {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("IRON_OWNER_CHECK").is_some()) {
            return;
        }
        let doc = Tree::of(&self.docs);
        let read = |l: Leaf| self.reactive.read(doc, l);
        // A cluster whose last solve failed keeps a pose its constraints
        // don't hold at; solving it again may well move it (DS-7).
        if !solve::violated(doc, &read, c).is_empty() {
            return;
        }
        let result = solve::solve_cluster(doc, &read, c, &[], &self.fingers);
        for (leaf, v) in result.values {
            let now = read(leaf).and_then(|x| x.as_f64());
            assert!(now.is_some_and(|n| (n - v).abs() < 1e-6), "cluster {} was left unsolved, but solving it moves {leaf} from {now:?} to {v}", c.id);
        }
    }

    /// Start dragging `id` by `anchor` (local coordinates). Decides the
    /// drag's mode from the roles at this moment.
    pub fn begin_drag(&mut self, id: NodeId, anchor: [f64; 2]) -> DragHandle {
        self.watch(id);
        let t2 = |f: &str| LeafPath::new(FacetKind::Transform2d, f).expect("declared");
        if let Some(cluster) = self.clusters.containing(id) {
            let free: Vec<Leaf> = cluster.vars.iter().copied().filter(|v| v.node == id).collect();
            if free.is_empty() {
                return DragHandle { node: id, anchor, mode: DragMode::Locked(vec![format!("{id} is fixed or bound in cluster {}", cluster.id)]) };
            }
            let cluster_id = cluster.id;
            let target = self.world_affine(id).apply(anchor);
            let mated = cluster.constraints.iter().any(|c| c.spec.kind == "mate" && c.nodes().any(|n| n == id));
            let hold_rot = mated.then(|| self.resolved(id, t2("rot")).and_then(|v| v.as_f64()).unwrap_or(0.0));
            self.fingers.push(Finger { node: id, anchor, target, hold_rot });
            self.drivers.extend(free);
            return DragHandle { node: id, anchor, mode: DragMode::Cluster(cluster_id) };
        }
        let mut free = [false, false];
        let mut locked = Vec::new();
        for (i, f) in ["x", "y"].iter().enumerate() {
            match self.handle(id, t2(f)) {
                Handle::Locked(reason) => locked.push(reason),
                _ => free[i] = true,
            }
        }
        if free == [false, false] {
            return DragHandle { node: id, anchor, mode: DragMode::Locked(locked) };
        }
        DragHandle { node: id, anchor, mode: DragMode::Axes { free, locked } }
    }

    /// Move the drag so that the anchor lands at `world` (document space,
    /// as far as the constraints and handles allow). Results are previewed.
    pub fn drag_to(&mut self, h: &DragHandle, world: [f64; 2]) -> SolveReport {
        match &h.mode {
            DragMode::Locked(_) => SolveReport { converged: true, ..Default::default() },
            DragMode::Cluster(_) => {
                for f in &mut self.fingers {
                    if f.node == h.node && f.anchor == h.anchor {
                        f.target = world;
                    }
                }
                self.resolve_clusters_live()
            }
            DragMode::Axes { free, .. } => {
                // The origin that puts the anchor at `world`: undo the
                // parent's transform, then the node's own rotation and scale.
                let t2 = |f: &str| LeafPath::new(FacetKind::Transform2d, f).expect("declared");
                let num = |s: &StoreCore, f: &str, d: f64| s.resolved(h.node, t2(f)).and_then(|v| v.as_f64()).unwrap_or(d);
                let parent = match Tree::of(&self.docs).live(h.node).and_then(|n| n.parent) {
                    Some(p) => self.world_affine(p),
                    None => Affine2::IDENTITY,
                };
                let local_target = parent.inverse().unwrap_or(Affine2::IDENTITY).apply(world);
                let m = Affine2::from_trs(0.0, 0.0, num(self, "rot", 0.0), num(self, "sx", 1.0), num(self, "sy", 1.0));
                let offset = m.apply(h.anchor);
                let origin = [local_target[0] - offset[0], local_target[1] - offset[1]];
                for (i, f) in ["x", "y"].iter().enumerate() {
                    if free[i] {
                        let _ = self.preview_target(h.node, t2(f), Value::Number(origin[i]));
                    }
                }
                SolveReport { converged: true, ..Default::default() }
            }
        }
    }

    // ---- Plugging (component-model.md §4.3) --------------------------------

    /// The port anchors in `composition`, with where each is and what it is
    /// connected to.
    pub fn port_anchors(&self, composition: NodeId) -> Vec<plug::PortAnchor> {
        let read = |l: Leaf| self.reactive.read(Tree::of(&self.docs), l);
        plug::port_anchors(Tree::of(&self.docs), composition, &read)
    }

    /// The pages a port's anchors can be in: its own page, and those
    /// picturing the entities it is inside.
    fn port_pages(&self, port: NodeId) -> BTreeSet<NodeId> {
        let doc = Tree::of(&self.docs);
        let mut out: BTreeSet<NodeId> = composition::composition_of(doc, port).into_iter().collect();
        let entity = TypeId::lookup("entity").expect("registered");
        let mut at = doc.live(port).and_then(|n| n.parent);
        while let Some(n) = at.and_then(|a| doc.live(a)) {
            if n.ty == entity {
                out.extend(composition::figures_of(doc, n.id).into_iter().filter_map(|f| composition::composition_of(doc, f)));
            }
            at = n.parent;
        }
        out
    }

    /// Remove a connection, as one transaction: the far ends that followed
    /// it stay where they are (their positions set, as overrides inside an
    /// instance) rather than return to their template positions.
    pub fn unplug(&mut self, connection: NodeId, label: impl Into<String>, actor: Actor) -> Result<Version, String> {
        let t2 = |f: &str| LeafPath::new(FacetKind::Transform2d, f).expect("declared");
        let ends = port::ends(Tree::of(&self.docs), connection).ok_or_else(|| format!("{connection} is not a connection"))?;
        let pages: BTreeSet<NodeId> = self.port_pages(ends.0).into_iter().chain(self.port_pages(ends.1)).collect();
        let pins: Vec<(NodeId, f64, f64)> = pages
            .into_iter()
            .flat_map(|c| self.port_anchors(c))
            .filter(|a| a.follow && (a.outer == ends.0 || a.outer == ends.1 || a.port == ends.0 || a.port == ends.1))
            .filter_map(|a| Some((a.anchor, self.resolved(a.anchor, t2("x"))?.as_f64()?, self.resolved(a.anchor, t2("y"))?.as_f64()?)))
            .collect();
        let mut ops: Vec<Op> = Tree::of(&self.docs).relations_from(connection).map(|r| Op::Unlink { id: r.id }).collect();
        ops.push(Op::Delete { id: connection });
        let label = label.into();
        let tx = |label: &str, ops| TransactionInput { label: label.to_owned(), actor, ts: 0, idempotency_key: None, ops, exact: false };
        let first = self.apply(tx(&label, ops)).map_err(|e| e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?.version;
        let sets: Vec<Op> = pins
            .into_iter()
            .flat_map(|(a, x, y)| [Op::Set { id: a, path: t2("x"), slot: Slot::Const(Value::Number(x)) }, Op::Set { id: a, path: t2("y"), slot: Slot::Const(Value::Number(y)) }])
            .collect();
        if sets.is_empty() {
            return Ok(first);
        }
        match self.apply(tx(&label, sets)) {
            Ok(a) => {
                self.merge_with_previous(first, label);
                Ok(a.version)
            }
            Err(e) => {
                self.retract(first, 0);
                Err(e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))
            }
        }
    }

    /// Start dragging the port at `anchor` to plug it somewhere: a loose
    /// end moves itself, a rigid port moves `moved` (the instance it
    /// belongs to, as the pointer reached it). A connected port is unplugged
    /// at once, so the drag shows it free; `finish_plug` or `cancel_plug`
    /// settles it.
    pub fn begin_plug(&mut self, anchor: NodeId, moved: NodeId) -> Result<Plugging, String> {
        let page = composition::composition_of(Tree::of(&self.docs), anchor).ok_or_else(|| format!("{anchor} is not on a page"))?;
        let from = self.port_anchors(page).into_iter().find(|a| a.anchor == anchor).ok_or_else(|| format!("{anchor} is not a port's anchor"))?;
        if from.sealed {
            return Err(format!("{} is inside a component that does not expose it", from.port));
        }
        let unplugged = match from.connection {
            Some(c) => Some(self.unplug(c, format!("disconnect {}", from.name), Actor::Human)?),
            None => None,
        };
        let moved = if from.follow { anchor } else { moved };
        self.begin_gesture(&[moved]);
        let grab = if from.follow {
            [0.0, 0.0]
        } else {
            let m = self.world_affine(moved).inverse().unwrap_or(Affine2::IDENTITY).then(self.world_affine(anchor));
            m.apply([0.0, 0.0])
        };
        let drag = self.begin_drag(moved, grab);
        let rot0 = self.resolved(moved, LeafPath::new(FacetKind::Transform2d, "rot").expect("declared")).and_then(|v| v.as_f64()).unwrap_or(0.0);
        Ok(Plugging { was: from.partner, from, moved, drag, rot0, unplugged })
    }

    /// The ports the drag could plug into now.
    pub fn plug_targets(&self, p: &Plugging) -> Vec<plug::PortAnchor> {
        let Some(page) = p.from.composition else { return Vec::new() };
        self.port_anchors(page).into_iter().filter(|t| plug::compatible(Tree::of(&self.docs), &p.from, t).is_ok()).collect()
    }

    /// Move the drag's port to `world` (its composition), or snap it onto
    /// `target`: onto its anchor, and turned to face it when it is rigid.
    pub fn plug_drag(&mut self, p: &Plugging, world: [f64; 2], target: Option<&plug::PortAnchor>) -> SolveReport {
        let at = target.map_or(world, |t| t.world);
        if !p.from.follow {
            let rot = match target {
                Some(t) if !t.follow => {
                    let turn = t.facing + std::f64::consts::PI - p.from.facing;
                    p.rot0 + (turn + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
                }
                _ => p.rot0,
            };
            let path = LeafPath::new(FacetKind::Transform2d, "rot").expect("declared");
            if self.resolved(p.moved, path).and_then(|v| v.as_f64()).is_none_or(|r| (r - rot).abs() > 1e-12) {
                let _ = self.preview_target(p.moved, path, Value::Number(rot));
            }
        }
        self.drag_to(&p.drag, at)
    }

    /// Release a plug drag: plugged into `target` when given, else left
    /// where it was dropped. One history entry with the drag's unplug;
    /// released back on the port it came from, nothing changes. Returns the
    /// entry's version, `None` when nothing changed.
    pub fn finish_plug(&mut self, p: Plugging, target: Option<plug::PortAnchor>) -> Result<Option<Version>, String> {
        self.end_drag(&p.drag);
        if p.was.is_some() && target.as_ref().map(|t| t.outer) == p.was {
            self.cancel_gesture();
            if let Some(v) = p.unplugged {
                self.retract(v, 0);
            }
            return Ok(None);
        }
        let label = match &target {
            Some(t) => format!("connect {} to {}", p.from.name, t.name),
            None if p.was.is_some() => format!("disconnect {}", p.from.name),
            None => format!("move {}", p.from.name),
        };
        let mut last = p.unplugged;
        let fold = |s: &mut StoreCore, last: &mut Option<Version>, now: Version| {
            if let Some(v) = *last {
                s.merge_with_previous(v, label.clone());
            }
            *last = Some(now);
        };
        if p.from.follow && target.is_some() {
            // The end will sit on its partner; where the pointer left it
            // is not kept.
            self.cancel_gesture();
        } else {
            match self.commit_gesture(label.clone(), Actor::Human, 0) {
                Some(Ok(a)) => fold(self, &mut last, a.version),
                Some(Err(e)) => return Err(e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")),
                None => {}
            }
        }
        if let Some(t) = target {
            let id = self.docs.authored.next_id();
            let rels = self.docs.authored.next_relation_ids(2);
            // Two loose ends: the one landed on holds the joint.
            let held = (p.from.follow && t.follow).then_some(t.outer);
            let ops = plug::plug_ops(Tree::of(&self.docs), p.from.outer, t.outer, held, id, [rels[0], rels[1]])?;
            let input = TransactionInput { label: label.clone(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false };
            let a = self.apply(input).map_err(|e| e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
            fold(self, &mut last, a.version);
        }
        Ok(last)
    }

    /// Abandon a plug drag (Esc): nothing moves, and the port is connected
    /// as it was.
    pub fn cancel_plug(&mut self, p: Plugging) {
        self.end_drag(&p.drag);
        self.cancel_gesture();
        if let Some(v) = p.unplugged {
            self.retract(v, 0);
        }
    }

    /// Forget the drag's finger without committing or cancelling the gesture.
    pub fn end_drag(&mut self, h: &DragHandle) {
        self.fingers.retain(|f| !(f.node == h.node && f.anchor == h.anchor));
    }

    /// A page's playhead (`EN-20`): its clock's `t` as read (a gesture's
    /// preview of it counts), timeline.md §4.1; 0 for a page that has
    /// never had one. While a text is read that says its time, that
    /// (`reading.rs`); its own stands still beneath.
    pub fn playhead(&self, page: NodeId) -> f64 {
        self.laid.get(&page).or_else(|| self.times.get(&page)).copied().unwrap_or(0.0)
    }

    /// The time a clip is sampled at: its page's playhead.
    pub fn clip_time(&self, clip: NodeId) -> f64 {
        time::home(Tree::of(&self.docs), clip).map_or(0.0, |p| self.playhead(p))
    }

    /// Bumped whenever any playhead moves.
    pub fn playhead_epoch(&self) -> u64 {
        self.playhead_epoch
    }

    /// Move `page`'s playhead: a session op on its clock's `t` (the clock
    /// is created when missing), so it is never saved or undone. Its
    /// running clips are resampled; leaves whose animated value moved are
    /// reported like any other resolved change.
    pub fn set_playhead(&mut self, page: NodeId, t: f64) {
        if self.time_is_read(page) {
            return self.try_time(page, t, false);
        }
        self.move_playhead(page, t);
    }

    /// Let `page` play, or hold it: its own clock, or while a text says its time, from where that has it. `t`: from there.
    pub fn play(&mut self, page: NodeId, on: bool, t: Option<f64>) -> Result<(), ApplyError> {
        let clock = self.ensure_clock(page)?;
        if self.time_is_read(page) {
            self.play_read(page, on, t);
            return Ok(());
        }
        if let Some(t) = t {
            self.move_playhead(page, t);
        }
        self.apply_session(vec![Op::Set { id: clock, path: clock_path("playing"), slot: Slot::Const(Value::Bool(on)) }])
    }

    fn move_playhead(&mut self, page: NodeId, t: f64) {
        // Taken first, so the op's own sync finds nothing to do and the
        // resample below runs once.
        self.program_event();
        self.times.insert(page, t);
        self.playhead_epoch += 1;
        if let Ok(c) = self.ensure_clock(page) {
            let _ = self.session_ops(vec![Op::Set { id: c, path: clock_path("t"), slot: Slot::Const(Value::Number(t)) }]);
        }
        self.resample_running(Some(&[page]));
        self.settle(SettleMode::Live { clusters: true });
        self.show_reading();
    }

    /// The composition the timeline shows: its clips and its instances'
    /// machines, never the whole document's (`EN-18`).
    pub fn timeline_focus(&self) -> Option<NodeId> {
        self.timeline_focus.filter(|&c| Tree::of(&self.docs).is_live(c))
    }

    pub fn set_timeline_focus(&mut self, composition: Option<NodeId>) {
        self.timeline_focus = composition;
    }

    /// What the timeline shows for `composition` (`EN-20`): the clips on
    /// its timeline and on the pages it shows through embeds (they play in
    /// step with it, `pages_shown_from`), and the entities those pages
    /// picture or hold, for their machines' lanes: from the owner index and
    /// the embed topology, without a pass over the document (`EN-18`).
    pub fn timeline_items(&self, composition: Option<NodeId>) -> (Vec<NodeId>, Vec<NodeId>) {
        let Some(page) = composition else { return (Vec::new(), Vec::new()) };
        let ix = &self.owner_index;
        let pages = self.pages_shown_from(page);
        // A pictured entity's unit is its outermost entity (`demand.rs`).
        let doc = Tree::of(&self.docs);
        let pictured: BTreeSet<demand::Unit> = pages.iter().filter_map(|c| ix.figures_of_comp.get(c)).flatten().map(|&e| ix.owner_of(doc, e)).filter(|u| matches!(u, demand::Unit::Entity(_))).collect();
        let owners: Vec<demand::Unit> = pages.iter().map(|&c| demand::Unit::Composition(c)).chain(pictured).collect();
        let entities: BTreeSet<NodeId> = owners.iter().filter_map(|h| ix.entities_by_owner.get(h)).flatten().copied().collect();
        let clips: BTreeSet<NodeId> = pages.iter().flat_map(|&p| self.clips_on(p)).collect();
        (clips.into_iter().collect(), entities.into_iter().collect())
    }

    /// `page` and the pages it shows through embeds, at any depth. Until an
    /// embed maps time of its own (`EN-16`), driving a page's playhead
    /// drives theirs, so what it shows plays in step with it (`EN-20`).
    pub fn pages_shown_from(&self, page: NodeId) -> Vec<NodeId> {
        self.embed_topology.shown_from(page).into_iter().collect()
    }

    /// The clips on `page`'s timeline (`EN-20`), from the owner index.
    pub fn clips_on(&self, page: NodeId) -> Vec<NodeId> {
        self.owner_index.clips_by_owner.get(&demand::Unit::Composition(page)).map(|m| m.keys().copied().collect()).unwrap_or_default()
    }

    /// Clips that could not be sampled at the current time, by clip node.
    pub fn time_errors(&self) -> &std::collections::BTreeMap<NodeId, String> {
        &self.time_errors
    }

    /// The session's clocks and the pages they time (`EN-20`): the
    /// session root's children, one per page that has had a playhead.
    fn clocks(&self) -> Vec<(NodeId, NodeId)> {
        let Some(root) = self.live_of_type("session") else { return Vec::new() };
        let doc = Tree::of(&self.docs);
        work::visit_map(work::CLOCKS, doc.children(root).len());
        doc.children(root).iter().filter_map(|&c| Some((c, doc.get::<facet::Clock>(c)?.page.constant()?.as_ref()?))).collect()
    }

    /// `page`'s clock (timeline.md §4.1, `EN-20`).
    pub fn clock_of(&self, page: NodeId) -> Option<NodeId> {
        self.docs.authored.session_refs_to(page).find(|l| l.path == clock_path("page")).map(|l| l.node)
    }

    /// `page`'s clock, created (with the session root, if that is missing
    /// too) at its current time when there is none.
    pub fn ensure_clock(&mut self, page: NodeId) -> Result<NodeId, ApplyError> {
        if let Some(c) = self.clock_of(page) {
            return Ok(c);
        }
        let ty = |n: &str| TypeId::lookup(n).expect("registered");
        let mut ops = Vec::new();
        let root = match self.live_of_type("session") {
            Some(r) => r,
            None => {
                let r = self.docs.authored.next_session_ids(1)[0];
                ops.push(Op::Create { id: r, ty: ty("session"), parent: None, order: OrderKey::first(), facets: vec![] });
                r
            }
        };
        let id = *self.docs.authored.next_session_ids(ops.len() + 1).last().expect("one id");
        let mut clock = FacetKind::Clock.default_facet();
        let _ = clock.set("page", Slot::Const(Value::Ref(page)));
        let _ = clock.set("t", Slot::Const(Value::Number(self.times.get(&page).copied().unwrap_or(0.0))));
        let doc = Tree::of(&self.docs);
        let last = doc.children(root).last().and_then(|&n| doc.order_of(n));
        let order = last.map_or_else(OrderKey::first, |o| OrderKey::after(&o));
        ops.push(Op::Create { id, ty: ty("clock"), parent: Some(root), order, facets: vec![clock] });
        self.session_ops(ops)?;
        if self.time_is_read(page) {
            self.show_reading();
        }
        Ok(id)
    }

    /// Follow the clocks: where a clock's `t` as read moved from the
    /// playhead its page's clips were last sampled at, resample them. True
    /// when one did; callers re-solve.
    fn sync_clock(&mut self) -> bool {
        let clocks = self.take_woken(FacetKind::Clock);
        let doc = Tree::of(&self.docs);
        let (mut moved, mut read) = (Vec::new(), false);
        for c in clocks {
            let Some(page) = doc.get::<facet::Clock>(c).and_then(|v| v.page.constant()?.as_ref()) else { continue };
            // A ruler dragged, or let go of, where a text says the time.
            if self.time_is_read(page) {
                read = true;
                continue;
            }
            let leaf = Leaf { node: c, path: clock_path("t") };
            let Some(Value::Number(t)) = self.reactive.read(doc, leaf) else { continue };
            if t != self.playhead(page) && t.is_finite() {
                moved.push((page, t));
            }
        }
        if moved.is_empty() {
            if read {
                self.show_reading();
            }
            return read;
        }
        let pages: Vec<NodeId> = moved.iter().map(|&(p, _)| p).collect();
        self.times.extend(moved.iter().copied());
        self.playhead_epoch += 1;
        self.resample_running(Some(&pages));
        // What a moved page shows through embeds follows it (a ruler scrub
        // previews the page's own clock only): until an embed maps time of
        // its own (`EN-16`), it plays in step (`EN-20`). Their clocks are
        // set, and the nested sync resamples them.
        let mut follow: Vec<(NodeId, f64)> = Vec::new();
        for &(p, t) in &moved {
            for q in self.pages_shown_from(p) {
                if q != p && !self.time_is_read(q) && self.playhead(q) != t && !follow.iter().any(|&(f, _)| f == q) {
                    follow.push((q, t));
                }
            }
        }
        if !follow.is_empty() {
            let mut ops = Vec::new();
            for (q, t) in follow {
                if let Ok(c) = self.ensure_clock(q) {
                    ops.push(Op::Set { id: c, path: clock_path("t"), slot: Slot::Const(Value::Number(t)) });
                }
            }
            let _ = self.session_ops(ops);
        }
        self.show_reading();
        true
    }

    /// Sample every clip and publish what they drive: after the
    /// structure changed (a clip, a key or a link made or gone).
    fn resample(&mut self) {
        let doc = Tree::of(&self.docs);
        // With demand decided, a clip that does not run (its page paused)
        // keeps what it gave, as its page does (`EN-9`): only what no clip
        // drives any more is withdrawn. Before the gate decides, every clip runs.
        let t = |c: NodeId| self.clip_time(c);
        let sample = if self.observe_all || !self.gate_initialized {
            time::sample(doc, &t)
        } else {
            let clip_ty = TypeId::lookup("clip").expect("registered");
            let paused: Vec<NodeId> = doc.nodes_of_type(clip_ty).filter(|c| !self.running_clips.contains(c)).collect();
            let held = time::sample_clips(doc, &t, paused.iter().copied());
            let running = time::sample_clips(doc, &t, self.running_clips.iter().copied());
            let mut values = running.values;
            for leaf in held.targets {
                if let Some(s) = self.reactive.signal(leaf).filter(|s| s.producer == ProducerId::CLIPS) {
                    values.entry(leaf).or_insert_with(|| s.value.clone());
                }
            }
            let mut errors = running.errors;
            errors.extend(paused.iter().filter_map(|c| self.time_errors.get(c).map(|e| (*c, e.clone()))));
            time::Sample { values, errors, targets: Default::default() }
        };
        self.time_errors = sample.errors;
        self.reactive.publish(Tree::of(&self.docs), ProducerId::CLIPS, sample.values);
    }

    /// Sample `clips`, each at its page's playhead, and publish only deltas
    /// (`EN-8b`).
    fn sample_clip_subset(&mut self, clips: &[NodeId]) {
        if clips.is_empty() {
            return;
        }
        let sample = time::sample_clips(Tree::of(&self.docs), &|c| self.clip_time(c), clips.iter().copied());
        for c in clips {
            self.time_errors.remove(c);
        }
        self.time_errors.extend(sample.errors);
        // What a running clip drives but gave nothing for now (before its
        // first key) goes back to what it is without the clip (council
        // review of DS-2).
        // A leaf another clip drives, one on a paused page holding its
        // value, is that clip's to give or withdraw: the clips publish as
        // one producer, so withdrawing it would drop the held value.
        let doc = Tree::of(&self.docs);
        let others = |l: &Leaf| {
            doc.relations_to(l.node).any(|r| {
                r.rel == RelKind::Animates
                    && !clips.contains(&r.from)
                    && doc.get::<facet::Clip>(r.from).and_then(|c| c.prop.constant()).and_then(|v| v.as_str()).and_then(|p| p.parse::<facet::LeafPath>().ok()) == Some(l.path)
            })
        };
        let gone: Vec<Leaf> = sample.targets.iter().filter(|l| !sample.values.contains_key(l) && !others(l)).copied().collect();
        if !sample.values.is_empty() || !gone.is_empty() {
            self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::CLIPS, sample.values, &gone);
        }
    }

    /// Sample the clips animating something on a running clock (as the
    /// gate last decided), publishing what changed: the playhead moving, a
    /// constant set. A clip on a paused page holds its value until its page
    /// runs again, when the gate decides again and newly-running clips are
    /// sampled (DS-2, EN-8b).
    /// Only the clips on `pages` when given: their playheads moved.
    fn resample_running(&mut self, pages: Option<&[NodeId]>) {
        // Before the gate has decided, and with everything observed, every
        // clip runs.
        if self.observe_all || !self.gate_initialized {
            return self.resample();
        }
        let clips: Vec<NodeId> = match pages {
            Some(pages) => pages.iter().flat_map(|&p| self.clips_on(p)).filter(|c| self.running_clips.contains(c)).collect(),
            None => self.running_clips.iter().copied().collect(),
        };
        self.sample_clip_subset(&clips);
    }

    /// Name a host producer of runtime signals (a simulation, a Model) and
    /// get the id its publishes carry. Names are for reporting only.
    pub fn register_producer(&mut self, name: &str) -> ProducerId {
        let id = ProducerId(self.producers.keys().next_back().map_or(ProducerId::FIRST_HOST.0, |p| p.0 + 1));
        self.producers.insert(id, name.to_owned());
        id
    }

    /// The host producers registered so far, by id.
    pub fn producers(&self) -> impl Iterator<Item = (ProducerId, &str)> {
        self.producers.iter().map(|(p, n)| (*p, n.as_str()))
    }

    /// The host producer registered under `name`, if any.
    pub fn producer(&self, name: &str) -> Option<ProducerId> {
        self.producers.iter().find(|(_, n)| n.as_str() == name).map(|(p, _)| *p)
    }

    /// A producer's name: the two built-in ones, or what the host registered.
    pub fn producer_name(&self, producer: ProducerId) -> String {
        match producer {
            ProducerId::CLIPS => "clips".to_owned(),
            ProducerId::NETWORK => "network".to_owned(),
            ProducerId::LAYOUT => "layout".to_owned(),
            ProducerId::READING => "the narrative that is being read".to_owned(),
            p => self.producers.get(&p).cloned().unwrap_or_else(|| format!("producer {}", p.0)),
        }
    }

    /// Publish a host producer's signals for this frame (vision 10 §4):
    /// `values` replaces everything the producer published before. The
    /// values are read beneath bindings and above authored constants, never
    /// enter the document or its history, and re-evaluate what reads them.
    /// A leaf another producer holds, or a bound leaf, is refused and listed
    /// in `signal_errors`.
    pub fn publish(&mut self, producer: ProducerId, values: std::collections::BTreeMap<Leaf, Value>) {
        self.program_event();
        self.reactive.publish(Tree::of(&self.docs), producer, values);
        self.settle(SettleMode::Live { clusters: true });
        self.show_reading();
    }

    /// `publish`, changing only `set` and withdrawing only `unset`: what a
    /// producer that knows what changed sends, rather than all it drives
    /// (`EN-10`).
    pub fn publish_delta(&mut self, producer: ProducerId, set: std::collections::BTreeMap<Leaf, Value>, unset: &[Leaf]) {
        self.program_event();
        self.reactive.publish_delta(Tree::of(&self.docs), producer, set, unset);
        self.settle(SettleMode::Live { clusters: true });
        self.show_reading();
    }

    /// Release everything a producer published; its leaves read as authored.
    pub fn unpublish(&mut self, producer: ProducerId) {
        self.publish(producer, Default::default());
    }

    /// Every runtime signal currently published, by leaf.
    pub fn signals(&self) -> std::collections::BTreeMap<Leaf, Signal> {
        self.reactive.signals()
    }

    /// Leaves a producer asked for while another held them, or while bound.
    pub fn signal_errors(&self) -> &std::collections::BTreeMap<Leaf, String> {
        self.reactive.signal_errors()
    }

    /// Freeze a producer's signals into the document: one transaction that
    /// sets every leaf it holds to the published value as a constant, after
    /// which the producer holds nothing (the host stops it or it republishes,
    /// and takes the leaves back). `None` when it holds nothing.
    pub fn freeze(&mut self, producer: ProducerId, label: String, actor: Actor, ts: u64) -> Option<Result<Applied, Vec<ApplyError>>> {
        let held = self.reactive.published_by(producer);
        if held.is_empty() {
            return None;
        }
        let ops: Vec<Op> = held.into_iter().map(|(leaf, value)| Op::Set { id: leaf.node, path: leaf.path, slot: Slot::Const(value) }).collect();
        self.unpublish(producer);
        Some(self.apply(TransactionInput { label, actor, ts, idempotency_key: None, ops, exact: false }))
    }

    pub fn reactive(&self) -> &graph::Reactive {
        &self.reactive
    }

    /// The value a reader sees for a leaf: the gesture preview if one is in
    /// progress, else the binding's resolved value, else the constant.
    pub fn resolved(&self, id: NodeId, path: LeafPath) -> Option<Value> {
        self.reactive.read(Tree::of(&self.docs), Leaf { node: id, path })
    }

    /// Whether `take_changes` would return anything: for a consumer that
    /// polls without taking (a cache of overlay geometry, the sync's early
    /// out).
    pub fn changes_pending(&self) -> bool {
        !self.pending.is_empty() || self.reactive.has_pending() || self.geometry.has_pending()
    }

    /// What moved since the last take (reactive-engine.md §12.2): one set
    /// for every consumer, taken once. A host with several consumers keeps
    /// what each has not yet used, so none takes what another needs.
    pub fn take_changes(&mut self) -> Changes {
        let mut c = std::mem::take(&mut self.pending);
        self.docs.gone.clear();
        c.values = self.reactive.take_changed();
        c.marks = self.reactive.take_marks();
        c.geometry = self.geometry.take(Tree::of(&self.docs), self.reactive.take_moved());
        c.geometry.add_parents(&c.structure);
        c.revisions = changes::Revisions { authored: self.docs.authored.version(), session: self.session_version };
        c.sorted()
    }

    /// What `take_changes` would return now, without taking it: the
    /// differential snapshot's view of what is pending.
    #[cfg(feature = "differential")]
    pub(crate) fn peek_changes(&self) -> Changes {
        let mut c = self.pending.clone();
        let (values, marks, touched) = self.reactive.peek();
        c.values = values;
        c.marks = marks;
        c.geometry = self.geometry.classify(Tree::of(&self.docs), &touched);
        c.geometry.add_parents(&c.structure);
        c.revisions = changes::Revisions { authored: self.docs.authored.version(), session: self.session_version };
        c.sorted()
    }

    /// The node's local space to document 2D space, through every live
    /// ancestor, reading resolved values (previews, bindings, clips). Equal
    /// to the materialised entity's `GlobalTransform`; see `geom`.
    pub fn world_affine(&self, id: NodeId) -> Affine2 {
        geom::world_affine(Tree::of(&self.docs), &|l| self.reactive.read(Tree::of(&self.docs), l), id)
    }

    /// The node's local 3D space to its composition's (`geom::world_affine3`).
    pub fn world_affine3(&self, id: NodeId) -> geom::Affine3 {
        geom::world_affine3(Tree::of(&self.docs), &|l| self.reactive.read(Tree::of(&self.docs), l), id)
    }

    /// The node's own transform in its parent's space, from resolved values.
    pub fn local_affine(&self, id: NodeId) -> Affine2 {
        geom::local_affine(Tree::of(&self.docs), &|l| self.reactive.read(Tree::of(&self.docs), l), id)
    }

    /// A node's extent in its parent's space: its own bounds and its
    /// children's, through its transform.
    pub fn extent(&self, id: NodeId) -> Option<kurbo::Rect> {
        let a = self.local_affine(id).0;
        let to_parent = kurbo::Affine::new([a[0], a[1], a[2], a[3], a[4], a[5]]);
        let own = self.local_bounds(id).map(|b| b.geometry);
        let kids = Tree::of(&self.docs).children(id).iter().filter(|c| !c.is_expanded() || id.is_expanded() || Tree::of(&self.docs).live(id).is_some_and(|n| n.ty.name() == "use")).filter_map(|&c| self.extent(c)).reduce(|x, y| x.union(y));
        let r = match (own, kids) {
            (Some(a), Some(b)) => a.union(b),
            (a, b) => a.or(b)?,
        };
        Some(to_parent.transform_rect_bbox(r))
    }

    /// A drawable node's extent in its own space (`geom::local_bounds`).
    pub fn local_bounds(&self, id: NodeId) -> Option<geom::LocalBounds> {
        geom::local_bounds(self, id)
    }

    #[cfg(feature = "differential")]
    pub(crate) fn moves(&self) -> &geom::Moves {
        &self.geometry
    }

    /// Re-measure every text node if the fonts changed since the last
    /// call (a family arrived): their bounds and glyphs move with no
    /// document change, so they are reported as changed here. Cheap when
    /// nothing changed; a host calls it once a frame.
    pub fn refresh_text(&mut self) -> bool {
        let generation = iron_text::engine().generation();
        if generation == self.text_generation {
            return false;
        }
        self.program_event();
        self.text_generation = generation;
        let text = TypeId::lookup("text").expect("registered");
        let path: LeafPath = "text.content".parse().expect("declared leaf");
        let ids: Vec<NodeId> = Tree::of(&self.docs).nodes_of_type(text).filter(|&n| Tree::of(&self.docs).is_live(n)).collect();
        for id in &ids {
            let leaf = Leaf { node: *id, path };
            self.reactive.mark(leaf);
        }
        // New faces measure differently: layouts holding text reflow.
        self.reactive.set_input(Tree::of(&self.docs), graph::InputKey::Fonts, Some(std::sync::Arc::new(generation)));
        self.settle(SettleMode::Flush);
        !ids.is_empty()
    }

    /// Preview a leaf's value for the duration of a gesture. Bindings that
    /// read it re-evaluate now; nothing is written to the document until
    /// [`Store::commit_gesture`].
    pub fn preview(&mut self, id: NodeId, path: LeafPath, value: Value) {
        self.watch(id);
        let leaf = Leaf { node: id, path };
        self.program_event();
        self.edited([leaf].into_iter());
        self.drivers.insert(leaf);
        self.reactive.preview(Tree::of(&self.docs), leaf, value);
        self.sync_clock();
        self.settle(SettleMode::Live { clusters: true });
    }

    /// Withdraw one leaf's preview (it reads as the document again).
    pub fn unpreview(&mut self, id: NodeId, path: LeafPath) {
        let leaf = Leaf { node: id, path };
        self.program_event();
        self.edited([leaf].into_iter());
        self.drivers.remove(&leaf);
        self.reactive.unpreview(Tree::of(&self.docs), leaf);
        let clocked = self.sync_clock();
        self.settle(SettleMode::Live { clusters: clocked });
    }

    /// How a gesture on this leaf would be realised right now: directly, by
    /// inverting a linear binding onto its one constant source, or not at
    /// all (see `handle`).
    pub fn handle(&self, id: NodeId, path: LeafPath) -> Handle {
        handle::handle(Tree::of(&self.docs), &self.reactive, Leaf { node: id, path })
    }

    /// Preview a *target* value for a leaf through its handle: a constant is
    /// previewed as is; a linearly bound leaf previews its source so the
    /// binding re-evaluates to `value`. `Err` with the reason when locked.
    pub fn preview_target(&mut self, id: NodeId, path: LeafPath, value: Value) -> Result<(), String> {
        let leaf = Leaf { node: id, path };
        let (handle, target) = self.current(|s| (s.handle(id, path), handle::resolve_target(Tree::of(&s.docs), &s.reactive, leaf, value.clone())));
        // A view that moves its subject rigidly: both leaves by the same
        // amount, each held in range, so a slice pushed against the end of
        // its transition shortens there rather than stopping (`handle::rigid`).
        if let (Some((with, (lo, hi))), Handle::Linear { source, a, b }) = (handle::rigid(Tree::of(&self.docs), id), handle)
            && let Some(y) = value.as_f64()
        {
            let authored = |l: Leaf| Tree::of(&self.docs).leaf(l.node, l.path).and_then(|s| s.constant()).and_then(Value::as_f64);
            if let Some(s0) = authored(source) {
                let d = (y - b) / a - s0;
                let moved: Vec<(Leaf, f64)> = std::iter::once(source).chain(with.into_iter().filter(|l| *l != source)).filter_map(|l| Some((l, authored(l)?))).collect();
                for (l, v) in moved {
                    self.preview(l.node, l.path, Value::Number((v + d).clamp(lo, hi)));
                }
                return Ok(());
            }
        }
        let (target, v) = target?;
        self.preview(target.node, target.path, v);
        Ok(())
    }

    /// What dragging a code model's solid along `axis` writes (`handle::solid_drag`).
    pub fn solid_drag(&mut self, id: NodeId, axis: &str) -> Option<handle::Entry> {
        self.current(|s| handle::solid_drag(Tree::of(&s.docs), &s.reactive, id, axis))
    }

    /// Preview that drag at `y` along its axis.
    pub fn preview_entry(&mut self, e: &handle::Entry, y: f64) -> Result<(), String> {
        let (leaf, v) = self.current(|s| handle::resolve_entry(Tree::of(&s.docs), &s.reactive, e, y))?;
        self.preview(leaf.node, leaf.path, v);
        Ok(())
    }

    pub fn gesture_in_progress(&self) -> bool {
        !self.reactive.gesture_preview().is_empty()
            || (self.gesture.is_some() && !self.reactive.live_solve_preview().is_empty())
    }

    // ---- Gesture ownership (`gesture`) ---------------------------------------

    /// Start a gesture on `nodes`, the ones whose pose it reads. A gesture
    /// already running is cancelled: there is one pointer. Previews and drags
    /// without a gesture start one implicitly.
    pub fn begin_gesture(&mut self, nodes: &[NodeId]) -> GestureId {
        if self.gesture.is_some() {
            self.end_gesture(GestureStatus::Cancelled("a newer gesture began".into()));
        }
        let id = GestureId(self.next_gesture);
        self.next_gesture += 1;
        self.gesture = Some(gesture::ActiveGesture { id, nodes: nodes.iter().copied().collect(), unkeyed: false, began: self.began() });
        id
    }

    /// Have the running gesture commit its leaves as themselves, never as
    /// keys, whatever auto-keyframe says: a drag in a view whose context
    /// sets `animate.keys="off"` (the timeline, where a drag edits the
    /// animation itself: a key's time, a clip's start).
    pub fn unkeyed_gesture(&mut self) {
        if let Some(g) = &mut self.gesture {
            g.unkeyed = true;
        }
    }

    /// The gesture running now, if any.
    pub fn active_gesture(&self) -> Option<GestureId> {
        self.gesture.as_ref().map(|g| g.id)
    }

    /// Whether `id` is still running, and if not, how it ended.
    pub fn gesture_status(&self, id: GestureId) -> GestureStatus {
        match (&self.gesture, &self.ended) {
            (Some(g), _) if g.id == id => GestureStatus::Active,
            (_, Some((e, status))) if *e == id => status.clone(),
            _ => GestureStatus::Unknown,
        }
    }

    /// Add `id` to the running gesture's watched nodes, starting one if
    /// none runs.
    fn watch(&mut self, id: NodeId) {
        match &mut self.gesture {
            Some(g) => {
                g.nodes.insert(id);
            }
            None => {
                self.begin_gesture(&[id]);
            }
        }
    }

    /// Drop the running gesture's previews and record how it ended.
    fn end_gesture(&mut self, status: GestureStatus) {
        self.drivers.clear();
        self.fingers.clear();
        // What the previews moved is derived again from the document: a
        // repeat's items, layout, the network.
        let previewed = !self.reactive.gesture_preview().is_empty() || !self.reactive.live_solve_preview().is_empty();
        self.reactive.clear_previews(Tree::of(&self.docs));
        // A previewed playhead goes back to the clock's own `t`.
        if self.sync_clock() || previewed {
            self.settle(SettleMode::Live { clusters: true });
        }
        if let Some(g) = self.gesture.take() {
            self.ended = Some((g.id, status));
        }
    }

    /// Set the running gesture's previews aside, so another transaction
    /// applies and solves against the document alone.
    fn suspend_gesture(&mut self) -> Option<gesture::Suspended> {
        self.gesture.as_ref()?;
        let values = self.reactive.gesture_preview().iter().filter(|(l, _)| self.drivers.contains(l)).map(|(l, v)| (*l, v.clone())).collect();
        let suspended = gesture::Suspended { values, drivers: std::mem::take(&mut self.drivers), fingers: std::mem::take(&mut self.fingers) };
        self.reactive.clear_previews(Tree::of(&self.docs));
        Some(suspended)
    }

    /// Put suspended previews back on the document as it now is.
    fn resume_gesture(&mut self, s: gesture::Suspended) {
        self.drivers = s.drivers;
        self.fingers = s.fingers;
        // A preview of a node that went is dropped with it.
        for (leaf, v) in s.values {
            let doc = Tree::of(&self.docs);
            if doc.is_live(leaf.node) && doc.leaf(leaf.node, leaf.path).is_some() {
                self.reactive.preview(Tree::of(&self.docs), leaf, v);
            }
        }
        self.settle(SettleMode::Live { clusters: true });
    }

    /// Take back transaction `version` if it is the latest: undo it and drop
    /// it from redo, as if it had never been applied. For a gesture that
    /// made something and then thought better of it (releasing Alt during an
    /// Alt-drag removes the copies). `false` when it is not the latest.
    pub fn retract(&mut self, version: Version, ts: u64) -> bool {
        if self.history.past.last().is_none_or(|t| t.version != version) {
            return false;
        }
        match self.undo(ts) {
            Some(Ok(_)) => {
                self.history.future.pop();
                true
            }
            _ => false,
        }
    }

    /// Fold the latest transaction into the one before it, when that one is
    /// `previous`: one history entry, labelled `label`, undone in one step.
    /// An Alt-drag's duplicate and its move are one edit. The log keeps both.
    pub fn merge_with_previous(&mut self, previous: Version, label: impl Into<String>) -> bool {
        let n = self.history.past.len();
        if n < 2 || self.history.past[n - 2].version != previous {
            return false;
        }
        let b = self.history.past.pop().expect("two entries");
        let a = self.history.past.pop().expect("two entries");
        let mut ops = a.ops;
        ops.extend(a.derived_ops);
        ops.extend(b.ops);
        let mut inverse = a.inverse;
        inverse.extend(b.inverse);
        self.history.past.push(Transaction { version: b.version, label: label.into(), actor: b.actor, ts: b.ts, idempotency_key: None, ops, derived_ops: b.derived_ops, inverse, solver: b.solver });
        true
    }

    /// Set a leaf to `value` through its handle, as one transaction: a
    /// constant directly, a linearly bound leaf through its source. For
    /// one-off edits (an inspector field); a running gesture is unaffected
    /// unless the edit conflicts with it. `Ok(None)` when nothing changes.
    pub fn set_through_handle(&mut self, id: NodeId, path: LeafPath, value: Value, label: impl Into<String>, actor: Actor, ts: u64) -> Result<Option<Applied>, String> {
        let leaf = Leaf { node: id, path };
        let (target, v) = self.current(|s| handle::resolve_target(Tree::of(&s.docs), &s.reactive, leaf, value.clone()))?;
        let same = match (Tree::of(&self.docs).stored_leaf(target).and_then(|s| s.constant()), &v) {
            (Some(Value::Number(a)), Value::Number(b)) => (a - b).abs() < 1e-9,
            (c, v) => c == Some(v),
        };
        if actor == Actor::Human && self.try_values([(target, v.clone())]) {
            return Ok(None);
        }
        if same {
            return Ok(None);
        }
        let input = TransactionInput { label: label.into(), actor, ts, idempotency_key: None, ops: vec![Op::Set { id: target.node, path: target.path, slot: Slot::Const(v) }], exact: false };
        self.write(input).map(Some).map_err(|errors| errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))
    }

    /// Turn the gesture into one transaction: a `Set` for every leaf the
    /// gesture drove (not the leaves the solver moved for it: solve-on-apply
    /// reproduces those as `derived_ops`, warm-started from the previewed
    /// pose). Previews on bound leaves are dropped: a derived value has no
    /// handle without a disambiguation policy (doc 02 invariant 2). `None`
    /// when nothing was previewed or nothing differs from the document.
    pub fn commit_gesture(
        &mut self,
        label: impl Into<String>,
        actor: Actor,
        ts: u64,
    ) -> Option<Result<Applied, Vec<ApplyError>>> {
        // The gesture's own commit: taken first, so `apply` neither suspends
        // its previews nor finds it in conflict with itself.
        // What it previews on a resting page may no longer exist there: that
        // page's repeats are made from its values as they are now first, and
        // a preview of an item that went is dropped with it.
        let mut asked: Vec<NodeId> = self.reactive.gesture_preview().keys().chain(self.reactive.live_solve_preview().keys()).map(|l| l.node).collect();
        asked.extend(self.gesture.iter().flat_map(|g| g.nodes.iter().copied()));
        if self.pull_owners(asked) {
            self.settle(SettleMode::Live { clusters: true });
        }
        let gesture = self.gesture.take();
        if let Some(g) = &gesture {
            self.ended = Some((g.id, GestureStatus::Committed));
        }
        let mut ops = Vec::new();
        // Animated leaves (and with auto-keyframe on, any leaf) write keys,
        // by the visible mode (timeline.md §12.2), not their authored value,
        // unless the gesture's view records none.
        let unkeyed = gesture.as_ref().is_some_and(|g| g.unkeyed);
        // Combine live-solve and user-gesture previews (gesture wins) for driven leaves.
        let mut previewed: BTreeMap<Leaf, Value> = self.reactive.live_solve_preview().clone();
        previewed.extend(self.reactive.gesture_preview().iter().map(|(l, v)| (*l, v.clone())));
        // Where a text that is read has set any of it, it is tried and not
        // written.
        let began = gesture.as_ref().map_or_else(|| self.began(), |g| g.began.clone()).filter(|_| actor == Actor::Human);
        if began.is_some() && self.try_since(began, previewed.iter().filter(|(l, _)| self.drivers.contains(l) && Tree::of(&self.docs).is_live(l.node)).map(|(l, v)| (*l, v.clone())).collect::<Vec<_>>()) {
            self.let_go();
            return None;
        }
        // A preview of a node that went during the gesture (a copy its
        // owner's expansion removed) commits nothing: the node is not there
        // to write to, whether it is a tombstone or gone outright.
        let gone = |l: &Leaf| !Tree::of(&self.docs).is_live(l.node);
        let driven: Vec<(Leaf, Value)> = previewed
            .iter()
            .filter(|_| !unkeyed)
            .filter(|(l, _)| !gone(l))
            .filter(|(l, _)| self.drivers.contains(l) && Tree::of(&self.docs).leaf(l.node, l.path).is_some_and(|s| s.expr().is_none()))
            .map(|(l, v)| (*l, v.clone()))
            .collect();
        let (key_ops, keyed) = timeline_view::key_ops(self, &driven);
        ops.extend(key_ops);
        // Leaves of facets the node lacks but allows: the facet is
        // added, defaults with the previewed fields set, before the `Set`s.
        let mut added: BTreeMap<(NodeId, FacetKind), Facet> = BTreeMap::new();
        for (leaf, value) in &previewed {
            if !self.drivers.contains(leaf) || keyed.contains(leaf) || gone(leaf) {
                continue;
            }
            let Some(slot) = Tree::of(&self.docs).leaf(leaf.node, leaf.path) else {
                let allowed = Tree::of(&self.docs).live(leaf.node).is_some_and(|n| n.ty.spec().allows(leaf.path.facet));
                if allowed && Tree::of(&self.docs).facet(leaf.node, leaf.path.facet).is_none() {
                    let c = added.entry((leaf.node, leaf.path.facet)).or_insert_with(|| leaf.path.facet.default_facet());
                    let _ = c.set(leaf.path.field, Slot::Const(value.clone()));
                }
                continue;
            };
            if slot.expr().is_some() {
                continue;
            }
            let stored = Tree::of(&self.docs).stored_leaf(*leaf).and_then(|s| s.constant());
            let same = match (stored, value) {
                (Some(Value::Number(a)), Value::Number(b)) => (a - b).abs() < 1e-9,
                (c, v) => c == Some(v),
            };
            if !same {
                ops.push(Op::Set {
                    id: leaf.node,
                    path: leaf.path,
                    slot: Slot::Const(value.clone()),
                });
            }
        }
        let adds = added.into_iter().map(|((id, _), comp)| Op::AddFacet { id, facet: comp });
        ops = adds.chain(ops).collect();
        // Leaves of session nodes (the clock's `t`, a timeline's axis) are
        // session ops: never in history (timeline.md §4.1).
        let (session, ops): (Vec<Op>, Vec<Op>) = ops.into_iter().partition(|op| matches!(op, Op::Set { id, .. } | Op::AddFacet { id, .. } if id.is_session()));
        if !session.is_empty() {
            let _ = self.session_ops(session);
        }
        if ops.is_empty() {
            self.cancel_gesture();
            return None;
        }
        // Clear user-gesture previews before applying so dropped previews
        // (e.g. bound leaves) never skew `apply_now` or `cluster_problems_where`;
        // `live_solve_preview` + `self.fingers` remain briefly for `post_apply`
        // warm-starting and are cleared before `cluster_problems_where` runs.
        self.reactive.clear_gesture_preview(Tree::of(&self.docs));
        let result = self.write(TransactionInput {
            label: label.into(),
            actor,
            ts,
            idempotency_key: None,
            ops,
            exact: false,
        });
        self.let_go();
        Some(result)
    }

    /// The hand is off: what was seen by it goes, and what a text has the constraints come to is seen again.
    fn let_go(&mut self) {
        self.drivers.clear();
        self.fingers.clear();
        self.reactive.clear_previews(Tree::of(&self.docs));
        if self.reading.is_some() {
            self.settle(SettleMode::Live { clusters: true });
            self.show_reading();
        }
    }

    /// Drop the gesture's previews without a transaction (Esc).
    pub fn cancel_gesture(&mut self) {
        self.end_gesture(GestureStatus::Cancelled("cancelled".into()));
    }

    // ---- The session tier (plans/specs/panels-and-session.md) ----------------

    /// Apply session-tier ops: nodes, relations and leaves in the session's
    /// id range only. Not a transaction: the document's version, history and
    /// undo never see it, and it is never saved. All or nothing: an error
    /// rolls back the ops already applied.
    pub fn apply_session(&mut self, ops: Vec<Op>) -> Result<(), ApplyError> {
        self.program_event();
        self.session_ops(ops)
    }
    fn session_ops(&mut self, ops: Vec<Op>) -> Result<(), ApplyError> {
        let stamp = self.docs.authored.version();
        let mut undo: Vec<Op> = Vec::new();
        // A failure part-way puts the document back exactly, through the
        // journal (reactive-engine handoff §4.4, stage 1).
        self.docs.begin();
        for (i, op) in ops.iter().enumerate() {
            let in_session = match op {
                Op::Create { id, parent, .. } => id.is_session() && parent.is_none_or(|p| p.is_session()),
                Op::Delete { id } | Op::Reparent { id, .. } | Op::Reorder { id, .. } | Op::Set { id, .. } | Op::AddFacet { id, .. } | Op::RemoveFacet { id, .. } => id.is_session(),
                Op::Link { rel } => rel.id.is_session() && rel.from.is_session(),
                Op::Unlink { id } => id.is_session(),
                Op::Solve { .. } => false,
            };
            let result = if in_session {
                op::apply_op(&mut self.docs, i, op, stamp)
            } else {
                Err(ApplyError { op: i, kind: ErrorKind::BadId, message: "not a session-tier op".into() })
            };
            match result {
                Ok(inverse) => undo.extend(inverse),
                Err(e) => {
                    self.docs.rollback();
                    return Err(e);
                }
            }
        }
        // Session ops never need expansion: a derived id cannot sit under a
        // session-tier id (`NodeId::from_path`), so no session node derives
        // anything, and session ops touch only session nodes.
        self.docs.commit();
        // The spatial scene learns of session nodes as of any other: a
        // session composition built after the last transaction (the Latency
        // view's) is otherwise never indexed, so presses miss it.
        self.note_changes(ops.iter(), &undo, None);
        self.geometry.note_ops(ops.iter());
        self.sync_embed_topology(&ops, &undo, None);
        // Single recorded-read sync handles both structural and constant
        // session edits and marks moved session leaves for the host; the
        // owner makers then see its keys.
        self.sync_touched(true);
        self.sync_owners(&ops, &undo, None);
        self.reconcile_rest(false);
        self.session_version += 1;
        if self.sync_clock() {
            self.settle(SettleMode::Live { clusters: true });
        }
        // Each deleted node's inverse makes it again.
        for op in &undo {
            if let Op::Create { id, .. } = op {
                self.docs.authored.forget(*id);
            }
        }
        Ok(())
    }

    /// Bring every drawn repeat's and conditional's items to what its
    /// inputs say now (reactivity.md §3.2, §3.3). A repeat has an item per
    /// element of `each` (a series or a list), else `count` items, at most
    /// `max` (and 10,000); a conditional has one item while `when.is` is
    /// true. Each item's key (its place in ids) comes from `repeat.key`, or
    /// by default: a node reference, a record's `id`, text when all texts
    /// differ, else the index. Each item's value and index are published
    /// on its node. Runs whenever values may have moved: after a
    /// transaction, a publish, a preview, the clock. Where the items
    /// changed it re-expands and rebuilds the graph; a repeat inside new
    /// items settles in the next round. Returns the structural ops applied.
    fn settle_repeats(&mut self) -> engine::views::ViewDelta {
        if self.settling {
            return engine::views::ViewDelta::default();
        }
        self.settling = true;
        self.sync_repeat_makers(true);
        let ran = self.reactive.take_ran_repeats();
        self.repeat_dirty.extend(ran);
        if self.repeat_dirty.is_empty() {
            self.write_shapes();
            self.settling = false;
            return engine::views::ViewDelta::default();
        }
        SETTLE_SCANS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let own_net = self.docs.views.begin_net();
        let path = |f: &str| LeafPath::new(facet::FacetKind::Repeat, f).expect("declared leaf");
        let item = |f: &str| LeafPath::new(facet::FacetKind::Item, f).expect("declared leaf");
        let when = LeafPath::new(facet::FacetKind::When, "is").expect("declared leaf");
        // A round per level of nesting, and one more to see nothing change.
        for round in 0..=expand::DEPTH_MAX + 1 {
            let visit: Vec<NodeId> = std::mem::take(&mut self.repeat_dirty).into_iter().collect();
            if visit.is_empty() {
                break;
            }
            let (here, gone): (Vec<NodeId>, Vec<NodeId>) = visit.into_iter().partition(|r| {
                self.docs
                    .scoped
                    .root_of
                    .get(r)
                    .and_then(|root| self.repeat_makers.per_root.get(root))
                    .is_some_and(|s| s.contains(r))
            });
            // A repeat no longer drawn: what it gave goes.
            let mut changed_repeats: BTreeSet<NodeId> = BTreeSet::new();
            let mut unset: Vec<Leaf> = Vec::new();
            for r in &gone {
                self.repeat_inputs.remove(r);
                self.item_memo.remove(r);
                self.presence.remove(r);
                self.presence_moving.remove(r);
                self.repeat_problems.remove(r);
                self.place_shapes(*r, &[]);
                unset.extend(self.item_shown.remove(r).unwrap_or_default());
                if self.repeats.remove(r).is_some() {
                    changed_repeats.insert(*r);
                }
            }
            let inputs: Vec<(NodeId, [Option<Value>; 8])> = here
                .iter()
                .map(|&r| (r, repeat_inputs_of(Tree::of(&self.docs), &self.reactive, r)))
                .collect();
            // `Value`'s `==` holds NaN equal to NaN ("no series").
            let inputs: Vec<(NodeId, [Option<Value>; 8])> = inputs.into_iter().filter(|(r, v)| self.repeat_inputs.get(r) != Some(v) || !self.repeats.contains_key(r)).collect();
            if inputs.is_empty() && gone.is_empty() {
                continue;
            }
            // A repeat with no enter or exit timing settles to a function
            // of its inputs: what it gave last is reused while they hold
            // (reactive-engine handoff §4.4, stage 3b).
            let mut results: Vec<(NodeId, std::sync::Arc<ItemsOf>, Option<drawn::Edit>)> = Vec::with_capacity(inputs.len());
            for (r, [each, count, key, shown, _, _, _, omit]) in &inputs {
                let r = *r;
                if self.restless.contains(&r)
                    && let Some((_, got)) = self.item_memo.get(&r)
                {
                    results.push((r, got.clone(), None));
                    continue;
                }
                let is_repeat = Tree::of(&self.docs).facet(r, facet::FacetKind::Repeat).is_some();
                // A conditional that fails to evaluate shows nothing.
                let shown = Tree::of(&self.docs).facet(r, facet::FacetKind::When).is_none() || (shown.as_ref().and_then(|v| v.as_bool()) == Some(true) && !self.reactive.errors.contains_key(&Leaf { node: r, path: when }));
                let timing = |f: &str| {
                    let kind = if is_repeat { facet::FacetKind::Repeat } else { facet::FacetKind::When };
                    self.reactive.read(Tree::of(&self.docs), Leaf { node: r, path: LeafPath::new(kind, f).expect("declared leaf") }).and_then(|v| v.as_f64()).filter(|m| m.is_finite()).unwrap_or(0.0).max(0.0)
                };
                let (enter_ms, exit_ms) = (timing("enter_ms"), timing("exit_ms"));
                let max = if is_repeat { self.reactive.read(Tree::of(&self.docs), Leaf { node: r, path: path("max") }).and_then(|v| v.as_f64()).filter(|m| m.is_finite()).unwrap_or(1000.0).clamp(0.0, 10_000.0) as usize } else { 0 };
                let memo_key = (enter_ms == 0.0 && exit_ms == 0.0).then(|| ItemsKey { inputs: [each.clone(), count.clone(), key.clone(), omit.clone()], is_repeat, shown, max });
                if let Some(k) = &memo_key
                    && let Some((was, got)) = self.item_memo.get(&r)
                    && was == k
                {
                    results.push((r, got.clone(), None));
                    continue;
                }
                // One of a program's shapes came, went or moved: the others stand.
                if let Some(k) = &memo_key
                    && let Some((was, got)) = self.item_memo.get(&r)
                    && let Some((got, edit)) = respliced(was, got, k, r, &self.programs.places)
                {
                    let got = std::sync::Arc::new(got);
                    self.item_memo.insert(r, (memo_key.expect("has one"), got.clone()));
                    results.push((r, got, Some(edit)));
                    continue;
                }
                let mut keys: Vec<expand::ItemKey> = Vec::new();
                let mut got = ItemsOf { keys: Default::default(), drawn: Vec::new(), values: Vec::new(), problems: Vec::new() };
                if !is_repeat {
                    let wanted = if shown { vec![("on".to_owned(), Value::Bool(true))] } else { Vec::new() };
                    let all = settle_presence(&mut self.presence, &mut self.presence_moving, r, wanted, enter_ms, exit_ms);
                    for (k, (key, element)) in all.iter().enumerate() {
                        let Some(scope) = NodeId::item_scope(r, key) else { continue };
                        got.values.push((Leaf { node: scope, path: item("value") }, element.clone()));
                        got.values.push((Leaf { node: scope, path: item("index") }, Value::Number(k as f64)));
                    }
                    keys = all.into_iter().map(|(key, _)| expand::ItemKey { key: key.into(), drawn: None }).collect();
                } else {
                    let listed = each.as_ref().and_then(|v| v.len());
                    let asked = listed.unwrap_or_else(|| count.as_ref().and_then(|v| v.as_f64()).filter(|n| n.is_finite()).map_or(0, |n| n.floor().max(0.0) as usize));
                    let n = asked.min(max);
                    if asked > max {
                        got.problems.push(expand::Problem { node: r, kind: "truncated", message: format!("{asked} items asked for; repeat.max allows {max}") });
                    }
                    let mut elements: Vec<Value> = match (listed, each) {
                        (Some(_), Some(each)) => each.elements().unwrap_or_default(),
                        _ => (0..n).map(|k| Value::Number(k as f64)).collect(),
                    };
                    elements.truncate(n);
                    // The template reads the first item's.
                    if let Some(first) = elements.first().filter(|e| drawn::shape_of(e).is_none()) {
                        got.values.push((Leaf { node: r, path: path("item") }, first.clone()));
                    }
                    let named = match item_keys(&elements, listed.is_some(), key.as_ref()) {
                        Ok(named) => named,
                        Err(why) => {
                            got.problems.push(expand::Problem { node: r, kind: "keys", message: format!("{why}; items are keyed by index instead") });
                            (0..elements.len()).map(|k| k.to_string()).collect()
                        }
                    };
                    // Copies a person deleted (`repeat.omit`) are not made.
                    let omitted: HashSet<String> = omit.as_ref().and_then(|v| v.elements()).unwrap_or_default().iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
                    let wanted: Vec<(String, Value)> = if shown { named.into_iter().zip(elements).filter(|(k, _)| !omitted.contains(k)).collect() } else { Vec::new() };
                    let here = wanted.len();
                    // Those leaving come after, keeping the element and index
                    // they had.
                    let all = settle_presence(&mut self.presence, &mut self.presence_moving, r, wanted, enter_ms, exit_ms);
                    for (k, (key, element)) in all.iter().enumerate() {
                        let shape = drawn::shape_of(element);
                        keys.push(expand::ItemKey { key: key.as_str().into(), drawn: shape.as_ref().and_then(|s| Some((s.ty?, s.inert))) });
                        let Some(scope) = NodeId::item_scope(r, key) else { continue };
                        // What a code model drew it writes itself (`write_shapes`).
                        if let Some(s) = shape {
                            got.drawn.push((scope, s.of, s.n));
                            continue;
                        }
                        got.values.push((Leaf { node: scope, path: item("value") }, element.clone()));
                        let index = if k < here { k as f64 } else { self.presence.get(&r).and_then(|p| p.items.get(key)).map_or(k as f64, |e| e.index) };
                        got.values.push((Leaf { node: scope, path: item("index") }, Value::Number(index)));
                    }
                    if let Some(p) = self.presence.get_mut(&r) {
                        for (k, (key, _)) in all.iter().enumerate().take(here) {
                            if let Some(e) = p.items.get_mut(key) {
                                e.index = k as f64;
                            }
                        }
                    }
                }
                got.keys = std::sync::Arc::new(keys);
                let got = std::sync::Arc::new(got);
                match memo_key {
                    Some(k) => {
                        self.item_memo.insert(r, (k, got.clone()));
                    }
                    None => {
                        self.item_memo.remove(&r);
                    }
                }
                results.push((r, got, None));
            }
            let mut set: BTreeMap<Leaf, Value> = BTreeMap::new();
            for ((r, input), (_, got, edit)) in inputs.into_iter().zip(results) {
                self.repeat_inputs.insert(r, input);
                if got.problems.is_empty() {
                    self.repeat_problems.remove(&r);
                } else {
                    self.repeat_problems.insert(r, got.problems.clone());
                }
                let leaves: Vec<Leaf> = got.values.iter().map(|(l, _)| *l).collect();
                set.extend(got.values.iter().cloned());
                let was = self.item_shown.get(&r);
                if was != Some(&leaves) {
                    // What it no longer gives is withdrawn below, unless another gives it.
                    unset.extend(was.into_iter().flatten());
                    self.item_shown.insert(r, leaves);
                }
                let changed = edit.is_some() || self.repeats.get(&r) != Some(&got.keys);
                match edit {
                    Some(edit) => self.move_shapes(r, edit),
                    None => self.place_shapes(r, &got.drawn),
                }
                if changed {
                    changed_repeats.insert(r);
                    self.repeats.insert(r, got.keys.clone());
                }
            }
            let mut truncated: Vec<expand::Problem> = self.repeat_problems.values().flatten().cloned().collect();
            expand::sort_problems(&mut truncated);
            self.truncated = truncated;
            let structural = !changed_repeats.is_empty();
            if structural {
                for &r in &changed_repeats {
                    let n = self.repeat_changes.entry(r).or_default();
                    *n += 1;
                    if *n == REPEAT_CHANGES && !self.restless.contains(&r) {
                        let doc = Tree::of(&self.docs);
                        if self.reactive.reaches_into(graph::CellId::Native(graph::NativeKey::Repeat(r)), &|n| n != r && doc.is_ancestor(r, n)) {
                            self.restless.insert(r);
                            self.feedback.push(expand::Problem { node: r, kind: "feedback", message: "its items keep changing: what it repeats over reads their own layout".into() });
                            expand::sort_problems(&mut self.feedback);
                        }
                    }
                }
                let (vd, delta) = {
                    #[cfg(feature = "differential")]
                    let full = self.full_views;
                    #[cfg(not(feature = "differential"))]
                    let full = false;
                    if full {
                        self.owners.clear_templates();
                        self.docs.views.template_diffs.off = true;
                        let (vd, d) = self.owners.sync_all(&mut self.docs, &self.repeats);
                        (vd, d.expect("sync_all returns delta"))
                    } else {
                        self.owners.sync_items(&mut self.docs, &self.repeats, &changed_repeats)
                    }
                };
                self.store_found(delta);
                self.check_owners("settling repeats");
                if round == expand::DEPTH_MAX + 1 && !vd.is_empty() {
                    let first = *changed_repeats.iter().next().expect("structural");
                    self.expansion_problems.push(expand::Problem { node: first, kind: "depth_blocked", message: "repeats did not settle: their counts keep changing each other".into() });
                    expand::sort_problems(&mut self.expansion_problems);
                }
            }
            let clip_touched = if structural { self.sync_touched(false) } else { false };
            unset.retain(|l| !set.contains_key(l));
            if !set.is_empty() || !unset.is_empty() {
                self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::ITEMS, set, &unset);
            }
            self.write_shapes();
            // An item that has just joined starts unseen, in this same pass.
            self.publish_presence();
            if structural {
                if clip_touched {
                    self.resample();
                }
                self.publish_state();
            }
            // What the round's publishing and structure ran.
            let ran = self.reactive.take_ran_repeats();
            self.repeat_dirty.extend(ran);
        }
        self.settling = false;
        if own_net {
            let net = self.docs.views.finish_net();
            self.geometry.note_views(&net);
            self.sync_embed_topology(&[], &[], Some(&net));
            self.sync_owners(&[], &[], Some(&net));
            return net;
        }
        // An enclosing transaction (`settle_tx`) owns the open net window and
        // will collect the single net before-vs-after `ViewDelta` once all
        // settling and solver writes complete.
        engine::views::ViewDelta::default()
    }


    /// Publish where each entering or leaving item has got to.
    fn publish_presence(&mut self) {
        let leaf = |node: NodeId, f: &str| Leaf { node, path: LeafPath::new(facet::FacetKind::Item, f).expect("declared leaf") };
        let mut values = BTreeMap::new();
        for r in &self.presence_moving {
            let Some(p) = self.presence.get(r) else { continue };
            for (key, e) in &p.items {
                let Some(scope) = NodeId::item_scope(*r, key).filter(|s| Tree::of(&self.docs).is_live(*s)) else { continue };
                if e.p < 1.0 || e.leaving {
                    values.insert(leaf(scope, "presence"), Value::Number(e.p));
                    values.insert(leaf(scope, "leaving"), Value::Bool(e.leaving));
                }
            }
        }
        if values != self.reactive.published_by(ProducerId::PRESENCE) {
            self.reactive.publish(Tree::of(&self.docs), ProducerId::PRESENCE, values);
        }
    }

    /// Move the items entering and leaving to `now` (seconds, the host's
    /// clock): `presence` rises over its owner's `enter_ms` and falls over
    /// `exit_ms`, and an item that has finished leaving is removed. An
    /// owner on a paused clock holds.
    /// Returns the owners with an item still on its way.
    pub fn advance_presence(&mut self, now: f64) -> Vec<NodeId> {
        let dt = self.presence_at.map_or(0.0, |l| (now - l).clamp(0.0, 0.1)) * 1000.0;
        self.presence_at = Some(now);
        let mut gone = false;
        let mut active = Vec::new();
        let (doc, clocks, owner_index) = (Tree::of(&self.docs), &self.clocks, &self.owner_index);
        let moving: Vec<NodeId> = self.presence_moving.iter().copied().collect();
        for r in moving {
            let Some(p) = self.presence.get_mut(&r) else {
                self.presence_moving.remove(&r);
                continue;
            };
            // On a paused clock (clocks.rs) items hold where they are.
            if clocks.held(doc, owner_index, r) {
                continue;
            }
            let (enter_ms, exit_ms) = (p.enter_ms, p.exit_ms);
            let mut left = false;
            p.items.retain(|_, e| {
                if e.leaving {
                    e.p = if exit_ms > 0.0 { e.p - dt / exit_ms } else { 0.0 };
                    left |= e.p <= 0.0;
                    e.p > 0.0
                } else {
                    if e.p < 1.0 {
                        e.p = if enter_ms > 0.0 { (e.p + dt / enter_ms).min(1.0) } else { 1.0 };
                    }
                    true
                }
            });
            if p.items.values().any(|e| e.leaving || e.p < 1.0) {
                active.push(r);
            } else {
                self.presence_moving.remove(&r);
            }
            if left {
                // Its items change though its inputs do not: read it again.
                gone = true;
                self.repeat_inputs.remove(&r);
                self.repeat_dirty.insert(r);
            }
        }
        if gone {
            // The structure changes: settle again, without the ones gone.
            self.settle(SettleMode::Live { clusters: false });
        }
        self.publish_presence();
        active
    }

    /// Publish the session state cells (`let.keep = session`) that still
    /// have a node; one whose scope went is forgotten, so it starts from
    /// its initial value if the scope returns (reactivity.md §5.1).
    fn publish_state(&mut self) {
        if self.session_state.is_empty() && self.reactive.published_by(ProducerId::STATE).is_empty() {
            return;
        }
        let doc = Tree::of(&self.docs);
        self.session_state.retain(|leaf, _| doc.is_live(leaf.node));
        if self.session_state != self.reactive.published_by(ProducerId::STATE) {
            self.reactive.publish(Tree::of(&self.docs), ProducerId::STATE, self.session_state.clone());
        }
    }

    /// Publish what is selected onto every node with a `selection` facet.
    fn publish_selection(&mut self) {
        let nodes: Vec<NodeId> = Tree::of(&self.docs).nodes_with(facet::FacetKind::Selection).filter(|&n| Tree::of(&self.docs).is_live(n)).collect();
        if nodes.is_empty() && self.reactive.published_by(ProducerId::SELECTION).is_empty() {
            return;
        }
        let picked: Vec<NodeId> = self.selection().into_iter().map(|(n, _)| n).collect();
        let leaf = |f: &str| LeafPath::new(facet::FacetKind::Selection, f).expect("declared leaf");
        let mut values = BTreeMap::new();
        for n in nodes {
            values.insert(Leaf { node: n, path: leaf("node") }, Value::Ref(picked.first().copied().unwrap_or(NodeId::from_raw(0))));
            values.insert(Leaf { node: n, path: leaf("nodes") }, Value::list(picked.iter().map(|&p| Value::Ref(p)).collect::<Vec<_>>()));
            values.insert(Leaf { node: n, path: leaf("count") }, Value::Number(picked.len() as f64));
        }
        if values != self.reactive.published_by(ProducerId::SELECTION) {
            self.reactive.publish(Tree::of(&self.docs), ProducerId::SELECTION, values);
        }
    }

    /// Whether `leaf` is a session state cell: the value of a `let` whose
    /// `keep` is `session`.
    pub fn is_session_state(&self, leaf: Leaf) -> bool {
        leaf.path.facet == facet::FacetKind::Let
            && leaf.path.field == "value"
            && Tree::of(&self.docs).get::<facet::Let>(leaf.node).is_some_and(|l| l.keep.constant().and_then(|v| v.as_str()) == Some("session") && l.value.expr().is_none())
    }

    /// Set a session state cell. Not a transaction: never saved, never in
    /// undo. Refused for any other leaf.
    pub fn set_state(&mut self, leaf: Leaf, value: Value) -> Result<(), String> {
        if !self.is_session_state(leaf) {
            return Err(format!("{leaf} is not session state (a let with keep=\"session\" holding a constant)"));
        }
        self.program_event();
        // Back at its initial value, it is no longer held.
        if Tree::of(&self.docs).leaf(leaf.node, leaf.path).and_then(|s| s.constant()) == Some(&value) {
            self.session_state.remove(&leaf);
        } else {
            self.session_state.insert(leaf, value);
        }
        self.publish_state();
        self.settle(SettleMode::Live { clusters: true });
        self.show_reading();
        Ok(())
    }

    /// The live actions for `event` on `node` and the nodes above it, by
    /// the node each listens on (its parent), nearest first. Found among
    /// the `on` nodes of `node`'s own root (`nodes_of_type_in`), never a
    /// pass over the document's (`EN-18`, engine spec §4.4).
    fn listeners_above(&self, node: NodeId, event: &str) -> Vec<(NodeId, Vec<NodeId>)> {
        let doc = Tree::of(&self.docs);
        let mut chain = Vec::new();
        let mut at = Some(node);
        while let Some(n) = at {
            chain.push(n);
            at = doc.node(n).and_then(|x| x.parent);
        }
        let Some(&root) = chain.last() else { return Vec::new() };
        let ty = TypeId::lookup("on").expect("registered");
        let mut by_node: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        for on in doc.nodes_of_type_in(root, ty) {
            if !doc.is_live(on) || expand::in_repeat_template(doc, on) {
                continue;
            }
            if doc.get::<facet::On>(on).and_then(|f| f.event.constant().and_then(|v| v.as_str().map(str::to_owned))).as_deref() != Some(event) {
                continue;
            }
            if let Some(parent) = doc.node(on).and_then(|n| n.parent) {
                by_node.entry(parent).or_default().push(on);
            }
        }
        chain.into_iter().filter_map(|n| by_node.remove(&n).map(|ons| (n, ons))).collect()
    }

    /// The `on` nodes that `event` on `node` runs (reactivity.md §5.2): those
    /// of the nearest node at or above `node` that has any for this event,
    /// as a click on a button's label reaches the button. With that node.
    pub fn handlers(&self, node: NodeId, event: &str) -> Option<(NodeId, Vec<NodeId>)> {
        self.listeners_above(node, event).into_iter().next()
    }

    /// Every node at or above `node` that listens for the pointer coming
    /// or going (`enter`, `leave`): what the pointer is inside, for a host
    /// to compare from one frame to the next.
    pub fn hover_listeners(&self, node: NodeId) -> Vec<NodeId> {
        let mut out: Vec<NodeId> = self.listeners_above(node, "enter").into_iter().chain(self.listeners_above(node, "leave")).map(|(n, _)| n).collect();
        // Nearest first, as the chain from `node` up.
        let doc = Tree::of(&self.docs);
        let depth = |n: NodeId| std::iter::successors(Some(n), |&x| doc.node(x).and_then(|y| y.parent)).count();
        out.sort_by_key(|&n| std::cmp::Reverse(depth(n)));
        out.dedup();
        out
    }

    /// Whether the document declares any action at all.
    pub fn has_actions(&self) -> bool {
        Tree::of(&self.docs).nodes_with(facet::FacetKind::On).next().is_some()
    }

    /// Run what `event` on `node`, or on the nearest node above it that
    /// listens, declares (`handlers`); see `fire_at`.
    pub fn fire(&mut self, node: NodeId, event: &str, actor: Actor, ts: u64) -> Result<Option<Applied>, String> {
        match self.handlers(node, event) {
            Some((listens, _)) => self.fire_at(listens, event, actor, ts),
            None => Ok(None),
        }
    }

    /// Run what `event` declares on exactly `listens`. Every write is
    /// computed from the values before any of them applies, so the result
    /// does not depend on their order. Writes to the document are one
    /// transaction, one undo step; writes to session state leave no
    /// history. `Ok(None)` when nothing listens or nothing changes the
    /// document.
    pub fn fire_at(&mut self, listens: NodeId, event: &str, actor: Actor, ts: u64) -> Result<Option<Applied>, String> {
        let before = self.calls_waiting();
        self.call_listeners(listens, event)?;
        let Some((writes, session, label, emits)) = self.action_writes(listens, event)? else { return Ok(None) };
        let (mut ops, mut values): (Vec<Op>, _) = (Vec::new(), session.clone());
        for (leaf, value) in writes {
            // A formula that reads nothing (overrides a drag wrote,
            // `record(G1: …)`) is a value spelled as a formula: a press
            // replaces it, as it would a constant.
            let literal = Tree::of(&self.docs).leaf(leaf.node, leaf.path).and_then(|s| s.expr()).is_some_and(|e| e.deps().is_empty()) && self.reactive.signal(leaf).is_none();
            let (source, v) = if literal { (leaf, value) } else { handle::resolve_target(Tree::of(&self.docs), &self.reactive, leaf, value)? };
            values.push((source, v.clone()));
            if self.beneath_text(source).unwrap_or_else(|| self.reactive.read(Tree::of(&self.docs), source)).as_ref() != Some(&v) {
                ops.push(Op::Set { id: source.node, path: source.path, slot: Slot::Const(v) });
            }
        }
        // One press is one action: what it keeps for the session is tried with the rest, and so is what the programs it calls answer.
        if actor == Actor::Human && self.try_values(values) {
            self.calls_tried(before);
            self.emit(emits);
            return Ok(None);
        }
        // The document writes first: session state is written, and the
        // events queued, only once the transaction is accepted.
        let applied = if ops.is_empty() {
            None
        } else {
            let label = label.unwrap_or_else(|| event.to_owned());
            Some(self.write(TransactionInput { label, actor, ts, idempotency_key: None, ops, exact: false }).map_err(|errors| errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?)
        };
        for (leaf, value) in session {
            self.set_state(leaf, value)?;
        }
        self.emit(emits);
        Ok(applied)
    }

    /// A continuous event on `node`: `drag` (the pointer moved while held)
    /// or `wheel`. `payload` is what the action's formulas read on their
    /// own `on` node: `dx`, `dy` (how far the pointer moved since the last
    /// event, document px), `x`, `y` (where it is, in the listening node's
    /// own space) and `delta` (the wheel, px). The writes are **previewed**,
    /// not applied: every event of one drag reads what the one before left,
    /// and the host ends it with `commit_gesture`, one undo step. Answers
    /// the action's name when something listened.
    pub fn pointer_action(&mut self, node: NodeId, event: &str, payload: [f64; 5]) -> Result<Option<String>, String> {
        let Some((listens, actions)) = self.handlers(node, event) else { return Ok(None) };
        let mut shown = self.reactive.published_by(ProducerId::EVENTS);
        for on in actions {
            for (field, v) in ["dx", "dy", "x", "y", "delta"].into_iter().zip(payload) {
                shown.insert(Leaf { node: on, path: LeafPath::new(facet::FacetKind::On, field).expect("declared leaf") }, Value::Number(v));
            }
        }
        let doc = Tree::of(&self.docs);
        shown.retain(|l, _| doc.is_live(l.node));
        self.reactive.publish(Tree::of(&self.docs), ProducerId::EVENTS, shown);
        let Some((writes, session, label, emits)) = self.current(|s| s.action_writes(listens, event))? else { return Ok(None) };
        let began = self.gesture.as_ref().map_or_else(|| self.began(), |g| g.began.clone());
        let targets = writes.iter().filter_map(|(l, v)| Some(handle::resolve_target(Tree::of(&self.docs), &self.reactive, *l, v.clone()).ok()?.0));
        // It is tried with all it changes when the drag ends, or none of it.
        let tried = began.is_some_and(|b| self.is_said(&b, targets.chain(session.iter().map(|s| s.0))));
        for (leaf, value) in writes {
            self.preview_target(leaf.node, leaf.path, value)?;
        }
        for (leaf, value) in session {
            if tried { self.preview_target(leaf.node, leaf.path, value)? } else { self.set_state(leaf, value)? }
        }
        self.emit(emits);
        Ok(Some(label.unwrap_or_else(|| event.to_owned())))
    }

    fn emit(&mut self, emits: Vec<(NodeId, String)>) {
        const EMITTED_KEPT: usize = 256;
        self.emitted.extend(emits);
        let over = self.emitted.len().saturating_sub(EMITTED_KEPT);
        self.emitted.drain(..over);
    }

    /// The code-model actions the `on` nodes listening on `listens` for
    /// `event` name (`model`, `action`, `args`), called (bitter-lesson `BL-5`).
    fn call_listeners(&mut self, listens: NodeId, event: &str) -> Result<(), String> {
        let Some((_, ons)) = self.handlers(listens, event) else { return Ok(()) };
        let doc = Tree::of(&self.docs);
        let on = |n: NodeId, f: &str| self.reactive.read(doc, Leaf { node: n, path: LeafPath::new(facet::FacetKind::On, f).expect("declared leaf") });
        let calls: Vec<(NodeId, String, serde_json::Value)> = ons
            .into_iter()
            .filter_map(|n| {
                let name = on(n, "action").and_then(|v| v.as_str().map(str::to_owned)).filter(|a| !a.is_empty())?;
                let Some(Value::Ref(model)) = on(n, "model") else { return None };
                Some((model, name, on(n, "args").map_or(serde_json::Value::Null, |v| query::to_plain(&v))))
            })
            .collect();
        for (model, name, args) in calls {
            self.call_action(model, &name, args)?;
        }
        Ok(())
    }

    /// What an action set (`{input: value}`), written to the leaves those
    /// inputs read (a param, a slider's level, overrides), through their
    /// handles, as one transaction: one undo step (bitter-lesson `BL-5`).
    pub fn apply_action_writes(&mut self, model: NodeId, writes: &serde_json::Value, label: &str, actor: Actor, ts: u64) -> Result<Option<Applied>, String> {
        self.write_action(model, writes, label, actor, ts, self.began())
    }

    /// `apply_action_writes`, of an action that was called at `began`.
    pub(crate) fn write_action(&mut self, model: NodeId, writes: &serde_json::Value, label: &str, actor: Actor, ts: u64, began: Option<reading::Began>) -> Result<Option<Applied>, String> {
        let Some(fields) = writes.as_object().filter(|f| !f.is_empty()) else { return Ok(None) };
        let doc = Tree::of(&self.docs);
        let mut values = Vec::new();
        let began = began.filter(|_| actor == Actor::Human);
        let mut ops = Vec::new();
        for (name, v) in fields {
            let source = handle::input_source(doc, &self.reactive, model, name)
                .ok_or_else(|| format!("{label}: set {name}, which is not an input read from a param, slider or overrides"))?;
            let (leaf, value) = handle::resolve_target(doc, &self.reactive, source, query::from_plain(v))?;
            values.push((leaf, value.clone()));
            if self.beneath_text(leaf).unwrap_or_else(|| self.reactive.read(doc, leaf)).as_ref() != Some(&value) {
                ops.push(Op::Set { id: leaf.node, path: leaf.path, slot: Slot::Const(value) });
            }
        }
        if began.is_some() && self.try_since(began, values) || ops.is_empty() {
            return Ok(None);
        }
        self.write(TransactionInput { label: label.to_owned(), actor, ts, idempotency_key: None, ops, exact: false }).map(Some).map_err(|errors| errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))
    }

    /// Where `node` or something above it listens for `event`.
    pub fn listens_for(&self, node: NodeId, event: &str) -> Option<NodeId> {
        if !self.has_actions() {
            return None;
        }
        self.handlers(node, event).map(|(listens, _)| listens)
    }

    /// What the actions listening on `listens` for `event` would write
    /// now: the document leaves and their values, the session cells, the
    /// first action's name, and the events they emit. Every value is read
    /// before any is written; the caller queues the events only once the
    /// writes have applied.
    #[allow(clippy::type_complexity)]
    fn action_writes(&mut self, listens: NodeId, event: &str) -> Result<Option<(Vec<(Leaf, Value)>, Vec<(Leaf, Value)>, Option<String>, Vec<(NodeId, String)>)>, String> {
        // `listens`'s own actions: the nearest listeners from it up are its
        // when it has any.
        let Some(actions) = self.listeners_above(listens, event).into_iter().next().filter(|(n, _)| *n == listens).map(|(_, ons)| ons) else { return Ok(None) };
        let leaf_of = |f: &str| LeafPath::new(facet::FacetKind::Write, f).expect("declared leaf");
        let mut writes: Vec<(Leaf, Value)> = Vec::new();
        let mut session: Vec<(Leaf, Value)> = Vec::new();
        let mut label = None;
        let mut emits = Vec::new();
        for on in actions {
            if let Some(name) = Tree::of(&self.docs).get::<facet::On>(on).and_then(|f| f.emit.constant()).and_then(|v| v.as_str()).filter(|n| !n.is_empty()) {
                emits.push((listens, name.to_owned()));
            }
            if label.is_none() {
                label = Tree::of(&self.docs).get::<facet::Name>(on).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).filter(|n| !n.is_empty()).map(str::to_owned);
            }
            let writers: Vec<NodeId> = std::iter::once(on).chain(Tree::of(&self.docs).children(on).iter().copied()).filter(|&w| Tree::of(&self.docs).is_live(w) && Tree::of(&self.docs).facet(w, facet::FacetKind::Write).is_some()).collect();
            for w in writers {
                let read = |f: &str| self.reactive.read(Tree::of(&self.docs), Leaf { node: w, path: leaf_of(f) });
                let Some(target) = read("target").and_then(|v| v.as_ref()).filter(|n| n.raw() != 0) else { continue };
                let prop = read("prop").and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                let path: LeafPath = prop.parse().map_err(|e| format!("{w}: write.prop {prop:?}: {e}"))?;
                let leaf = Leaf { node: target, path };
                let now = self.reactive.read(Tree::of(&self.docs), leaf);
                let value = match read("verb").as_ref().and_then(|v| v.as_str()) {
                    Some("toggle") => match now {
                        Some(Value::Bool(b)) => Value::Bool(!b),
                        other => return Err(format!("{w}: toggle needs a yes/no value at {leaf}, found {}", other.map_or("nothing".to_owned(), |v| v.kind().name().to_owned()))),
                    },
                    Some("step") => {
                        let by = read("by").and_then(|v| v.as_quantity()).ok_or_else(|| format!("{w}: write.by is not a number"))?;
                        match now.as_ref().and_then(|v| v.as_quantity()) {
                            Some((x, dim)) if dim == by.1 || by.1.is_none() => Value::quantity(x + by.0, dim),
                            _ => return Err(format!("{w}: step needs a number at {leaf}, in the unit of write.by")),
                        }
                    }
                    _ => {
                        if let Some(why) = self.reactive.errors.get(&Leaf { node: w, path: leaf_of("to") }) {
                            return Err(format!("{w}: write.to failed: {why}"));
                        }
                        read("to").ok_or_else(|| format!("{w}: write.to has no value"))?
                    }
                };
                if self.is_session_state(leaf) {
                    session.push((leaf, value));
                } else {
                    writes.push((leaf, value));
                }
            }
        }
        Ok(Some((writes, session, label, emits)))
    }

    /// Events actions asked the host to hear (`on.emit`), with the node
    /// each fired on, since the last take.
    pub fn take_emitted(&mut self) -> Vec<(NodeId, String)> {
        std::mem::take(&mut self.emitted)
    }

    /// Structure derived since the last take, outside any transaction
    /// (`settle_repeats`): the host materialises it as it does a
    /// transaction's ops.
    /// `problems`, by the node that shows each: the node itself, or for a
    /// derived node the authored one it is derived for (an instance, a
    /// repeat), named in the note. At most three notes a node.
    pub fn problem_notes(&self) -> BTreeMap<NodeId, Vec<String>> {
        self.problem_notes_where(|_| true)
    }

    /// `problem_notes` of the nodes `keep` keeps (by the node a note shows
    /// on): only theirs are written (`EN-9`: a scoped view).
    fn problem_notes_where(&self, keep: impl Fn(NodeId) -> bool) -> BTreeMap<NodeId, Vec<String>> {
        self.format_notes(self.problems_where(|n| keep(n.expanded_root().unwrap_or(n))))
    }

    /// Notes for the rows actually open in Layers, including open embeds.
    pub fn problem_notes_for(&self, rows: impl IntoIterator<Item = NodeId>) -> BTreeMap<NodeId, Vec<String>> {
        self.format_notes(self.row_problems(rows))
    }

    fn format_notes(&self, problems: Vec<expand::Problem>) -> BTreeMap<NodeId, Vec<String>> {
        let mut out: BTreeMap<NodeId, Vec<String>> = BTreeMap::new();
        let mut more: BTreeMap<NodeId, usize> = BTreeMap::new();
        for p in problems {
            let shown = p.node.expanded_root().unwrap_or(p.node);
            // A repeat's template is evaluated for item 0 only so that it
            // has values; what fails there fails in the items too.
            if p.kind == "binding" && (expand::in_repeat_template(Tree::of(&self.docs), p.node) || !Tree::of(&self.docs).is_live(p.node)) {
                continue;
            }
            let note = if shown == p.node { p.message } else { format!("{}: {}", p.node, p.message) };
            let notes = out.entry(shown).or_default();
            if notes.len() < 3 {
                notes.push(note);
            } else {
                *more.entry(shown).or_default() += 1;
            }
        }
        for (node, n) in more {
            out.entry(node).or_default().push(format!("and {n} more"));
        }
        out
    }

    /// Everything wrong that a node can show (reactivity.md §4.3): what
    /// expansion could not derive or derived past a limit, repeats cut at
    /// their `max`, and bindings that failed.
    /// The context a picture reads (reactivity.md §6): each `@name` read
    /// under `figure` that is not a colour token, with the node providing
    /// it, or `None` where the picture's own default serves. For the
    /// inspector: what placement gives this instance.
    pub fn context_reads(&self, figure: NodeId) -> Vec<(String, Option<NodeId>, Option<Value>)> {
        let mut out: BTreeMap<String, (Option<NodeId>, Option<Value>)> = BTreeMap::new();
        let doc = self.tree();
        let mut nodes = doc.descendants(figure);
        nodes.push(figure);
        // Keep the old leaf order when two copies provide the same name.
        nodes.sort();
        for ctx in nodes.into_iter().flat_map(|id| self.reactive.contexts_on(id)) {
            for (name, provider) in ctx {
                if palette::is_token(Tree::of(&self.docs), name) && provider.path.facet == facet::FacetKind::Token {
                    continue;
                }
                let own = Tree::of(&self.docs).is_ancestor(figure, provider.node);
                out.entry(name.clone()).or_insert_with(|| ((!own).then_some(provider.node), self.reactive.read(Tree::of(&self.docs), *provider)));
            }
        }
        out.into_iter().map(|(n, (p, v))| (n, p, v)).collect()
    }

    pub fn problems(&self) -> Vec<expand::Problem> {
        self.problems_where(|_| true)
    }

    /// `problems` of the nodes `keep` keeps: only theirs are written.
    fn problems_where(&self, keep: impl Fn(NodeId) -> bool) -> Vec<expand::Problem> {
        let kept = |p: &&expand::Problem| keep(p.node);
        let mut out: Vec<expand::Problem> = self.expansion_problems.iter().filter(kept).cloned().collect();
        out.extend(self.embed_topology.virtual_problems().iter().filter(kept).cloned());
        out.extend(self.truncated.iter().filter(kept).cloned());
        out.extend(self.feedback.iter().filter(kept).cloned());
        // A library definition is a blueprint, evaluated with its defaults
        // and never run (`clocks::root_runtime`): what fails there fails in
        // its instances, which are reported, or nowhere anyone sees.
        let doc = Tree::of(&self.docs);
        let library = TypeId::lookup("library").expect("registered");
        let blueprint = |n: NodeId| doc.root_of(n).and_then(|r| doc.live(r)).is_some_and(|r| r.ty == library);
        out.extend(self.reactive.errors.iter().filter(|(leaf, _)| keep(leaf.node) && !blueprint(leaf.node)).map(|(leaf, message)| expand::Problem { node: leaf.node, kind: "binding", message: format!("{}: {message}", leaf.path) }));
        out.extend(self.machines_unsettled.iter().filter(kept).cloned());
        out.extend(self.cluster_problems_where(&keep));
        let pages: BTreeSet<_> = doc.nodes_with(facet::FacetKind::Light).filter_map(|id| composition::composition_of(doc, id)).collect();
        self.light_problems(&mut out, pages, keep);
        out
    }

    fn light_problems(&self, out: &mut Vec<expand::Problem>, pages: BTreeSet<NodeId>, keep: impl Fn(NodeId) -> bool) {
        let doc = self.tree();
        for page in pages {
            composition::lights(self, page, |node, reason| if keep(node) {
                let name = doc.get::<facet::Name>(node).and_then(|n| n.text.constant()).and_then(Value::as_str).unwrap_or("light");
                out.push(expand::Problem { node, kind: "light", message: format!("{name} {node} {reason}") });
            });
        }
    }

    /// Seek directly to the failures displayed on each row, including
    /// those in nested copies. Lights share a limit within their own page.
    fn row_problems(&self, rows: impl IntoIterator<Item = NodeId>) -> Vec<expand::Problem> {
        use expand::{Problem, row};
        fn at<T>(sorted: &[T], id: NodeId, key: impl Fn(&T) -> NodeId) -> impl Iterator<Item = &T> {
            sorted[sorted.partition_point(|p| row(key(p)) < id)..].iter().take_while(move |p| row(key(p)) == id)
        }

        let ids: BTreeSet<_> = rows.into_iter().collect();
        let keep = |n| ids.contains(&row(n));
        let mut out = vec![];
        for list in [&self.expansion_problems[..], self.embed_topology.virtual_problems(), &self.truncated, &self.feedback] {
            if !list.is_empty() {
                for &id in &ids {
                    out.extend(at(list, id, |p| p.node).cloned());
                }
            }
        }
        let doc = self.tree();
        let mut pages = BTreeSet::new();
        let mut clusters = BTreeSet::new();
        for &id in &ids {
            let root = doc.root_of(id);
            if !root.and_then(|r| doc.live(r)).is_some_and(|r| r.ty.name() == "library") {
                for (l, error) in self.reactive.errors.on_row(id) {
                    out.push(Problem { node: l.node, kind: "binding", message: format!("{}: {error}", l.path) });
                }
            }
            pages.extend(root.filter(|&r| doc.ty_of(r).is_some_and(|t| t.name() == "composition")));
            clusters.extend(self.clusters.by_row.get(&id).into_iter().flatten().copied());
        }
        out.extend(self.machines_unsettled.iter().filter(|p| keep(p.node)).cloned());
        for &id in &ids {
            for &(node, ref message) in at(&self.clusters.problems, id, |p| p.0) {
                out.push(Problem { node, kind: "constraint", message: message.clone() });
            }
        }
        for i in clusters {
            let c = &self.clusters.list[i];
            if let Some(v) = self.violations(c.key()) {
                Self::add_violations(&mut out, c, v, keep);
            }
        }
        self.light_problems(&mut out, pages, keep);
        out
    }

    /// Changes whenever `problems` may have: a binding error appeared,
    /// changed or cleared (`graph::Errors::revision`), a transaction applied,
    /// or one of the other kinds' lists changed length. O(1), so a host can
    /// compare it every frame and read the problems only when it moves.
    pub fn problems_revision(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (
            self.reactive.errors.revision(),
            self.authored().version().0,
            self.expansion_problems.len(),
            self.truncated.len(),
            self.feedback.len(),
            self.machines_unsettled.is_some(),
            self.clusters.problems.len(),
        )
            .hash(&mut h);
        h.finish()
    }

    /// The problems grouped by what caused them, most consequential first: a
    /// binding that failed on its own, with every leaf failing because it
    /// reads that one ("depends on #a.args.xs, which failed: …") folded in as
    /// its readers, and each problem of another kind on its own. What a
    /// problems list shows, and computed only when asked (`problems_revision`
    /// says when to ask again). Skips what `problem_notes` skips.
    pub fn problem_causes(&self) -> Vec<ProblemCause> {
        self.group_causes(self.problems())
    }

    /// Inspector groups failures within the selection and its pictured entity.
    pub fn problem_causes_for(&self, rows: impl IntoIterator<Item = NodeId>) -> Vec<ProblemCause> {
        self.group_causes(self.row_problems(rows))
    }

    fn group_causes(&self, problems: Vec<expand::Problem>) -> Vec<ProblemCause> {
        let doc = Tree::of(&self.docs);
        let shown_on = |n: NodeId| n.expanded_root().unwrap_or(n);
        let mut causes: Vec<ProblemCause> = Vec::new();
        let mut by_root: BTreeMap<String, usize> = BTreeMap::new();
        let mut dependents: Vec<(String, NodeId, String)> = Vec::new();
        for p in problems {
            if p.kind == "binding" && (expand::in_repeat_template(doc, p.node) || !doc.is_live(p.node)) {
                continue;
            }
            if p.kind != "binding" {
                causes.push(ProblemCause { kind: p.kind, node: p.node, shown: shown_on(p.node), leaf: None, message: p.message, readers: Vec::new() });
                continue;
            }
            // `path: message`, the message naming its root input first when
            // the failure came from upstream (graph.rs).
            let (path, message) = p.message.split_once(": ").map_or((String::new(), p.message.clone()), |(a, b)| (a.to_owned(), b.to_owned()));
            match message.strip_prefix("depends on ") {
                Some(rest) => {
                    let root = rest.split([',', ' ']).next().unwrap_or(rest).to_owned();
                    dependents.push((root, p.node, message));
                }
                None => {
                    let key = format!("{}.{path}", p.node);
                    by_root.insert(key, causes.len());
                    causes.push(ProblemCause { kind: "binding", node: p.node, shown: shown_on(p.node), leaf: Some(path), message, readers: Vec::new() });
                }
            }
        }
        for (root, node, message) in dependents {
            match by_root.get(&root) {
                Some(&i) => {
                    let c = &mut causes[i];
                    if node != c.node && !c.readers.contains(&node) {
                        c.readers.push(node);
                    }
                }
                // The root is not listed (a blueprint's, or a template's):
                // the first reader stands for it.
                None => {
                    let why = message.split_once("which failed: ").map_or(message.as_str(), |(_, w)| w).to_owned();
                    by_root.insert(root.clone(), causes.len());
                    causes.push(ProblemCause { kind: "binding", node, shown: shown_on(node), leaf: Some(root), message: why, readers: Vec::new() });
                }
            }
        }
        causes.sort_by(|a, b| b.readers.len().cmp(&a.readers.len()).then(a.node.cmp(&b.node)));
        causes
    }

    /// The nodes `cluster_problems_where` names, without writing its
    /// messages: what a transaction compares against (`EN-9`).
    fn cluster_problem_nodes(&self) -> BTreeSet<NodeId> {
        let mut out: BTreeSet<NodeId> = self.clusters.problems.iter().map(|(id, _)| *id).collect();
        for (_, _, v) in self.violated_clusters() {
            out.extend(v.0.iter().map(|(id, _)| *id));
        }
        out
    }

    /// The constraints' problems (DS-7) of the nodes `keep` keeps, only
    /// theirs written: what grouping could not use or solve (a malformed
    /// constraint, a duplicate, a cycle through bindings), and each
    /// constraint that doesn't hold at its cluster's pose, as the cluster's
    /// watching native last read it. Read from the document and the pose,
    /// never remembered from a solve.
    fn cluster_problems_where(&self, keep: impl Fn(NodeId) -> bool) -> Vec<expand::Problem> {
        let mut out: Vec<expand::Problem> = self.clusters.problems.iter().filter(|(id, _)| keep(*id)).map(|(id, message)| expand::Problem { node: *id, kind: "constraint", message: message.clone() }).collect();
        for (_, c, v) in self.violated_clusters() {
            Self::add_violations(&mut out, c, v, &keep);
        }
        out
    }

    fn add_violations(out: &mut Vec<expand::Problem>, c: &solve::Cluster, v: &solve::Violated, keep: impl Fn(NodeId) -> bool) {
        out.extend(v.0.iter().filter(|(id, _)| keep(*id)).map(|(id, r)| expand::Problem { node: *id, kind: "constraint", message: format!("constraint {id} of cluster {} doesn't hold here (residual {r:.3e}): its cluster could not be solved", c.id) }));
    }

    fn violations(&self, key: NodeId) -> Option<&solve::Violated> {
        if self.clusters.failed.contains(&key) { return None; }
        self.reactive.native_extra(graph::NativeKey::Cluster(key))?.downcast_ref()
    }

    /// The clusters whose watcher found a constraint that does not hold, in
    /// solve order: only those, not every cluster (`EN-9`).
    fn violated_clusters(&self) -> Vec<(usize, &solve::Cluster, &solve::Violated)> {
        let mut violated: Vec<(usize, &solve::Cluster, &solve::Violated)> = self
            .reactive
            .violated()
            .filter_map(|k| {
                let graph::NativeKey::Cluster(key) = k else { return None };
                let &at = self.clusters.at.get(&key)?;
                Some((at, &self.clusters.list[at], self.violations(key)?))
            })
            .collect();
        violated.sort_by_key(|(at, ..)| *at);
        violated
    }

    /// Recompute what the store derives after every change: structure, the
    /// across/through network's solution, and what the graph's natives
    /// derive from them (layout, `layout.rs`).
    pub fn resolve_physics(&mut self) {
        // Structure first: what follows places and styles the new items.
        self.publish_selection();
        // Layout natives run in the graph's passes, in height order, with
        // what they read (handoff §4.10, RE-5.6), so a repeat's natives see a
        // laid-out width its count reads in the same pass. A round settles
        // the structure that made, until it rests. A count that reads its
        // own items' layout never rests: it is a problem on the repeat
        // (decision D6, `REPEAT_CHANGES`).
        self.repeat_changes.clear();
        for round in 0..=LAYOUT_ROUNDS {
            let derived = self.settle_repeats();
            if round > 0 && derived.is_empty() {
                break;
            }
            self.note_changes(std::iter::empty(), &[], Some(&derived));
            self.publish_state();
            self.resolve_theme();
            self.sync_contexts(true);
            self.sync_layout_makers(true);
            self.sync_constraint_makers(true);
            self.sync_network_makers(true);
            self.sync_derived_makers(true);
            self.reactive.flush(Tree::of(&self.docs));
        }
        self.repeat_changes.clear();
        self.sync_clusters();
    }

    /// How many times the keyed `context` library maker has run (for locality
    /// tests in EN-2b).
    #[doc(hidden)]
    pub fn context_maker_runs(&self) -> u64 {
        self.context_maker.runs
    }

    /// How many times top-level `root`'s constraint partition maker has run
    /// (for locality tests in EN-2b).
    #[doc(hidden)]
    pub fn constraint_maker_runs(&self, root: NodeId) -> u64 {
        self.constraint_makers.runs_of.get(&root).copied().unwrap_or(0)
    }

    /// How many times top-level `root`'s across/through network maker has run
    /// (for locality tests in EN-2c).
    #[doc(hidden)]
    pub fn network_maker_runs(&self, root: NodeId) -> u64 {
        self.network_makers.runs_of.get(&root).copied().unwrap_or(0)
    }

    /// How many times top-level `root`'s derived-binding maker (connections &
    /// anchors) has run (for locality tests in EN-2c).
    #[doc(hidden)]
    pub fn derived_maker_runs(&self, root: NodeId) -> u64 {
        self.derived_makers.runs_of.get(&root).copied().unwrap_or(0)
    }

    /// Stage 2 keyed contexts library maker (engine.md §3.6, EN-2b): merges
    /// document `context` nodes over the built-in library only when `Roots`,
    /// `In(root, context)`, or a live `context`'s `ContextDef` facet changed.
    fn sync_contexts(&mut self, run: bool) {
        if !self.context_maker.init {
            self.context_maker.init = true;
            self.context_maker.dirty = true;
        }
        if !self.context_maker.dirty {
            return;
        }
        self.context_maker.dirty = false;
        self.context_maker.runs += 1;
        let ty = TypeId::lookup("context").expect("registered");
        let rec = structure::Recorder::default();
        let mut markups: Vec<(NodeId, String)> = {
            let doc = Tree::of(&self.docs).recording(&rec);
            let mut out = Vec::new();
            for &root in doc.roots() {
                for n in doc.nodes_of_type_in(root, ty) {
                    if let Some(m) = doc.get::<facet::ContextDef>(n).and_then(|c| c.markup.constant()).and_then(|v| v.as_str()) {
                        out.push((n, m.to_owned()));
                    }
                }
            }
            out
        };
        markups.sort_by_key(|(id, _)| *id);
        self.context_maker.keys = rec.into_inner().into_iter().collect();
        if markups.is_empty() {
            if self.contexts.take().is_some() {
                self.glide_specs();
                self.reactive.set_input_run(Tree::of(&self.docs), graph::InputKey::Contexts, None, run);
            }
        } else if self.contexts.as_ref().is_none_or(|(m, _)| *m != markups) {
            let lib = contexts::Library::with_document(&markups);
            self.contexts = Some((markups, lib.clone()));
            self.reactive.set_input_run(Tree::of(&self.docs), graph::InputKey::Contexts, Some(std::sync::Arc::new(lib)), run);
            self.glide_specs();
        }
    }

    /// Reconcile per-root structural constraint candidate makers (Stage 2,
    /// engine.md §3.6, EN-2b). Only dirty top-level roots re-run
    /// `solve::root_candidates`; when any root's candidates change, candidate
    /// components are repartitioned into `NativeKey::Component(_)` natives.
    fn sync_constraint_makers(&mut self, run: bool) {
        if !self.constraint_makers.init {
            self.constraint_makers.init = true;
            self.constraint_makers.roots_dirty = true;
        }
        if !self.constraint_makers.roots_dirty && self.constraint_makers.dirty.is_empty() {
            return;
        }
        let mut changed = false;
        if self.constraint_makers.roots_dirty {
            self.constraint_makers.roots_dirty = false;
            let current: BTreeSet<NodeId> = Tree::of(&self.docs).roots().iter().copied().collect();
            let removed: Vec<NodeId> = self.constraint_makers.per_root.keys().copied().filter(|r| !current.contains(r)).collect();
            for r in removed {
                self.constraint_makers.unindex(r);
                self.constraint_makers.dirty.remove(&r);
                if let Some(old) = self.constraint_makers.per_root.remove(&r)
                    && (!old.explicit.is_empty() || !old.mates.is_empty())
                {
                    changed = true;
                }
            }
            for &r in &current {
                if !self.constraint_makers.per_root.contains_key(&r) {
                    self.constraint_makers.dirty.insert(r);
                }
            }
        }
        let dirty = std::mem::take(&mut self.constraint_makers.dirty);
        for root in dirty {
            if !Tree::of(&self.docs).is_live(root) || Tree::of(&self.docs).live(root).and_then(|n| n.parent).is_some() {
                self.constraint_makers.unindex(root);
                if let Some(old) = self.constraint_makers.per_root.remove(&root)
                    && (!old.explicit.is_empty() || !old.mates.is_empty())
                {
                    changed = true;
                }
                continue;
            }
            *self.constraint_makers.runs_of.entry(root).or_insert(0) += 1;
            let rec = structure::Recorder::default();
            let cand = {
                let cx = MakerCx::new(Tree::of(&self.docs), &rec, self.contexts());
                solve::root_candidates(&cx, root)
            };
            self.constraint_makers.set_keys(root, rec.into_inner());
            if self.constraint_makers.per_root.get(&root) != Some(&cand) {
                changed = true;
                self.constraint_makers.per_root.insert(root, cand);
            }
        }
        if !changed {
            return;
        }
        let want = solve::partition_candidates(self.constraint_makers.per_root.values());
        let mut batch: Vec<(graph::NativeKey, Option<(std::sync::Arc<dyn graph::Native>, bool)>)> = self
            .reactive
            .native_keys()
            .filter(|k| match k {
                graph::NativeKey::Component(id) => !want.contains_key(id),
                _ => false,
            })
            .map(|k| (k, None))
            .collect();
        for (id, comp) in want {
            let k = graph::NativeKey::Component(id);
            if self.reactive.native(k).and_then(|x| x.as_any().downcast_ref::<solve::ComponentNative>()) != Some(&comp) {
                batch.push((k, Some((std::sync::Arc::new(comp), true))));
            }
        }
        if !batch.is_empty() {
            self.reactive.set_natives(Tree::of(&self.docs), batch, run);
        }
    }

    /// A resolver over this document's contexts that sees nodes'
    /// interaction states.
    pub fn resolver(&self) -> contexts::Resolver<'_> {
        contexts::Resolver { doc: Tree::of(&self.docs), lib: self.contexts(), states: Some(&self.interaction), editing: self.machines.pinned.as_ref().map(|p| p.def) }
    }

    /// The nodes that are hovered, selected, pressed or dragged now, as the
    /// host sees them. Returns whether anything changed.
    pub fn set_interaction(&mut self, states: BTreeMap<NodeId, Vec<&'static str>>) -> bool {
        if self.interaction == states {
            return false;
        }
        self.interaction = states;
        true
    }

    pub fn interaction(&self) -> &BTreeMap<NodeId, Vec<&'static str>> {
        &self.interaction
    }

    pub fn motion_enabled(&self) -> bool {
        self.motion.enabled
    }

    /// Turn declared transitions on (a host with a clock) or off.
    pub fn set_motion(&mut self, enabled: bool) {
        self.motion.enabled = enabled;
        if !enabled {
            self.clear_presentation();
        }
        if !enabled {
            self.reactive.glide_off();
        } else if self.reactive.glide.is_none() {
            self.reactive.glide = Some(graph::Glide::new(self.motion.clock, self.layout_preview.as_ref().and_then(|p| p.floating).map(|(n, _)| n)));
            self.glide_specs();
        }
    }

    /// What each laid-out node may glide by, as its placement's context
    /// declares: kept with the glides while they run (handoff §4.10).
    /// `glide_specs` for the nodes of the layout roots `rebuilt` only:
    /// their old entries go, their nodes' are found again.
    fn glide_specs_of(&mut self, rebuilt: &[NodeId]) {
        if self.reactive.glide.is_none() || rebuilt.is_empty() {
            return;
        }
        let mut gone: Vec<NodeId> = Vec::new();
        for &r in rebuilt {
            gone.extend(self.glide_nodes.remove(&r).unwrap_or_default());
        }
        let doc = Tree::of(&self.docs);
        let x: LeafPath = "transform2d.x".parse().expect("declared leaf");
        let resolver = contexts::Resolver::new(doc, self.contexts());
        let mut add = BTreeMap::new();
        let mut placed: Vec<(NodeId, Vec<NodeId>)> = Vec::new();
        for &r in rebuilt {
            let Some(n) = self.reactive.native(graph::NativeKey::Layout(r)) else { continue };
            let nodes: Vec<NodeId> = n.outputs().iter().filter(|l| l.path == x).map(|l| l.node).collect();
            for &node in &nodes {
                let chain = contexts::chain_of(doc, node);
                if chain.is_empty() {
                    continue;
                }
                let declared = resolver.get(&chain, chain.len() - 1, contexts::Field::PLACEMENT);
                if let Some(m) = contexts::motion(&declared).filter(|m| matches!(m.when, "any" | "layout") && m.ms > 0.0) {
                    add.insert(node, (m.ms, m.ease));
                }
            }
            placed.push((r, nodes));
        }
        self.glide_nodes.extend(placed);
        if let Some(g) = self.reactive.glide.as_mut() {
            for n in gone {
                g.specs.remove(&n);
            }
            g.specs.extend(add);
        }
    }

    /// Every layout root's glide specs, found afresh (motion turned on),
    /// with the nodes each root glides recorded, so a root rebuilt later
    /// drops its own (council review of DS-3b).
    fn glide_specs(&mut self) {
        let Some(g) = self.reactive.glide.as_mut() else { return };
        g.specs.clear();
        self.glide_nodes.clear();
        let roots: Vec<NodeId> = self.reactive.native_keys().filter_map(|k| match k {
            graph::NativeKey::Layout(r) => Some(r),
            _ => None,
        }).collect();
        self.glide_specs_of(&roots);
    }

    /// Advance components' state machines to `now` (seconds, the host's
    /// clock; plans/specs/machines.md): start a transition where an
    /// instance's state argument changed, move the ones running, and publish
    /// channel values. Returns what is running, so the host renders it.
    /// Pin a state on its main for editing, or unpin (`None`): session
    /// only, never saved or undone. A pinned machine's channels show the
    /// state's pose on the main, and number edits record into it.
    pub fn pin_state(&mut self, pin: Option<machine::Pinned>) {
        self.machines.pinned = pin;
        self.advance_machines(self.motion.clock);
    }

    pub fn pinned_state(&self) -> Option<&machine::Pinned> {
        self.machines.pinned.as_ref()
    }

    /// How many edits under a pinned state changed every state instead
    /// (machine.rs `shared_edit`): session only.
    pub fn shared_edits(&self) -> u64 {
        self.machines.shared
    }

    /// The parts open inside a transition in the state editor (machines.md
    /// §6): their properties have rows of their own.
    pub fn inside_open(&self) -> &std::collections::BTreeSet<NodeId> {
        &self.machines.open
    }

    pub fn set_inside_open(&mut self, part: NodeId, open: bool) {
        if open {
            self.machines.open.insert(part);
        } else {
            self.machines.open.remove(&part);
        }
    }

    /// What the machines were running at the last advance: each instance
    /// mid-transition, which transition, how far, between which states.
    pub fn running_machines(&self) -> &[machine::Running] {
        &self.machines.running
    }

    pub fn advance_machines(&mut self, now: f64) -> Vec<machine::Running> {
        // Which instances are watched is maintained incrementally by `sync_owners` / `sync_gate`.
        self.sync_gate(now);
        // A pin whose state is gone (deleted, or a rename undone) lets go.
        if let Some(pin) = &self.machines.pinned
            && !machine::state_names(Tree::of(&self.docs), pin.machine).contains(&pin.state)
        {
            self.machines.pinned = None;
        }
        // A machine driven by another's channel (`machine.at`) reads what
        // that one publishes: record and evaluate again, at the same time,
        // until nothing more moves, so a child is never a frame behind its
        // parent (reactive-engine.md §10.4: a round per link of the chain,
        // at most `ROUNDS`; one still moving then is a problem).
        const ROUNDS: usize = 8;
        let mut running = Vec::new();
        let mut moving = None;
        // Every instance after a definition/machine change (`machines_full`),
        // else those whose leaves or copies changed (`watch_nodes`), entities
        // whose owner just paused/resumed/changed (`machines_dirty`), and the
        // player's own moving and clocked ones (`EN-8b`).
        let dirty_entities = std::mem::take(&mut self.machines_dirty);
        let mut visit: Option<BTreeSet<NodeId>> = if std::mem::take(&mut self.machines_full) {
            None
        } else {
            let mut set = self.reactive.take_woken_nodes();
            set.extend(dirty_entities);
            Some(set)
        };
        for round in 0..=ROUNDS {
            let (set, unset, now_running) = {
                let reactive = &self.reactive;
                let doc = Tree::of(&self.docs);
                let read = |l: Leaf| reactive.read(doc, l);
                let clocks = &self.clocks;
                let owners = &self.owner_index;
                let (laid, times) = (&self.laid, &self.times);
                let clip_time = |c: NodeId| time::home(doc, c).and_then(|p| laid.get(&p).or_else(|| times.get(&p)).copied()).unwrap_or(0.0);
                self.machines.advance(doc, &read, now, self.playhead_epoch, &clip_time, &|l| reactive.driven_by(l, ProducerId::READING), &|e, now| (clocks.time(doc, owners, e, now), clocks.held(doc, owners, e)), visit.as_ref())
            };
            running = now_running;
            // A leaf the graph holds against the machines (bound, or a
            // higher-ranked producer's) is never shown: it is not still
            // moving. One the machines drive, contested or not, is (review
            // of DS-10a: a lower-ranked request froze a running fade).
            moving = set.keys().find(|l| !self.reactive.refuses(**l, ProducerId::MACHINES)).map(|l| l.node).or_else(|| unset.first().map(|l| l.node));
            if moving.is_none() {
                break;
            }
            self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::MACHINES, set, &unset);
            self.settle(SettleMode::Live { clusters: true });
            if round == ROUNDS {
                break;
            }
            // The next round: the instances what was just published reached.
            visit = Some(self.reactive.take_woken_nodes());
        }
        self.machines_unsettled = moving.map(|node| expand::Problem { node, kind: "machine", message: format!("machines driving one another still change after {ROUNDS} rounds at one time") });
        running
    }

    /// The nodes whose watched leaves of `kind` changed (a held trace's
    /// input, a query's): the graph keeps one list, taken by both players.
    fn take_woken(&mut self, kind: FacetKind) -> Vec<NodeId> {
        self.reactive.take_woken(kind)
    }

    /// Publish how each query stands at `now` (seconds, the host's clock)
    /// and answer the requests that became due, for the host to carry out
    /// and answer with `resolve_query` (query.rs).
    pub fn advance_queries(&mut self, now: f64) -> Vec<query::Request> {
        // Which queries are live is maintained incrementally by `sync_owners` / `sync_gate`.
        self.sync_gate(now);
        let woken = self.take_woken(FacetKind::Query);
        self.touch_queries(woken);
        // A request is made from its inputs as they are now: a query in a
        // resting owner pulls them first (council review of EN-8c).
        let inputs: BTreeSet<Leaf> = self.queries.to_visit().flat_map(query::Queries::input_leaves).collect();
        if self.reactive.need(Tree::of(&self.docs), &inputs) {
            self.settle(SettleMode::Live { clusters: true });
        }
        let mut trace = self.reactive.frame_trace.take();
        let mut queries = std::mem::take(&mut self.queries);
        let reactive = &self.reactive;
        let doc = Tree::of(&self.docs);
        // What a definition holds is a blueprint and asks nothing. A feed runs for who sees it: on a hidden page it is not begun.
        let runs = |n: NodeId| self.owner_index.query_owner.get(&n).is_some_and(|u| self.demand.as_ref().is_none_or(|d| d.contains(u)) || !self.is_feed(n));
        let wanted = |n: NodeId| runs(n) && query::OUTPUTS.iter().any(|f| reactive.is_read(Leaf { node: n, path: LeafPath { facet: FacetKind::Query, field: f } }));
        let ((values, gone), due) = queries.advance(doc, &|l| reactive.read(doc, l), &|raw, had| self.with_imports(raw, had), &wanted, &|n| self.reads_a_placeholder(n), now, trace.as_mut());
        if let Some(t) = &mut trace {
            due.iter().for_each(|r| t.model(doc, r.node, "query", r.seq, "request"));
        }
        self.reactive.frame_trace = trace;
        self.queries = queries;
        if !values.is_empty() || !gone.is_empty() {
            self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::QUERIES, values, &gone);
            self.settle(SettleMode::Live { clusters: true });
        }
        due
    }

    /// Bring explicitly requested models up to date even when no view
    /// needs their page. This does not start the owner's clock.
    /// Return the upstream models too, so a host waiting on a downstream
    /// value cannot finish before its inputs have published.
    pub fn request_models(&mut self, ids: &[NodeId]) -> Vec<NodeId> {
        let path = LeafPath { facet: FacetKind::Query, field: "value" };
        let leaves = ids.iter().map(|&node| Leaf { node, path }).collect::<Vec<_>>();
        let mut waiting: BTreeSet<_> = ids.iter().copied().collect();
        self.pull_read_inputs(&leaves, Some(&mut waiting));
        // A feed on the way is waited for only until it has begun.
        let asked: Vec<_> = waiting.into_iter().filter(|n| ids.contains(n) || !self.is_feed(*n) || self.query_busy(*n)).collect();
        let busy: Vec<_> = asked.iter().copied().filter(|&n| self.query_busy(n)).collect();
        self.awaited.extend(busy);
        asked
    }

    /// Of those that someone was told are busy, the ones that are at rest now. One that was looked at again and found nothing new
    /// comes to rest without a value that changes, so whoever waits for it hears it from here.
    pub fn take_rested(&mut self) -> BTreeSet<NodeId> {
        let (busy, rested) = std::mem::take(&mut self.awaited).into_iter().partition(|&n| self.query_busy(n));
        self.awaited = busy;
        rested
    }

    /// Scope a picture to the pages, entities and cross-page reads it shows.
    pub fn models_for_pages(&self, pages: &[NodeId]) -> Vec<NodeId> {
        let mut units: BTreeSet<_> = pages.iter().flat_map(|&c| self.pages_shown_from(c))
            .map(demand::Unit::Composition).collect();
        self.owner_index.follow_reads(self.tree(), &mut units, |_| true);
        let mut ids: BTreeSet<_> = units.iter().filter_map(|u| self.owner_index.queries_by_owner.get(u)).flatten()
            .copied().filter(|&n| self.is_live_code_model(n)).collect();
        // Unit edges intentionally omit reads of shared cells. Trace just
        // the shared leaves this picture reads, never all shared models.
        let doc = self.tree();
        let shared: Vec<_> = units.into_iter().flat_map(|u| self.cells_of_owner(u))
            .flat_map(|c| self.reactive.cell_read_leaves(c))
            .filter(|l| self.owner_index.owner_of(doc, l.node) == demand::Unit::Shared).collect();
        let (_, upstream) = self.reactive.stale_inputs(&shared, &self.clusters, |_| true);
        ids.extend(upstream.into_iter().filter(|&n| self.is_live_code_model(n)));
        ids.into_iter().collect()
    }

    fn model_asleep(&self, n: NodeId) -> bool {
        self.demand.as_ref().is_some_and(|d| self.owner_index.query_owner.get(&n).is_some_and(|u| !d.contains(u)))
    }

    /// The host's answer to a request. False when a newer request has
    /// replaced it: the answer is dropped. Shown at the next
    /// `advance_queries`.
    pub fn resolve_query(&mut self, node: NodeId, seq: u64, result: Result<Value, String>) -> bool {
        self.queries.resolve(node, seq, result.map(Some))
    }

    /// The next frame of feed `node`, with the inputs of request `seq`: its
    /// outputs as `pack.ts` writes a value, or nothing, for it rests until they
    /// change. False when it was not taken, since nobody sees it now: the host
    /// keeps it, and the feed rests too. The first with new inputs is taken all
    /// the same, for the asking is over then. Shown at the next `advance_queries`.
    pub fn take_frame(&mut self, node: NodeId, seq: u64, bytes: &[u8]) -> bool {
        let path = LeafPath { facet: FacetKind::Query, field: "value" };
        if self.tree().is_live(node) && !self.queries.owed(node) && (self.model_asleep(node) || !self.reactive.is_read(Leaf { node, path })) {
            return false;
        }
        let frame = if bytes.is_empty() { Ok(None) } else { query::live::read_value(bytes).map(|data| Some(Value::record("record", [("data", data)]))) };
        self.queries.resolve(node, seq, frame);
        true
    }

    /// Those that are feeds no more since this was last asked: the host ends them.
    pub fn ended_feeds(&mut self) -> Vec<NodeId> {
        self.queries.take_ended()
    }

    /// The webview running the models has closed, but its document lives on.
    pub fn disconnect_models(&mut self) {
        self.queries.disconnect();
        self.disconnect_programs();
    }

    /// Does a callback-driven host need another tick before a reply arrives?
    pub fn query_tick_due(&self) -> bool {
        self.queries.tick_due() || self.programs.tick_due() || !self.reactive.due.is_empty()
    }

    pub fn has_pending_queries(&self) -> bool {
        self.queries.pending().next().is_some() || self.waiting_programs().next().is_some()
    }

    /// The queries with a request unanswered or still to send, and the
    /// programs that are at work or have some that will be done.
    pub fn pending_queries(&self) -> Vec<NodeId> {
        let mut all: Vec<_> = self.queries.pending().chain(self.waiting_programs()).collect();
        all.sort_unstable();
        all
    }

    /// Step the traces and accumulators to `now` (seconds, the host's
    /// clock) and publish them (step.rs). Returns the nodes still
    /// changing, so the host keeps their compositions drawing. Those on a
    /// paused clock (clocks.rs: a composition no view shows) hold still: a
    /// simulation in a hidden tab costs nothing.
    pub fn advance_steps(&mut self, now: f64) -> Vec<NodeId> {
        // Each accumulator's formula reads the step's length, so it is
        // published before the formulas are read: but only while one of
        // them is moving. Frame times jitter, and republishing a length
        // nothing uses would redraw every frame (step.rs `restless`). Only
        // the steppers on running clocks are visited (the gate decides
        // which, `gate`), and only what changed is published (DS-2).
        // Which run is the gate's to say; a caller stepping alone (not
        // through `advance`) asks it here. A cache hit costs nothing.
        self.sync_gate(now);
        let dt = self.steps.tick(now);
        let traces: Vec<NodeId> = self.running_steps.0.iter().copied().collect();
        let accs: Vec<NodeId> = self.running_steps.1.iter().copied().collect();
        if !accs.is_empty() {
            let first = Value::Number(1.0 / 60.0);
            let mut set = BTreeMap::new();
            for &n in &accs {
                if !self.steps.dt_of(n).is_some_and(|x| x > 0.0) {
                    set.insert(step::Steps::dt_leaf(n), first.clone());
                    self.steps.shown_dt(n, first.clone());
                }
            }
            if !set.is_empty() {
                self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::STEPS, set, &[]);
            }
            let restless = {
                let (reactive, doc) = (&self.reactive, Tree::of(&self.docs));
                self.steps.restless(doc, &|l: Leaf| reactive.read(doc, l), &accs)
            };
            if restless {
                let mut set = BTreeMap::new();
                for &n in &accs {
                    if self.steps.dt_of(n) != Some(dt) {
                        set.insert(step::Steps::dt_leaf(n), Value::Number(dt));
                        self.steps.shown_dt(n, Value::Number(dt));
                    }
                }
                if !set.is_empty() {
                    self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::STEPS, set, &[]);
                }
            }
        }
        let woken: Vec<NodeId> = self.take_woken(FacetKind::Trace).into_iter().filter(|n| !self.running_steps.0.contains(n)).collect();
        let (values, active) = {
            let reactive = &self.reactive;
            let doc = Tree::of(&self.docs);
            let read = |l: Leaf| reactive.read(doc, l);
            self.steps.advance(doc, &read, now, &self.clocks, &self.owner_index, &traces, &accs, &woken)
        };
        if !values.is_empty() {
            self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::STEPS, values, &[]);
            self.settle(SettleMode::Live { clusters: true });
        }
        self.seed_accumulators();
        active
    }

    /// Give every accumulator learned of since the last step and not stepped
    /// since its `initial` as its `value`, as a query has its placeholder
    /// (query.rs): before, it read the facet's default, a plain 0, so a
    /// reader expecting a series or a quantity failed, and on a paused page
    /// (or in a definition, which never steps) the failure stood for good.
    /// Once per accumulator; a paused one still does not step. Then the
    /// failed leaves are pulled once, so an error computed from the 0 clears
    /// even where nothing shows it (bounded by the errors standing).
    fn seed_accumulators(&mut self) {
        if self.unseeded_accs.is_empty() {
            return;
        }
        let doc = Tree::of(&self.docs);
        let pending: Vec<NodeId> = std::mem::take(&mut self.unseeded_accs).into_iter().filter(|&n| doc.is_live(n) && doc.has(n, FacetKind::Accumulate) && !self.steps.has_value(n)).collect();
        if pending.is_empty() {
            return;
        }
        let initial = |n: NodeId| Leaf { node: n, path: LeafPath { facet: FacetKind::Accumulate, field: "initial" } };
        let inputs: BTreeSet<Leaf> = pending.iter().map(|&n| initial(n)).collect();
        if self.reactive.need(Tree::of(&self.docs), &inputs) {
            self.settle(SettleMode::Live { clusters: true });
        }
        let mut set = BTreeMap::new();
        for &n in &pending {
            let v = self.reactive.read(Tree::of(&self.docs), initial(n)).unwrap_or(Value::Number(0.0));
            set.extend(self.steps.seed(n, v));
        }
        if set.is_empty() {
            return;
        }
        self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::STEPS, set, &[]);
        self.settle(SettleMode::Live { clusters: true });
        let failed: BTreeSet<Leaf> = self.reactive.errors.keys().copied().collect();
        if !failed.is_empty() && self.reactive.need(Tree::of(&self.docs), &failed) {
            self.settle(SettleMode::Live { clusters: true });
        }
    }

    /// The accumulators, traces and queries that are part of `entity` (its
    /// expanded body included), in document order (`EN-21`): what the
    /// Inspector lists as its state over time.
    pub fn state_nodes(&self, entity: NodeId) -> Vec<(NodeId, FacetKind)> {
        let doc = Tree::of(&self.docs);
        doc.descendants(entity)
            .into_iter()
            .filter_map(|n| [FacetKind::Accumulate, FacetKind::Trace, FacetKind::Query].into_iter().find(|&k| doc.has(n, k)).map(|k| (n, k)))
            .collect()
    }

    /// Start the accumulators and traces of `entity` over (`EN-21`): each
    /// accumulator back at its `initial`, each trace forgetting its past.
    /// Session state: never saved or undone, so this is no transaction.
    /// Answers how many it reset.
    pub fn reset_state(&mut self, entity: NodeId) -> usize {
        let nodes = self.state_nodes(entity);
        let mut set = BTreeMap::new();
        let mut count = 0;
        for (n, kind) in nodes {
            let read = |f: &'static str, k: FacetKind| self.reactive.read(Tree::of(&self.docs), Leaf { node: n, path: LeafPath { facet: k, field: f } });
            let (initial, of) = match kind {
                FacetKind::Accumulate => (Some(read("initial", kind).unwrap_or(Value::Number(0.0))), None),
                FacetKind::Trace => (None, read("of", kind)),
                _ => continue,
            };
            count += 1;
            set.extend(self.steps.reset(n, initial, of));
        }
        if !set.is_empty() {
            self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::STEPS, set, &[]);
            self.settle(SettleMode::Live { clusters: true });
        }
        count
    }

    /// Watch what `interest` shows (§8.2). Counts once `observe_all` is off.
    pub fn observe(&mut self, interest: Interest) -> ObserverId {
        let id = ObserverId(self.next_observer);
        self.next_observer += 1;
        self.observers.insert(id, interest);
        self.gate_dirty = true;
        self.sync_demand();
        id
    }

    /// What observer `id` shows has changed.
    pub fn reobserve(&mut self, id: ObserverId, interest: Interest) {
        if let Some(i) = self.observers.get_mut(&id)
            && *i != interest
        {
            *i = interest;
            self.gate_dirty = true;
            self.sync_demand();
        }
    }

    pub fn unobserve(&mut self, id: ObserverId) {
        if self.observers.remove(&id).is_some() {
            self.gate_dirty = true;
            self.sync_demand();
        }
    }

    /// Whether everything counts as shown, observers or not: today's
    /// behaviour, a store's default and the differential reference. A host
    /// that registers what it shows turns it off.
    pub fn set_observe_all(&mut self, all: bool) {
        if self.observe_all != all {
            self.observe_all = all;
            self.gate_dirty = true;
            self.gate_mode_switched = true;
            self.sync_demand();
        }
    }

    /// Decide which owners' cells are evaluated (engine spec §4.1, `EN-8c`):
    /// the closure, over cross-unit reads and `Figures`, of shared nodes,
    /// every shown composition and `run = always` compositions (`demand.rs`;
    /// a resting cluster is solved by the transaction that reaches it, so
    /// saved content never depends on the viewport). Owners leaving it rest; owners
    /// entering it wake, bringing their behind cells up to date. Costs the
    /// owners that changed, never the hidden document, except after every
    /// cell was woken (leaving observe-all), when every hidden owner rests
    /// again.
    fn sync_demand(&mut self) {
        // An edit plan's clone keeps the store's demand (`scratch`).
        if self.planning {
            return;
        }
        self.sync_cross();
        self.demand_dirty = false;
        let doc = Tree::of(&self.docs);
        let next = if self.observe_all {
            None
        } else {
            // Constraint clusters do not hold their units in demand: a
            // hidden page's clusters solve when it wakes, or before a save
            // (`solve_resting`; the user's option 2a). A cluster spanning
            // pages holds them together through its watcher (`demand.rs`).
            Some(self.decide_demand())
        };
        let (rest, wake): (Vec<demand::Unit>, Vec<demand::Unit>) = match (&self.demand, &next) {
            (None, None) => (Vec::new(), Vec::new()),
            (Some(_), None) => {
                let woke = self.reactive.wake_all(doc);
                self.touch_queries(self.owner_index.query_owner.keys().copied().collect::<Vec<_>>());
                self.demand = None;
                let all: Vec<NodeId> = self.owner_index.clip_targets.keys().copied().filter(|&c| !self.running_clips.contains(&c)).collect();
                self.run_clips(all, false);
                if woke {
                    self.settle(SettleMode::Live { clusters: true });
                }
                return;
            }
            (None, Some(d)) => (self.owner_index.all_units().filter(|o| !d.contains(o)).collect(), Vec::new()),
            // An owner made outside demand rests from the start.
            (Some(old), Some(new)) => (old.difference(new).chain(self.new_owners.iter().filter(|o| !new.contains(o))).copied().collect(), new.difference(old).copied().collect()),
        };
        let rest_cells: Vec<graph::CellId> = match &next {
            Some(d) => rest.iter().flat_map(|&o| self.cells_of_owner(o)).filter(|&c| self.rests(c, d)).collect(),
            None => Vec::new(),
        };
        self.touch_queries(wake.iter().chain(&rest).filter_map(|u| self.owner_index.queries_by_owner.get(u)).flatten().copied().collect::<Vec<_>>());
        let wake_cells: Vec<graph::CellId> = wake.iter().flat_map(|&o| self.cells_of_owner(o)).collect();
        // Clips follow what is shown, not what runs on time: one is sampled
        // at the playhead while a page in demand holds a target of it, an
        // `on_demand` page's too (free-running.md §2: playback needs no
        // source).
        let woken_clips: Vec<NodeId> = wake.iter().filter_map(|o| self.owner_index.clips_by_owner.get(o)).flat_map(|cs| cs.keys().copied()).filter(|c| !self.running_clips.contains(c)).collect();
        let held = next.as_ref().map(|d| {
            let rested = rest.iter().filter_map(|o| self.owner_index.clips_by_owner.get(o)).flat_map(|cs| cs.keys().copied());
            let mut gone: BTreeSet<NodeId> = rested.filter(|&c| !self.owner_index.clip_is_active(c, d)).collect();
            if self.demand.is_none() {
                gone.extend(self.running_clips.iter().copied().filter(|&c| !self.owner_index.clip_is_active(c, d)));
            }
            gone
        });
        self.demand = next;
        if let Some(held) = held {
            for c in &held {
                self.running_clips.remove(c);
            }
            self.run_clips(woken_clips, !held.is_empty());
        }
        self.reactive.rest(rest_cells);
        let woke = self.reactive.wake_cells(Tree::of(&self.docs), wake_cells);
        let placing = std::mem::take(&mut self.to_place);
        if self.place(placing) || woke {
            self.settle(SettleMode::Live { clusters: true });
        }
    }

    /// Start sampling `clips` at the playhead (and recompute what clips
    /// animate when any started or `changed`).
    fn run_clips(&mut self, clips: Vec<NodeId>, changed: bool) {
        self.running_clips.extend(clips.iter().copied());
        if changed || !clips.is_empty() {
            self.recompute_animated();
        }
        self.sample_clip_subset(&clips);
    }

    /// Bring the owner index and the cross-owner read graph up to date with
    /// the cells whose reads or owners changed: whether a cross-owner edge
    /// appeared or went.
    fn sync_cross(&mut self) -> bool {
        self.sync_owner_makers();
        let (mut edge_cells, rebuilt) = self.reactive.take_edge_changes();
        let moved = std::mem::take(&mut self.owner_dirty_cells);
        if !moved.is_empty() {
            // What moved may be what a cluster solves: only then may the
            // owners clusters hold have changed (`EN-9`).
            if moved.iter().any(|c| match c {
                graph::CellId::Leaf(l) => self.clusters.names(l.node),
                graph::CellId::Native(k) => self.clusters.names(k.node()),
            }) {
                }
            self.demand_dirty = true;
        }
        edge_cells.extend(moved);
        // A cell made in, moved to, or woken by a read in a resting owner
        // rests with it.
        self.to_place.extend(edge_cells.iter().copied());
        self.to_place.extend(self.reactive.take_woke());
        if rebuilt {
            // A rebuild woke every cell.
            self.demand = None;
            self.demand_dirty = true;
        }
        if rebuilt || !edge_cells.is_empty() {
            self.owner_index.sync_cross_reads(Tree::of(&self.docs), &self.reactive, edge_cells, rebuilt)
        } else {
            false
        }
    }

    /// Whether cell `c` rests under `demand` (`demand.rs`, rule 3): a leaf
    /// with its unit; a native once none of the units it writes is in demand.
    fn rests(&self, c: graph::CellId, demand: &BTreeSet<demand::Unit>) -> bool {
        match c {
            graph::CellId::Leaf(_) => true,
            graph::CellId::Native(_) => !self.owner_index.cell_units(Tree::of(&self.docs), &self.reactive, c).iter().any(|u| demand.contains(u)),
        }
    }

    /// The cells of unit `o`: its nodes' leaves and the natives that write
    /// them (one writing several units is each one's). Shared never rests.
    fn cells_of_owner(&self, o: demand::Unit) -> Vec<graph::CellId> {
        let doc = Tree::of(&self.docs);
        let top = match o {
            demand::Unit::Composition(c) | demand::Unit::Entity(c) => c,
            demand::Unit::Shared => return Vec::new(),
        };
        if !doc.is_live(top) {
            return Vec::new();
        }
        let mut nodes: BTreeSet<NodeId> = BTreeSet::from([top]);
        nodes.extend(doc.descendants(top).into_iter().filter(|&n| matches!(o, demand::Unit::Composition(_)) || self.owner_index.owner_of(doc, n) == o));
        self.reactive.cells_of(&nodes)
    }

    /// Cells that moved owner (a reparent, an entity pictured or not) or
    /// are new: they rest or wake with their owner.
    fn place(&mut self, cells: BTreeSet<graph::CellId>) -> bool {
        let Some(demand) = &self.demand else { return false };
        let doc = Tree::of(&self.docs);
        let (mut rest, mut wake) = (Vec::new(), Vec::new());
        for c in cells {
            let units = self.owner_index.cell_units(doc, &self.reactive, c);
            if units.is_empty() {
                continue;
            }
            if units.iter().any(|u| demand.contains(u)) {
                wake.push(c);
            } else {
                rest.push(c);
            }
        }
        self.reactive.rest(rest);
        self.reactive.wake_cells(Tree::of(&self.docs), wake)
    }

    /// Bring the pages `nodes` are on up to date if they rest (pull on ask,
    /// engine spec §4.1): what a host command that authors from those
    /// nodes, or a panel that shows them, reads first. A node that does not
    /// exist counts as its instance or repeat's. They rest again at once.
    pub fn pull_nodes(&mut self, nodes: &[NodeId]) {
        if self.pull_owners(nodes.iter().copied()) {
            self.settle(SettleMode::Live { clusters: true });
        }
    }

    /// What follows values that moved outside a transaction, as after a
    /// publish: live solves, then what the store derives. Natives read
    /// through the graph; the store's own code between them reads leaves
    /// The single driver for derived work (engine.md §3.3): every mutating
    /// entry point settles through here in the written stage order.
    fn settle(&mut self, mode: SettleMode) {
        match mode {
            SettleMode::Flush => {
                self.sync_touched(false);
                if self.settle_reads() {
                    self.settle(SettleMode::Live { clusters: true });
                }
            }
            SettleMode::Live { clusters } => {
                self.settle_depth += 1;
                self.settle_live(clusters);
                self.settle_depth -= 1;
                if self.settle_depth == 0 {
                    self.reconcile_rest(false);
                }
            }
            SettleMode::Transaction | SettleMode::Undo | SettleMode::Replay => {
                debug_assert!(false, "use settle_tx for transaction modes");
            }
        }
    }

    /// How many times a catch-up has run out of rounds: a read reached a
    /// fifth resting page it could not have predicted. The host warns; the
    /// values it read may be behind until the pages are shown (the user,
    /// 2026-11-28: four hops are plenty, warn past them).
    pub fn catch_up_overruns(&self) -> u64 {
        self.catch_up_overruns
    }

    fn settle_live(&mut self, clusters: bool) {
        self.settle_reads();
        for _ in 0..CATCH_UP_ROUNDS {
            self.settle_pass(clusters);
            if !self.settle_reads() {
                return;
            }
        }
        // Waking the whole document here, as it once did, is a
        // whole-document pass by the back door (`EN-18`, engine spec §4.4).
        self.catch_up_overruns += 1;
    }

    fn settle_pass(&mut self, clusters: bool) {
        self.recorded(|s| {
            s.sync_clusters();
            if clusters && !s.clusters.list.is_empty() {
                s.resolve_clusters_live();
            }
            s.resolve_physics();
        });
    }

    /// Unified post-`run` driver for `Transaction`, `Undo`, and `Replay`
    /// (engine.md §3.3). Undo and Replay are 100% solver-free (`EN-12`):
    /// persisted copy poses travel as ordinary `Op::Solve` ops in history.
    fn settle_tx(
        &mut self,
        mode: SettleMode,
        tx: &mut Transaction,
        expanded: &mut engine::views::ViewDelta,
        full_inverse: &mut Vec<Op>,
        edited_copy_leaves: BTreeSet<Leaf>,
        copy_drivers: &[solve::Driver],
    ) -> Option<SolverSummary> {
        // Its live settles are stages of the transaction: rest is reconciled
        // once, below, inside the net window.
        self.settle_depth += 1;
        let unread = self.solved_unread.take();
        let summary = match mode {
            SettleMode::Transaction if let Some((ops, summary)) = unread => {
                let last = tx.ops.len().saturating_sub(1);
                for op in ops {
                    let inverse = op::apply_op(&mut self.docs, last, &op, tx.version).expect("it went where no one reads");
                    self.geometry.note_ops([&op]);
                    tx.derived_ops.push(op);
                    tx.inverse.extend(inverse.iter().cloned());
                    full_inverse.extend(inverse);
                }
                self.after_transaction(tx, expanded, full_inverse, true);
                summary
            }
            SettleMode::Transaction => {
                // Authored edits targeting a copy (directly or via override/
                // template expansion) clear its `Document::solved` entry first
                // so the new value is visible to repeats and acts as a driver.
                let mut to_clear: BTreeSet<Leaf> = edited_copy_leaves;
                for &leaf in &expanded.slots {
                    if leaf.node.is_expanded() {
                        to_clear.insert(leaf);
                    }
                }
                let last = tx.ops.len().saturating_sub(1);
                for leaf in to_clear {
                    if self.docs.authored.solve_leaf(leaf).is_some() {
                        let op = Op::Solve { leaf, slot: None };
                        let inv = op::apply_op(&mut self.docs, last, &op, tx.version).expect("clearing solve entry succeeds");
                        self.geometry.note_ops([&op]);
                        tx.derived_ops.push(op);
                        tx.inverse.extend(inv.iter().cloned());
                        full_inverse.extend(inv);
                    }
                }
                self.after_transaction(tx, expanded, full_inverse, true);
                self.post_apply(tx, copy_drivers, expanded, full_inverse)
            }
            SettleMode::Undo | SettleMode::Replay => {
                self.after_transaction(tx, expanded, full_inverse, false);
                None
            }
            _ => unreachable!("settle_tx takes Transaction, Undo, or Replay"),
        };
        // Close the single transaction-wide net `ViewDelta` window AFTER both
        // `after_transaction` and `post_apply` settle so transient repeat items
        // (e.g. grown on authored values and shrunk by persisted solves) cancel
        // cleanly before reaching `GeometryRevisions`, `EmbedTopology`, and `Changes`.
        self.settle_depth -= 1;
        // Owners and demand first, inside the window: what the transaction
        // moved onto a shown page wakes in its frame, and what that settles
        // is part of the same net delta (council review of EN-8c).
        self.sync_owners(&tx.ops, full_inverse, None);
        self.reconcile_rest(true);
        self.check_demand();
        let net = self.docs.views.finish_net();
        *expanded = net;
        self.geometry.note_views(expanded);
        self.sync_embed_topology(&tx.ops, full_inverse, Some(expanded));
        self.sync_owners(&[], &[], Some(expanded));
        summary
    }

    /// Run `f` recording what it reads of cells nothing needed, for
    /// `settle_reads`.
    fn recorded<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.reactive.recording(true);
        let out = f(self);
        self.reactive.recording(false);
        out
    }

    /// The units in demand (engine spec §4.1, `demand.rs`): the shown
    /// compositions and what they read. A cluster spanning units holds them
    /// together through its watcher, which reads every operand (rule 3).
    fn decide_demand(&self) -> BTreeSet<demand::Unit> {
        self.decide_demand_fresh(Tree::of(&self.docs))
    }

    fn decide_demand_fresh(&self, doc: Tree<'_>) -> BTreeSet<demand::Unit> {
        self.owner_index.compute_active(doc, &self.observed_compositions(), true)
    }

    /// Solve the clusters of the resting units that hold any (`EN-18`
    /// step 5, the user's option 2a, 2026-11-29): a hidden page's poses are
    /// solved when it wakes, or here, before a save. Its cells, and the
    /// resting cells they read, wake, settle (the clusters solve live), and
    /// rest again; the live poses are what `save` writes. Undo and an
    /// observed store may differ from this by where the solver started.
    /// Whether `entity`'s own clock runs: shown somewhere, read by what is,
    /// or set to run (engine spec §4.1). Everything is awake while observing
    /// all (the Entities panel, `EN-21`).
    pub fn entity_awake(&self, entity: NodeId) -> bool {
        self.observe_all || self.active_owners.contains(&demand::Unit::Entity(entity))
    }

    pub fn solve_resting(&mut self) {
        let Some(demand) = &self.demand else { return };
        let doc = Tree::of(&self.docs);
        let held: BTreeSet<demand::Unit> = self.clusters.list.iter().flat_map(|c| c.nodes.iter().copied().chain(c.vars.iter().chain(&c.inputs).map(|l| l.node))).filter(|&n| doc.is_live(n)).map(|n| self.owner_index.owner_of(doc, n)).filter(|u| *u != demand::Unit::Shared && !demand.contains(u)).collect();
        self.solve_units(held);
    }

    /// Solve the resting units `page` reaches (itself, the pages it
    /// embeds, the entities they picture) before it is exported: what the
    /// export draws, not every hidden page as a save needs (§4.4, kind 1).
    pub fn solve_resting_for(&mut self, page: NodeId) {
        let Some(demand) = &self.demand else { return };
        let ix = &self.owner_index;
        let doc = Tree::of(&self.docs);
        let pages = self.embed_topology.shown_from(page);
        let units: BTreeSet<demand::Unit> = pages
            .iter()
            .map(|&c| demand::Unit::Composition(c))
            .chain(pages.iter().filter_map(|c| ix.figures_of_comp.get(c)).flatten().map(|&e| ix.owner_of(doc, e)))
            .filter(|u| *u != demand::Unit::Shared && !demand.contains(u))
            .collect();
        self.solve_units(units);
    }

    /// Wake `held` with the resting cells they read, settle with clusters
    /// solving live, and rest them again.
    fn solve_units(&mut self, held: BTreeSet<demand::Unit>) {
        if held.is_empty() {
            return;
        }
        let cells: Vec<graph::CellId> = held.into_iter().flat_map(|o| self.cells_of_owner(o)).collect();
        let taken = self.reactive.wake_held(Tree::of(&self.docs), cells);
        self.settle(SettleMode::Live { clusters: true });
        let Some(demand) = &self.demand else { return };
        let rest: Vec<graph::CellId> = taken.into_iter().filter(|&c| self.rests(c, demand) && !self.unit_in_demand(c, demand)).collect();
        self.reactive.rest(rest);
    }

    /// Whether a leaf cell's unit is in `demand` (`rests` judges natives).
    fn unit_in_demand(&self, c: graph::CellId, demand: &BTreeSet<demand::Unit>) -> bool {
        match c {
            graph::CellId::Leaf(l) => demand.contains(&self.owner_index.owner_of(Tree::of(&self.docs), l.node)),
            graph::CellId::Native(_) => false,
        }
    }

    /// Bring the resting cells read from outside the graph up to date
    /// (reactive-engine.md §8.9); they rest again. Whether one held an old value when it was
    /// read (a tracked read inside the graph may have woken it since), so
    /// that what read it runs again; one that was current costs no second
    /// run (a run more than the reference would make moves what reads a
    /// later stage of the derivation, a repeat counting a placement).
    fn settle_reads(&mut self) -> bool {
        let missing = self.reactive.take_missing();
        let made = self.pull_owners(missing);
        let escaped = self.reactive.take_escaped();
        if escaped.is_empty() {
            return made;
        }
        let old = escaped.values().any(|&old| old);
        self.reactive.need(Tree::of(&self.docs), &escaped.into_keys().collect());
        old || made
    }

    /// A binding read a derived node that does not exist, of an instance or
    /// repeat on a resting page: the page's structure may lag its values,
    /// so what makes that node is brought up to date (engine spec §4.1,
    /// pull on ask). Whether anything was.
    /// Pull on ask (engine spec §4.1): bring up to date the resting owners
    /// of `ids`, whole, without waking them. A node that does not exist
    /// counts as its authored instance or repeat's. An owner, not a cone:
    /// its rooted natives (layout, repeats) run from its cells, so what
    /// they made (a stack's placement, a repeat's items, whether an item
    /// exists at all) is current only once those are. Whether anything was
    /// brought up to date.
    fn pull_owners(&mut self, ids: impl IntoIterator<Item = NodeId>) -> bool {
        let Some(demand) = &self.demand else { return false };
        let doc = Tree::of(&self.docs);
        let owners: BTreeSet<demand::Unit> = ids
            .into_iter()
            .filter_map(|n| if doc.is_live(n) { Some(n) } else { n.expanded_root().filter(|&r| doc.is_live(r)) })
            .map(|n| self.owner_index.owner_of(doc, n))
            .filter(|o| !demand.contains(o))
            .collect();
        if owners.is_empty() {
            return false;
        }
        let cells: Vec<graph::CellId> = owners.into_iter().flat_map(|o| self.cells_of_owner(o)).collect();
        self.reactive.pull(Tree::of(&self.docs), cells)
    }

    /// Refresh the recorded leaves of a host subscription without starting
    /// the clock or pulling unrelated branches of a resting unit. Settle
    /// between rounds because a new repeat item can introduce new reads.
    pub fn pull_reads(&mut self, leaves: &[Leaf]) -> bool {
        self.pull_read_inputs(leaves, None)
    }

    fn pull_read_inputs(&mut self, leaves: &[Leaf], mut waiting: Option<&mut BTreeSet<NodeId>>) -> bool {
        if leaves.is_empty() { return false; }
        for round in 0..CATCH_UP_ROUNDS {
            let doc = Tree::of(&self.docs);
            // Marks need only the sleeping part. Readiness also waits for
            // in-flight upstream models across awake or shared bindings.
            let (cells, models) = self.reactive.stale_inputs(leaves, &self.clusters,
                |id| waiting.is_some() || self.demand.as_ref().is_some_and(|d| !d.contains(&self.owner_index.owner_of(doc, id))));
            if cells.is_empty() || !self.reactive.pull(doc, cells) {
                for n in models {
                    if self.is_live_code_model(n) {
                        if let Some(ids) = &mut waiting { ids.insert(n); }
                        // Awake it works by itself, but not on outputs nobody follows.
                        if !self.model_asleep(n) && waiting.is_none() { continue }
                        if self.is_program(n) { self.look_at_program(n) } else if self.can_request_model(n) { self.queries.look(n, self.reactive.is_woken(n, FacetKind::Query)) }
                    }
                }
                return round != 0;
            }
            self.settle(SettleMode::Live { clusters: true });
        }
        self.catch_up_overruns += 1;
        true
    }

    /// Run `f`, which computes from values without changing the document,
    /// on values up to date: if it read a stale cell, it runs again once
    /// that cell is current (a handle's target, an action's writes, a host
    /// command that bakes values it cannot list beforehand, such as Convert
    /// to Path baking its readers).
    pub fn current<T>(&mut self, mut f: impl FnMut(&mut Self) -> T) -> T {
        // Inside another ask: that one pulls what this reads, and runs again.
        if self.reactive.is_asking() {
            return f(self);
        }
        if self.settle_reads() {
            self.settle(SettleMode::Live { clusters: true });
        }
        for _ in 0..CATCH_UP_ROUNDS {
            self.reactive.asking(true);
            let out = self.recorded(&mut f);
            self.reactive.asking(false);
            // What it read on a resting page is brought up to date there
            // (pull on ask), and it runs again on what that made.
            let asked = self.reactive.take_asked();
            let pulled = self.pull_owners(asked);
            if !self.settle_reads() && !pulled {
                return out;
            }
            self.settle(SettleMode::Live { clusters: true });
        }
        // As `settle_live`'s: past four hops, warn rather than wake all.
        self.catch_up_overruns += 1;
        f(self)
    }

    pub fn observing_all(&self) -> bool {
        self.observe_all
    }

    /// The compositions the observers show directly.
    /// The compositions shown, `None` while everything counts as shown
    /// (observing all): what a host pass serving shown pages starts from
    /// (`EN-10`).
    pub fn shown_compositions(&self) -> Option<Vec<NodeId>> {
        (!self.observe_all).then(|| self.observed_compositions())
    }

    /// Whether `composition` is shown: everything counts as shown while
    /// observing all, else an observer looks at it (`EN-10`: what host
    /// passes that serve one view, such as the timeline, wait for).
    /// Asked on idle frames, so it allocates nothing and stops at the first
    /// observer that looks at it.
    pub fn shows(&self, composition: NodeId) -> bool {
        if self.observe_all {
            return true;
        }
        let doc = Tree::of(&self.docs);
        self.observers.values().any(|i| match i {
            Interest::Region { composition: c, .. } => *c == composition,
            Interest::Nodes(nodes) => nodes.iter().any(|&n| composition::composition_of(doc, n) == Some(composition)),
        })
    }

    fn observed_compositions(&self) -> Vec<NodeId> {
        let doc = Tree::of(&self.docs);
        let mut out = Vec::new();
        for i in self.observers.values() {
            match i {
                Interest::Region { composition, .. } => out.push(*composition),
                Interest::Nodes(nodes) => out.extend(nodes.iter().filter_map(|&n| composition::composition_of(doc, n))),
            }
        }
        out.sort();
        out.dedup();
        out
    }

    fn is_owner_active(&self, owner: demand::Unit) -> bool {
        self.observe_all || !self.gate_initialized || self.active_owners.contains(&owner)
    }

    fn recompute_animated(&mut self) {
        self.animated.clear();
        let doc = Tree::of(&self.docs);
        for &clip in &self.running_clips {
            let Some(page) = time::home(doc, clip) else { continue };
            // What it animates is drawn on the pages holding its targets,
            // or picturing the entity a target is in.
            let set = self.animated.entry(page).or_default();
            set.insert(page);
            for r in doc.relations_from(clip).filter(|r| r.rel == RelKind::Animates) {
                match composition::composition_of(doc, r.to) {
                    Some(c) => {
                        set.insert(c);
                    }
                    None => {
                        if let demand::Unit::Entity(e) = self.owner_index.owner_of(doc, r.to) {
                            set.extend(self.owner_index.pictured_by.get(&e).into_iter().flatten().copied());
                        }
                    }
                }
            }
        }
    }

    /// One-time full build of `owner_index` and incremental player caches on
    /// `StoreCore::new` / `StoreCore::load` (`EN-8b`).
    fn rebuild_owners(&mut self) {
        self.owner_makers = PerRootMakers::default();
        self.owner_makers.init = true;
        let roots: Vec<NodeId> = Tree::of(&self.docs).roots().to_vec();
        let mut all = clocks::RootRuntime::default();
        for r in roots {
            let rt = self.make_root_runtime(r);
            all.extend(&rt);
            self.owner_makers.per_root.insert(r, rt);
        }
        self.owner_index = clocks::OwnerIndex::default();
        let _ = self.owner_index.apply(&clocks::RootRuntime::default(), &all);
        self.owner_index.rebuild_cross_reads(Tree::of(&self.docs), &self.reactive);
        let _ = self.reactive.take_edge_changes();
        let _ = self.reactive.take_query_dep_changed();
        self.reactive.set_watched_nodes(self.owner_index.entity_owner.keys().copied().collect());
        self.reactive.set_watched_leaves(self.owner_index.query_owner.keys().flat_map(|&q| query::Queries::input_leaves(q)).collect());
        self.running_steps = (
            self.owner_index.trace_owner.keys().copied().collect(),
            self.owner_index.acc_owner.keys().copied().collect(),
        );
        self.unseeded_accs.extend(self.owner_index.acc_owner.keys().copied());
        self.running_clips = self.owner_index.clip_targets.keys().copied().collect();
        self.recompute_animated();
        self.touch_queries(self.owner_index.query_owner.keys().copied().collect::<Vec<_>>());
        self.machines_full = true;
        self.machines_dirty.clear();
        self.active_owners.clear();
        self.new_owners.clear();
        self.owner_dirty_cells.clear();
        self.gate_initialized = false;
        self.gate_dirty = false;
        self.gate_mode_switched = false;
    }

    /// Keep `owner_index` and the runtime systems current after a commit
    /// (`EN-8c.0`): the owner index is re-made per touched root from its
    /// recorded structural reads (`sync_owner_makers`); ops are read only
    /// for what the machine player must revisit and for moved subtrees,
    /// whose cells' cross-owner reads are reconciled.
    fn sync_owners(&mut self, ops: &[Op], inverse: &[Op], views: Option<&engine::views::ViewDelta>) {
        self.note_machine_ops(ops, inverse, views);
        // Moved subtrees: their cells may have a different owner, and read
        // across a different one, now. Whether the owner changed is not
        // judged from the final tree: a parent moved in the same
        // transaction changes the answer (council review of EN-8c).
        let doc = Tree::of(&self.docs);
        let moved: BTreeSet<NodeId> = ops
            .iter()
            .chain(inverse)
            .filter_map(|op| match op {
                Op::Reparent { id, .. } => Some(*id),
                _ => None,
            })
            .chain(views.map(|v| v.moved.as_slice()).unwrap_or_default().iter().filter(|m| m.1 != m.2).map(|m| m.0))
            .filter(|&id| doc.is_live(id))
            .collect();
        // One that comes back may have readers from before. Each has its op.
        let made = ops.iter().filter_map(|op| if let Op::Create { id, .. } = op { Some(*id) } else { None });
        let mut sub: Vec<NodeId> = made.filter(|&id| doc.is_live(id)).collect();
        if !moved.is_empty() || !sub.is_empty() {
            for id in moved {
                sub.push(id);
                sub.extend(doc.descendants(id));
            }
            self.reactive.cells_for_nodes(&sub, &mut self.owner_dirty_cells);
        }
        self.sync_owner_makers();
        self.check_owner_index();
    }

    /// What moved, was made, or now reads across rests or wakes with its
    /// owner before a change returns, so the frame of the change shows it
    /// current (council review of EN-8c). `decide`: decide demand afresh
    /// (the end of a transaction: run modes, embeds and observers may have
    /// changed what is shown); otherwise only when a cross-owner read came
    /// or went. Costs the owners in demand, never the hidden document.
    fn reconcile_rest(&mut self, decide: bool) {
        if self.settle_depth > 0 {
            return;
        }
        let cross = self.sync_cross();
        self.gate_dirty |= cross;
        if self.demand.is_none() && !self.demand_dirty {
            return;
        }
        // What it settles is one of its stages: that settle reconciles nothing.
        self.settle_depth += 1;
        if decide || cross || self.demand_dirty {
            self.sync_demand();
        } else if !self.to_place.is_empty() {
            let placing = std::mem::take(&mut self.to_place);
            if self.place(placing) {
                self.settle(SettleMode::Live { clusters: true });
            }
        }
        self.settle_depth -= 1;
    }

    /// The machine player revisits the instances an edit touched, and every
    /// instance after a definition or machine changed (`EN-9` narrows the
    /// latter).
    fn note_machine_ops(&mut self, ops: &[Op], inverse: &[Op], views: Option<&engine::views::ViewDelta>) {
        let names = ["definition", "machine", "state", "patch", "transition", "tween", "channel"];
        let mdef: Vec<TypeId> = names.iter().map(|n| TypeId::lookup(n).expect("registered")).collect();
        let entity_ty = TypeId::lookup("entity").expect("registered");
        let mut touched: BTreeSet<NodeId> = BTreeSet::new();
        for op in ops.iter().chain(inverse) {
            match op {
                Op::Create { id, .. } => {
                    touched.insert(*id);
                }
                Op::Delete { id } | Op::Reparent { id, .. } | Op::AddFacet { id, .. } | Op::RemoveFacet { id, .. } | Op::Set { id, .. } => {
                    touched.insert(*id);
                }
                Op::Link { .. } | Op::Unlink { .. } | Op::Reorder { .. } | Op::Solve { .. } => {}
            }
        }
        if let Some(vd) = views {
            for &(id, _, _, ty) in vd.created.iter().chain(&vd.removed) {
                // A derived machine part gone: its instance (still live, or
                // gone with it).
                if mdef.contains(&ty)
                    && let Some((owner, _)) = id.expanded_parts()
                {
                    self.machines_dirty.insert(owner);
                }
                touched.insert(id);
            }
            touched.extend(vd.moved.iter().map(|m| m.0).chain(vd.facet_shaped.iter().copied()));
        }
        let doc = Tree::of(&self.docs);
        let def_ty = TypeId::lookup("definition").expect("registered");
        for id in touched {
            match doc.ty_of(id) {
                // A machine part derived for an instance: that instance.
                // An authored one: the instances of its definition, found by
                // the views that derive it, not by a pass over every entity
                // (`EN-9`). One gone, whose definition is no longer known:
                // every instance.
                Some(ty) if mdef.contains(&ty) => {
                    // The differential reference visits every instance, so it
                    // checks this narrowing rather than sharing it.
                    #[cfg(feature = "differential")]
                    if self.full_views {
                        self.machines_full = true;
                        continue;
                    }
                    if id.is_expanded() {
                        if let Some((owner, _)) = id.expanded_parts()
                            && doc.ty_of(owner) == Some(entity_ty)
                        {
                            self.machines_dirty.insert(owner);
                        }
                        continue;
                    }
                    let mut at = doc.live(id).map(|_| id);
                    while let Some(n) = at.filter(|&n| doc.ty_of(n) != Some(def_ty)) {
                        at = doc.live(n).and_then(|x| x.parent);
                    }
                    match at {
                        Some(def) => self.machines_dirty.extend(self.owners.owners_of_body(def).iter().copied().filter(|&e| doc.ty_of(e) == Some(entity_ty))),
                        None => self.machines_full = true,
                    }
                }
                Some(ty) if ty == entity_ty => {
                    self.machines_dirty.insert(id);
                }
                None if inverse.iter().chain(ops).any(|op| matches!(op, Op::Create { id: c, ty, .. } if *c == id && mdef.contains(ty))) => self.machines_full = true,
                _ => {}
            }
            if let Some((owner, _)) = id.expanded_parts()
                && doc.ty_of(owner) == Some(entity_ty)
            {
                self.machines_dirty.insert(owner);
            }
        }
    }

    /// `root`'s runtime summary, made through a recording `Tree`, and the
    /// keys that re-make it.
    fn make_root_runtime(&mut self, root: NodeId) -> clocks::RootRuntime {
        let rec = structure::Recorder::default();
        let rt = clocks::root_runtime(Tree::of(&self.docs).recording(&rec), root);
        let mut keys = rec.into_inner();
        if !rt.compositions.is_empty() {
            // The run mode is read as a constant; a set notes its leaf.
            keys.push(structure::Key::Leaf(Leaf { node: root, path: "composition.run".parse().expect("declared leaf") }));
        }
        *self.owner_makers.runs_of.entry(root).or_insert(0) += 1;
        self.owner_makers.set_keys(root, keys);
        rt
    }

    /// Re-make the roots whose recorded reads were touched, and apply the
    /// difference to the owner index and the runtime systems.
    fn sync_owner_makers(&mut self) {
        if !self.owner_makers.init {
            return;
        }
        if self.owner_makers.roots_dirty {
            self.owner_makers.roots_dirty = false;
            let current: BTreeSet<NodeId> = Tree::of(&self.docs).roots().iter().copied().collect();
            let m = &mut self.owner_makers;
            m.dirty.extend(m.per_root.keys().copied().filter(|r| !current.contains(r)));
            m.dirty.extend(current.iter().copied().filter(|r| !m.per_root.contains_key(r)));
        }
        if self.owner_makers.dirty.is_empty() {
            return;
        }
        let dirty = std::mem::take(&mut self.owner_makers.dirty);
        let (mut old, mut new) = (clocks::RootRuntime::default(), clocks::RootRuntime::default());
        for root in dirty {
            if let Some(o) = self.owner_makers.per_root.remove(&root) {
                old.extend(&o);
            }
            if Tree::of(&self.docs).live(root).is_some_and(|n| n.parent.is_none()) {
                let rt = self.make_root_runtime(root);
                new.extend(&rt);
                self.owner_makers.per_root.insert(root, rt);
            } else {
                self.owner_makers.unindex(root);
            }
        }
        if old != new {
            let d = self.owner_index.apply(&old, &new);
            self.apply_owner_diff(d);
        }
    }

    /// What a change of the owner index asks of steps, queries, machines,
    /// clips and clocks.
    fn apply_owner_diff(&mut self, d: clocks::RuntimeDiff) {
        // What is shown or run may differ: demand is decided again too.
        self.gate_dirty |= d.gate;
        self.demand_dirty |= d.gate;
        for o in d.gone_owners {
            if let Some(k) = o.clock_key() {
                self.clocks.forget(k);
            }
            self.active_owners.remove(&o);
        }
        self.new_owners.extend(d.new_owners);
        if !d.reowned.is_empty() {
            let doc = Tree::of(&self.docs);
            let mut sub: Vec<NodeId> = Vec::new();
            for e in d.reowned.into_iter().filter(|&e| doc.is_live(e)) {
                sub.push(e);
                sub.extend(doc.descendants(e));
            }
            self.reactive.cells_for_nodes(&sub, &mut self.owner_dirty_cells);
        }
        let (mut steps_gone, mut queries_gone, mut machines_gone) = (Vec::new(), Vec::new(), Vec::new());
        for (n, o) in d.traces {
            match o {
                Some(o) if self.is_owner_active(o) => {
                    self.running_steps.0.insert(n);
                    clocks::trace_input_leaves(n).into_iter().for_each(|l| self.reactive.unwatch_leaf(l));
                }
                Some(_) => {
                    self.running_steps.0.remove(&n);
                    clocks::trace_input_leaves(n).into_iter().for_each(|l| self.reactive.watch_leaf(l));
                }
                None => {
                    self.running_steps.0.remove(&n);
                    clocks::trace_input_leaves(n).into_iter().for_each(|l| self.reactive.unwatch_leaf(l));
                    steps_gone.extend(self.steps.forget(n));
                }
            }
        }
        for (n, o) in d.accs {
            if o.is_some() {
                self.unseeded_accs.insert(n);
            }
            match o {
                Some(o) if self.is_owner_active(o) => {
                    self.running_steps.1.insert(n);
                }
                Some(_) => {
                    self.running_steps.1.remove(&n);
                }
                None => {
                    self.running_steps.1.remove(&n);
                    steps_gone.extend(self.steps.forget(n));
                }
            }
        }
        for q in d.queries_added {
            query::Queries::input_leaves(q).into_iter().for_each(|l| self.reactive.watch_leaf(l));
            self.touch_queries([q]);
        }
        for q in d.queries_gone {
            query::Queries::input_leaves(q).into_iter().for_each(|l| self.reactive.unwatch_leaf(l));
            queries_gone.extend(self.queries.forget(q));
            queries_gone.extend(self.programs.forget(q));
        }
        for (n, o) in d.entities {
            if o.is_some() {
                self.reactive.watch_node(n);
                self.machines_dirty.insert(n);
            } else {
                self.reactive.unwatch_node(n);
                self.machines_dirty.remove(&n);
                machines_gone.extend(self.machines.forget(n));
            }
        }
        if !d.clips.is_empty() {
            for clip in d.clips {
                let want = self.owner_index.clip_targets.contains_key(&clip) && self.demand.as_ref().is_none_or(|d| self.owner_index.clip_is_active(clip, d));
                if want {
                    self.running_clips.insert(clip);
                } else {
                    self.running_clips.remove(&clip);
                }
            }
            // A clip's targets may span other compositions now, whether or
            // not the running set changed.
            self.recompute_animated();
        }
        for (producer, gone) in [(ProducerId::STEPS, steps_gone), (ProducerId::QUERIES, queries_gone), (ProducerId::MACHINES, machines_gone)] {
            if !gone.is_empty() {
                self.reactive.publish_delta(Tree::of(&self.docs), producer, BTreeMap::new(), &gone);
            }
        }
    }

    /// Under the differential harness with `IRON_OWNER_CHECK=1`: the owner
    /// index kept per root matches one built from scratch.
    #[cfg(feature = "differential")]
    fn check_owner_index(&self) {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        // Before the first build (`rebuild_owners`) there is nothing to check.
        if !*ON.get_or_init(|| std::env::var_os("IRON_OWNER_CHECK").is_some()) || !self.owner_makers.init {
            return;
        }
        let doc = Tree::of(&self.docs);
        let mut all = clocks::RootRuntime::default();
        for &r in doc.roots() {
            all.extend(&clocks::root_runtime(doc, r));
        }
        let mut fresh = clocks::OwnerIndex::default();
        let _ = fresh.apply(&clocks::RootRuntime::default(), &all);
        assert!(self.owner_index.same_runtime(&fresh), "owner index kept per root differs from a fresh build:\nkept {:#?}\nfresh {:#?}", self.owner_index, fresh);
    }

    #[cfg(not(feature = "differential"))]
    fn check_owner_index(&self) {}

    /// Under the differential harness with `IRON_OWNER_CHECK=1`, once
    /// demand is decided and no edge change waits: demand is what a fresh
    /// decision gives, the resting cells are exactly the cells of the
    /// owners it leaves out, and no awake cell reads a resting one (council
    /// review of EN-8c: rest state kept by transitions drifted from it).
    /// Not in an edit plan's scratch, which keeps the store's demand
    /// without deciding it again (`EN-18b`).
    #[cfg(feature = "differential")]
    fn check_demand(&self) {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("IRON_OWNER_CHECK").is_some()) || self.planning || !self.owner_makers.init || self.demand_dirty || !self.to_place.is_empty() || !self.owner_dirty_cells.is_empty() {
            return;
        }
        let doc = Tree::of(&self.docs);
        let Some(demand) = &self.demand else {
            let (resting, _, _) = self.reactive.resting_state(Vec::new());
            assert!(resting.is_empty(), "nothing rests while everything is evaluated: {resting:?}");
            return;
        };
        let out: Vec<demand::Unit> = self.owner_index.all_units().filter(|o| !demand.contains(o)).collect();
        let (resting, expected, edges_pending) = self.reactive.resting_state(out.iter().flat_map(|&o| self.cells_of_owner(o)).filter(|&c| self.rests(c, demand)).collect());
        if edges_pending {
            return;
        }
        let fresh = self.decide_demand_fresh(doc);
        assert_eq!(demand, &fresh, "demand kept differs from a fresh decision");
        let awake: Vec<_> = expected.difference(&resting).collect();
        let woken: Vec<_> = resting.difference(&expected).collect();
        let what = |c: &&graph::CellId| match c {
            graph::CellId::Leaf(l) => format!("{l} {:?} owner {:?}", doc.leaf(l.node, l.path).map(|s| s.expr().is_some()), self.owner_index.owner_of(doc, l.node)),
            graph::CellId::Native(k) => format!("native {k:?}"),
        };
        assert!(awake.is_empty() && woken.is_empty(), "rest state differs from demand: awake outside demand {:?}, resting inside it {:?}", awake.iter().map(what).collect::<Vec<_>>(), woken.iter().map(what).collect::<Vec<_>>());
        // A rooted native (layout, repeats) of a resting page runs from what
        // its cells held when it rested; one of a page in demand never reads
        // a resting cell.
        let in_demand = |c: graph::CellId| self.owner_index.cell_units(doc, &self.reactive, c).iter().any(|u| demand.contains(u));
        let reads: Vec<_> = self.reactive.awake_reading_resting().into_iter().filter(|&(c, _, rooted)| !rooted || in_demand(c)).collect();
        assert!(reads.is_empty(), "awake cells read resting ones: {:?}", reads.iter().map(|(c, d, _)| (what(&c), what(&d))).collect::<Vec<_>>());
    }

    /// What of the graph is not as it should be (`Reactive::audit`).
    #[cfg(feature = "differential")]
    pub fn audit(&mut self) -> Vec<String> {
        self.reactive.audit(Tree::of(&self.docs))
    }

    #[cfg(not(feature = "differential"))]
    fn check_demand(&self) {}

    /// Incremental owner-level visibility & clock gate (`EN-8b`, replacing
    /// `Store::gate` + `Store::paused` + `Clocks::gated`).
    /// Runs in O(1) when nothing cross-owner or observer-related changed, and
    /// in O(|active| + |cross-owner edges| + |delta|) when active owners shift.
    fn sync_gate(&mut self, now: f64) {
        self.sync_owner_makers();
        let query_deps = self.reactive.take_query_dep_changed();
        if !query_deps.is_empty() {
            self.touch_queries(query_deps);
        }
        let cross_changed = self.sync_cross();
        let decide = cross_changed || self.gate_dirty || self.gate_mode_switched || !self.gate_initialized || !self.new_owners.is_empty();
        self.demand_dirty |= decide;
        self.reconcile_rest(decide);
        if self.gate_initialized && !self.gate_dirty && !self.gate_mode_switched && !cross_changed && self.new_owners.is_empty() {
            return;
        }
        self.clocks.decisions += 1;

        if self.observe_all {
            if self.gate_mode_switched || !self.gate_initialized {
                self.clocks.resume_all(now);
                self.running_steps = (
                    self.owner_index.trace_owner.keys().copied().collect(),
                    self.owner_index.acc_owner.keys().copied().collect(),
                );
                self.reactive.set_watched_leaves(self.owner_index.query_owner.keys().flat_map(|&q| query::Queries::input_leaves(q)).collect());
                self.active_owners.clear();
            }
            self.gate_dirty = false;
            self.gate_mode_switched = false;
            self.new_owners.clear();
            self.gate_initialized = true;
            return;
        }

        let observed = self.observed_compositions();
        let next_active = self.owner_index.compute_active(Tree::of(&self.docs), &observed, false);

        if self.gate_mode_switched || !self.gate_initialized {
            // One-time initialization when switching into partial observation (`observe_all == false`).
            for k in self.owner_index.all_clock_keys() {
                let is_active = next_active.contains(&demand::Unit::Composition(k)) || next_active.contains(&demand::Unit::Entity(k));
                if is_active {
                    self.clocks.resume(k, now);
                } else {
                    self.clocks.pause(k, now);
                }
            }
            self.running_steps.0.clear();
            self.running_steps.1.clear();
            for &o in &next_active {
                if let Some(ts) = self.owner_index.traces_by_owner.get(&o) {
                    self.running_steps.0.extend(ts.iter().copied());
                }
                if let Some(accs) = self.owner_index.accs_by_owner.get(&o) {
                    self.running_steps.1.extend(accs.iter().copied());
                }
            }
            let mut watched: BTreeSet<Leaf> = self.owner_index.query_owner.keys().flat_map(|&q| query::Queries::input_leaves(q)).collect();
            for (&t, &o) in &self.owner_index.trace_owner {
                if !next_active.contains(&o) {
                    watched.extend(clocks::trace_input_leaves(t));
                }
            }
            self.reactive.set_watched_leaves(watched);
            self.active_owners = next_active;
            self.gate_dirty = false;
            self.gate_mode_switched = false;
            self.new_owners.clear();
            self.gate_initialized = true;
            return;
        }

        // Incremental delta transition: touch ONLY owners that entered or left `active_owners`.
        let resumed: Vec<demand::Unit> = next_active.difference(&self.active_owners).copied().collect();
        let paused: Vec<demand::Unit> = self.active_owners.difference(&next_active).copied().collect();
        self.pending.entity_clocks_changed |= resumed.iter().chain(&paused).any(|o| matches!(o, demand::Unit::Entity(_)));
        let new_owners = std::mem::take(&mut self.new_owners);
        for o in new_owners {
            if !next_active.contains(&o)
                && let Some(k) = o.clock_key()
            {
                self.clocks.pause(k, now);
            }
        }

        for &o in &resumed {
            if let Some(k) = o.clock_key() {
                self.clocks.resume(k, now);
            }
            if let Some(ts) = self.owner_index.traces_by_owner.get(&o) {
                for &t in ts {
                    self.running_steps.0.insert(t);
                    for l in clocks::trace_input_leaves(t) {
                        self.reactive.unwatch_leaf(l);
                    }
                }
            }
            if let Some(accs) = self.owner_index.accs_by_owner.get(&o) {
                self.running_steps.1.extend(accs.iter().copied());
            }
            if let Some(es) = self.owner_index.entities_by_owner.get(&o) {
                self.machines_dirty.extend(es.iter().copied());
            }
        }
        for &o in &paused {
            if let Some(k) = o.clock_key() {
                self.clocks.pause(k, now);
            }
            if let Some(ts) = self.owner_index.traces_by_owner.get(&o) {
                for &t in ts {
                    self.running_steps.0.remove(&t);
                    for l in clocks::trace_input_leaves(t) {
                        self.reactive.watch_leaf(l);
                    }
                }
            }
            if let Some(accs) = self.owner_index.accs_by_owner.get(&o) {
                for a in accs {
                    self.running_steps.1.remove(a);
                }
            }
            if let Some(es) = self.owner_index.entities_by_owner.get(&o) {
                self.machines_dirty.extend(es.iter().copied());
            }
        }
        self.active_owners = next_active;
        self.gate_dirty = false;
    }

    /// How many times `advance`'s gate decided which clocks to pause, rather
    /// than reusing its last decision: a cost check (a frame that changes
    /// nothing the gate reads should not decide).
    pub fn gate_decisions(&self) -> u64 {
        self.clocks.decisions
    }

    /// Bring everything that runs on time to `now` (seconds, the host's
    /// clock; reactive-engine.md §10.2): layout glides, machines, traces and
    /// accumulators, queries, items entering and leaving, and the playhead
    /// while the clock plays, in that order. The accumulators of a
    /// composition no observer reaches hold still. Returns when to call
    /// again and what to redraw until then, the queries that became due,
    /// and whether anything changed.
    pub fn advance(&mut self, now: f64) -> Advanced {
        let _hot = work::hot();
        // What did not answer in the last frame says so.
        self.programs_frame(now);
        if self.say_programs(true) {
            self.settle(SettleMode::Live { clusters: true });
        }
        self.sync_gate(now);
        self.check_demand();
        // Time first, then what a text says at it: what runs reads both.
        let played = self.recorded(|s| s.advance_playheads(now));
        // Whatever it moves, and wherever that is drawn.
        let playing = !played.is_empty() || self.is_reading();
        self.advance_reading(now);
        let (moving, running, stepping, queries, entering) = self.recorded(|s| (s.advance_motion(now), s.advance_machines(now), s.advance_steps(now), s.advance_queries(now), s.advance_presence(now)));
        // What they read of resting cells is pulled, and they run again.
        let read = self.settle_reads();
        if read {
            self.settle(SettleMode::Live { clusters: true });
        }
        let waiting = self.pending_queries();
        self.programs.playing = playing || !moving.is_empty() || !running.is_empty() || !stepping.is_empty() || !entering.is_empty();
        let ticking: Vec<_> = self.programs.ticking().filter(|n| self.program_ticks(*n)).collect();
        let doc = Tree::of(&self.docs);
        let comp = |n: NodeId| composition::composition_of(doc, n);
        let mut live: BTreeSet<NodeId> = moving.iter().chain(&stepping).chain(&waiting).chain(&entering).chain(&ticking).filter_map(|&n| comp(n)).collect();
        // A machine is drawn where its entity is pictured.
        for r in &running {
            live.extend(doc.relations_to(r.entity).filter(|x| x.rel == RelKind::Figures).filter_map(|x| comp(x.from)));
        }
        // What the clips animate, while their pages' playheads move.
        for page in &played {
            live.extend(self.animated.get(page).into_iter().flatten().copied());
        }
        let (was_live, was_waiting) = std::mem::take(&mut self.advanced);
        // Anything moving keeps time going, whether or not it is drawn in a
        // composition (a trace at the root driving a shape in one; the
        // playhead with nothing animated). Unneeded cells stay at rest until
        // observed or pulled, tracked via epoch version stamps (`EN-8a`).
        let continuous = !moving.is_empty() || !running.is_empty() || !stepping.is_empty() || !entering.is_empty() || !ticking.is_empty() || playing;
        let active = continuous || !waiting.is_empty();
        // While frames come, all that is shown is in motion; when the next
        // one does, the host says.
        let continuous = continuous || self.queries.streams;
        let changed = active || read || !was_live.is_empty() || waiting != was_waiting;
        let next = active.then_some(now);
        self.advanced = (live.clone(), waiting);
        Advanced { wake: Wake { next, live, continuous }, queries, changed }
    }

    /// The playhead players (timeline.md §4.1, `EN-20`): while a page's
    /// clock plays and the page runs (shown, or run mode always), move its
    /// `t` by the host time since the last advance times `rate`, wrapping
    /// between `loop_in` and `loop_out` when they differ and stopping at the
    /// end of its last clip otherwise. A hidden page's playhead holds, so
    /// its clips resume where they left off. The pages that played.
    fn advance_playheads(&mut self, now: f64) -> Vec<NodeId> {
        let dt = now - self.advanced_at.replace(now).unwrap_or(now);
        let mut played = Vec::new();
        let clocks = if self.observe_all || !self.gate_initialized {
            self.clocks()
        } else {
            self.active_owners.iter().filter_map(|&u| {
                let demand::Unit::Composition(page) = u else { return None };
                Some((self.clock_of(page)?, page))
            }).collect()
        };
        for (clock, page) in clocks {
            let field = |s: &Self, f: &str| s.resolved(clock, clock_path(f));
            if field(self, "playing") != Some(Value::Bool(true)) {
                continue;
            }
            let doc = Tree::of(&self.docs);
            if !self.observe_all && self.gate_initialized && (self.clocks.held(doc, &self.owner_index, page) || !self.is_owner_active(demand::Unit::Composition(page))) {
                continue;
            }
            let number = |s: &Self, f: &str| field(s, f).and_then(|v| v.as_f64()).unwrap_or(0.0);
            let (rate, lo, hi) = (number(self, "rate"), number(self, "loop_in"), number(self, "loop_out"));
            let mut t = self.playhead(page) + dt * rate;
            let mut stop = false;
            if hi > lo {
                if t >= hi {
                    t = lo + (t - hi) % (hi - lo);
                }
            } else {
                let end = match self.clips_end.get(&page) {
                    Some(&e) => e,
                    None => {
                        let e = timeline_view::clips_end(self, page);
                        self.clips_end.insert(page, e);
                        e
                    }
                };
                if t >= end {
                    t = end;
                    stop = true;
                }
            }
            if self.time_is_read(page) {
                self.try_time(page, t, true);
                if stop {
                    self.play_read(page, false, None);
                }
                played.push(page);
                continue;
            }
            self.move_playhead(page, t);
            if stop {
                let _ = self.session_ops(vec![Op::Set { id: clock, path: clock_path("playing"), slot: Slot::Const(Value::Bool(false)) }]);
            }
            played.push(page);
        }
        played
    }

    /// Advance the transitions in flight to `now` (seconds, the host's
    /// clock) and publish where they have got to. Returns the nodes that
    /// moved, so the host renders them; empty when nothing is in flight.
    pub fn advance_motion(&mut self, now: f64) -> Vec<NodeId> {
        self.motion.clock = now;
        let mut moving = self.advance_presentation();
        moving.extend(self.reactive.glide_to(Tree::of(&self.docs), now));
        moving
    }

    /// The theme colour tokens resolve for: `dark` or light (the host's,
    /// as its canvas is drawn). Everything using a token redraws.
    pub fn set_theme(&mut self, dark: bool) {
        if self.dark != dark {
            self.program_event();
            self.dark = dark;
            self.resolve_theme();
            self.settle(SettleMode::Flush);
        }
    }

    pub fn dark(&self) -> bool {
        self.dark
    }

    /// Whether a layout change is still easing to where it lands: a picture
    /// taken now would show the page between two layouts.
    pub fn gliding(&self) -> bool {
        self.reactive.gliding()
    }

    /// Stage 2 recorded-read theme maker (EN-7): recomputes theme token leaves
    /// and light/dark tables only when token keys are touched; pure `set_theme`
    /// toggles publish the cached table in O(|tokens|) without scanning roots.
    fn sync_theme_maker(&mut self) -> Vec<String> {
        if !self.theme_maker.init {
            self.theme_maker.init = true;
            self.theme_maker.dirty = true;
        }
        if !self.theme_maker.dirty && self.theme_maker.dark == Some(self.dark) {
            return Vec::new();
        }
        let mut changed = BTreeSet::new();
        if self.theme_maker.dirty {
            self.theme_maker.dirty = false;
            let rec = structure::Recorder::default();
            let (next_tokens, light, dark_colors) = palette::tokens_and_themes(Tree::of(&self.docs).recording(&rec));
            self.theme_maker.keys = rec.into_inner().into_iter().collect();
            for (name, leaf) in &self.theme_maker.tokens {
                if next_tokens.get(name) != Some(leaf) {
                    changed.insert(name.clone());
                }
            }
            for (name, leaf) in &next_tokens {
                if self.theme_maker.tokens.get(name) != Some(leaf) {
                    changed.insert(name.clone());
                }
            }
            self.theme_maker.tokens = next_tokens;
            self.theme_maker.light = light;
            self.theme_maker.dark_colors = dark_colors;
        }
        self.theme_maker.dark = Some(self.dark);
        let colors = if self.dark {
            &self.theme_maker.dark_colors
        } else {
            &self.theme_maker.light
        };
        if *colors != self.reactive.published_by(ProducerId::THEME) {
            let colors = colors.clone();
            self.reactive.publish(Tree::of(&self.docs), ProducerId::THEME, colors);
        }
        changed.into_iter().collect()
    }

    fn resolve_theme(&mut self) {
        let _ = self.sync_theme_maker();
    }

    /// Lay a container out in a previewed order, or stop (`None`): the
    /// gap a dragged item would land in opens by ordinary layout.
    pub fn set_layout_preview(&mut self, preview: Option<layout::Preview>) {
        if self.layout_preview != preview {
            self.program_event();
            self.layout_preview = preview;
            if let Some(g) = self.reactive.glide.as_mut() {
                g.floating = self.layout_preview.as_ref().and_then(|p| p.floating).map(|(n, _)| n);
            }
            let value = self.layout_preview.clone().map(|p| std::sync::Arc::new(p) as std::sync::Arc<dyn std::any::Any + Send + Sync>);
            self.reactive.set_input(Tree::of(&self.docs), graph::InputKey::LayoutPreview, value);
            self.settle(SettleMode::Flush);
        }
    }

    pub fn layout_preview(&self) -> Option<&layout::Preview> {
        self.layout_preview.as_ref()
    }

    /// The contexts this document's nodes resolve against
    /// (plans/specs/contexts.md): the built-in library, with the document's
    /// own `context` nodes merged over it (`resolve_contexts`).
    pub fn contexts(&self) -> &contexts::Library {
        match &self.contexts {
            Some((_, lib)) => lib,
            None => contexts::Library::builtin(),
        }
    }

    /// Where a table's cells fell, as of the last layout (`table::Grid`).
    pub fn table_grid(&self, table: NodeId) -> Option<&table::Grid> {
        // The layout native of the structural root holding it.
        let doc = Tree::of(&self.docs);
        let mut at = Some(table);
        while let Some(x) = at {
            if let Some(g) = self.reactive.native_extra(graph::NativeKey::Layout(x)).and_then(|e| e.downcast_ref::<BTreeMap<NodeId, table::Grid>>()).and_then(|m| m.get(&table)) {
                return Some(g);
            }
            at = doc.live(x).and_then(|l| l.parent);
        }
        None
    }

    /// Stage 2 per-root across/through network makers (engine.md §3.6, EN-2c).
    /// Only dirty top-level roots re-run `port::root_network`; when any root's
    /// `RootNetwork` changes, islands are assembled and diffed into
    /// `NativeKey::Island(_)` cells in one `set_natives` batch.
    fn sync_network_makers(&mut self, run: bool) {
        if !self.network_makers.init {
            self.network_makers.init = true;
            self.network_makers.roots_dirty = true;
        }
        if !self.network_makers.roots_dirty && self.network_makers.dirty.is_empty() {
            return;
        }
        let mut changed = false;
        if self.network_makers.roots_dirty {
            self.network_makers.roots_dirty = false;
            let current: BTreeSet<NodeId> = Tree::of(&self.docs).roots().iter().copied().collect();
            let removed: Vec<NodeId> = self.network_makers.per_root.keys().copied().filter(|r| !current.contains(r)).collect();
            for r in removed {
                self.network_makers.unindex(r);
                self.network_makers.dirty.remove(&r);
                if let Some(old) = self.network_makers.per_root.remove(&r)
                    && !old.is_empty()
                {
                    changed = true;
                }
            }
            for &r in &current {
                if !self.network_makers.per_root.contains_key(&r) {
                    self.network_makers.dirty.insert(r);
                }
            }
        }
        let dirty = std::mem::take(&mut self.network_makers.dirty);
        for root in dirty {
            if !Tree::of(&self.docs).is_live(root) || Tree::of(&self.docs).live(root).and_then(|n| n.parent).is_some() {
                self.network_makers.unindex(root);
                if let Some(old) = self.network_makers.per_root.remove(&root)
                    && !old.is_empty()
                {
                    changed = true;
                }
                continue;
            }
            *self.network_makers.runs_of.entry(root).or_insert(0) += 1;
            let rec = structure::Recorder::default();
            let rn = {
                let cx = MakerCx::new(Tree::of(&self.docs), &rec, self.contexts());
                port::root_network(&cx, root)
            };
            self.network_makers.set_keys(root, rec.into_inner());
            if self.network_makers.per_root.get(&root) != Some(&rn) {
                changed = true;
                self.network_makers.per_root.insert(root, rn);
            }
        }
        if !changed {
            return;
        }
        let net = port::assemble_network(&self.network_makers.per_root);
        let want: BTreeMap<graph::NativeKey, port::IslandNative> = net.island_natives().into_iter().collect();
        let mut batch: Vec<(graph::NativeKey, Option<(std::sync::Arc<dyn graph::Native>, bool)>)> = Vec::new();
        for k in self.reactive.native_keys() {
            if matches!(k, graph::NativeKey::Island(_)) && !want.contains_key(&k) {
                batch.push((k, None));
            }
        }
        for (k, island) in want {
            let same = self.reactive.native(k).and_then(|n| n.as_any().downcast_ref::<port::IslandNative>()) == Some(&island);
            // Not rooted: a circuit's values are derived, never saved, so
            // its page sleeps when hidden and the island catches up when the
            // page is shown (the user, 2026-11-28: every page off screen
            // sleeps). One spanning pages is awake while any of them is.
            if !same {
                batch.push((k, Some((std::sync::Arc::new(island), false))));
            }
        }
        if !batch.is_empty() {
            self.reactive.set_natives(Tree::of(&self.docs), batch, run);
        }
    }

    /// Compute one top-level root's derived connection signals and anchor
    /// bindings through `MakerCx` (Stage 2, EN-2c).
    /// A root's derived bindings, shared with the graph's cells: an
    /// expression equal to one in `old` keeps `old`'s allocation (`EN-17`).
    fn make_derived_root(cx: &MakerCx<'_>, root: NodeId, old: Option<&BTreeMap<Leaf, std::sync::Arc<Expr>>>) -> BTreeMap<Leaf, std::sync::Arc<Expr>> {
        let doc = cx.tree();
        let mut out = anchor::derived_in(doc, root);
        for (l, e) in port::derived_signals_in(doc, root) {
            out.insert(l, e);
        }
        out.into_iter()
            .map(|(l, e)| match old.and_then(|o| o.get(&l)).filter(|o| ***o == e) {
                Some(o) => (l, o.clone()),
                None => (l, std::sync::Arc::new(e)),
            })
            .collect()
    }

    /// Seed `derived_makers` and `reactive.derived` for all initial roots
    /// before `Reactive::rebuild` on initial load (EN-2c).
    fn init_derived_makers(&mut self) {
        self.derived_makers.init = true;
        self.derived_makers.roots_dirty = false;
        self.derived_makers.dirty.clear();
        let roots: Vec<NodeId> = Tree::of(&self.docs).roots().to_vec();
        let mut all = BTreeMap::new();
        for root in roots {
            *self.derived_makers.runs_of.entry(root).or_insert(0) += 1;
            let rec = structure::Recorder::default();
            let map = {
                let cx = MakerCx::new(Tree::of(&self.docs), &rec, self.contexts());
                Self::make_derived_root(&cx, root, None)
            };
            self.derived_makers.set_keys(root, rec.into_inner());
            all.extend(map.iter().map(|(l, e)| (*l, e.clone())));
            self.derived_makers.per_root.insert(root, map);
        }
        self.reactive.set_initial_derived(all);
    }

    /// Reconcile per-root derived connection signals and anchor bindings
    /// (Stage 2, engine.md §3.6, EN-2c). Only dirty top-level roots re-run;
    /// changed leaves are applied to `Reactive::sync_derived`.
    fn sync_derived_makers(&mut self, run: bool) {
        if !self.derived_makers.init {
            self.derived_makers.init = true;
            self.derived_makers.roots_dirty = true;
        }
        if !self.derived_makers.roots_dirty && self.derived_makers.dirty.is_empty() {
            return;
        }
        let mut touched: BTreeSet<Leaf> = BTreeSet::new();
        if self.derived_makers.roots_dirty {
            self.derived_makers.roots_dirty = false;
            let current: BTreeSet<NodeId> = Tree::of(&self.docs).roots().iter().copied().collect();
            let removed: Vec<NodeId> = self.derived_makers.per_root.keys().copied().filter(|r| !current.contains(r)).collect();
            for r in removed {
                self.derived_makers.unindex(r);
                self.derived_makers.dirty.remove(&r);
                if let Some(old) = self.derived_makers.per_root.remove(&r) {
                    touched.extend(old.keys().copied());
                }
            }
            for &r in &current {
                if !self.derived_makers.per_root.contains_key(&r) {
                    self.derived_makers.dirty.insert(r);
                }
            }
        }
        let dirty = std::mem::take(&mut self.derived_makers.dirty);
        for root in dirty {
            if !Tree::of(&self.docs).is_live(root) || Tree::of(&self.docs).live(root).and_then(|n| n.parent).is_some() {
                self.derived_makers.unindex(root);
                if let Some(old) = self.derived_makers.per_root.remove(&root) {
                    touched.extend(old.keys().copied());
                }
                continue;
            }
            *self.derived_makers.runs_of.entry(root).or_insert(0) += 1;
            let rec = structure::Recorder::default();
            let next = {
                let cx = MakerCx::new(Tree::of(&self.docs), &rec, self.contexts());
                Self::make_derived_root(&cx, root, self.derived_makers.per_root.get(&root))
            };
            self.derived_makers.set_keys(root, rec.into_inner());
            if let Some(old) = self.derived_makers.per_root.get(&root) {
                for (l, e) in old {
                    if next.get(l) != Some(e) {
                        touched.insert(*l);
                    }
                }
                for (l, e) in &next {
                    if old.get(l) != Some(e) {
                        touched.insert(*l);
                    }
                }
            } else {
                touched.extend(next.keys().copied());
            }
            self.derived_makers.per_root.insert(root, next);
        }
        if touched.is_empty() {
            return;
        }
        let diff: Vec<(Leaf, Option<std::sync::Arc<Expr>>)> = touched
            .into_iter()
            .map(|leaf| {
                let want = self.derived_makers.per_root.values().find_map(|m| m.get(&leaf).cloned());
                (leaf, want)
            })
            .collect();
        self.reactive.sync_derived(Tree::of(&self.docs), diff, &self.theme_maker.tokens, run);
    }

    /// How many times top-level `root`'s layout maker has run (for locality
    /// tests in EN-2a).
    #[doc(hidden)]
    pub fn layout_maker_runs(&self, root: NodeId) -> u64 {
        self.layout_makers.runs_of.get(&root).copied().unwrap_or(0)
    }

    /// Reconcile per-root layout and pins natives for every dirty top-level
    /// root (Stage 2, engine.md §3.3, EN-2a). Each dirty root runs
    /// `layout::make_root` through `MakerCx`, recording its `structure::Key`
    /// set so future edits only re-run roots whose read keys were touched.
    fn sync_layout_makers(&mut self, run: bool) {
        if !self.layout_makers.init {
            self.layout_makers.init = true;
            self.layout_makers.roots_dirty = true;
        }
        if !self.layout_makers.roots_dirty && self.layout_makers.dirty.is_empty() {
            return;
        }
        let mut dropped: BTreeSet<graph::NativeKey> = BTreeSet::new();
        if self.layout_makers.roots_dirty {
            self.layout_makers.roots_dirty = false;
            let current: BTreeSet<NodeId> = Tree::of(&self.docs).roots().iter().copied().collect();
            let removed: Vec<NodeId> = self.layout_makers.per_root.keys().copied().filter(|r| !current.contains(r)).collect();
            for r in removed {
                self.layout_makers.unindex(r);
                self.layout_makers.dirty.remove(&r);
                if let Some(old) = self.layout_makers.per_root.remove(&r) {
                    dropped.extend(old);
                }
            }
            for &r in &current {
                if !self.layout_makers.per_root.contains_key(&r) {
                    self.layout_makers.dirty.insert(r);
                }
            }
        }
        let dirty = std::mem::take(&mut self.layout_makers.dirty);
        let mut wanted: BTreeMap<graph::NativeKey, layout::LayoutRule> = BTreeMap::new();
        for root in dirty {
            if !Tree::of(&self.docs).is_live(root) || Tree::of(&self.docs).live(root).and_then(|n| n.parent).is_some() {
                // No longer a live top-level root (already dropped above if removed).
                self.layout_makers.unindex(root);
                if let Some(old) = self.layout_makers.per_root.remove(&root) {
                    dropped.extend(old);
                }
                continue;
            }
            *self.layout_makers.runs_of.entry(root).or_insert(0) += 1;
            let rec = structure::Recorder::default();
            let want = {
                let cx = MakerCx::new(Tree::of(&self.docs), &rec, self.contexts());
                layout::make_root(&cx, root)
            };
            self.layout_makers.set_keys(root, rec.into_inner());
            if let Some(old) = self.layout_makers.per_root.get(&root) {
                for &k in old {
                    if !want.contains_key(&k) {
                        dropped.insert(k);
                    }
                }
            }
            let keys: Vec<graph::NativeKey> = want.keys().copied().collect();
            self.layout_makers.per_root.insert(root, keys);
            wanted.extend(want);
        }
        // Rooted, so a hidden composition stays laid out: an unrun native
        // claims nothing, so a host could take a placement first, and a
        // capture draws what no observer shows (handoff §4.10, RE-5.6).
        let mut batch: Vec<(graph::NativeKey, Option<(std::sync::Arc<dyn graph::Native>, bool)>)> = Vec::new();
        let mut rebuilt: Vec<NodeId> = Vec::new();
        for (k, rule) in wanted {
            let transferred = dropped.remove(&k);
            if !rule.same_as(self.reactive.native(k)) {
                if let graph::NativeKey::Layout(r) = k {
                    rebuilt.push(r);
                }
                batch.push((k, Some((rule.into_arc(), true))));
            } else if transferred
                && let graph::NativeKey::Layout(r) = k
            {
                rebuilt.push(r);
            }
        }
        for k in dropped {
            if let graph::NativeKey::Layout(r) = k {
                rebuilt.push(r);
            }
            batch.push((k, None));
        }
        if !batch.is_empty() {
            self.reactive.set_natives(Tree::of(&self.docs), batch, run);
        }
        self.glide_specs_of(&rebuilt);
    }

    /// Discover drawn repeats and conditionals under top-level `root` through
    /// `MakerCx` (Stage 2, EN-7; replaces `update_drawn`/`ensure_drawn`).
    fn make_repeats_root(cx: &MakerCx<'_>, root: NodeId) -> BTreeSet<NodeId> {
        let doc = cx.tree();
        if doc.ty_of(root).is_some_and(|t| t.name() == "library") {
            return BTreeSet::new();
        }
        let mut out = BTreeSet::new();
        for kind in [FacetKind::Repeat, FacetKind::When] {
            for g in doc.nodes_with_in(root, kind) {
                if doc.is_live(g)
                    && doc.ty_of(g).is_some_and(|t| t.name() == "group")
                    && !expand::in_repeat_template(doc, g)
                {
                    out.insert(g);
                }
            }
        }
        out
    }

    /// Reconcile per-root drawn repeat/conditional `RepeatNative` cells
    /// (Stage 2, engine.md §3.6, EN-7).
    fn sync_repeat_makers(&mut self, run: bool) {
        if !self.repeat_makers.init {
            self.repeat_makers.init = true;
            self.repeat_makers.roots_dirty = true;
        }
        if !self.repeat_makers.roots_dirty && self.repeat_makers.dirty.is_empty() {
            return;
        }
        let mut add: BTreeSet<NodeId> = BTreeSet::new();
        let mut remove: BTreeSet<NodeId> = BTreeSet::new();
        if self.repeat_makers.roots_dirty {
            self.repeat_makers.roots_dirty = false;
            let current: BTreeSet<NodeId> = Tree::of(&self.docs).roots().iter().copied().collect();
            let gone: Vec<NodeId> = self.repeat_makers.per_root.keys().copied().filter(|r| !current.contains(r)).collect();
            for r in gone {
                self.repeat_makers.unindex(r);
                self.repeat_makers.dirty.remove(&r);
                if let Some(old) = self.repeat_makers.per_root.remove(&r) {
                    remove.extend(old);
                }
            }
            for &r in &current {
                if !self.repeat_makers.per_root.contains_key(&r) {
                    self.repeat_makers.dirty.insert(r);
                }
            }
        }
        let dirty = std::mem::take(&mut self.repeat_makers.dirty);
        for root in dirty {
            if !Tree::of(&self.docs).is_live(root) || Tree::of(&self.docs).parent_of(root).is_some() {
                self.repeat_makers.unindex(root);
                if let Some(old) = self.repeat_makers.per_root.remove(&root) {
                    remove.extend(old);
                }
                continue;
            }
            *self.repeat_makers.runs_of.entry(root).or_insert(0) += 1;
            let rec = structure::Recorder::default();
            let next = {
                let cx = MakerCx::new(Tree::of(&self.docs), &rec, self.contexts());
                Self::make_repeats_root(&cx, root)
            };
            self.repeat_makers.set_keys(root, rec.into_inner());
            if let Some(old) = self.repeat_makers.per_root.get(&root) {
                for &r in old {
                    if !next.contains(&r) {
                        remove.insert(r);
                    }
                }
                for &r in &next {
                    if !old.contains(&r) {
                        add.insert(r);
                    }
                }
            } else {
                add.extend(next.iter().copied());
            }
            self.repeat_makers.per_root.insert(root, next);
        }
        // A repeat that moved from one root to another stays live.
        remove.retain(|r| !add.contains(r));
        self.repeat_dirty.extend(add.iter().copied());
        self.repeat_dirty.extend(remove.iter().copied());
        if add.is_empty() && remove.is_empty() {
            return;
        }
        let mut batch: Vec<(graph::NativeKey, Option<(std::sync::Arc<dyn graph::Native>, bool)>)> = Vec::new();
        for r in remove {
            let k = graph::NativeKey::Repeat(r);
            if self.reactive.native(k).is_some() {
                batch.push((k, None));
            }
        }
        for r in add {
            let k = graph::NativeKey::Repeat(r);
            if self.reactive.native(k).is_none() {
                batch.push((k, Some((std::sync::Arc::new(RepeatNative::new(r)), true))));
            }
        }
        if !batch.is_empty() {
            self.reactive.set_natives(Tree::of(&self.docs), batch, run);
        }
    }

    /// The structure oracle (engine.md §3.3, EN-2a):
    /// 1. Every top-level root's live layout and pins natives must equal what
    ///    a fresh `layout::make_root` produces (catching any missed maker key).
    /// 2. Every up-to-date `Layout` and `Pins` native, re-run from the store
    ///    as it is now, must match its claims and table grids (catching any
    ///    missed cell key). Skipped mid-glide, when claims are eased.
    #[cfg(feature = "structure-oracle")]
    pub(crate) fn check_keyed_layouts(&self) -> Result<(), String> {
        if self.reactive.gliding() {
            return Ok(());
        }
        let doc = Tree::of(&self.docs);
        let mut expected: BTreeMap<graph::NativeKey, layout::LayoutRule> = BTreeMap::new();
        for &root in doc.roots() {
            let rec = structure::Recorder::default();
            let cx = MakerCx::new(doc, &rec, self.contexts());
            expected.extend(layout::make_root(&cx, root));
        }
        for k in self.reactive.native_keys() {
            if matches!(k, graph::NativeKey::Layout(_) | graph::NativeKey::Pins(_)) && !expected.contains_key(&k) {
                return Err(format!("stale layout/pins native {k:?} still present"));
            }
        }
        for (k, rule) in expected {
            let Some(native) = self.reactive.native(k) else {
                return Err(format!("layout/pins native {k:?} is missing"));
            };
            if !rule.same_as(Some(native)) {
                return Err(format!("layout/pins native {k:?} differs from fresh make_root"));
            }
            if !native.keyed() || !self.reactive.native_current(k) {
                continue;
            }
            match rule {
                layout::LayoutRule::Layout(ln) => {
                    let root = match k {
                        graph::NativeKey::Layout(r) => r,
                        _ => unreachable!(),
                    };
                    let (mut values, grids) = layout::lay_out(self, root);
                    if !ln.uses().is_empty() {
                        values.extend(layout::constrained_of(self, ln.uses()));
                    }
                    let filtered: BTreeMap<Leaf, Value> = values.into_iter().filter(|(l, _)| native.outputs().contains(l)).collect();
                    for (leaf, v) in &filtered {
                        let kept = self.reactive.signal(*leaf).filter(|s| s.producer == ProducerId::LAYOUT).map(|s| s.value);
                        let same = match (&kept, v) {
                            (Some(Value::Number(a)), Value::Number(b)) => (a - b).abs() < 1e-9,
                            (Some(a), b) => a == b,
                            (None, _) => false,
                        };
                        if !same {
                            return Err(format!("layout of {root}: {leaf} is {kept:?}, laid out again {v:?}"));
                        }
                    }
                    if let Some(extra) = self.reactive.claims_of(k).into_iter().find(|l| !filtered.contains_key(l)) {
                        return Err(format!("layout of {root} claims {extra}, which laying out again does not place"));
                    }
                    let kept = self.reactive.native_extra_of(k).and_then(|e| e.downcast_ref::<BTreeMap<NodeId, table::Grid>>());
                    if kept.map_or(!grids.is_empty(), |g| *g != grids) {
                        return Err(format!("layout of {root}: its tables' grids differ laid out again"));
                    }
                }
                layout::LayoutRule::Pins(pn) => {
                    let filtered: BTreeMap<Leaf, Value> = layout::constrained_of(self, pn.uses()).into_iter().filter(|(l, _)| native.outputs().contains(l)).collect();
                    for (leaf, v) in &filtered {
                        let kept = self.reactive.signal(*leaf).filter(|s| s.producer == ProducerId::LAYOUT).map(|s| s.value);
                        let same = match (&kept, v) {
                            (Some(Value::Number(a)), Value::Number(b)) => (a - b).abs() < 1e-9,
                            (Some(a), b) => a == b,
                            (None, _) => false,
                        };
                        if !same {
                            return Err(format!("pins {k:?}: {leaf} is {kept:?}, recomputed {v:?}"));
                        }
                    }
                    if let Some(extra) = self.reactive.claims_of(k).into_iter().find(|l| !filtered.contains_key(l)) {
                        return Err(format!("pins {k:?} claims {extra}, which recomputing does not place"));
                    }
                }
            }
        }
        Ok(())
    }

    /// The per-family structure oracle for constraints and contexts (engine.md
    /// §6, EN-2b):
    /// 1. The cached contexts library matches a fresh scan of `context` nodes.
    /// 2. Live `NativeKey::Component(_)` natives match fresh `root_candidates` +
    ///    `partition_candidates`.
    /// 3. `self.clusters` matches fresh `solve::clusters` (catching any missed
    ///    key in `ComponentNative`, `ContextMaker`, or `ConstraintMakers`).
    /// 4. Every up-to-date `ClusterNative` matches fresh `solve::violated`.
    #[cfg(feature = "structure-oracle")]
    pub(crate) fn check_keyed_constraints(&self) -> Result<(), String> {
        let doc = Tree::of(&self.docs);
        let ctx_ty = TypeId::lookup("context").expect("registered");
        let mut markups: Vec<(NodeId, String)> = doc
            .nodes_of_type(ctx_ty)
            .filter(|&n| doc.is_live(n))
            .filter_map(|n| Some((n, doc.get::<facet::ContextDef>(n)?.markup.constant()?.as_str()?.to_owned())))
            .collect();
        markups.sort_by_key(|(id, _)| *id);
        let kept_markups = self.contexts.as_ref().map(|(m, _)| m.as_slice()).unwrap_or(&[]);
        if kept_markups != markups.as_slice() {
            return Err(format!("contexts library stale: kept {kept_markups:?}, fresh {markups:?}"));
        }

        let mut per_root = Vec::new();
        for &root in doc.roots() {
            let rec = structure::Recorder::default();
            let cx = MakerCx::new(doc, &rec, self.contexts());
            per_root.push(solve::root_candidates(&cx, root));
        }
        let expected_comps = solve::partition_candidates(&per_root);
        for k in self.reactive.native_keys() {
            if let graph::NativeKey::Component(id) = k
                && !expected_comps.contains_key(&id)
            {
                return Err(format!("stale constraint component native {k:?} still present"));
            }
        }
        for (id, comp) in expected_comps {
            let k = graph::NativeKey::Component(id);
            let Some(native) = self.reactive.native(k) else {
                return Err(format!("constraint component native {k:?} is missing"));
            };
            if native.as_any().downcast_ref::<solve::ComponentNative>() != Some(&comp) {
                return Err(format!("constraint component native {k:?} differs from fresh partition"));
            }
        }

        let fresh = solve::clusters(doc, &self.reactive, self.contexts());
        if fresh != self.clusters {
            return Err(format!(
                "clusters differ from fresh grouping:\n kept {:?} (problems {:?})\n fresh {:?} (problems {:?})",
                self.clusters.list.iter().map(|c| (c.id, &c.nodes)).collect::<Vec<_>>(),
                self.clusters.problems,
                fresh.list.iter().map(|c| (c.id, &c.nodes)).collect::<Vec<_>>(),
                fresh.problems,
            ));
        }

        if !self.reactive.gliding() {
            for c in self.clusters.list.iter().filter(|c| !self.clusters.failed.contains(&c.key())) {
                let k = graph::NativeKey::Cluster(c.key());
                let Some(native) = self.reactive.native(k) else {
                    return Err(format!("cluster watcher {k:?} is missing"));
                };
                if !native.keyed() || !self.reactive.native_current(k) {
                    continue;
                }
                let kept = self.reactive.native_extra_of(k).and_then(|e| e.downcast_ref::<solve::Violated>()).map(|v| v.0.as_slice()).unwrap_or(&[]);
                let fresh_v = solve::violated(doc, &|l| self.reactive.settled(doc, l), c);
                let same = kept.len() == fresh_v.len() && kept.iter().zip(&fresh_v).all(|((a, ra), (b, rb))| a == b && ((ra.is_infinite() && rb.is_infinite()) || (ra - rb).abs() < 1e-6));
                if !same {
                    return Err(format!("cluster watcher {k:?} violated differs: kept {kept:?}, fresh {fresh_v:?}"));
                }
            }
        }
        Ok(())
    }

    /// The per-family structure oracle for the port network and derived
    /// bindings (engine.md §6, EN-2c):
    /// 1. Live `NativeKey::Island(_)` natives match fresh `port::network(doc).island_natives()`.
    /// 2. `self.reactive.derived_bindings()` matches fresh
    ///    `port::derived_signals(doc) + anchor::positions + anchor::followers`.
    #[cfg(feature = "structure-oracle")]
    pub(crate) fn check_keyed_network(&self) -> Result<(), String> {
        let doc = Tree::of(&self.docs);
        let expected_islands: BTreeMap<graph::NativeKey, port::IslandNative> = port::network(doc).island_natives().into_iter().collect();
        for k in self.reactive.native_keys() {
            if matches!(k, graph::NativeKey::Island(_)) && !expected_islands.contains_key(&k) {
                return Err(format!("stale network island native {k:?} still present"));
            }
        }
        for (k, island) in expected_islands {
            let Some(native) = self.reactive.native(k) else {
                return Err(format!("network island native {k:?} is missing"));
            };
            if native.as_any().downcast_ref::<port::IslandNative>() != Some(&island) {
                return Err(format!("network island native {k:?} differs from fresh port::network"));
            }
        }

        let anchors = anchor::anchors(doc);
        let mut expected_derived: BTreeMap<Leaf, Expr> = port::derived_signals(doc).into_iter().collect();
        expected_derived.extend(anchors.iter().flat_map(|&a| anchor::positions(doc, a)));
        expected_derived.extend(anchor::followers(doc, &anchors));
        let kept: BTreeMap<Leaf, Expr> = self.reactive.derived_bindings().iter().map(|(l, e)| (*l, (**e).clone())).collect();
        if kept != expected_derived {
            return Err(format!(
                "derived bindings differ from fresh derivation:\n kept {:?}\n fresh {:?}",
                kept.keys().collect::<Vec<_>>(),
                expected_derived.keys().collect::<Vec<_>>(),
            ));
        }
        Ok(())
    }

    /// Single Stage 2 -> Stage 3 recorded-read sync (engine.md §3.2, §3.3, EN-7):
    /// consumes touched `structure::Key`s from `Docs`, reconciles all Stage 2
    /// makers (theme, contexts, layout, constraints, network, derived bindings,
    /// repeats), forgets waiting producer requests on deleted nodes, and runs
    /// `Reactive::sync_from_keys` to update bindings, `@name` providers,
    /// boundary checks, keyed natives, and value readers in one pass.
    /// Returns whether any structural or clip key was touched (for `resample`).
    fn sync_touched(&mut self, mark_session: bool) -> bool {
        let (unconsumed_ak, unconsumed_dk) = self.docs.drain_view_touched();
        if !unconsumed_ak.is_empty() || !unconsumed_dk.is_empty() {
            self.owners.note_touched(&unconsumed_ak, &unconsumed_dk);
        }
        let keys = self.docs.take_touched();
        // A shape's copy that is another now, or has an override more or less.
        if !self.programs.places.is_empty() {
            for k in &keys {
                if let structure::Key::Node(n) | structure::Key::Facet(n, _) | structure::Key::FacetSet(n) | structure::Key::Leaf(Leaf { node: n, .. }) = k
                    && let Some((scope, _)) = n.expanded_parts()
                {
                    self.programs.places.touch(scope);
                }
            }
        }
        let clip_ty = TypeId::lookup("clip").expect("registered");
        let key_ty = TypeId::lookup("key").expect("registered");
        let doc = Tree::of(&self.docs);
        let clip_or_structure = keys.iter().any(|k| match k {
            structure::Key::Leaf(l) => matches!(l.path.facet, FacetKind::Clip | FacetKind::Key | FacetKind::Timing | FacetKind::Track),
            structure::Key::Facet(_, f) => matches!(f, FacetKind::Clip | FacetKind::Key | FacetKind::Timing | FacetKind::Track),
            structure::Key::Node(n) | structure::Key::Children(n) | structure::Key::FacetSet(n) => {
                doc.node(*n).is_some_and(|x| x.ty == clip_ty || x.ty == key_ty)
                    || self.owner_index.animates_on_target.contains_key(n)
            }
            // An `Animates` link made, or one gone (its target's relations
            // changed while the index still holds it): never another link
            // at a clip (council review of EN-8c).
            structure::Key::Relation(r) => doc.relation(*r).is_some_and(|r| r.rel == RelKind::Animates),
            structure::Key::Relations(n) => self.owner_index.animates_on_target.get(n).is_some_and(|rs| rs.iter().any(|&r| doc.relation(r).is_none())),
            structure::Key::In(_, ty) => *ty == clip_ty || *ty == key_ty,
            structure::Key::With(_, f) => matches!(f, FacetKind::Clip | FacetKind::Key | FacetKind::Timing | FacetKind::Track),
            structure::Key::Roots | structure::Key::LetsIn(_) | structure::Key::Names(_) | structure::Key::Wiring(_) | structure::Key::RefsTo(_) => false,
        });
        if !keys.is_empty() {
            self.theme_maker.note_touched(&keys);
            self.context_maker.note_touched(&keys);
            self.layout_makers.note_touched(&keys);
            self.constraint_makers.note_touched(&keys);
            self.network_makers.note_touched(&keys);
            self.derived_makers.note_touched(&keys);
            self.repeat_makers.note_touched(&keys);
            self.owner_makers.note_touched(&keys);
        }
        let changed_tokens = self.sync_theme_maker();
        self.sync_contexts(false);
        self.sync_layout_makers(false);
        self.sync_constraint_makers(false);
        self.sync_network_makers(false);
        self.sync_derived_makers(false);
        self.sync_repeat_makers(false);
        self.reactive.forget_waiting(self.docs.gone.keys().copied());
        let leaves = self.reactive.sync_from_keys(Tree::of(&self.docs), &keys, &self.theme_maker.tokens, &changed_tokens);
        if mark_session {
            let doc = Tree::of(&self.docs);
            for &leaf in &leaves {
                if self.reactive.read(doc, leaf).is_some() {
                    self.reactive.mark(leaf);
                }
            }
        }
        clip_or_structure
    }

    /// Why the across/through network kept its last solution, if it did.
    /// The transaction that makes a component named `name` from the
    /// selected pictures (component-model.md §5.5, `make`).
    pub fn make_component(&self, selection: &[NodeId], name: &str, actor: Actor) -> Result<(make::Made, TransactionInput), String> {
        let read = |l: Leaf| self.resolved(l.node, l.path);
        let shapes = selection.iter().all(|&n| Tree::of(&self.docs).live(n).is_some_and(|x| x.ty.name() != "use"));
        let made = if shapes {
            // Plain shapes: they become a definition shown by its main.
            let mut top_left = [f64::INFINITY, f64::INFINITY];
            for &n in selection {
                if let Some(r) = self.extent(n) {
                    top_left = [top_left[0].min(r.x0), top_left[1].min(r.y0)];
                }
            }
            if !top_left[0].is_finite() {
                top_left = [0.0, 0.0];
            }
            make::make_main(Tree::of(&self.docs), &read, selection, top_left, name)?
        } else {
            make::make(Tree::of(&self.docs), &read, selection, name)?
        };
        let tx = TransactionInput { label: format!("make component {name}"), actor, ts: 0, idempotency_key: None, ops: made.ops.clone(), exact: false };
        Ok((made, tx))
    }

    /// Overrides that apply nothing, and why (component-model.md §5.3).
    pub fn stale_overrides(&self) -> Vec<(NodeId, String)> {
        expand::stale_overrides(Tree::of(&self.docs))
    }

    /// What the last expansion could not derive, if anything.
    pub fn expansion_problems(&self) -> &[expand::Problem] {
        &self.expansion_problems
    }

    pub fn physics_error(&self) -> Option<&str> {
        // The island with the lowest unknown that kept its last solution.
        self.reactive.native_problems.iter().find(|(k, _)| matches!(k, graph::NativeKey::Island(_))).map(|(_, why)| why.as_str())
    }

    pub fn session_version(&self) -> u64 {
        self.session_version
    }

    /// The first live authored/session node of a singleton type: the clock,
    /// the session root, the selection (each of which is never a derived copy).
    fn live_of_type(&self, name: &str) -> Option<NodeId> {
        let ty = TypeId::lookup(name)?;
        self.docs.authored.nodes_of_type(ty).find(|&n| self.docs.authored.is_live(n))
    }

    /// The selected nodes, in pick order, with how each was reached
    /// (`data.panel`, `data.chain`). Deleted nodes drop out.
    pub fn selection(&self) -> Vec<(NodeId, std::collections::BTreeMap<String, Value>)> {
        let Some(sel) = self.live_of_type("selection") else { return Vec::new() };
        Tree::of(&self.docs)
            .relations_from(sel)
            .filter(|r| r.rel == RelKind::Selects && Tree::of(&self.docs).is_live(r.to))
            .map(|r| (r.to, r.data.clone()))
            .collect()
    }

    /// Replace the selection: one session change, nothing when it is
    /// already this. The session root and its `selection` node are created
    /// on first use.
    pub fn set_selection(&mut self, items: &[(NodeId, std::collections::BTreeMap<String, Value>)]) -> Result<(), ApplyError> {
        if self.selection() == items {
            return Ok(());
        }
        self.program_event();
        let mut ops = Vec::new();
        let sel = match self.live_of_type("selection") {
            Some(sel) => sel,
            None => {
                let ids = self.docs.authored.next_session_ids(2);
                let ty = |n: &str| TypeId::lookup(n).expect("registered");
                ops.push(Op::Create { id: ids[0], ty: ty("session"), parent: None, order: OrderKey::first(), facets: vec![] });
                ops.push(Op::Create { id: ids[1], ty: ty("selection"), parent: Some(ids[0]), order: OrderKey::first(), facets: vec![] });
                ids[1]
            }
        };
        for r in Tree::of(&self.docs).relations_from(sel).filter(|r| r.rel == RelKind::Selects) {
            ops.push(Op::Unlink { id: r.id });
        }
        for ((to, data), id) in items.iter().zip(self.docs.authored.next_session_relation_ids(items.len())) {
            ops.push(Op::Link { rel: Relation { id, from: sel, to: *to, rel: RelKind::Selects, data: data.clone() } });
        }
        self.session_ops(ops)?;
        // Bindings that read the selection follow it.
        if Tree::of(&self.docs).nodes_with(facet::FacetKind::Selection).next().is_some() {
            self.settle(SettleMode::Live { clusters: true });
        }
        Ok(())
    }

    /// Update post-commit `EmbedTopology` for any compositions whose embeds,
    /// `embed.source`, or `composition.dims` changed in `ops`/`inverse`/`views`,
    /// marking every reverse-reachable composition whose effective `embedded()`
    /// target flipped as structurally shaped on `self.geometry`.
    fn sync_embed_topology(&mut self, ops: &[Op], inverse: &[Op], views: Option<&engine::views::ViewDelta>) {
        let doc = Tree::of(&self.docs);
        let embed_ty = TypeId::lookup("embed").expect("registered");
        let comp_ty = TypeId::lookup("composition").expect("registered");
        let camera_ty = TypeId::lookup("camera").expect("registered");
        let mut dirty_comps: BTreeSet<NodeId> = BTreeSet::new();
        let mut camera_comps: BTreeSet<NodeId> = BTreeSet::new();

        let comp_for = |id: NodeId| -> Option<NodeId> {
            if let Some(c) = composition::composition_of(doc, id) {
                return Some(c);
            }
            // Deleted node: walk `gone` / authored tombstones to its former composition.
            let mut cur = Some(id);
            while let Some(n) = cur {
                if doc.node(n).is_some_and(|x| x.ty == comp_ty) {
                    return Some(n);
                }
                cur = self
                    .docs
                    .gone
                    .get(&n)
                    .and_then(|w| w.parent)
                    .or_else(|| doc.node(n).and_then(|x| x.parent))
                    .or_else(|| n.expanded_root().filter(|&r| r != n));
            }
            None
        };

        for op in ops.iter().chain(inverse.iter()) {
            match op {
                Op::Create { id, ty, parent, .. } if *ty == comp_ty => {
                    dirty_comps.insert(*id);
                    if let Some(p) = parent
                        && let Some(c) = comp_for(*p)
                    {
                        dirty_comps.insert(c);
                    }
                }
                Op::Create { id, ty, parent, .. } if *ty == embed_ty || *ty == camera_ty => {
                    if let Some(c) = comp_for(*id).or_else(|| parent.and_then(comp_for)) {
                        dirty_comps.insert(c);
                        if *ty == camera_ty {
                            camera_comps.insert(c);
                        }
                    }
                }
                Op::Delete { id } | Op::Reparent { id, .. } => {
                    if let Some(node) = doc.node(*id) {
                        if (node.ty == comp_ty || node.ty == embed_ty || node.ty == camera_ty)
                            && let Some(c) = comp_for(*id)
                        {
                            dirty_comps.insert(c);
                            if node.ty == camera_ty {
                                camera_comps.insert(c);
                            }
                        }
                        if let Op::Reparent { parent: Some(p), .. } = op
                            && let Some(c) = comp_for(*p)
                        {
                            dirty_comps.insert(c);
                            if node.ty == camera_ty {
                                camera_comps.insert(c);
                            }
                        }
                    }
                }
                Op::Set { id, path, .. }
                    if matches!(
                        path.facet,
                        facet::FacetKind::Embed | facet::FacetKind::EmbedCamera | facet::FacetKind::Composition
                    ) =>
                {
                    if let Some(c) = comp_for(*id) {
                        dirty_comps.insert(c);
                    }
                }
                Op::AddFacet { id, facet }
                    if matches!(
                        facet.kind(),
                        facet::FacetKind::Embed
                            | facet::FacetKind::EmbedCamera
                            | facet::FacetKind::Composition
                            | facet::FacetKind::Repeat
                            | facet::FacetKind::When
                    ) =>
                {
                    if let Some(c) = comp_for(*id) {
                        dirty_comps.insert(c);
                    }
                }
                Op::RemoveFacet { id, kind }
                    if matches!(
                        kind,
                        facet::FacetKind::Embed
                            | facet::FacetKind::EmbedCamera
                            | facet::FacetKind::Composition
                            | facet::FacetKind::Repeat
                            | facet::FacetKind::When
                    ) =>
                {
                    if let Some(c) = comp_for(*id) {
                        dirty_comps.insert(c);
                    }
                }
                _ => {}
            }
        }

        if let Some(vd) = views {
            for &(id, parent, _, ty) in vd.created.iter().chain(&vd.removed) {
                if (ty == embed_ty || ty == comp_ty || ty == camera_ty)
                    && let Some(c) = comp_for(id).or_else(|| comp_for(parent))
                {
                    dirty_comps.insert(c);
                    if ty == camera_ty {
                        camera_comps.insert(c);
                    }
                }
            }
            for &(id, old_p, new_p) in &vd.moved {
                if let Some(ty) = doc.ty_of(id).filter(|&ty| ty == embed_ty || ty == comp_ty || ty == camera_ty) {
                    if let Some(c) = comp_for(old_p) {
                        dirty_comps.insert(c);
                        if ty == camera_ty {
                            camera_comps.insert(c);
                        }
                    }
                    if let Some(c) = comp_for(new_p) {
                        dirty_comps.insert(c);
                        if ty == camera_ty {
                            camera_comps.insert(c);
                        }
                    }
                }
            }
            for &id in &vd.facet_shaped {
                if (doc.ty_of(id).is_some_and(|ty| ty == embed_ty || ty == comp_ty || ty == camera_ty)
                    || doc.has(id, facet::FacetKind::Repeat)
                    || doc.has(id, facet::FacetKind::When))
                    && let Some(c) = comp_for(id)
                {
                    dirty_comps.insert(c);
                }
            }
            for &leaf in &vd.slots {
                if matches!(
                    leaf.path.facet,
                    facet::FacetKind::Embed | facet::FacetKind::EmbedCamera | facet::FacetKind::Composition
                ) && let Some(c) = comp_for(leaf.node)
                {
                    dirty_comps.insert(c);
                }
            }
        }

        if dirty_comps.is_empty() && camera_comps.is_empty() {
            return;
        }
        let (changed, topology_changed) = self.embed_topology.sync_from_comps(Tree::of(&self.docs), &dirty_comps, &camera_comps);
        self.pending.embeds_changed |= topology_changed;
        self.docs.cyclic_embeds = Some(self.embed_topology.cyclic_embeds().clone());
        if !changed.is_empty() {
            self.gate_dirty = true;
            self.demand_dirty = true;
        }
        for c in changed {
            self.geometry.note_shaped(c);
        }
    }

    /// Keep the graph in step with a transaction that just applied.
    /// `full_inverse` is everything the transaction took or replaced,
    /// derived nodes included (a deleted entity's ports); `expanded` is what
    /// expansion wrote for it, replaced by the single net before-vs-after
    /// `ViewDelta` once multi-wave expansion and `settle_repeats` finish.
    /// Derived ops are never history: undo, redo and replay re-derive.
    fn after_transaction(&mut self, tx: &Transaction, _expanded: &mut engine::views::ViewDelta, full_inverse: &[Op], resolve_live: bool) {
        self.feedback.clear();
        self.restless.clear();
        let had_live_solve = self.gesture.is_none() && self.drivers.is_empty() && self.fingers.is_empty() && !self.reactive.live_solve_preview().is_empty();
        if had_live_solve {
            self.reactive.clear_live_solve(Tree::of(&self.docs));
        }
        self.geometry.note_ops(tx.ops.iter().chain(tx.derived_ops.iter()).chain(tx.inverse.iter()));
        self.clips_end.clear();
        self.machines.reclock();
        let resample_all = self.sync_touched(false);
        if resample_all {
            self.resample();
        } else {
            self.resample_running(None);
        }
        let _ = self.settle_repeats();
        self.sync_clusters();
        self.settle(SettleMode::Live { clusters: resolve_live && had_live_solve });
        self.note_reading(tx.ops.iter().chain(&tx.derived_ops).chain(full_inverse));
    }

    /// The authored document: what is saved, and what mints ids. It holds
    /// authored nodes only from phase 2c on (reactive-engine.md §12.1); a
    /// reader that can meet a derived node reads `tree()`.
    pub fn authored(&self) -> &Document {
        &self.docs.authored
    }

    /// The read interface for authored and derived nodes alike
    /// (reactive-engine.md §12.1).
    pub fn tree(&self) -> Tree<'_> {
        Tree::of(&self.docs)
    }

    /// The document, without copying it; the store's history goes with it.
    pub fn into_document(self) -> Document {
        self.docs.authored
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn set_horizon(&mut self, horizon: usize) {
        self.history.horizon = horizon.max(1);
        while self.history.past.len() > self.history.horizon {
            self.history.past.remove(0);
        }
    }

    /// The transaction that links two pictures to one entity (ECM §7.2,
    /// `composition::link_ops`). Both the UI and the model surface ask the
    /// same question when the pictures already have different entities:
    /// `Err(LinkError::Question)` until `keep` names the survivor.
    pub fn link(&self, a: NodeId, b: NodeId, keep: Option<NodeId>, actor: Actor) -> Result<TransactionInput, composition::LinkError> {
        let ops = composition::link_ops(self.tree(), a, b, keep)?;
        Ok(TransactionInput { label: "link".into(), actor, ts: 0, idempotency_key: None, ops, exact: false })
    }

    /// Apply a transaction atomically. Either every op applies and the
    /// version advances, or nothing applies and every error is reported.
    pub fn apply(&mut self, input: TransactionInput) -> Result<Applied, Vec<ApplyError>> {
        // What has a key is said again by a machine, and no act of a person.
        if input.actor == Actor::Human && input.idempotency_key.is_none() && self.tries(&input.ops) {
            return Ok(Applied { version: self.docs.authored.version(), replayed: true, solver: None });
        }
        self.write(input)
    }

    /// `apply`, once it is decided that it is saved and not tried.
    fn write(&mut self, input: TransactionInput) -> Result<Applied, Vec<ApplyError>> {
        // A transaction from outside a running gesture is classified against
        // it (`gesture`) and applied without its previews.
        let conflict = self.gesture.as_ref().and_then(|g| gesture::conflict(Tree::of(&self.docs), &input.ops, g, &self.drivers));
        let glides = self.gesture.as_ref().and(self.reactive.glide.clone());
        let suspended = self.suspend_gesture();
        let human = input.actor == Actor::Human;
        let result = self.apply_now(input);
        let saved = human && result.as_ref().is_ok_and(|a| !a.replayed);
        if let Some(s) = suspended {
            let moved = match (&result, &self.gesture) {
                (Ok(a), Some(g)) if !a.replayed => self.history.past.last().and_then(|tx| gesture::moved(&tx.derived_ops, g)),
                _ => None,
            };
            match conflict.filter(|_| result.is_ok()).or(moved) {
                Some(reason) => self.end_gesture(GestureStatus::Cancelled(reason)),
                None => {
                    self.resume_gesture(s);
                    self.reactive.glide_keep(Tree::of(&self.docs), glides);
                }
            }
        }
        if saved {
            self.saved_reading();
        }
        self.read_again();
        result
    }

    /// Several transactions that are one to whoever looks: a sync's rewinds,
    /// remote writes and reapplied ones.
    pub fn batch(&mut self, on: bool) {
        self.batch = on;
        self.read_again();
    }

    fn apply_now(&mut self, mut input: TransactionInput) -> Result<Applied, Vec<ApplyError>> {
        let _hot = work::hot();
        // A built-in colour token used for the first time joins the
        // document, in the same transaction (palette.rs).
        // After the transaction's own ops: its ids come after theirs, and
        // bindings are checked once all have applied.
        let theme = palette::ensure_ops(Tree::of(&self.docs), &input.ops);
        input.ops.extend(theme);
        if let Some(k) = &input.idempotency_key
            && let Some((_, v)) = self.recent_keys.iter().find(|(key, _)| key == k)
        {
            return Ok(Applied {
                version: *v,
                replayed: true,
                solver: None,
            });
        }
        // An exact edit is tried first on a scratch copy, as it would apply
        // here: if the solve leaves a request unmet, it is refused before
        // this store is touched (DS-7; review: a retract here would cancel a
        // gesture, drop redo and keep the idempotency key).
        if input.exact {
            let mut dry = input.clone();
            dry.exact = false;
            dry.idempotency_key = None;
            let applied = self.scratch().apply_now(dry)?;
            if let Some(unmet) = applied.solver.as_ref().map(|s| &s.unmet).filter(|u| !u.is_empty()) {
                let lines: Vec<String> = unmet.iter().map(|u| format!("{} requested {} but constraints allow {}", u.leaf, crate::value::fmt_num(u.requested), crate::value::fmt_num(u.solved))).collect();
                return Err(vec![ApplyError { op: 0, kind: ErrorKind::Unsatisfiable, message: format!("exact transaction not honoured: {}", lines.join("; ")) }]);
            }
        }
        self.solved_unread = self.unread_solve(&input);
        let unread = self.solved_unread.is_some();
        // The constraints' problems before, so the reply names those this
        // transaction brought (review of DS-7: after `after_transaction` it
        // was too late to see the grouping's).
        let troubled = self.cluster_problem_nodes();
        let Run { mut tx, mut expanded, mut full_inverse, problems, shared, rollback, edited_copy_leaves, copy_drivers } = self.run(input, false)?;
        if let Some(found) = problems {
            self.store_found(found);
        }
        self.check_owners("a transaction");
        let mut solver = self.settle_tx(SettleMode::Transaction, &mut tx, &mut expanded, &mut full_inverse, edited_copy_leaves, &copy_drivers);
        // Clear a gesture commit's live-solve preview before
        // `cluster_problems_where` inspects the committed pose (EN-12).
        if self.gesture.is_none() && (!self.drivers.is_empty() || !self.fingers.is_empty()) && !self.reactive.live_solve_preview().is_empty() {
            self.reactive.clear_live_solve(Tree::of(&self.docs));
        }
        // What the reply tells: the constraints' problems this transaction
        // brought (a malformed or duplicate constraint, a cycle, a pose
        // that doesn't hold), and why a solve failed, unless that cluster
        // was in trouble already.
        // By node: a constraint already in trouble whose residual moved is
        // not news (review of DS-7, Opus).
        let new: Vec<solve::SolverProblem> = self.cluster_problems_where(|n| !troubled.contains(&n)).into_iter().map(|p| solve::SolverProblem { node: p.node, message: p.message }).collect();
        // Where a text is read they were told apart where no one reads.
        if !unread && (!new.is_empty() || solver.as_ref().is_some_and(|s| !s.problems.is_empty())) {
            let s = solver.get_or_insert_with(SolverSummary::default);
            s.problems.retain(|p| !troubled.contains(&p.node));
            s.problems.extend(new);
            if s.is_empty() {
                solver = None;
            }
        }
        if shared {
            self.machines.shared += 1;
        }
        tx.solver = solver.clone();
        self.note_changes(tx.ops.iter().chain(&tx.derived_ops), &full_inverse, Some(&expanded));
        let version = tx.version;
        if let Some(k) = &tx.idempotency_key {
            self.recent_keys.push_back((k.clone(), version));
            while self.recent_keys.len() > RECENT_KEYS {
                self.recent_keys.pop_front();
            }
        }
        self.history.future.clear();
        self.history.past.push(tx.clone());
        while self.history.past.len() > self.history.horizon {
            self.history.past.remove(0);
        }
        self.history.record(tx);
        self.commit(rollback);
        Ok(Applied {
            version,
            replayed: false,
            solver,
        })
    }

    /// Apply a recorded transaction's requested and derived ops without
    /// solving: replaying a log must not depend on the solver (CS §7).
    pub fn replay(&mut self, tx: &Transaction) -> Result<Applied, Vec<ApplyError>> {
        self.replay_as(tx, Replayed::Local).map(|(a, _)| a)
    }

    /// Replay another client's transaction (scopes.md §10.6 step 4). It is
    /// logged but never undoable here, and redo survives it: what it wrote
    /// is taken out of the local undo and redo entries before it
    /// (`remote.rs`), so neither can put back a value it replaced. Entries
    /// recorded at a version in `pending` are left alone: a sync client's
    /// writes the server will order after this one, rewound for now
    /// (`replay_silent`), and refreshed once reapplied (`refresh_undo`).
    pub fn replay_remote(&mut self, tx: &Transaction, pending: &[Version]) -> Result<Applied, Vec<ApplyError>> {
        let (applied, recorded) = self.replay_as(tx, Replayed::Silent)?;
        remote::rebase(&self.docs.authored, &mut self.history.past, &mut self.history.future, &recorded, pending);
        Ok(applied)
    }

    /// Replay a transaction that is logged but leaves undo and redo as they
    /// were: a sync client rewinding and reapplying its pending writes.
    pub fn replay_silent(&mut self, tx: &Transaction) -> Result<Applied, Vec<ApplyError>> {
        self.replay_as(tx, Replayed::Silent).map(|(a, _)| a)
    }

    /// Point the undo or redo entry recorded at `was` at `fresh`, the record
    /// of its reapplication after remote writes the server ordered first,
    /// so undo puts back what they wrote; `None` forgets the entry (the
    /// server refused it). `false` when there is no entry at `was`.
    pub fn refresh_undo(&mut self, was: Version, fresh: Option<&Transaction>) -> bool {
        let History { past, future, .. } = &mut self.history;
        let Some(fresh) = fresh else {
            let len = past.len() + future.len();
            past.retain(|e| e.version != was);
            future.retain(|e| e.version != was);
            return past.len() + future.len() < len;
        };
        let Some(entry) = past.iter_mut().chain(future.iter_mut()).find(|e| e.version == was) else { return false };
        entry.version = fresh.version;
        entry.ops = fresh.ops.clone();
        entry.derived_ops = fresh.derived_ops.clone();
        entry.inverse = fresh.inverse.clone();
        true
    }

    fn replay_as(&mut self, tx: &Transaction, kind: Replayed) -> Result<(Applied, Transaction), Vec<ApplyError>> {
        let input = TransactionInput {
            label: tx.label.clone(),
            actor: tx.actor,
            ts: tx.ts,
            idempotency_key: None,
            ops: tx.replay_ops(),
            exact: false,
        };
        let Run { tx: mut applied, mut expanded, mut full_inverse, problems, shared: _, rollback, edited_copy_leaves, copy_drivers } = {
            let viewing = std::mem::take(&mut self.viewing);
            let run = self.run(input, true);
            self.viewing = viewing;
            match run {
                Ok(r) => r,
                Err(e) => {
                    self.read_again();
                    return Err(e);
                }
            }
        };
        self.commit(rollback);
        if let Some(found) = problems {
            self.store_found(found);
        }
        self.check_owners("a transaction");
        let _ = self.settle_tx(SettleMode::Replay, &mut applied, &mut expanded, &mut full_inverse, edited_copy_leaves, &copy_drivers);
        self.note_changes(applied.ops.iter().chain(&applied.derived_ops), &full_inverse, Some(&expanded));
        let version = applied.version;
        if kind == Replayed::Local {
            self.history.future.clear();
            self.history.past.push(applied.clone());
        }
        self.history.record(applied.clone());
        self.read_again();
        Ok((Applied { version, replayed: false, solver: None }, applied))
    }

    /// Undo the most recent transaction. `ts` is the caller's clock.
    /// `None` when there is nothing to undo.
    pub fn undo(&mut self, ts: u64) -> Option<Result<Applied, Vec<ApplyError>>> {
        if self.gesture.is_some() && self.history.can_undo() {
            self.end_gesture(GestureStatus::Cancelled("undo".into()));
        }
        let tx = self.history.past.pop()?;
        // An undone state change snaps rather than playing back
        // (plans/specs/machines.md §6), on the instances it touches.
        let snap = args_set(&tx.undo_ops());
        let input = TransactionInput {
            label: format!("undo: {}", tx.label),
            actor: Actor::System,
            ts,
            idempotency_key: None,
            ops: tx.undo_ops(),
            exact: false,
        };
        let done = match self.run(input, true) {
            Ok(Run { tx: mut applied, mut expanded, mut full_inverse, problems, shared: _, rollback, edited_copy_leaves, copy_drivers }) => {
                self.commit(rollback);
                self.machines.snap.extend(snap);
                if let Some(found) = problems {
                    self.store_found(found);
                }
                self.check_owners("a transaction");
                let _ = self.settle_tx(SettleMode::Undo, &mut applied, &mut expanded, &mut full_inverse, edited_copy_leaves, &copy_drivers);
                self.note_changes(applied.ops.iter().chain(&applied.derived_ops), &full_inverse, Some(&expanded));
                let version = applied.version;
                self.history.record(applied);
                self.history.future.push(tx);
                Ok(Applied {
                    version,
                    replayed: false,
                    solver: None,
                })
            }
            Err(e) => {
                // What a peer did since stands in its way, and will the next time: it is let go of, and the one before it can be had.
                if self.writes_frozen() {
                    self.history.past.push(tx);
                }
                Err(e)
            }
        };
        self.read_again();
        Some(done)
    }

    pub fn redo(&mut self, ts: u64) -> Option<Result<Applied, Vec<ApplyError>>> {
        if self.gesture.is_some() && self.history.can_redo() {
            self.end_gesture(GestureStatus::Cancelled("redo".into()));
        }
        let tx = self.history.future.pop()?;
        let snap = args_set(&tx.replay_ops());
        // Requested and derived ops, no solve: the log is the ground truth.
        let input = TransactionInput {
            label: format!("redo: {}", tx.label),
            actor: Actor::System,
            ts,
            idempotency_key: None,
            ops: tx.replay_ops(),
            exact: false,
        };
        let done = match self.run(input, true) {
            Ok(Run { tx: mut applied, mut expanded, mut full_inverse, problems, shared: _, rollback, edited_copy_leaves, copy_drivers }) => {
                self.commit(rollback);
                self.machines.snap.extend(snap);
                if let Some(found) = problems {
                    self.store_found(found);
                }
                self.check_owners("a transaction");
                let _ = self.settle_tx(SettleMode::Replay, &mut applied, &mut expanded, &mut full_inverse, edited_copy_leaves, &copy_drivers);
                self.note_changes(applied.ops.iter().chain(&applied.derived_ops), &full_inverse, Some(&expanded));
                let version = applied.version;
                self.history.past.push(applied.clone());
                self.history.record(applied);
                Ok(Applied {
                    version,
                    replayed: false,
                    solver: None,
                })
            }
            Err(e) => {
                // What a peer did since stands in its way, and will the next time: it is let go of, and the one before it can be had.
                if self.writes_frozen() {
                    self.history.future.push(tx);
                }
                Err(e)
            }
        };
        if done.is_ok() {
            self.saved_reading();
        }
        self.read_again();
        Some(done)
    }

    /// Solve what the transaction moved and write the solutions as its
    /// derived ops. Nothing here refuses (DS-7, decided by the user): a
    /// constraint that can't be used and a cycle are problems of the
    /// grouping, and a cluster whose solve fails keeps the values it had
    /// when its solve began, the transaction's own writes included, and is
    /// posed so that only a change to its inputs solves it again. Its
    /// problem is read from the pose (`cluster_problems_where`).
    ///
    /// Solver writes on derived copies go to flat `Document::solved` via
    /// `Op::Solve` (`EN-12`); when a copy leaves every cluster (or goes dead),
    /// its solved entries are cleared as derived `Op::Solve { leaf, slot: None }`
    /// ops so it snaps back cleanly to its authored override/template value.
    fn post_apply(
        &mut self,
        tx: &mut Transaction,
        copy_drivers: &[solve::Driver],
        expanded: &mut engine::views::ViewDelta,
        full_inverse: &mut Vec<Op>,
    ) -> Option<SolverSummary> {
        let last = tx.ops.len().saturating_sub(1);
        self.sync_clusters();
        let mut summary = SolverSummary::default();
        // Release persisted solve poses on copies no cluster holds (or no longer live).
        let released: Vec<Leaf> = {
            let doc = Tree::of(&self.docs);
            let now = self.clusters.copies();
            self.docs
                .authored
                .solved()
                .keys()
                .copied()
                .filter(|l| !doc.is_live(l.node) || !now.contains(&l.node))
                .collect()
        };
        let mut solve_changed = false;
        for leaf in released {
            let op = Op::Solve { leaf, slot: None };
            let inv = op::apply_op(&mut self.docs, last, &op, tx.version).expect("clearing solve entry succeeds");
            self.geometry.note_ops([&op]);
            tx.derived_ops.push(op);
            tx.inverse.extend(inv.iter().cloned());
            full_inverse.extend(inv);
            solve_changed = true;
        }
        if solve_changed {
            self.sync_touched(false);
        }
        if self.clusters.list.is_empty() {
            if solve_changed {
                let copies = self.settle_repeats();
                expanded.extend(copies);
            }
            return None;
        }
        let mut drivers: Vec<solve::Driver> = tx
            .ops
            .iter()
            .filter_map(|op| match op {
                Op::Set { id, path, slot } => slot.constant().and_then(|v| v.as_f64()).map(|requested| solve::Driver {
                    leaf: Leaf { node: *id, path: *path },
                    requested,
                }),
                _ => None,
            })
            .collect();
        drivers.extend_from_slice(copy_drivers);
        let mut solved = BTreeMap::new();
        while let Some(c) = self.next_to_solve(&drivers, &solved) {
            *solved.entry(c.key()).or_insert(0) += 1;
            let c = &c;
            if self.unmoved(c, &drivers) {
                continue;
            }
            let result = {
                let read = |l: Leaf| self.reactive.settled(Tree::of(&self.docs), l);
                solve::solve_cluster(Tree::of(&self.docs), &read, c, &drivers, &self.fingers)
            };
            if !solve::holds(&result) {
                let names: Vec<String> = result.culprits.iter().map(|c| c.to_string()).collect();
                let message = format!(
                    "constraints of cluster {} cannot all hold (residual {:.3e}); likely at fault: {}",
                    c.id,
                    result.max_required_residual,
                    if names.is_empty() { "unknown".to_owned() } else { names.join(", ") }
                );
                let on = if result.culprits.is_empty() { vec![c.id] } else { result.culprits.clone() };
                summary.problems.extend(on.into_iter().map(|node| solve::SolverProblem { node, message: message.clone() }));
                summary.clusters.push(c.id);
                self.pose(c);
                continue;
            }
            let mut moved = false;
            for (leaf, v) in result.values {
                let current = Tree::of(&self.docs).stored_leaf(leaf).and_then(|s| s.constant()).and_then(|x| x.as_f64());
                if current.is_some_and(|c| (c - v).abs() < 1e-9) {
                    continue;
                }
                let op = if leaf.node.is_expanded() {
                    Op::Solve { leaf, slot: Some(Slot::Const(Value::Number(v))) }
                } else {
                    Op::Set { id: leaf.node, path: leaf.path, slot: Slot::Const(Value::Number(v)) }
                };
                let inverse = op::apply_op(&mut self.docs, last, &op, tx.version).expect("a solved leaf is a live constant slot");
                self.geometry.note_ops([&op]);
                tx.derived_ops.push(op);
                tx.inverse.extend(inverse.iter().cloned());
                full_inverse.extend(inverse);
                moved = true;
                solve_changed = true;
                if !summary.moved.contains(&leaf.node) {
                    summary.moved.push(leaf.node);
                }
            }
            if moved || !result.unmet.is_empty() {
                summary.clusters.push(c.id);
            }
            self.sync_touched(false);
            self.pose(c);
            summary.unmet.extend(result.unmet);
        }
        // The watchers read the pose just written, so `problems` is current.
        self.reactive.flush(Tree::of(&self.docs));
        if solve_changed {
            let copies = self.settle_repeats();
            expanded.extend(copies);
        }
        // Drivers that are not variables of any cluster were plain sets;
        // only a moved node is a cause worth telling the model about.
        (!summary.is_empty()).then_some(summary)
    }

    /// Apply the ops, expand, and check; on success the document holds the
    /// transaction and the token can put it back (`commit` or `abort`). On
    /// failure the document is as it was. The ops apply to the store's own
    /// document with its journal open (reactive-engine handoff §4.3).
    /// `history`: the ops are a recorded transaction's (undo, redo, replay).
    fn run(&mut self, input: TransactionInput, history: bool) -> Result<Run, Vec<ApplyError>> {
        if self.writes_frozen() {
            return Err(vec![ApplyError { op: 0, kind: ErrorKind::ReadOnly, message: "This document is read-only".into() }]);
        }
        // An op naming a derived node on a resting page asks about it: that
        // page's repeats are made from its values as they are now, so the
        // node exists (or not) as it does where everything is observed
        // (pull on ask, engine spec §4.1).
        let named: Vec<NodeId> = input
            .ops
            .iter()
            .flat_map(|op| match op {
                Op::Create { parent, .. } => vec![*parent],
                Op::Delete { id } | Op::Set { id, .. } | Op::AddFacet { id, .. } | Op::RemoveFacet { id, .. } | Op::Reorder { id, .. } => vec![Some(*id)],
                Op::Reparent { id, parent, .. } => vec![Some(*id), *parent],
                Op::Link { rel } => vec![Some(rel.from), Some(rel.to)],
                Op::Unlink { .. } => vec![],
                Op::Solve { leaf, .. } => vec![Some(leaf.node)],
            })
            .flatten()
            .filter(|n| n.is_expanded())
            .collect();
        if self.pull_owners(named) {
            self.settle(SettleMode::Live { clusters: true });
        }
        let mut input = input;
        // Capture copy leaves edited before `expand::translate` turns them
        // into overrides/args, so `settle_tx` clears their `Document::solved`
        // entries and feeds them to `post_apply` as solver drivers (`EN-12`).
        let mut edited_copy_leaves = BTreeSet::new();
        let mut copy_drivers = Vec::new();
        if !history {
            for op in &input.ops {
                match op {
                    Op::Set { id, path, slot } if id.is_expanded() => {
                        let leaf = Leaf { node: *id, path: *path };
                        edited_copy_leaves.insert(leaf);
                        if let Some(requested) = slot.constant().and_then(|v| v.as_f64()) {
                            copy_drivers.push(solve::Driver { leaf, requested });
                        }
                    }
                    Op::AddFacet { id, facet } if id.is_expanded() => {
                        for field in facet.field_names() {
                            if let Ok(path) = LeafPath::new(facet.kind(), field) {
                                edited_copy_leaves.insert(Leaf { node: *id, path });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        // Edits aimed inside an instance become edits to what it derives from
        // (component-model.md §7): an argument, a slider, an override.
        // History already contains the authored ops. A recipient's pinned
        // state or scrub position must never reinterpret replay, undo or redo.
        let mut shared = false;
        if !history {
            input.ops = expand::translate(Tree::of(&self.docs), &self.reactive, std::mem::take(&mut input.ops)).map_err(|e| vec![e])?;
            if let Some(pin) = self.machines.pinned.clone() {
                shared = machine::shared_edit(Tree::of(&self.docs), &pin, &input.ops);
                input.ops = machine::record(Tree::of(&self.docs), &pin, std::mem::take(&mut input.ops)).map_err(|message| vec![ApplyError { op: 0, kind: ErrorKind::BadInstance, message }])?;
            }
        }
        self.program_event();
        // What `attachment::validate` compares against: the points attached
        // before.
        // Only in the roots the ops touch (§4.4, kind 4).
        let mut touched = attachment::roots_touched(Tree::of(&self.docs), &input.ops);
        let attached = attachment::attached_in(Tree::of(&self.docs), &touched);
        self.docs.begin();
        self.docs.views.begin_net();
        self.owners.begin_tx();
        let docs = &mut self.docs;
        let stamp = docs.authored.version().next();
        let mut inverse = Vec::new();
        let mut errors = Vec::new();
        for (i, op) in input.ops.iter().enumerate() {
            if let Some(reason) = expand::refuse(op) {
                errors.push(ApplyError { op: i, kind: ErrorKind::BadId, message: reason });
                continue;
            }
            match op::apply_op(docs, i, op, stamp) {
                Ok(inv) => inverse.extend(inv),
                Err(e) => errors.push(e),
            }
        }
        // Reconcile dirty virtual views before post-apply checks read them
        // (e.g. a connection to an expanded port).
        let mut expanded = docs.take_pending_view_delta();
        let mut problems = None;
        if errors.is_empty() {
            #[cfg(feature = "differential")]
            let full = self.full_views;
            #[cfg(not(feature = "differential"))]
            let full = false;
            let (vd, delta) = if full {
                self.owners.clear_templates();
                docs.views.template_diffs.off = true;
                self.owners.sync_all(docs, &self.repeats)
            } else {
                self.owners.sync_dirty(docs, &self.repeats)
            };
            expanded.extend(vd);
            problems = delta;
        }
        if errors.is_empty() {
            // A connection is reported once, however many of its links the
            // transaction holds.
            let mut connections = std::collections::BTreeSet::new();
            for (i, op) in input.ops.iter().enumerate() {
                if let Op::Link { rel } = op
                    && rel.rel == RelKind::Connects
                    && !connections.insert(rel.from)
                {
                    continue;
                }
                if let Err(e) = op::check_created(Tree::of(docs), i, op, stamp) {
                    errors.push(e);
                }
                // A new link to a copy needs the copy, once expansion has
                // run; a recorded one may meet a copy that has since gone.
                if !history
                    && let Op::Link { rel } = op
                    && rel.to.is_expanded()
                    && !Tree::of(docs).is_live(rel.to)
                {
                    errors.push(ApplyError { op: i, kind: ErrorKind::UnknownNode, message: format!("no node {}", rel.to) });
                }
                if let Err(message) = expand::check_scope(Tree::of(docs), op) {
                    errors.push(ApplyError { op: i, kind: ErrorKind::OutOfScope, message });
                }
                // What may take a context declaration away (expand.rs).
                let undeclares = match op {
                    Op::Set { id, path, .. } if names_context(path) => Some(*id),
                    Op::Delete { id } | Op::Reparent { id, .. } => Some(*id),
                    _ => None,
                };
                if let Some(id) = undeclares.filter(|id| !id.is_expanded())
                    && let Err(message) = expand::check_context(Tree::of(docs), id)
                {
                    errors.push(ApplyError { op: i, kind: ErrorKind::OutOfScope, message });
                }
            }
        }
        if errors.is_empty() {
            // Preserve embed cycle/target invariants on final live virtual
            // embeds created, moved, or overridden by this transaction.
            for (_, message) in validate_virtual_embeds(Tree::of(docs), &expanded) {
                errors.push(ApplyError { op: 0, kind: ErrorKind::Cycle, message });
            }
            // Every image rectangle the transaction reaches, once expanded:
            // its own meshes, copies of an edited template and overridden copies.
            for (_, message) in crop::invalid_crops(Tree::of(docs), &input.ops, &expanded) {
                errors.push(ApplyError { op: 0, kind: ErrorKind::Unsatisfiable, message });
            }
        }
        if errors.is_empty() {
            touched.extend(attachment::roots_touched(Tree::of(docs), &input.ops));
            if let Err(message) = attachment::validate(&attached, Tree::of(docs), &touched) {
                errors.push(ApplyError { op: 0, kind: ErrorKind::BadParent, message });
            }
        }
        if !errors.is_empty() {
            self.docs.rollback();
            self.owners.rollback_tx();
            return Err(errors);
        }
        docs.authored.set_version(stamp);
        self.edited_by(&input.ops);
        self.edited(edited_copy_leaves.iter().copied());
        let rollback = Rollback(true);
        // Derived nodes and relations come back by re-expansion, never by
        // undo: a deleted instance's expanded children are not restored by
        // its inverse (the guard would refuse them anyway). `Op::Solve` lives
        // on `docs.authored.solved`, so it stays in `inverse`.
        let full_inverse = inverse.clone();
        inverse.retain(|op| match op {
            Op::Create { id, .. } | Op::Delete { id } | Op::Reparent { id, .. } | Op::Reorder { id, .. } | Op::Set { id, .. } | Op::AddFacet { id, .. } | Op::RemoveFacet { id, .. } => !id.is_expanded(),
            Op::Link { rel } => !rel.id.is_expanded(),
            Op::Unlink { id } => !id.is_expanded(),
            Op::Solve { .. } => true,
        });
        Ok(Run {
            tx: Transaction {
                version: stamp,
                label: input.label,
                actor: input.actor,
                ts: input.ts,
                idempotency_key: input.idempotency_key,
                ops: input.ops,
                derived_ops: Vec::new(),
                inverse,
                solver: None,
            },
            expanded,
            full_inverse,
            problems,
            shared,
            rollback,
            edited_copy_leaves,
            copy_drivers,
        })
    }

    pub fn view(&self, q: &ViewQuery) -> Result<String, ViewError> {
        // A scoped view writes the problems of what it shows only (`EN-9`).
        let notes = match q.scope {
            Some(scope) => {
                let doc = Tree::of(&self.docs);
                let mut rows = vec![scope];
                let mut i = 0;
                while i < rows.len() {
                    rows.extend_from_slice(doc.authored_children(rows[i]));
                    i += 1;
                }
                self.problem_notes_for(rows)
            }
            None => self.problem_notes(),
        };
        let digest = view::problem_digest(&notes);
        let mut out = digest + &view::with_problems(notes, || view::render_tree(Tree::of(&self.docs), &self.reactive, &self.clusters.var_cluster, q))?;
        // What `<look connections>` asks of each node (`EN-14`).
        for &id in &q.connections {
            out.push('\n');
            match self.inspect(id) {
                Some(i) => out += &inspect::render(&i),
                None => out += &format!("<connections id=\"{id}\" missing=\"no such node\"/>"),
            }
        }
        Ok(out)
    }

    /// `view` as the agent reads it, to write back (§8.9): current. The
    /// pages it covers are brought up to date first (its scope's, or every
    /// composition's), since a view of structure alone (`Skeleton`) reads
    /// no leaf for `current` to follow; then it reads through `current`
    /// (`EN-9`, council review: was `exact_all()`).
    /// What an agent reads first (`EN-19`): the document's index
    /// (`view::render_index`), and the pages to show it in full: the shown
    /// compositions and the top-level roots of `focus` (the selection).
    /// Pulls nothing; the caller views each page, which brings that page
    /// alone up to date (`view_current`).
    pub fn index_view(&self, focus: &[NodeId]) -> (String, Vec<NodeId>) {
        let doc = Tree::of(&self.docs);
        let shown: BTreeSet<NodeId> = self.shown_compositions().unwrap_or_default().into_iter().filter_map(|c| doc.top_root(c)).filter(|r| !r.is_session()).collect();
        let mut pages: Vec<NodeId> = shown.iter().copied().collect();
        for &n in focus {
            if let Some(r) = doc.top_root(n).filter(|r| !r.is_session() && !pages.contains(r)) {
                pages.push(r);
            }
        }
        // The clocks found once, not once a line.
        let clocks: BTreeMap<NodeId, NodeId> = self.clocks().into_iter().map(|(c, p)| (p, c)).collect();
        let playing = |p: NodeId| clocks.get(&p).and_then(|&c| self.resolved(c, clock_path("playing"))) == Some(Value::Bool(true));
        (view::render_index(doc, &shown, &|p| (self.playhead(p), playing(p))), pages)
    }

    pub fn view_current(&mut self, q: &ViewQuery) -> Result<String, ViewError> {
        let mut pages = match q.scope {
            Some(scope) => vec![scope],
            None => composition::compositions(Tree::of(&self.docs)),
        };
        pages.extend(q.connections.iter().copied());
        self.pull_nodes(&pages);
        self.current(|s| s.view(q))
    }

    /// The document as saved, with the poses the solver holds live (a
    /// woken hidden page's, or one `solve_resting` solved: a host saves
    /// after it) written into it.
    pub fn save(&self) -> String {
        let preview = self.reactive.live_solve_preview();
        // While a text is read, what the constraints come to is of the text, too.
        if preview.is_empty() || self.gesture.is_some() || self.reading.is_some() {
            return serial::save(&self.docs.authored);
        }
        let mut doc = self.docs.authored.clone();
        // As a transaction writes them: a derived copy's pose in the
        // solved layer, an authored node's as its value.
        for (leaf, v) in preview {
            if leaf.node.is_expanded() {
                doc.set_solve(*leaf, Some(Slot::Const(v.clone())));
            } else {
                let _ = doc.set_leaf(leaf.node, leaf.path, Slot::Const(v.clone()));
            }
        }
        serial::save(&doc)
    }

    /// A store over a loaded document, with empty history.
    pub fn load(text: &str) -> Result<StoreCore, LoadError> {
        serial::load(text).map(StoreCore::with_document)
    }


    // ---- Scopes (plans/specs/scopes.md) ---------------------------------

    /// Fence an unsafe store. Only loading a new store restores writes.
    pub fn freeze_writes(&mut self) {
        self.cancel_gesture();
        self.writes_frozen = true;
    }

    /// Take only what is replayed: a reader of a shared document.
    pub fn set_viewing(&mut self) {
        self.cancel_gesture();
        self.viewing = true;
    }

    /// Whether an edit made here is refused.
    pub fn writes_frozen(&self) -> bool {
        self.writes_frozen || self.viewing
    }

    /// The scope this store's document is, if it has been given one.
    pub fn scope(&self) -> Option<ScopeId> {
        self.docs.authored.scope()
    }

    /// Name the scope (scopes.md §3). Identity metadata, not content: not an
    /// op, not in history, and it does not bump the version. It is written
    /// in the next save's header.
    pub fn set_scope(&mut self, scope: Option<ScopeId>) {
        self.docs.authored.set_scope(scope);
    }

    /// The client this store mints new ids as (`id.rs`): 0 for a scope
    /// edited locally; the number a server handed out, while syncing.
    pub fn client(&self) -> u32 {
        self.docs.authored.client()
    }

    /// Mint new ids as `client` from now on. Like the scope, who is editing
    /// is not content: not an op, not in history, never saved. Panics if
    /// `client` is not below [`id::CLIENT_LIMIT`].
    pub fn set_client(&mut self, client: u32) {
        self.docs.authored.set_client(client);
    }

    /// Forget undo, redo and the log, keeping the document (scopes.md §4.3).
    /// Opening a scope replays its log onto the snapshot, which pushes every
    /// replayed transaction onto the undo stack; a reopened scope starts
    /// with nothing to undo, as any editor's freshly opened file does.
    pub fn clear_history(&mut self) {
        self.history.past.clear();
        self.history.future.clear();
        self.history.log.clear();
    }

    /// The logged transactions after `version`, oldest first, for the
    /// durable log's feed (scopes.md §4.2). `None` when the log no longer
    /// reaches back that far (the horizon dropped some): the caller cannot
    /// append, and must write a fresh snapshot instead.
    pub fn log_since(&self, version: Version) -> Option<Vec<&Transaction>> {
        if self.docs.authored.version() <= version {
            return Some(Vec::new());
        }
        let first = self.history.log.front()?;
        // Versions are consecutive across the log, so the first one after
        // `version` must still be in it.
        if first.version.0 > version.0 + 1 {
            return None;
        }
        let start = (version.0 + 1 - first.version.0) as usize;
        Some(self.history.log.range(start..).collect())
    }
}

/// A field of the `clock` facet.
fn clock_path(field: &str) -> LeafPath {
    LeafPath::new(FacetKind::Clock, field).expect("a clock field")
}

/// The nodes whose arguments `ops` set: an undo or redo of a state change
/// snaps those instances' machines.
fn args_set(ops: &[Op]) -> Vec<NodeId> {
    ops.iter()
        .filter_map(|o| match o {
            Op::Set { id, path, .. } if path.facet == facet::FacetKind::Args => Some(*id),
            Op::AddFacet { id, facet } if facet.kind() == facet::FacetKind::Args => Some(*id),
            _ => None,
        })
        .collect()
}

/// An owner's items as they enter and leave (`Store::advance_presence`).
#[derive(Clone, Default)]
struct Presence {
    enter_ms: f64,
    exit_ms: f64,
    items: BTreeMap<String, Present>,
}

#[derive(Clone)]
struct Present {
    /// 0, unseen, to 1, here.
    p: f64,
    leaving: bool,
    /// The element and index it had when last wanted.
    value: Value,
    index: f64,
}

/// Fold what an owner wants now into who is present: a new key enters
/// (from 0 when the owner has an `enter_ms` and was already showing, else
/// at once), a key no longer wanted leaves (kept while `exit_ms` runs, else
/// dropped), and one wanted again while leaving turns back from where it
/// is. Answers the keys to expand, the wanted ones first, with each one's
/// element.
/// Validate the final live virtual `embed` nodes touched by `vd` (ignoring any
/// transient intermediate-wave embed removed before reconciliation settled).
fn validate_virtual_embeds(doc: Tree<'_>, vd: &engine::views::ViewDelta) -> Vec<(NodeId, String)> {
    let mut embeds: BTreeSet<NodeId> = BTreeSet::new();
    for &(id, _, _, ty) in &vd.created {
        if ty.name() == "embed" && doc.is_live(id) {
            embeds.insert(id);
        }
    }
    for &(id, ..) in &vd.moved {
        if doc.is_live(id) && doc.ty_of(id).is_some_and(|t| t.name() == "embed") {
            embeds.insert(id);
        }
    }
    for leaf in &vd.slots {
        if matches!(leaf.path.facet, FacetKind::Embed | FacetKind::EmbedCamera)
            && doc.is_live(leaf.node)
            && doc.ty_of(leaf.node).is_some_and(|t| t.name() == "embed")
        {
            embeds.insert(leaf.node);
        }
    }
    let mut out = Vec::new();
    for id in embeds {
        if let Err(message) = composition::validate_embed(doc, id) {
            out.push((id, message));
        }
    }
    out
}

/// Read a repeat or conditional's 8 settling inputs (`each`, `count`, `key`,
/// `when.is`, `max`, `enter_ms`, `exit_ms`, `omit`), picking `enter_ms`/`exit_ms` from
/// `Repeat` when present and `When` otherwise (EN-7; replaces `REPEAT_INPUTS`).
fn repeat_inputs_of(doc: Tree<'_>, reactive: &graph::Reactive, r: NodeId) -> [Option<Value>; 8] {
    let timing_kind = if doc.has(r, FacetKind::Repeat) { FacetKind::Repeat } else { FacetKind::When };
    let get = |k: FacetKind, f: &'static str| reactive.read(doc, Leaf { node: r, path: LeafPath::new(k, f).expect("declared leaf") });
    [
        get(FacetKind::Repeat, "each"),
        get(FacetKind::Repeat, "count"),
        get(FacetKind::Repeat, "key"),
        get(FacetKind::When, "is"),
        get(FacetKind::Repeat, "max"),
        get(timing_kind, "enter_ms"),
        get(timing_kind, "exit_ms"),
        get(FacetKind::Repeat, "omit"),
    ]
}

/// A drawn repeat or conditional as a native cell (engine.md §3.6, EN-7):
/// reads whichever `Repeat` / `When` inputs exist on `repeat` through `Cx`
/// (recording both structural and value dependencies) and writes nothing.
#[derive(Debug)]
struct RepeatNative {
    repeat: NodeId,
    outputs: BTreeSet<Leaf>,
}

impl RepeatNative {
    fn new(repeat: NodeId) -> RepeatNative {
        RepeatNative { repeat, outputs: BTreeSet::new() }
    }
}

impl graph::Native for RepeatNative {
    fn producer(&self) -> ProducerId {
        ProducerId::ITEMS
    }
    fn outputs(&self) -> &BTreeSet<Leaf> {
        &self.outputs
    }
    fn keyed(&self) -> bool {
        true
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn compute(&self, cx: &mut graph::Cx<'_>) -> Result<BTreeMap<Leaf, Value>, graph::Failure> {
        let doc = cx.tree();
        let has_repeat = doc.has(self.repeat, FacetKind::Repeat);
        let has_when = doc.has(self.repeat, FacetKind::When);
        if has_repeat {
            for f in ["each", "count", "key", "max", "enter_ms", "exit_ms", "omit"] {
                let _ = cx.read(Leaf { node: self.repeat, path: LeafPath::new(FacetKind::Repeat, f).expect("declared leaf") });
            }
        }
        if has_when {
            for f in ["is", "enter_ms", "exit_ms"] {
                let _ = cx.read(Leaf { node: self.repeat, path: LeafPath::new(FacetKind::When, f).expect("declared leaf") });
            }
        }
        Ok(BTreeMap::new())
    }
}

/// One repeat's or conditional's settled items: their keys, the item values
/// it publishes, and its problems (`settle_repeats`).
#[derive(Clone, Debug, PartialEq)]
struct ItemsOf {
    keys: std::sync::Arc<Vec<expand::ItemKey>>,
    /// The items that show a code model's shapes: each one's node, the model and the shape's number.
    drawn: Vec<(NodeId, NodeId, u32)>,
    values: Vec<(Leaf, Value)>,
    problems: Vec<expand::Problem>,
}

/// What `was` settled to, made into what `now` does, when both are a list of
/// programs' shapes and nothing else: only where they differ is looked at.
/// `None` when it is not so simple.
fn respliced(was: &ItemsKey, got: &ItemsOf, now: &ItemsKey, r: NodeId, places: &drawn::Places) -> Option<(ItemsOf, drawn::Edit)> {
    let (Some(Value::List(old)), Some(Value::List(new))) = (&was.inputs[0], &now.inputs[0]) else { return None };
    let plain = now.is_repeat && now.shown && was.shown && was.is_repeat && was.max == now.max && was.inputs[1..] == now.inputs[1..] && !matches!(now.inputs[2], Some(Value::Fn(_))) && now.inputs[3].as_ref().is_none_or(|o| o.len() == Some(0));
    if !plain || new.len() > now.max || new.is_empty() || got.drawn.len() != old.len() || !got.values.is_empty() || !got.problems.is_empty() {
        return None;
    }
    let head = old.iter().zip(new.iter()).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (gone, came) = (head..old.len() - tail, &new[head..new.len() - tail]);
    let went: HashSet<NodeId> = got.drawn[gone.clone()].iter().map(|d| d.0).collect();
    let (mut keys, mut drawn, mut seen) = (Vec::with_capacity(came.len()), Vec::with_capacity(came.len()), HashSet::default());
    for e in came {
        let s = drawn::shape_of(e)?;
        let key = key_text(e.field("id")?);
        let scope = NodeId::item_scope(r, &key)?;
        // Two of one key are for the longer way to say.
        if !seen.insert(scope) || places.shows(r, scope) && !went.contains(&scope) {
            return None;
        }
        keys.push(expand::ItemKey { key: key.into(), drawn: Some((s.ty?, s.inert)) });
        drawn.push((scope, s.of, s.n));
    }
    let edit = drawn::Edit { at: gone.clone(), came: drawn.clone() };
    let mut all = ItemsOf { keys: got.keys.clone(), drawn: got.drawn.clone(), values: Vec::new(), problems: Vec::new() };
    std::sync::Arc::make_mut(&mut all.keys).splice(gone.clone(), keys);
    all.drawn.splice(gone, drawn);
    Some((all, edit))
}

/// What a repeat with no enter or exit timing settles from: its `each`,
/// `count` and `key`, whether it is a repeat, whether it shows, its `max`.
#[derive(Clone, Debug, PartialEq)]
struct ItemsKey {
    inputs: [Option<Value>; 4],
    is_repeat: bool,
    shown: bool,
    max: usize,
}

fn settle_presence(all: &mut BTreeMap<NodeId, Presence>, moving: &mut BTreeSet<NodeId>, r: NodeId, wanted: Vec<(String, Value)>, enter_ms: f64, exit_ms: f64) -> Vec<(String, Value)> {
    // Without time to come or go in, an item is there or it is not.
    if enter_ms == 0. && exit_ms == 0. {
        all.remove(&r);
        moving.remove(&r);
        return wanted;
    }
    let first = !all.contains_key(&r);
    let p = all.entry(r).or_default();
    (p.enter_ms, p.exit_ms) = (enter_ms, exit_ms);
    for (key, value) in &wanted {
        match p.items.get_mut(key) {
            Some(e) => {
                e.leaving = false;
                e.value = value.clone();
            }
            None => {
                p.items.insert(key.clone(), Present { p: if first || enter_ms <= 0.0 { 1.0 } else { 0.0 }, leaving: false, value: value.clone(), index: 0.0 });
            }
        }
    }
    let here: HashSet<&str> = wanted.iter().map(|(k, _)| k.as_str()).collect();
    p.items.retain(|key, e| {
        if here.contains(key.as_str()) {
            return true;
        }
        e.leaving = true;
        exit_ms > 0.0 && e.p > 0.0
    });
    if p.items.values().any(|e| e.leaving || e.p < 1.0) {
        moving.insert(r);
    } else {
        moving.remove(&r);
    }
    let mut out = wanted;
    let leaving: Vec<(String, Value)> = p.items.iter().filter(|(_, e)| e.leaving).map(|(k, e)| (k.clone(), e.value.clone())).collect();
    out.extend(leaving);
    out
}

/// Whether a set of this leaf changes a context provider's name or `provide`
/// flag (used by `run()`'s pre-commit `expand::check_context`).
fn names_context(path: &LeafPath) -> bool {
    path.facet == FacetKind::Name || (path.facet == FacetKind::Let && path.field == "provide")
}

/// An item's key from a value (reactivity.md §3.2): a number or quantity
/// by its digits, text by its characters, a node by its id.
fn key_text(v: &Value) -> String {
    let text = match v {
        Value::Number(n) => value::fmt_num(*n),
        Value::Quantity { si, .. } => value::fmt_num(*si),
        Value::Ref(id) => id.to_string().trim_start_matches('#').to_owned(),
        v => v.to_string(),
    };
    id::item_key(&text)
}

/// The key of each element of a repeat. With a `repeat.key` function, what
/// it gives for each; otherwise a node reference is its own key, a record's
/// `id` is, text is when the repeat is over a list of texts, and anything
/// else is keyed by index (numbers too: a series that slides would remake
/// every item on every change; give `key` to key numbers by value). An
/// error when two items share a key or the function fails.
fn item_keys(elements: &[Value], listed: bool, key: Option<&Value>) -> Result<Vec<String>, String> {
    let by_index = || (0..elements.len()).map(|k| k.to_string()).collect::<Vec<_>>();
    let keys: Vec<String> = match key {
        Some(Value::Fn(f)) if f.arity() == 1 => {
            f.apply_all(elements)
                .map_err(|err| format!("repeat.key failed: {err}"))?
                .iter()
                .map(key_text)
                .collect()
        }
        Some(Value::Fn(f)) => return Err(format!("repeat.key takes one item; this function takes {}", f.arity())),
        _ if !listed || elements.is_empty() => return Ok(by_index()),
        _ if elements.iter().all(|e| matches!(e, Value::Ref(_))) => elements.iter().map(key_text).collect(),
        _ if elements.iter().all(|e| e.field("id").is_some()) => elements.iter().map(|e| key_text(e.field("id").expect("checked"))).collect(),
        _ if elements.iter().all(|e| matches!(e, Value::Str(_) | Value::Enum(_))) => {
            let keys: Vec<String> = elements.iter().map(key_text).collect();
            // Repeated words are legitimate in a list of labels.
            let distinct: std::collections::BTreeSet<&String> = keys.iter().collect();
            if distinct.len() != keys.len() {
                return Ok(by_index());
            }
            keys
        }
        _ => return Ok(by_index()),
    };
    let distinct: std::collections::BTreeSet<&String> = keys.iter().collect();
    if distinct.len() != keys.len() {
        let twice = keys.iter().find(|k| keys.iter().filter(|x| x == k).count() > 1).cloned().unwrap_or_default();
        return Err(format!("two items share the key {twice}"));
    }
    Ok(keys)
}
