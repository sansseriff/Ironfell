// Exactly one graphics backend, enforced at compile time.
//
// Neither mistake is visible at runtime until the app fails to start, and the
// "both" case is the dangerous one: bevy's WebGL2 support is gated on
// `all(feature = "webgl", ..., not(feature = "webgpu"))`, so a build with both
// features compiles the WebGL2 paths out, asks for `Backends::BROWSER_WEBGPU`,
// and dies looking for an adapter. Cargo features unify across the dependency
// graph, so anything that pulls `bevy/webgpu` transitively could do this to the
// WebGL2 build without touching this crate.
#[cfg(all(feature = "webgpu", feature = "webgl2"))]
compile_error!(
    "features `webgpu` and `webgl2` are mutually exclusive: bevy compiles its \
     WebGL2 paths out when `webgpu` is present, producing a build that cannot \
     acquire an adapter. Build each target separately."
);

#[cfg(all(feature = "native", any(feature = "webgpu", feature = "webgl2", target_arch = "wasm32")))]
compile_error!("the native feature requires a native target and cannot be combined with a web backend");

#[cfg(not(any(feature = "webgpu", feature = "webgl2", feature = "native")))]
compile_error!(
    "no graphics backend selected: use `--features native`, `webgpu`, or `webgl2`."
);

use bevy::{
    ecs::system::SystemState, prelude::*,
    window::WindowCloseRequested,
};
use std::ops::{Deref, DerefMut};

// original web ffi module
#[cfg(target_arch = "wasm32")]
mod web_ffi;
#[cfg(target_arch = "wasm32")]
pub use web_ffi::*;

#[cfg(target_arch = "wasm32")]
mod canvas_view;
pub mod surface;
pub mod engine_api;
pub mod engine_dispatch;
#[cfg(debug_assertions)]
mod document_replies;
#[cfg(debug_assertions)]
mod ui_replies;
#[cfg(debug_assertions)]
#[path = "reply_checks.generated.rs"]
mod reply_checks;
pub mod engine_protocol;
pub mod host_events;
mod render_loss;
mod host_services;

pub mod panels;

// ray_pick legacy module removed (superseded by new picking systems)

pub mod bevy_app; // expose init_app and related types
pub use bevy_app::*; // re-export init_app symbols






#[path = "../../core/render/retained_buffer.rs"]
mod retained_buffer;
// The 2D vector rendering seam: display lists in, backend-rendered pixels out.
mod vector;
#[cfg(all(feature = "mesh-bench", not(target_arch = "wasm32")))]
pub use vector::qualification;

// The authored store's runtime projection: reconciler, provenance, writeback.
pub mod document_bridge;
#[cfg(test)]
mod alloc_count;
#[cfg(test)]
#[global_allocator]
static COUNTING: alloc_count::Counting = alloc_count::Counting;

mod camera_controller;

// Per-phase CPU timings for the render benchmark (`__iron.timings`).
pub mod perf;
// Warnings and errors kept for Settings → Developer → Log.
pub mod engine_log;

// How often each view renders, for the FPS readout (`frame_stats`).
mod view_rates;

pub struct WorkerApp {
    pub app: App,
    /// 手动包装事件需要
    pub window: Entity,
    pub scale_factor: f32,
    /// Frames run so far: the first runs `Main` whole (its startup
    /// schedules), later ones run its schedules one by one, timed.
    frames: u64,
}

impl Deref for WorkerApp {
    type Target = App;

    fn deref(&self) -> &Self::Target {
        &self.app
    }
}

impl DerefMut for WorkerApp {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.app
    }
}

impl WorkerApp {
    pub fn new(mut app: App, window: Entity) -> Self {
        // Rendering is optional per frame; simulation must keep its own
        // monotonic clock even when no render timestamp arrives. With no
        // receiver, Bevy's time_system uses Instant::now and its render-side
        // sender intentionally ignores a disconnected receiver (Bevy 0.19).
        app.world_mut().remove_resource::<bevy::time::TimeReceiver>();
        Self {
            app,
            window,
            scale_factor: 1.0,
            frames: 0,
        }
    }

/// One frame. With render on demand (`RedrawNeeded`), the main world runs,
    /// decides at the end of its schedule whether anything the window shows
    /// changed, and only then are the render world's extraction and rendering
    /// run; otherwise the window keeps its last picture. The same steps as
    /// `App::update`, with the sub-apps made conditional.
    pub fn frame(&mut self) {
        let start = bevy::platform::time::Instant::now();
        if !self.app.world().contains_resource::<RedrawNeeded>() {
            self.app.update();
            crate::perf::end_frame(start);
            return;
        }
        let first = self.frames == 0;
        self.frames += 1;
        if self.frames == 30 {
            crate::perf::count_systems(&mut self.app);
        }
        let subs = self.app.sub_apps_mut();
        if first {
            subs.main.run_default_schedule();
        } else {
            // What `Main::run_main` does after its first run, with each
            // schedule timed (`perf::schedule`): the frame's fixed cost by
            // schedule (handoff-render.md §3, finding 8).
            subs.main.world_mut().resource_scope(|world, order: bevy::ecs::world::Mut<bevy::app::MainScheduleOrder>| {
                for &label in &order.labels {
                    let t = bevy::platform::time::Instant::now();
                    let _ = world.try_run_schedule(label);
                    crate::perf::schedule(label, t);
                }
            });
        }
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        crate::vector::probe::retained::wake(subs.main.world_mut());
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        if crate::vector::probe::lifecycle::forced() {
            subs.main.world_mut().resource_mut::<RedrawNeeded>().now = true;
        }
        let redraw = subs.main.world().get_resource::<RedrawNeeded>().is_none_or(|r| r.now);
        if redraw {
            #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
            if crate::vector::probe::live(subs) || crate::vector::probe::lifecycle::alternate(start) {
                subs.main.world_mut().clear_trackers();
                crate::perf::end_frame(start);
                return;
            }
            for (_, sub) in subs.sub_apps.iter_mut() {
                let t = bevy::platform::time::Instant::now();
                sub.extract(subs.main.world_mut());
                crate::perf::schedule_named("render: extract", t);
                let t = bevy::platform::time::Instant::now();
                sub.update();
                crate::perf::schedule_named("render: update", t);
                #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
                crate::vector::probe::validity::observe(subs.main.world_mut(), sub.world_mut());
            }
        }
        subs.main.world_mut().clear_trackers();
        crate::perf::end_frame(start);
    }

    pub fn to_physical_size(&self, x: f32, y: f32) -> Vec2 {
        Vec2::new(x * self.scale_factor, y * self.scale_factor)
    }

    /// Host diagnostics: whether the latest frame submitted the render sub-app.
    pub fn rendered_last_frame(&self) -> bool {
        self.world().get_resource::<RedrawNeeded>().is_none_or(|r| r.now)
    }
}

/// Render on demand (plans/specs/view-textures.md): whether this frame changed
/// anything the window shows. When it did not, the frame loop runs only the
/// main world and the window keeps its last picture, so an idle frame costs
/// no GPU work at any resolution. Only installed with view textures, where
/// every view keeps its own texture between frames.
#[derive(Resource, Debug)]
pub(crate) struct RedrawNeeded {
    pub now: bool,
    /// Frames still to render after the last change: per-view state settles
    /// over a frame or two, as for a woken 3D view.
    linger: u8,
}

impl Default for RedrawNeeded {
    fn default() -> Self {
        // Render the first frames unconditionally while everything appears.
        RedrawNeeded { now: true, linger: 30 }
    }
}

/// Decide, at the end of the main world's frame, whether to render it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn decide_redraw(
    mut redraw: ResMut<RedrawNeeded>,
    texture_cameras: Query<&Camera, With<crate::bevy_app::ScreenRectMarker>>,
    // A chunk's layer moves with its view's pan and zoom (`VectorLayer::affine`)
    // without its list changing.
    lists: Query<(), Or<(Changed<crate::vector::DisplayList>, Changed<crate::vector::VectorView>, Changed<crate::vector::VectorLayer>)>>,
    visibility: Query<(), Changed<Visibility>>,
    cameras: Query<(), Or<(Added<Camera>, Changed<Camera>)>>,
    mut removed_cameras: RemovedComponents<Camera>,
    mut removed_lists: RemovedComponents<crate::vector::DisplayList>,
    panels: Res<crate::panels::Panels>,
    windows: Query<(), Changed<Window>>,
    mut images: MessageReader<AssetEvent<Image>>,
    mut meshes: MessageReader<AssetEvent<Mesh>>,
    mut materials: MessageReader<AssetEvent<crate::vector::view_composite::ViewCompositeMaterial>>,
    liveness: Option<Res<crate::document_bridge::liveness::Liveness>>,
    // An agent's picture renders offscreen and is read back a few frames after
    // it is requested, once its bounds hold still; nothing visible changes then.
    captures: Query<(), With<crate::document_bridge::capture::CaptureView>>,
) {
    // A free-running view (plans/specs/free-running.md) renders every frame.
    let live = liveness.is_some_and(|l| l.any());
    // So does a view with tiles left to bake or a chunk about to go cold.
    let changed = live
        || !captures.is_empty()
        || crate::vector::raster::pending()
        || texture_cameras.iter().any(|c| c.is_active)
        || !lists.is_empty()
        || !visibility.is_empty()
        || !cameras.is_empty()
        || removed_cameras.read().count() > 0
        || removed_lists.read().count() > 0
        || panels.is_changed()
        || !windows.is_empty()
        || images.read().count() > 0
        || meshes.read().count() > 0
        || materials.read().count() > 0;
    if changed {
        debug!(
            texture_camera = texture_cameras.iter().any(|c| c.is_active),
            lists = !lists.is_empty(), cameras = !cameras.is_empty(),
            panels = panels.is_changed(), windows = !windows.is_empty(),
            "render-on-demand invalidation"
        );
        redraw.linger = redraw.linger.max(3);
    }
    redraw.now = redraw.linger > 0;
    redraw.linger = redraw.linger.saturating_sub(1);
}

/// Frame / animation driving data retained from the original ActiveInfo.
/// Interaction (selection / hover / drag) has been moved to dedicated resources in the new picking pipeline.
#[derive(Debug, Resource)]
pub(crate) struct ActivityControl {
    pub is_in_worker: bool,
    pub auto_animate: bool,
    pub remaining_frames: u32,
}

impl ActivityControl {
    pub fn new() -> Self {
        ActivityControl {
            is_in_worker: false,
            auto_animate: true,
            remaining_frames: 0,
        }
    }
}

// -------------------------------------------------------------------------------------------------
// New interaction / picking scaffolding (to be wired in subsequent patches)
// -------------------------------------------------------------------------------------------------

#[derive(Default, Debug, Clone, Copy)]
pub struct ButtonSnapshot {
    pub left: bool,
    pub right: bool,
    pub middle: bool,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct ModifierSnapshot {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// Window px per CSS px. Everything Rust-side is window (canvas) px, so
/// editor feedback sized in CSS px (grips, handles, hit radii) scales by
/// this to look and reach the same on every screen.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Dpr(pub f64);

impl Default for Dpr {
    fn default() -> Self {
        Self(1.0)
    }
}

#[derive(Resource, Debug, Default)]
pub struct PointerState {
    pub screen: Vec2,
    pub delta: Vec2,
    pub overlay_world: Option<Vec2>,
    pub world_ray: Option<Ray3d>,
    pub buttons: ButtonSnapshot,
    pub modifiers: ModifierSnapshot,
    pub just_pressed_left: bool,
    pub just_released_left: bool,
}

#[derive(Debug, Clone)]
pub struct Hit2D {
    /// The hit node as reached from the panel: from the panel composition's
    /// top level down to the node, through every embed on the way
    /// (`bevy_app::select`). Selection rules pick a node along it.
    pub chain: Vec<iron_document::NodeId>,
    /// An embed's own area rather than a shape: it is transparent, so any
    /// shape under the pointer, at any depth, comes before it.
    pub background: bool,
    pub z: f32,
    /// From the panel's document space into the hit node's composition
    /// space: identity unless the node was reached through embeds.
    pub space: kurbo::Affine,
    /// Reached through a plane in 3D (camera, plane entity): the pointer maps
    /// into the composition by a ray, not an affine.
    pub through: Option<(Entity, Entity)>,
}

#[derive(Debug, Clone)]
pub struct Hit3D {
    pub entity: Entity,
    /// As for [`Hit2D::chain`]; through the 3D embed when one was looked into.
    pub chain: Vec<iron_document::NodeId>,
    pub distance: f32,
    /// The camera the ray was cast from: a 3D panel's, or a 3D embed's.
    pub camera: Entity,
}

#[derive(Resource, Debug, Default)]
pub struct PointerHits {
    /// The composition panel under the pointer; hits come only from it.
    pub panel: Option<String>,
    /// The 3D embed under the pointer when nothing 2D is drawn over it there
    /// (its `EmbedView` key): the 3D picker casts through its camera.
    pub embed: Option<String>,
    /// That embed's own chain (it ends with the embed node).
    pub embed_chain: Vec<iron_document::NodeId>,
    pub overlay: Vec<Hit2D>,
    pub world3d: Vec<Hit3D>,
    /// The topmost hit's node, 2D or 3D.
    pub primary: Option<iron_document::NodeId>,
}

/// What the pointer picked, as document nodes (ECM §7.2). Selecting or
/// hovering a figure means its entity; `document_bridge::Highlights` derives
/// every node that lights up for it, in every panel.
#[derive(Resource, Debug, Default)]
pub struct SelectionState {
    /// In pick order: shift-click adds, so a Link knows its two figures.
    pub selected: Vec<iron_document::NodeId>,
    pub hovered: Option<iron_document::NodeId>,
    /// A hover from outside the canvas (a narrative's mention, through
    /// `engine_api::narrative_probe`): lit while the pointer hovers nothing
    /// on the canvas.
    pub probe: Option<iron_document::NodeId>,
    /// Nodes lit from outside the canvas for as long as the caller says
    /// (`narrative_probe` `mark`): the parts whose slices are selected in a
    /// transition's tracks, so a row can be told on the canvas.
    pub marked: Vec<iron_document::NodeId>,
}

// Marker for a composite vector group (one display list containing multiple shapes)
#[derive(Component, Debug)]
pub struct GroupAggregate {
    pub version: u32,
    pub shape_count: u32,
}

impl Default for GroupAggregate {
    fn default() -> Self {
        Self {
            version: 0,
            shape_count: 0,
        }
    }
}

pub(crate) fn close_bevy_window(mut app: Box<WorkerApp>) {
    let mut windows_state: SystemState<Query<(Entity, &mut Window)>> =
        SystemState::from_world(app.world_mut());
    // bevy 0.19: get_mut returns Result. Without the `?`-style unwrap this silently
    // compiles as `Result::iter`, which yields the Query rather than its rows.
    let Ok(windows) = windows_state.get_mut(app.world_mut()) else {
        return;
    };
    let entity = windows.iter().last().map(|(entity, _)| entity);
    if let Some(entity) = entity {
        app.world_mut()
            .write_message(WindowCloseRequested { window: entity });
        windows_state.apply(app.world_mut());
        app.update();
    }
    // Dropping the WorkerApp (and its App) releases the wgpu device/surfaces.
}
