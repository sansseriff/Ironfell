//! Engine-side crop handles and gesture for a selected 3D image plane.
//!
//! Reads the image plane's content-addressed leaves (`mesh.image`,
//! `mesh.image_width`, `mesh.image_height`, `mesh.crop_left`, `mesh.crop_top`,
//! `mesh.crop_right`, `mesh.crop_bottom`), projects its crop frame and eight
//! perimeter handles into window physical px on the overlay layer, and drives
//! continuous, reversible edits through the store's gesture (`preview_target` +
//! `Commit`/`Cancel`).

use bevy::ecs::system::SystemParam;
use bevy::math::Affine3A;
use bevy::prelude::*;
use iron_document::{LeafPath, NodeId, Store, Value};
use kurbo::{Affine, BezPath, Line, Point, Rect, RoundedRect, Shape as _, Stroke};

use crate::bevy_app::manipulate::DragCameras;
use crate::bevy_app::picking::{
    camera_axial_depth, camera_near, camera_ray, clip_polygon_to_near, clip_segment_to_near,
    project_world_point, ray_plane_local,
};
use crate::bevy_app::scene3d::{EmbedCam, PointerToCamera, ScreenRect, to_camera_px};
use crate::document_bridge::{DocumentPanelLayer, EmbedViews, ImageAssets, ImagePlaneSpec, PanelViews};
use crate::vector::{DisplayList, DisplayListBuilder, DisplayListRebuild, Overlay, VectorLayer, VectorView, order};

use super::{BLUE, SelectOverlay};

/// Minimum normalized crop span along either axis (1% of the image).
const MIN_CROP: f64 = 0.01;
/// Snap crop values within this epsilon of `0.0` or `1.0` to exact bounds.
const EDGE_SNAP_EPS: f64 = 1e-4;
/// Corner handle square size in CSS px.
const CORNER_SIZE_CSS: f64 = 8.0;
/// Edge pill length and thickness in CSS px.
const EDGE_LEN_CSS: f64 = 16.0;
const EDGE_THICK_CSS: f64 = 4.5;

/// The eight perimeter crop handles on an image plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CropHandle {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
    Left,
    Right,
    Top,
    Bottom,
}

impl CropHandle {
    fn editable(self, free: [bool; 4]) -> bool {
        match self {
            CropHandle::Left => free[0],
            CropHandle::Top => free[1],
            CropHandle::Right => free[2],
            CropHandle::Bottom => free[3],
            CropHandle::TopLeft => free[0] || free[1],
            CropHandle::TopRight => free[2] || free[1],
            CropHandle::BottomRight => free[2] || free[3],
            CropHandle::BottomLeft => free[0] || free[3],
        }
    }

    const CORNERS: [CropHandle; 4] = [
        CropHandle::TopLeft,
        CropHandle::TopRight,
        CropHandle::BottomRight,
        CropHandle::BottomLeft,
    ];
    const EDGES: [CropHandle; 4] = [
        CropHandle::Left,
        CropHandle::Right,
        CropHandle::Top,
        CropHandle::Bottom,
    ];
    const ALL: [CropHandle; 8] = [
        CropHandle::TopLeft,
        CropHandle::TopRight,
        CropHandle::BottomRight,
        CropHandle::BottomLeft,
        CropHandle::Left,
        CropHandle::Right,
        CropHandle::Top,
        CropHandle::Bottom,
    ];

    fn index(self) -> usize {
        match self {
            CropHandle::TopLeft => 0,
            CropHandle::TopRight => 1,
            CropHandle::BottomRight => 2,
            CropHandle::BottomLeft => 3,
            CropHandle::Left => 4,
            CropHandle::Right => 5,
            CropHandle::Top => 6,
            CropHandle::Bottom => 7,
        }
    }

    fn edge_index(self) -> Option<usize> {
        match self {
            CropHandle::Left => Some(0),
            CropHandle::Right => Some(1),
            CropHandle::Top => Some(2),
            CropHandle::Bottom => Some(3),
            _ => None,
        }
    }

    /// `(x_side, y_side)` in `{-1, 0, +1}` where `-1` is left/top, `+1` is right/bottom.
    fn sides(self) -> (i8, i8) {
        match self {
            CropHandle::TopLeft => (-1, -1),
            CropHandle::TopRight => (1, -1),
            CropHandle::BottomRight => (1, 1),
            CropHandle::BottomLeft => (-1, 1),
            CropHandle::Left => (-1, 0),
            CropHandle::Right => (1, 0),
            CropHandle::Top => (0, -1),
            CropHandle::Bottom => (0, 1),
        }
    }

    /// Normalised unit-box coordinates `(u, v)` in `{0.0, 0.5, 1.0}`, matching
    /// ordinary resize grips (`super::Grip::Resize(u, v)`).
    fn unit_coords(self) -> (f64, f64) {
        let (sx, sy) = self.sides();
        ((sx + 1) as f64 * 0.5, (sy + 1) as f64 * 0.5)
    }

    fn is_corner(self) -> bool {
        let (x, y) = self.sides();
        x != 0 && y != 0
    }
}

/// Parsed `LeafPath`s for the image plane's leaves. Returns `None` if the
/// document schema does not declare those leaves yet.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ImageLeaves {
    pub asset: LeafPath,
    pub crop: [LeafPath; 4], // [left, top, right, bottom]
}

impl ImageLeaves {
    pub(crate) fn lookup() -> Option<Self> {
        Some(Self {
            asset: "mesh.asset".parse().ok()?,
            crop: iron_document::crop::CROP,
        })
    }
}

/// Resolved image plane data read from the document store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlaneData {
    /// Full uncropped plane size in local units (longer side = 2.0).
    pub full_size: [f64; 2],
    /// Normalized crop bounds `[left, top, right, bottom]`, each in `0..=1`.
    pub crop: [f64; 4],
    /// Which of `[left, top, right, bottom]` are editable (not locked).
    pub free: [bool; 4],
    /// Node local-to-world 3D affine transform.
    pub world_from_local: Affine3A,
}

impl PlaneData {
    pub(crate) fn half_size(&self) -> Vec3 {
        ImagePlaneSpec::cropped_half(self.full_size, self.crop)
    }

    pub(crate) fn kept_corners_local(&self) -> [Vec3; 4] {
        ImagePlaneSpec::corners(self.half_size()).map(Vec3::from_array)
    }

    /// Local 3D position of `handle` on the kept crop rectangle (using the same
    /// unit-box coordinates as ordinary resize).
    pub(crate) fn handle_local(&self, h: CropHandle) -> Vec3 {
        let half = self.half_size();
        let (u, v) = h.unit_coords();
        Vec3::new(((u - 0.5) * 2.0) as f32 * half.x, ((0.5 - v) * 2.0) as f32 * half.y, 0.0)
    }

    /// Four local-space corners of the full uncropped image frame relative to
    /// the centred kept mesh, clockwise from top-left.
    pub(crate) fn uncropped_corners_local(&self) -> [Vec3; 4] {
        let [l, t, r, b] = self.crop;
        let [fw, fh] = self.full_size;
        let x0 = (-0.5 * (l + r) * fw) as f32;
        let x1 = ((1.0 - 0.5 * (l + r)) * fw) as f32;
        let y0 = (0.5 * (t + b) * fh) as f32;
        let y1 = ((0.5 * (t + b) - 1.0) * fh) as f32;
        [
            Vec3::new(x0, y0, 0.0),
            Vec3::new(x1, y0, 0.0),
            Vec3::new(x1, y1, 0.0),
            Vec3::new(x0, y1, 0.0),
        ]
    }

    pub(crate) fn is_cropped(&self) -> bool {
        let [l, t, r, b] = self.crop;
        l > EDGE_SNAP_EPS || t > EDGE_SNAP_EPS || r < 1.0 - EDGE_SNAP_EPS || b < 1.0 - EDGE_SNAP_EPS
    }


}

/// Read an image plane's resolved dimensions, crop bounds, editability and
/// world transform from `store`.
pub(crate) fn read_plane(store: &Store, id: NodeId) -> Option<(ImageLeaves, PlaneData)> {
    let leaves = ImageLeaves::lookup()?;
    read_plane_with_leaves(store, id, leaves).map(|data| (leaves, data))
}

fn read_plane_with_leaves(store: &Store, id: NodeId, leaves: ImageLeaves) -> Option<PlaneData> {
    let asset = store.resolved(id, leaves.asset)?;
    if asset.as_str() != Some("image") {
        return None;
    }
    let plane = ImagePlaneSpec::of(store, id)?;
    let full_size = plane.full_size();
    let crop = plane.crop;
    let free = iron_document::crop::crop_free(store, id);
    if !free.iter().any(|&f| f) {
        return None;
    }
    let cols = store.world_affine3(id).to_cols().map(|v| v as f32);
    let world_from_local = Affine3A::from_cols_array(&cols);
    Some(PlaneData { full_size, crop, free, world_from_local })
}

fn image_loaded(store: &Store, id: NodeId, image_assets: Option<&ImageAssets>) -> bool {
    ImagePlaneSpec::of(store, id)
        .is_some_and(|plane| image_assets.is_some_and(|assets| assets.size_of(plane.hash()).is_some()))
}

fn rect_contains_inclusive(r: Rect, p: Point) -> bool {
    p.x >= r.x0 && p.x <= r.x1 && p.y >= r.y0 && p.y <= r.y1
}

/// Liang–Barsky clip of a 2D segment `[a, b]` to `clip`.
fn clip_segment_to_rect(a: Point, b: Point, clip: Rect) -> Option<(Point, Point)> {
    if clip.x1 < clip.x0 || clip.y1 < clip.y0 {
        return None;
    }
    let d = b - a;
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-d.x, a.x - clip.x0),
        (d.x, clip.x1 - a.x),
        (-d.y, a.y - clip.y0),
        (d.y, clip.y1 - a.y),
    ] {
        if p.abs() <= 1e-12 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 { return None; }
                if r > t0 { t0 = r; }
            } else {
                if r < t0 { return None; }
                if r < t1 { t1 = r; }
            }
        }
    }
    (t0 <= t1).then(|| (a + d * t0, a + d * t1))
}

/// Projected 2D screen geometry of an image plane in window physical px.
#[derive(Clone, Debug)]
pub(crate) struct ProjectedQuad {
    /// Near-clipped kept crop border polygon (window physical px).
    pub kept_poly: Vec<Point>,
    /// Near-clipped uncropped ghost polygon (window physical px).
    pub uncropped_poly: Vec<Point>,
    /// Projected handle positions in window physical px (`None` when clipped/off-screen).
    pub handles: [Option<Point>; 8],
    /// Local screen-space `(x_dir, y_dir)` axes at each handle for resize cursors and corner orientation.
    pub handle_axes: [Option<(kurbo::Vec2, kurbo::Vec2)>; 8],
    /// Edge pill geometry `(center, unit_dir, available_edge_len)` for `[Left, Right, Top, Bottom]`.
    pub edge_pills: [Option<(Point, kurbo::Vec2, f64)>; 4],
    /// Near-clipped rule-of-thirds guide lines in window physical px.
    pub thirds: Vec<(Point, Point)>,
}

impl ProjectedQuad {
    /// Build directly from four screen-space corners `[tl, tr, br, bl]` (for unit tests).
    #[cfg(test)]
    pub(crate) fn from_screen_corners(kept: [Point; 4], uncropped: Option<[Point; 4]>) -> Self {
        let [tl, tr, br, bl] = kept;
        let x_dir = ((tr - tl) + (br - bl)) * 0.5;
        let y_dir = ((bl - tl) + (br - tr)) * 0.5;
        let handles = [
            Some(tl),
            Some(tr),
            Some(br),
            Some(bl),
            Some(tl.midpoint(bl)),
            Some(tr.midpoint(br)),
            Some(tl.midpoint(tr)),
            Some(bl.midpoint(br)),
        ];
        let edge_pills = [(tl, bl), (tr, br), (tl, tr), (bl, br)].map(|(a, b)| {
            let span = b - a;
            let len = span.hypot();
            let dir = if len > 1e-6 { span / len } else { kurbo::Vec2::ZERO };
            Some((a.midpoint(b), dir, len))
        });
        let mut thirds = Vec::with_capacity(4);
        for frac in [1.0 / 3.0, 2.0 / 3.0] {
            thirds.push((tl.lerp(tr, frac), bl.lerp(br, frac)));
            thirds.push((tl.lerp(bl, frac), tr.lerp(br, frac)));
        }
        Self {
            kept_poly: kept.to_vec(),
            uncropped_poly: uncropped.map(|u| u.to_vec()).unwrap_or_default(),
            handles,
            handle_axes: [Some((x_dir, y_dir)); 8],
            edge_pills,
            thirds,
        }
    }

    /// Position of `handle` in window physical px, when visible.
    pub(crate) fn handle_pos(&self, h: CropHandle) -> Option<Point> {
        self.handles[h.index()]
    }

    /// Direction along which `handle` resizes on screen (degrees in `0..180`,
    /// formatted for `cssCursor`: `"resize:<deg>"`).
    pub(crate) fn cursor_for(&self, h: CropHandle) -> String {
        let (x_dir, y_dir) = self.handle_axes[h.index()]
            .unwrap_or((kurbo::Vec2::new(1.0, 0.0), kurbo::Vec2::new(0.0, 1.0)));
        let (u, v) = h.unit_coords();
        let frame = Affine::new([x_dir.x, x_dir.y, y_dir.x, y_dir.y, 0.0, 0.0]);
        super::cursor_for(frame, Some(super::Grip::Resize(u, v)))
    }

    pub(crate) fn hit(&self, screen: Point, free: [bool; 4], k: f64) -> Option<CropHandle> {
        super::resize_hit(CropHandle::CORNERS, CropHandle::EDGES, k, |h| {
            if !h.editable(free) {
                return None;
            }
            if h.is_corner() {
                self.handle_pos(h).map(|p| p.distance(screen))
            } else {
                self.edge_pill_distance(h, screen, k)
            }
        })
    }

    /// Distance from `screen` to the edge midpoint pill segment.
    fn edge_pill_distance(&self, h: CropHandle, screen: Point, k: f64) -> Option<f64> {
        let (mid, dir, len) = self.edge_pills[h.edge_index()?]?;
        if len < 1e-6 {
            return Some(mid.distance(screen));
        }
        let half_pill = (0.5 * EDGE_LEN_CSS * k).min(len * 0.225);
        let p0 = mid - dir * half_pill;
        let p1 = mid + dir * half_pill;
        Some(super::segment_distance(screen, p0, p1))
    }
}

fn project_quad(
    plane: &PlaneData,
    camera: &Camera,
    cam_tf: &GlobalTransform,
    rect: &ScreenRect,
    to_camera: Option<&PointerToCamera>,
    clip: Option<Rect>,
) -> Option<ProjectedQuad> {
    let to_cam = crate::bevy_app::scene3d::window_to_camera(Some(rect), to_camera);
    if to_cam.determinant().abs() < 1e-12 { return None; }
    let to_window = to_cam.inverse();
    let near = camera_near(camera);

    let project_world_clipped = |world: Vec3| -> Option<Point> {
        let pixel = project_world_point(camera, cam_tf, world).ok()?;
        let p = to_window * Point::new(pixel.x as f64, pixel.y as f64);
        p.is_finite().then_some(p)
    };
    let project_world = |world: Vec3| -> Option<Point> {
        if camera_axial_depth(cam_tf, world) < near {
            return None;
        }
        project_world_clipped(world)
    };
    let project_poly = |locals: [Vec3; 4]| -> Vec<Point> {
        let world = locals.map(|l| plane.world_from_local.transform_point3(l));
        clip_polygon_to_near(cam_tf, &world, near)
            .into_iter()
            .filter_map(&project_world_clipped)
            .collect()
    };
    let project_segment = |a_local: Vec3, b_local: Vec3| -> Option<(Point, Point)> {
        let wa = plane.world_from_local.transform_point3(a_local);
        let wb = plane.world_from_local.transform_point3(b_local);
        let (ca, cb) = clip_segment_to_near(cam_tf, wa, wb, near)?;
        Some((project_world_clipped(ca)?, project_world_clipped(cb)?))
    };

    let half = plane.half_size();
    let step_x = (0.01 * half.x).max(1e-4);
    let step_y = (0.01 * half.y).max(1e-4);
    let local_axes = |local: Vec3, origin_screen: Point| -> Option<(kurbo::Vec2, kurbo::Vec2)> {
        let axis = |delta: Vec3| -> Option<kurbo::Vec2> {
            if let Some(p) = project_world(plane.world_from_local.transform_point3(local + delta)) {
                return Some(p - origin_screen);
            }
            project_world(plane.world_from_local.transform_point3(local - delta))
                .map(|p| origin_screen - p)
        };
        Some((axis(Vec3::new(step_x, 0.0, 0.0))?, axis(Vec3::new(0.0, -step_y, 0.0))?))
    };

    let kept_local = plane.kept_corners_local();
    let kept_poly = project_poly(kept_local);
    let uncropped_poly = project_poly(plane.uncropped_corners_local());

    let mut handles = [None; 8];
    let mut handle_axes = [None; 8];
    for h in CropHandle::ALL {
        let local = plane.handle_local(h);
        if let Some(pos) = project_world(plane.world_from_local.transform_point3(local)) {
            handles[h.index()] = Some(pos);
            handle_axes[h.index()] = local_axes(local, pos);
        }
    }

    // Edge pills: place at the true 3D projected midpoint when inside `clip`, or
    // re-anchor onto the visible portion of the edge when the midpoint falls
    // outside the viewport or behind the near plane.
    let edge_corners: [(usize, usize); 4] = [(0, 3), (1, 2), (0, 1), (3, 2)];
    let mut edge_pills = [None; 4];
    for (i, h) in CropHandle::EDGES.into_iter().enumerate() {
        let (ia, ib) = edge_corners[i];
        let Some((sa, sb)) = project_segment(kept_local[ia], kept_local[ib]) else {
            handles[h.index()] = None;
            continue;
        };
        let mid_3d = handles[h.index()];
        let pill = match clip {
            Some(c) => {
                let visible = clip_segment_to_rect(sa, sb, c);
                match (mid_3d.filter(|&m| rect_contains_inclusive(c, m)), visible) {
                    (Some(mid), vis) => {
                        let span = sb - sa;
                        let full_len = span.hypot();
                        let len = vis.map_or(full_len, |(va, vb)| va.distance(vb));
                        let dir = if full_len > 1e-6 { span / full_len } else { kurbo::Vec2::ZERO };
                        Some((mid, dir, len, false))
                    }
                    (None, Some((va, vb))) => {
                        let mid = va.midpoint(vb);
                        let span = vb - va;
                        let len = span.hypot();
                        let dir = if len > 1e-6 { span / len } else { kurbo::Vec2::ZERO };
                        Some((mid, dir, len, true))
                    }
                    (None, None) => None,
                }
            }
            None => {
                let span = sb - sa;
                let len = span.hypot();
                let dir = if len > 1e-6 { span / len } else { kurbo::Vec2::ZERO };
                let mid = mid_3d.unwrap_or_else(|| sa.midpoint(sb));
                Some((mid, dir, len, mid_3d.is_none()))
            }
        };
        if let Some((mid, dir, len, clamped)) = pill {
            edge_pills[i] = Some((mid, dir, len));
            handles[h.index()] = Some(mid);
            if clamped || handle_axes[h.index()].is_none() {
                let cam_px = to_cam * mid;
                let axes = camera_ray(camera, cam_tf, Vec2::new(cam_px.x as f32, cam_px.y as f32))
                    .and_then(|ray| ray_plane_local(ray, plane.world_from_local))
                    .and_then(|(_, [lx, ly])| local_axes(Vec3::new(lx as f32, ly as f32, 0.0), mid))
                    .or_else(|| {
                        let perp = kurbo::Vec2::new(-dir.y, dir.x);
                        let (sx, _) = h.sides();
                        Some(if sx != 0 { (perp, dir) } else { (dir, perp) })
                    });
                handle_axes[h.index()] = axes;
            }
        } else {
            handles[h.index()] = None;
        }
    }

    // Rule-of-thirds guides in true 3D perspective, clipped to near plane.
    let mut thirds = Vec::with_capacity(4);
    for frac in [1.0 / 3.0, 2.0 / 3.0] {
        let x = -half.x + 2.0 * half.x * frac as f32;
        let y = half.y - 2.0 * half.y * frac as f32;
        if let Some(seg) = project_segment(Vec3::new(x, half.y, 0.0), Vec3::new(x, -half.y, 0.0)) {
            thirds.push(seg);
        }
        if let Some(seg) = project_segment(Vec3::new(-half.x, y, 0.0), Vec3::new(half.x, y, 0.0)) {
            thirds.push(seg);
        }
    }

    if kept_poly.len() < 3 && handles.iter().all(Option::is_none) {
        return None;
    }
    Some(ProjectedQuad { kept_poly, uncropped_poly, handles, handle_axes, edge_pills, thirds })
}

/// Compute updated crop `[left, top, right, bottom]` when dragging `handle` by
/// local plane delta `[dx, dy]` from `start_crop`.
///
/// Because `Plane::mesh` centres the kept rectangle on the local origin
/// `[-hw, +hw] × [-hh, +hh]`, moving one side's normalized bound by `2*dx/fw`
/// moves that visual edge by exactly `dx` in local space so the dragged handle
/// stays under the pointer. Holding `alt` crops symmetrically about the centre;
/// holding `shift` on a corner preserves the crop's starting world aspect ratio.
pub(crate) fn solve_crop_drag(
    handle: CropHandle,
    start_crop: [f64; 4],
    full_size: [f64; 2],
    free: [bool; 4],
    delta_local: [f64; 2],
    shift: bool,
    alt: bool,
) -> [f64; 4] {
    let [l0, t0, r0, b0] = start_crop;
    let [fw, fh] = full_size;
    if delta_local == [0.0, 0.0] || fw <= 1e-9 || fh <= 1e-9 {
        return start_crop;
    }
    // A valid crop can already be smaller than the interactive minimum.
    // Its current span is then the limit, so a drag can still enlarge it.
    let min_x = MIN_CROP.min(r0 - l0);
    let min_y = MIN_CROP.min(b0 - t0);
    let [dx, dy] = delta_local;
    let (sx, sy) = handle.sides();

    let mut l = l0;
    let mut t = t0;
    let mut r = r0;
    let mut b = b0;

    let sym_x = alt && free[0] && free[2] && sx != 0;
    let sym_y = alt && free[1] && free[3] && sy != 0;

    if sx != 0 {
        if sym_x {
            let inward = if sx < 0 { dx / fw } else { -dx / fw };
            let max_in = ((r0 - l0) - min_x) * 0.5;
            let max_out = l0.min(1.0 - r0);
            let d = inward.clamp(-max_out, max_in);
            l = l0 + d;
            r = r0 - d;
        } else if sx < 0 && free[0] {
            l = (l0 + 2.0 * dx / fw).clamp(0.0, r0 - min_x);
        } else if sx > 0 && free[2] {
            r = (r0 + 2.0 * dx / fw).clamp(l0 + min_x, 1.0);
        }
    }

    if sy != 0 {
        if sym_y {
            let inward = if sy < 0 { -dy / fh } else { dy / fh };
            let max_in = ((b0 - t0) - min_y) * 0.5;
            let max_out = t0.min(1.0 - b0);
            let d = inward.clamp(-max_out, max_in);
            t = t0 + d;
            b = b0 - d;
        } else if sy < 0 && free[1] {
            t = (t0 - 2.0 * dy / fh).clamp(0.0, b0 - min_y);
        } else if sy > 0 && free[3] {
            b = (b0 - 2.0 * dy / fh).clamp(t0 + min_y, 1.0);
        }
    }

    // Shift on a corner keeps the starting world aspect ratio (w0 / h0) while
    // respecting [0, 1] and minimum spans on both axes.
    if shift && handle.is_corner() {
        let can_x = if sym_x { true } else if sx < 0 { free[0] } else { free[2] };
        let can_y = if sym_y { true } else if sy < 0 { free[1] } else { free[3] };
        let w0 = (r0 - l0) * fw;
        let h0 = (b0 - t0) * fh;
        if can_x && can_y && w0 > 1e-9 && h0 > 1e-9 {
            let aspect = w0 / h0;
            let max_w = if sym_x {
                (r0 - l0 + 2.0 * l0.min(1.0 - r0)) * fw
            } else if sx < 0 {
                r0 * fw
            } else {
                (1.0 - l0) * fw
            };
            let max_h = if sym_y {
                (b0 - t0 + 2.0 * t0.min(1.0 - b0)) * fh
            } else if sy < 0 {
                b0 * fh
            } else {
                (1.0 - t0) * fh
            };
            let min_w = min_x * fw;
            let min_h = min_y * fh;
            let w_raw = (r - l) * fw;
            let h_raw = (b - t) * fh;
            let scale_x = w_raw / w0;
            let scale_y = h_raw / h0;
            // Choose the axis that moved further from 1.0, then fit both inside bounds.
            let target_w = if (scale_x - 1.0).abs() >= (scale_y - 1.0).abs() {
                w_raw
            } else {
                h_raw * aspect
            };
            let lo_w = min_w.max(min_h * aspect);
            let hi_w = max_w.min(max_h * aspect);
            if hi_w >= lo_w {
                let w = target_w.clamp(lo_w, hi_w);
                let h = w / aspect;
                let span_x = w / fw;
                let span_y = h / fh;
                if sym_x {
                    let cx = 0.5 * (l0 + r0);
                    l = cx - 0.5 * span_x;
                    r = cx + 0.5 * span_x;
                } else if sx < 0 {
                    l = r0 - span_x;
                } else {
                    r = l0 + span_x;
                }
                if sym_y {
                    let cy = 0.5 * (t0 + b0);
                    t = cy - 0.5 * span_y;
                    b = cy + 0.5 * span_y;
                } else if sy < 0 {
                    t = b0 - span_y;
                } else {
                    b = t0 + span_y;
                }
            }
        }
    }

    // Only snap a moving edge outwards. Snapping both ends to the same
    // boundary would erase a sliver and can move a bound, locked edge.
    let snap = |v: f64, old: f64, edge: f64| {
        if v != old && (v - edge).abs() <= EDGE_SNAP_EPS { edge } else { v }
    };
    let crop = [snap(l, l0, 0.), snap(t, t0, 0.), snap(r, r0, 1.), snap(b, b0, 1.)];
    if iron_document::crop::valid_crop(crop) { crop } else { start_crop }
}

/// Snapshot kept on `SelectTool` for the currently selected image plane.
#[derive(Clone, Debug)]
pub(crate) struct CropOverlayState {
    pub panel: String,
    pub camera: Entity,
    pub node: NodeId,
    pub clip: Rect,
    pub leaves: ImageLeaves,
    pub plane: PlaneData,
    pub quad: ProjectedQuad,
    pub hovered: Option<CropHandle>,
    pub active: Option<CropHandle>,
}

/// Active drag gesture state for a crop handle.
#[derive(Clone, Debug)]
pub(crate) struct CropDrag {
    pub panel: String,
    pub camera: Entity,
    pub node: NodeId,
    pub handle: CropHandle,
    pub leaves: ImageLeaves,
    pub start_crop: [f64; 4],
    pub full_size: [f64; 2],
    pub free: [bool; 4],
    pub world_from_local: Affine3A,
    pub press_local: [f64; 2],
    pub cursor: String,
}

impl CropDrag {
    pub(crate) fn update(&mut self, store: &mut Store, pointer: &crate::PointerState, cameras: &DragCameras) {
        let Ok((_, camera, cam_tf, rect, to_camera)) = cameras.get(self.camera) else { return };
        let local_px = to_camera_px(pointer.screen, rect, to_camera);
        // Captured drags continue projecting past the viewport edge rather than freezing at the border.
        let Some(ray) = camera_ray(camera, cam_tf, local_px) else { return };
        let Some((_, now_local)) = ray_plane_local(ray, self.world_from_local) else { return };
        let delta = [now_local[0] - self.press_local[0], now_local[1] - self.press_local[1]];
        let next = solve_crop_drag(
            self.handle,
            self.start_crop,
            self.full_size,
            self.free,
            delta,
            pointer.modifiers.shift,
            pointer.modifiers.alt,
        );
        preview_crop(store, self.node, self.leaves.crop, self.free, next);
    }

    pub(crate) fn cursor(&self) -> &str {
        &self.cursor
    }
}

/// Preview only the changed, unlocked crop leaves through `store.preview_target`.
pub(crate) fn preview_crop(store: &mut Store, id: NodeId, crop_leaves: [LeafPath; 4], free: [bool; 4], next: [f64; 4]) {
    for i in 0..4 {
        if !free[i] {
            continue;
        }
        let path = crop_leaves[i];
        let cur = store.resolved(id, path).and_then(|v| v.as_f64());
        if cur.is_some_and(|v| (v - next[i]).abs() <= 1e-12) {
            continue;
        }
        if let Err(reason) = store.preview_target(id, path, Value::Number(next[i])) {
            debug!("{id}.{path}: {reason}");
        }
    }
}

/// Per-frame update called from `select_tool_system` after `gizmo_target`:
/// computes the selected image plane's projected handles and hover state.
#[allow(clippy::too_many_arguments)]
pub(crate) fn frame(
    store: &Store,
    want: Option<&(String, Entity, Vec<NodeId>, Rect)>,
    cameras: &DragCameras,
    image_assets: Option<&ImageAssets>,
    pointer: &crate::PointerState,
    select_active: bool,
    gizmo_hot: bool,
    dragging: Option<&CropDrag>,
    k: f64,
) -> Option<CropOverlayState> {
    let (panel, camera, node, mut clip, active) = match dragging {
        Some(d) => {
            let clip = want.map_or(Rect::ZERO, |(_, _, _, c)| *c);
            (d.panel.clone(), d.camera, d.node, clip, Some(d.handle))
        }
        None => {
            if !select_active {
                return None;
            }
            let (panel, camera, targets, clip) = want?;
            let [node] = targets.as_slice() else { return None };
            (panel.clone(), *camera, *node, *clip, None)
        }
    };
    if !image_loaded(store, node, image_assets) {
        return None;
    }
    let (leaves, plane) = read_plane(store, node)?;
    let Ok((_, cam, cam_tf, Some(rect), to_camera)) = cameras.get(camera) else { return None };
    if clip.area() <= 0.0 {
        clip = Rect::new(
            rect.pos.x as f64,
            rect.pos.y as f64,
            (rect.pos.x + rect.size.x) as f64,
            (rect.pos.y + rect.size.y) as f64,
        );
    }
    let quad = project_quad(&plane, cam, cam_tf, rect, to_camera, Some(clip))?;
    let screen = Point::new(pointer.screen.x as f64, pointer.screen.y as f64);
    let hovered = if active.is_some() || gizmo_hot || !rect_contains_inclusive(clip, screen) {
        None
    } else {
        quad.hit(screen, plane.free, k)
    };
    Some(CropOverlayState { panel, camera, node, clip, leaves, plane, quad, hovered, active })
}

/// Start a crop drag if the pointer pressed on a hovered crop handle.
pub(crate) fn begin_drag(
    store: &mut Store,
    state: Option<&CropOverlayState>,
    pointer: &crate::PointerState,
    cameras: &DragCameras,
) -> Option<CropDrag> {
    let state = state?;
    let handle = state.hovered?;
    let Ok((_, camera, cam_tf, rect, to_camera)) = cameras.get(state.camera) else { return None };
    let local_px = to_camera_px(pointer.screen, rect, to_camera);
    let ray = camera_ray(camera, cam_tf, local_px)?;
    let (_, press_local) = ray_plane_local(ray, state.plane.world_from_local)?;
    let cursor = state.quad.cursor_for(handle);
    store.begin_gesture(&[state.node]);
    Some(CropDrag {
        panel: state.panel.clone(),
        camera: state.camera,
        node: state.node,
        handle,
        leaves: state.leaves,
        start_crop: state.plane.crop,
        full_size: state.plane.full_size,
        free: state.plane.free,
        world_from_local: state.plane.world_from_local,
        press_local,
        cursor,
    })
}

/// Cursor name while hovering a crop handle.
pub(crate) fn hover_cursor(state: &CropOverlayState) -> Option<String> {
    state.hovered.map(|h| state.quad.cursor_for(h))
}

/// Marker component for the crop overlay's `VectorView` entity.
#[derive(Component)]
pub(crate) struct CropOverlay;

/// Bundled ECS parameters for `draw_overlay` so `draw_select_overlay` stays compact.
#[derive(SystemParam)]
pub(crate) struct CropOverlayParams<'w, 's> {
    cameras: DragCameras<'w, 's>,
    embed_cams: Query<'w, 's, &'static EmbedCam>,
    embed_views: Res<'w, EmbedViews>,
    image_assets: Option<Res<'w, ImageAssets>>,
    overlays: Query<
        'w,
        's,
        (Entity, &'static mut DisplayList, &'static mut VectorView),
        (With<CropOverlay>, Without<DocumentPanelLayer>, Without<SelectOverlay>),
    >,
}

/// Render crop chrome (dashed uncropped outline, kept border, thirds grid while
/// dragging, and eight screen-sized handles) in the selected image plane's view.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_overlay(
    commands: &mut Commands,
    state: &Option<CropOverlayState>,
    views: &PanelViews,
    store: &Store,
    focus: &crate::bevy_app::view_focus::ViewFocus,
    params: &mut CropOverlayParams,
    k: f64,
) {
    let Some((state, view)) = state.as_ref().and_then(|s| Some((s, views.get(&s.panel)?))) else {
        for (e, ..) in &params.overlays {
            commands.entity(e).despawn();
        }
        return;
    };
    if !image_loaded(store, state.node, params.image_assets.as_deref()) {
        for (e, ..) in &params.overlays {
            commands.entity(e).despawn();
        }
        return;
    }
    // Re-read and re-project with this frame's settled store & propagated camera
    // so crop handles track the 3D plane with zero frame lag.
    let Some((_, plane)) = read_plane(store, state.node) else {
        for (e, ..) in &params.overlays {
            commands.entity(e).despawn();
        }
        return;
    };
    let clip = match params.embed_cams.get(state.camera) {
        Ok(cam) => params.embed_views.0.iter().find(|v| v.key == cam.key).map(|v| v.clip).unwrap_or(state.clip),
        Err(_) => view.rect.to_kurbo(),
    };
    let Ok((_, cam, cam_tf, Some(cam_rect), to_camera)) = params.cameras.get(state.camera) else {
        for (e, ..) in &params.overlays {
            commands.entity(e).despawn();
        }
        return;
    };
    let Some(quad) = project_quad(&plane, cam, cam_tf, cam_rect, to_camera, Some(clip)) else {
        for (e, ..) in &params.overlays {
            commands.entity(e).despawn();
        }
        return;
    };

    let r = view.rect;
    let rect = VectorView {
        pos: UVec2::new(r.x.max(0.0) as u32, r.y.max(0.0) as u32),
        size: UVec2::new(r.w.max(1.0) as u32, r.h.max(1.0) as u32),
    };
    let Some((_, mut list, mut v)) = params.overlays.iter_mut().next() else {
        let e = commands.spawn((DisplayList::default(), CropOverlay, rect, Overlay, Name::new("crop overlay"))).id();
        commands.entity(e).insert(VectorLayer::screen(order::EDITOR_OVERLAY).in_view(e));
        return;
    };
    if *v != rect {
        *v = rect;
    }

    let accent = peniko::Color::new(focus.chrome(&state.panel).accent.unwrap_or(BLUE));
    let active_or_hot = state.active.or(state.hovered);
    let dragging = state.active.is_some();

    list.rebuild(|b| {
        b.clipped(Affine::IDENTITY, clip, |b| {
            draw_crop_chrome(b, &quad, &plane, accent, active_or_hot, dragging, k);
        });
    });
}

fn polygon_path(pts: &[Point]) -> Option<BezPath> {
    let (&first, rest) = pts.split_first()?;
    if rest.len() < 2 {
        return None;
    }
    let mut p = BezPath::new();
    p.move_to(first);
    for &pt in rest {
        p.line_to(pt);
    }
    p.close_path();
    Some(p)
}

/// Emit all vector draw commands for the crop outline and handles.
pub(crate) fn draw_crop_chrome(
    b: &mut DisplayListBuilder<'_>,
    quad: &ProjectedQuad,
    plane: &PlaneData,
    accent: peniko::Color,
    hot: Option<CropHandle>,
    dragging: bool,
    k: f64,
) {
    let white = peniko::Color::new([1.0, 1.0, 1.0, 1.0]);

    // 1. Dashed full-image ghost outline whenever cropped or mid-drag.
    if (plane.is_cropped() || dragging)
        && let Some(full) = polygon_path(&quad.uncropped_poly)
    {
        let ghost = Stroke::new(1.0 * k).with_dashes(0.0, [4.0 * k, 4.0 * k]);
        b.stroke(Affine::IDENTITY, ghost, accent.with_alpha(0.55), full);
    }

    // 2. Subtle rule-of-thirds guides while dragging a crop handle.
    if dragging {
        let guide = Stroke::new(1.0 * k);
        let guide_col = white.with_alpha(0.5);
        for &(a, c) in &quad.thirds {
            b.stroke(Affine::IDENTITY, guide.clone(), guide_col, Line::new(a, c));
        }
    }

    // 3. Kept crop rectangle border (subtle contrast halo + crisp accent stroke).
    if let Some(border) = polygon_path(&quad.kept_poly) {
        b.stroke(Affine::IDENTITY, Stroke::new(2.5 * k), white.with_alpha(0.65), border.clone());
        b.stroke(Affine::IDENTITY, Stroke::new(1.5 * k), accent, border);
    }

    // 4. Four edge midpoint pill handles.
    let stroke = Stroke::new(1.5 * k);
    for (i, h) in CropHandle::EDGES.into_iter().enumerate() {
        if !h.editable(plane.free) {
            continue;
        }
        let Some((mid, dir, edge_len)) = quad.edge_pills[i] else { continue };
        let pill_len = (EDGE_LEN_CSS * k).min(edge_len * 0.45);
        if pill_len < 3.0 * k {
            continue;
        }
        let angle = dir.y.atan2(dir.x);
        let thick = EDGE_THICK_CSS * k;
        let shape = RoundedRect::from_rect(Rect::from_center_size(Point::ORIGIN, (pill_len, thick)), thick * 0.5).to_path(0.1);
        let at = Affine::translate(mid.to_vec2()) * Affine::rotate(angle);
        let lit = hot == Some(h);
        b.fill(at, if lit { accent } else { white }, shape.clone());
        b.stroke(at, stroke.clone(), if lit { white } else { accent }, shape);
    }

    // 5. Four corner square handles.
    let corner_shape = RoundedRect::from_rect(
        Rect::from_center_size(Point::ORIGIN, (CORNER_SIZE_CSS * k, CORNER_SIZE_CSS * k)),
        1.5 * k,
    )
    .to_path(0.1);
    for h in CropHandle::CORNERS {
        if !h.editable(plane.free) {
            continue;
        }
        let Some(pos) = quad.handle_pos(h) else { continue };
        let angle = quad.handle_axes[h.index()]
            .map(|(x_dir, _)| if x_dir.hypot() > 1e-6 { x_dir.y.atan2(x_dir.x) } else { 0.0 })
            .unwrap_or(0.0);
        let at = Affine::translate(pos.to_vec2()) * Affine::rotate(angle);
        let lit = hot == Some(h);
        b.fill(at, if lit { accent } else { white }, corner_shape.clone());
        b.stroke(at, stroke.clone(), if lit { white } else { accent }, corner_shape.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iron_document::{Actor, Op, Slot, TransactionInput, edit};

    #[test]
    fn uncropped_and_kept_corners_agree_on_margins() {
        let plane = PlaneData {
            full_size: [2.0, 1.0],
            crop: [0.25, 0.1, 0.75, 0.9],
            free: [true; 4],
            world_from_local: Affine3A::IDENTITY,
        };
        let kept = plane.kept_corners_local();
        let full = plane.uncropped_corners_local();
        // Kept width = 0.5 * 2.0 = 1.0 -> [-0.5, +0.5]; height = 0.8 * 1.0 = 0.8 -> [-0.4, +0.4].
        assert!((kept[0].x + 0.5).abs() < 1e-6 && (kept[1].x - 0.5).abs() < 1e-6);
        assert!((kept[0].y - 0.4).abs() < 1e-6 && (kept[2].y + 0.4).abs() < 1e-6);
        // Full width = 2.0; left margin = 0.25 * 2.0 = 0.5; right margin = 0.25 * 2.0 = 0.5.
        assert!(((kept[0].x - full[0].x) - 0.5).abs() < 1e-6);
        assert!(((full[1].x - kept[1].x) - 0.5).abs() < 1e-6);
        // Full height = 1.0; top margin = 0.1 * 1.0 = 0.1; bottom margin = 0.1 * 1.0 = 0.1.
        assert!(((full[0].y - kept[0].y) - 0.1).abs() < 1e-6);
        assert!(((kept[2].y - full[2].y) - 0.1).abs() < 1e-6);
    }

    #[test]
    fn drag_keeps_moved_edge_glued_to_pointer_and_clamps() {
        let full = [2.0, 1.0];
        let start = [0.0, 0.0, 1.0, 1.0];
        let free = [true; 4];

        // Pull right handle inward by 0.25 local units -> crop_right moves from 1.0 to 0.75.
        let c = solve_crop_drag(CropHandle::Right, start, full, free, [-0.25, 0.0], false, false);
        assert!((c[0] - 0.0).abs() < 1e-9 && (c[2] - 0.75).abs() < 1e-9);
        // Resulting centered right edge = +0.5 * (0.75 - 0) * 2.0 = +0.75 = 1.0 - 0.25 (exact pointer!).
        assert!((0.5 * (c[2] - c[0]) * full[0] - 0.75).abs() < 1e-9);

        // Pull left handle inward by 0.30 local units -> crop_left moves to 0.30.
        let c = solve_crop_drag(CropHandle::Left, start, full, free, [0.30, 0.0], false, false);
        assert!((c[0] - 0.30).abs() < 1e-9 && (c[2] - 1.0).abs() < 1e-9);
        assert!((-0.5 * (c[2] - c[0]) * full[0] - (-0.70)).abs() < 1e-9);

        // Pull top handle down by 0.15 local units (dy = -0.15) -> crop_top moves to 0.30.
        let c = solve_crop_drag(CropHandle::Top, start, full, free, [0.0, -0.15], false, false);
        assert!((c[1] - 0.30).abs() < 1e-9 && (c[3] - 1.0).abs() < 1e-9);
        assert!((0.5 * (c[3] - c[1]) * full[1] - 0.35).abs() < 1e-9);

        // Pull bottom handle up by 0.10 local units (dy = +0.10) -> crop_bottom moves to 0.80.
        let c = solve_crop_drag(CropHandle::Bottom, start, full, free, [0.0, 0.10], false, false);
        assert!((c[1] - 0.0).abs() < 1e-9 && (c[3] - 0.80).abs() < 1e-9);

        // Dragging past opposite edge clamps to MIN_CROP; dragging past 0/1 clamps cleanly.
        let c = solve_crop_drag(CropHandle::Left, start, full, free, [5.0, 0.0], false, false);
        assert!((c[0] - (1.0 - MIN_CROP)).abs() < 1e-9 && (c[2] - 1.0).abs() < 1e-9);
        let c = solve_crop_drag(CropHandle::Left, [0.25, 0.0, 1.0, 1.0], full, free, [-5.0, 0.0], false, false);
        assert_eq!(c[0], 0.0);
    }

    #[test]
    fn tiny_accepted_crops_stay_valid_on_every_handle() {
        for start in [[0., 0., 0.00001, 0.00001], [0.99999, 0.99999, 1., 1.], [0., 0., 1., 0.00001]] {
            for handle in CropHandle::CORNERS.into_iter().chain(CropHandle::EDGES) {
                for (shift, alt) in [(false, false), (true, false), (false, true), (true, true)] {
                    for delta in [[0., 0.], [2., -2.], [-2., 2.]] {
                        let c = solve_crop_drag(handle, start, [2., 1.], [true; 4], delta, shift, alt);
                        assert!(c.iter().all(|v| (0.0..=1.0).contains(v)) && c[0] < c[2] && c[1] < c[3], "{c:?}");
                        if delta == [0., 0.] { assert_eq!(c, start); }
                    }
                }
            }
        }
    }

    #[test]
    fn drag_supports_alt_symmetry_shift_aspect_and_locked_leaves() {
        let full = [2.0, 1.0];
        let start = [0.0, 0.0, 1.0, 1.0];

        // Alt crops left and right symmetrically while keeping the dragged edge under the cursor.
        let c = solve_crop_drag(CropHandle::Left, start, full, [true; 4], [0.25, 0.0], false, true);
        assert!((c[0] - 0.125).abs() < 1e-9 && (c[2] - 0.875).abs() < 1e-9);

        // Shift on a corner preserves the starting world aspect ratio (2.0 / 1.0 = 2.0).
        let c = solve_crop_drag(CropHandle::BottomRight, start, full, [true; 4], [-0.5, -0.05], true, false);
        let w = (c[2] - c[0]) * full[0];
        let h = (c[3] - c[1]) * full[1];
        assert!((w / h - 2.0).abs() < 1e-6, "aspect preserved: w={w} h={h}");

        // Locked left leaf stays fixed even when dragging top-left corner; top still updates.
        let c = solve_crop_drag(CropHandle::TopLeft, start, full, [false, true, true, true], [0.4, -0.1], false, false);
        assert_eq!(c[0], 0.0);
        assert!((c[1] - 0.2).abs() < 1e-9);
    }

    #[test]
    fn ray_to_plane_local_handles_rotation_scale_and_zero_z_scale() {
        // Plane translated to (2, 1, -3), rotated 90° around Y, scaled (2, 0.5, 0).
        let rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let tf = Affine3A::from_scale_rotation_translation(Vec3::new(2.0, 0.5, 0.0), rot, Vec3::new(2.0, 1.0, -3.0));
        // Local point (0.5, -0.4, 0) in world space:
        let target_world = tf.transform_point3(Vec3::new(0.5, -0.4, 0.0));
        let ray_origin = target_world + Vec3::new(5.0, 0.0, 0.0);
        let ray = Ray3d::new(ray_origin, Dir3::new((target_world - ray_origin).normalize()).unwrap());
        let (_, local) = ray_plane_local(ray, tf).expect("hit");
        assert!((local[0] - 0.5).abs() < 1e-4 && (local[1] + 0.4).abs() < 1e-4, "{local:?}");
    }

    #[test]
    fn projected_quad_hits_corners_before_edges_and_computes_cursors() {
        let quad = ProjectedQuad::from_screen_corners(
            [
                Point::new(100.0, 100.0),
                Point::new(300.0, 100.0),
                Point::new(300.0, 200.0),
                Point::new(100.0, 200.0),
            ],
            None,
        );
        assert_eq!(quad.hit(Point::new(102.0, 101.0), [true; 4], 1.0), Some(CropHandle::TopLeft));
        assert_eq!(quad.hit(Point::new(200.0, 100.0), [true; 4], 1.0), Some(CropHandle::Top));
        assert_eq!(quad.hit(Point::new(300.0, 150.0), [true; 4], 1.0), Some(CropHandle::Right));
        assert_eq!(quad.hit(Point::new(200.0, 150.0), [true; 4], 1.0), None);
        // Locked right edge is not hittable.
        assert_eq!(quad.hit(Point::new(300.0, 150.0), [true, true, false, true], 1.0), None);
        assert_eq!(quad.cursor_for(CropHandle::Right), "resize:0");
        assert_eq!(quad.cursor_for(CropHandle::Top), "resize:90");
        assert_eq!(quad.cursor_for(CropHandle::TopLeft), "resize:45");
        assert_eq!(quad.cursor_for(CropHandle::TopRight), "resize:135");
    }

    #[test]
    fn project_quad_handles_perspective_flipped_transforms_and_viewport_edge_clipping() {
        use crate::bevy_app::picking::PerspectiveView;

        let view = PerspectiveView::new(
            GlobalTransform::from_xyz(0.0, 0.0, 3.0),
            std::f32::consts::FRAC_PI_2,
            Vec2::new(800.0, 600.0),
            0.1,
        )
        .unwrap();
        let rect = ScreenRect { pos: UVec2::new(100, 50), size: UVec2::new(800, 600) };
        let clip = Rect::new(100.0, 50.0, 900.0, 650.0);

        // 1. Tilted perspective plane: edge midpoint uses true 3D projection, not 2D screen midpoint.
        let tilted = PlaneData {
            full_size: [2.0, 2.0],
            crop: [0.0, 0.0, 1.0, 1.0],
            free: [true; 4],
            world_from_local: Affine3A::from_rotation_y(0.75),
        };
        let quad = project_quad(&tilted, &view.camera, &view.transform, &rect, None, Some(clip)).unwrap();
        let tl = quad.handle_pos(CropHandle::TopLeft).unwrap();
        let tr = quad.handle_pos(CropHandle::TopRight).unwrap();
        let top = quad.handle_pos(CropHandle::Top).unwrap();
        let screen_mid = tl.midpoint(tr);
        assert!((top.x - screen_mid.x).abs() > 5.0, "3D midpoint {top:?} should differ from 2D midpoint {screen_mid:?} under perspective");
        assert_eq!(quad.hit(top, [true; 4], 1.0), Some(CropHandle::Top));

        // 2. X-flipped transform mirrors corners and resize cursors cleanly.
        let flipped = PlaneData {
            full_size: [2.0, 1.0],
            crop: [0.0, 0.0, 1.0, 1.0],
            free: [true; 4],
            world_from_local: Affine3A::from_scale(Vec3::new(-1.0, 1.0, 1.0)),
        };
        let fquad = project_quad(&flipped, &view.camera, &view.transform, &rect, None, Some(clip)).unwrap();
        assert!(fquad.handle_pos(CropHandle::TopLeft).unwrap().x > fquad.handle_pos(CropHandle::TopRight).unwrap().x);
        assert_eq!(fquad.cursor_for(CropHandle::TopLeft), "resize:135");
        assert_eq!(fquad.cursor_for(CropHandle::TopRight), "resize:45");

        // 3. Plane extending past the viewport edge and behind the camera near plane:
        //    surviving corners stay visible and clipped edges re-anchor pills inside `clip`.
        let straddling = PlaneData {
            full_size: [10.0, 2.0],
            crop: [0.0, 0.0, 1.0, 1.0],
            free: [true; 4],
            world_from_local: Affine3A::from_rotation_y(0.9) * Affine3A::from_translation(Vec3::new(-3.0, 0.0, 0.0)),
        };
        let squad = project_quad(&straddling, &view.camera, &view.transform, &rect, None, Some(clip))
            .expect("partially visible quad still projects");
        assert!(squad.kept_poly.len() >= 3);
        let top_handle = squad.handle_pos(CropHandle::Top).expect("visible top edge keeps a handle");
        assert!(rect_contains_inclusive(clip, top_handle), "top handle {top_handle:?} anchored inside {clip:?}");
        assert_eq!(squad.hit(top_handle, [true; 4], 1.0), Some(CropHandle::Top));
    }

    #[test]
    fn crop_drag_tracks_past_viewport_edge_without_freezing() {
        use crate::bevy_app::picking::PerspectiveView;
        use bevy::ecs::system::SystemState;

        let mut store = Store::new();
        let hash = "b".repeat(64);
        let plan = edit::plan_intents(&store, &serde_json::json!([
            { "op": "create", "type": "composition", "id": "$c", "props": { "name": "world", "dims": "3d" } },
            { "op": "create", "type": "mesh", "in": "$c", "id": "$m", "props": {
                "name": "img",
                "mesh.asset": "image",
                "mesh.image": hash,
                "mesh.image_width": 400,
                "mesh.image_height": 200,
                "mesh.crop_left": 0.25,
                "mesh.crop_top": 0.0,
                "mesh.crop_right": 0.75,
                "mesh.crop_bottom": 1.0,
            } },
        ])).unwrap();
        store.apply(TransactionInput { label: "seed".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        let id = plan.aliases["$m"];
        let (leaves, plane) = read_plane(&store, id).unwrap();

        let view = PerspectiveView::new(
            GlobalTransform::from_xyz(0.0, 0.0, 2.0),
            std::f32::consts::FRAC_PI_2,
            Vec2::new(400.0, 400.0),
            0.1,
        ).unwrap();
        let mut world = World::new();
        let cam_entity = world.spawn((
            view.camera,
            view.transform,
            ScreenRect { pos: UVec2::new(100, 100), size: UVec2::new(400, 400) },
        )).id();

        let mut state = SystemState::<DragCameras>::new(&mut world);
        let cameras = state.get(&world).unwrap();

        // Press at center-right of the viewport (local right edge of the plane).
        let press_screen = Vec2::new(400.0, 300.0);
        let (_, cam, cam_tf, rect, to_cam) = cameras.get(cam_entity).unwrap();
        let press_ray = camera_ray(cam, cam_tf, to_camera_px(press_screen, rect, to_cam)).unwrap();
        let (_, press_local) = ray_plane_local(press_ray, plane.world_from_local).unwrap();

        store.begin_gesture(&[id]);
        let mut drag = CropDrag {
            panel: "p".into(),
            camera: cam_entity,
            node: id,
            handle: CropHandle::Right,
            leaves,
            start_crop: plane.crop,
            full_size: plane.full_size,
            free: plane.free,
            world_from_local: plane.world_from_local,
            press_local,
            cursor: "resize:0".into(),
        };

        // Drag far past the right viewport edge (viewport ends at x = 500): must still reach crop_right = 1.0.
        let mut pointer = crate::PointerState::default();
        pointer.screen = Vec2::new(650.0, 300.0);
        drag.update(&mut store, &pointer, &cameras);
        assert_eq!(store.resolved(id, leaves.crop[2]), Some(Value::Number(1.0)));

        // Cancel restores the original crop cleanly.
        store.cancel_gesture();
        assert_eq!(store.resolved(id, leaves.crop[2]), Some(Value::Number(0.75)));
    }

    #[test]
    fn read_plane_matches_document_bridge_image_half_size_and_gestures_commit_undo() {
        let mut store = Store::new();
        let hash = "a".repeat(64);
        let plan = edit::plan_intents(&store, &serde_json::json!([
            { "op": "create", "type": "composition", "id": "$c", "props": { "name": "world", "dims": "3d" } },
            { "op": "create", "type": "mesh", "in": "$c", "id": "$m", "props": {
                "name": "img",
                "mesh.asset": "image",
                "mesh.image": hash,
                "mesh.image_width": 400,
                "mesh.image_height": 200,
                "mesh.crop_left": 0.0,
                "mesh.crop_top": 0.0,
                "mesh.crop_right": 1.0,
                "mesh.crop_bottom": 1.0,
            } },
        ]))
        .unwrap();
        store
            .apply(TransactionInput {
                label: "seed".into(),
                actor: Actor::Human,
                ts: 0,
                idempotency_key: None,
                ops: plan.ops,
                exact: false,
            })
            .unwrap();
        let id = plan.aliases["$m"];

        let (leaves, plane) = read_plane(&store, id).expect("valid image plane");
        let bridge_half = crate::document_bridge::image_half_size(&store, id).expect("bridge half size");
        let Vec3 { x: hw, y: hh, .. } = plane.kept_corners_local()[1];
        assert!((hw - bridge_half.x).abs() < 1e-6 && (hh - bridge_half.y).abs() < 1e-6);

        let read = |s: &Store| leaves.crop.map(|p| s.resolved(id, p).and_then(|v| v.as_f64()).unwrap());

        // 1. Live preview followed by Escape (cancel) restores original bounds with no commit.
        let v_before = store.authored().version();
        store.begin_gesture(&[id]);
        preview_crop(&mut store, id, leaves.crop, [true; 4], [0.2, 0.1, 0.8, 0.9]);
        assert_eq!(read(&store), [0.2, 0.1, 0.8, 0.9]);
        let preview_half = crate::document_bridge::image_half_size(&store, id).expect("preview half size");
        let (_, preview_plane) = read_plane(&store, id).expect("preview plane");
        assert!((preview_plane.kept_corners_local()[1].x - preview_half.x).abs() < 1e-6);
        assert!((preview_plane.kept_corners_local()[1].y - preview_half.y).abs() < 1e-6);
        store.cancel_gesture();
        assert_eq!(read(&store), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(store.authored().version(), v_before);

        // 2. Live preview followed by Commit writes a single undoable transaction.
        store.begin_gesture(&[id]);
        preview_crop(&mut store, id, leaves.crop, [true; 4], [0.25, 0.0, 0.75, 1.0]);
        preview_crop(&mut store, id, leaves.crop, [true; 4], [0.3, 0.15, 0.85, 0.95]);
        let committed = store.commit_gesture("crop image", Actor::Human, 1);
        assert!(committed.is_some_and(|r| r.is_ok()));
        assert_eq!(read(&store), [0.3, 0.15, 0.85, 0.95]);

        // 3. Single undo restores all four crop leaves cleanly.
        assert!(store.undo(2).is_some());
        assert_eq!(read(&store), [0.0, 0.0, 1.0, 1.0]);

        // 4. Non-image mesh or invalid hash yields None.
        store
            .apply(TransactionInput {
                label: "cube".into(),
                actor: Actor::Human,
                ts: 3,
                idempotency_key: None,
                ops: vec![Op::Set { id, path: leaves.asset, slot: Slot::Const(Value::Str("cube".into())) }],
                exact: false,
            })
            .unwrap();
        assert!(read_plane(&store, id).is_none());
    }

    #[test]
    fn draw_crop_chrome_emits_outline_handles_and_ghost_without_panicking() {
        let plane = PlaneData {
            full_size: [2.0, 1.0],
            crop: [0.2, 0.1, 0.8, 0.9],
            free: [true; 4],
            world_from_local: Affine3A::IDENTITY,
        };
        let quad = ProjectedQuad::from_screen_corners(
            [
                Point::new(120.0, 110.0),
                Point::new(280.0, 110.0),
                Point::new(280.0, 190.0),
                Point::new(120.0, 190.0),
            ],
            Some([
                Point::new(100.0, 100.0),
                Point::new(300.0, 100.0),
                Point::new(300.0, 200.0),
                Point::new(100.0, 200.0),
            ]),
        );
        let mut world = World::new();
        let e = world.spawn(DisplayList::default()).id();
        {
            let mut list = world.get_mut::<DisplayList>(e).unwrap();
            let changed = list.rebuild(|b| {
                draw_crop_chrome(b, &quad, &plane, peniko::Color::new(BLUE), Some(CropHandle::Right), true, 2.0);
            });
            assert!(changed);
        }
        let cmds = world.get::<DisplayList>(e).unwrap().cmds();
        // Ghost + 4 thirds guides + 2 border strokes + 4*2 edge pills + 4*2 corners = 23 draw commands.
        assert_eq!(cmds.len(), 23);
    }

    #[test]
    fn draw_select_overlay_has_no_bevy_query_conflicts() {
        use bevy::ecs::system::IntoSystem;
        let mut world = World::new();
        let mut sys = IntoSystem::into_system(super::super::draw_select_overlay);
        sys.initialize(&mut world);
    }
}
