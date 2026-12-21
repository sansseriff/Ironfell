//! Iron retained meshes and textured layers in the Bevy render world.
//!
//! # Raster layers
//!
//! A view's scene is built by [`Raster::draw_view`] (`raster.rs`): layers
//! marked cacheable ([`VectorLayer::cache`], a document chunk) that have
//! gone cold draw from tiles on shared atlas pages, and only hot or
//! uncacheable layers are encoded command by command ([`emit_list`]).
//! Pages baked this frame render first in [`render_scene`], so every view
//! after them samples this frame's tiles. The pages hold premultiplied output,
//! so they are bound as they are, without the `Convert` pass that Bevy
//! cameras' images need.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::image::{Image, ImageSampler};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::{
    Extract, Render, RenderApp, RenderSystems,
    render_asset::RenderAssets,
    renderer::{RenderDevice, RenderQueue},
    texture::GpuImage,
};
use bevy::window::PrimaryWindow;
use kurbo::{Affine, Rect};
use std::sync::Arc;
use std::sync::Mutex;
use super::mesh::{Effect, Geometry, Renderer, Scene, TextureBindings, TextureId, stretch};
use wgpu::TextureFormat;

use super::backend::{LayerSpace, Offscreen, Overlay, VectorLayer, VectorView};
use super::view_composite::{MODE_PREMULTIPLIED_RAW, ViewCompositeMaterial, bucket, unit_quad};
use super::composite::{VECTOR_LAYER, VectorCamera};
use super::composite_material::{VectorCompositeMaterial, fullscreen_quad};
use super::display_list::{TextureKind, Brush, DisplayList, DrawCmd, Recorded, Shape};
use super::raster::{Item, Raster};

/// Format of the texture the backend renders into and Bevy samples.
///
/// `render()` clears whatever view it is given, so the backend must own its
/// target rather than draw into a populated `ViewTarget`. The cost is one
/// full-window texture; the alternative is erasing everything Bevy drew first.
///
/// UNORM, not sRGB: Iron writes sRGB-encoded *premultiplied* bytes, and letting
/// the hardware decode them would darken every antialiased edge. The composite
/// shader un-premultiplies and converts instead — see `composite_material`.
const TARGET_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

// ---------------------------------------------------------------------------
// Main-world side
// ---------------------------------------------------------------------------

/// The offscreen image this backend renders into, and the quad that composites it.
#[derive(Resource, Debug, Clone)]
pub struct RetainedTarget {
    pub image: Handle<Image>,
    /// Entity holding the clip-space quad and its compositing material.
    pub composite: Entity,
    /// The texture's size: the window's while any layer draws into it, 1×1
    /// once every layer has a view of its own.
    pub size: UVec2,
    /// The window's size, which the renderer is configured for.
    pub window: UVec2,
}

/// Per-layer counters, for deciding what to cache later and for telling apart
/// "the scene rebuilt" from "the scene rendered" when reading a frame profile.
///
/// This is a **render-world** resource, so main-world systems cannot read it
/// directly; each rebuild is logged at `debug!` instead. If it ever needs to
/// drive main-world behaviour, mirror it back with a system rather than moving
/// it — the counters are produced where the work happens.
#[derive(Resource, Default, Debug, Clone)]
pub struct VectorStats {
    /// Scene rebuilds since startup. On a well-behaved idle frame this stops
    /// climbing; if it tracks the frame counter, something is dirtying a layer
    /// every frame and change detection is being defeated.
    pub scene_rebuilds: u64,
    /// Layers skipped by the viewport test during the last rebuild.
    pub layers_culled: u32,
    /// Commands emitted into the scene during the last rebuild.
    pub commands_emitted: u32,
    /// Per-layer rebuild counts, keyed by entity. High command count plus a low
    /// rebuild count is the signature of a good rasterization candidate.
    pub layer_rebuilds: HashMap<Entity, u64>,
}

pub struct RetainedBackend;

impl Plugin for RetainedBackend {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, setup_target)
            // Before the asset events, so a texture they make is on the GPU
            // the frame it is made (see `sync_view_images`).
            .add_systems(PostUpdate, (sync_target, sync_views).before(bevy::asset::AssetEventSystems));

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<ExtractedLayers>()
            .init_resource::<VectorStats>()
            .init_resource::<ExtractedViews>()
            .add_systems(ExtractSchedule, (extract_target, extract_views, extract_layers).chain())
            .add_systems(
                Render,
                (prepare_scene, render_scene)
                    .chain()
                    .in_set(RenderSystems::Render)
                    // Before Bevy runs its cameras and composites the window:
                    // unordered, the window could paste last frame's 2D.
                    .before(bevy::render::renderer::render_system)
                    .run_if(resource_exists::<RenderDevice>),
            )
            // Views that draw a 3D view's texture render inside the window
            // camera's schedule: after every 3D camera has rendered this
            // frame, before the window composite, in the same submission.
            .add_systems(
                bevy::core_pipeline::Core2d,
                render_textured_scenes
                    .before(bevy::core_pipeline::Core2dSystems::MainPass)
                    .run_if(resource_exists::<RenderDevice>),
            );
    }

    fn finish(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app.init_resource::<RetainedRenderer>();
    }
}

/// Create the offscreen target and the sprite that composites it.
fn setup_target(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<VectorCompositeMaterial>>,
    camera: Res<VectorCamera>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    let size = windows
        .single()
        .map(|w| {
            UVec2::new(
                w.resolution.physical_width().max(1),
                w.resolution.physical_height().max(1),
            )
        })
        .unwrap_or(UVec2::splat(1));

    let image = images.add(new_target_image(size));
    // A clip-space quad, not a sprite: see `composite_material` for why the
    // blend state and the 1:1 mapping both have to be ours.
    let mesh = meshes.add(fullscreen_quad());
    let material = materials.add(VectorCompositeMaterial {
        texture: image.clone(),
    });
    let composite = commands
        .spawn((
            Mesh2d(mesh),
            MeshMaterial2d(material),
            Transform::default(),
            RenderLayers::layer(VECTOR_LAYER),
            // The quad ignores the view transform, so it can never be culled by
            // bounds that assume otherwise.
            bevy::camera::visibility::NoFrustumCulling,
            Visibility::Visible,
            Name::new("Retained Backend Composite"),
        ))
        .id();

    commands.insert_resource(RetainedTarget {
        window: size,
        image,
        composite,
        size,
    });
    let _ = camera;
}

fn new_target_image(size: UVec2) -> Image {
    // The color pass clears the complete target before every
    // draw. Supplying initialized pixels here would allocate and upload a
    // full-window zero buffer that can never be observed, on startup and on
    // every resize. Keep this GPU-only target data-less instead.
    let mut image = Image::new_uninit(
        wgpu::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        wgpu::TextureDimension::D2,
        TARGET_FORMAT,
        // The CPU never reads this back; keeping it GPU-only avoids a
        // full-window shadow copy in main memory.
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage = wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_DST
        | wgpu::TextureUsages::COPY_SRC
        | wgpu::TextureUsages::RENDER_ATTACHMENT;
    // The app installs `ImagePlugin::default_nearest()` for pixel-art assets,
    // and this composite would otherwise inherit it. At an exact 1:1 blit
    // nearest and linear agree, but any sub-pixel misalignment turns nearest
    // into visible stair-stepping along every antialiased edge. Linear degrades
    // gracefully instead.
    image.sampler = ImageSampler::linear();
    image
}

/// Track the window size and replace the offscreen target after a resize.
fn sync_target(
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<VectorCompositeMaterial>>,
    mut target: ResMut<RetainedTarget>,
    composites: Query<&MeshMaterial2d<VectorCompositeMaterial>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    layers: Query<&VectorLayer>,
    mut visibility: Query<&mut Visibility>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let window = UVec2::new(
        window.resolution.physical_width().max(1),
        window.resolution.physical_height().max(1),
    );
    if target.window != window {
        target.window = window;
    }
    // A window-sized texture, rendered and pasted every time it changes,
    // only while some layer still draws into it; otherwise a 1×1 stub and a
    // hidden quad (plans/specs/view-textures.md).
    let used = layers.iter().any(|l| l.view.is_none());
    let size = if used { window } else { UVec2::ONE };
    if let Ok(mut v) = visibility.get_mut(target.composite) {
        let want = if used { Visibility::Visible } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
    }

    let Ok(material) = composites.get(target.composite) else {
        return;
    };
    if target.size == size {
        return;
    }

    let image = images.add(new_target_image(size));
    if let Some(mut slot) = materials.get_mut(&material.0) {
        slot.texture = image.clone();
    }
    target.image = image;
    target.size = size;
}

/// A view's texture and the quad that pastes it into the window.
#[derive(Component, Debug)]
pub struct ViewTarget2d {
    pub image: Handle<Image>,
    /// The texture's size; the view fills its top-left `VectorView::size`.
    pub bucket: UVec2,
    material: Handle<ViewCompositeMaterial>,
}

/// The view whose texture a composite quad pastes.
#[derive(Component, Debug)]
struct ViewCompositeOf(Entity);

/// Give every [`VectorView`] a texture (bucketed, so a pane drag rarely
/// reallocates) and a composite quad over its rectangle, and retire both
/// with the view.
fn sync_views(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ViewCompositeMaterial>>,
    mut quad: Local<Option<Handle<Mesh>>>,
    mut views: Query<(Entity, Ref<VectorView>, Option<&mut ViewTarget2d>, Has<Offscreen>, Has<Overlay>)>,
    composites: Query<(Entity, &ViewCompositeOf)>,
) {
    let quad = quad.get_or_insert_with(|| meshes.add(unit_quad())).clone();
    for (entity, view, target, offscreen, overlay) in &mut views {
        let size = view.size.max(UVec2::ONE);
        let want = bucket(size);
        let rect = Vec4::new(view.pos.x as f32, view.pos.y as f32, size.x as f32, size.y as f32);
        let params = Vec4::new(want.x as f32, want.y as f32, MODE_PREMULTIPLIED_RAW, 0.0);
        match target {
            Some(mut t) => {
                if t.bucket != want {
                    t.image = images.add(new_target_image(want));
                    t.bucket = want;
                    if let Some(mut m) = materials.get_mut(&t.material) {
                        m.texture = t.image.clone();
                        m.params = params;
                        m.rect = rect;
                    }
                } else if view.is_changed()
                    && let Some(mut m) = materials.get_mut(&t.material)
                {
                    m.rect = rect;
                }
            }
            None => {
                let image = images.add(new_target_image(want));
                let material = materials.add(ViewCompositeMaterial { texture: image.clone(), rect, params });
                commands.entity(entity).insert(ViewTarget2d { image, bucket: want, material: material.clone() });
                if offscreen {
                    continue;
                }
                commands.spawn((
                    Mesh2d(quad.clone()),
                    MeshMaterial2d(material.clone()),
                    // Over 3D views (z = -1) and the window-sized vector
                    // texture (z = 0); editor feedback over the content.
                    Transform::from_xyz(0.0, 0.0, if overlay { 0.6 } else { 0.5 }),
                    RenderLayers::layer(VECTOR_LAYER),
                    bevy::camera::visibility::NoFrustumCulling,
                    Visibility::Visible,
                    ViewCompositeOf(entity),
                    Name::new("vector view composite"),
                ));
            }
        }
    }
    for (e, of) in &composites {
        if views.get(of.0).is_err() {
            commands.entity(e).despawn();
        }
    }
}

// ---------------------------------------------------------------------------
// Extraction
// ---------------------------------------------------------------------------

/// One layer's contribution, mirrored into the render world.
struct ExtractedLayer {
    order: (i32, u32),
    /// Layer space already folded into the transform; see [`layer_transform`].
    transform: Affine,
    /// The main world's recording itself, shared, not copied; its
    /// per-command bounds cull what a large layer has off screen.
    list: std::sync::Arc<Recorded>,
    /// The view whose texture it renders into; `None` is the window target.
    view: Option<Entity>,
    /// The chunk's key, when its pixels may be cached ([`VectorLayer::cache`]).
    cache: Option<u64>,
}

/// Where a target's scene goes: the window-sized texture (`None`) or one
/// view's own texture (plans/specs/view-textures.md).
type TargetKey = Option<Entity>;

/// Render-world mirror of every vector layer.
///
/// A mirror rather than a per-frame copy: display lists hold `BezPath`s, and
/// cloning all of them every frame would throw away exactly the work that
/// change detection just saved. Only layers that actually changed are copied.
#[derive(Resource, Default)]
struct ExtractedLayers {
    ordinary: Vec<Entity>,
    cache_changed: bool,
    layers: HashMap<Entity, ExtractedLayer>,
    /// Targets whose layers changed; cleared as each scene is rebuilt.
    dirty: bevy::platform::collections::HashSet<TargetKey>,
    target_size: UVec2,
    /// The window's size, which the renderer is configured for.
    window_size: UVec2,
    /// Last camera mapping used to build the mirror; see `extract_layers`.
    view: Option<ViewMapping>,
}

/// One view's texture, mirrored for the render world.
#[derive(Clone, Debug, PartialEq)]
struct ExtractedView {
    /// Window px of the view's top-left: screen layers are offset by it.
    pos: UVec2,
    /// The texture's (bucketed) size, which is the scene's size.
    bucket: UVec2,
    image: Handle<Image>,
    /// Editor feedback ([`Overlay`]): timed apart from content encoding.
    overlay: bool,
}

#[derive(Resource, Default)]
struct ExtractedViews(HashMap<Entity, ExtractedView>);

/// Mirror of [`RetainedTarget::image`], so the render world can find the texture.
#[derive(Resource)]
struct RetainedTargetView(Handle<Image>);

fn extract_target(mut commands: Commands, target: Extract<Option<Res<RetainedTarget>>>) {
    if let Some(target) = target.as_ref() {
        commands.insert_resource(RetainedTargetView(target.image.clone()));
    }
}

fn extract_views(
    mut extracted: ResMut<ExtractedViews>,
    mut layers: ResMut<ExtractedLayers>,
    views: Extract<Query<(Entity, &VectorView, &ViewTarget2d, Has<Overlay>)>>,
) {
    let mut seen = 0usize;
    for (e, view, target, overlay) in views.iter() {
        seen += 1;
        let next = ExtractedView { pos: view.pos, bucket: target.bucket, image: target.image.clone(), overlay };
        if extracted.0.get(&e) != Some(&next) {
            // Moved, resized or re-targeted: its scene's offset or size, or
            // the texture it goes into, changed.
            extracted.0.insert(e, next);
            layers.dirty.insert(Some(e));
        }
    }
    if seen != extracted.0.len() {
        let live: bevy::platform::collections::HashSet<Entity> = views.iter().map(|(e, ..)| e).collect();
        extracted.0.retain(|e, _| live.contains(e));
    }
}

// An external texture's version is a pixel invalidation. Its binding and
// encoded paint remain valid while all the other command fields match.
fn same_encoding(a: &[DrawCmd], b: &[DrawCmd]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| match (a, b) {
        (DrawCmd::Texture { transform, image, size, kind, version: _ },
         DrawCmd::Texture { transform: t, image: i, size: s, kind: n, version: _ }) =>
            transform == t && image == i && size == s && kind == n,
        _ => a == b,
    })
}

fn extract_layers(
    renderer: Res<RetainedRenderer>,
    mut extracted: ResMut<ExtractedLayers>,
    target: Extract<Option<Res<RetainedTarget>>>,
    layers: Extract<Query<(Entity, Ref<VectorLayer>, Ref<DisplayList>, Ref<GlobalTransform>)>>,
    ordinary: Extract<Query<Entity, (Without<crate::document_bridge::chunks::ChunkLayer>, With<VectorLayer>, With<DisplayList>, With<GlobalTransform>)>>,
    chunks: Extract<Option<Res<crate::document_bridge::chunks::Chunks>>>,
    camera: Extract<Option<Res<VectorCamera>>>,
    camera_transforms: Extract<Query<&GlobalTransform, With<Camera>>>,
    mut stats: ResMut<VectorStats>,
) {
    let timing = crate::perf::span(crate::perf::Phase::Extract);
    let mut copied = false;
    if let Some(target) = target.as_ref()
        && extracted.target_size != target.size
    {
        extracted.target_size = target.size;
        extracted.dirty.insert(None);
    }
    if let Some(target) = target.as_ref() {
        extracted.window_size = target.window;
    }

    // World layers need the camera mapping, which depends on the target size, so
    // it is resolved once here rather than per layer.
    let camera_translation = camera
        .as_ref()
        .and_then(|c| camera_transforms.get(c.0).ok())
        .map(|t| t.translation().truncate())
        .unwrap_or(Vec2::ZERO);
    let view = ViewMapping {
        half: extracted.window_size.as_vec2() * 0.5,
        camera: camera_translation,
    };

    // A camera move changes every world layer's device-space transform without
    // touching any display list, so it has to invalidate the mirror on its own.
    let view_moved = extracted.view != Some(view);
    extracted.view = Some(view);

    // Only the bridge writes screen-space ChunkLayers. Editor overlays and
    // arbitrary world layers retain Bevy change detection and camera tracking.
    let pending = chunks.as_ref().map(|c| std::mem::take(&mut *c.pending.lock().unwrap())).unwrap_or_default();
    let mut previous = std::mem::take(&mut extracted.ordinary);
    for entity in previous.drain(..).filter(|&e| !ordinary.contains(e))
        .chain(pending.iter().copied().filter(|&e| !layers.contains(e)))
    {
        if let Some(old) = extracted.layers.remove(&entity) {
            extracted.cache_changed |= old.cache.is_some();
            extracted.dirty.insert(old.view);
            stats.layer_rebuilds.remove(&entity);
        }
    }
    previous.extend(ordinary.iter());
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let mut seen = 0;
    for (entity, layer, list, global) in layers.iter_many(previous.iter().copied().chain(pending)).flatten() {
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        { seen += 1; }
        // Three ways a mirrored layer can go stale, and only the first is
        // obvious: its commands changed, the entity moved, or the camera moved
        // under a world layer. Gating on the display list alone would silently
        // freeze a layer that only ever moves — which is exactly what a pan does.
        // Screen layers are authored directly in the scene's own space, so
        // `layer_transform` discards their transform entirely — a screen layer
        // that "moves" changes nothing about what this backend draws. Only
        // world layers care, and restricting the test to them is not an
        // optimisation but a correctness statement about what feeds the output.
        let moved = (layer.space == LayerSpace::World && (global.is_changed() || view_moved)) || layer.is_changed();
        let retargeted = extracted.layers.get(&entity).is_some_and(|l| l.view != layer.view);
        // `is_added` covers the first frame, when the mirror has no entry yet.
        if !list.is_changed() && !moved && !retargeted && extracted.layers.contains_key(&entity) {
            continue;
        }
        // A live texture's version invalidates pixels only. Keep the same
        // recording (and therefore the meshes on either side of the image)
        // across camera ticks, even during a simultaneous pan or atlas bake.
        // The sampled GPU image is looked up again at render time.
        let mut recording = list.shared();
        if layer.cache.is_none()
            && let Some(old) = extracted.layers.get(&entity)
            && old.cache.is_none()
            && old.list.cmds().iter().any(|c| matches!(c, DrawCmd::Texture { .. }))
            && (Arc::ptr_eq(&old.list, &recording) || same_encoding(old.list.cmds(), recording.cmds()))
        {
            if !moved && !retargeted
                && let Some(t) = renderer.0.lock().expect("retained renderer lock").targets.get_mut(&layer.view)
                && !t.textures.is_empty()
            {
                #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
                crate::vector::probe::count("texture wakes", 1);
                t.rendered = false;
                copied = true;
                continue;
            }
            recording = old.list.clone();
        }
        let old = extracted.layers.get(&entity);
        if old.and_then(|l| l.cache) != layer.cache
            || (layer.cache.is_some() && old.is_some_and(|l| !Arc::ptr_eq(&l.list, &recording)))
        {
            extracted.cache_changed = true;
        }
        if let Some(old) = extracted.layers.get(&entity) {
            let old_view = old.view;
            extracted.dirty.insert(old_view);
        }
        extracted.layers.insert(
            entity,
            ExtractedLayer {
                order: (layer.order, layer.sub),
                transform: layer_transform(layer.space, &global, view, layer.affine),
                list: recording,
                view: layer.view,
                cache: layer.cache,
            },
        );
        extracted.dirty.insert(layer.view);
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        crate::vector::probe::count("layers rebuilt", 1);
        *stats.layer_rebuilds.entry(entity).or_insert(0) += 1;
        copied = true;
    }
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    crate::vector::probe::count("layers visited", seen);
    if !copied {
        timing.discard();
    }

    extracted.ordinary = previous;
}

/// How the composite camera maps world units onto the scene's pixels.
#[derive(Clone, Copy, PartialEq)]
struct ViewMapping {
    /// Half the target size: world origin sits at the centre of the view.
    half: Vec2,
    /// Camera position in world units.
    camera: Vec2,
}

/// Resolve a layer's own transform into the scene's device space.
///
/// Screen layers are authored in window pixels, which *is* the scene's space, or
/// carry their own map to it (a chunk in its composition's space, under its
/// view's pan and zoom: `VectorLayer::affine`).
///
/// World layers are the interesting case, and the one that is silent when wrong.
/// Their content is authored in y-up world units around the entity's origin, and
/// the scene is y-down pixels from the window's top-left. Three things compose,
/// outermost first:
///
/// 1. move the world origin to the centre of the view,
/// 2. flip y,
/// 3. apply the entity's own world transform.
///
/// The flip must stay *outside* the entity transform. Commands inside a layer
/// are authored in the same y-up space as the entity — a translated world layer cancels
/// its own translation that way — so flipping first would break that
/// cancellation while still looking plausible on symmetric shapes.
///
/// Assumes the composite camera is unscaled (1 world unit = 1 pixel, which is
/// `Camera2d`'s default). If it ever zooms, the scale belongs here too.
fn layer_transform(space: LayerSpace, global: &GlobalTransform, view: ViewMapping, affine: Affine) -> Affine {
    match space {
        LayerSpace::Screen => affine,
        LayerSpace::World => {
            let m = global.to_matrix();
            let entity = Affine::new([
                m.x_axis.x as f64,
                m.x_axis.y as f64,
                m.y_axis.x as f64,
                m.y_axis.y as f64,
                m.w_axis.x as f64,
                m.w_axis.y as f64,
            ]);
            let to_screen = Affine::new([
                1.0,
                0.0,
                0.0,
                -1.0,
                (view.half.x - view.camera.x) as f64,
                (view.half.y + view.camera.y) as f64,
            ]);
            to_screen * entity
        }
    }
}

// ---------------------------------------------------------------------------
// Render world
// ---------------------------------------------------------------------------

/// The renderer, its persistent resources, and one retained scene per target.
///
#[derive(Resource)]
struct RetainedRenderer(Mutex<RetainedInner>);

impl Default for RetainedRenderer {
    fn default() -> Self {
        Self(Mutex::new(RetainedInner::default()))
    }
}

#[derive(Default)]
struct RetainedInner {
    series: super::series::Cache,
    geometry: Geometry,
    inner: Option<Renderer>,
    /// The window-sized target's size, which the renderer was configured for.
    size: UVec2,
    targets: HashMap<TargetKey, TargetScene>,
    /// The pass that turns a Bevy camera's image into what the mesh renderer samples.
    convert: Option<Convert>,
    /// Converted copies of other views' textures, by source image.
    converted: HashMap<AssetId<Image>, (wgpu::Texture, wgpu::TextureView, UVec2)>,
    /// Cold chunks' tiles and every view's raster plan
    /// (plans/specs/render-cache.md §5).
    raster: Option<Raster>,
}

/// One target's retained scene.
struct TargetScene {
    lines: super::series::Layers,
    surround: Option<Surround>,
    scene: Scene,
    size: UVec2,
    /// The texture holds the current scene: with retention, nothing to do.
    rendered: bool,
    /// Other views' textures this scene draws, bound at render time.
    textures: Vec<(TextureId, Handle<Image>, UVec2)>,
    /// Atlas pages its raster layers sample, bound at render time.
    pages: Vec<u16>,

}

// A single opaque camera between static vector draws can animate behind
// a retained foreground. Knock out its integer-aligned rectangle, then
// source-over the later commands as usual. Clips around the embed, blending
// with the backdrop, filtering and multiple images need ordinary mesh replay.
fn camera_rect(items: &[Item<'_>], viewport: Rect) -> Option<Rect> {
    let mut camera = None;
    for item in items {
        let mut depth = 0;
        for cmd in item.list.cmds() {
            match cmd {
                DrawCmd::Texture { transform, size, kind: TextureKind::OpaqueCamera, .. } if depth == 0 && camera.is_none() => {
                    let [a, b, c, d, x, y] = (item.base * *transform).as_coeffs();
                    if [a, b, c, d] != [1., 0., 0., 1.] || x.fract() != 0. || y.fract() != 0. {
                        return None;
                    }
                    let rect = Rect::new(x, y, x + size.x as f64, y + size.y as f64);
                    if rect.intersect(viewport).is_zero_area() { return None; }
                    camera = Some(rect);
                }
                DrawCmd::Texture { .. } | DrawCmd::PushBlend { .. } | DrawCmd::PushBlur { .. }
                | DrawCmd::PushShadow { .. } => return None,
                DrawCmd::PushClip { .. } | DrawCmd::PushOpacity { .. } => depth += 1,
                DrawCmd::PopLayer => depth -= 1,
                _ => {}
            }
        }
    }
    camera
}

#[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
#[path = "../../../benchmarks/render/coax3d/probe.rs"]
pub(crate) mod probe;

struct Surround {
    view: wgpu::TextureView,
    rect: Rect,
    params: wgpu::Buffer,
    ready: bool,
}

/// Rebuild each target's scene, but only when one of its layers changed.
fn prepare_scene(
    renderer: Res<RetainedRenderer>,
    mut extracted: ResMut<ExtractedLayers>,
    views: Res<ExtractedViews>,
    mut stats: ResMut<VectorStats>,
    queue: Res<RenderQueue>,
    device: Res<RenderDevice>,
) {
    let size = extracted.target_size;
    let window = extracted.window_size;
    if size.x == 0 || size.y == 0 || window.x == 0 || window.y == 0 {
        return;
    }
    // Content and editor feedback are timed apart, so a hover that only
    // re-encodes the overlay shows as zero content encodes.
    let mut content_ms: Option<f32> = None;
    let mut overlay_ms: Option<f32> = None;
    let mut state = renderer.0.lock().expect("retained renderer lock");

    if state.size != window {
        state.size = window;
        extracted.dirty.insert(None);
    }
    // Targets that went away.
    state.targets.retain(|k, _| k.is_none_or(|e| views.0.contains_key(&e)));
    let raster = state.raster.get_or_insert_with(|| Raster::new(TARGET_FORMAT));
    raster.retain_views(|k| k.is_none_or(|e| views.0.contains_key(&e)));
    raster.begin_frame();
    if std::mem::take(&mut extracted.cache_changed) {
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        probe::count("raster scan", extracted.layers.len());
        raster.reconcile(extracted.layers.values().filter_map(|l| Some((l.cache?, &l.list))));
    }

    let mut keys: Vec<TargetKey> = vec![None];
    keys.extend(views.0.keys().map(|&e| Some(e)));
    let mut culled = 0_u32;
    let mut emitted = 0_u32;
    let mut coverage = None;
    for key in keys {
        let (offset, tsize, overlay) = match key {
            None => (UVec2::ZERO, size, false),
            Some(e) => {
                let v = &views.0[&e];
                (v.pos, v.bucket, v.overlay)
            }
        };
        let fresh = !state.targets.contains_key(&key);
        let raster_work = state.raster.as_ref().is_some_and(|r| r.wants_rebuild(key));
        let mut changed = fresh || extracted.dirty.contains(&key);
        if !changed && !raster_work {
            let t = &state.targets[&key];
            if !t.rendered && !t.pages.is_empty() && !t.surround.as_ref().is_some_and(|s| s.ready) {
                changed = !state.raster.as_mut().unwrap().reuse_samples(key);
                #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
                probe::count(if changed { "atlas repairs" } else { "atlas reuse" }, 1);
            }
        }
        if !changed && !raster_work {
            if let Some(e) = key && !overlay && !state.targets[&key].rendered {
                crate::view_rates::rendered_2d(e);
            }
            continue;
        }
        extracted.dirty.remove(&key);
        if let Some(e) = key
            && !overlay
        {
            crate::view_rates::rendered_2d(e);
        }
        let started = bevy::platform::time::Instant::now();
        let RetainedInner { targets, geometry, raster, series, .. } = &mut *state;
        let raster = raster.as_mut().expect("made above");
        let target = targets.entry(key).or_insert_with(|| TargetScene { lines: Default::default(), surround: None, scene: Scene::default(), size: tsize, rendered: false, textures: Vec::new(), pages: Vec::new() });
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        if !overlay { probe::count("content preparations", 1); }
        target.scene.reset();
        target.size = tsize;
        target.rendered = false;
        target.textures.clear();
        target.pages.clear();

        // Painter order across layers is explicit; within a layer it is
        // emission order.
        let mut ordered: Vec<&ExtractedLayer> = extracted.layers.values().filter(|l| l.view == key).collect();
        ordered.sort_by_key(|l| l.order);
        // A view's scene starts at its own top-left: screen layers, authored
        // in window px, shift by the view's position.
        let to_target = Affine::translate((-(offset.x as f64), -(offset.y as f64)));
        let viewport = Rect::new(0.0, 0.0, tsize.x as f64, tsize.y as f64);
        // Hot and uncacheable layers are emitted live; cold runs of chunks
        // draw from tiles, baked here as needed (`raster`). A layer whose
        // content cannot touch the viewport costs nothing either way.
        let items: Vec<Item<'_>> = ordered.iter().map(|l| Item { cache: l.cache, base: to_target * l.transform, list: &l.list }).collect();
        // Bound the extra RGBA8 surface to 16 MiB per view. Larger
        // targets reuse meshes without retaining another full pixel copy.
        let rect = (tsize.x as u64 * tsize.y as u64 <= 4 * 1024 * 1024 && ordered.iter().any(|l| l.cache.is_none() && l.list.cmds().iter()
            .any(|cmd| matches!(cmd, DrawCmd::Texture { kind: TextureKind::OpaqueCamera, .. }))))
            .then(|| camera_rect(&items, viewport)).flatten();
        target.surround = rect.map(|rect| {
            use wgpu::util::DeviceExt;
            if let Some(mut old) = target.surround.take()
                && old.rect == rect && old.view.texture().width() == tsize.x && old.view.texture().height() == tsize.y
            {
                old.ready = false;
                return old;
            }
            let params = device.wgpu_device().create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("embed rect"),
                contents: &[rect.x0, rect.y0, rect.x1, rect.y1].map(|v| (v as i32).to_ne_bytes()).concat(),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let (_, view, _) = Convert::target(device.wgpu_device(), tsize);
            Surround { rect, params, view, ready: false }
        });
        let TargetScene { scene, textures, pages, lines, .. } = target;
        let mut strokes = series.begin(device.wgpu_device(), queue.as_ref(), &mut coverage, lines);
        let mut emit = |scene: &mut Scene, list: &Arc<Recorded>, base: Affine, cull: Rect, tile: Option<&mut TextureBindings>| {
            let first = strokes.count();
            let n = emit_list(scene, &mut strokes, textures, list, base, cull, geometry, device.wgpu_device(), queue.as_ref(), rect.is_some());
            if let Some(bindings) = tile {
                strokes.bind_tile(first, bindings);
            }
            n
        };
        let built = raster.draw_view(key, &items, viewport, !changed, device.wgpu_device(), scene, pages, &mut emit);
        strokes.finish();
        culled += built.culled;
        if !overlay {
            emitted += built.emitted;
        }
        let ms = started.elapsed().as_secs_f32() * 1000.0 - built.bake_ms;
        if built.bake_ms > 0.0 {
            crate::perf::record(crate::perf::Phase::Bake, built.bake_ms);
        }
        let total = if overlay { &mut overlay_ms } else { &mut content_ms };
        *total = Some(total.unwrap_or(0.0) + ms);
    }
    state.series.collect();
    state.geometry.collect();
    if let Some(encoder) = coverage { queue.submit([encoder.finish()]); }
    if let Some(r) = state.raster.as_mut() {
        r.end_frame();
    }
    if let Some(ms) = overlay_ms {
        crate::perf::record(crate::perf::Phase::OverlayEncode, ms);
    }
    if let Some(ms) = content_ms {
        crate::perf::record(crate::perf::Phase::Encode, ms);
        stats.scene_rebuilds += 1;
        stats.layers_culled = culled;
        stats.commands_emitted = emitted;
        debug!("retained rebuild #{}: {emitted} commands, {culled} layers culled", stats.scene_rebuilds);
        crate::perf::set_encode_counts(emitted, culled);
    }
}

/// Emit one list's commands into a scene under `base`: a live layer into its
/// view's scene, or a raster layer's chunks into an atlas page (`raster`).
/// Commands wholly outside `viewport` (scene px) are skipped.
///
/// Returns the number of commands emitted.
fn emit_list(scene: &mut Scene, strokes: &mut super::series::Frame<'_>, textures: &mut Vec<(TextureId, Handle<Image>, UVec2)>, list: &Arc<Recorded>, base: Affine, viewport: Rect, geometry: &mut Geometry, device: &wgpu::Device, queue: &wgpu::Queue, knockout: bool) -> u32 {
    let mut i = 0;
    let mut emitted = 0;
    while i < list.cmds().len() {
        let cmd = &list.cmds()[i];
        let start = i;
        i += 1;
        match cmd {
            DrawCmd::Stroke { transform, style, brush: Brush::Solid(color), shape: Shape::Series(s) }
                if strokes.paint(scene, s, base * *transform, style, *color, viewport).is_some() => {}
            DrawCmd::Fill { .. } | DrawCmd::Stroke { .. } | DrawCmd::PushClip { .. } =>
                i = geometry.run(device, queue, scene, list, start, base),
            DrawCmd::BlurredRect { transform, std_dev, .. } => {
                scene.begin(Effect::Blur((std_dev * stretch(base * *transform)) as f32));
                i = geometry.run(device, queue, scene, list, start, base);
                scene.pop();
            }
            DrawCmd::PushShadow { transform, color, offset, std_dev, .. } => {
                let m = base * *transform;
                let v = m * offset.to_point() - m * kurbo::Point::ORIGIN;
                scene.begin(Effect::Shadow((std_dev * stretch(m)) as f32, [v.x as f32,v.y as f32], *color));
            }
            DrawCmd::PushBlur { transform, std_dev, .. } => scene.begin(Effect::Blur((std_dev * stretch(base * *transform)) as f32)),
            DrawCmd::PushOpacity { opacity, .. } => scene.begin(Effect::Opacity(*opacity)),
            DrawCmd::PushBlend { mode } => scene.begin(Effect::Blend(*mode)),
            DrawCmd::PopLayer => scene.pop(),
            DrawCmd::Texture { transform, image, size, kind, .. } => {
                let id = texture_id(image);
                if !textures.iter().any(|(t, ..)| *t == id) {
                    textures.push((id, image.clone(), *size));
                }
                scene.image(id, base * *transform, Rect::new(0.,0.,size.x as f64,size.y as f64), Affine::IDENTITY, *kind == TextureKind::Raster, knockout);
            }
        }
        emitted += (i-start) as u32;
    }
    emitted
}

/// Render each target's scene into its texture: the window-sized one, and
/// every view's own. With retention, a target whose scene did not change
/// keeps last frame's pixels and costs nothing.
fn render_scene(
    renderer: Res<RetainedRenderer>,
    target: Option<Res<RetainedTargetView>>,
    views: Res<ExtractedViews>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let mut state = renderer.0.lock().expect("retained renderer lock");
    let size = state.size;
    if size.x == 0 || size.y == 0 {
        return;
    }

    state.inner.get_or_insert_with(|| Renderer::new(device.wgpu_device()));
    let timing = crate::perf::span(crate::perf::Phase::Render);
    let mut batch = None;
    let RetainedInner { inner, targets, raster, .. } = &mut *state;
    let renderer_inner = inner.as_mut().expect("created above");
    // This frame's tiles first: every view below may sample them.
    if let Some(raster) = raster.as_mut() {
        raster.render_pages(renderer_inner, device.wgpu_device(), queue.as_ref(), &mut batch);
    }
    for (key, t) in targets.iter_mut() {
        // Targets that draw other views' textures render in the graph
        // (`render_textured_scenes`), once those views have.
        if t.rendered || !t.textures.is_empty() {
            continue;
        }
        let mut bindings = TextureBindings::new();
        t.lines.bind(&mut bindings);
        if let Some(raster) = raster.as_ref() {
            raster.bind(&t.pages, &mut bindings);
        }
        let handle = match key {
            None => target.as_ref().map(|t| &t.0),
            Some(e) => views.0.get(e).map(|v| &v.image),
        };
        let Some(gpu_image) = handle.and_then(|h| gpu_images.get(h)) else {
            // The image lands in the render world an asset-extraction tick
            // after it is created; skipping until then is normal.
            continue;
        };
        let encoder = batch.get_or_insert_with(|| device.wgpu_device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("Iron views") }));
        renderer_inner.render(&mut t.scene, device.wgpu_device(), queue.as_ref(), encoder, &gpu_image.texture_view, &bindings);
        t.rendered = true;
    }
    if let Some(encoder) = batch {
        queue.submit([encoder.finish()]);
    } else {
        timing.discard();
    }
}

/// A stable mesh renderer texture id for a Bevy image.
fn texture_id(image: &Handle<Image>) -> TextureId {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    image.id().hash(&mut h);
    TextureId(h.finish())
}

/// sRGB texture (as a Bevy camera writes it) → UNORM texture of sRGB-encoded,
/// premultiplied bytes (as the mesh renderer samples it). One full-target triangle per
/// texture, run whenever a scene that draws it re-renders.
struct Convert {
    composite: wgpu::RenderPipeline,
    pipeline: wgpu::RenderPipeline,
}

const CONVERT_WGSL: &str = include_str!("../../../core/render/convert.wgsl");

impl Convert {
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("view texture convert"),
            source: wgpu::ShaderSource::Wgsl(CONVERT_WGSL.into()),
        });
        let make = |entry| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("view texture convert"),
            layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                targets: &[Some(wgpu::ColorTargetState { format: TARGET_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Convert { pipeline: make("fs"), composite: make("composite") }
    }

    fn target(device: &wgpu::Device, size: UVec2) -> (wgpu::Texture, wgpu::TextureView, UVec2) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("view texture (converted)"),
            size: wgpu::Extent3d { width: size.x.max(1), height: size.y.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        (texture, view, size)
    }

    fn record(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, src: &wgpu::TextureView, dst: &wgpu::TextureView, surround: Option<&Surround>) {
        let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) }];
        let pipeline = if let Some(s) = surround {
            entries.push(wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&s.view) });
            entries.push(wgpu::BindGroupEntry { binding: 2, resource: s.params.as_entire_binding() });
            &self.composite
        } else {
            &self.pipeline
        };
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view texture convert"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("view texture convert"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// Render the targets that draw other views' textures (3D compositions seen
/// in 2D), inside the window camera's schedule: every 3D camera has recorded
/// its pass by now, so the texture is this frame's and the 2D view that draws
/// it shows it this frame. Each texture is converted for the mesh renderer first (a Bevy
/// camera writes sRGB that samples as linear; the mesh renderer reads raw sRGB-encoded,
/// premultiplied bytes), all into the graph's encoder.
fn render_textured_scenes(
    renderer: Res<RetainedRenderer>,
    views: Res<ExtractedViews>,
    target: Option<Res<RetainedTargetView>>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut ctx: bevy::render::renderer::RenderContext,
) {
    let mut state = renderer.0.lock().expect("retained renderer lock");
    let window = state.size;
    if window.x == 0 || window.y == 0 {
        return;
    }
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    probe::stream::render(device.wgpu_device(), ctx.command_encoder(), &gpu_images);
    let RetainedInner { inner, targets, convert, converted, raster, .. } = &mut *state;
    let convert = convert.get_or_insert_with(|| Convert::new(device.wgpu_device()));
    converted.retain(|id, _| targets.values().any(|t| t.textures.iter().any(|(_, h, _)| h.id() == *id)));
    for (key, t) in targets.iter_mut() {
        if t.rendered || t.textures.is_empty() {
            continue;
        }
        let handle = match key {
            None => target.as_ref().map(|t| &t.0),
            Some(e) => views.0.get(e).map(|v| &v.image),
        };
        let Some(gpu_image) = handle.and_then(|h| gpu_images.get(h)) else { continue };
        let mut bindings = TextureBindings::new();
        t.lines.bind(&mut bindings);
        if let Some(raster) = raster.as_ref() {
            raster.bind(&t.pages, &mut bindings);
        }
        let camera = t.surround.as_ref().and_then(|_| gpu_images.get(&t.textures[0].1));
        if let Some(s) = &t.surround {
            let Some(src) = camera else { continue };
            if s.ready {
                #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
                crate::vector::probe::count("surround composites", 1);
                convert.record(device.wgpu_device(), ctx.command_encoder(), &src.texture_view, &gpu_image.texture_view, Some(s));
                t.rendered = true;
                continue;
            }
        }
        let mut missing = false;
        for (id, image, size) in &t.textures {
            if camera.is_some() { break; }
            let Some(src) = gpu_images.get(image) else {
                missing = true;
                continue;
            };
            let entry = converted.entry(image.id()).or_insert_with(|| Convert::target(device.wgpu_device(), *size));
            if entry.2 != *size {
                *entry = Convert::target(device.wgpu_device(), *size);
            }
            convert.record(device.wgpu_device(), ctx.command_encoder(), &src.texture_view, &entry.1, None);
            bindings.insert(*id, entry.1.clone());
        }
        if missing {
            // A texture not on the GPU yet; try again next frame.
            continue;
        }
        let renderer = inner.get_or_insert_with(|| Renderer::new(device.wgpu_device()));
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        crate::vector::probe::count("textured draws", 1);
        renderer.render(&mut t.scene, device.wgpu_device(), queue.as_ref(), ctx.command_encoder(),
            t.surround.as_ref().map_or(&*gpu_image.texture_view, |s| &s.view), &bindings);
        if let (Some(s), Some(src)) = (&mut t.surround, camera) {
            s.ready = true;
            convert.record(device.wgpu_device(), ctx.command_encoder(), &src.texture_view, &gpu_image.texture_view, Some(s));
        }
        t.rendered = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_requires_one_unscoped_opaque_pixel_aligned_camera() {
        let viewport = Rect::new(0., 0., 80., 80.);
        let check = |at, kind, count, clipped| {
            let list = std::sync::Arc::new(Recorded::record(|b| {
                for _ in 0..count {
                    let draw = |b: &mut super::super::DisplayListBuilder<'_>| {
                        b.texture(at, Handle::default(), UVec2::splat(64), 1, kind);
                    };
                    if clipped { b.clipped(Affine::IDENTITY, viewport, draw); } else { draw(b); }
                }
                b.fill(Affine::IDENTITY, peniko::Color::BLACK, viewport);
            }));
            camera_rect(&[Item { cache: None, base: Affine::IDENTITY, list: &list }], viewport)
        };
        let camera = TextureKind::OpaqueCamera;
        assert_eq!(check(Affine::translate((-10., 4.)), camera, 1, false), Some(Rect::new(-10., 4., 54., 68.)));
        assert!(check(Affine::IDENTITY, camera, 2, false).is_none());
        assert!(check(Affine::IDENTITY, camera, 1, true).is_none());
        assert!(check(Affine::IDENTITY, TextureKind::Raster, 1, false).is_none());
        assert!(check(Affine::scale(2.), camera, 1, false).is_none());
        assert!(check(Affine::translate((0.5, 0.)), camera, 1, false).is_none());
    }

    #[test]
    fn only_texture_pixels_can_change_without_reencoding() {
        let texture = |version, transform, size, kind, image| DrawCmd::Texture {
            version, transform, size, kind, image,
        };
        let id = Affine::IDENTITY;
        let size = UVec2::splat(64);
        let initial = [texture(1, id, size, TextureKind::OpaqueCamera, Handle::default())];
        let changed = [texture(2, id, size, TextureKind::OpaqueCamera, Handle::default())];
        assert!(same_encoding(&initial, &changed));
        for cmd in [
            texture(2, Affine::scale(2.), size, TextureKind::OpaqueCamera, Handle::default()),
            texture(2, id, size * 2, TextureKind::OpaqueCamera, Handle::default()),
            texture(2, id, size, TextureKind::Raster, Handle::default()),
            texture(2, id, size, TextureKind::OpaqueCamera, bevy::asset::uuid_handle!("b0b746d2-1b36-44c8-a6c8-9f87f11b2668")),
            DrawCmd::PopLayer,
        ] {
            assert!(!same_encoding(&initial, &[cmd]));
        }
        assert!(!same_encoding(&initial, &[]));
        let mut both = changed.to_vec();
        both.push(DrawCmd::PopLayer);
        assert!(!same_encoding(&initial, &both));
    }
}
