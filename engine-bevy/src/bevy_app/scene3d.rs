use crate::camera_controller::CameraController;
use bevy::shape::Aabb3d;
use bevy::prelude::*;
use bevy::camera::visibility::RenderLayers;
use std::ops::Deref;
use bevy::core_pipeline::tonemapping::Tonemapping;

/// The camera of one 3D composition panel (ECM §7.1). It renders the
/// scenery layer (0) and its composition's layer into the panel's rect.
#[derive(Component, Debug)]
pub(crate) struct PanelCamera {
    pub panel: String,
    pub framed: bool,
}

/// A marker component for our shapes so we can query them separately from the ground plane
#[derive(Component, Clone)]
pub(crate) enum Shape {
    Box(Cuboid, Vec3),
}

#[derive(Component, Default)]
pub(crate) struct ActiveState {
    pub hover: bool,
    pub selected: bool,
}
impl ActiveState {
    pub(crate) fn is_active(&self) -> bool {
        self.hover || self.selected
    }
}

#[derive(Component, Debug)]
pub(crate) struct CurrentVolume(pub Aabb3d);
impl Deref for CurrentVolume {
    type Target = Aabb3d;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Lights on the scenery layer every 3D panel renders (`BL-18`: plain
/// background, no ruled ground floor competing with the model). Content is
/// materialised by `document_bridge`, and cameras come and go with panels.
pub(crate) fn setup_3d_scene(mut commands: Commands, mut clusters: ResMut<bevy::light::cluster::GlobalClusterSettings>) {
    // Both lights cover the apparatus. A single CPU-assigned cluster
    // avoids building and dispatching a per-view light grid every frame.
    clusters.gpu_clustering = None;
    // Lights
    commands.spawn((
        PointLight {
            shadow_maps_enabled: false,
            intensity: 07_000_000.,
            range: 100.0,
            ..default()
        },
        Transform::from_xyz(8.0, 9.0, 16.0),
    ));
    commands.spawn((
        PointLight {
            shadow_maps_enabled: false,
            intensity: 2_000_000.,
            range: 100.0,
            ..default()
        },
        Transform::from_xyz(-8.0, 9.0, -10.0),
    ));
}

/// Exact fit of an axis-aligned box `(lo, hi)` into a perspective camera
/// looking from `from` (unit vector), with a 12% margin (`BL-18`).
fn fit_camera(lo: Vec3, hi: Vec3, from: Vec3, fov: f32, aspect: f32, zoom: f32) -> Transform {
    let centre = (lo + hi) * 0.5;
    let half = ((hi - lo) * 0.5).max(Vec3::splat(0.1));
    let forward = (-from).normalize_or(Vec3::NEG_Z);
    let up_ref = if forward.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let right = forward.cross(up_ref).normalize_or(Vec3::X);
    let up = right.cross(forward).normalize_or(Vec3::Y);
    let rx = right.x.abs() * half.x + right.y.abs() * half.y + right.z.abs() * half.z;
    let ry = up.x.abs() * half.x + up.y.abs() * half.y + up.z.abs() * half.z;
    let rz = forward.x.abs() * half.x + forward.y.abs() * half.y + forward.z.abs() * half.z;
    let half_v = fov * 0.5;
    let half_h = (half_v.tan() * aspect.max(1e-3)).atan();
    let dist = (ry / half_v.tan()).max(rx / half_h.tan()) * 1.12 / zoom + rz;
    Transform::from_translation(centre + from * dist).looking_at(centre, up_ref)
}

/// Axis-aligned bounds of every 3D volume (meshes, lines) and embedded 2D
/// plane in composition `source`.
fn scene_bounds(
    store: &iron_document::Store,
    map: &crate::document_bridge::NodeMap,
    source: iron_document::NodeId,
    volumes: &Query<(&CurrentVolume, &crate::document_bridge::InComposition)>,
    planes: &Query<(&GlobalTransform, &crate::document_bridge::planes::EmbedPlane, &crate::document_bridge::InComposition), Without<EmbedCam>>,
) -> Option<(Vec3, Vec3)> {
    let own: Vec<Entity> = store.tree().descendants(source).into_iter().filter_map(|n| map.entity(n)).collect();
    let plane_corners = own.iter().filter_map(|&e| planes.get(e).ok()).filter(|(_, _, within)| within.0 == Some(source)).flat_map(|(gt, plane, _)| {
        let (w, h) = ((plane.region.width() / crate::document_bridge::planes::PX_PER_UNIT) as f32, (plane.region.height() / crate::document_bridge::planes::PX_PER_UNIT) as f32);
        [Vec3::ZERO, Vec3::new(w, 0.0, 0.0), Vec3::new(w, -h, 0.0), Vec3::new(0.0, -h, 0.0)].map(|c| {
            let p = gt.transform_point(c);
            (p, p)
        })
    });
    own.iter()
        .filter_map(|&e| volumes.get(e).ok())
        .filter(|(_, within)| within.0 == Some(source))
        .map(|(v, _)| (Vec3::from(v.min), Vec3::from(v.max)))
        .chain(plane_corners)
        .reduce(|(a0, a1), (b0, b1)| (a0.min(b0), a1.max(b1)))
}

/// One `Camera3d` per 3D composition panel: spawned when the panel appears,
/// its viewport and layers kept equal to the panel's, despawned with it.
/// The first camera gets the free-look controller (one at a time: the
/// controller drives a single camera).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_panel_cameras(
    mut commands: Commands,
    views: Res<crate::document_bridge::PanelViews>,
    store: Res<crate::document_bridge::DocumentStore>,
    map: Res<crate::document_bridge::NodeMap>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    volumes: Query<(&CurrentVolume, &crate::document_bridge::InComposition)>,
    planes: Query<(&GlobalTransform, &crate::document_bridge::planes::EmbedPlane, &crate::document_bridge::InComposition), Without<EmbedCam>>,
    mut cameras: Query<(Entity, &mut PanelCamera, &mut Camera, &mut RenderLayers, &mut Transform, Option<&mut CameraController>, Option<&mut ScreenRect>)>,
    others: Query<&Camera, Without<PanelCamera>>,
    controlled: Query<(), With<CameraController>>,
) {
    use iron_document::composition::Dims;
    let Ok(window) = windows.single() else { return };
    let (win_w, win_h) = (window.resolution.physical_width(), window.resolution.physical_height());
    if win_w == 0 || win_h == 0 {
        return;
    }
    let wanted: Vec<_> = views.0.iter().filter(|v| v.dims == Dims::Three).collect();
    for (e, pc, ..) in &cameras {
        if !wanted.iter().any(|v| v.panel == pc.panel) {
            commands.entity(e).despawn();
        }
    }
    let mut has_controller = !controlled.is_empty();
    let mut used: Vec<isize> = others.iter().map(|c| c.order).chain(cameras.iter().map(|(_, _, c, ..)| c.order)).collect();
    for view in &wanted {
        // Clamped to the window so resize races can never produce an
        // out-of-bounds viewport.
        let r = view.rect;
        let x = (r.x.max(0.0) as u32).min(win_w.saturating_sub(1));
        let y = (r.y.max(0.0) as u32).min(win_h.saturating_sub(1));
        let w = (r.w.max(1.0) as u32).min(win_w - x).max(1);
        let h = (r.h.max(1.0) as u32).min(win_h - y).max(1);
        let viewport = bevy::camera::Viewport {
            physical_position: UVec2::new(x, y),
            physical_size: UVec2::new(w, h),
            ..default()
        };
        let layers = RenderLayers::from_layers(&[0, view.layer]);
        if let Some((_, mut pc, mut camera, mut current, mut transform, controller, screen)) = cameras.iter_mut().find(|(_, pc, ..)| pc.panel == view.panel) {
            place(&mut camera, screen, &viewport);
            if *current != layers {
                *current = layers;
            }
            // Frame the composition to fit on first draw (`BL-18`).
            if !pc.framed
                && let Some(source) = view.composition
                && let Some((lo, hi)) = scene_bounds(&store.0, &map, source, &volumes, &planes)
            {
                *transform = fit_camera(lo, hi, DEFAULT_VIEW_FROM.normalize(), 60.0_f32.to_radians(), w as f32 / h as f32, 1.0);
                if let Some(mut c) = controller {
                    c.initialized = false;
                }
                pc.framed = true;
            }
            continue;
        }
        let mut ec = commands.spawn((
            Camera3d::default(),
            bevy::light::cluster::ClusterConfig::Single,
            bevy::render::view::Msaa::Off,
            Tonemapping::BlenderFilmic,
            // No clear: a clear load op wipes the whole shared target, not
            // just this viewport, erasing panels drawn before it. The
            // background camera (order -10) clears the window once.
            Camera { order: free_order(&mut used), ..default() },
            ScreenRect::of(&viewport),
            PanelCamera { panel: view.panel.clone(), framed: false },
            layers,
            Projection::Perspective(PerspectiveProjection {
                fov: 60.0_f32.to_radians(),
                near: 0.1,
                far: 1000.0,
                ..default()
            }),
            Transform::from_xyz(0.0, 7.0, 9.0).looking_at(Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
            Name::new(format!("panel camera {}", view.panel)),
        ));
        if !has_controller {
            ec.insert(CameraController::default());
            has_controller = true;
        }
    }
}

/// Outlines for the lit meshes: the highlighted nodes and what is under
/// them, looked up from the highlights (`EN-18`), never a pass over every
/// 3D shape.
pub(crate) fn render_active_shapes(
    mut gizmos: Gizmos,
    highlights: Res<crate::document_bridge::Highlights>,
    store: Res<crate::document_bridge::DocumentStore>,
    map: Res<crate::document_bridge::NodeMap>,
    query: Query<(&Shape, &Transform, &ActiveState)>,
) {
    use bevy::color::palettes::css::BLANCHED_ALMOND;
    use bevy::color::palettes::tailwind::BLUE_400;
    let doc = store.0.tree();
    let lit: std::collections::BTreeSet<iron_document::NodeId> = highlights.selected.iter().chain(&highlights.hovered).flat_map(|&n| std::iter::once(n).chain(doc.descendants(n))).collect();
    for (shape, transform, active_state) in lit.into_iter().filter_map(|n| map.entity(n)).filter_map(|e| query.get(e).ok()) {
        if !active_state.is_active() {
            continue;
        }
        let color = if active_state.selected {
            BLUE_400
        } else {
            BLANCHED_ALMOND
        };
        match shape {
            Shape::Box(cuboid, center) => {
                gizmos.primitive_3d(
                    &Cuboid::from_size(cuboid.size() * transform.scale.abs()),
                    Isometry3d::new(transform.transform_point(*center), transform.rotation),
                    color,
                );
            }
        }
    }
}

pub(crate) fn update_aabbes(
    mut commands: Commands,
    mut config_store: ResMut<bevy::gizmos::config::GizmoConfigStore>,
    meshes: Option<Res<Assets<Mesh>>>,
    query: Query<
        (Entity, &Shape, &Transform, Option<&GlobalTransform>, Option<&Mesh3d>),
        Or<(Changed<Shape>, Changed<Transform>, Changed<GlobalTransform>, Changed<Mesh3d>)>,
    >,
) {
    for (_, config, _) in config_store.iter_mut() {
        config.line.width = 3.;
    }
    for (entity, shape, transform, global, mesh3d) in query.iter() {
        let pose = global.map(|g| g.affine()).unwrap_or_else(|| {
            bevy::math::Affine3A::from_scale_rotation_translation(transform.scale, transform.rotation, transform.translation)
        });
        let aabb = mesh3d
            .and_then(|m| meshes.as_deref().and_then(|assets| assets.get(&m.0)))
            .and_then(|mesh| crate::bevy_app::picking::MeshGeometry::Mesh(mesh).world_aabb(pose))
            .or_else(|| match shape {
                Shape::Box(bounds, center) => crate::bevy_app::picking::box_world_aabb(pose, bounds.half_size, *center),
            });
        match aabb {
            Some((min, max)) => {
                commands.entity(entity).insert(CurrentVolume(Aabb3d { min: min.into(), max: max.into() }));
            }
            None => {
                commands.entity(entity).remove::<CurrentVolume>();
            }
        }
    }
}

/// "Show in" (ECM §7.2): frame each requested node in every panel that
/// shows it. A 2D panel pans so the node is centred, wherever it appears
/// in the panel: drawn directly, or through embeds (a node in an embedded
/// 3D composition centres that embed's view). A 3D panel showing the node's
/// composition keeps its viewing direction and backs off until the node's
/// bounds fill about half the view. Presentation only: nothing here
/// touches the document, and an authored camera never moves.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_focus(
    mut requests: ResMut<crate::document_bridge::FocusRequests>,
    store: Res<crate::document_bridge::DocumentStore>,
    views: Res<crate::document_bridge::PanelViews>,
    map: Res<crate::document_bridge::NodeMap>,
    spatial: Res<crate::document_bridge::SpatialScene>,
    mut view_cameras: ResMut<crate::document_bridge::ViewCameras>,
    dpr: Res<crate::Dpr>,
    volumes: Query<(&GlobalTransform, Option<&CurrentVolume>)>,
    mut cameras: Query<(&PanelCamera, &mut Transform, &Projection, Option<&mut CameraController>)>,
) {
    use iron_document::composition::{self, Dims};
    for id in requests.0.drain(..) {
        let doc = store.0.tree();
        let target = composition::composition_of(doc, id);
        for view in &views.0 {
            match view.dims {
                Dims::Two => {
                    // `locate` answers in the panel's document space, so
                    // the pan is absolute; the zoom is kept.
                    let Some(r) = crate::document_bridge::nest::locate(&store.0, &spatial, view, id) else { continue };
                    let centre = Vec2::new(r.center().x as f32, r.center().y as f32);
                    let camera = view_cameras.0.entry(view.panel.clone()).or_default();
                    camera.pan = Vec2::new(view.rect.w, view.rect.h) * 0.5 - centre * camera.scale(dpr.0);
                    info!("focus {id}: panel {} pans to centre it", view.panel);
                }
                Dims::Three if view.composition == target => {
                    let Some((global, volume)) = map.entity(id).and_then(|e| volumes.get(e).ok()) else { continue };
                    let (centre, radius) = match volume {
                        Some(v) => {
                            let (min, max) = (Vec3::from(v.min), Vec3::from(v.max));
                            ((min + max) * 0.5, ((max - min) * 0.5).length().max(0.1))
                        }
                        None => (global.translation(), 1.0),
                    };
                    for (pc, mut transform, projection, controller) in &mut cameras {
                        if pc.panel != view.panel {
                            continue;
                        }
                        let fov = match projection {
                            Projection::Perspective(p) => p.fov,
                            _ => 60f32.to_radians(),
                        };
                        let dist = (radius / (fov * 0.5).tan() * 2.0).max(radius * 2.0);
                        let forward = transform.forward().as_vec3();
                        *transform = Transform::from_translation(centre - forward * dist).looking_at(centre, Vec3::Y);
                        if let Some(mut c) = controller {
                            // The controller caches yaw and pitch; re-read them.
                            c.initialized = false;
                        }
                        info!("focus {id}: panel {} camera frames it", view.panel);
                    }
                }
                Dims::Three => {}
            }
        }
    }
}

/// Camera orders available to 3D views: between the background camera
/// (-10) and the vector composite (10), which must stay on top. Cameras
/// sharing an order make Bevy skip one, so each new one takes the lowest
/// free slot.
fn free_order(used: &mut Vec<isize>) -> isize {
    let o = (-9..=9).find(|o| !used.contains(o)).unwrap_or(9);
    used.push(o);
    o
}

/// The camera of one 3D embed seen in a 2D panel (ECM §7.4), keyed like
/// its `EmbedView`. For the derived default view, `framed` is the sphere it
/// is heading for and `shown` the one it frames now, easing towards it.
#[derive(Component, Debug)]
pub(crate) struct EmbedCam {
    pub key: String,
    framed: Option<(Vec3, Vec3)>,
    shown: Option<(Vec3, Vec3)>,
}

/// The direction the derived default view looks from.
const DEFAULT_VIEW_FROM: Vec3 = Vec3::new(0.0, 0.55, 0.85);
/// `DEFAULT_VIEW_FROM`'s tilt, radians: an orbit starts there.
pub(crate) const DEFAULT_PITCH: f32 = 0.5743;
const DEFAULT_FOV: f32 = 0.8;
/// The derived view's dead zone: content whose bounding sphere stays within
/// this fraction of the framed one, in radius and in centre (relative to
/// the radius), keeps the framing. 5% of radius is about 10% of the area on
/// screen, and the framing's 10% margin still holds all of it.
const FRAME_SLACK: f32 = 0.05;
/// How quickly the derived view follows a new framing: the time constant of
/// its easing, seconds.
const FRAME_EASE: f32 = 0.3;

/// Set a perspective camera's field of view, touching the projection only
/// when it differs: a changed projection re-renders the view.
fn set_fov(projection: &mut Mut<Projection>, fov: f32) {
    if matches!(&**projection, Projection::Perspective(p) if p.fov != fov)
        && let Projection::Perspective(p) = projection.as_mut()
    {
        p.fov = fov;
    }
}

/// One `Camera3d` per 3D embed view: viewport at the embed's rectangle,
/// rendering scenery plus the embedded composition's layer, posed by the
/// named camera node or by the derived default view that frames all of
/// the composition's meshes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_embed_cameras(
    mut commands: Commands,
    embeds: Res<crate::document_bridge::EmbedViews>,
    store: Res<crate::document_bridge::DocumentStore>,
    map: Res<crate::document_bridge::NodeMap>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    poses: Query<&GlobalTransform, Without<EmbedCam>>,
    volumes: Query<(&CurrentVolume, &crate::document_bridge::InComposition)>,
    planes: Query<(&GlobalTransform, &crate::document_bridge::planes::EmbedPlane, &crate::document_bridge::InComposition), Without<EmbedCam>>,
    mut cams: Query<(Entity, &mut EmbedCam, &mut Camera, &mut RenderLayers, &mut Transform, &mut GlobalTransform, &mut Projection, Option<&mut ScreenRect>, Option<&mut PointerToCamera>)>,
    others: Query<&Camera, Without<EmbedCam>>,
    time: Res<Time>,
) {
    let _ = windows;
    for (e, cam, ..) in &cams {
        if !embeds.0.iter().any(|v| v.key == cam.key) {
            commands.entity(e).despawn();
        }
    }
    let mut used: Vec<isize> = others.iter().map(|c| c.order).chain(cams.iter().map(|(_, _, c, ..)| c.order)).collect();
    for view in &embeds.0 {
        // The whole embed at its on-screen scale, into the camera's texture;
        // the 2D view crops it (no reframing to a clipped strip).
        let (w, h) = (view.size.x.max(1), view.size.y.max(1));
        let viewport = bevy::camera::Viewport { physical_position: UVec2::ZERO, physical_size: view.size.max(UVec2::ONE), ..default() };
        let layers = RenderLayers::from_layers(&[0, view.layer]);
        let entity = match cams.iter().find(|(_, c, ..)| c.key == view.key).map(|(e, ..)| e) {
            Some(e) => e,
            None => {
                commands.spawn((
                        Camera3d::default(),
                        bevy::light::cluster::ClusterConfig::Single,
                        bevy::render::view::Msaa::Off,
                        Tonemapping::BlenderFilmic,
                        Camera { order: free_order(&mut used), ..default() },
                        ScreenRect::of(&viewport),
                        PointerToCamera(view.to_texture),
                        EmbedCam { key: view.key.clone(), framed: None, shown: None },
                        layers.clone(),
                        Projection::Perspective(PerspectiveProjection { fov: DEFAULT_FOV, near: 0.1, far: 1000.0, ..default() }),
                        Transform::from_translation(DEFAULT_VIEW_FROM * 10.0).looking_at(Vec3::ZERO, Vec3::Y),
                        Name::new(format!("embed camera {}", view.key)),
                    ));
                // Posed from next frame, once the components exist.
                continue;
            }
        };
        let Ok((_, mut cam, mut camera, mut current, mut transform, mut global, mut projection, screen, pointer)) = cams.get_mut(entity) else { continue };
        place(&mut camera, screen, &viewport);
        if let Some(mut p) = pointer
            && p.0 != view.to_texture
        {
            p.0 = view.to_texture;
        }
        if *current != layers {
            *current = layers;
        }
        let aspect = (w as f32 / h as f32).max(1e-3);
        match view.camera {
            // A camera node: its pose and lens, as authored.
            Some(node) => {
                let Some(pose) = map.entity(node).and_then(|e| poses.get(e).ok()) else { continue };
                let t = pose.compute_transform();
                if *transform != t {
                    *transform = t;
                }
                let fov = "camera.fov".parse().ok().and_then(|p| store.0.resolved(node, p)).and_then(|v| v.as_f64()).unwrap_or(DEFAULT_FOV as f64) as f32;
                set_fov(&mut projection, fov);
                cam.framed = None;
                cam.shown = None;
            }
            // The derived default view: frame every mesh of the composition
            // from a fixed direction. A change of the content's bounds inside
            // the dead zone (`FRAME_SLACK`) keeps the framing; past it, the
            // view eases to the new one (`FRAME_EASE`).
            None => {
                // Fit the exact axis-aligned box of every 3D volume (meshes,
                // lines) and embedded plane in the composition (`BL-18`).
                let (lo, hi) = scene_bounds(&store.0, &map, view.source, &volumes, &planes).unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)));
                let target = match cam.framed {
                    Some((l0, h0)) => {
                        let (c0, r0) = ((l0 + h0) * 0.5, ((h0 - l0) * 0.5).length().max(0.25));
                        let (c, r) = ((lo + hi) * 0.5, ((hi - lo) * 0.5).length().max(0.25));
                        if (r / r0 - 1.0).abs() <= FRAME_SLACK && c.distance(c0) <= FRAME_SLACK * r0 { (l0, h0) } else { (lo, hi) }
                    }
                    None => (lo, hi),
                };
                cam.framed = Some(target);
                // The first framing is immediate; later ones ease, and land
                // exactly once close, so a settled view stops re-rendering.
                let shown = match cam.shown {
                    Some((l, h)) => {
                        let k = 1.0 - (-time.delta_secs() / FRAME_EASE).exp();
                        let (l, h) = (l.lerp(target.0, k), h.lerp(target.1, k));
                        let r = ((target.1 - target.0) * 0.5).length().max(0.25);
                        if l.distance(target.0) < 1e-3 * r && h.distance(target.1) < 1e-3 * r { target } else { (l, h) }
                    }
                    None => target,
                };
                cam.shown = Some(shown);
                // The embed's orbit (BL-6): a turn and tilt about the centre, and a zoom.
                let orbit = |f: &str| format!("orbit.{f}").parse().ok().and_then(|p| store.0.resolved(view.embed, p)).and_then(|v| v.as_f64()).filter(|x| x.is_finite());
                let from = match (orbit("yaw"), orbit("pitch")) {
                    (None, None) => DEFAULT_VIEW_FROM.normalize(),
                    (yaw, pitch) => {
                        let (yaw, pitch) = (yaw.unwrap_or(0.0) as f32, pitch.unwrap_or(DEFAULT_PITCH as f64).clamp(-1.5, 1.5) as f32);
                        Vec3::new(yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos())
                    }
                };
                let zoom = orbit("zoom").unwrap_or(1.0).clamp(0.05, 50.0) as f32;
                let posed = fit_camera(shown.0, shown.1, from, DEFAULT_FOV, aspect, zoom);
                if *transform != posed {
                    *transform = posed;
                }
                set_fov(&mut projection, DEFAULT_FOV);
            }
        }
        // Posed after propagation, so the pose goes to the global transform
        // too: Bevy renders from that, and would otherwise show this pose
        // (and the gizmo would sit on it) a frame late.
        let posed = GlobalTransform::from(*transform);
        if *global != posed {
            *global = posed;
        }
    }
}


// ---------------------------------------------------------------------------
// View textures (plans/specs/view-textures.md, spike S1 and S3): a 3D camera
// renders into its own texture sized to its rectangle, pasted into the
// window by a composite quad, and renders only when what it shows changed.

/// Where a texture-backed camera's output goes in the window. Written by the
/// camera sync systems in place of a viewport.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScreenRect {
    pub pos: UVec2,
    pub size: UVec2,
}

impl ScreenRect {
    fn of(v: &bevy::camera::Viewport) -> Self {
        ScreenRect { pos: v.physical_position, size: v.physical_size }
    }
}

/// Keep a camera's screen rectangle current (its texture, viewport and
/// composite follow in `sync_view_images`).
fn place(_camera: &mut Mut<Camera>, screen: Option<Mut<ScreenRect>>, viewport: &bevy::camera::Viewport) {
    if let Some(mut s) = screen {
        let next = ScreenRect::of(viewport);
        if *s != next {
            *s = next;
        }
    }
}

/// A texture-backed camera's target and the quad that composites it.
#[derive(Component, Debug)]
pub(crate) struct ViewImage {
    pub(crate) image: Handle<Image>,
    bucket: UVec2,
    /// Renders this frame: its version moves on, so the 2D view drawing it
    /// re-renders in step (see `EmbedImages`).
    was_active: bool,
    version: u32,
    material: Handle<crate::vector::view_composite::ViewCompositeMaterial>,
    /// Frames still to render whatever happens: a new texture is not on the
    /// GPU for a frame or two.
    fresh: u8,
    /// Frames to stay awake after a change. A view woken for a single frame
    /// can render with per-view state (light clusters, visibility) from
    /// before it slept, so it renders a few frames before sleeping again.
    awake: u8,
}

/// For a camera whose texture is drawn inside a 2D view (a 3D embed), the
/// map from window px to its own texture px, through every transform on the
/// way (it may rotate and scale).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct PointerToCamera(pub kurbo::Affine);

/// Window px → this camera's own target px: through the embed's mapping, or
/// offset by the panel rectangle's corner.
pub(crate) fn window_to_camera(rect: Option<&ScreenRect>, pointer: Option<&PointerToCamera>) -> kurbo::Affine {
    pointer.map_or_else(|| {
        let pos = rect.map_or(Vec2::ZERO, |s| s.pos.as_vec2());
        kurbo::Affine::translate((-(pos.x as f64), -(pos.y as f64)))
    }, |p| p.0)
}

pub(crate) fn to_camera_px(screen: Vec2, rect: Option<&ScreenRect>, pointer: Option<&PointerToCamera>) -> Vec2 {
    let q = window_to_camera(rect, pointer) * kurbo::Point::new(screen.x as f64, screen.y as f64);
    Vec2::new(q.x as f32, q.y as f32)
}

/// Keep each texture-backed camera's target, viewport and composite equal to
/// its screen rectangle, and render it only when something it shows changed:
/// its rectangle, its pose or lens, or any 3D content on its layers (moved,
/// highlighted, added or removed); or every frame while what it shows is
/// free running (`Liveness`, free-running.md), which is how a producer's
/// Bevy-side entities, which are not `Doc3d`, reach the screen.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_view_images(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::vector::view_composite::ViewCompositeMaterial>>,
    mut quad: Local<Option<Handle<Mesh>>>,
    mut cams: Query<(Entity, Ref<ScreenRect>, &mut Camera, Option<&mut ViewImage>, Option<&mut bevy::camera::RenderTarget>, &RenderLayers, Ref<GlobalTransform>, Ref<Projection>, Option<&EmbedCam>, Option<&PanelCamera>)>,
    liveness: Res<crate::document_bridge::liveness::Liveness>,
    content: Query<(&RenderLayers, Ref<GlobalTransform>, Ref<ActiveState>), With<crate::document_bridge::Doc3d>>,
    mut removed: RemovedComponents<crate::document_bridge::Doc3d>,
    composites: Query<(Entity, &ViewCompositeOf)>,
    clear: Res<ClearColor>,
    mut embed_images: ResMut<crate::document_bridge::EmbedImages>,
) {
    let mut published = std::collections::BTreeMap::new();
    use crate::vector::view_composite::{MODE_STRAIGHT_SRGB, ViewCompositeMaterial, bucket, unit_quad};
    let quad = quad.get_or_insert_with(|| meshes.add(unit_quad())).clone();
    let removed_any = removed.read().count() > 0;
    for (entity, screen, mut camera, view, target, layers, pose, projection, embed, panel) in &mut cams {
        let live = panel.is_some_and(|p| liveness.panels.contains(&p.panel)) || embed.is_some_and(|e| liveness.embeds.contains(&e.key));
        let size = screen.size.max(UVec2::ONE);
        let want = bucket(size);
        let rect = Vec4::new(screen.pos.x as f32, screen.pos.y as f32, size.x as f32, size.y as f32);
        let params = Vec4::new(want.x as f32, want.y as f32, MODE_STRAIGHT_SRGB, 0.0);
        // The app's clear colour follows the light/dark theme
        // (`engine_api::set_dark_mode`). Decided here, before the version
        // below moves, so the 2D view drawing an embed's texture redraws too.
        let clear_changed = !matches!(camera.clear_color, ClearColorConfig::Custom(c) if c == clear.0);
        let mut dirty = live || clear_changed || screen.is_changed() || pose.is_changed() || projection.is_changed() || removed_any;
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        if embed.is_some() && crate::vector::probe::retained::pinned() { dirty = true; }
        let mut awake: Option<u8> = None;
        match view {
            Some(mut v) if v.bucket == want => {
                if screen.is_changed()
                    && let Some(mut m) = materials.get_mut(&v.material)
                {
                    m.rect = rect;
                }
                if v.fresh > 0 {
                    v.fresh -= 1;
                    dirty = true;
                }
                if !dirty {
                    dirty = content.iter().any(|(l, g, a)| l.intersects(layers) && (g.is_changed() || a.is_changed()));
                }
                v.awake = if dirty { 3 } else { v.awake.saturating_sub(1) };
                awake = Some(v.awake);
                v.was_active = dirty || v.awake > 0;
                // Rendering this frame: the 2D view that draws this texture
                // re-renders this frame too, inside the render graph after
                // this camera (`render_textured_scenes`).
                if v.was_active {
                    v.version = v.version.wrapping_add(1);
                }
                if let Some(ec) = embed {
                    published.insert(ec.key.clone(), crate::document_bridge::EmbedImage { image: v.image.clone(), size, version: v.version });
                }
            }
            existing => {
                // A new texture: first use, or the size crossed a bucket.
                // Copyable too: an agent's 3D picture (`capture`) reads it
                // back, and a copy from a texture without `COPY_SRC` is
                // invalid, so that read would never complete.
                let mut texture = Image::new_target_texture(want.x, want.y, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None);
                texture.texture_descriptor.usage |= bevy::render::render_resource::TextureUsages::COPY_SRC;
                let image = images.add(texture);
                match existing {
                    Some(mut v) => {
                        if let Some(mut m) = materials.get_mut(&v.material) {
                            m.texture = image.clone();
                            m.rect = rect;
                            m.params = params;
                        }
                        v.image = image.clone();
                        v.bucket = want;
                        v.fresh = 2;
                        v.was_active = true;
                        v.version = v.version.wrapping_add(1);
                        // Published this frame too: left out, the 2D view
                        // that embeds it would draw a frame with no 3D view
                        // in it, a flash on every bucket a zoom crosses.
                        if let Some(ec) = embed {
                            published.insert(ec.key.clone(), crate::document_bridge::EmbedImage { image: image.clone(), size, version: v.version });
                        }
                    }
                    None => {
                        let material = materials.add(ViewCompositeMaterial { texture: image.clone(), rect, params });
                        // A 3D embed's texture is drawn by the 2D view that
                        // embeds it; only panel cameras paste into the window.
                        if embed.is_none() {
                            commands.spawn((
                                Mesh2d(quad.clone()),
                                MeshMaterial2d(material.clone()),
                                // Under the vector composite (z = 0): 2D content
                                // stays on top, as with viewport cameras.
                                Transform::from_xyz(0.0, 0.0, -1.0),
                                RenderLayers::layer(crate::vector::VECTOR_LAYER),
                                bevy::camera::visibility::NoFrustumCulling,
                                Visibility::Visible,
                                ViewCompositeOf(entity),
                                Name::new("view composite"),
                            ));
                        }
                        commands.entity(entity).insert(ViewImage { image: image.clone(), bucket: want, material, fresh: 2, awake: 0, was_active: true, version: 0 });
                    }
                }
                // In place where it exists, so Bevy's camera update, which
                // runs after this, sizes the camera's render to the new
                // texture this frame. Through commands it would see the old
                // one, render at the old size and scale the result into the
                // new texture: a shrunken 3D view on each bucket a zoom
                // crosses.
                match target {
                    Some(mut t) => *t = bevy::camera::RenderTarget::from(image),
                    None => {
                        commands.entity(entity).insert(bevy::camera::RenderTarget::from(image));
                    }
                }
                dirty = true;
            }
        }
        let viewport = bevy::camera::Viewport { physical_position: UVec2::ZERO, physical_size: size, ..default() };
        if camera.viewport.as_ref().is_none_or(|v| v.physical_size != size || v.physical_position != UVec2::ZERO) {
            camera.viewport = Some(viewport);
        }
        if clear_changed {
            camera.clear_color = ClearColorConfig::Custom(clear.0);
        }
        let active = dirty || awake.is_some_and(|a| a > 0);
        if active && let Some(p) = panel {
            crate::view_rates::rendered_3d(&p.panel);
        }
        if camera.is_active != active {
            camera.is_active = active;
        }
    }
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    {
        use crate::vector::probe::count;
        crate::vector::probe::stream::cameras(&published, &embed_images.0);
        for (key, image) in &published {
            match embed_images.0.get(key) {
                Some(old) if old.image == image.image && old.size == image.size => {
                    count("camera pixels", usize::from(old.version != image.version));
                }
                _ => count("camera bindings", 1),
            }
        }
        count("camera removals", embed_images.0.keys().filter(|k| !published.contains_key(*k)).count());
    }
    if embed_images.0 != published {
        embed_images.0 = published;
    }
    // A camera that went away takes its composite with it.
    for (e, of) in &composites {
        if cams.get(of.0).is_err() {
            commands.entity(e).despawn();
        }
    }
}

/// The camera whose texture a composite quad pastes.
#[derive(Component, Debug)]
pub(crate) struct ViewCompositeOf(Entity);

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn update_aabbes_matches_evaluated_mesh_bounds_under_rotation_and_flip() {
        let mut world = World::new();
        world.init_resource::<bevy::gizmos::config::GizmoConfigStore>();
        let mut meshes = Assets::<Mesh>::default();
        // Asymmetric triangle mesh: rotating its local AABB would be looser than its true vertices.
        let mut tri = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, bevy::asset::RenderAssetUsages::default());
        tri.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]]);
        tri.insert_indices(bevy::mesh::Indices::U32(vec![0, 1, 2]));
        let pose = bevy::math::Affine3A::from_scale_rotation_translation(
            Vec3::new(-1.0, 1.0, 1.0),
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
            Vec3::new(1.0, -2.0, 0.5),
        );
        let expected = crate::bevy_app::picking::MeshGeometry::Mesh(&tri).world_aabb(pose).unwrap();
        let handle = meshes.add(tri);
        world.insert_resource(meshes);

        let e = world.spawn((
            Mesh3d(handle),
            Shape::Box(Cuboid::from_size(Vec3::new(2.0, 2.0, 0.0)), Vec3::new(1.0, 1.0, 0.0)),
            Transform::from_matrix(Mat4::from(pose)),
            GlobalTransform::from(pose),
        )).id();

        world.run_system_once(update_aabbes).unwrap();
        let vol = world.get::<CurrentVolume>(e).expect("CurrentVolume computed");
        assert!(Vec3::from(vol.0.min).abs_diff_eq(expected.0, 1e-5));
        assert!(Vec3::from(vol.0.max).abs_diff_eq(expected.1, 1e-5));
    }
}
