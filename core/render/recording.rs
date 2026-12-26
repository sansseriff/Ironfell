//! Renderer-neutral 2D drawing intent.
//!
//! This is the seam described in `plans/vision/01_layered-architecture-overview.md`
//! (Layer 4, "presentation projections"). App code describes *what* to draw; a
//! backend decides *how*. This module knows nothing
//! about Bevy rendering.
//!
//! `kurbo` and `peniko` types are used directly rather than being re-wrapped.
//! They are the Linebender ecosystem's shared geometry and style vocabulary, not
//! renderer types, so
//! wrapping would add conversion cost and no isolation.
//!
use super::{ImageRef, UVec2};
use kurbo;
use peniko;

use kurbo::{Affine, BezPath, Circle, Line, Rect, RoundedRect, Shape as _, Stroke};
use peniko::{Color, Fill};
use std::sync::Arc;

/// A path shared with whoever made it (a packed path's cached outline, a
/// glyph run), so building, comparing and extracting display lists never
/// copies outlines (render-cache.md §4.2). Equal by identity first, then by
/// content.
#[derive(Clone, Debug)]
pub struct SharedPath(pub Arc<BezPath>);

impl PartialEq for SharedPath {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl std::ops::Deref for SharedPath {
    type Target = BezPath;
    fn deref(&self) -> &BezPath {
        &self.0
    }
}

/// A drawable outline, keeping its specific type so backends can take fast paths.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Rect(Rect),
    RoundedRect(RoundedRect),
    Circle(Circle),
    Line(Line),
    Path(SharedPath),
    /// A text's letters, each of which may be in many texts.
    Letters(Arc<iron_text::Ink>),
    Series(std::sync::Arc<iron_document::retained::Series>),
}

impl From<Rect> for Shape {
    fn from(v: Rect) -> Self {
        Self::Rect(v)
    }
}
impl From<RoundedRect> for Shape {
    fn from(v: RoundedRect) -> Self {
        Self::RoundedRect(v)
    }
}
impl From<Circle> for Shape {
    fn from(v: Circle) -> Self {
        Self::Circle(v)
    }
}
impl From<Line> for Shape {
    fn from(v: Line) -> Self {
        Self::Line(v)
    }
}
impl From<BezPath> for Shape {
    fn from(v: BezPath) -> Self {
        Self::Path(SharedPath(Arc::new(v)))
    }
}
impl From<Arc<iron_text::Ink>> for Shape {
    fn from(v: Arc<iron_text::Ink>) -> Self {
        Self::Letters(v)
    }
}
impl From<Arc<BezPath>> for Shape {
    fn from(v: Arc<BezPath>) -> Self {
        Self::Path(SharedPath(v))
    }
}

impl Shape {
    /// The outline as a path, borrowed where it is one.
    pub fn path(&self) -> std::borrow::Cow<'_, BezPath> {
        use std::borrow::Cow::*;
        match self {
            Self::Path(s) => Borrowed(&s.0),
            Self::Letters(s) => Borrowed(s.path()),
            other => Owned(other.to_path()),
        }
    }
    /// The outline as a path.
    pub fn to_path(&self) -> BezPath {
        match self {
            Self::Rect(s) => s.to_path(0.1),
            Self::RoundedRect(s) => s.to_path(0.1),
            Self::Circle(s) => s.to_path(0.1),
            Self::Line(s) => s.to_path(0.1),
            Self::Series(s) => (**s.fallback().outline()).clone(),
            Self::Path(s) => (*s.0).clone(),
            Self::Letters(s) => s.path().clone(),
        }
    }

    /// Untransformed bounds of the outline.
    pub fn bounding_box(&self) -> Rect {
        match self {
            Self::Rect(s) => s.bounding_box(),
            Self::RoundedRect(s) => s.bounding_box(),
            Self::Circle(s) => s.bounding_box(),
            Self::Line(s) => s.bounding_box(),
            Self::Series(s) => s.bounds,
            Self::Path(s) => s.bounding_box(),
            Self::Letters(s) => s.bounds(),
        }
    }
}

/// How a shape is coloured.
///
/// Solid colours and gradients share draw operations. Images can become variants here,
/// which is why call sites take `impl Into<Brush>` rather than a `Color`.
#[derive(Clone, Debug, PartialEq)]
pub enum Brush {
    Solid(Color),
    Gradient(peniko::Gradient),
}

impl From<peniko::Gradient> for Brush {
    fn from(v: peniko::Gradient) -> Self { Self::Gradient(v) }
}

impl From<Color> for Brush {
    fn from(v: Color) -> Self {
        Self::Solid(v)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureKind {
    /// A camera with the opaque canvas clear colour, sampled linearly.
    OpaqueCamera,
    /// A raster may be translucent. Keep its cells square under zoom.
    Raster,
}

/// One drawing operation, in painter order.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCmd {
    Fill {
        transform: Affine,
        brush: Brush,
        fill_rule: Fill,
        shape: Shape,
    },
    Stroke {
        transform: Affine,
        style: Stroke,
        brush: Brush,
        shape: Shape,
    },
    /// Another view's texture (a 3D composition seen from 2D, ECM §7.4):
    /// its top-left `size` texels drawn into the rectangle `(0, 0)–size`
    /// under `transform`. `version` changes whenever the texture's content
    /// does, so the list compares unequal and the view re-renders.
    Texture {
        transform: Affine,
        image: ImageRef,
        size: UVec2,
        version: u32,
        kind: TextureKind,
    },
    /// A rounded rectangle with a Gaussian blur.
    BlurredRect {
        transform: Affine,
        color: Color,
        rect: Rect,
        radius: f64,
        std_dev: f64,
    },
    /// Begin a layer whose content casts a drop shadow (a filter layer, for
    /// shapes the analytic shadow cannot draw). Offset and blur are in
    /// `transform`'s space; `bounds`, in the same space, covers the content
    /// and its shadow. Always balanced by [`DrawCmd::PopLayer`].
    PushShadow {
        transform: Affine,
        color: Color,
        offset: kurbo::Vec2,
        std_dev: f64,
        bounds: Rect,
    },
    /// Begin a clip layer. Always balanced by [`DrawCmd::PopLayer`].
    PushClip {
        transform: Affine,
        shape: Shape,
    },
    PushOpacity { opacity: f32, bounds: Rect },
    /// Begin a layer drawn blurred by a Gaussian of `std_dev`, in the space
    /// of `transform` (a layer blur, the `blur` facet). `bounds`, already in
    /// the list's space, covers what it draws and the blur's spread. Always
    /// balanced by [`DrawCmd::PopLayer`].
    PushBlur { transform: Affine, std_dev: f64, bounds: Rect },
    /// Begin a group composited with `mode` onto what is under it within
    /// the enclosing layer (a colour glyph's COLR composite). Always
    /// balanced by [`DrawCmd::PopLayer`].
    PushBlend { mode: peniko::BlendMode },
    PopLayer,
}

/// Past this many path elements, keep the layer: refilling the path on each
/// step of a fade costs more than compositing it.
const FOLD_ELEMENTS: usize = 1_000;

/// Move an opacity layer around a single fill or stroke into its colour. One
/// paint covers each pixel once, so the result is the same without the
/// layer's texture and pass. Clips between the two stay where they are.
pub fn fold_opacity(cmds: &mut Vec<DrawCmd>) {
    // Backwards, so nested layers fold from the inside out.
    for i in (0..cmds.len()).rev() {
        let DrawCmd::PushOpacity { opacity, .. } = cmds[i] else { continue };
        let clips = cmds[i + 1..].iter().take_while(|c| matches!(c, DrawCmd::PushClip { .. })).count();
        let at = i + 1 + clips;
        // The clips' pops and the layer's own.
        if !cmds.get(at + 1..at + 2 + clips).is_some_and(|c| c.iter().all(|c| matches!(c, DrawCmd::PopLayer))) {
            continue;
        }
        match &mut cmds[at] {
            DrawCmd::Fill { brush, shape, .. } | DrawCmd::Stroke { brush, shape, .. } => {
                // A series can draw overlapping markers as separate instances.
                if matches!(shape, Shape::Series(_)) || matches!(shape, Shape::Path(p) if p.elements().len() > FOLD_ELEMENTS) || matches!(shape, Shape::Letters(l) if l.path().elements().len() > FOLD_ELEMENTS) {
                    continue;
                }
                match brush {
                    Brush::Solid(c) => *c = c.multiply_alpha(opacity),
                    Brush::Gradient(g) => *g = std::mem::take(g).multiply_alpha(opacity),
                }
            }
            _ => continue,
        }
        cmds.remove(at + 1);
        cmds.remove(i);
    }
}

/// A recorded list of commands and what is derived from it, computed once
/// when the list changes and shared from then on: by the component, by the
/// backend's mirror, and by every view that draws the same chunk
/// (plans/specs/render-cache.md §4.2).
#[derive(Debug, Default, PartialEq)]
pub struct Recorded {
    pub(super) cmds: Vec<DrawCmd>,
    /// Each command's bounds in layer space, `None` for scope commands
    /// (opacity, blend, pop), which draw nothing themselves.
    cmd_bounds: Vec<Option<Rect>>,
    /// Their union: `None` for an empty list.
    bounds: Option<Rect>,
}

impl Recorded {
    /// Record what `f` draws.
    pub fn record(f: impl FnOnce(&mut DisplayListBuilder<'_>)) -> Recorded {
        let mut cmds = Vec::new();
        let mut builder = DisplayListBuilder { out: &mut cmds, depth: 0 };
        f(&mut builder);
        debug_assert_eq!(builder.depth, 0, "unbalanced clip scope in display list build");
        Recorded::of(cmds)
    }

    pub(crate) fn of(cmds: Vec<DrawCmd>) -> Recorded {
        let cmd_bounds: Vec<Option<Rect>> = cmds.iter().map(cmd_bounds).collect();
        let bounds = cmd_bounds.iter().flatten().copied().reduce(|a, b| a.union(b));
        Recorded { cmds, cmd_bounds, bounds }
    }

    pub fn cmds(&self) -> &[DrawCmd] {
        &self.cmds
    }

    /// The same commands with every colour mixed `amount` of the way toward
    /// `tint`, alpha kept: how the render inspector colours a chunk
    /// (plans/specs/render-inspector.md §2). Shapes and bounds are shared.
    pub fn tinted(&self, tint: [f32; 3], amount: f32) -> Recorded {
        use peniko::color::{DynamicColor, Srgb};
        let mix = |c: Color| {
            let [r, g, b, a] = c.components;
            Color::new([r + (tint[0] - r) * amount, g + (tint[1] - g) * amount, b + (tint[2] - b) * amount, a])
        };
        let brush = |b: &Brush| match b {
            Brush::Solid(c) => Brush::Solid(mix(*c)),
            Brush::Gradient(g) => {
                let mut g = g.clone();
                for stop in g.stops.iter_mut() {
                    stop.color = DynamicColor::from_alpha_color(mix(stop.color.to_alpha_color::<Srgb>()));
                }
                Brush::Gradient(g)
            }
        };
        let cmds = self
            .cmds
            .iter()
            .map(|c| match c {
                DrawCmd::Fill { transform, brush: b, fill_rule, shape } => DrawCmd::Fill { transform: *transform, brush: brush(b), fill_rule: *fill_rule, shape: shape.clone() },
                DrawCmd::Stroke { transform, style, brush: b, shape } => DrawCmd::Stroke { transform: *transform, style: style.clone(), brush: brush(b), shape: shape.clone() },
                DrawCmd::BlurredRect { transform, color, rect, radius, std_dev } => DrawCmd::BlurredRect { transform: *transform, color: mix(*color), rect: *rect, radius: *radius, std_dev: *std_dev },
                other => other.clone(),
            })
            .collect();
        Recorded { cmds, cmd_bounds: self.cmd_bounds.clone(), bounds: self.bounds }
    }

    /// Each command's bounds, alongside [`Recorded::cmds`].
    pub fn cmd_bounds(&self) -> &[Option<Rect>] {
        &self.cmd_bounds
    }

    /// Conservative bounds of everything this list draws, in layer space.
    ///
    /// `None` for an empty list. Clips are treated as content rather than as
    /// intersections, so the result can be larger than what is actually
    /// painted — never smaller, which is the direction that keeps callers
    /// correct. It culls a layer whose bounds miss the viewport, and is where
    /// a damage rect and a raster's size and placement come from.
    pub fn bounds(&self) -> Option<Rect> {
        self.bounds
    }
}

/// One command's bounds in layer space; see [`Recorded::bounds`].
fn cmd_bounds(cmd: &DrawCmd) -> Option<Rect> {
    Some(match cmd {
        DrawCmd::Fill { transform, shape, .. } | DrawCmd::PushClip { transform, shape } => transform.transform_rect_bbox(shape.bounding_box()),
        DrawCmd::Stroke { transform, style, shape, .. } => {
            // Inflate by half the stroke width before mapping, so the
            // outset is measured in the space the width is defined in.
            // A miter reaches up to `miter_limit` half-widths out and a
            // square cap √2: bounds that missed them would cut them off at
            // a raster tile's edge.
            let reach = match style.join {
                kurbo::Join::Miter => style.miter_limit.max(std::f64::consts::SQRT_2),
                _ if style.start_cap == kurbo::Cap::Square || style.end_cap == kurbo::Cap::Square => std::f64::consts::SQRT_2,
                _ => 1.0,
            };
            let half = style.width * 0.5 * reach;
            transform.transform_rect_bbox(shape.bounding_box().inflate(half, half))
        }
        DrawCmd::Texture { transform, size, .. } => transform.transform_rect_bbox(Rect::new(0.0, 0.0, size.x as f64, size.y as f64)),
        DrawCmd::BlurredRect { transform, rect, std_dev, .. } => {
            let pad = 3.0 * std_dev;
            transform.transform_rect_bbox(rect.inflate(pad, pad))
        }
        DrawCmd::PushShadow { transform, bounds, .. } => transform.transform_rect_bbox(*bounds),
        DrawCmd::PushBlur { bounds, .. } => *bounds,
        DrawCmd::PushOpacity { .. } | DrawCmd::PushBlend { .. } | DrawCmd::PopLayer => return None,
    })
}

/// Records commands into a [`DisplayList`].
pub struct DisplayListBuilder<'a> {
    pub(super) out: &'a mut Vec<DrawCmd>,
    pub(super) depth: u32,
}

impl DisplayListBuilder<'_> {
    /// Fill `shape`, using the non-zero rule.
    pub fn fill(&mut self, transform: Affine, brush: impl Into<Brush>, shape: impl Into<Shape>) {
        self.fill_with_rule(transform, brush, Fill::NonZero, shape);
    }

    pub fn fill_with_rule(
        &mut self,
        transform: Affine,
        brush: impl Into<Brush>,
        fill_rule: Fill,
        shape: impl Into<Shape>,
    ) {
        self.out.push(DrawCmd::Fill {
            transform,
            brush: brush.into(),
            fill_rule,
            shape: shape.into(),
        });
    }

    pub fn stroke(
        &mut self,
        transform: Affine,
        style: Stroke,
        brush: impl Into<Brush>,
        shape: impl Into<Shape>,
    ) {
        self.out.push(DrawCmd::Stroke {
            transform,
            style,
            brush: brush.into(),
            shape: shape.into(),
        });
    }

    /// Draw another view's texture; see [`DrawCmd::Texture`].
    pub fn texture(&mut self, transform: Affine, image: ImageRef, size: UVec2, version: u32, kind: TextureKind) {
        self.out.push(DrawCmd::Texture { transform, image, size, version, kind });
    }

    /// A rect's analytic drop shadow; see [`DrawCmd::BlurredRect`].
    pub fn blurred_rect(&mut self, transform: Affine, color: Color, rect: Rect, radius: f64, std_dev: f64) {
        self.out.push(DrawCmd::BlurredRect { transform, color, rect, radius, std_dev });
    }

    /// Run `f` with what it draws casting a drop shadow; see
    /// [`DrawCmd::PushShadow`]. Scoped, as [`Self::clipped`] is.
    pub fn shadowed(&mut self, transform: Affine, color: Color, offset: kurbo::Vec2, std_dev: f64, bounds: Rect, f: impl FnOnce(&mut Self)) {
        self.out.push(DrawCmd::PushShadow { transform, color, offset, std_dev, bounds });
        self.depth += 1;
        f(self);
        self.depth -= 1;
        self.out.push(DrawCmd::PopLayer);
    }

    /// Run `f` with what it draws blurred; see [`DrawCmd::PushBlur`]. The
    /// layer's bounds are what `f` drew, spread by 3σ (σ mapped through
    /// `transform`). Scoped, as [`Self::clipped`] is.
    pub fn blurred(&mut self, transform: Affine, std_dev: f64, f: impl FnOnce(&mut Self)) {
        if std_dev <= 0.0 {
            f(self);
            return;
        }
        let at = self.out.len();
        self.out.push(DrawCmd::PushBlur { transform, std_dev, bounds: Rect::ZERO });
        self.depth += 1;
        f(self);
        self.depth -= 1;
        self.out.push(DrawCmd::PopLayer);
        let drawn = self.out[at + 1..].iter().filter_map(cmd_bounds).reduce(|a, b| a.union(b));
        let Some(drawn) = drawn else {
            self.out.truncate(at);
            return;
        };
        let [a, b, c, d, ..] = transform.as_coeffs();
        let scale = (a * a + b * b).sqrt().max((c * c + d * d).sqrt());
        let pad = 3.0 * std_dev * scale;
        if let DrawCmd::PushBlur { bounds, .. } = &mut self.out[at] {
            *bounds = drawn.inflate(pad, pad);
        }
    }

    /// Composite the scope once, so overlapping children share one opacity.
    pub fn opacity(&mut self, opacity: f32, bounds: Rect, f: impl FnOnce(&mut Self)) {
        if opacity >= 1.0 { f(self); return; }
        if opacity <= 0.0 { return; }
        self.out.push(DrawCmd::PushOpacity { opacity, bounds });
        self.depth += 1;
        f(self);
        self.depth -= 1;
        self.out.push(DrawCmd::PopLayer);
    }

    /// Composite what `f` draws onto what is under it with `mode`; see
    /// [`DrawCmd::PushBlend`]. Scoped, as [`Self::clipped`] is.
    pub fn blended(&mut self, mode: peniko::BlendMode, f: impl FnOnce(&mut Self)) {
        self.out.push(DrawCmd::PushBlend { mode });
        self.depth += 1;
        f(self);
        self.depth -= 1;
        self.out.push(DrawCmd::PopLayer);
    }

    /// Run `f` with everything it draws clipped to `shape`.
    ///
    /// Scoped rather than exposing raw push/pop, because an unbalanced pair is
    /// silent in one backend and a panic in another.
    pub fn clipped(
        &mut self,
        transform: Affine,
        shape: impl Into<Shape>,
        f: impl FnOnce(&mut Self),
    ) {
        self.out.push(DrawCmd::PushClip {
            transform,
            shape: shape.into(),
        });
        self.depth += 1;
        f(self);
        self.depth -= 1;
        // A hidden overlay often records just its panel clip. Removing
        // empty scopes here also removes nested empty clips, inside out.
        if matches!(self.out.last(), Some(DrawCmd::PushClip { .. })) {
            self.out.pop();
        } else {
            self.out.push(DrawCmd::PopLayer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_nested_clips_leave_no_coverage() {
        let rec = Recorded::record(|b| b.clipped(Affine::IDENTITY, Rect::new(0.,0.,20.,20.), |b| {
            b.clipped(Affine::IDENTITY, Rect::new(0.,0.,10.,10.), |_| {});
        }));
        assert!(rec.cmds().is_empty());
        assert_eq!(rec.bounds(), None);
    }

    #[test]
    fn a_blur_layer_covers_what_it_drew_and_its_spread() {
        let rec = Recorded::record(|b| {
            b.blurred(Affine::scale(2.0), 4.0, |b| b.fill(Affine::IDENTITY, Color::BLACK, Rect::new(10.0, 10.0, 20.0, 20.0)));
            // Nothing drawn: no layer at all.
            b.blurred(Affine::IDENTITY, 4.0, |_| {});
        });
        let cmds = rec.cmds();
        assert_eq!(cmds.len(), 3, "{cmds:?}");
        let DrawCmd::PushBlur { bounds, .. } = &cmds[0] else { panic!("{cmds:?}") };
        // σ 4 in a 2× space spreads 3σ = 24 list px.
        assert_eq!(*bounds, Rect::new(-14.0, -14.0, 44.0, 44.0));
    }
}

#[cfg(test)]
mod fold_tests {
    use super::*;

    fn paint(alpha: f32) -> DrawCmd {
        DrawCmd::Fill {
            transform: Affine::IDENTITY,
            brush: Color::new([1., 0.5, 0., alpha]).into(),
            fill_rule: Fill::NonZero,
            shape: Rect::new(0., 0., 4., 4.).into(),
        }
    }
    fn layer(opacity: f32) -> DrawCmd {
        DrawCmd::PushOpacity { opacity, bounds: Rect::ZERO }
    }
    fn clip() -> DrawCmd {
        DrawCmd::PushClip { transform: Affine::IDENTITY, shape: Rect::new(0., 0., 2., 2.).into() }
    }
    fn folded(mut cmds: Vec<DrawCmd>) -> Vec<DrawCmd> {
        fold_opacity(&mut cmds);
        cmds
    }

    #[test]
    fn opacity_around_one_paint_becomes_its_colour() {
        use DrawCmd::PopLayer as Pop;
        assert_eq!(folded(vec![layer(0.5), paint(0.5), Pop]), [paint(0.25)]);
        assert_eq!(folded(vec![layer(0.5), layer(0.5), paint(1.), Pop, Pop]), [paint(0.25)]);
        assert_eq!(folded(vec![layer(0.5), clip(), paint(1.), Pop, Pop]), [clip(), paint(0.5), Pop]);
        assert_eq!(folded(vec![clip(), layer(0.5), paint(1.), Pop, Pop]), [clip(), paint(0.5), Pop]);
    }

    #[test]
    fn overlapping_paints_and_split_layers_keep_their_layer() {
        use DrawCmd::PopLayer as Pop;
        for cmds in [
            vec![layer(0.5), paint(1.), paint(1.), Pop],
            // A layer that later items close.
            vec![layer(0.5), paint(1.)],
            vec![layer(0.5), clip(), paint(1.), Pop],
            vec![layer(0.5), clip(), paint(1.), Pop, paint(1.), Pop],
            vec![layer(0.5), DrawCmd::PushBlur { transform: Affine::IDENTITY, std_dev: 2., bounds: Rect::ZERO }, paint(1.), Pop, Pop],
        ] {
            assert_eq!(folded(cmds.clone()), cmds);
        }
    }
}
