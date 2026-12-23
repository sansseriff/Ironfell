//! The bridge between the authored store and Bevy.
//!
//! ```text
//!   PendingTransactions ──sync_document──▶ Store ──reconcile──▶ entities
//!        ▲                                                        │
//!        │  one Set transaction on release                        │ optimistic
//!        └────────────── drag_commit ◀── drag_apply ◀─────────────┘ Transform
//! ```
//!
//! Three rules, from `plans/specs/document-spine.md` §10:
//!
//! - The store is authority. Bevy holds a projection of it: every materialised
//!   entity carries [`Provenance`] naming its node, and nothing else about the
//!   entity is durable.
//! - Gestures are intents. A drag moves the entity's `Transform` each frame for
//!   latency and emits one labelled transaction on release. The reconciler
//!   then rewrites the entity from the store, which is the same value.
//! - The reconciler consumes transactions, not diffs. The ids an applied
//!   transaction touched are read off its ops and inverse; only those nodes
//!   are re-examined.

pub mod capture;
pub mod chunks;
#[path = "../../../core/clock.rs"]
pub mod clock;
/// The document these tests measure: the old demo, thirty small pages.
#[cfg(test)]
const GALLERY: &str = include_str!("../../../tests/fixtures/gallery.json");
#[cfg(test)]
mod demo_tests;
#[cfg(test)]
mod scaling;
pub mod inspector;
pub mod gas;
mod highlight;
mod image_plane;
#[cfg(test)]
mod host_reference;
pub mod liveness;
mod materialize;
#[cfg(test)]
pub(crate) use materialize::setup_mesh_assets;
pub(crate) mod motion;
pub(crate) mod ui;
pub use materialize::EMPTY_HALF;
pub mod nest;
mod panel_views;
pub mod planes;
pub mod problems;
pub(crate) mod render;
pub(crate) mod raster_images;
mod spatial;
pub mod stats;
pub mod stress;
mod text;

use iron_document::Tree;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use iron_document::{NodeId, Op, Store, TransactionInput};
use std::collections::{BTreeMap, BTreeSet};

pub use highlight::{Highlights, update_highlights};
pub use nest::{EmbedImage, EmbedImages, EmbedView, EmbedViews};
pub use materialize::{Doc2d, Doc3d, Drawables, MeshAssets, MeshColor, Modes, Shape2d, path_outline};
pub(crate) use materialize::{IndexedGeometry, MeshAsset, validate_indexed_geometry};
pub use image_plane::ImageAssets;
pub(crate) use image_plane::{Plane as ImagePlaneSpec, YOrientation, has_missing_image_entity, source_uv};
#[cfg(test)]
pub(crate) use image_plane::image_half_size;
#[cfg(test)]
pub(crate) use image_plane::sha256_hex as image_plane_sha256_for_test;
pub use panel_views::{CompositionLayers, FocusRequests, InComposition, ViewCameras, PanelView, PanelViews};
pub(crate) use panel_views::resolve_panel_views;
pub use render::{DocumentPanelLayer, LIT_HOVERED, LIT_SELECTED, render_document_layer};
pub use spatial::{SpatialScene, flush as flush_spatial};

/// The authored store, as a resource. Reads go through `.0.tree()`;
/// writes go through [`PendingTransactions`], never through here.
#[derive(Resource)]
pub struct DocumentStore(pub Store);

/// Transactions queued for the next sync (`sync_document`). Anything that wants to change
/// authored state pushes here: gestures, keyboard commands, the FFI, the
/// model surface.
#[derive(Resource, Default)]
pub struct PendingTransactions(pub Vec<TransactionInput>);

impl PendingTransactions {
    pub fn push(&mut self, label: impl Into<String>, actor: iron_document::Actor, ops: Vec<Op>) {
        self.0.push(TransactionInput {
            label: label.into(),
            actor,
            ts: 0, // stamped from the clock at sync
            idempotency_key: None,
            ops,
            exact: false,
        });
    }
}

/// A scope keeps its clipboard identity across reloads. Work addressed to a
/// particular store must expire even on a same-scope, same-version reload.
#[derive(Resource)]
pub struct DocumentOrigin {
    pub clipboard: String,
    pub instance: String,
}

impl DocumentOrigin {
    pub fn fresh() -> Self {
        Self::for_scope(None)
    }

    pub fn for_scope(scope: Option<iron_document::ScopeId>) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let instance = format!("{}-{}", crate::host_services::origin_token(), NEXT.fetch_add(1, Ordering::Relaxed));
        let clipboard = scope.map_or_else(|| instance.clone(), |s| format!("scope:{s}"));
        Self { clipboard, instance }
    }
}

impl Default for DocumentOrigin {
    fn default() -> Self {
        DocumentOrigin::fresh()
    }
}

/// Names the document node an entity materialises.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provenance(pub NodeId);

/// `NodeId ↔ Entity`.
#[derive(Resource, Default)]
pub struct NodeMap {
    to_entity: HashMap<NodeId, Entity>,
    to_node: HashMap<Entity, NodeId>,
}

impl NodeMap {
    pub fn entity(&self, id: NodeId) -> Option<Entity> {
        self.to_entity.get(&id).copied()
    }

    pub fn node(&self, e: Entity) -> Option<NodeId> {
        self.to_node.get(&e).copied()
    }

    /// How many document nodes have an entity.
    pub fn len(&self) -> usize {
        self.to_entity.len()
    }

    pub fn is_empty(&self) -> bool {
        self.to_entity.is_empty()
    }

    pub fn ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.to_entity.keys().copied()
    }

    fn insert(&mut self, id: NodeId, e: Entity) {
        self.to_entity.insert(id, e);
        self.to_node.insert(e, id);
    }

    fn remove(&mut self, id: NodeId) -> Option<Entity> {
        let e = self.to_entity.remove(&id)?;
        self.to_node.remove(&e);
        Some(e)
    }

    fn drain(&mut self) -> Vec<Entity> {
        self.to_node.clear();
        self.to_entity.drain().map(|(_, e)| e).collect()
    }
}

/// End of a value gesture (a slider scrub): turn the store's previews into
/// one transaction, or drop them.
#[derive(Debug, Clone, PartialEq)]
pub enum GestureRequest {
    Commit(String),
    /// Commit, then fold the commit into transaction `.1` before it: an
    /// Alt-drag's duplicate and its move are one edit.
    CommitMerged(String, iron_document::Version),
    Cancel,
}

#[derive(Resource, Default)]
pub struct GestureRequests(pub Vec<GestureRequest>);

/// A store to replace the current one, already parsed, validated and (for
/// a scope) replayed by the FFI. Applied by the sync before that frame's
/// transactions; history is discarded with the old document.
#[derive(Resource, Default)]
pub struct PendingLoad(pub Option<Store>);

/// What the reconciler rewrote since the 2D layer last drew: the nodes, and
/// whether the tree's shape (hence painter order) changed. Both reconcile
/// passes add to it; rendering takes it, decides what to redraw and reports
/// what it did. Roadmap stage H turns this into culling and damage.
#[derive(Resource, Default, Debug)]
pub struct DocumentChanges {
    pub nodes: BTreeSet<NodeId>,
    pub structure: bool,
    /// The nodes whose structure changed: made, gone or moved, with their
    /// parents. Empty with `structure` set means anything may have (a load).
    pub shaped: BTreeSet<NodeId>,
}

impl DocumentChanges {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && !self.structure
    }

    pub fn take(&mut self) -> DocumentChanges {
        std::mem::take(self)
    }
}

/// What the store reported moved (`Store::take_changes`), kept per consumer
/// until each has used it. The reconciler (`sync_document`) and the spatial
/// scene (`spatial::prepare_spatial`) run at different points of a frame;
/// either may take the store's changes, and neither takes what the other
/// still needs (reactive-engine.md §12.2).
#[derive(Resource, Default)]
pub struct ChangeInbox {
    reconcile: iron_document::Changes,
    spatial: iron_document::geom::GeometryChanges,
}

impl ChangeInbox {
    /// Take what the store has, for both consumers.
    pub fn pull(&mut self, store: &mut Store) {
        let mut c = store.take_changes();
        self.spatial.merge(std::mem::take(&mut c.geometry));
        self.reconcile.merge(c);
    }

    /// Something waits for the reconciler.
    pub fn reconcile_pending(&self) -> bool {
        !self.reconcile.is_empty()
    }

    pub fn take_reconcile(&mut self) -> iron_document::Changes {
        std::mem::take(&mut self.reconcile)
    }

    pub fn take_spatial(&mut self) -> iron_document::geom::GeometryChanges {
        std::mem::take(&mut self.spatial)
    }
}

/// Monotonic projection generation, including resolved previews and document
/// replacement. Unlike DocumentChanges this is never drained by rendering.
/// Consumers can retain derived geometry across unchanged frames.
///
/// The second field counts the same changes by where they draw
/// ([`nest::Home`]), so a consumer about one view can ignore the rest
/// ([`GeometryRevision::of_view`]).
#[derive(Resource, Default)]
pub struct GeometryRevision(pub u64, BTreeMap<nest::Home, u64>);

impl GeometryRevision {
    /// Bump for a change to `nodes`, by the compositions they draw in.
    fn touch(&mut self, doc: Tree<'_>, nodes: &BTreeSet<NodeId>) {
        self.0 = self.0.wrapping_add(1);
        // A copy removed outright is no longer in the tree; its parent is
        // named with it (`Changes::nodes`), so where it drew is counted.
        for &n in nodes.iter().filter(|&&n| doc.node(n).is_some()) {
            let r = self.1.entry(nest::home(doc, n)).or_default();
            *r = r.wrapping_add(1);
        }
    }

    /// Bump for a change to everything (a new document).
    fn touch_all(&mut self) {
        self.0 = self.0.wrapping_add(1);
        let r = self.1.entry(nest::Home::Unknown).or_default();
        *r = r.wrapping_add(1);
    }

    /// A stamp for what a 2D view shows: the revisions of the compositions
    /// it draws (its own and what its embeds show, to any depth), and
    /// changes of unknown home. A change anywhere
    /// else, a Stats tick beside a large drawing, leaves it alone
    /// (render-cache.md §4.3).
    pub fn of_view(&self, doc: Tree<'_>, view: &PanelView) -> u64 {
        let get = |h: nest::Home| self.1.get(&h).copied().unwrap_or(0);
        let mut stamp = get(nest::Home::Unknown);
        for c in nest::shown_compositions(doc, view.composition) {
            stamp = stamp.wrapping_add(get(nest::Home::Composition(c)));
        }
        stamp
    }
}

/// Bevy's transform propagation, timed from outside its set. Document nodes
/// are flat entities with store-written transforms, so after vision 10 phase
/// 2 this covers only Bevy-native hierarchies (cameras, layers, gizmos).
#[derive(Resource, Default)]
struct PropagateTimer(Option<bevy::platform::time::Instant>);

fn propagate_begin(mut timer: ResMut<PropagateTimer>) {
    timer.0 = Some(bevy::platform::time::Instant::now());
}

fn propagate_end(mut timer: ResMut<PropagateTimer>) {
    if let Some(start) = timer.0.take() {
        crate::perf::record(crate::perf::Phase::Propagate, start.elapsed().as_secs_f32() * 1000.0);
    }
}

/// The last version the reconciler has caught up to. Anything the log holds
/// past it, however it was applied (queued transaction, undo, a synchronous
/// FFI apply from the model surface), is reconciled on the next sync.
#[derive(Resource, Default)]
pub struct SyncedVersion(pub iron_document::Version);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryOp {
    Undo,
    Redo,
}

/// Undo and redo requests, queued by the shell through the FFI and applied
/// by the document sync after that frame's transactions. Undo is itself a
/// transaction on the same log (plans/specs/document-spine.md §6.4), so the
/// reconciler treats it like any other.
#[derive(Resource, Default)]
pub struct HistoryRequests(pub Vec<HistoryOp>);

/// Whether a Latency view has asked for its session composition
/// (`standard::latency_ops`, `engine_api::document_latency`). Once set it
/// stays set, so the composition is rebuilt after a load replaces the store.
#[derive(Resource, Default)]
pub struct LatencyRequested(pub bool);

pub struct DocumentPlugin;

impl Plugin for DocumentPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DocumentStore(Store::new()))
            .init_resource::<PendingTransactions>()
            .init_resource::<capture::Captures>()
            .init_resource::<LatencyRequested>()
            .init_resource::<NodeMap>()
            .init_resource::<Drawables>()
            .init_resource::<Modes>()
            .init_resource::<DocumentChanges>()
            .init_resource::<ui::UiChanges>()
            .init_resource::<ui::UiInterests>()
            .init_resource::<GeometryRevision>()
            .init_resource::<chunks::Chunks>()
            .init_resource::<inspector::InspectorOptions>()
            .init_resource::<PropagateTimer>()
            .init_resource::<SpatialScene>()
            .init_resource::<ChangeInbox>()
            .init_resource::<HistoryRequests>()
            .init_resource::<PendingLoad>()
            .init_resource::<GestureRequests>()
            .init_resource::<SyncedVersion>()
            .init_resource::<DocumentOrigin>()
            .init_resource::<PanelViews>()
            .init_resource::<Highlights>()
            .init_resource::<ViewCameras>()
            .init_resource::<EmbedViews>()
            .init_resource::<EmbedImages>()
            .init_resource::<raster_images::RasterImages>()
            .init_resource::<ImageAssets>()
            .init_resource::<FocusRequests>()
            .init_resource::<CompositionLayers>()
            .init_resource::<materialize::MeshMaterials>()
            .init_resource::<gas::GasSim>()
            .init_resource::<liveness::LiveSources>()
            .init_resource::<liveness::Liveness>()
            .add_plugins(planes::PlanePlugin)
            .add_systems(Startup, (materialize::setup_mesh_assets, text::want_default_font))
            // Before input collection, so a transaction queued last frame is
            // visible to this frame's picking. Producers publish first, so
            // their signals reconcile with everything else this frame.
            .add_systems(PreUpdate, (gas::step_and_publish, motion::advance, text::refresh_text, sync_document, materialize::decide_modes, materialize::sync_live, panel_views::resolve_panel_views, motion::observe).chain())
            .add_systems(Update, (materialize::build_line_meshes, materialize::assign_mesh_materials))
            .add_systems(
                PostUpdate,
                (
                    // After the post-tool sync (`bevy_app`), which re-resolves
                    // the views a pan or zoom just moved.
                    render::sync_document_views.after(panel_views::resolve_panel_views).before(render::render_document_layer),
                    // Planes: after transforms (they project their corners)
                    // and before the 2D layer draws their views.
                    planes::sync_planes.after(TransformSystems::Propagate).before(render::render_document_layer),
                    spatial::prepare_spatial.after(TransformSystems::Propagate).before(render::render_document_layer).before(crate::bevy_app::select::draw_select_overlay),
                    render::render_document_layer.after(TransformSystems::Propagate),
                    raster_images::sync_raster_images.after(TransformSystems::Propagate).before(render::render_document_layer),
                    capture::advance.after(spatial::prepare_spatial).before(render::render_document_layer),
                    inspector::draw_render_inspectors.after(render::render_document_layer),
                    propagate_begin.before(TransformSystems::Propagate).after(sync_document),
                    propagate_end.after(TransformSystems::Propagate).before(spatial::prepare_spatial),
                    // The store's world transforms must agree with Bevy's
                    // (constraint-system.md §4.3); checked whenever one moves.
                    // Where each 3D embed sits on screen this frame; its
                    // camera follows in the same frame (scene3d).
                    nest::collect_embed_views.after(TransformSystems::Propagate),
                    // What free-runs this frame (free-running.md): after the
                    // embed views, before the cameras it wakes.
                    liveness::compute_liveness.after(nest::collect_embed_views),
                ),
            )
            .add_systems(Last, (report_late_work, problems::report_problems, ui::publish));
    }
}

/// Apply every pending transaction and history request, then reconcile the
/// nodes they touched.
///
/// It runs twice a frame. In `PreUpdate` it takes what arrived from outside
/// since the last frame (the FFI, the model surface, producers). In
/// `PostUpdate`, right after the tools (`bevy_app`'s `GestureSystems`), it
/// takes what the tools just queued, so a pen click, a drawn shape, a delete,
/// an undo or a gesture's commit reaches the screen in the frame of its
/// input, and it drains a drag's previews before transform propagation
/// (constraint-system.md §8.2). Anything queued after that second run waits a
/// frame; [`report_late_work`] says so.
pub(crate) fn sync_document(
    events: Res<crate::host_events::HostEvents>,
    mut store: ResMut<DocumentStore>,
    mut pending: ResMut<PendingTransactions>,
    mut history: ResMut<HistoryRequests>,
    mut load: ResMut<PendingLoad>,
    mut gestures: ResMut<GestureRequests>,
    mut synced: ResMut<SyncedVersion>,
    mut map: ResMut<NodeMap>,
    mut changes: ResMut<DocumentChanges>,
    mut geometry_revision: ResMut<GeometryRevision>,
    mut layers: ResMut<CompositionLayers>,
    mut commands: Commands,
    assets: Option<Res<MeshAssets>>,
    time: Res<Time>,
    mut origin: ResMut<DocumentOrigin>,
    (mut drawables, modes, mut ui, mut timeline, clear, latency, mut library_light, mut session_seen, mut inbox, mut spatial, mut catch_up_seen, image_assets): (ResMut<Drawables>, Res<Modes>, ResMut<ui::UiChanges>, Local<Option<(NodeId, iron_document::timeline_view::Plan)>>, Res<ClearColor>, Res<LatencyRequested>, Local<Option<bool>>, Local<u64>, ResMut<ChangeInbox>, ResMut<SpatialScene>, Local<u64>, Option<ResMut<ImageAssets>>),
) {
    // The timeline follows the shell's theme, which sets the clear colour
    // (`engine_api::set_dark_mode`).
    let light = clear.0 == crate::bevy_app::CANVAS_LIGHT;
    // Colour tokens resolve for the same theme (palette.rs); a switch
    // republishes them, and what uses them redraws as any change does.
    if store.0.dark() == light {
        store.0.set_theme(!light);
    }
    // A session page by name, from the document's index of root names
    // (`EN-10`).
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    use crate::vector::probe::{Timer, count, sync_stage};
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let _sync = Timer::new(sync_stage("sync early", "sync late"));
    let session_named = |doc: Tree<'_>, name: &str| doc.roots_named(name).iter().any(|r| r.is_session());
    let build_latency = latency.0 && !session_named(store.0.tree(), iron_document::standard::LATENCY);
    let images_arrived = image_assets.as_ref().is_some_and(|a| a.has_arrived());
    if pending.0.is_empty()
        && timeline.as_ref().is_none_or(|(_, p)| p.light == light)
        // The focused composition changed: the timeline lists its clips.
        && timeline.as_ref().is_none_or(|(_, p)| p.focus == store.0.timeline_focus())
        // A timeline skipped while hidden is planned when shown again.
        && timeline.as_ref().is_none_or(|(c, p)| !p.is_stale() || !store.0.shows(*c))
        && *library_light == Some(light)
        && history.0.is_empty()
        && load.0.is_none()
        && gestures.0.is_empty()
        && !store.0.changes_pending()
        && !inbox.reconcile_pending()
        && store.0.authored().version() == synced.0
        // The session alone changing counts: the timeline draws what is
        // selected (a transition's picked slices).
        && store.0.session_version() == *session_seen
        && !build_latency
        && !images_arrived
    {
        return;
    }
    // A pass with only previewed values to drain is a drag frame, timed
    // apart from applying transactions.
    let previews_only = pending.0.is_empty() && history.0.is_empty() && load.0.is_none() && gestures.0.is_empty() && !images_arrived && store.0.authored().version() == synced.0;
    let _timing = crate::perf::span(if previews_only { crate::perf::Phase::GestureReconcile } else { crate::perf::Phase::Sync });
    let now = time.elapsed().as_millis() as u64;
    let mut affected: BTreeSet<NodeId> = BTreeSet::new();
    let mut structure = false;
    let mut reloaded = false;
    let version_before = synced.0;
    if let Some(mut loaded) = load.0.take() {
        geometry_revision.touch_all();
        structure = true;
        reloaded = true;
        // Everything materialised belongs to the old document. Tear it all
        // down rather than diffing: ids may coincide with different types.
        for e in map.drain() {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.try_despawn();
            }
        }
        drawables.0.clear();
        // The host's answers to the old store's requests must not land in
        // this one: it numbers after them, and the host drops what is in flight.
        loaded.continue_query_seq(store.0.query_seq());
        motion::reset_queries(&events);
        store.0 = loaded;
        // What was waiting belongs to the old document; the spatial scene
        // rebuilds for the new one.
        *inbox = ChangeInbox::default();
        inbox.spatial.structure = true;
        *origin = DocumentOrigin::for_scope(store.0.scope());
        synced.0 = store.0.authored().version();
        affected.extend(store.0.tree().live_nodes().map(|n| n.id));
        debug!(
            target: "iron_debug",
            "loaded document v{} ({} live nodes)",
            store.0.authored().version().0,
            affected.len()
        );
    }
    for mut input in pending.0.drain(..) {
        if input.ts == 0 {
            input.ts = now;
        }
        let label = input.label.clone();
        if let Err(errors) = store.0.apply(input) {
            for e in errors {
                warn!("transaction {label:?} rejected: {e}");
            }
        }
    }
    for g in gestures.0.drain(..) {
        match g {
            GestureRequest::Commit(label) => {
                if let Some(Err(errors)) = store.0.commit_gesture(label, iron_document::Actor::Human, now) {
                    for e in errors {
                        warn!("gesture rejected: {e}");
                    }
                }
            }
            GestureRequest::CommitMerged(label, before) => match store.0.commit_gesture(label.clone(), iron_document::Actor::Human, now) {
                Some(Ok(_)) => {
                    store.0.merge_with_previous(before, label);
                }
                Some(Err(errors)) => {
                    for e in errors {
                        warn!("gesture rejected: {e}");
                    }
                }
                None => {}
            },
            GestureRequest::Cancel => store.0.cancel_gesture(),
        }
    }
    for op in history.0.drain(..) {
        let result = match op {
            HistoryOp::Undo => store.0.undo(now),
            HistoryOp::Redo => store.0.redo(now),
        };
        match result {
            None => debug!(target: "iron_debug", "nothing to {op:?}"),
            Some(Ok(_)) => {}
            Some(Err(errors)) => {
                for e in errors {
                    warn!("{op:?} rejected: {e}");
                }
            }
        }
    }
    // Everything the log gained since the last sync, whoever applied it. These
    // event lines are DEBUG on `iron_debug` (`?bevy=debuglog` / RUST_LOG).
    for tx in store.0.history().log().filter(|tx| tx.version > synced.0) {
        debug!(target: "iron_debug", "applied {:?} ({} ops, {:?}) -> v{}", tx.label, tx.ops.len(), tx.actor, tx.version.0);
        if let Some(s) = &tx.solver {
            // The cause line the model hears (CS §9.1): who drove what, which
            // clusters re-solved; inferred values are on demand, never pushed.
            let list = |ids: &[NodeId]| ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(" ");
            debug!(
                target: "iron_debug",
                "{:?} by {:?}: cluster {} re-solved; moved {} node(s): {}{}",
                tx.label,
                tx.actor,
                list(&s.clusters),
                s.moved.len(),
                list(&s.moved),
                if s.unmet.is_empty() {
                    String::new()
                } else {
                    format!("; unmet: {}", s.unmet.iter().map(|u| format!("{} wanted {} got {}", u.leaf, u.requested, u.solved)).collect::<Vec<_>>().join(", "))
                }
            );
        }
    }
    // The Library tab's composition (component-authoring.md §6): session
    // state, built when missing (at start, and after a load replaces the store).
    // The Latency view's (rendering/latency-view.md) only once a Latency
    // view has asked for it (`LatencyRequested`).
    let latency_build: Option<(&str, fn(NodeId, iron_document::OrderKey) -> Vec<Op>)> = latency.0.then_some((iron_document::standard::LATENCY, iron_document::standard::latency_ops));
    for (name, build) in [(iron_document::standard::LIBRARY, iron_document::standard::library_ops as fn(NodeId, iron_document::OrderKey) -> Vec<Op>)].into_iter().chain(latency_build) {
        if !session_named(store.0.tree(), name) {
            let doc = store.0.tree();
            let first = doc.next_session_ids(1)[0];
            let order = doc.roots().last().and_then(|&r| doc.live(r)).map_or_else(iron_document::OrderKey::first, |n| iron_document::OrderKey::after(&n.order));
            let ops = build(first, order);
            match store.0.apply_session(ops) {
                Ok(()) => {
                    if name == iron_document::standard::LIBRARY {
                        *library_light = None;
                    }
                }
                Err(e) => warn!("{name} composition: {e}"),
            }
        }
    }
    // The Library is built in the light theme's colours; its cards and
    // labels follow the shell's theme as the timeline does.
    if *library_light != Some(light) {
        let ops = iron_document::standard::library_theme_ops(store.0.tree(), light);
        if let Err(e) = store.0.apply_session(ops) {
            warn!("library theme: {e}");
        }
        *library_light = Some(light);
    }
    // The timeline (timeline.md §4.3): a session composition generated from
    // the clips, regenerated when what it shows changes.
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let _timeline = Timer::new(sync_stage("timeline early", "timeline late"));
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let before_timeline = store.0.session_version();
    // Probe-only upper bound for uninterrupted fixture playback. A real cache
    // also needs invalidation from resolved lanes, errors and axis changes.
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let reuse = crate::vector::probe::TIMELINE.get()
        && !reloaded && store.0.authored().version() == version_before
        && store.0.pinned_state().is_none()
        && timeline.as_ref().is_some_and(|(c, p)| !p.is_stale() && p.inside.is_none()
            && p.light == light && p.focus == store.0.timeline_focus() && store.0.shows(*c));
    #[cfg(not(all(feature = "coax-probe", target_arch = "wasm32")))]
    let reuse = false;
    let timeline_result = if reuse {
        Ok(None)
    } else {
        iron_document::timeline_view::sync_themed(&mut store.0, &mut timeline, light)
    };
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    {
        drop(_timeline);
        count("timeline reused", reuse as usize);
        count(sync_stage("timeline early visible", "timeline late visible"),
            timeline.as_ref().is_some_and(|(id, _)| store.0.shows(*id)) as usize);
        count(sync_stage("timeline early unchanged", "timeline late unchanged"),
            (!reuse && matches!(&timeline_result, Ok(None))) as usize);
        count(sync_stage("timeline early session changes", "timeline late session changes"),
            (before_timeline != store.0.session_version()) as usize);
    }
    if let Err(e) = timeline_result {
        warn!("timeline composition: {e}");
    }

    synced.0 = store.0.authored().version();
    *session_seen = store.0.session_version();
    // Everything that moved since the last sync, however it was applied
    // (queued transaction, undo, a synchronous FFI apply from the model
    // surface, a session op, a repeat following a drag, a published value):
    // its nodes are rewritten (reactive-engine.md §12.2).
    inbox.pull(&mut store.0);
    spatial.bypass_change_detection().unreconciled = false;
    let moved = inbox.take_reconcile();
    affected.extend(moved.nodes());
    // A load spawns everything, and a spawn always builds.
    let mut rebuild = materialize::mesh_rebuilds(&moved);
    if let Some(mut image_assets) = image_assets {
        if reloaded { image_assets.retain_document(&store.0); }
        let arrived = image_assets.take_arrived();
        if !arrived.is_empty() {
            let nodes = image_plane::nodes_for_hashes(&store.0, &arrived);
            affected.extend(&nodes);
            rebuild.extend(nodes);
        }
    }
    let mut shaped: BTreeSet<NodeId> = moved.created.iter().chain(&moved.loaded).chain(&moved.unloaded).copied().collect();
    for &(n, p) in moved.removed.iter().chain(&moved.moved) {
        shaped.insert(n);
        shaped.extend(p);
    }
    shaped.extend(moved.structure.iter().flatten().copied());
    structure |= moved.structural();
    // A read reached more than four resting pages it could not predict
    // (`Store::catch_up_overruns`): what it read may be behind until shown.
    let overruns = store.0.catch_up_overruns();
    if overruns > *catch_up_seen {
        warn!("a read reached more than four resting pages it could not predict ({overruns} so far); values may be behind until those pages are shown");
        *catch_up_seen = overruns;
    }
    let version = store.0.authored().version();
    if version != version_before {
        events.document_changed(version.0 as u32);
    }
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    {
        crate::vector::probe::affected(&affected);
        count(sync_stage("early passes", "late passes"), 1);
        count(sync_stage("early nodes", "late nodes"), affected.len());
        count(sync_stage("early rebuild", "late rebuild"), rebuild.len());
        count(sync_stage("early empty", "late empty"), affected.is_empty() as usize);
    }
    ui.record(&store.0, &affected, structure);
    if affected.is_empty() {
        return;
    }
    geometry_revision.touch(store.0.tree(), &affected);
    let Some(assets) = assets else {
        warn!("mesh assets missing; cannot reconcile");
        return;
    };
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let _materialize = Timer::new(sync_stage("materialize early", "materialize late"));
    materialize::reconcile(&store.0, &affected, &rebuild, &mut map, &mut layers, &mut commands, &assets, &mut drawables, &modes);
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    drop(_materialize);
    changes.nodes.extend(affected);
    // A load names no shapes: everything may have changed.
    if reloaded || (structure && shaped.is_empty()) {
        changes.shaped.clear();
        changes.structure = true;
    } else if !changes.structure || !changes.shaped.is_empty() {
        changes.shaped.extend(shaped);
        changes.structure |= structure;
    }
}

/// Warn about interaction work left for the next frame: requests queued
/// after the post-tool [`sync_document`], or a view whose pan or zoom moved
/// after its views were resolved. Either one is drawn a frame late. The FFI
/// queues between frames, so at `Last` all of these should be empty.
fn report_late_work(
    pending: Res<PendingTransactions>,
    history: Res<HistoryRequests>,
    gestures: Res<GestureRequests>,
    cameras: Res<ViewCameras>,
    views: Res<PanelViews>,
    dpr: Res<crate::Dpr>,
) {
    let mut late: Vec<String> = Vec::new();
    late.extend(pending.0.iter().map(|t| format!("transaction {:?}", t.label)));
    if !history.0.is_empty() {
        late.push(format!("{} history request(s)", history.0.len()));
    }
    if !gestures.0.is_empty() {
        late.push(format!("{} gesture request(s)", gestures.0.len()));
    }
    for v in &views.0 {
        if let Some(c) = cameras.0.get(&v.panel)
            && (c.pan != v.pan || c.scale(dpr.0) != v.zoom)
        {
            late.push(format!("panel {} pan/zoom", v.panel));
        }
    }
    if !late.is_empty() {
        warn!("queued after this frame's sync, drawn a frame late: {}", late.join(", "));
    }
}

