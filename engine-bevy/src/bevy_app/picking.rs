use iron_document::Tree;
use bevy::camera::{CameraProjection, RenderTargetInfo, Viewport};
use bevy::shape::{Aabb3d, RayCast3d};
use bevy::prelude::*;

use crate::bevy_app::scene3d::{CurrentVolume, EmbedCam, PanelCamera, PointerToCamera, ScreenRect, to_camera_px};
use crate::document_bridge::planes::{EmbedPlane, PX_PER_UNIT};
use crate::document_bridge::{DocumentStore, EmbedViews, InComposition, MeshAssets, PanelViews, Provenance, nest};
use iron_document::NodeId;
use iron_document::composition::Dims;

/// Default perspective lens parameters shared by interactive 3D views and SDK queries.
pub const DEFAULT_NEAR: f32 = 0.1;
pub const DEFAULT_FAR: f32 = 1000.0;
pub const DEFAULT_FOV: f32 = 0.8;

/// A camera's projected screen bounds for a world-space AABB, clipped against its near plane.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectedAabb {
    pub near_clipped: bool,
    pub screen: Option<[f32; 4]>,
    pub in_frame: Option<[f32; 4]>,
    pub depth: Option<[f32; 2]>,
}

/// One ray-mesh triangle intersection along a [`Ray3d`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshRayHit {
    /// Distance along the ray from `ray.origin`.
    pub distance: f32,
    pub point: Vec3,
    pub triangle: usize,
}

/// A Bevy [`Camera`] + [`GlobalTransform`] built with [`PerspectiveProjection`] for
/// evaluating a document camera node at an arbitrary viewport using the same projection
/// and ray-casting math as the interactive 3D picker.
#[derive(Clone, Debug)]
pub struct PerspectiveView {
    pub camera: Camera,
    pub transform: GlobalTransform,
    pub near: f32,
}

impl PerspectiveView {
    pub fn new(transform: GlobalTransform, fov: f32, viewport: Vec2, near: f32) -> Result<Self, String> {
        if ![viewport.x, viewport.y, fov].iter().all(|v| v.is_finite() && *v > 0.0) || fov >= std::f32::consts::PI {
            return Err("invalid viewport or vertical field of view".into());
        }
        if !near.is_finite() || near <= 0.0 {
            return Err("visibility: near must be a positive number".into());
        }
        if !transform.affine().is_finite() || transform.affine().matrix3.determinant().abs() <= 1e-12 {
            return Err("invalid camera transform".into());
        }
        let projection = PerspectiveProjection {
            fov,
            aspect_ratio: viewport.x / viewport.y,
            near,
            far: DEFAULT_FAR,
            ..default()
        };
        let (physical_size, scale_factor) = viewport_target_info(viewport);
        let mut camera = Camera {
            viewport: Some(Viewport {
                physical_position: UVec2::ZERO,
                physical_size,
                ..default()
            }),
            ..default()
        };
        camera.computed.clip_from_view = projection.get_clip_from_view();
        camera.computed.target_info = Some(RenderTargetInfo { physical_size, scale_factor });
        Ok(Self { camera, transform, near })
    }

    pub fn from_document_camera(
        store: &iron_document::Store,
        comp: NodeId,
        camera: NodeId,
        viewport: Vec2,
        near: f32,
    ) -> Result<Self, String> {
        let doc = store.tree();
        if camera.is_session()
            || !doc.live(camera).is_some_and(|entry| entry.ty.name() == "camera")
            || iron_document::composition::composition_of(doc, camera) != Some(comp)
        {
            return Err("expected a camera in this composition".into());
        }
        let fov = store
            .resolved(camera, "camera.fov".parse().unwrap())
            .and_then(|value| value.as_f64())
            .unwrap_or(DEFAULT_FOV as f64) as f32;
        let cols = store.world_affine3(camera).to_cols().map(|value| value as f32);
        let pose = GlobalTransform::from(
            GlobalTransform::from(bevy::math::Affine3A::from_cols_array(&cols)).compute_transform(),
        );
        Self::new(pose, fov, viewport, near)
    }

    pub fn ray(&self, pixel: Vec2) -> Result<Ray3d, String> {
        camera_ray(&self.camera, &self.transform, pixel).ok_or_else(|| "invalid camera ray".into())
    }

    pub fn axial_depth(&self, world_point: Vec3) -> f32 {
        camera_axial_depth(&self.transform, world_point)
    }

    pub fn project(&self, world_point: Vec3) -> Result<Vec3, String> {
        project_world_point(&self.camera, &self.transform, world_point)
    }

    pub fn unproject(&self, pixel: Vec2, depth: f32) -> Result<Vec3, String> {
        unproject_pixel(&self.camera, &self.transform, pixel, depth)
    }

    pub fn project_aabb(&self, min: Vec3, max: Vec3) -> Result<ProjectedAabb, String> {
        project_aabb(&self.camera, &self.transform, min, max, self.near)
    }
}

/// Represent a positive logical viewport size losslessly (or sub-millipixel for
/// fractional sizes) inside Bevy's `UVec2` `Viewport` / `RenderTargetInfo`.
fn viewport_target_info(viewport: Vec2) -> (UVec2, f32) {
    const EXACT_F32_INT_MAX: f32 = 16_777_216.0;
    if viewport.x.fract() == 0.0
        && viewport.y.fract() == 0.0
        && viewport.x >= 1.0
        && viewport.y >= 1.0
        && viewport.x <= EXACT_F32_INT_MAX
        && viewport.y <= EXACT_F32_INT_MAX
    {
        return (UVec2::new(viewport.x as u32, viewport.y as u32), 1.0);
    }
    let scale = (1024.0 / viewport.min_element().min(1.0))
        .min(EXACT_F32_INT_MAX / viewport.max_element())
        .max(1.0);
    let physical = (viewport * scale).round().as_uvec2().max(UVec2::ONE);
    (physical, scale)
}

#[derive(Default)]
pub struct Pick2dCache {
    key: Option<(Vec2, Option<crate::document_bridge::PanelView>, iron_document::Version, u64, u64, bool)>,
    overlay: Vec<crate::Hit2D>,
    embed: Option<String>,
    chain: Vec<NodeId>,
}

/// Build a world ray through a camera's viewport coordinates using Bevy's
/// actual [`Camera::viewport_to_world`] projection math (starting on the near plane).
pub fn camera_ray(
    camera: &Camera,
    cam_transform: &GlobalTransform,
    viewport_pos: Vec2,
) -> Option<Ray3d> {
    if !viewport_pos.is_finite() {
        return None;
    }
    camera.viewport_to_world(cam_transform, viewport_pos).ok()
}

/// Axial depth of `world_point` in front of `cam_transform` (positive along local `-Z`).
pub fn camera_axial_depth(cam_transform: &GlobalTransform, world_point: Vec3) -> f32 {
    -cam_transform.affine().inverse().transform_point3(world_point).z
}

/// Positive near clip distance from a perspective camera's projection matrix,
/// falling back to [`DEFAULT_NEAR`] when unavailable.
pub fn camera_near(camera: &Camera) -> f32 {
    let near = camera.clip_from_view().w_axis.z;
    if near.is_finite() && near > 0.0 { near } else { DEFAULT_NEAR }
}

/// Clip a world-space segment `[a, b]` to the half-space in front of `near`
/// (`axial_depth >= near`). Returns `None` if both endpoints are behind `near`.
pub fn clip_segment_to_near(
    cam_transform: &GlobalTransform,
    a: Vec3,
    b: Vec3,
    near: f32,
) -> Option<(Vec3, Vec3)> {
    let da = camera_axial_depth(cam_transform, a);
    let db = camera_axial_depth(cam_transform, b);
    if !da.is_finite() || !db.is_finite() || (da < near && db < near) {
        return None;
    }
    if da >= near && db >= near {
        return Some((a, b));
    }
    let t = ((near - da) / (db - da)).clamp(0.0, 1.0);
    let cross = a.lerp(b, t);
    if da < near { Some((cross, b)) } else { Some((a, cross)) }
}

/// Sutherland–Hodgman clip of a world-space polygon to `axial_depth >= near`.
pub fn clip_polygon_to_near(
    cam_transform: &GlobalTransform,
    polygon: &[Vec3],
    near: f32,
) -> Vec<Vec3> {
    if polygon.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for i in 0..polygon.len() {
        let a = polygon[i];
        let b = polygon[(i + 1) % polygon.len()];
        let da = camera_axial_depth(cam_transform, a);
        let db = camera_axial_depth(cam_transform, b);
        if !da.is_finite() || !db.is_finite() {
            return Vec::new();
        }
        let a_in = da >= near;
        let b_in = db >= near;
        if a_in {
            out.push(a);
        }
        if a_in != b_in {
            let t = ((near - da) / (db - da)).clamp(0.0, 1.0);
            out.push(a.lerp(b, t));
        }
    }
    out
}

/// Project a world point into `[viewport_x, viewport_y, positive_axial_depth]`
/// using the camera's actual `clip_from_view` matrix and logical viewport rect.
/// Matches [`Camera::world_to_viewport_with_depth`] for points past the near plane,
/// while also allowing positive depths closer than the near plane (still rejecting
/// points at or behind the camera eye).
pub fn project_world_point(
    camera: &Camera,
    cam_transform: &GlobalTransform,
    world_point: Vec3,
) -> Result<Vec3, String> {
    if !world_point.is_finite() {
        return Err("point is not in front of camera".into());
    }
    let view_point = cam_transform.affine().inverse().transform_point3(world_point);
    if !view_point.is_finite() || view_point.z >= 0.0 {
        return Err("point is not in front of camera".into());
    }
    let rect = camera.logical_viewport_rect().ok_or("invalid camera viewport")?;
    // Clipped intersections can round just inside the near plane. Project
    // the already validated view point without a second frustum rejection.
    let ndc = camera.clip_from_view().project_point3(view_point);
    let px = (ndc.x + 1.0) * 0.5 * rect.width() + rect.min.x;
    let py = (-ndc.y + 1.0) * 0.5 * rect.height() + rect.min.y;
    let depth = -view_point.z;
    if ![px, py, depth].iter().all(|v| v.is_finite()) {
        return Err("point is not in front of camera".into());
    }
    Ok(Vec3::new(px, py, depth))
}

/// Unproject a viewport pixel at positive axial `depth` into world space using
/// Bevy's [`Camera::viewport_to_ndc`] and [`Camera::ndc_to_world`].
pub fn unproject_pixel(
    camera: &Camera,
    cam_transform: &GlobalTransform,
    pixel: Vec2,
    depth: f32,
) -> Result<Vec3, String> {
    if !pixel.is_finite() {
        return Err("invalid camera ray".into());
    }
    if !depth.is_finite() || depth <= 0.0 {
        return Err("expected positive camera depth".into());
    }
    let ndc_xy = camera.viewport_to_ndc(pixel).map_err(|_| "invalid camera ray")?;
    // For Bevy's infinite-reverse perspective matrix, `clip_from_view().w_axis.z`
    // is `near` and `ndc_z = near / axial_depth`.
    let near = camera.clip_from_view().w_axis.z;
    let world = camera
        .ndc_to_world(cam_transform, ndc_xy.extend(near / depth))
        .ok_or("invalid camera ray")?;
    if !world.is_finite() {
        return Err("invalid camera ray".into());
    }
    Ok(world)
}

/// Clip a world AABB against the camera's near plane (`axial_depth >= near`) and
/// project all surviving corners and edge crossings with [`project_world_point`].
pub fn project_aabb(
    camera: &Camera,
    cam_transform: &GlobalTransform,
    min: Vec3,
    max: Vec3,
    near: f32,
) -> Result<ProjectedAabb, String> {
    let corners: [Vec3; 8] = std::array::from_fn(|k| {
        Vec3::new(
            if k & 1 != 0 { max.x } else { min.x },
            if k & 2 != 0 { max.y } else { min.y },
            if k & 4 != 0 { max.z } else { min.z },
        )
    });
    let z: [f32; 8] = corners.map(|c| camera_axial_depth(cam_transform, c));
    let near_clipped = z.iter().any(|&d| d < near);
    let mut kept = Vec::with_capacity(12);
    for (k, &corner) in corners.iter().enumerate() {
        if z[k] >= near {
            kept.push(corner);
        }
    }
    for a in 0..8 {
        for bit in [1, 2, 4] {
            let b = a | bit;
            if b != a && (z[a] - near) * (z[b] - near) < 0.0 {
                let t = (near - z[a]) / (z[b] - z[a]);
                kept.push(corners[a].lerp(corners[b], t));
            }
        }
    }
    if kept.is_empty() {
        return Ok(ProjectedAabb { near_clipped, screen: None, in_frame: None, depth: None });
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    let (mut min_z, mut max_z) = (f32::INFINITY, f32::NEG_INFINITY);
    for p in kept {
        let proj = project_world_point(camera, cam_transform, p)?;
        min_x = min_x.min(proj.x);
        min_y = min_y.min(proj.y);
        max_x = max_x.max(proj.x);
        max_y = max_y.max(proj.y);
        min_z = min_z.min(proj.z);
        max_z = max_z.max(proj.z);
    }
    let rect = camera.logical_viewport_rect().ok_or("invalid camera viewport")?;
    let screen = [min_x, min_y, max_x, max_y];
    let frame = [
        min_x.max(rect.min.x),
        min_y.max(rect.min.y),
        max_x.min(rect.max.x),
        max_y.min(rect.max.y),
    ];
    let in_frame = (frame[0] <= frame[2] && frame[1] <= frame[3]).then_some(frame);
    Ok(ProjectedAabb {
        near_clipped,
        screen: Some(screen),
        in_frame,
        depth: Some([min_z.max(near), max_z]),
    })
}

/// Build a world ray from a window-space cursor position (physical px).
/// The camera renders into a viewport sub-rect, so the position is translated to
/// viewport-local coordinates first; returns None when the cursor is outside the
/// viewport (e.g. over the timeline or an HTML panel).
pub fn camera_ray_from_window_px(
    camera: &Camera,
    cam_transform: &GlobalTransform,
    screen: Vec2,
) -> Option<Ray3d> {
    // Reject clicks outside the camera's viewport sub-rect (e.g. over the timeline
    // or an HTML panel). `screen` and the viewport are both window/canvas-relative
    // physical px.
    if let Some(vp) = &camera.viewport {
        let origin = vp.physical_position.as_vec2();
        let size = vp.physical_size.as_vec2();
        let p = screen - origin;
        if p.x < 0.0 || p.y < 0.0 || p.x > size.x || p.y > size.y {
            return None;
        }
    }
    // NOTE: `viewport_to_world` expects the position in WINDOW space, not
    // viewport-local space — it subtracts the viewport offset itself via
    // `logical_viewport_rect().min`. So pass the full-window `screen`, not
    // `screen - viewport.origin`; pre-subtracting double-counts the offset and
    // throws the ray off by the viewport's top-left (the left panel width). The
    // window scale factor is forced to 1.0, so physical `screen` == logical.
    camera_ray(camera, cam_transform, screen)
}

/// Conservative AABB broadphase check for `ray` against `[min, max]`, padded
/// slightly so flat quads and boundary triangles are never culled by f32 rounding.
pub fn ray_hits_aabb_padded(ray: Ray3d, min: Vec3, max: Vec3) -> bool {
    let eps = Vec3::splat(1e-4 * (max - min).length().max(1.0));
    let aabb = Aabb3d { min: (min - eps).into(), max: (max + eps).into() };
    RayCast3d::from_ray(ray, f32::MAX).aabb_intersection_at(&aabb).is_some()
}

/// Two-sided forward Möller–Trumbore ray-triangle intersection distance.
pub fn triangle_distance(origin: Vec3, direction: Vec3, [first, second, third]: [Vec3; 3]) -> Option<f32> {
    let edge = second - first;
    let other = third - first;
    let cross = direction.cross(other);
    let determinant = edge.dot(cross);
    if determinant.abs() <= f32::EPSILON * edge.length() * other.length() {
        return None;
    }
    let offset = origin - first;
    let along = offset.dot(cross) / determinant;
    let normal = offset.cross(edge);
    let across = direction.dot(normal) / determinant;
    let distance = other.dot(normal) / determinant;
    (along >= 0.0 && across >= 0.0 && along + across <= 1.0 && distance >= 0.0 && distance.is_finite())
        .then_some(distance)
}

/// Nearest triangle hit along `ray` over local-space triangles transformed by `pose`.
pub fn nearest_triangle_hit(
    ray: Ray3d,
    pose: bevy::math::Affine3A,
    triangles: impl Iterator<Item = [Vec3; 3]>,
) -> Option<MeshRayHit> {
    let (origin, direction) = (ray.origin, *ray.direction);
    triangles
        .enumerate()
        .filter_map(|(triangle, vertices)| {
            triangle_distance(origin, direction, vertices.map(|vertex| pose.transform_point3(vertex)))
                .map(|distance| MeshRayHit {
                    distance,
                    point: origin + direction * distance,
                    triangle,
                })
        })
        .min_by(|left, right| left.distance.total_cmp(&right.distance))
}

/// Ray-triangle intersection against a Bevy [`Mesh`] transformed by `pose`.
pub fn ray_bevy_mesh_hit(
    ray: Ray3d,
    pose: bevy::math::Affine3A,
    mesh: &Mesh,
) -> Result<Option<MeshRayHit>, String> {
    let triangles = mesh.triangles().map_err(|error| format!("{error:?}"))?;
    Ok(nearest_triangle_hit(ray, pose, triangles.map(|triangle| triangle.vertices)))
}

/// Exact world-space AABB of an oriented box `(local_center ± half)` under `pose`.
pub(crate) fn box_world_aabb(pose: bevy::math::Affine3A, half: Vec3, local_center: Vec3) -> Option<(Vec3, Vec3)> {
    if !pose.is_finite() || !half.is_finite() || !local_center.is_finite() {
        return None;
    }
    let center = pose.transform_point3(local_center);
    let extent = pose.matrix3.x_axis.abs() * half.x
        + pose.matrix3.y_axis.abs() * half.y
        + pose.matrix3.z_axis.abs() * half.z;
    let min = center - Vec3::from(extent);
    let max = center + Vec3::from(extent);
    (min.is_finite() && max.is_finite()).then_some((min, max))
}

fn points_world_aabb(pose: bevy::math::Affine3A, points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    if !pose.is_finite() {
        return None;
    }
    let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let mut any = false;
    for point in points {
        let world = pose.transform_point3(point);
        if !world.is_finite() {
            return None;
        }
        min = min.min(world);
        max = max.max(world);
        any = true;
    }
    (any && min.is_finite() && max.is_finite()).then_some((min, max))
}

/// Resolve once per query, before casting any visibility samples. Materialized
/// meshes already have CPU triangles, including after render extraction.
pub(crate) enum MeshGeometry<'a> {
    Indexed(crate::document_bridge::IndexedGeometry),
    Image(Vec3),
    Mesh(&'a Mesh),
}

impl<'a> MeshGeometry<'a> {
    pub(crate) fn resolve(
        store: &iron_document::Store,
        id: NodeId,
        asset: &str,
        assets: &MeshAssets,
        meshes: &'a Assets<Mesh>,
        image_assets: Option<&crate::document_bridge::ImageAssets>,
    ) -> Result<Self, String> {
        use crate::document_bridge::{ImagePlaneSpec, MeshAsset, validate_indexed_geometry};
        match MeshAsset::from_name(asset) {
            MeshAsset::Indexed => validate_indexed_geometry(store, id).map(Self::Indexed)
                .map_err(|e| format!("invalid indexed geometry: {id}: {e}")),
            MeshAsset::Image => {
                let plane = ImagePlaneSpec::validate(store, id)
                    .map_err(|e| format!("invalid image plane: {e}"))?;
                if image_assets.is_none_or(|loaded| loaded.size_of(plane.hash()).is_none()) {
                    return Err(format!("image asset not loaded: {id}: {}", plane.hash()));
                }
                Ok(Self::Image(plane.half_size()))
            }
            _ => meshes.get(&assets.mesh(asset).unwrap_or_else(|| assets.torus.clone()))
                .map(Self::Mesh).ok_or_else(|| format!("mesh unavailable: {id}")),
        }
    }

    /// Exact world-space AABB derived from the same evaluated geometry as ray hits.
    pub(crate) fn world_aabb(&self, pose: bevy::math::Affine3A) -> Option<(Vec3, Vec3)> {
        match self {
            Self::Indexed(g) => points_world_aabb(pose, g.triangles().flatten()),
            Self::Image(half) => points_world_aabb(
                pose,
                crate::document_bridge::ImagePlaneSpec::corners(*half).into_iter().map(Vec3::from_array),
            ),
            Self::Mesh(mesh) => {
                let triangles = mesh.triangles().ok()?;
                points_world_aabb(pose, triangles.flat_map(|t| t.vertices))
            }
        }
    }

    pub(crate) fn hit(&self, ray: Ray3d, pose: bevy::math::Affine3A) -> Result<Option<MeshRayHit>, String> {
        match self {
            Self::Indexed(g) => Ok(nearest_triangle_hit(ray, pose, g.triangles())),
            Self::Image(half) => Ok(nearest_triangle_hit(ray, pose, crate::document_bridge::ImagePlaneSpec::triangles(*half).into_iter())),
            Self::Mesh(mesh) => ray_bevy_mesh_hit(ray, pose, mesh),
        }
    }
}

/// Which composition panel the pointer is over (ECM §7.1: picking maps the
/// pointer to a panel first). Both pickers hit only what that panel shows.
pub fn pointer_panel_system(pointer: Res<crate::PointerState>, views: Res<PanelViews>, mut hits: ResMut<crate::PointerHits>) {
    let now = views.at(pointer.screen).map(|v| v.panel.as_str());
    if hits.panel.as_deref() != now {
        hits.panel = now.map(str::to_owned);
    }
}

/// Hit-test the document's 2D nodes in the 2D panel under the pointer. The
/// cursor is mapped into document space, then through any embeds into the
/// embedded composition's space (inside its region only), then into each
/// node's local space through the inverse of its global transform, so
/// rotated, scaled and embedded shapes all pick. Depth is painter order of
/// the walk: later means on top. A 3D embed is opaque: 2D content under it
/// does not pick where it shows, and the 3D picker takes over there.
pub fn pick_document_2d_system(
    pointer: Res<crate::PointerState>,
    views: Res<PanelViews>,
    embeds: Res<EmbedViews>,
    store: Res<DocumentStore>,
    drawables: Res<crate::document_bridge::Drawables>,
    mut hits: ResMut<crate::PointerHits>,
    revision: Res<crate::document_bridge::GeometryRevision>,
    mut cache: Local<Pick2dCache>,
    spatial: Res<crate::document_bridge::SpatialScene>,
) {
    let key = (pointer.screen, views.get(hits.panel.as_deref().unwrap_or("")).cloned(), store.0.authored().version(), revision.0, spatial.generation, spatial.enabled);
    if cache.key.as_ref() == Some(&key) && !embeds.is_changed() {
        // The 3D picker may have replaced overlay with hits on a plane last
        // frame. Restore the 2D base independently, before that pass runs again.
        hits.overlay.clone_from(&cache.overlay);
        hits.embed.clone_from(&cache.embed);
        hits.embed_chain.clone_from(&cache.chain);
        return;
    }
    cache.key = Some(key);
    hits.overlay.clear();
    hits.embed = None;
    hits.embed_chain.clear();
    cache.overlay.clear();
    cache.embed = None;
    cache.chain.clear();
    // A render inspector watches; it is not picked in (render-inspector.md §4).
    let Some(view) = hits.panel.as_deref().and_then(|p| views.get(p)).filter(|v| v.dims == Dims::Two && v.observes.is_none()) else { return };
    let Some(p) = view.to_doc(pointer.screen) else { return };
    let _timing = crate::perf::span(crate::perf::Phase::Pick);
    let doc = store.0.tree();
    let roots = nest::panel_roots(doc, view);
    let screen = kurbo::Point::new(pointer.screen.x as f64, pointer.screen.y as f64);
    let mut walk = Pick { store: &store.0, doc, drawables: &drawables, embeds: &embeds, spatial: &spatial, screen, z: 0, examined: 0, out: Vec::new(), embed: None };
    walk.walk(&roots, &[], kurbo::Point::new(p.x as f64, p.y as f64), kurbo::Affine::IDENTITY, &view.panel, 0);
    let mut out = walk.out;
    // Whatever a 3D embed covers is not hit; whatever is drawn over it is.
    if let Some((_, z, _)) = &walk.embed {
        out.retain(|h| h.z > *z);
    }
    // What its context makes inert is transparent to the pointer: a press
    // or a hover reaches what is under it (a label over a timeline segment,
    // a grid line, a backdrop; contexts.md, timeline.md §7).
    let resolver = store.0.resolver();
    out.retain(|h| h.chain.is_empty() || !resolver.values(&h.chain, h.chain.len() - 1).is(iron_document::contexts::Field::SELECT, "inert"));
    sort_hits(&mut out);
    prefer_draggable(&store.0, &mut out);
    if let Some((k, _, chain)) = walk.embed {
        hits.embed = Some(k);
        hits.embed_chain = chain;
    }
    hits.overlay = out;
    cache.overlay.clone_from(&hits.overlay);
    cache.embed.clone_from(&hits.embed);
    cache.chain.clone_from(&hits.embed_chain);
}

/// A drawn item no drag moves (a repeat's copy whose place its list
/// decides: a code model's label, a tick) shadows nothing (bitter-lesson
/// `BL-14`): a slider, a button or a draggable item under it takes the press.
/// It is selected, and deleted, only where nothing else is under it.
fn prefer_draggable(store: &iron_document::Store, hits: &mut Vec<crate::Hit2D>) {
    use iron_document::facet::{FacetKind, LeafPath};
    let fixed = |h: &crate::Hit2D| {
        h.chain.last().is_some_and(|&n| n.repeat_item().is_some() && ["x", "y"].iter().all(|f| LeafPath::new(FacetKind::Transform2d, f).is_ok_and(|p| store.handle(n, p).is_locked())))
    };
    if !hits.first().is_some_and(|h| !h.background && fixed(h)) {
        return;
    }
    if let Some(i) = hits.iter().position(|h| !h.background && !fixed(h)) {
        let h = hits.remove(i);
        hits.insert(0, h);
    }
}

/// Topmost first: shapes by painter depth, then embed backgrounds by depth.
fn sort_hits(hits: &mut [crate::Hit2D]) {
    hits.sort_by(|a, b| a.background.cmp(&b.background).then(b.z.partial_cmp(&a.z).unwrap_or(std::cmp::Ordering::Equal)));
}

pub(crate) struct Pick<'a> {
    pub store: &'a iron_document::Store,
    pub doc: Tree<'a>,
    pub drawables: &'a crate::document_bridge::Drawables,
    pub embeds: &'a EmbedViews,
    pub spatial: &'a crate::document_bridge::SpatialScene,
    /// The pointer in window px, for 3D embeds (`EmbedView::texture_point`).
    pub screen: kurbo::Point,
    pub z: u32,
    pub examined: u32,
    pub out: Vec<crate::Hit2D>,
    /// The topmost 3D embed under the pointer, its painter depth and chain.
    pub embed: Option<(String, f32, Vec<NodeId>)>,
}

impl Pick<'_> {
    /// `p` is in the current composition's space; `space` maps the panel's
    /// document space into it; `prefix` is the chain down to (and including)
    /// the enclosing embed. Painter order: each node, then its children.
    pub fn walk(&mut self, roots: &[NodeId], prefix: &[NodeId], p: kurbo::Point, space: kurbo::Affine, key: &str, depth: u32) {
        let indexed = self.spatial.enabled;
        let candidates = if indexed {
            self.spatial.candidates(roots, Some(p), kurbo::Rect::ZERO)
        } else { roots.to_vec() };
        self.examined += candidates.len() as u32;
        crate::perf::set_pick_candidates(self.examined);
        for id in candidates {
            if !iron_document::appearance::inside_clips(self.store, id, [p.x, p.y]) { continue; }
            self.z += 1;
            let mut chain = prefix.to_vec();
            if indexed { chain.extend_from_slice(self.spatial.chain(id)); }
            else { chain.push(id); }
            // A reference: into its definition's template, through it.
            if let Some(template) = nest::reference(self.doc, id) {
                if depth >= nest::MAX_DEPTH {
                    continue;
                }
                let placement = nest::world_2d(self.store, self.spatial, id);
                if placement.determinant().abs() < 1e-12 {
                    continue;
                }
                let inv = placement.inverse();
                let kids: Vec<NodeId> = self.doc.children(template).to_vec();
                self.walk(&kids, &chain, inv * p, inv * space, key, depth + 1);
                continue;
            }
            if nest::is_embed(self.doc, id) {
                if depth >= nest::MAX_DEPTH {
                    continue;
                }
                let key = format!("{key}/{id}");
                if let Some(e) = nest::embed_2d(self.store, self.spatial, id) {
                    let inv = e.placement.inverse();
                    let q = inv * p;
                    if e.region.contains(q) {
                        // The embed's own area is a hit below its content:
                        // what a press on its background selects.
                        self.out.push(crate::Hit2D { chain: chain.clone(), background: true, z: self.z as f32, space, through: None });
                        let kids: Vec<NodeId> = self.doc.children(e.source).to_vec();
                        self.walk(&kids, &chain, q, inv * space, &key, depth + 1);
                    }
                } else if self.embeds.0.iter().any(|v| v.key == key && v.texture_point(self.screen).is_some()) {
                    self.embed = Some((key, self.z as f32, chain));
                }
                continue;
            }
            // Control origins are hit by select's CSS-pixel overlay, not by
            // a document-size marker that grows with zoom/object scale.
            let control = self.doc.live(id).is_some_and(|n| n.ty.name() == "empty")
                && self.doc.facet(id, iron_document::FacetKind::Anchor).is_none();
            if !control && let Some(d) = self.drawables.0.get(&id) {
                let local = nest::world_2d(self.store, self.spatial, id).inverse() * p;
                if d.shape.contains_local(Vec2::new(local.x as f32, local.y as f32)) {
                    self.out.push(crate::Hit2D { chain: chain.clone(), background: false, z: self.z as f32, space, through: None });
                }
            }
            if !indexed {
                let kids: Vec<NodeId> = self.doc.children(id).to_vec();
                self.walk(&kids, &chain, p, space, key, depth);
            }
        }
    }
}

// 3D picking: AABB broadphase + shared triangle ray-hit along a ray from the
// camera that shows the pointer's spot — a 3D panel's own camera, or, in a 2D
// panel, the camera of the 3D embed under the pointer (ECM §7.4) — against
// that view's composition (and, in a panel, loose 3D nodes).
#[allow(clippy::too_many_arguments)]
pub fn pick_world_3d_system(
    pointer: Res<crate::PointerState>,
    views: Res<PanelViews>,
    embeds: Res<EmbedViews>,
    cameras: Query<(Entity, &Camera, &GlobalTransform, Option<&PanelCamera>, Option<&EmbedCam>, Option<&ScreenRect>, Option<&PointerToCamera>)>,
    query: Query<(Entity, &CurrentVolume, Option<&GlobalTransform>, Option<&Mesh3d>, &InComposition, &Provenance)>,
    planes: Query<(Entity, &GlobalTransform, &EmbedPlane, &InComposition, &Provenance)>,
    store: Res<DocumentStore>,
    drawables: Res<crate::document_bridge::Drawables>,
    mut hits: ResMut<crate::PointerHits>,
    spatial: Res<crate::document_bridge::SpatialScene>,
    assets: Option<Res<MeshAssets>>,
    meshes: Option<Res<Assets<Mesh>>>,
    image_assets: Option<Res<crate::document_bridge::ImageAssets>>,
) {
    hits.world3d.clear();
    let Some(view) = hits.panel.as_deref().and_then(|p| views.get(p)) else { return };
    let doc = store.0.tree();
    // The chain down to the 3D view's content: nothing in a 3D panel, the
    // embed's own chain when looking into a 3D embed.
    let prefix: Vec<NodeId> = if view.dims == Dims::Two { hits.embed_chain.clone() } else { Vec::new() };
    let (camera_entity, composition, loose) = match view.dims {
        Dims::Three => {
            let Some((e, ..)) = cameras.iter().find(|(_, _, _, pc, ..)| pc.is_some_and(|pc| pc.panel == view.panel)) else { return };
            (e, view.composition, true)
        }
        Dims::Two => {
            // The 3D embed the 2D picker found on top under the pointer.
            let Some(ev) = hits.embed.as_deref().and_then(|k| embeds.0.iter().find(|v| v.key == k)) else { return };
            let Some((e, ..)) = cameras.iter().find(|(_, _, _, _, ec, ..)| ec.is_some_and(|ec| ec.key == ev.key)) else { return };
            (e, Some(ev.source), false)
        }
    };
    let Ok((_, camera, cam_transform, _, _, screen, to_camera)) = cameras.get(camera_entity) else { return };
    // Window px → the camera's own texture px.
    let Some(ray) = camera_ray_from_window_px(camera, cam_transform, to_camera_px(pointer.screen, screen, to_camera)) else {
        return;
    };
    let shown = |within: &InComposition| match within.0 {
        Some(c) => Some(c) == composition,
        None => loose,
    };
    let ray_cast = RayCast3d::from_ray(ray, 10_000.0);
    for (entity, vol, gt, mesh3d, within, prov) in query.iter() {
        if !shown(within) {
            continue;
        }
        let dist = if doc.live(prov.0).is_some_and(|n| n.ty.name() == "mesh")
            && let Some(meshes) = meshes.as_deref()
        {
            // Explicit broadphase padding avoids culling flat quads at f32 boundaries;
            // exact triangle intersection below decides the hit.
            if !ray_hits_aabb_padded(ray, Vec3::from(vol.0.min), Vec3::from(vol.0.max)) {
                continue;
            }
            let pose = gt.map(|g| g.affine()).unwrap_or_else(|| {
                let cols = store.0.world_affine3(prov.0).to_cols().map(|v| v as f32);
                bevy::math::Affine3A::from_cols_array(&cols)
            });
            let refined = if let Some(mesh) = mesh3d.and_then(|m| meshes.get(&m.0)) {
                MeshGeometry::Mesh(mesh).hit(ray, pose)
            } else if let Some(assets) = assets.as_deref() {
                let asset = store.0.resolved(prov.0, "mesh.asset".parse().unwrap());
                MeshGeometry::resolve(
                    &store.0,
                    prov.0,
                    asset.as_ref().and_then(|v| v.as_str()).unwrap_or("torus"),
                    assets,
                    meshes,
                    image_assets.as_deref(),
                )
                .and_then(|geometry| geometry.hit(ray, pose))
            } else {
                match ray_cast.aabb_intersection_at(&vol.0) {
                    Some(aabb_dist) => Ok(Some(MeshRayHit { distance: aabb_dist, point: ray.origin + *ray.direction * aabb_dist, triangle: 0 })),
                    None => Ok(None),
                }
            };
            match refined {
                Ok(Some(hit)) if hit.distance <= 10_000.0 => hit.distance,
                _ => continue,
            }
        } else {
            let Some(aabb_dist) = ray_cast.aabb_intersection_at(&vol.0) else {
                continue;
            };
            aabb_dist
        };
        let mut chain = prefix.clone();
        chain.extend(nest::lineage(doc, prov.0));
        hits.world3d.push(crate::Hit3D { entity, chain, distance: dist, camera: camera_entity });
    }
    hits.world3d.sort_by(|a, b| {
        a.distance
            .partial_cmp(&b.distance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // 2D compositions on planes (ECM §7.4): the nearest plane in front of
    // every mesh hit hands the pointer, as document px, to the 2D picker.
    let nearest_mesh = hits.world3d.first().map(|h| h.distance).unwrap_or(f32::INFINITY);
    let mut best: Option<(f32, Entity, kurbo::Point, iron_document::NodeId, NodeId)> = None;
    for (entity, gt, plane, within, prov) in &planes {
        if !shown(within) {
            continue;
        }
        let Some((dist, p)) = ray_plane_doc(ray, gt, plane) else { continue };
        if dist < nearest_mesh && plane.region.contains(p) && best.as_ref().is_none_or(|b| dist < b.0) {
            best = Some((dist, entity, p, plane.source, prov.0));
        }
    }
    if let Some((_, plane_entity, p, source, plane_node)) = best {
        let kids: Vec<iron_document::NodeId> = doc.children(source).to_vec();
        let mut walk = Pick { store: &store.0, doc, drawables: &drawables, embeds: &embeds, spatial: &spatial, screen: kurbo::Point::ZERO, z: 0, examined: 0, out: Vec::new(), embed: None };
        let mut chain = prefix.clone();
        chain.extend(nest::lineage(doc, plane_node));
        walk.walk(&kids, &chain, p, kurbo::Affine::IDENTITY, "plane", 0);
        let mut out = walk.out;
        sort_hits(&mut out);
        for h in &mut out {
            h.through = Some((camera_entity, plane_entity));
        }
        // Whatever is on the plane is in front of what is behind it.
        hits.world3d.clear();
        hits.overlay = out;
    }
}

/// Where a ray meets a plane: the distance along the ray and the point as
/// document px in the plane's composition (not limited to its region).
pub fn ray_plane_doc(ray: Ray3d, plane_transform: &GlobalTransform, plane: &EmbedPlane) -> Option<(f32, kurbo::Point)> {
    let (distance, [x, y]) = ray_plane_local(ray, plane_transform.affine())?;
    Some((distance, kurbo::Point::new(plane.region.x0 + x * PX_PER_UNIT, plane.region.y0 - y * PX_PER_UNIT)))
}

/// Intersect a 3D world ray with the image plane's local XY plane (`z = 0`),
/// returning local `(x, y)` even when `scale.z == 0`.
pub(crate) fn ray_plane_local(ray: Ray3d, world_from_local: bevy::math::Affine3A) -> Option<(f32, [f64; 2])> {
    let origin = Vec3::from(world_from_local.translation);
    let ax = Vec3::from(world_from_local.matrix3.x_axis);
    let ay = Vec3::from(world_from_local.matrix3.y_axis);
    let normal = ax.cross(ay).normalize_or_zero();
    if normal.length_squared() < 1e-10 {
        return None;
    }
    let hit = super::manipulate::intersect_ray_plane(ray, origin, normal)?;
    let d = hit - origin;
    let a = ax.dot(ax) as f64;
    let b = ax.dot(ay) as f64;
    let c = ay.dot(ay) as f64;
    let det = a * c - b * b;
    if det.abs() < 1e-12 {
        return None;
    }
    let rx = d.dot(ax) as f64;
    let ry = d.dot(ay) as f64;
    let lx = (c * rx - b * ry) / det;
    let ly = (a * ry - b * rx) / det;
    (lx.is_finite() && ly.is_finite()).then_some((hit.distance(ray.origin), [lx, ly]))
}

/// One panel is under the pointer, so at most one of the two pickers hit.
pub fn resolve_primary_hit_system(mut hits: ResMut<crate::PointerHits>) {
    hits.primary = hits
        .overlay
        .first()
        .and_then(|h| h.chain.last().copied())
        .or_else(|| hits.world3d.first().and_then(|h| h.chain.last().copied()));
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    #[test]
    fn projected_bounds_clip_before_dividing_and_rays_round_trip() {
        let camera = PerspectiveView::new(GlobalTransform::IDENTITY, std::f32::consts::FRAC_PI_2, Vec2::new(800., 600.), 0.1).unwrap();
        let point = Vec3::new(1., -1., -3.);
        let pixel = camera.project(point).unwrap();
        assert!(pixel.abs_diff_eq(Vec3::new(500., 400., 3.), 0.001));
        assert!(camera.unproject(pixel.truncate(), pixel.z).unwrap().abs_diff_eq(point, 0.001));
        let clipped = camera.project_aabb(-Vec3::ONE, Vec3::ONE).unwrap();
        assert!(clipped.near_clipped);
        assert_eq!(clipped.in_frame, Some([0., 0., 800., 600.]));
        assert!(Vec2::from_array(clipped.depth.unwrap()).abs_diff_eq(Vec2::new(0.1, 1.), 1e-6));
        assert!(camera.project_aabb(Vec3::ONE, Vec3::splat(2.)).unwrap().screen.is_none());
        assert!(camera.project_aabb(Vec3::new(10., 0., -2.), Vec3::new(11., 1., -1.)).unwrap().in_frame.is_none());
    }

    #[test]
    fn nearest_triangle_wins_regardless_of_winding_or_submission_order() {
        let ray = Ray3d::new(Vec3::ZERO, Dir3::NEG_Z);
        let face = |z| [Vec3::new(-1., -1., z), Vec3::new(1., -1., z), Vec3::new(0., 1., z)];
        let mut front = face(-1.);
        front.reverse();
        let hit = nearest_triangle_hit(ray, bevy::math::Affine3A::IDENTITY, [face(-3.), front, face(1.)].into_iter()).unwrap();
        assert_eq!(hit.triangle, 1);
        assert_eq!(hit.distance, 1.);
    }

    #[test]
    fn near_plane_clipping_keeps_visible_segments_and_polygons() {
        let cam = GlobalTransform::IDENTITY;
        let near = 0.5;
        let (a, b) = clip_segment_to_near(&cam, Vec3::new(-1., 0., -2.), Vec3::new(1., 0., 1.), near).unwrap();
        assert!(a.abs_diff_eq(Vec3::new(-1., 0., -2.), 1e-5));
        assert!((camera_axial_depth(&cam, b) - near).abs() < 1e-5);
        assert!(clip_segment_to_near(&cam, Vec3::new(0., 0., 0.1), Vec3::new(1., 0., 2.), near).is_none());

        // Quad straddling near plane: 2 corners in front, 2 behind -> 4 clipped vertices all at depth >= near.
        let quad = [
            Vec3::new(-1., 1., -2.),
            Vec3::new(1., 1., -2.),
            Vec3::new(1., -1., 1.),
            Vec3::new(-1., -1., 1.),
        ];
        let clipped = clip_polygon_to_near(&cam, &quad, near);
        assert_eq!(clipped.len(), 4);
        assert!(clipped.iter().all(|&p| camera_axial_depth(&cam, p) >= near - 1e-5));
    }

    #[test]
    fn mesh_geometry_world_aabb_is_exact_under_rotation_and_flips() {
        let half = Vec3::new(1.0, 0.5, 0.0);
        let rect_mesh = Rectangle { half_size: half.truncate() }.mesh().build();
        let pose = bevy::math::Affine3A::from_scale_rotation_translation(
            Vec3::new(-2.0, 1.0, 1.0),
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
            Vec3::new(3.0, -1.0, 2.0),
        );
        let (min_img, max_img) = MeshGeometry::Image(half).world_aabb(pose).unwrap();
        let (min_mesh, max_mesh) = MeshGeometry::Mesh(&rect_mesh).world_aabb(pose).unwrap();
        assert!(min_img.abs_diff_eq(min_mesh, 1e-5));
        assert!(max_img.abs_diff_eq(max_mesh, 1e-5));

        // Exact torus vertices reach ±1.0 on X and Z (wider than the old 1.75 box estimate).
        let torus = Torus::default().mesh().major_resolution(8).minor_resolution(6).build();
        let (tmin, tmax) = MeshGeometry::Mesh(&torus).world_aabb(bevy::math::Affine3A::IDENTITY).unwrap();
        assert!((tmax.x - 1.0).abs() < 1e-5 && (tmin.x + 1.0).abs() < 1e-5);
        assert!((tmax.z - 1.0).abs() < 1e-5 && (tmin.z + 1.0).abs() < 1e-5);
        assert!(tmax.y > 0.21 && tmax.y < 0.22);
    }
}
