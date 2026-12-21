//! Painter-ordered drawing leaves of a settled composition. Register Inter
//! before settling so layout and the glyph outlines use the same metrics.
use crate::display_list::{DisplayListBuilder, DrawCmd, Recorded, Shape};
use iron_document::{
    Leaf, NodeId, Store, Value, appearance::ClipFrame, composition, contour, expand, facet::Frame,
    geometry, shape, slider, text,
};
use kurbo::{Affine, Cap, Ellipse, Join, ParamCurveArclen, Rect, Shape as _, Stroke};
use peniko::{Color, Fill};

pub struct Item {
    pub id: NodeId,
    pub world: Affine,
    pub bounds: Rect,
    pub embed: bool,
    pub alpha: f32,
    pub commands: Vec<DrawCmd>,
    inherited: Option<(Affine, f32)>,
}

pub fn project(doc: &Store, page: NodeId) -> Vec<Item> {
    project_tracked(doc, page, &mut Default::default())
}

pub fn project_tracked(
    doc: &Store,
    page: NodeId,
    reads: &mut std::collections::HashSet<NodeId>,
) -> Vec<Item> {
    let mut scene = Scene {
        reads,
        doc,
        items: Vec::new(),
        clips: Vec::new(),
    };
    scene.children(page, Affine::IDENTITY, 1.0, 0);
    scene.items
}

impl Item {
    // Only fixed-membership leaves can reuse the inherited state. Parents,
    // clipped occurrences and changes in visibility require a fresh traversal.
    pub fn refresh(&self, doc: &Store) -> Option<Self> {
        let (base, alpha) = self.inherited?;
        let mut scene = Scene {
            doc,
            reads: &mut Default::default(),
            items: Vec::new(),
            clips: Vec::new(),
        };
        scene.visit(self.id, base, alpha, 0);
        let item = scene.items.pop()?;
        (item.id == self.id && item.inherited.is_some() && scene.items.is_empty()).then_some(item)
    }
}

struct Scene<'a> {
    doc: &'a Store,
    reads: &'a mut std::collections::HashSet<NodeId>,
    items: Vec<Item>,
    clips: Vec<(Affine, Shape)>,
}

impl Scene<'_> {
    fn children(&mut self, parent: NodeId, base: Affine, alpha: f32, depth: usize) {
        let doc = self.doc;
        let tree = doc.tree();
        self.reads.insert(parent);
        let repeated = expand::is_item_owner(tree, parent);
        for &id in tree.children(parent).iter() {
            // Only the generated items draw, never their prototypes.
            if repeated && id.item_of(parent).is_none() {
                continue;
            }
            self.visit(id, base, alpha, depth);
        }
    }

    fn visit(&mut self, id: NodeId, base: Affine, alpha: f32, depth: usize) {
        let doc = self.doc;
        let tree = doc.tree();
        let Some(node) = tree.live(id) else { return };
        let ty = node.ty.name();
        self.reads.insert(id);
        let world = base * Affine::new(doc.local_affine(id).0);
        if !world.is_finite() || world.determinant() == 0.0 {
            return;
        }
        let mut paint = Paint { doc, id, alpha };
        paint.alpha *= paint.num("appearance.opacity", 1.0).clamp(0.0, 1.0) as f32;
        if paint.alpha == 0.0 {
            return;
        }
        let outer = self.clips.len();
        if let Some(f) = ClipFrame::read(doc, id) {
            let r = Rect::new(0.0, 0.0, f.w, f.h);
            let clip: Shape = if f.ellipse {
                Ellipse::from_rect(r).to_path(0.1).into()
            } else if f.radius > 0.0 {
                r.to_rounded_rect(f.radius).into()
            } else {
                r.into()
            };
            self.clips.push((world, clip));
        }
        if ty == "embed" {
            if let Some((_, _, w, h)) = composition::embed_3d_extent(doc, id) {
                let bounds = Rect::new(0., 0., w, h);
                let border = Recorded::record(|b| {
                    b.stroke(
                        Affine::IDENTITY,
                        Stroke::new(1.),
                        Color::new([0.55, 0.57, 0.62, paint.alpha]),
                        bounds,
                    );
                });
                self.push(id, world, bounds, border, Some(paint.alpha), None);
            } else if depth < 32
                && let Some(source) = composition::embedded(tree, id)
            {
                if let Some(frame) = tree.get::<Frame>(id) {
                    let n = |v: &iron_document::Slot| {
                        v.constant().and_then(Value::as_f64).unwrap_or(0.)
                    };
                    let r = Rect::new(n(&frame.x0), n(&frame.y0), n(&frame.x1), n(&frame.y1));
                    self.clips.push((world, r.into()));
                }
                self.children(source, world, paint.alpha, depth + 1);
            }
        } else if let Some(template) = expand::reference_template(tree, id) {
            if depth < 32 {
                self.children(template, world, paint.alpha, depth + 1);
            }
        } else {
            if matches!(ty, "rect" | "ellipse" | "path" | "text" | "slider") {
                let list = Recorded::record(|b| paint.draw(b, ty));
                if let Some(bounds) = list.bounds() {
                    self.push(
                        id,
                        world,
                        bounds,
                        list,
                        None,
                        (self.clips.is_empty() && tree.children(id).is_empty())
                            .then_some((base, alpha)),
                    );
                }
            }
            self.children(id, world, paint.alpha, depth);
        }
        self.clips.truncate(outer);
    }

    // Each retained leaf must be independently replayable under its ancestors' clips.
    fn push(
        &mut self,
        id: NodeId,
        world: Affine,
        bounds: Rect,
        list: Recorded,
        embed: Option<f32>,
        inherited: Option<(Affine, f32)>,
    ) {
        let mut visible = bounds;
        let mut commands = Vec::with_capacity(list.cmds().len() + 2 * self.clips.len());
        for (basis, shape) in &self.clips {
            let transform = world.inverse() * *basis;
            let rect = transform.transform_rect_bbox(shape.bounding_box());
            visible = visible.intersect(rect);
            if visible.is_zero_area() {
                return;
            }
            commands.push(DrawCmd::PushClip {
                transform,
                shape: shape.clone(),
            });
        }
        commands.extend_from_slice(list.cmds());
        commands.extend(self.clips.iter().map(|_| DrawCmd::PopLayer));
        self.items.push(Item {
            id,
            world,
            bounds: if embed.is_some() { bounds } else { visible },
            embed: embed.is_some(),
            alpha: embed.unwrap_or(1.),
            commands,
            inherited,
        });
    }
}

struct Paint<'a> {
    doc: &'a Store,
    id: NodeId,
    alpha: f32,
}

impl Paint<'_> {
    fn get(&self, path: &str) -> Option<Value> {
        self.doc
            .resolved(self.id, path.parse().expect("declared leaf"))
    }

    fn num(&self, path: &str, default: f64) -> f64 {
        self.get(path)
            .and_then(|v| v.as_f64())
            .filter(|n| n.is_finite())
            .unwrap_or(default)
    }

    fn word(&self, path: &str) -> String {
        self.get(path)
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    fn ink(&self, mut rgba: [f32; 4]) -> Option<Color> {
        rgba[3] *= self.alpha;
        (rgba[3] > 0.).then(|| Color::new(rgba))
    }

    fn color(&self, path: &str) -> Option<Color> {
        self.ink(self.get(path)?.as_color()?)
    }

    fn draw(&self, b: &mut DisplayListBuilder<'_>, ty: &str) {
        if ty == "slider" {
            return self.slider(b);
        }
        let fill = self
            .get("fill.color")
            .and_then(|v| v.as_color())
            .and_then(|mut c| {
                c[3] *= self.num("fill.opacity", 1.).clamp(0., 1.) as f32;
                self.ink(c)
            });
        let stroke = self
            .color("stroke.color")
            .filter(|_| self.num("stroke.width", 1.) > 0.);
        let at = Affine::IDENTITY;
        if ty == "text" {
            if text::content(self.doc, self.id).is_empty() {
                return;
            }
            let m = text::measure(self.doc, self.id);
            let offset = Affine::translate(m.offset);
            for p in m.layout.paints.iter() {
                if let iron_text::TextPaint::Fill { color, path } = p {
                    let ink = match color {
                        Some(c) => self.ink(*c),
                        None => fill,
                    };
                    if let Some(c) = ink {
                        b.fill(offset, c, path.clone());
                    }
                    if let Some(c) = stroke {
                        b.stroke(offset, self.style(&path.clone().into()), c, path.clone());
                    }
                }
            }
            return;
        }
        if fill.is_none() && stroke.is_none() {
            return;
        }
        let outline: Shape = if ty == "path" {
            let g = contour::geometry(self.doc, self.id);
            if let Some(s) = g.series() {
                Shape::Series(s.clone())
            } else {
                if let Some(c) = fill
                    && !g.fill_outline().elements().is_empty()
                {
                    let rule = match contour::fill_rule(self.doc, self.id) {
                        contour::FillRule::EvenOdd => Fill::EvenOdd,
                        _ => Fill::NonZero,
                    };
                    b.fill_with_rule(at, c, rule, g.fill_outline().clone());
                }
                if g.outline().elements().is_empty() {
                    return;
                }
                g.outline().clone().into()
            }
        } else {
            let shape: Shape = if ty == "rect" {
                let (w, h) = (self.num("size.w", 100.), self.num("size.h", 100.));
                let rect = Rect::new(0., 0., w, h);
                let radii = ["corners.tl", "corners.tr", "corners.br", "corners.bl"]
                    .map(|p| self.num(p, 0.));
                let [tl, tr, br, bl] = shape::clamp_radii(w, h, radii);
                if radii == [0.; 4] {
                    rect.into()
                } else {
                    rect.to_rounded_rect((tl, tr, br, bl)).into()
                }
            } else {
                let Some(contours) = shape::outline(self.doc, self.id) else {
                    return;
                };
                shape::to_bez(&contours).into()
            };
            if let Some(c) = fill {
                b.fill(at, c, shape.clone());
            }
            shape
        };
        if let Some(c) = stroke {
            let style = self.style(&outline);
            let start = self.num("trim.start", 0.);
            let end = self.num("trim.end", 1.);
            if start > 0. || end < 1. {
                let mode = geometry::TrimMode::named(&self.word("trim.mode"));
                let path = geometry::trim(
                    &outline.to_path(),
                    start,
                    end,
                    self.num("trim.offset", 0.),
                    mode,
                );
                if !path.elements().is_empty() {
                    b.stroke(at, style, c, path);
                }
            } else {
                b.stroke(at, style, c, outline);
            }
        }
    }

    fn style(&self, outline: &Shape) -> Stroke {
        let join = match self.word("stroke.join").as_str() {
            "miter" => Join::Miter,
            "bevel" => Join::Bevel,
            _ => Join::Round,
        };
        let cap = match self.word("stroke.cap").as_str() {
            "butt" => Cap::Butt,
            "square" => Cap::Square,
            _ => Cap::Round,
        };
        let style = Stroke::new(self.num("stroke.width", 1.))
            .with_join(join)
            .with_caps(cap)
            .with_miter_limit(self.num("stroke.miter", 4.));
        let mut dash: Vec<f64> = self
            .word("stroke.dash")
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|v| v.parse().ok())
            .collect();
        if dash.iter().all(|d| *d == 0.) || dash.iter().any(|d| *d < 0. || !d.is_finite()) {
            return style;
        }
        let nominal = self.num("stroke.path_length", 0.);
        let mut offset = self.num("stroke.dash_offset", 0.);
        if nominal > 0. {
            let len: f64 = outline.to_path().segments().map(|s| s.arclen(1e-3)).sum();
            if len > 0. {
                offset *= len / nominal;
                for d in &mut dash {
                    *d *= len / nominal;
                }
            }
        }
        style.with_dashes(offset, dash)
    }

    fn slider(&self, b: &mut DisplayListBuilder<'_>) {
        let (w, h) = (self.num("size.w", 200.), self.num("size.h", 24.));
        let (min, max) = (self.num("slider.min", 0.), self.num("slider.max", 1.));
        let value = self
            .doc
            .presented_number(Leaf {
                node: self.id,
                path: "slider.value".parse().unwrap(),
            })
            .unwrap_or(0.);
        let t = if max > min {
            ((value - min) / (max - min)).clamp(0., 1.)
        } else {
            0.
        };
        let at = Affine::IDENTITY;
        let thumb = slider::thumb(w, h, t);
        let track = self.color("slider.track_color");
        if let Some(c) = track {
            b.fill(at, c, slider::track(w, h));
        }
        if t > 0.
            && let Some(c) = self.color("slider.color")
        {
            b.fill(at, c, slider::track(w * t, h));
        }
        if let Some(c) = self.color("slider.thumb_color") {
            b.fill(at, c, thumb);
        }
        if let Some(c) = track {
            b.stroke(at, Stroke::new(0.75), c, thumb);
        }
    }
}
