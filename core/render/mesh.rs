//! Immutable display-list runs become device-local triangle buffers. Placement,
//! clipping and sampled images are per occurrence, including atlas bakes.
use super::display_list::{Brush, DrawCmd, Recorded, Shape};
use iron_text::Glyph;
use iron_document::{NodeId, retained::Series};
use kurbo::{Affine, BezPath, Point, Rect, Shape as _};
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers,
    path::{Path, math::point},
};
use peniko::{Color, Fill};
use iron_document::tables::HashMap;
use std::{
    borrow::Cow,
    sync::{Arc, Weak},
};
use wgpu::{util::DeviceExt, *};

#[path = "gather.rs"]
mod gather;
#[path = "strip.rs"]
mod strip;
use crate::pool::{Lent, Pool};
use crate::target::Target;
use gather::Gather;
pub(super) use gather::Part;

#[derive(Copy, Clone, Eq, PartialEq, Hash)]
pub(super) struct TextureId(pub u64);
pub(super) type TextureBindings = HashMap<TextureId, Target>;
type Vertex = [f32; 8];
type Triangles = VertexBuffers<Vertex, u32>;
/// To keep: they start with room for 20 KB, and a rectangle's are 150 bytes.
fn tight(mut t: Triangles) -> Triangles {
    t.vertices.shrink_to_fit();
    t.indices.shrink_to_fit();
    t
}

fn vertex(p: Point, uv: Point, c: Color) -> Vertex {
    let [r, g, b, a] = c.components;
    [
        p.x as f32,
        p.y as f32,
        uv.x as f32,
        uv.y as f32,
        r * a,
        g * a,
        b * a,
        a,
    ]
}

fn square(out: &mut Triangles, r: &Rect, m: Affine, color: Color) {
    let first = out.vertices.len() as u32;
    for p in [
        Point::new(r.x0, r.y0),
        Point::new(r.x1, r.y0),
        Point::new(r.x0, r.y1),
        Point::new(r.x1, r.y1),
    ] {
        out.vertices.push(vertex(m * p, p, color));
    }
    out.indices.extend([0, 1, 2, 2, 1, 3].map(|i| first + i));
}

fn fill(
    out: &mut Triangles,
    tess: &mut FillTessellator,
    letters: &mut Letters,
    shape: &Shape,
    style: Option<&kurbo::Stroke>,
    rule: Fill,
    m: Affine,
    color: Color,
    scale: f64,
) {
    if let Shape::Rect(r) = shape
        && style.is_none()
    {
        return square(out, r, m, color);
    }
    let tol = (0.06 / (scale * stretch(m)).max(0.0001)).clamp(1e-6, 1.);
    // One colour over itself is itself, unless it lets some through.
    if style.is_none()
        && color.components[3] >= 1.
        && let Shape::Letters(ink) = shape
    {
        for (glyph, at) in &ink.letters {
            letters.put(out, tess, glyph, *at, m, color, tol);
        }
        ink.rules.iter().for_each(|r| square(out, r, m, color));
        return;
    }
    let path = match shape {
        Shape::Path(p) => Cow::Borrowed(&*p.0),
        Shape::Letters(l) => Cow::Borrowed(l.path()),
        Shape::Series(s) => Cow::Borrowed(&**s.fallback().outline()),
        Shape::Circle(s) => Cow::Owned(s.to_path(tol)),
        Shape::RoundedRect(s) => Cow::Owned(s.to_path(tol)),
        _ => Cow::Owned(shape.to_path()),
    };
    let Some(style) = style else {
        return triangulate(out, tess, &path, rule, m, color, tol);
    };
    if let Some(s) = strip::stroke(&path, style, tol, color.components[3] < 1.) {
        let first = out.vertices.len() as u32;
        out.vertices.extend(s.points.iter().map(|p| vertex(m * *p, *p, color)));
        out.indices.extend(s.indices.iter().map(|i| first + i));
        return;
    }
    triangulate(out, tess, &stroke(&path, style, tol), rule, m, color, tol);
}

/// Letters as triangles, at the size and slant they are drawn: each is cut
/// once, however often texts that have it change.
#[derive(Default)]
struct Letters {
    cut: HashMap<LetterKey, (Weak<Glyph>, Triangles)>,
}
/// The outline, its size and slant, and how closely curves are followed.
type LetterKey = (*const Glyph, [u64; 5]);
impl Letters {
    /// More than a page of text in several sizes and scripts.
    const MOST: usize = 4096;

    fn put(&mut self, out: &mut Triangles, tess: &mut FillTessellator, glyph: &Arc<Glyph>, at: Affine, m: Affine, color: Color, tol: f64) {
        let [a, b, c, d, x, y] = at.as_coeffs();
        let key = (Arc::as_ptr(glyph), [a, b, c, d, tol].map(f64::to_bits));
        if self.cut.len() >= Self::MOST && !self.cut.contains_key(&key) {
            self.cut.clear();
        }
        // The weak reference keeps the address from being another's.
        let (_, t) = self.cut.entry(key).or_insert_with(|| {
            let mut t = Triangles::new();
            let sized = Affine::new([a, b, c, d, 0., 0.]) * &glyph.outline;
            triangulate(&mut t, tess, &sized, Fill::NonZero, Affine::IDENTITY, Color::WHITE, tol);
            (Arc::downgrade(glyph), tight(t))
        });
        let first = out.vertices.len() as u32;
        out.vertices.extend(t.vertices.iter().map(|v| {
            let p = Point::new(v[0] as f64 + x, v[1] as f64 + y);
            vertex(m * p, p, color)
        }));
        out.indices.extend(t.indices.iter().map(|i| first + i));
    }
}

/// A stroke's outline. kurbo 0.13 returns NaN points for some short straight
/// cubics whose handles meet an endpoint, which Inkscape files contain. Their
/// flattened form strokes correctly, so only those paths pay for it.
pub(super) fn stroke(path: &BezPath, style: &kurbo::Stroke, tol: f64) -> BezPath {
    let outline = kurbo::stroke(path.iter(), style, &Default::default(), tol);
    if outline.is_finite() {
        return outline;
    }
    let mut flat = BezPath::new();
    kurbo::flatten(path.iter(), tol / 8., |el| flat.push(el));
    kurbo::stroke(flat, style, &Default::default(), tol)
}

fn triangulate(
    out: &mut Triangles,
    tess: &mut FillTessellator,
    path: &BezPath,
    rule: Fill,
    m: Affine,
    color: Color,
    tol: f64,
) {
    use kurbo::PathEl::*;
    // lyon panics on NaN, and a panic in wasm ends the session.
    if !path.is_finite() {
        log::warn!("skipped a path with non-finite points");
        return;
    }
    let mut b = Path::builder();
    let mut open = false;
    let pt = |p: Point| point(p.x as f32, p.y as f32);
    for el in path.iter() {
        match el {
            MoveTo(p) => {
                if open {
                    b.end(true);
                }
                b.begin(pt(p));
                open = true;
            }
            LineTo(p) if open => {
                b.line_to(pt(p));
            }
            QuadTo(q, p) if open => {
                b.quadratic_bezier_to(pt(q), pt(p));
            }
            CurveTo(q, r, p) if open => {
                b.cubic_bezier_to(pt(q), pt(r), pt(p));
            }
            ClosePath if open => {
                b.end(true);
                open = false;
            }
            _ => {}
        }
    }
    if open {
        b.end(true);
    }
    let options = FillOptions::default()
        .with_fill_rule(if rule == Fill::NonZero {
            FillRule::NonZero
        } else {
            FillRule::EvenOdd
        })
        .with_tolerance(tol as f32);
    if let Err(e) = tess.tessellate_path(
        &b.build(),
        &options,
        &mut BuffersBuilder::new(out, |v: FillVertex| {
            let p = Point::new(v.position().x as f64, v.position().y as f64);
            vertex(m * p, p, color)
        }),
    ) {
        log::warn!("path tessellation failed {e:?}");
    }
}

pub(super) fn stretch(m: Affine) -> f64 {
    let [a, b, c, d, ..] = m.as_coeffs();
    (a + d).hypot(b - c) * 0.5 + (a - d).hypot(b + c) * 0.5
}

struct Mesh {
    bounds: Rect,
    /// The vertices, then from `split` on the indices.
    buffer: Lent,
    split: u64,
    range: std::ops::Range<u32>,
}
fn vertex_bounds(vertices: impl Iterator<Item = Vertex>) -> Rect {
    vertices
        .map(|v| Rect::new(v[0] as f64, v[1] as f64, v[0] as f64, v[1] as f64))
        .reduce(|a, b| a.union(b))
        .unwrap()
}
fn upload((d, q, pool): Gpu, t: &Triangles) -> Option<Arc<Mesh>> {
    if t.indices.is_empty() {
        return None;
    }
    let split = size_of_val(&t.vertices[..]) as u64;
    let buffer = pool.take(d, split + size_of_val(&t.indices[..]) as u64);
    // Both at once: a write costs more than the copy that joins them.
    let both = [bytemuck::cast_slice(&t.vertices), bytemuck::cast_slice::<_, u8>(&t.indices)].concat();
    q.write_buffer(&buffer, 0, &both);
    Some(Arc::new(Mesh::new(buffer, split, t)))
}
impl Mesh {
    fn new(buffer: Lent, split: u64, t: &Triangles) -> Self {
        let bounds = vertex_bounds(t.vertices.iter().copied());
        Self { bounds, buffer, split, range: 0..t.indices.len() as u32 }
    }
}
/// What uploads, and where buffers come from.
pub(super) type Gpu<'a> = (&'a Device, &'a Queue, &'a Pool);

/// Cumulative queue traffic. A second view of the same revision only adds a draw.
#[derive(Default, Clone, Copy)]
pub(super) struct PointStats {
    pub uploaded_bytes: u64,
    pub writes: u64,
    pub allocations: u64,
    pub revisions: u64,
    pub draws: u64,
    pub instances: u64,
}

#[derive(Default)]
struct PointStream {
    owner: Weak<Recorded>,
    source: Option<Arc<Series>>,
    used: bool,
    positions: Vec<[f32; 2]>,
    buffer: Option<Buffer>,
    marker: Option<(kurbo::Stroke, f64, Arc<Mesh>)>,
}

// Changes are relative to this allocation's last contents, even after skipped
// publications. A shorter live prefix needs no write for the discarded tail.
// Bound queue overhead on fragmented edits by switching to a contiguous write.
fn point_ranges(old: &[[f32; 2]], next: &[[f32; 2]]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, row) in next.iter().enumerate() {
        if old.get(i) == Some(row) {
            continue;
        }
        if let Some(last) = ranges.last_mut()
            && last.end == i
        {
            last.end += 1;
        } else if ranges.len() == 256 {
            return vec![ranges[0].start..next.len()];
        } else {
            ranges.push(i..i + 1);
        }
    }
    ranges
}

impl PointStream {
    fn publish(
        &mut self,
        d: &Device,
        q: &Queue,
        s: &Arc<Series>,
        stats: &mut PointStats,
        scratch: &mut Vec<[f32; 2]>,
    ) -> bool {
        if self.source.as_ref() == Some(s) {
            self.used = true;
            return true;
        }
        scratch.clear();
        scratch.extend(
            s.x.iter()
                .zip(s.y.iter())
                .map(|(&x, &y)| [x as f32, y as f32]),
        );
        if scratch.iter().flatten().any(|v| !v.is_finite()) {
            return false;
        }
        let bytes = scratch.len() as u64 * 8;
        if self.buffer.as_ref().is_none_or(|b| b.size() < bytes) {
            self.buffer = Some(d.create_buffer(&BufferDescriptor {
                label: Some("Iron point positions"),
                size: bytes.next_power_of_two(),
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.positions.clear();
            stats.allocations += 1;
        }
        let buffer = self.buffer.as_ref().unwrap();
        for range in point_ranges(&self.positions, scratch) {
            let data = bytemuck::cast_slice(&scratch[range.clone()]);
            q.write_buffer(buffer, range.start as u64 * 8, data);
            stats.writes += 1;
            stats.uploaded_bytes += data.len() as u64;
        }
        std::mem::swap(&mut self.positions, scratch);
        self.source = Some(s.clone());
        self.used = true;
        stats.revisions += 1;
        true
    }
}

struct Run {
    local: Option<Arc<Triangles>>,
    end: usize,
    mesh: Option<Arc<Mesh>>,
    paint: Paint,
}
struct Entry {
    owner: Weak<Recorded>,
    scale: f64,
    runs: HashMap<usize, Run>,
}
#[derive(Default)]
pub(super) struct Geometry {
    points: HashMap<NodeId, Vec<PointStream>>,
    point_scratch: Vec<[f32; 2]>,
    pub point_stats: PointStats,
    /// Runs tessellated so far, to tell new geometry from kept.
    pub tessellated: u64,
    lists: HashMap<usize, Entry>,
    /// How many of them came since those not drawn any more were let go.
    came: usize,
    tess: FillTessellator,
    letters: Letters,
    ramps: Ramps,
    pub pool: Pool,
}

#[derive(Clone, Default)]
enum Paint {
    #[default]
    Solid,
    Points(Buffer, u32, Color, Rect),
    Composite(Target, Target, Composite),
    Image(TextureId, Affine, bool),
    Ramp(Arc<TextureView>, [f32; 4], [f32; 4]),
    Layer(Target, [f32; 4], [f32; 4]),
}
#[derive(Clone, Copy)]
pub(super) enum Effect {
    Opacity(f32),
    Blur(f32),
    Shadow(f32, [f32; 2], Color),
    Blend(peniko::BlendMode),
}
impl Effect {
    /// The same effect with its device-pixel lengths under a moved view.
    fn shifted(self, shift: Affine) -> Self {
        let [a, b, c, d, ..] = shift.as_coeffs();
        let size = |s: f32| (s as f64 * stretch(shift)) as f32;
        match self {
            Effect::Blur(s) => Effect::Blur(size(s)),
            Effect::Shadow(s, [x, y], color) => {
                let (x, y) = (x as f64, y as f64);
                Effect::Shadow(
                    size(s),
                    [(a * x + c * y) as f32, (b * x + d * y) as f32],
                    color,
                )
            }
            Effect::Opacity(_) | Effect::Blend(_) => self,
        }
    }
}
/// The distinct frames drawn inside a layer, and where each is. The first is
/// the one it opened in.
fn seen(inside: &mut Vec<u32>, frames: &[Affine]) -> Vec<(u32, Affine)> {
    inside[1..].sort_unstable();
    inside.dedup();
    inside.iter().map(|&f| (f, frames[f as usize])).collect()
}
/// How `Scene::place` reused a display list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Placed {
    Exact,
    Rough,
}
/// The device-space move from one view to another, a plain translation (with
/// no rounding in its linear part) whenever only the origin differs.
fn shift(from: Affine, to: Affine) -> Option<Affine> {
    if from.as_coeffs()[..4] == to.as_coeffs()[..4] {
        return Some(Affine::translate(to.translation() - from.translation()));
    }
    (from.determinant() != 0.).then(|| to * from.inverse())
}
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Over,
    Enter,
    Leave,
    Erase,
    Mask,
}
#[derive(Clone)]
struct Draw {
    mesh: Option<Arc<Mesh>>,
    m: Affine,
    paint: Paint,
    mode: Mode,
    // Set as the list is drawn, from the frame it is in.
    frame: u32,
}
// Sibling masks and COLRv1 isolate the backdrop in an outer source-over
// group, then nest the source as its last child. Only fuse this pair.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Composite {
    SourceIn,
    SoftLight,
}
fn isolated_pair(parent: Effect, source: Effect) -> Option<Composite> {
    use peniko::{Compose, Mix};
    let (Effect::Blend(outer), Effect::Blend(inner)) = (parent, source) else {
        return None;
    };
    if outer != peniko::BlendMode::default() {
        return None;
    }
    match (inner.mix, inner.compose) {
        (Mix::Normal, Compose::SrcIn) => Some(Composite::SourceIn),
        (Mix::SoftLight, Compose::SrcOver) => Some(Composite::SoftLight),
        _ => None,
    }
}

/// What a draw covers, in device pixels.
fn extent(d: &Draw) -> Rect {
    let bounds = match &d.paint {
        Paint::Points(_, _, _, bounds) => *bounds,
        _ => d.mesh.as_ref().map_or(Rect::new(0., 0., 1., 1.), |m| m.bounds),
    };
    d.m.transform_rect_bbox(bounds)
}

/// What all of `r` that lies in some of these `areas` fits in.
fn cut(r: Rect, areas: &[Rect]) -> Rect {
    areas.iter().map(|a| r.intersect(*a)).filter(|r| r.area() > 0.).reduce(|a, b| a.union(b)).unwrap_or_default()
}

fn rect_of([x, y, w, h]: &Part) -> Rect {
    Rect::from_origin_size((*x as f64, *y as f64), (*w as f64, *h as f64))
}
/// Whether a box shows any of `d`. A clip is asked of all.
fn shows(d: &Draw, part: &Part) -> bool {
    matches!(d.mode, Mode::Enter | Mode::Leave) || extent(d).overlaps(rect_of(part).inflate(1., 1.))
}

/// What a layer of these covers, of the `areas` that are wanted.
fn composite_rect(draws: &[Draw], areas: &[Rect]) -> Rect {
    draws
        .iter()
        .filter(|d| !matches!(d.mode, Mode::Enter | Mode::Leave))
        .map(extent)
        .reduce(|a, b| a.union(b))
        .map_or(Rect::ZERO, |r| cut(r.expand(), areas))
}

/// Whether a layer's rectangle lies clear of the edges of an area drawn,
/// which would have cut it.
fn whole(r: Rect, areas: &[Rect]) -> bool {
    areas.iter().any(|area| r.x0 > area.x0 && r.y0 > area.y0 && r.x1 < area.x1 && r.y1 < area.y1)
}

/// How far an effect reaches past what is drawn in it, and where it moves it.
/// Match mesh.wgsl's last tap, with one guard pixel for linear filtering.
fn outset(effect: Effect) -> (f64, kurbo::Vec2) {
    let (sigma, [x, y]) = match effect {
        Effect::Blur(s) => (s, [0., 0.]),
        Effect::Shadow(s, offset, _) => (s, offset),
        _ => return Default::default(),
    };
    let sigma = sigma.max(0.01);
    let step = (sigma * 0.25).max(1.);
    (((3. * sigma / step).ceil() * step) as f64 + 1., kurbo::Vec2::new(x as f64, y as f64))
}

fn effect_rect(effect: Effect, draws: &[Draw], areas: &[Rect]) -> Rect {
    // Destination operators may also affect pixels outside the source.
    if matches!(effect, Effect::Blend(_)) {
        return areas.iter().copied().reduce(|a, b| a.union(b)).unwrap_or_default();
    }
    let r = composite_rect(draws, areas);
    if r.is_zero_area() {
        return r;
    }
    // Keep the unshifted horizontal pass as well as the shifted vertical one.
    let (pad, by) = outset(effect);
    let padded = r.inflate(pad, pad);
    cut(padded.union(padded + by).expand(), areas)
}

enum Op {
    /// What follows moves with this frame (`FIXED`, `PAGE`, or a moving group).
    Frame(u32),
    /// Triangles, where they go, and whose they are (`Scene::of`).
    Local(Arc<Triangles>, Affine, u32),
    Draw(Draw),
    Begin(Effect),
    End,
}
#[derive(Default)]
pub(super) struct Scene {
    ops: Vec<Op>,
    /// The item being recorded, counted from its segment's first, and the
    /// first item of a part.
    item: u32,
    base: usize,
    pan: Option<Pan>,
    // The view the ops were built for, and how far the view has moved since.
    anchor: Option<Affine>,
    shift: Affine,
    // How far each moving group has gone since its ops were built, in page
    // space, and the scale its curves were flattened for.
    groups: Vec<Affine>,
    details: Vec<f64>,
    /// How many of them its segments are in the frames of (`regroup`).
    grouped: usize,
    frame: Option<u32>,
    // Finished outermost layers, by the op that begins them.
    kept: std::collections::BTreeMap<usize, Kept>,
    // Every outermost layer, while the page is drawn finely a tile at a time.
    held: std::collections::BTreeMap<usize, Kept>,
    batches: Vec<Batch>,
    segments: Vec<Segment>,
    stack: Vec<Option<Draw>>,
    // One independent allocation per pass. Queue writes precede the
    // submission, so neither a sibling view nor a filter can alias it.
    placements: Vec<Placements>,
    // The same for the boxes drawn on their own (`render_parts`).
    parts: Vec<Placements>,
    // And for a whole draw without the bundle, which has `placements`.
    loose: Vec<Placements>,
}
// Keep the rapidly changing data together. A pan changes the translations
// at the front, leaving linear transforms, paint coordinates and stops intact.
// Consecutive draws can share both inputs independently.
type Placements = crate::retained_buffer::Words;

fn append_distinct<const N: usize>(dst: &mut Vec<f32>, row: [f32; N]) -> u64 {
    if !dst.ends_with(&row) {
        dst.extend(row);
    }
    ((dst.len() - N) * 4) as u64
}

/// The viewport's background, which nothing moves.
const FIXED: u32 = 0;
/// Everything else on the page. Moving group `k` is frame `GROUPS + k`.
pub(super) const PAGE: u32 = 1;
pub(super) const GROUPS: u32 = 2;
const FRAME_BYTES: u64 = 24;

// A bundle references one scene's placements and immutable mesh buffers.
// One affine per frame moves them.
struct Pan {
    frames: Buffer,
    stencil: bool,
    bundle: Option<Vec<(u32, RenderBundle)>>,
}
// A layer's composited pixels, drawn again wherever the view moves them.
struct Kept {
    // A shadow and its shape are two.
    draws: Vec<Draw>,
    // The frames drawn inside, and where each was.
    frames: Vec<(u32, Affine)>,
    end: usize,
    texels: u64,
    fine: u32,
}
/// An outer opacity layer drawn by one mesh (typically a fill and its
/// outline). Its draw stays in painter order until the sheet is ready.
struct Fade {
    index: usize,
    rect: Rect,
    alpha: f32,
    begin: usize,
    end: usize,
    frames: Vec<(u32, Affine)>,
}

/// Texels one scene keeps in finished layers, 64 MB.
const KEPT_TEXELS: u64 = 16 << 20;
impl Kept {
    /// The composite for another view: exact for whole-pixel pans, stretched
    /// while a rough zoom is showing scaled geometry anyway. The layer opens
    /// in `frame` now: a group that started to move took it from the page.
    fn placed(&self, frame: u32, frames: &[Affine]) -> Option<impl Iterator<Item = Draw> + '_> {
        let still = |m: Affine| {
            let [a, b, c, d, ..] = m.as_coeffs();
            (a - 1.).abs().max(b.abs()).max(c.abs()).max((d - 1.).abs()) <= 1e-9
        };
        let moved = shift(self.frames[0].1, frames[frame as usize])?;
        let [.., x, y] = moved.as_coeffs();
        let whole = |v: f64| (v - v.round()).abs() < 1e-3;
        let moved = if !still(moved) {
            // Only a rough zoom may stretch pixels. A turning group may not.
            if still(frames[PAGE as usize]) {
                return None;
            }
            moved
        } else if whole(x) && whole(y) {
            Affine::translate((x.round(), y.round()))
        } else {
            return None;
        };
        // Something inside moved on its own.
        if self.frames[1..].iter().any(|&(k, then)| {
            let (now, kept) = (frames[k as usize].as_coeffs(), (moved * then).as_coeffs());
            now.iter().zip(kept).any(|(a, b)| (a - b).abs() > 2e-3)
        }) {
            return None;
        }
        Some(self.draws.iter().map(move |draw| Draw {
            m: moved * draw.m,
            ..draw.clone()
        }))
    }
}
/// How many times larger, up to `fine`, a target of this size can be drawn.
pub(super) fn fineness(d: &Device, size: [u32; 2], fine: u32) -> u32 {
    Gather::most(d, size, fine)
}
/// How many tiles a target of this size takes.
pub(super) fn tiles(d: &Device, size: [u32; 2], fine: u32) -> u32 {
    Gather::most(d, size, fine).pow(2)
}
fn keep_layer(
    kept: &mut std::collections::BTreeMap<usize, Kept>,
    begin: usize,
    end: usize,
    frames: Vec<(u32, Affine)>,
    draws: &[Draw],
    size: Extent3d,
    fine: u32,
    most: u64,
) {
    kept.remove(&begin);
    let textures: u64 = draws
        .iter()
        .map(|d| if matches!(d.paint, Paint::Composite(..)) { 2 } else { 1 })
        .sum();
    let texels = size.width as u64 * size.height as u64 * textures;
    if most == u64::MAX || kept.values().map(|k| k.texels).sum::<u64>() + texels <= most {
        let draws = draws.to_vec();
        kept.insert(
            begin,
            Kept {
                draws,
                frames,
                end,
                texels,
                fine,
            },
        );
    }
}
/// Move segment boundaries with their items. The first segment is the
/// background and holds none.
fn splice_segments(
    segments: &mut [&mut std::ops::Range<usize>],
    old: &std::ops::Range<usize>,
    len: usize,
    open: &[usize],
) -> Option<std::ops::Range<usize>> {
    let last = segments.len().checked_sub(1).filter(|&n| n > 0)?;
    let first = segments.partition_point(|s| s.end <= old.start).min(last);
    let mut touched = first..first + 1;
    let mut start = segments[first].start;
    for (i, s) in segments.iter_mut().enumerate().skip(first) {
        if s.start < old.end {
            touched.end = i + 1;
        }
        let mut end = if s.end >= old.end {
            s.end - old.len() + len
        } else {
            s.end.min(old.start + len)
        }
        .max(start);
        // One that would end inside a layer takes the rest of it.
        while (old.start + 1..old.start + len).contains(&end) && open.contains(&(end - old.start)) {
            end += 1;
        }
        **s = start..end;
        start = end;
        if len > old.len() && touched.contains(&i) && s.len() > 4 * SEGMENT_ITEMS {
            return None;
        }
    }
    Some(touched)
}
// Consecutive page items whose layers and clips all close, so an edit can
// replace their ops and batches alone. `ops` is an end index until `pack`
// turns it into a count.
struct Segment {
    items: std::ops::Range<usize>,
    ops: usize,
    batches: usize,
    cover: Cover,
    /// Where each of its items has its triangles, once one is written over.
    places: Option<Vec<Option<Place>>>,
    /// Which of its items made way for how many since it was drawn, one edit
    /// after another. None when they went over its ends.
    edits: Option<Vec<(std::ops::Range<usize>, usize)>>,
}
impl Segment {
    fn new(items: std::ops::Range<usize>, ops: usize) -> Self {
        Self { items, ops, batches: 0, cover: Cover::default(), places: None, edits: Some(vec![]) }
    }
    /// Where the item it drew as `of` is now, if it stayed.
    fn now(&self, of: u32) -> Option<u32> {
        let mut at = of as usize;
        for (old, len) in self.edits.as_ref()? {
            if at >= old.end {
                at = at - old.len() + len;
            } else if at >= old.start {
                return None;
            }
        }
        Some(at as u32)
    }
}
/// Where the triangles of an item that has one run of them are.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    /// Its batch, and the op that draws that, from the segment's first.
    batch: usize,
    op: usize,
    source: usize,
    /// Its first vertex and index in the buffer.
    vertex: u32,
    index: u32,
    frame: u32,
    /// Whether it is in a layer that is see-through and no more.
    faded: bool,
}
/// Where a segment draws, so one out of the area being drawn is passed over.
#[derive(Default)]
struct Cover {
    /// What each frame in it holds, where its ops were built.
    boxes: Vec<(u32, Rect)>,
    /// How many corners of triangles it draws.
    corners: u64,
    /// It has layers, whose effects may spread.
    layers: bool,
    /// Something in it changes pixels it does not cover.
    all: bool,
    /// The frame it starts in. It is its own: no segment goes on in the one
    /// before it, which an edit may take away or put in another.
    first: u32,
}
impl Cover {
    fn of(ops: &[Op], mut frame: u32) -> Self {
        if let Some(Op::Frame(f)) = ops.first() {
            frame = *f;
        }
        let mut out = Self { first: frame, ..Self::default() };
        let mut depth = 0;
        for op in ops {
            match op {
                Op::Frame(f) => frame = *f,
                Op::Begin(e) => {
                    out.layers = true;
                    out.all |= depth == 0 && matches!(e, Effect::Blend(b) if b.compose != peniko::Compose::SrcOver);
                    depth += 1;
                }
                Op::End => depth -= 1,
                Op::Draw(d) if !matches!(d.mode, Mode::Enter | Mode::Leave) => {
                    let count = if let Paint::Points(_, n, ..) = d.paint { n } else { 1 };
                    out.corners += d.mesh.as_ref().map_or(6, |m| m.range.len() as u64) * count as u64;
                    let r = extent(d);
                    out.all |= !r.is_finite();
                    match out.boxes.iter_mut().find(|b| b.0 == frame) {
                        Some((_, b)) => *b = b.union(r),
                        None => out.boxes.push((frame, r)),
                    }
                }
                Op::Draw(_) | Op::Local(..) => {}
            }
        }
        out
    }
    fn meets(&self, frames: &[Affine], area: Rect) -> bool {
        self.all
            || self
                .boxes
                .iter()
                .any(|(f, r)| frames[*f as usize].transform_rect_bbox(*r).inflate(1., 1.).overlaps(area))
    }
}
/// Enough items per segment that a page keeps few draws, few enough that an
/// edit replays little.
pub(super) const SEGMENT_ITEMS: usize = 64;
// Each scene owns only its last visible sources. Slices share the original
// buffers (at most BATCH_BYTES each), never a chain of earlier batches.
#[derive(Clone)]
struct Source {
    t: Arc<Triangles>,
    m: Affine,
    /// The item it is of, from the segment's first.
    of: u32,
    /// How many vertices and indices it has place for in its buffer. One whose
    /// outline changes gets some to spare, so the next can go where it is.
    room: [u32; 2],
}
impl Source {
    fn new(t: Arc<Triangles>, m: Affine, of: u32) -> Self {
        let room = [t.vertices.len() as u32, t.indices.len() as u32];
        Self { t, m, of, room }
    }
    fn fits(&self, room: [u32; 2]) -> bool {
        self.t.vertices.len() as u32 <= room[0] && self.t.indices.len() as u32 <= room[1]
    }
    fn bytes(&self) -> usize {
        self.room[0] as usize * size_of::<Vertex>() + self.room[1] as usize * 4
    }
    fn vertices(&self) -> impl Iterator<Item = Vertex> + '_ {
        self.t.vertices.iter().map(|v| {
            let mut v = *v;
            let p = self.m * Point::new(v[0] as f64, v[1] as f64);
            v[0] = p.x as f32;
            v[1] = p.y as f32;
            v
        })
    }
    /// All its place holds, when that begins at `vertex`. What is to spare
    /// repeats a vertex, so it draws nothing and reaches nowhere else.
    fn fill(&self, vertex: u32, vertices: &mut Vec<Vertex>, indices: Option<&mut Vec<u32>>) {
        let end = vertices.len() + self.room[0] as usize;
        vertices.extend(self.vertices());
        vertices.resize(end, vertices[end - self.room[0] as usize]);
        if let Some(indices) = indices {
            let end = indices.len() + self.room[1] as usize;
            indices.extend(self.t.indices.iter().map(|i| vertex + i));
            indices.resize(end, vertex);
        }
    }
}
/// A change in place. A missing mesh keeps its triangles, and opacity
/// belongs to the layer immediately around this mesh, if any.
pub(super) struct Overwrite {
    pub transform: Affine,
    pub triangles: Option<Arc<Triangles>>,
    pub opacity: Option<f32>,
}

struct Batch {
    sources: Vec<Source>,
    mesh: Arc<Mesh>,
    /// Its first vertex in the buffer, which it may share.
    vertex: u32,
}

fn source_bytes(t: &Triangles) -> usize {
    t.vertices.len() * size_of::<Vertex>() + t.indices.len() * 4
}

// The old batches hold strong references for the lifetime of this lookup.
// Equal occurrences are interchangeable, even under different stencil state.
type SourceKey = (*const Triangles, [u64; 6]);
fn source_key(s: &Source) -> SourceKey {
    (
        Arc::as_ptr(&s.t),
        s.m.as_coeffs().map(|x| if x == 0. { 0 } else { x.to_bits() }),
    )
}

// Link duplicate occurrences in paint order so an unchanged repeated run
// stays a single draw. No per-key allocation for the common unique case.
#[derive(Default)]
struct Locations {
    head: HashMap<SourceKey, usize>,
    entries: Vec<((usize, u32), [u32; 2], Option<usize>)>,
}
impl Locations {
    fn of(old: &[Batch]) -> Self {
        let mut lookup = Self::default();
        for (i, batch) in old.iter().enumerate().rev() {
            lookup.prepend(i, batch.mesh.range.end, &batch.sources);
        }
        lookup
    }
    fn prepend(&mut self, batch: usize, mut end: u32, sources: &[Source]) {
        for source in sources.iter().rev() {
            end -= source.room[1];
            let next = self.head.insert(source_key(source), self.entries.len());
            self.entries.push(((batch, end), source.room, next));
        }
    }
    /// Where a source is, which then has the room it has there.
    fn take(&mut self, source: &mut Source) -> Option<(usize, u32)> {
        let head = self.head.get_mut(&source_key(source))?;
        let (location, room, next) = self.entries[*head];
        source.room = room;
        // Each place is one occurrence's: what is written there is its own.
        match next {
            Some(next) => *head = next,
            None => drop(self.head.remove(&source_key(source))),
        }
        Some(location)
    }
}

#[derive(Debug, PartialEq)]
struct Piece {
    len: usize,
    bytes: usize,
    // Old batch and absolute first index, or fresh geometry.
    reuse: Option<(usize, u32)>,
}

fn pieces(sources: &mut [Source], old: &mut Locations) -> Vec<Piece> {
    let mut out = Vec::<Piece>::new();
    let mut total = 0;
    let mut next = None;
    for source in sources {
        let hit = old.take(source);
        let bytes = source.bytes();
        if let Some(last) = out.last_mut()
            && hit == next
            && last.bytes + bytes <= BATCH_BYTES
        {
            last.len += 1;
            last.bytes += bytes;
        } else {
            out.push(Piece {
                len: 1,
                bytes,
                reuse: hit,
            });
        }
        total += bytes;
        next = hit.map(|(batch, first)| (batch, first + source.room[1]));
    }
    // Repeated insertions or interleaved animation can fragment a solid run.
    // Compact that run in paint order, allowing a few splits for sparse edits.
    // Greedy packing uses at most twice the byte lower bound.
    if out.len() > 2 * total.div_ceil(BATCH_BYTES) + 4 {
        // Keep a dominant slice intact. Sliding a window by one item
        // should compact its short tail without re-uploading the prefix.
        let mut compact = Vec::<Piece>::new();
        for piece in out {
            if let Some(last) = compact.last_mut()
                && last.bytes + piece.bytes <= BATCH_BYTES
                && !(last.reuse.is_some() && last.bytes > total / 2)
                && !(piece.reuse.is_some() && piece.bytes > total / 2)
            {
                last.len += piece.len;
                last.bytes += piece.bytes;
                last.reuse = None;
            } else {
                compact.push(piece);
            }
        }
        return compact;
    }
    out
}

impl Batch {
    fn slice(&self, first: u32, sources: &[Source]) -> (Arc<Mesh>, u32) {
        if sources.len() == self.sources.len() {
            return (self.mesh.clone(), self.vertex);
        }
        let (mut at, mut vertex) = (self.mesh.range.start, self.vertex);
        for s in self.sources.iter().take_while(|s| (at < first).then(|| at += s.room[1]).is_some()) {
            vertex += s.room[0];
        }
        let count = sources.iter().map(|s| s.room[1]).sum::<u32>();
        // Isolated filters need tight bounds even after hiding an occurrence.
        let bounds = vertex_bounds(sources.iter().flat_map(Source::vertices));
        let mesh = Mesh { buffer: self.mesh.buffer.clone(), split: self.mesh.split, range: first..first + count, bounds };
        (Arc::new(mesh), vertex)
    }
}

fn pack_run(
    gpu: Gpu,
    ops: Vec<Op>,
    translation: kurbo::Vec2,
    old: &[Batch],
    lookup: &mut Locations,
    // What each item had place for, where an edit draws a segment again.
    rooms: &HashMap<u32, [u32; 2]>,
) -> (Vec<Op>, Vec<Batch>, usize) {
    // A document edit following a pan must not relocate every block.
    let camera = Affine::translate(translation);
    let local = Affine::translate(-translation);
    let mut packed = Vec::new();
    let mut batches = Vec::new();
    // Independent leaves repeat their enclosing clips. Adjacent identical
    // stencil leave/enter pairs cancel, including nested rectangles.
    let mut ordered = Vec::with_capacity(ops.len());
    for op in ops {
        if let (Some(Op::Draw(a)), Op::Draw(b)) = (ordered.last(), &op)
            && a.mode == Mode::Leave
            && b.mode == Mode::Enter
            && a.m == b.m
            && match (&a.mesh, &b.mesh) {
                (None, None) => true,
                (Some(x), Some(y)) => Arc::ptr_eq(x, y),
                _ => false,
            }
        {
            ordered.pop();
        } else {
            ordered.push(op);
        }
    }
    let mut ops = ordered.into_iter().peekable();
    let mut uploads = 0;
    while let Some(op) = ops.next() {
        let Op::Local(t, m, of) = op else {
            packed.push(op);
            continue;
        };
        let mut run = vec![Source::new(t, local * m, of)];
        while let Some(Op::Local(t, m, of)) = ops.next_if(|op| matches!(op, Op::Local(..))) {
            run.push(Source::new(t, local * m, of));
        }
        for s in &mut run {
            match rooms.get(&s.of) {
                Some(&room) if s.fits(room) => s.room = room,
                // Whole triangles, or those after them would be of other corners.
                Some(_) => s.room = s.room.map(|n| (n + n / 2).next_multiple_of(3)),
                None => {}
            }
        }
        let plan = pieces(&mut run, lookup);
        let mut run = run.into_iter();
        for piece in plan {
            let sources: Vec<_> = run.by_ref().take(piece.len).collect();
            let (mesh, vertex) = if let Some((i, first)) = piece.reuse {
                old[i].slice(first, &sources)
            } else {
                let mut combined = Triangles::new();
                for source in &sources {
                    let base = combined.vertices.len() as u32;
                    source.fill(base, &mut combined.vertices, Some(&mut combined.indices));
                }
                uploads += piece.bytes;
                (upload(gpu, &combined).unwrap(), 0)
            };
            packed.push(Op::Draw(Draw {
                mesh: Some(mesh.clone()),
                m: camera,
                paint: Paint::Solid,
                mode: Mode::Over,
                frame: PAGE,
            }));
            batches.push(Batch { sources, mesh, vertex });
        }
    }
    (packed, batches, uploads)
}

impl Scene {
    /// Record what follows into a frame. A scene that uses frames names one
    /// before its first item, since a patched part keeps no memory of others.
    pub fn frame(&mut self, frame: u32) {
        if self.frame != Some(frame) {
            self.frame = Some(frame);
            self.ops.push(Op::Frame(frame));
        }
    }
    /// Where the page's moving groups are now. Call `place` to show it.
    pub fn carry(&mut self, groups: impl Iterator<Item = Affine>) {
        let had = self.groups.len();
        self.groups.clear();
        self.groups.extend(groups);
        // `retain` makes room for more.
        if self.groups.len() > had {
            self.pan = None;
        }
        for m in &self.groups[self.details.len().min(self.groups.len())..] {
            self.details.push(stretch(*m));
        }
    }
    /// How far the most enlarged group is past the scale its curves suit.
    pub fn strain(&self) -> f64 {
        let ratio = |(m, detail): (&Affine, &f64)| stretch(*m) / detail;
        self.groups.iter().zip(&self.details).map(ratio).fold(1., f64::max)
    }
    /// An empty scene for part of this one.
    pub fn part(&self, first: usize) -> Scene {
        Scene {
            base: first,
            details: self.details.clone(),
            ..Default::default()
        }
    }
    /// What is recorded next is page item `i`'s.
    pub fn of(&mut self, i: usize) {
        self.item = (i - self.segments.last().map_or(self.base, |s| s.items.end)) as u32;
    }
    /// The extra scale of the frame being recorded.
    fn detail(&self) -> f64 {
        self.detail_of(self.frame.unwrap_or(PAGE))
    }
    fn detail_of(&self, frame: u32) -> f64 {
        frame.checked_sub(GROUPS).and_then(|g| self.details.get(g as usize)).copied().unwrap_or(1.)
    }
    /// How far the effects round anything on the page can spread it, in all.
    pub(super) fn reach(&self) -> f64 {
        let frames = self.frames();
        let (mut open, mut most) = (vec![0.], 0f64);
        let mut start = 0;
        for s in &self.segments {
            let ops = &self.ops[start..start + s.ops];
            start += s.ops;
            let mut frame = s.cover.first;
            for op in if s.cover.layers { ops } else { &[] } {
                match op {
                    Op::Frame(f) => frame = *f,
                    Op::Begin(e) => {
                        let (pad, by) = outset(e.shifted(frames[frame as usize]));
                        open.push(open.last().unwrap() + pad + by.hypot());
                        most = most.max(*open.last().unwrap());
                    }
                    Op::End => drop(open.pop()),
                    _ => {}
                }
            }
        }
        most
    }
    /// Device-space matrices from where ops were built to where they show.
    fn frames(&self) -> Vec<Affine> {
        let mut out = vec![Affine::IDENTITY, self.shift];
        if let Some(anchor) = self.anchor {
            let back = anchor.inverse();
            out.extend(self.groups.iter().map(|m| self.shift * anchor * *m * back));
        }
        out
    }
    fn write_frames(&self, q: &Queue) {
        if let Some(pan) = &self.pan {
            let words: Vec<f32> = self
                .frames()
                .iter()
                .flat_map(|m| m.as_coeffs().map(|v| v as f32))
                .collect();
            q.write_buffer(&pan.frames, 0, bytemuck::cast_slice(&words));
        }
    }
    /// Whether a view this large shows most of what is kept, so that replaying
    /// it all costs less than picking out what is seen.
    fn mostly_seen(&self, [w, h]: [u32; 2]) -> bool {
        let (frames, view) = (self.frames(), Rect::new(0., 0., w as f64, h as f64));
        let (mut seen, mut all) = (0, 0);
        for s in &self.segments {
            all += s.cover.corners;
            seen += if s.cover.meets(&frames, view) { s.cover.corners } else { 0 };
        }
        seen * 2 >= all
    }
    pub fn has_bundle(&self) -> bool {
        self.pan.as_ref().is_some_and(|p| p.bundle.is_some())
    }
    /// A place where an edit may split the page: before item `end`, with every
    /// earlier layer and clip closed. `last` closes the page whatever its size.
    pub fn cut(&mut self, end: usize, last: bool) {
        let first = self.segments.last().map_or(0, |s| s.items.end);
        if self.stack.is_empty() && (last || end - first >= SEGMENT_ITEMS) {
            self.segments.push(Segment::new(first..end, self.ops.len()));
        }
    }
    pub fn pack(&mut self, gpu: Gpu, translation: kurbo::Vec2) -> usize {
        let old = std::mem::take(&mut self.batches);
        let mut lookup = Locations::of(&old);
        let ops = std::mem::take(&mut self.ops);
        if self.segments.last().is_none_or(|s| s.ops < ops.len()) {
            self.segments.push(Segment::new(0..0, ops.len()));
        }
        let mut ops = ops.into_iter();
        let mut start = 0;
        let mut uploads = 0;
        let mut frame = PAGE;
        for segment in &mut self.segments {
            let end = std::mem::replace(&mut segment.ops, 0);
            let run = ops.by_ref().take(end - start).collect();
            start = end;
            let (packed, batches, bytes) = pack_run(gpu, run, translation, &old, &mut lookup, &HashMap::default());
            segment.ops = packed.len();
            segment.batches = batches.len();
            segment.cover = Cover::of(&packed, frame);
            // A page recorded in one go names a frame only where it changes.
            frame = packed.iter().rev().find_map(|op| if let Op::Frame(f) = op { Some(*f) } else { None }).unwrap_or(frame);
            self.ops.extend(packed);
            self.batches.extend(batches);
            uploads += bytes;
        }
        uploads
    }
    /// The segment that draws an item.
    pub fn segment_at(&self, item: usize) -> usize {
        self.segments.partition_point(|s| s.items.end <= item)
    }
    /// The segments drawing `items`, when the kept list can be patched.
    pub fn segments_of(&self, items: &[usize]) -> Option<std::collections::BTreeSet<usize>> {
        self.anchor?;
        if self.segments.len() < 2 {
            return None;
        }
        let segment = |&item: &usize| {
            let i = self.segment_at(item);
            (i < self.segments.len()).then_some(i)
        };
        items.iter().map(segment).collect()
    }
    /// Follow an edit that put `len` items where `old` were, and return the
    /// segments to draw again. `open` counts the new items after which a layer
    /// is still open: a segment that would end inside takes the rest of it.
    /// None when one would grow too large.
    pub fn splice(
        &mut self,
        old: &std::ops::Range<usize>,
        len: usize,
        open: &[usize],
    ) -> Option<std::ops::Range<usize>> {
        self.anchor?;
        let starts: Vec<_> = self.segments.iter().map(|s| s.items.start).collect();
        let mut items: Vec<_> = self.segments.iter_mut().map(|s| &mut s.items).collect();
        let touched = splice_segments(&mut items, old, len, open)?;
        for i in touched.clone() {
            let (s, start) = (&mut self.segments[i], starts[i]);
            match &mut s.edits {
                Some(e) if touched.len() == 1 => e.push((old.start - start..old.end - start, len)),
                edits => *edits = None,
            }
        }
        Some(touched)
    }
    /// The items a segment draws.
    pub fn segment(&self, index: usize) -> std::ops::Range<usize> {
        self.segments[index].items.clone()
    }
    /// The view this list was built for, which a patch must be built for too.
    pub fn anchor(&self) -> Option<Affine> {
        self.anchor
    }
    /// Whether every layer and clip begun so far has closed.
    pub fn closed(&self) -> bool {
        self.stack.is_empty()
    }
    /// Add the page's next `items` to a kept list. Call `retain` afterwards.
    pub fn append(&mut self, gpu: Gpu, items: std::ops::Range<usize>, fresh: Scene) -> usize {
        self.segments.push(Segment::new(items, 0));
        self.replace(gpu, self.segments.len() - 1, fresh)
    }
    /// Replace one segment with newly recorded ops. Call `retain` afterwards.
    pub fn replace(&mut self, gpu: Gpu, index: usize, fresh: Scene) -> usize {
        let translation = self.anchor.expect("kept list").translation();
        let before = &self.segments[..index];
        let first = before.iter().map(|s| s.ops).sum::<usize>();
        let batch = before.iter().map(|s| s.batches).sum::<usize>();
        let segment = &mut self.segments[index];
        let old: Vec<_> = self
            .batches
            .splice(batch..batch + segment.batches, [])
            .collect();
        let mut lookup = Locations::of(&old);
        let rooms = old.iter().flat_map(|b| &b.sources).filter_map(|s| Some((segment.now(s.of)?, s.room))).collect();
        let (ops, batches, bytes) = pack_run(gpu, fresh.ops, translation, &old, &mut lookup, &rooms);
        let range = first..first + segment.ops;
        // Layers never cross segments, so later ones only change index.
        for layers in [&mut self.kept, &mut self.held] {
            for (at, mut layer) in std::mem::take(layers) {
                if at >= range.end {
                    layer.end = layer.end - range.len() + ops.len();
                    layers.insert(at - range.len() + ops.len(), layer);
                } else if at < range.start {
                    layers.insert(at, layer);
                }
            }
        }
        segment.ops = ops.len();
        segment.batches = batches.len();
        segment.cover = Cover::of(&ops, PAGE);
        segment.places = None;
        segment.edits = Some(vec![]);
        self.ops.splice(range, ops);
        self.batches.splice(batch..batch, batches);
        bytes
    }
    /// `count` groups move, and `frame` says which an item is in. A segment
    /// that is drawn in one frame goes on in the one its items are in now, as
    /// it is. One in which a group starts or ends is drawn again by the caller.
    pub fn regroup(&mut self, count: usize, frame: impl Fn(usize) -> u32) {
        if std::mem::replace(&mut self.grouped, count) == count {
            return;
        }
        let mut end = 0;
        for s in &mut self.segments {
            let range = end..end + s.ops;
            end = range.end;
            let ops = &mut self.ops[range.clone()];
            if s.items.is_empty() || ops.iter().skip(1).any(|op| matches!(op, Op::Frame(_))) {
                continue;
            }
            let new = frame(s.items.start);
            if new == s.cover.first {
                continue;
            }
            if let Some(Op::Frame(f)) = ops.first_mut() {
                *f = new;
            }
            s.cover = Cover::of(ops, new);
            s.places = None;
            for layers in [&mut self.kept, &mut self.held] {
                layers.retain(|at, _| !range.contains(at));
            }
        }
    }
    /// Where the items of segment `index` that have one run of triangles have
    /// them. Its first op and batch are `op` and `batch`.
    fn places(&self, index: usize, op: usize, batch: usize) -> Vec<Option<Place>> {
        let s = &self.segments[index];
        let mut out: Vec<Option<Place>> = vec![None; s.items.len()];
        let mut twice = vec![];
        let mut frame = s.cover.first;
        let mut batches = self.batches[batch..batch + s.batches].iter().enumerate().peekable();
        // The layers it is in, and how many of them do more than let through.
        let mut layers: Vec<bool> = vec![];
        for (at, op) in self.ops[op..op + s.ops].iter().enumerate() {
            match op {
                Op::Frame(f) => frame = *f,
                Op::Begin(e) => layers.push(matches!(e, Effect::Opacity(_))),
                Op::End => drop(layers.pop()),
                Op::Draw(d) => {
                    let mine = |(_, b): &(usize, &Batch)| d.mesh.as_ref().is_some_and(|m| Arc::ptr_eq(m, &b.mesh));
                    let Some((k, b)) = batches.next_if(mine) else { continue };
                    // An effect needs to know exactly how far what is in it reaches.
                    if layers.contains(&false) {
                        continue;
                    }
                    let faded = !layers.is_empty();
                    let (mut vertex, mut index) = (b.vertex, b.mesh.range.start);
                    for (source, s) in b.sources.iter().enumerate() {
                        if let Some(p) = out.get_mut(s.of as usize) {
                            if p.replace(Place { batch: k, op: at, source, vertex, index, frame, faded }).is_some() {
                                twice.push(s.of as usize);
                            }
                        }
                        vertex += s.room[0];
                        index += s.room[1];
                    }
                }
                _ => {}
            }
        }
        twice.into_iter().for_each(|i| out[i] = None);
        out
    }

    /// Write items' new triangles over their old ones, where there is room for
    /// them: nothing else is packed, uploaded or recorded again. What could
    /// not be is returned, and how much was sent. Without triangles, an item
    /// has those it had, elsewhere.
    pub fn overwrite(&mut self, q: &Queue, items: Vec<(usize, Option<Overwrite>)>) -> (Vec<usize>, usize) {
        let failed = |items: &[(usize, _)]| items.iter().map(|i: &(usize, _)| i.0).collect();
        let Some(local) = self.anchor.map(|a| Affine::translate(-a.translation())) else { return (failed(&items), 0) };
        let (mut left, mut sent) = (vec![], 0);
        // By batch: the sources that changed, and whether how they join did.
        let mut touched = std::collections::BTreeMap::<usize, Vec<(Place, bool)>>::new();
        let mut at = (0, 0, 0);
        for (item, new) in items {
            while self.segments.get(at.0).is_some_and(|s| s.items.end <= item) {
                at = (at.0 + 1, at.1 + self.segments[at.0].ops, at.2 + self.segments[at.0].batches);
            }
            let (index, op, batch) = at;
            let Some(Overwrite { transform: m, triangles: t, opacity }) = new.filter(|_| index < self.segments.len()) else {
                left.push(item);
                continue;
            };
            if self.segments[index].places.is_none() {
                self.segments[index].places = Some(self.places(index, op, batch));
            }
            let s = &mut self.segments[index];
            let place = s.places.as_ref().and_then(|p| p.get(item - s.items.start).copied().flatten());
            let Some(p) = place else {
                left.push(item);
                continue;
            };
            let b = &mut self.batches[batch + p.batch];
            let old = &mut b.sources[p.source];
            let m = local * m;
            // Curves are cut finer once they are drawn larger.
            let fine = |m| stretch(m).max(1e-9).log2().ceil();
            let same = || (fine(m) <= fine(old.m)).then(|| old.t.clone());
            let Some(new) = t.or_else(same).map(|t| Source { t, m, of: old.of, room: old.room }).filter(|s| s.fits(old.room)) else {
                left.push(item);
                continue;
            };
            // Only change a layer around this draw alone. An enclosing group
            // has its own opacity, even when it happens to have one child.
            if let Some(alpha) = opacity {
                let at = op + p.op;
                let Some([Op::Begin(Effect::Opacity(a)), Op::Draw(_), Op::End]) =
                    self.ops.get_mut(at.saturating_sub(1)..at + 2)
                else {
                    left.push(item);
                    continue;
                };
                *a = alpha;
            }
            if p.faded {
                // The pixels of its layer are to be made again.
                // Only outer layers are kept, so at most one encloses it.
                let at = op + p.op;
                for layers in [&mut self.kept, &mut self.held] {
                    if let Some((&start, k)) = layers.range(..=at).next_back() && at <= k.end {
                        layers.remove(&start);
                    }
                }
            }
            if old.m == m && Arc::ptr_eq(&old.t, &new.t) {
                continue;
            }
            let joins = !Arc::ptr_eq(&old.t, &new.t) && old.t.indices != new.t.indices;
            *old = new;
            let r = vertex_bounds(old.vertices());
            // A layer's viewport sets the rounding of its sample positions.
            // Keep a single faded shape as tight as a fresh one after a move.
            let bounds = if p.faded && b.sources.len() == 1 { r } else { b.mesh.bounds.union(r) };
            if bounds != b.mesh.bounds {
                let old = &b.mesh;
                b.mesh = Arc::new(Mesh { buffer: old.buffer.clone(), split: old.split, range: old.range.clone(), bounds });
                if let Op::Draw(d) = &mut self.ops[op + p.op] {
                    d.mesh = Some(b.mesh.clone());
                    let r = extent(d);
                    s.cover.boxes.iter_mut().filter(|b| b.0 == p.frame).for_each(|b| b.1 = b.1.union(r));
                }
            }
            touched.entry(batch + p.batch).or_default().push((p, joins));
        }
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for (batch, mut sources) in touched {
            sources.sort_unstable_by_key(|s| s.0.source);
            let b = &self.batches[batch];
            // Join only adjacent edits. Positions can change together even
            // when only some of their triangle indices need replacing.
            for run in sources.chunk_by(|a, b| b.0.source == a.0.source + 1) {
                vertices.clear();
                let mut index = 0;
                for (i, &(p, joins)) in run.iter().enumerate() {
                    if indices.is_empty() {
                        index = p.index;
                    }
                    b.sources[p.source].fill(p.vertex, &mut vertices, joins.then_some(&mut indices));
                    if joins && !run.get(i + 1).is_some_and(|s| s.1) {
                        q.write_buffer(&b.mesh.buffer, b.mesh.split + index as u64 * 4, bytemuck::cast_slice(&indices));
                        sent += size_of_val(&indices[..]);
                        indices.clear();
                    }
                }
                let offset = run[0].0.vertex as u64 * size_of::<Vertex>() as u64;
                q.write_buffer(&b.mesh.buffer, offset, bytemuck::cast_slice(&vertices));
                sent += size_of_val(&vertices[..]);
            }
        }
        (left, sent)
    }

    pub fn draw_count(&self) -> usize {
        self.ops
            .iter()
            .filter(|op| matches!(op, Op::Draw(_)))
            .count()
    }

    /// Keep this display list for later views of the same content (`place`).
    /// The first op is the viewport's background, which never moves.
    pub fn retain(&mut self, d: &Device, q: &Queue, view: Affine) {
        self.anchor = Some(view);
        // Isolated layer extents depend on the viewport, so only a flat page
        // becomes a bundle. Stencil references are pass state: split at
        // depth boundaries during recording. An edit can add the first layer.
        self.pan = None;
        if self.ops.len() > 1 && self.ops.iter().all(|op| matches!(op, Op::Draw(_) | Op::Frame(_))) {
            self.pan = Some(Pan {
                stencil: self
                    .ops
                    .iter()
                    .any(|op| matches!(op,Op::Draw(draw) if draw.mode!=Mode::Over)),
                bundle: None,
                frames: d.create_buffer(&BufferDescriptor {
                    label: Some("Iron page frames"),
                    size: FRAME_BYTES * (GROUPS as u64 + self.groups.len() as u64),
                    usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
            });
            self.write_frames(q);
        }
    }
    /// Show the kept display list at another view without visiting the page.
    /// A pan is exact. A zoom, only when `rough`, scales geometry whose curves
    /// were flattened for the old scale: rebuild once the zoom settles.
    pub fn place(&mut self, q: &Queue, view: Affine, rough: bool) -> Option<Placed> {
        let shift = shift(self.anchor?, view)?;
        if shift.as_coeffs()[..4] == [1., 0., 0., 1.] {
            // With no moving groups, only a camera move changes these words.
            if self.groups.is_empty() && self.shift == shift {
                return Some(Placed::Exact);
            }
            self.shift = shift;
            self.write_frames(q);
            return Some(Placed::Exact);
        }
        // Point markers were uploaded at their screen scale.
        let points = |op: &Op| matches!(op, Op::Draw(d) if matches!(d.paint, Paint::Points(..)));
        if !rough || !(0.5..=2.).contains(&stretch(shift)) || self.ops.iter().any(points) {
            return None;
        }
        self.shift = shift;
        self.write_frames(q);
        Some(Placed::Rough)
    }
    pub fn reset(&mut self) {
        self.pan = None;
        self.anchor = None;
        self.shift = Affine::IDENTITY;
        self.groups.clear();
        self.details.clear();
        self.grouped = 0;
        self.frame = None;
        self.kept.clear();
        // A finer picture may have been under way, tile by tile.
        self.held.clear();
        self.ops.clear();
        self.segments.clear();
        self.stack.clear();
    }
    pub fn begin(&mut self, e: Effect) {
        self.ops.push(Op::Begin(e));
        self.stack.push(None);
    }
    pub fn pop(&mut self) {
        match self.stack.pop().expect("balanced display list") {
            Some(mut draw) => {
                draw.mode = Mode::Leave;
                self.ops.push(Op::Draw(draw));
            }
            None => self.ops.push(Op::End),
        }
    }
    fn clip(&mut self, mesh: Option<Arc<Mesh>>, m: Affine) {
        // A degenerate unit quad advances the stencil reference without
        // covering any samples when tessellation produced an empty path.
        let transform = if mesh.is_none() { Affine::scale(0.) } else { m };
        self.push_clip(mesh, transform);
    }
    fn push_clip(&mut self, mesh: Option<Arc<Mesh>>, m: Affine) {
        let draw = Draw {
            mesh,
            m,
            paint: Paint::Solid,
            mode: Mode::Enter,
            frame: PAGE,
        };
        self.stack.push(Some(draw.clone()));
        self.ops.push(Op::Draw(draw));
    }
    pub fn image(
        &mut self,
        id: TextureId,
        m: Affine,
        r: Rect,
        source: Affine,
        nearest: bool,
        erase: bool,
    ) {
        let quad = Affine::translate(r.origin().to_vec2())
            * Affine::scale_non_uniform(r.width(), r.height());
        self.ops.push(Op::Draw(Draw {
            mesh: None,
            m: m * quad,
            paint: if erase {
                Paint::Solid
            } else {
                Paint::Image(id, source * quad, nearest)
            },
            mode: if erase { Mode::Erase } else { Mode::Over },
            frame: PAGE,
        }));
    }
}

/// What an item draws, when it is of plain colours alone, and how much a layer
/// round all of it lets through.
pub(super) fn plain(cmds: &[DrawCmd]) -> Option<(Option<f32>, &[DrawCmd])> {
    let solid = |c: &DrawCmd| matches!(c, DrawCmd::Fill { brush: Brush::Solid(_), .. } | DrawCmd::Stroke { brush: Brush::Solid(_), .. });
    let (seen, inside) = match cmds {
        [DrawCmd::PushOpacity { opacity, .. }, inside @ .., DrawCmd::PopLayer] => (Some(*opacity), inside),
        all => (None, all),
    };
    inside.iter().all(solid).then_some((seen, inside))
}
impl Geometry {
    #[cfg(all(feature = "mesh-bench", not(target_arch = "wasm32")))]
    pub fn gradient_widths(&self) -> Vec<u32> {
        let mut widths: Vec<_> = self
            .ramps
            .values()
            .filter_map(Weak::upgrade)
            .map(|v| v.texture().width())
            .collect();
        widths.sort_unstable();
        widths
    }

    /// Let go of what is not drawn any more, called once after encoding all
    /// views, before their common submission. What is kept of the items is
    /// looked through once half of it is new, so each that comes pays for two.
    pub fn collect(&mut self) {
        self.points.retain(|_, streams| {
            streams.retain_mut(|s| {
                s.used = false;
                s.owner.strong_count() > 0
            });
            !streams.is_empty()
        });
        if self.came * 2 > self.lists.len() || self.lists.is_empty() {
            self.came = 0;
            self.lists.retain(|_, e| e.owner.strong_count() > 0);
            self.ramps.retain(|_, v| v.strong_count() > 0);
        }
    }
    /// All an item draws, when that is triangles of plain colours (`plain`).
    pub fn plain(&mut self, scene: &Scene, frame: u32, list: &Recorded, base: Affine) -> Option<Arc<Triangles>> {
        let scale = (stretch(base) * scene.detail_of(frame)).max(1.).log2().ceil().exp2();
        let mut t = Triangles::new();
        for cmd in plain(list.cmds())?.1 {
            let (shape, transform, style, rule, color) = match cmd {
                DrawCmd::Fill { shape, transform, brush: Brush::Solid(c), fill_rule } => (shape, *transform, None, *fill_rule, *c),
                DrawCmd::Stroke { shape, transform, brush: Brush::Solid(c), style } if !matches!(shape, Shape::Series(_)) => (shape, *transform, Some(style), Fill::NonZero, *c),
                _ => return None,
            };
            fill(&mut t, &mut self.tess, &mut self.letters, shape, style, rule, transform, color, scale);
        }
        (!t.indices.is_empty() && source_bytes(&t) <= ITEM_BYTES).then(|| Arc::new(tight(t)))
    }

    pub fn run_item(
        &mut self,
        d: &Device,
        q: &Queue,
        scene: &mut Scene,
        list: &Arc<Recorded>,
        start: usize,
        base: Affine,
        owner: Option<NodeId>,
    ) -> usize {
        if let Some(id) = owner
            && let DrawCmd::Stroke {
                shape: Shape::Series(s),
                transform,
                style,
                brush: Brush::Solid(color),
            } = &list.cmds()[start]
            && s.dots
            && !s.x.is_empty()
            && s.x.len() == s.y.len()
            && s.x.len() <= 100_000
            && style.dash_pattern.is_empty()
        {
            // Never overwrite a buffer already referenced by a sibling view.
            // The same revision can be drawn repeatedly under different clips.
            let streams = self.points.entry(id).or_default();
            let slot = streams
                .iter()
                .position(|v| v.source.as_ref() == Some(s))
                .or_else(|| streams.iter().position(|v| !v.used))
                .unwrap_or_else(|| {
                    streams.push(PointStream::default());
                    streams.len() - 1
                });
            let stream = &mut streams[slot];
            if stream.publish(d, q, s, &mut self.point_stats, &mut self.point_scratch) {
                stream.owner = Arc::downgrade(list);
                let m = base * *transform;
                let scale = (stretch(m) * scene.detail()).max(1.).log2().ceil().exp2();
                if stream
                    .marker
                    .as_ref()
                    .is_none_or(|(old, quality, _)| old != style || *quality < scale)
                {
                    // Series::segment uses the same short stroke for an isolated sample.
                    let mut t = Triangles::new();
                    let line = kurbo::Line::new((0., 0.), (0.01, 0.));
                    fill(
                        &mut t,
                        &mut self.tess,
                        &mut self.letters,
                        &Shape::Line(line),
                        Some(style),
                        Fill::NonZero,
                        Affine::IDENTITY,
                        Color::WHITE,
                        scale,
                    );
                    stream.marker = upload((d, q, &self.pool), &t).map(|mesh| (style.clone(), scale, mesh));
                }
                if let Some((_, _, mesh)) = &stream.marker {
                    let count = stream.positions.len();
                    let buffer = stream.buffer.as_ref().unwrap().clone();
                    scene.ops.push(Op::Draw(Draw {
                        mesh: Some(mesh.clone()),
                        paint: Paint::Points(
                            buffer,
                            count as u32,
                            *color,
                            s.bounds.inflate(style.width, style.width),
                        ),
                        m,
                        mode: Mode::Over,
                        frame: PAGE,
                    }));
                    self.point_stats.draws += 1;
                    self.point_stats.instances += count as u64;
                }
                return start + 1;
            }
        }
        self.record_run(d, q, scene, list, start, base, owner.is_some())
    }

    pub fn run(
        &mut self,
        d: &Device,
        q: &Queue,
        scene: &mut Scene,
        list: &Arc<Recorded>,
        start: usize,
        base: Affine,
    ) -> usize {
        self.record_run(d, q, scene, list, start, base, false)
    }

    fn record_run(
        &mut self,
        d: &Device,
        q: &Queue,
        scene: &mut Scene,
        list: &Arc<Recorded>,
        start: usize,
        base: Affine,
        batch: bool,
    ) -> usize {
        if let DrawCmd::PushClip {
            transform,
            shape: Shape::Rect(r),
        } = &list.cmds()[start]
        {
            let m = base
                * *transform
                * Affine::translate(r.origin().to_vec2())
                * Affine::scale_non_uniform(r.width(), r.height());
            scene.push_clip(None, m);
            return start + 1;
        }
        let key = Arc::as_ptr(list) as usize;
        let scale = (stretch(base) * scene.detail()).max(1.).log2().ceil().exp2();
        let entry = self.lists.entry(key).or_insert_with(|| {
            self.came += 1;
            Entry { owner: Arc::downgrade(list), scale, runs: Default::default() }
        });
        if scale > entry.scale {
            entry.scale = scale;
            entry.runs.clear();
        }
        let is_clip = matches!(list.cmds()[start], DrawCmd::PushClip { .. });
        let run = entry.runs.entry(start).or_insert_with(|| {
            self.tessellated += 1;
            let mut t = Triangles::new();
            let mut paint = Paint::Solid;
            let mut end = start;
            for cmd in &list.cmds()[start..] {
                let (shape, transform, style, rule, brush) = match cmd {
                    DrawCmd::Fill {
                        shape,
                        transform,
                        brush,
                        fill_rule,
                    } => (shape, *transform, None, *fill_rule, brush),
                    DrawCmd::Stroke {
                        shape,
                        transform,
                        brush,
                        style,
                    } if end == start || !matches!(shape, Shape::Series(_)) => {
                        (shape, *transform, Some(style), Fill::NonZero, brush)
                    }
                    DrawCmd::PushClip { shape, transform } if end == start => (
                        shape,
                        *transform,
                        None,
                        Fill::NonZero,
                        &Brush::Solid(Color::WHITE),
                    ),
                    DrawCmd::BlurredRect {
                        rect,
                        radius,
                        color,
                        transform,
                        ..
                    } if end == start => {
                        fill(
                            &mut t,
                            &mut self.tess,
                            &mut self.letters,
                            &Shape::RoundedRect(rect.to_rounded_rect(*radius)),
                            None,
                            Fill::NonZero,
                            *transform,
                            *color,
                            scale,
                        );
                        end += 1;
                        break;
                    }
                    _ => break,
                };
                let color = match brush {
                    Brush::Solid(c) => *c,
                    Brush::Gradient(g) if end == start => {
                        paint = ramp(d, q, g, &mut self.ramps);
                        Color::WHITE
                    }
                    _ => break,
                };
                fill(
                    &mut t,
                    &mut self.tess,
                    &mut self.letters,
                    shape,
                    style,
                    rule,
                    transform,
                    color,
                    scale,
                );
                end += 1;
                if is_clip || !matches!(paint, Paint::Solid) {
                    break;
                }
            }
            assert!(end > start);
            let pack = batch
                && !is_clip
                && matches!(paint, Paint::Solid)
                && !t.indices.is_empty()
                && source_bytes(&t) <= ITEM_BYTES;
            Run {
                mesh: if pack { None } else { upload((d, q, &self.pool), &t) },
                local: pack.then(|| Arc::new(tight(t))),
                end,
                paint,
            }
        });
        if let Some(t) = &run.local {
            scene.ops.push(Op::Local(t.clone(), base, scene.item));
        } else if is_clip {
            scene.clip(run.mesh.clone(), base);
        } else if run.mesh.is_some() {
            scene.ops.push(Op::Draw(Draw {
                mesh: run.mesh.clone(),
                m: base,
                paint: run.paint.clone(),
                mode: Mode::Over,
                frame: PAGE,
            }));
        }
        run.end
    }
}

type Ramps = HashMap<Vec<[u32; 5]>, Weak<TextureView>>;

fn ramp(d: &Device, q: &Queue, g: &peniko::Gradient, ramps: &mut Ramps) -> Paint {
    use peniko::{GradientKind::*, color::Srgb};
    let rgba = |s: &peniko::ColorStop| s.color.to_alpha_color::<Srgb>().premultiply().components;
    // Only the sampled stop sequence affects the ramp. Start/end, spread,
    // projection and occurrence transforms remain independent uniforms.
    let key = g
        .stops
        .iter()
        .map(|s| {
            let [r, g, b, a] = rgba(s);
            [s.offset, r, g, b, a].map(f32::to_bits)
        })
        .collect::<Vec<_>>();
    let view = ramps.get(&key).and_then(Weak::upgrade).unwrap_or_else(|| {
        let width = match &g.stops[..] {
            [_] => 2,
            [a, b] if a.offset == 0. && b.offset == 1. => 2,
            _ => 1024,
        };
        let mut pixels = vec![[0u8; 4]; width];
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let x = i as f32 / (width - 1) as f32;
            let j = g.stops.partition_point(|s| s.offset <= x);
            if g.stops.is_empty() {
                break;
            }
            let a = &g.stops[j.saturating_sub(1)];
            let b = &g.stops[j.min(g.stops.len() - 1)];
            let f = ((x - a.offset) / (b.offset - a.offset).max(1e-9)).clamp(0., 1.);
            let (u, v) = (rgba(a), rgba(b));
            *pixel = std::array::from_fn(|k| ((u[k] + (v[k] - u[k]) * f) * 255.).round() as u8);
        }
        let tex = d.create_texture_with_data(
            q,
            &TextureDescriptor {
                label: Some("gradient"),
                size: Extent3d {
                    width: width as u32,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            util::TextureDataOrder::default(),
            bytemuck::cast_slice(&pixels),
        );
        let view = Arc::new(tex.create_view(&Default::default()));
        ramps.insert(key, Arc::downgrade(&view));
        view
    });
    let (kind, p, dr) = match g.kind {
        Linear(l) => (
            2.,
            [
                l.start.x as f32,
                l.start.y as f32,
                l.end.x as f32,
                l.end.y as f32,
            ],
            [0., 0.],
        ),
        Radial(r) => (
            3.,
            [
                r.start_center.x as f32,
                r.start_center.y as f32,
                r.end_center.x as f32,
                r.end_center.y as f32,
            ],
            [r.start_radius, r.end_radius],
        ),
        Sweep(s) => (
            4.,
            [
                s.center.x as f32,
                s.center.y as f32,
                s.start_angle,
                s.end_angle,
            ],
            [0., 0.],
        ),
    };
    Paint::Ramp(view, [kind, g.extend as u8 as f32, dr[0], dr[1]], p)
}

// Keep large paths independent, but give a run of changing numbers enough
// room that its vertices and indices go in a few writes.
const ITEM_BYTES: usize = 64 * 1024;
const BATCH_BYTES: usize = 512 * 1024;
const COLOR: TextureFormat = TextureFormat::Rgba8Unorm;
// No 2D operation reads depth. Backends may internally widen Stencil8.
const STENCIL: TextureFormat = TextureFormat::Stencil8;
const DIRECT: usize = Mode::Mask as usize + 1;
const COLOR_ONLY: usize = DIRECT + 1;
const FADES: usize = COLOR_ONLY + 1;
const PIPELINES: usize = FADES + 1;
const LANES: usize = 4;
/// Texels of multisampled targets kept besides the largest one.
const SCRATCH_TEXELS: u64 = 8 << 20;
/// How long a side a layer may have, enlarged, to be drawn whole.
const LAYER_SIDE: u32 = 2048;
/// Which targets to drop, oldest first in `texels`. The largest is the page,
/// drawn on every view change, and on a 5K panel it alone passes the limit:
/// evicting it for a small overlay would allocate both again every frame.
fn surplus(texels: &[u64]) -> Vec<usize> {
    let largest = (0..texels.len()).max_by_key(|&i| texels[i]);
    let mut kept = 0;
    let mut drop: Vec<_> = (0..texels.len())
        .rev()
        .filter(|&i| Some(i) != largest && i + 1 != texels.len())
        .filter(|&i| {
            kept += texels[i];
            kept > SCRATCH_TEXELS
        })
        .collect();
    drop.reverse();
    drop
}

fn surface(d: &Device, size: Extent3d, format: TextureFormat, sample_count: u32) -> Target {
    let mut usage = TextureUsages::RENDER_ATTACHMENT;
    if sample_count == 1 {
        usage |= TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    } else if !cfg!(target_arch = "wasm32") {
        // These attachments always clear and discard. Native Metal can
        // keep them in tile memory. Browser support for this flag varies.
        usage |= TextureUsages::TRANSIENT_ATTACHMENT;
    }
    d.create_texture(&TextureDescriptor {
        label: Some("Iron vector surface"),
        size,
        mip_level_count: 1,
        sample_count,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
    .into()
}
/// Targets of one size that hold nothing between passes.
struct Scratch {
    color: Target,
    stencil: Option<Target>,
    /// What an enlarged picture is resolved into.
    tile: Option<Target>,
    /// Trims since it was last drawn into.
    idle: u32,
}
/// Trims a target outlives its last use. What is redrawn of a page in a drag
/// comes in a few sizes that change places.
const SCRATCH_IDLE: u32 = 20;
/// A panel's pending interaction drawing. When it fits in the spare corner
/// of a sheet, the panel can present the resolved pixels from there.
pub(super) struct Overlay {
    pub scene: Scene,
    pub size: [u32; 2],
    pub region: Option<(Target, [u32; 2])>,
}

pub(super) struct Renderer {
    /// Times larger each way to draw, then average (`gather.rs`).
    pub fine: u32,
    /// Draw this tile of the target alone, so a large page takes several frames.
    /// Layers are drawn with the first and held for the others.
    pub only: Option<u32>,
    /// Segments passed over because they were out of the area drawn.
    pub passed: u64,
    gather: HashMap<u32, RenderPipeline>,
    point_pipelines: [Option<(RenderPipeline, BindGroup)>; 4],
    pan_pipeline: [Option<(RenderPipeline, BindGroup)>; PIPELINES],
    pipelines: [RenderPipeline; PIPELINES],
    unit: Arc<Mesh>,
    /// Bound by what draws no picture, as long as those bindings last.
    empty: Target,
    solid: [BindGroup; PIPELINES],
    linear: Sampler,
    nearest: Sampler,
    scratch: Vec<Scratch>,
    // Four independent attachments keep each local viewport at the origin.
    // Translating a viewport can change the rounding of edge samples.
    fades: Vec<(Target, Target)>,
    words: Vec<f32>,
    styles: Vec<f32>,
    offsets: Vec<(u64, u64)>,
}
fn bind(
    d: &Device,
    pipeline: &RenderPipeline,
    v: &TextureView,
    s: &Sampler,
    backdrop: &TextureView,
) -> BindGroup {
    d.create_bind_group(&BindGroupDescriptor {
        label: Some("Iron paint"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(v),
            },
            BindGroupEntry {
                binding: 2,
                resource: BindingResource::TextureView(backdrop),
            },
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::Sampler(s),
            },
        ],
    })
}

// Atlas tiles, isolated effects and series coverage already carry edge coverage.
// Integer-aligned textured quads need neither a multisample resolve nor stencil.
fn resolved(draw: &Draw) -> bool {
    draw.mode == Mode::Over && upright(draw)
}
fn upright(draw: &Draw) -> bool {
    let [a, b, c, d, x, y] = draw.m.as_coeffs();
    draw.mesh.is_none() && b == 0. && c == 0. && [a, d, x, y].iter().all(|v| v.fract() == 0.)
}
// Plain source-over draws need no stencil. Other passes use the full
// pipeline set so clips and destination operations keep painter order.
fn common_pipeline(draws: &[Draw]) -> Option<usize> {
    let mut pipeline = DIRECT;
    for draw in draws {
        if draw.mode != Mode::Over {
            return None;
        }
        if !resolved(draw) {
            pipeline = COLOR_ONLY;
        }
    }
    Some(pipeline)
}

impl Renderer {
    fn pipeline(
        d: &Device,
        module: &ShaderModule,
        i: usize,
        mode: Mode,
        points: bool,
        pan: bool,
    ) -> RenderPipeline {
        let face = StencilFaceState {
            compare: CompareFunction::Equal,
            pass_op: match mode {
                Mode::Enter => StencilOperation::IncrementClamp,
                Mode::Leave => StencilOperation::DecrementClamp,
                _ => StencilOperation::Keep,
            },
            ..Default::default()
        };
        let blend = if matches!(mode, Mode::Erase | Mode::Mask) {
            let c = BlendComponent {
                src_factor: BlendFactor::Zero,
                dst_factor: if mode == Mode::Erase {
                    BlendFactor::OneMinusSrcAlpha
                } else {
                    BlendFactor::SrcAlpha
                },
                operation: BlendOperation::Add,
            };
            BlendState { color: c, alpha: c }
        } else {
            BlendState::PREMULTIPLIED_ALPHA_BLENDING
        };
        d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Iron retained 2D"),
            layout: None,
            vertex: VertexState {
                module,
                entry_point: Some(match (points, pan) {
                    (false, false) => "vs",
                    (true, false) => "vs_points",
                    (false, true) => "vs_pan",
                    (true, true) => "vs_points_pan",
                }),
                compilation_options: Default::default(),
                buffers: &[
                    Some(VertexBufferLayout {
                        array_stride: 32,
                        step_mode: VertexStepMode::Vertex,
                        attributes: &vertex_attr_array![0=>Float32x4,1=>Float32x4],
                    }),
                    Some(VertexBufferLayout {
                        // A single style row for every instance in a point batch.
                        array_stride: if points { 0 } else { 72 },
                        step_mode: VertexStepMode::Instance,
                        attributes: &vertex_attr_array![2=>Float32x4,3=>Float32x2,4=>Float32x4,5=>Float32x4,6=>Float32x4],
                    }),
                    Some(VertexBufferLayout {
                        array_stride: 8,
                        step_mode: VertexStepMode::Instance,
                        attributes: &vertex_attr_array![7=>Float32x2],
                    }),
                    pan.then_some(VertexBufferLayout {
                        array_stride: 0,
                        step_mode: VertexStepMode::Instance,
                        attributes: &vertex_attr_array![8=>Float32x4,9=>Float32x2],
                    }),
                ],
            },
            fragment: Some(FragmentState {
                module,
                entry_point: Some(if i == FADES { "fs_fades" } else { "fs" }),
                compilation_options: Default::default(),
                targets: &vec![Some(ColorTargetState {
                    format: COLOR,
                    blend: Some(blend),
                    write_mask: if matches!(mode, Mode::Enter | Mode::Leave) {
                        ColorWrites::empty()
                    } else {
                        ColorWrites::ALL
                    },
                }); if i == FADES { LANES } else { 1 }],
            }),
            primitive: Default::default(),
            depth_stencil: (i < DIRECT).then_some(DepthStencilState {
                format: STENCIL,
                depth_write_enabled: None,
                depth_compare: None,
                stencil: StencilState {
                    front: face,
                    back: face,
                    read_mask: 255,
                    write_mask: 255,
                },
                bias: Default::default(),
            }),
            multisample: MultisampleState {
                count: if i == DIRECT { 1 } else { 4 },
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        })
    }

    pub fn new(d: &Device) -> Self {
        let module = d.create_shader_module(include_wgsl!("mesh.wgsl"));
        let pipelines = [
            Mode::Over,
            Mode::Enter,
            Mode::Leave,
            Mode::Erase,
            Mode::Mask,
            Mode::Over, // DIRECT
            Mode::Over, // COLOR_ONLY
            Mode::Over, // FADES
        ]
        .into_iter()
        .enumerate()
        .map(|(i, mode)| Self::pipeline(d, &module, i, mode, false, false))
        .collect::<Vec<_>>();
        let pipelines: [RenderPipeline; PIPELINES] = pipelines.try_into().unwrap();
        let nearest = d.create_sampler(&Default::default());
        let empty = surface(d, Extent3d::default(), COLOR, 1);
        let solid = std::array::from_fn(|i| bind(d, &pipelines[i], &empty, &nearest, &empty));
        let unit = Triangles {
            vertices: [(0., 0.), (1., 0.), (0., 1.), (1., 1.)]
                .map(|p| vertex(p.into(), p.into(), Color::WHITE))
                .to_vec(),
            indices: vec![0, 1, 2, 2, 1, 3],
        };
        let split = size_of_val(&unit.vertices[..]) as u64;
        let buffer = d.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Iron unit square"),
            usage: Pool::USES,
            contents: &[bytemuck::cast_slice::<_, u8>(&unit.vertices), bytemuck::cast_slice(&unit.indices)].concat(),
        });
        let unit = Mesh::new(buffer.into(), split, &unit);
        Self {
            fine: 1,
            only: None,
            passed: 0,
            gather: HashMap::default(),
            point_pipelines: [None, None, None, None],
            pan_pipeline: std::array::from_fn(|_| None),
            pipelines,
            unit: Arc::new(unit),
            empty,
            solid,
            linear: d.create_sampler(&SamplerDescriptor {
                min_filter: FilterMode::Linear,
                mag_filter: FilterMode::Linear,
                ..Default::default()
            }),
            nearest,
            scratch: Vec::new(),
            fades: Vec::new(),
            words: Vec::new(),
            styles: Vec::new(),
            offsets: Vec::new(),
        }
    }
    /// Release transient attachments when their last matching view goes away,
    /// and those of parts of one a little later, or `now`.
    /// Submitted commands retain their own references through WebGPU.
    pub fn trim_scratch(&mut self, active: &[[u32; 2]], now: bool) {
        if now {
            self.fades.clear();
        }
        self.scratch.retain_mut(|s| {
            s.idle += 1;
            s.tile.take_if(|_| now);
            let t = s.color.texture();
            active.contains(&[t.width(), t.height()]) || !now && s.idle <= SCRATCH_IDLE
        });
    }

    pub fn render(
        &mut self,
        scene: &mut Scene,
        d: &Device,
        q: &Queue,
        encoder: &mut CommandEncoder,
        dst: &TextureView,
        textures: &TextureBindings,
    ) {
        let size = dst.texture().size();
        let seen = scene.pan.is_none() || scene.mostly_seen([size.width, size.height]);
        if seen && scene.has_bundle() {
            self.pass(
                d,
                q,
                encoder,
                dst,
                &[],
                textures,
                &mut scene.placements[0],
                scene.pan.as_mut(),
                &[],
                &[],
                None,
            );
            return;
        }
        let only = self.only;
        if only.is_none_or(|i| i == 0) {
            scene.held.clear();
        }
        // The bundle keeps `placements` as it was recorded.
        let own = |s: &mut Scene, v| std::mem::replace(if seen { &mut s.placements } else { &mut s.loose }, v);
        let mut placements = own(scene, vec![]);
        let mut used = 0;
        self.compose(scene, d, q, encoder, dst, textures, &mut placements, &mut used, seen, &[], None);
        placements.truncate(used);
        own(scene, placements);
        if only.is_none_or(|i| i + 1 == tiles(d, [size.width, size.height], self.fine)) {
            scene.held.clear();
        }
    }

    /// Draw boxes of the page again, `fine` times larger, over a picture that
    /// already shows the rest of it. What lies outside them costs a look at
    /// its bounds. They are drawn beside each other in one pass, and put in
    /// their places in another, since a pass costs more than what is in it.
    pub fn render_parts(
        &mut self,
        scene: &mut Scene,
        d: &Device,
        q: &Queue,
        encoder: &mut CommandEncoder,
        dst: &TextureView,
        textures: &TextureBindings,
        boxes: &[Part],
        fine: u32,
    ) {
        self.render_parts_with_overlay(scene, d, q, encoder, dst, textures, boxes, fine, None);
    }

    pub fn render_parts_with_overlay(
        &mut self,
        scene: &mut Scene,
        d: &Device,
        q: &Queue,
        encoder: &mut CommandEncoder,
        dst: &TextureView,
        textures: &TextureBindings,
        boxes: &[Part],
        fine: u32,
        mut overlay: Option<&mut Overlay>,
    ) {
        let (before, only) = (std::mem::replace(&mut self.fine, fine), self.only.take());
        let mut placements = std::mem::take(&mut scene.parts);
        let mut used = 0;
        let size = dst.texture().size();
        let mut sheets = vec![boxes];
        while let Some(boxes) = sheets.pop() {
            if boxes.len() > 1 && Gather::sheet(d, boxes, Gather::most(d, [size.width, size.height], fine)).is_none() {
                let (a, b) = boxes.split_at(boxes.len() / 2);
                sheets.extend([a, b]);
            } else if !boxes.is_empty() {
                self.compose(scene, d, q, encoder, dst, textures, &mut placements, &mut used, false, boxes, overlay.as_deref_mut());
            }
        }
        placements.truncate(used);
        scene.parts = placements;
        (self.fine, self.only) = (before, only);
    }

    fn compose(
        &mut self,
        scene: &mut Scene,
        d: &Device,
        q: &Queue,
        encoder: &mut CommandEncoder,
        dst: &TextureView,
        textures: &TextureBindings,
        placements: &mut Vec<Placements>,
        used: &mut usize,
        bundle: bool,
        boxes: &[Part],
        mut overlay: Option<&mut Overlay>,
    ) {
        let size = dst.texture().size();
        let only = self.only.take();
        let mut areas = vec![Rect::new(0., 0., size.width as f64, size.height as f64)];
        if !boxes.is_empty() {
            // A blurred layer needs what is beside a box as well.
            let around = scene.reach();
            let near = |b: &Part| rect_of(b).inflate(around, around).expand().intersect(areas[0]);
            areas = boxes.iter().map(near).collect();
        }
        let areas = &areas[..];
        let page = dst;
        let mut layers = vec![];
        let mut draws = vec![];
        // A fresh bundle records its placements unmoved; its frames move them.
        let bundled = scene.pan.is_some() && bundle;
        let frames = scene.frames();
        let mut frame = PAGE;
        let mut inside = Vec::new();
        let mut fades = Vec::new();
        let mut record = |renderer: &mut Self, dst: &TextureView, draws: &[Draw], boxes: &[Part], cells: &[Part]| {
            if *used == placements.len() {
                placements.push(Placements::default());
            }
            // A layer that is not large is one box, drawn at once and not in tiles.
            let size = dst.texture().size();
            let own = [[0, 0, size.width, size.height]];
            let small = size.width.max(size.height) * renderer.fine <= LAYER_SIDE;
            let boxes = if cells.is_empty() && boxes.is_empty() && dst.texture() != page.texture() && small && !bundled && renderer.fine > 1 && common_pipeline(draws) != Some(DIRECT) { &own } else { boxes };
            renderer.pass(
                d,
                q,
                encoder,
                dst,
                draws,
                textures,
                &mut placements[*used],
                scene.pan.as_mut().filter(|_| bundled),
                boxes,
                cells,
                overlay.as_deref_mut().filter(|_| dst.texture() == page.texture()),
            );
            *used += 1;
        };
        let mut background = true;
        // The layer being drawn onto the page, and whether it samples a
        // texture that changes without the page (an embedded 3D view).
        let mut outermost = 0;
        let mut live = false;
        let mut ops = scene.ops.iter().enumerate().peekable();
        let mut segments = scene.segments.iter();
        let mut next = 0;
        while let Some(&(start, _)) = ops.peek() {
            if start == next
                && let Some(s) = segments.next()
            {
                next += s.ops;
                frame = s.cover.first;
                // The first is the background. A bundle holds everything.
                if s.ops > 0 && start > 0 && !bundled && !areas.iter().any(|a| s.cover.meets(&frames, *a)) {
                    ops.nth(s.ops - 1);
                    background = false;
                    self.passed += 1;
                    continue;
                }
                if s.ops == 0 {
                    continue;
                }
            }
            let (at, op) = ops.next().unwrap();
            match op {
                Op::Local(..) => unreachable!("pack page before rendering"),
                Op::Frame(f) => {
                    frame = *f;
                    inside.push(frame);
                }
                Op::Draw(draw) => {
                    let mut draw = draw.clone();
                    draw.frame = if std::mem::take(&mut background) { FIXED } else { frame };
                    if !bundled && draw.frame != FIXED {
                        draw.m = frames[frame as usize] * draw.m;
                    }
                    live |= matches!(draw.paint, Paint::Image(..));
                    draws.push(draw);
                }
                Op::Begin(effect) => {
                    if layers.is_empty()
                        && let Some(kept) =
                            scene.held.get(&at).or_else(|| scene.kept.get(&at)).filter(|k| k.fine >= self.fine)
                        && let Some(placed) = kept.placed(frame, &frames)
                    {
                        draws.extend(placed);
                        while let Some((_, op)) = ops.next_if(|(i, _)| *i <= kept.end) {
                            if let Op::Frame(f) = op {
                                frame = *f;
                            }
                        }
                        continue;
                    }
                    if layers.is_empty() {
                        outermost = at;
                        live = false;
                        inside = vec![frame];
                    }
                    layers.push((effect.shifted(frames[frame as usize]), draws.len()));
                }
                Op::End => {
                    let (effect, n) = layers.pop().unwrap();
                    if matches!(ops.peek(), Some((_, Op::End)))
                        && let Some(&(parent, start)) = layers.last()
                        && let Some(kind) = isolated_pair(parent, effect)
                    {
                        layers.pop();
                        ops.next();
                        // A flag occupies only its local bounds, even on a 5K
                        // target. Integer offsets preserve the sample grid.
                        let r = composite_rect(&draws[start..], areas);
                        let outer = layers.is_empty();
                        let keep = outer && !live && whole(r, areas);
                        if r.is_zero_area() {
                            draws.truncate(start);
                            continue;
                        }
                        let extent = Extent3d {
                            width: r.width() as u32,
                            height: r.height() as u32,
                            depth_or_array_layers: 1,
                        };
                        let local = Affine::translate(-r.origin().to_vec2());
                        for draw in &mut draws[start..] {
                            draw.m = local * draw.m;
                        }
                        let back = surface(d, extent, COLOR, 1);
                        let src = surface(d, extent, COLOR, 1);
                        record(self, &back, &draws[start..n], &[], &[]);
                        record(self, &src, &draws[n..], &[], &[]);
                        draws.truncate(start);
                        draws.push(Draw {
                            mesh: None,
                            m: Affine::translate(r.origin().to_vec2())
                                * Affine::scale_non_uniform(r.width(), r.height()),
                            paint: Paint::Composite(src, back, kind),
                            mode: Mode::Over,
                            frame: FIXED,
                        });
                        let inside = seen(&mut inside, &frames);
                        if keep {
                            keep_layer(&mut scene.kept, outermost, at + 1, inside.clone(), &draws[start..], extent, self.fine, KEPT_TEXELS);
                        }
                        if only.is_some() && outer {
                            keep_layer(&mut scene.held, outermost, at + 1, inside, &draws[start..], extent, self.fine, u64::MAX);
                        }
                        continue;
                    }
                    // Keep all overlapping children in one group. The integer
                    // offset preserves the sample grid. Filters require outsets.
                    let r = effect_rect(effect, &draws[n..], areas);
                    let outer = layers.is_empty();
                    let keep = outer && !live && whole(r, areas);
                    if r.is_zero_area() {
                        draws.truncate(n);
                        continue;
                    }
                    let extent = Extent3d {
                        width: r.width() as u32,
                        height: r.height() as u32,
                        ..size
                    };
                    if r.x0 != 0. || r.y0 != 0. {
                        for draw in &mut draws[n..] {
                            draw.m = Affine::translate(-r.origin().to_vec2()) * draw.m;
                        }
                    }
                    if outer && let Effect::Opacity(alpha) = effect
                        && let [draw] = &draws[n..]
                        && draw.mode == Mode::Over && draw.mesh.is_some() && matches!(draw.paint, Paint::Solid)
                        && extent.width.max(extent.height) * self.fine <= 512
                    {
                        fades.push(Fade { index: n, rect: r, alpha, begin: outermost, end: at, frames: seen(&mut inside, &frames) });
                        continue;
                    }
                    let src = surface(d, extent, COLOR, 1);
                    record(self, &src, &draws[n..], &[], &[]);
                    draws.truncate(n);
                    let scale = Affine::scale_non_uniform(r.width(), r.height());
                    let placed = Affine::translate(r.origin().to_vec2()) * scale;
                    let layer = |m, tex, mode, a, b| Draw {
                        mesh: None,
                        m,
                        paint: Paint::Layer(tex, a, b),
                        mode,
                        frame: FIXED,
                    };
                    let mut mode = Mode::Over;
                    let mut alpha = 1.;
                    match effect {
                        Effect::Opacity(a) => alpha = a,
                        Effect::Blend(b) => {
                            mode = match b.compose {
                                peniko::Compose::DestIn => Mode::Mask,
                                peniko::Compose::DestOut => Mode::Erase,
                                _ => Mode::Over,
                            }
                        }
                        Effect::Blur(s) | Effect::Shadow(s, ..) => {
                            let temp = surface(d, extent, COLOR, 1);
                            record(
                                self,
                                &temp,
                                &[layer(scale, src.clone(), mode, [6., s, 0., 0.], [0.; 4])],
                                &[],
                                &[],
                            );
                            if let Effect::Shadow(_, offset, c) = effect {
                                draws.push(layer(
                                    placed,
                                    temp,
                                    mode,
                                    [8., s, offset[0], offset[1]],
                                    c.premultiply().components,
                                ));
                            } else {
                                draws.push(layer(placed, temp, mode, [7., s, 0., 0.], [0.; 4]));
                                let inside = seen(&mut inside, &frames);
                                if keep {
                                    keep_layer(&mut scene.kept, outermost, at, inside.clone(), &draws[n..], extent, self.fine, KEPT_TEXELS);
                                }
                                if only.is_some() && outer {
                                    keep_layer(&mut scene.held, outermost, at, inside, &draws[n..], extent, self.fine, u64::MAX);
                                }
                                continue;
                            }
                        }
                    }
                    draws.push(layer(placed, src, mode, [5., alpha, 0., 0.], [0.; 4]));
                    let inside = seen(&mut inside, &frames);
                    if keep {
                        keep_layer(&mut scene.kept, outermost, at, inside.clone(), &draws[n..], extent, self.fine, KEPT_TEXELS);
                    }
                    if only.is_some() && outer {
                        keep_layer(&mut scene.held, outermost, at, inside, &draws[n..], extent, self.fine, u64::MAX);
                    }
                }
            }
        }
        // Draw four fades at a time, then pack their resolved pixels into
        // a sheet. At fine scale the whole sheet is downsampled at once.
        let fine = self.fine;
        let mut rest = &fades[..];
        while !rest.is_empty() {
            let mut count = rest.len().min(256);
            let (extent, cells) = loop {
                let parts: Vec<_> = rest[..count].iter().map(|f| [0, 0, f.rect.width() as u32, f.rect.height() as u32]).collect();
                if count == 1 {
                    let [_, _, width, height] = parts[0];
                    break (Extent3d { width, height, ..size }, vec![]);
                }
                if let Some(([w, h], places)) = Gather::sheet(d, &parts, fine)
                    && u64::from(w) * u64::from(h) <= u64::from(LAYER_SIDE).pow(2)
                {
                    let cells = parts.iter().zip(places).map(|(&[_, _, w, h], [x, y])| [x / fine, y / fine, w, h]).collect();
                    break (Extent3d { width: w / fine, height: h / fine, ..size }, cells);
                }
                count /= 2;
            };
            let (batch, tail) = rest.split_at(count);
            rest = tail;
            let src = surface(d, extent, COLOR, 1);
            let contents: Vec<_> = batch.iter().map(|f| draws[f.index].clone()).collect();
            record(self, &src, &contents, &[], &cells);
            for (i, f) in batch.iter().enumerate() {
                let r = f.rect;
                let cell = cells.get(i).copied().unwrap_or_default().map(|v| v as f32);
                draws[f.index] = Draw {
                    mesh: None,
                    m: Affine::translate(r.origin().to_vec2()) * Affine::scale_non_uniform(r.width(), r.height()),
                    paint: Paint::Layer(src.clone(), [5., f.alpha, 0., 0.], cell),
                    mode: Mode::Over,
                    frame: FIXED,
                };
                let draw = &draws[f.index..=f.index];
                // A long-lived single entry must not pin its entire sheet.
                // During tiled refinement the whole sheet lives for all tiles.
                if cells.is_empty() && whole(r, areas) {
                    keep_layer(&mut scene.kept, f.begin, f.end, f.frames.clone(), draw, extent, fine, KEPT_TEXELS);
                }
                if only.is_some() {
                    keep_layer(&mut scene.held, f.begin, f.end, f.frames.clone(), draw, extent, fine, u64::MAX);
                }
            }
        }
        if !boxes.is_empty() {
            draws.retain(|d| boxes.iter().any(|b| shows(d, b)));
        }
        self.only = only;
        record(self, dst, &draws, boxes, &[]);
        self.only = None;
    }
    fn pass(
        &mut self,
        d: &Device,
        q: &Queue,
        encoder: &mut CommandEncoder,
        dst: &TextureView,
        draws: &[Draw],
        textures: &TextureBindings,
        placements: &mut Placements,
        pan: Option<&mut Pan>,
        boxes: &[Part],
        // Separate local viewports, one per draw, for isolated layers.
        cells: &[Part],
        overlay: Option<&mut Overlay>,
    ) {
        let parts = !boxes.is_empty();
        let size = dst.texture().size();
        let moving = pan.is_some();
        let layers = !cells.is_empty();
        let common = if layers {
            Some(FADES)
        } else if let Some(plan) = &pan {
            (!plan.stencil).then_some(COLOR_ONLY)
        } else {
            // A box goes over a picture, so it needs a target of its own.
            common_pipeline(draws).map(|i| if parts { COLOR_ONLY } else { i })
        };
        let direct = common == Some(DIRECT);
        let index = |draw: &Draw| common.unwrap_or(draw.mode as usize);
        let fine = if direct { 1 } else { Gather::most(d, [size.width, size.height], self.fine) };
        let ([mut width, mut height], places) = if !cells.is_empty() {
            ([size.width * fine, size.height * fine], vec![])
        } else if parts {
            Gather::sheet(d, boxes, fine).expect("one box fits, and more were tried")
        } else {
            (Gather::area([size.width, size.height], fine), vec![])
        };
        // What boxes are drawn in may be larger than they need, by not much.
        let slot = self.scratch.iter().position(|s| {
            let Extent3d { width: w, height: h, .. } = s.color.texture().size();
            [w, h] == [width, height] || parts && w >= width && h >= height && w * h <= 2 * width * height
        });
        if let Some(i) = slot.filter(|_| parts) {
            let size = self.scratch[i].color.texture().size();
            [width, height] = [size.width, size.height];
        }
        let area = Extent3d { width, height, depth_or_array_layers: 1 };
        if layers {
            let side = cells.iter().map(|c| c[2].max(c[3]) * fine).max().unwrap().next_multiple_of(256);
            if self.fades.first().is_none_or(|(t, _)| t.texture().width() < side) {
                self.fades = (0..LANES).map(|_| (
                    surface(d, Extent3d { width: side, height: side, ..size }, COLOR, 4),
                    gather::tile(d, [side; 2], COLOR),
                )).collect();
            }
        }
        let attachments = if direct || layers {
            None
        } else {
            let mut targets = slot
                .map(|i| self.scratch.swap_remove(i))
                .unwrap_or_else(|| Scratch { color: surface(d, area, COLOR, 4), stencil: None, tile: None, idle: 0 });
            targets.idle = 0;
            if common.is_none() {
                targets.stencil.get_or_insert_with(|| surface(d, area, STENCIL, 4));
            }
            if fine > 1 || parts {
                // A previously painted panel may still show this corner.
                targets.tile.take_if(|tile| tile.shared());
                targets.tile.get_or_insert_with(|| gather::tile(d, [width, height], COLOR));
            }
            self.scratch.push(targets);
            let texels = self.scratch.iter().map(|s| {
                let t = s.color.texture();
                t.width() as u64 * t.height() as u64
            });
            for i in surplus(&texels.collect::<Vec<_>>()).into_iter().rev() {
                self.scratch.remove(i);
            }
            self.scratch.last()
        };
        let tiles = (fine > 1 || parts).then(|| {
            let kept = attachments.and_then(|s| s.tile.clone());
            Gather::new([size.width, size.height], fine, kept.unwrap_or_else(|| gather::tile(d, [width, height], COLOR)))
        });
        let count = if layers { cells.len().div_ceil(LANES) as u32 } else if parts { 1 } else { fine * fine };
        let stencil = attachments
            .and_then(|s| s.stencil.as_ref())
            .filter(|_| common.is_none());
        self.words.clear();
        self.styles.clear();
        self.offsets.clear();
        let mut groups = Vec::new();
        let mut bound = HashMap::default();
        let point_slot = usize::from(moving) * 2 + usize::from(stencil.is_some());
        // Keep page placement exactly as it was. Only use padding that is
        // free at the bottom right. A small sheet bounds what the panel pins.
        let extra = overlay.and_then(|o| {
            let [Op::Draw(draw)] = &o.scene.ops[..] else { return None };
            let [w, h] = o.size;
            if o.region.is_some() || !parts || width.max(height) > 1024 || w > width || h > height
                || draw.mode != Mode::Over || !matches!(draw.paint, Paint::Solid) {
                return None;
            }
            let (x, y) = (width - w, height - h);
            if boxes.iter().zip(&places).any(|(b, at)| at[0] + b[2] * fine > x && at[1] + b[3] * fine > y) {
                return None;
            }
            o.region = Some((tiles.as_ref()?.tile.clone(), [x, y]));
            Some((draw, [x, y, w, h]))
        });
        for (i, draw) in draws.iter().chain(extra.map(|e| e.0)).enumerate() {
            let [_, _, w, h] = if i == draws.len() { extra.unwrap().1 }
                else { cells.get(i).copied().unwrap_or([0, 0, size.width, size.height]) };
            let [a, b, c, e, x, y] = draw.m.as_coeffs().map(|v| v as f32);
            let mut attrs = [
                a,
                b,
                c,
                e,
                2. / w as f32,
                -2. / h as f32,
                0.,
                0.,
                0.,
                0.,
                0.,
                0.,
                0.,
                0.,
                0.,
                0.,
                0.,
                0.,
            ];
            if layers {
                attrs[7] = (i % LANES) as f32;
            }
            let mut sampler = &self.linear;
            let mut backdrop: Option<&TextureView> = None;
            let view: Option<&TextureView> = match &draw.paint {
                Paint::Composite(src, back, kind) => {
                    backdrop = Some(back);
                    if upright(draw) {
                        sampler = &self.nearest;
                    }
                    attrs[6] = match kind {
                        Composite::SourceIn => 9.,
                        Composite::SoftLight => 10.,
                    };
                    Some(src)
                }
                Paint::Points(_, _, color, _) => {
                    attrs[10..14].copy_from_slice(&color.premultiply().components);
                    attrs[14..16].copy_from_slice(&[x, y]);
                    None
                }
                Paint::Solid => None,
                Paint::Image(id, uv, nearest) => {
                    let v = &textures[id];
                    if *nearest {
                        sampler = &self.nearest;
                    }
                    let [a, b, c, e, x, y] = uv.as_coeffs().map(|f| f as f32);
                    attrs[6..].copy_from_slice(&[
                        1.,
                        0.,
                        0.,
                        0.,
                        a,
                        b,
                        c,
                        e,
                        x,
                        y,
                        1. / v.texture().width() as f32,
                        1. / v.texture().height() as f32,
                    ]);
                    Some(v)
                }
                Paint::Ramp(v, p, r) => {
                    attrs[6..10].copy_from_slice(p);
                    attrs[10..14].copy_from_slice(r);
                    Some(v.as_ref())
                }
                Paint::Layer(v, p, r) => {
                    // Pixels that already are this target's, read as they are
                    // from anywhere in one.
                    if p[0] == 5. && upright(draw) {
                        sampler = &self.nearest;
                    }
                    attrs[6..10].copy_from_slice(p);
                    attrs[10..14].copy_from_slice(r);
                    Some(v)
                }
            };
            let pos = append_distinct(&mut self.words, [x, y]);
            let style = append_distinct(&mut self.styles, attrs);
            self.offsets.push((pos, style));
            let i = index(draw);
            if matches!(draw.paint, Paint::Points(..)) {
                let slot = point_slot;
                let (_, group) = self.point_pipelines[slot].get_or_insert_with(|| {
                    let module = d.create_shader_module(include_wgsl!("mesh.wgsl"));
                    let pipeline = Self::pipeline(d, &module, i, Mode::Over, true, moving);
                    let group = bind(d, &pipeline, &self.empty, &self.nearest, &self.empty);
                    (pipeline, group)
                });
                groups.push(group.clone());
                continue;
            }
            if moving && self.pan_pipeline[i].is_none() {
                let module = d.create_shader_module(include_wgsl!("mesh.wgsl"));
                let pipeline = Self::pipeline(d, &module, i, draw.mode, false, true);
                let group = bind(d, &pipeline, &self.empty, &self.nearest, &self.empty);
                self.pan_pipeline[i] = Some((pipeline, group));
            }
            groups.push(match view {
                None if moving => self.pan_pipeline[i].as_ref().unwrap().1.clone(),
                None => self.solid[i].clone(),
                Some(v) => bound
                    .entry((i, v, sampler, backdrop))
                    .or_insert_with(|| {
                        bind(
                            d,
                            if moving {
                                &self.pan_pipeline[i].as_ref().unwrap().0
                            } else {
                                &self.pipelines[i]
                            },
                            v,
                            sampler,
                            backdrop.unwrap_or(v),
                        )
                    })
                    .clone(),
            });
        }
        let style_start = self.words.len() as u64 * 4;
        self.words.append(&mut self.styles);
        let instances = (!self.words.is_empty()).then(|| {
            placements.allocate(d, BufferUsages::VERTEX, self.words.len(), "Iron placements");
            placements.write(q, &mut self.words);
            placements.buffer()
        });
        let copy = parts && fine == 1 && dst.texture().usage().contains(TextureUsages::COPY_DST);
        if tiles.is_some() && !copy {
            self.gather.entry(fine).or_insert_with(|| gather::pipeline(d, COLOR, fine));
        }
        let mut pan = pan;
        for at in self.only.map_or(0..count, |i| i..i + 1) {
        let attachment = |view, resolve_target| Some(RenderPassColorAttachment {
                view, resolve_target,
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: if direct {
                        StoreOp::Store
                    } else {
                        StoreOp::Discard
                    },
                },
            });
        let single = [attachment(attachments.map_or(dst, |s| &s.color), attachments.map(|_| tiles.as_ref().map_or(dst, |t| &t.tile)))];
        let multiple;
        let colors: &[_] = if layers {
            multiple = std::array::from_fn::<_, LANES, _>(|i| {
                let (color, resolve) = &self.fades[i];
                attachment(color, Some(resolve))
            });
            &multiple
        } else {
            &single
        };
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Iron retained 2D"),
            color_attachments: colors,
            depth_stencil_attachment: stencil.map(|stencil| RenderPassDepthStencilAttachment {
                view: stencil,
                depth_ops: None,
                stencil_ops: Some(Operations {
                    load: LoadOp::Clear(0),
                    store: StoreOp::Discard,
                }),
            }),
            ..Default::default()
        });
        if let Some(tiles) = tiles.as_ref().filter(|_| !parts && cells.is_empty()) {
            tiles.look(&mut pass, tiles.part(at), [0; 2]);
        }
        // Both encoders use the same paint order, offsets and point instances.
        macro_rules! encode {
            ($out:ident, $before:ident,$range:expr) => {{
                let mut previous = None;
                let mut last = (u64::MAX, u64::MAX);
                for i in $range {
                    let draw = if i == draws.len() { extra.unwrap().0 } else { &draws[i] };
                    $before!(i, draw);
                    let mesh = draw.mesh.as_ref().unwrap_or(&self.unit);
                    if previous != Some((index(draw), &groups[i])) {
                        let pipeline = if matches!(draw.paint, Paint::Points(..)) {
                            &self.point_pipelines[point_slot].as_ref().unwrap().0
                        } else if moving {
                            &self.pan_pipeline[index(draw)].as_ref().unwrap().0
                        } else {
                            &self.pipelines[index(draw)]
                        };
                        $out.set_pipeline(pipeline);
                        $out.set_bind_group(0, &groups[i], &[]);
                        previous = Some((index(draw), &groups[i]));
                    }
                    $out.set_vertex_buffer(0, mesh.buffer.slice(..mesh.split));
                    let offsets = self.offsets[i];
                    if last.1 != offsets.1 {
                        $out.set_vertex_buffer(
                            1,
                            instances.unwrap().slice(style_start + offsets.1..),
                        );
                    }
                    let count = if let Paint::Points(buffer, count, ..) = &draw.paint {
                        $out.set_vertex_buffer(2, buffer.slice(..));
                        last = (u64::MAX, offsets.1);
                        *count
                    } else {
                        if last.0 != offsets.0 {
                            $out.set_vertex_buffer(2, instances.unwrap().slice(offsets.0..));
                        }
                        last = offsets;
                        1
                    };
                    $out.set_index_buffer(mesh.buffer.slice(mesh.split..), IndexFormat::Uint32);
                    $out.draw_indexed(mesh.range.clone(), 0, 0..count);
                }
            }};
        }
        if let Some(pan) = &mut pan {
            let bundles = pan.bundle.get_or_insert_with(|| {
                let mut groups_by_depth = Vec::new();
                let mut depth = 0u32;
                let mut first = 0;
                for (i, draw) in draws.iter().enumerate() {
                    let next = match draw.mode {
                        Mode::Enter => depth + 1,
                        Mode::Leave => depth - 1,
                        _ if i + 1 == draws.len() => depth,
                        _ => continue,
                    };
                    let mut bundle =
                        d.create_render_bundle_encoder(&RenderBundleEncoderDescriptor {
                            label: Some("Iron retained page"),
                            color_formats: &[Some(COLOR)],
                            depth_stencil: stencil.map(|_| RenderBundleDepthStencil {
                                format: STENCIL,
                                depth_read_only: true,
                                stencil_read_only: false,
                            }),
                            sample_count: 4,
                            multiview: None,
                        });
                    let mut at = None;
                    macro_rules! place {
                        ($i:ident,$draw:ident) => {
                            if at != Some($draw.frame) {
                                at = Some($draw.frame);
                                let offset = $draw.frame as u64 * FRAME_BYTES;
                                bundle.set_vertex_buffer(3, pan.frames.slice(offset..));
                            }
                        };
                    }
                    encode!(bundle, place, first..=i);
                    groups_by_depth.push((depth, bundle.finish(&Default::default())));
                    depth = next;
                    first = i + 1;
                }
                groups_by_depth
            });
            for (reference, bundle) in bundles.iter() {
                if pan.stencil {
                    pass.set_stencil_reference(*reference);
                }
                pass.execute_bundles(std::iter::once(bundle));
            }
        } else {
            let mut depth = 0;
            macro_rules! clip {
                ($i:ident,$draw:ident) => {{
                    if stencil.is_some() {
                        pass.set_stencil_reference(depth);
                    }
                    if $draw.mode == Mode::Enter {
                        depth += 1;
                    } else if $draw.mode == Mode::Leave {
                        depth -= 1;
                    }
                }};
            }
            if !cells.is_empty() {
                macro_rules! cell {
                    ($i:ident,$draw:ident) => {{
                        let [_, _, w, h] = cells[$i].map(|v| v * fine);
                        pass.set_viewport(0., 0., w as f32, h as f32, 0., 1.);
                        pass.set_scissor_rect(0, 0, w, h);
                    }};
                }
                let first = at as usize * LANES;
                encode!(pass, cell, first..(first + LANES).min(draws.len()));
            } else if !parts {
                encode!(pass, clip, 0..draws.len());
            }
            for (part, place) in boxes.iter().zip(&places) {
                tiles.as_ref().unwrap().look(&mut pass, *part, *place);
                encode!(pass, clip, (0..draws.len()).filter(|i| shows(&draws[*i], part)));
            }
            if let Some((_, [x, y, w, h])) = extra {
                pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0., 1.);
                pass.set_scissor_rect(x, y, w, h);
                encode!(pass, clip, std::iter::once(draws.len()));
            }
        }
        drop(pass);
        if layers {
            let sheet = tiles.as_ref().map_or(dst, |t| &t.tile);
            for ((_, src), cell) in self.fades.iter().zip(&cells[at as usize * LANES..]) {
                let [x, y, width, height] = cell.map(|n| n * fine);
                encoder.copy_texture_to_texture(
                    src.texture().as_image_copy(),
                    TexelCopyTextureInfo { origin: Origin3d { x, y, z: 0 }, ..sheet.texture().as_image_copy() },
                    Extent3d { width, height, depth_or_array_layers: 1 },
                );
            }
            if at + 1 < count {
                continue;
            }
        }
        if let Some(tiles) = &tiles {
            let put: Vec<_> = if parts {
                boxes.iter().copied().zip(places.iter().copied()).collect()
            } else if !cells.is_empty() {
                vec![([0, 0, size.width, size.height], [0; 2])]
            } else {
                vec![(tiles.part(at), [0; 2])]
            };
            if copy {
                // The resolve already produced one texel per destination pixel.
                for ([x, y, width, height], [sx, sy]) in put {
                    encoder.copy_texture_to_texture(
                        TexelCopyTextureInfo { origin: Origin3d { x: sx, y: sy, z: 0 }, ..tiles.tile.texture().as_image_copy() },
                        TexelCopyTextureInfo { origin: Origin3d { x, y, z: 0 }, ..dst.texture().as_image_copy() },
                        Extent3d { width, height, depth_or_array_layers: 1 },
                    );
                }
            } else {
                tiles.put(d, encoder, &self.gather[&fine], dst, &put, (layers || at == 0) && (!parts || boxes == [[0, 0, size.width, size.height]]));
            }
        }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn area(t: &Triangles) -> f32 {
        t.indices
            .chunks_exact(3)
            .map(|tri| {
                let [a, b, c] = [0, 1, 2].map(|i| t.vertices[tri[i] as usize]);
                ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() * 0.5
            })
            .sum()
    }

    fn batch_sources(n: usize) -> Vec<Source> {
        let mut t = Triangles::new();
        t.vertices = vec![[0.; 8]; 3];
        t.indices = vec![0, 1, 2];
        let t = Arc::new(t);
        (0..n)
            .map(|i| Source::new(t.clone(), Affine::translate((i as f64, 0.)), i as u32))
            .collect()
    }

    #[test]
    fn batch_edit_and_visibility_keep_absolute_index_ranges() {
        let old = batch_sources(8);
        let mut locations = Locations::default();
        locations.prepend(1, 12, &old[4..]);
        locations.prepend(0, 18, &old[..4]); // Already a slice starting at 6.
        let mut visible = old[1..].to_vec();
        visible[1].m = Affine::translate((99., 0.));
        let plan = pieces(&mut visible, &mut locations);
        assert_eq!(
            plan.iter().map(|p| (p.len, p.reuse)).collect::<Vec<_>>(),
            [
                (1, Some((0, 9))),
                (1, None),
                (1, Some((0, 15))),
                (4, Some((1, 0)))
            ]
        );
        assert_eq!(
            vertex_bounds(visible[3..].iter().flat_map(Source::vertices)),
            Rect::new(4., 0., 7., 0.)
        );
    }

    #[test]
    fn batch_duplicates_stay_contiguous_and_reorders_compact() {
        let mut old = batch_sources(100);
        old.extend_from_within(..);
        let mut locations = Locations::default();
        locations.prepend(0, 600, &old);
        assert_eq!(
            pieces(&mut old, &mut locations),
            [Piece {
                len: 200,
                bytes: 200 * old[0].bytes(),
                reuse: Some((0, 0))
            }]
        );
        old.reverse();
        assert_eq!(
            pieces(&mut old, &mut locations),
            [Piece {
                len: 200,
                bytes: 200 * old[0].bytes(),
                reuse: None
            }]
        );
    }

    #[test]
    fn a_run_of_large_numbers_shares_buffers() {
        let mut run = batch_sources(100);
        for source in &mut run {
            source.room = [640, 1800];
        }
        let plan = pieces(&mut run, &mut Locations::default());
        assert!(plan.len() <= 6);
        assert_eq!(plan.iter().map(|p| p.len).sum::<usize>(), run.len());
        assert!(plan.iter().all(|p| p.bytes <= BATCH_BYTES));
    }

    #[test]
    fn batch_sliding_window_bounds_draws_and_uploads() {
        let sources = batch_sources(1300);
        let mut locations = Locations::default();
        let mut uploaded = 0;
        let bytes = sources[0].bytes();
        for (step, visible) in sources.windows(1200).enumerate() {
            let plan = pieces(&mut visible.to_vec(), &mut locations);
            assert!(plan.len() <= 3 * (1200 * bytes).div_ceil(BATCH_BYTES) + 8);
            assert_eq!(plan.iter().map(|p| p.len).sum::<usize>(), visible.len());
            locations = Locations::default();
            let mut end = visible.len();
            for (i, p) in plan.iter().enumerate().rev() {
                assert!(p.bytes <= BATCH_BYTES);
                let first = p.reuse.map_or(0, |(_, first)| first);
                locations.prepend(i, first + 3 * p.len as u32, &visible[end - p.len..end]);
                end -= p.len;
                if step > 0 && p.reuse.is_none() {
                    uploaded += p.bytes;
                }
            }
        }
        // Allow periodic compaction, but never a rolling full-window upload.
        assert!(uploaded < 10 * 1200 * bytes);
    }

    #[test]
    fn point_uploads_follow_the_last_live_prefix() {
        let old = vec![[0., 0.]; 100_000];
        assert!(point_ranges(&old, &old[..20]).is_empty());
        assert_eq!(point_ranges(&old[..20], &old), vec![20..100_000]);
        let mut next = old.clone();
        for i in (0..next.len()).step_by(625) {
            next[i][1] = 1.;
        }
        let changes = point_ranges(&old, &next);
        assert_eq!(changes.len(), 160);
        assert_eq!(changes.iter().map(|r| r.len()).sum::<usize>(), 160);
        next.fill([2., 3.]);
        assert_eq!(point_ranges(&old, &next), vec![0..100_000]);
        for i in (0..next.len()).step_by(2) {
            next[i] = old[i];
        }
        assert_eq!(point_ranges(&old, &next), vec![1..100_000]);
    }

    #[test]
    fn color_composites_only_consume_an_isolated_backdrop() {
        use peniko::{BlendMode, Compose, Mix};
        let outer = Effect::Blend(BlendMode::default());
        let mask = Effect::Blend(BlendMode::new(Mix::Normal, Compose::SrcIn));
        let sheen = Effect::Blend(BlendMode::new(Mix::SoftLight, Compose::SrcOver));
        assert_eq!(isolated_pair(outer, mask), Some(Composite::SourceIn));
        assert_eq!(isolated_pair(outer, sheen), Some(Composite::SoftLight));
        assert_eq!(isolated_pair(mask, sheen), None);
        assert_eq!(isolated_pair(Effect::Opacity(0.5), mask), None);
        assert_eq!(isolated_pair(outer, outer), None);
    }

    #[test]
    fn composite_bounds_round_out_and_clip_to_target() {
        let draw = |x| Draw {
            mesh: None,
            m: Affine::translate((x, 5.25)) * Affine::scale_non_uniform(8.5, 10.),
            paint: Paint::Solid,
            mode: Mode::Over,
            frame: PAGE,
        };
        let size = Rect::new(0., 0., 32., 20.);
        assert_eq!(
            composite_rect(&[draw(1.25), draw(27.)], &[size]),
            Rect::new(1., 5., 32., 16.)
        );
        assert!(composite_rect(&[draw(-20.)], &[size]).is_zero_area());
        assert!(composite_rect(&[], &[size]).is_zero_area());
    }

    #[test]
    fn shared_translations_and_style_changes_have_independent_offsets() {
        let mut words = vec![];
        assert_eq!(append_distinct(&mut words, [1., 2.]), 0);
        assert_eq!(append_distinct(&mut words, [1., 2.]), 0);
        assert_eq!(append_distinct(&mut words, [2., 3.]), 8);
        let mut moved = words.clone();
        moved[2..].copy_from_slice(&[10., 11.]);
        words.extend([5.; 18]);
        moved.extend([5.; 18]);
        assert_eq!(crate::retained_buffer::changed_range(&words, &moved), 2..4);
        assert!(crate::retained_buffer::changed_range(&words, &words).is_empty());
        assert_eq!(
            crate::retained_buffer::changed_range(&words, &moved[..4]),
            0..4
        );
    }

    #[test]
    fn glyph_contours_keep_their_fill_rule() {
        let mut path = Rect::new(0., 0., 10., 10.).to_path(0.1);
        path.extend(Rect::new(1., 1., 9., 9.).path_elements(0.1));
        for (rule, expected) in [(Fill::NonZero, 100.), (Fill::EvenOdd, 36.)] {
            let mut t = Triangles::new();
            triangulate(
                &mut t,
                &mut FillTessellator::new(),
                &path,
                rule,
                Affine::IDENTITY,
                Color::WHITE,
                0.1,
            );
            assert_eq!(area(&t), expected);
        }
    }

    #[test]
    fn a_page_target_survives_overlays_beside_it() {
        const M: u64 = 1 << 20;
        // A 5K page, then a small overlay in use now.
        assert!(surplus(&[14 * M, M]).is_empty());
        assert!(surplus(&[M, 14 * M]).is_empty());
        // Older small targets go first. The page and the current one stay.
        assert_eq!(surplus(&[4 * M, 14 * M, 6 * M, 3 * M, M]), [0, 2]);
        assert!(surplus(&[9 * M]).is_empty());
    }
    #[test]
    fn a_moved_view_shifts_geometry_and_scales_effects() {
        let anchor = Affine::new([1.5, 0., 0., 1.5, 40., -7.]);
        let pan = Affine::new([1.5, 0., 0., 1.5, 41.25, 9.]);
        let moved = shift(anchor, pan).unwrap();
        assert_eq!(moved.as_coeffs(), [1., 0., 0., 1., 1.25, 16.]);
        let zoom = Affine::new([3., 0., 0., 3., -20., 5.]);
        let p = Point::new(12., 34.);
        let scaled = shift(anchor, zoom).unwrap();
        assert!((scaled * (anchor * p) - zoom * p).hypot() < 1e-9);
        let Effect::Shadow(blur, offset, _) =
            Effect::Shadow(4., [3., -2.], Color::BLACK).shifted(scaled)
        else {
            unreachable!()
        };
        assert_eq!((blur, offset), (8., [6., -4.]));
        assert!(shift(Affine::scale(0.), zoom).is_none());
    }
    #[test]
    fn strokes_of_degenerate_cubics_stay_finite() {
        // From the Prussia coat of arms. The last digits decide whether kurbo fails.
        for p in [
            [
                (296.596, 481.461),
                (296.599, 481.461),
                (296.599, 481.461),
                (296.599, 481.461),
            ],
            [
                (435.2612, 1626.8959),
                (435.25739999999996, 1626.8919),
                (435.26120000000003, 1626.8959),
                (435.2574, 1626.8919),
            ],
        ] {
            let mut path = BezPath::new();
            path.move_to(p[0]);
            path.curve_to(p[1], p[2], p[3]);
            let style = kurbo::Stroke::new(0.1012);
            assert!(
                !kurbo::stroke(path.iter(), &style, &Default::default(), 0.1).is_finite(),
                "kurbo fixed {p:?}"
            );
            let mut t = Triangles::new();
            fill(
                &mut t,
                &mut FillTessellator::new(),
                &mut Letters::default(),
                &Shape::from(path),
                Some(&style),
                Fill::NonZero,
                Affine::IDENTITY,
                Color::WHITE,
                1.,
            );
            assert!(area(&t) > 0.005);
        }
        let mut t = Triangles::new();
        let mut bad = BezPath::new();
        bad.move_to((0., 0.));
        bad.line_to((f64::NAN, 1.));
        bad.line_to((2., 1.));
        triangulate(
            &mut t,
            &mut FillTessellator::new(),
            &bad,
            Fill::NonZero,
            Affine::IDENTITY,
            Color::WHITE,
            0.1,
        );
        assert!(t.indices.is_empty());
    }

    #[test]
    fn consecutive_rectangles_append_indices_and_keep_local_paint_coordinates() {
        let mut t = Triangles::new();
        for x in [0., 15.] {
            fill(
                &mut t,
                &mut FillTessellator::new(),
                &mut Letters::default(),
                &Shape::Rect(Rect::new(0., 0., 5., 2.)),
                None,
                Fill::NonZero,
                Affine::translate((x, 0.)),
                Color::WHITE,
                1.,
            );
        }
        assert_eq!(area(&t), 20.);
        assert_eq!(t.indices[6], 4);
        assert_eq!(t.vertices[4][..4], [15., 0., 0., 0.]);
    }

    #[test]
    fn only_aligned_coverage_can_skip_multisampling() {
        let mut s = Scene::default();
        for (offset, erase, ok) in [(2., false, true), (2.5, false, false), (2., true, false)] {
            s.image(
                TextureId(5),
                Affine::translate((offset, 0.)),
                Rect::new(0., 0., 16., 24.),
                Affine::IDENTITY,
                false,
                erase,
            );
            let Some(Op::Draw(d)) = s.ops.last() else {
                panic!()
            };
            assert_eq!(resolved(d), ok);
            let expected = if erase {
                None
            } else if ok {
                Some(DIRECT)
            } else {
                Some(COLOR_ONLY)
            };
            assert_eq!(common_pipeline(std::slice::from_ref(d)), expected);
            let mut clip = d.clone();
            clip.mode = Mode::Enter;
            assert_eq!(common_pipeline(&[d.clone(), clip]), None);
        }
    }

    #[test]
    fn segments_follow_the_items_they_draw() {
        let splice = |old: std::ops::Range<usize>, len, open: &[usize]| {
            let mut all = [0..0, 0..10, 10..20, 20..30];
            let touched = splice_segments(&mut all.iter_mut().collect::<Vec<_>>(), &old, len, open);
            touched.map(|t| (t, all[1..].to_vec()))
        };
        assert_eq!(splice(3..4, 3, &[]), Some((1..2, vec![0..12, 12..22, 22..32])));
        assert_eq!(splice(8..23, 1, &[]), Some((1..4, vec![0..9, 9..9, 9..16])));
        // Between two segments, at the start and at the end.
        assert_eq!(splice(10..10, 2, &[]), Some((2..3, vec![0..10, 10..22, 22..32])));
        assert_eq!(splice(0..0, 1, &[]), Some((1..2, vec![0..11, 11..21, 21..31])));
        assert_eq!(splice(30..30, 1, &[]), Some((3..4, vec![0..10, 10..20, 20..31])));
        // A new layer moves a boundary it would cross to its end.
        assert_eq!(splice(8..12, 4, &[1, 2, 3]), Some((1..3, vec![0..12, 12..20, 20..30])));
        assert_eq!(splice(8..23, 15, &(1..15).collect::<Vec<_>>()), Some((1..4, vec![0..23, 23..23, 23..30])));
        assert!(splice(8..12, 4, &[1, 3]).is_some());
        assert_eq!(splice(3..4, 5000, &[]), None);
    }
}
