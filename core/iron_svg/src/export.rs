//! SVG out: a composition, or some of its nodes, from resolved values.
//!
//! One element per node, in painter order, each tagged with Iron's data
//! (see the crate docs). Strokes are drawn as Iron draws them, with round
//! joins and caps; a shadow is an `feDropShadow` on a wrapper `<g>` in the
//! shape's parent space, which is where Iron offsets it.

use iron_document::Tree;
use crate::{exact, num, Cut, Cuts};
use iron_document::composition::{self, Dims};
use iron_document::contour;
use iron_document::shape;
use iron_document::{Affine2, FacetKind, NodeId, Store, Value};
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape as _, Vec2};
use std::collections::{BTreeMap, BTreeSet};

/// What to export.
#[derive(Clone, Debug)]
pub enum Scope {
    /// A 2D composition's content, in its own space.
    Composition(NodeId),
    /// These nodes (the selection), each where it sits in its composition.
    Nodes(Vec<NodeId>),
}

/// The SVG text, and what it could not carry.
#[derive(Clone, Debug)]
pub struct Export {
    pub svg: String,
    pub cuts: Vec<Cut>,
}

/// Deepest nesting of embeds written, as drawn (`document_bridge::nest`).
const MAX_DEPTH: u32 = 8;

/// Export `scope` from `store` as SVG text.
pub fn export(store: &Store, scope: &Scope) -> Result<Export, String> {
    let doc = store.tree();
    let mut w = Writer { store, doc, body: String::new(), defs: Vec::new(), ids: BTreeSet::new(), unnamed: BTreeMap::new(), bounds: None, cuts: Cuts::default(), filters: 0, clips: 0 };
    match scope {
        Scope::Composition(c) => {
            if doc.live(*c).is_none_or(|n| n.ty.name() != "composition") {
                return Err(format!("{c} is not a composition"));
            }
            if composition::dims(doc, *c) == Some(Dims::Three) {
                return Err(format!("{c} is a 3D composition; only 2D compositions export as SVG"));
            }
            for &child in doc.children(*c).iter() {
                w.node(child, Affine::IDENTITY, 1, 0);
            }
        }
        Scope::Nodes(ids) => {
            let order = preorder(doc);
            let mut roots: Vec<NodeId> = ids.iter().copied().filter(|&id| doc.is_live(id)).collect();
            roots.sort_by_key(|r| order.get(r).copied().unwrap_or(usize::MAX));
            roots.dedup();
            let all = roots.clone();
            roots.retain(|&r| !all.iter().any(|&o| o != r && doc.is_ancestor(o, r)));
            if roots.is_empty() {
                return Err("nothing to export".into());
            }
            for r in roots {
                if composition::composition_of(doc, r).is_some_and(|c| composition::dims(doc, c) == Some(Dims::Three)) {
                    w.cuts.add(format!("{r} is in a 3D composition and is left out"));
                    continue;
                }
                let parent = doc.live(r).and_then(|n| n.parent).map_or(Affine2::IDENTITY, |p| store.world_affine(p));
                if parent.max_diff(&Affine2::IDENTITY) < 1e-12 {
                    w.node(r, Affine::IDENTITY, 1, 0);
                } else {
                    // Where its container puts it; import folds this
                    // anonymous group into the node's own transform.
                    let m = parent.0.map(num).join(" ");
                    w.line(1, &format!("<g transform=\"matrix({m})\">"));
                    w.node(r, Affine::new(parent.0), 2, 0);
                    w.line(1, "</g>");
                }
            }
        }
    }
    Ok(w.finish())
}

/// Every live node in preorder: painter order across the document.
fn preorder(doc: Tree<'_>) -> BTreeMap<NodeId, usize> {
    let mut out = BTreeMap::new();
    let mut stack: Vec<NodeId> = doc.roots().iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        out.insert(id, out.len());
        stack.extend(doc.children(id).iter().rev().copied());
    }
    out
}

struct Writer<'a> {
    store: &'a Store,
    doc: Tree<'a>,
    body: String,
    /// Filters and clip paths, each a finished element.
    defs: Vec<String>,
    /// Element ids written so far, to keep them unique.
    ids: BTreeSet<String>,
    /// The next number for an unnamed node of each type.
    unnamed: BTreeMap<&'static str, usize>,
    /// What is drawn, in export space: outlines, strokes and shadows.
    bounds: Option<Rect>,
    cuts: Cuts,
    filters: usize,
    clips: usize,
}

/// Attribute list of one element, in writing order.
type Attrs = Vec<(&'static str, String)>;

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

fn element(tag: &str, attrs: &Attrs, close: bool) -> String {
    let mut s = format!("<{tag}");
    for (k, v) in attrs {
        s.push_str(&format!(" {k}=\"{}\"", escape(v)));
    }
    s.push_str(if close { "/>" } else { ">" });
    s
}

/// `#rrggbb` for an sRGB colour, and its alpha.
pub(crate) fn hex(c: [f32; 4]) -> (String, f64) {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (format!("#{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2])), c[3] as f64)
}

/// Path data: absolute M, L, C and Z. A line back to the start right
/// before a close is left to the Z.
fn path_d(path: &BezPath) -> String {
    let p = |pt: Point| format!("{} {}", num(pt.x), num(pt.y));
    let els = path.elements();
    let mut out: Vec<String> = Vec::new();
    let mut start = Point::ORIGIN;
    for (i, el) in els.iter().enumerate() {
        match *el {
            PathEl::MoveTo(a) => {
                start = a;
                out.push(format!("M{}", p(a)));
            }
            PathEl::LineTo(a) => {
                if a == start && matches!(els.get(i + 1), Some(PathEl::ClosePath)) {
                    continue;
                }
                out.push(format!("L{}", p(a)));
            }
            PathEl::QuadTo(a, b) => out.push(format!("Q{} {}", p(a), p(b))),
            PathEl::CurveTo(a, b, c) => out.push(format!("C{} {} {}", p(a), p(b), p(c))),
            PathEl::ClosePath => out.push("Z".into()),
        }
    }
    out.join(" ")
}

fn union(a: Option<Rect>, b: Rect) -> Option<Rect> {
    Some(a.map_or(b, |a| a.union(b)))
}

impl Writer<'_> {
    fn line(&mut self, depth: usize, text: &str) {
        for _ in 0..depth {
            self.body.push_str("  ");
        }
        self.body.push_str(text);
        self.body.push('\n');
    }

    fn get(&self, id: NodeId, leaf: &str) -> Option<Value> {
        self.store.resolved(id, leaf.parse().expect("declared leaf"))
    }

    fn f(&self, id: NodeId, leaf: &str, default: f64) -> f64 {
        self.get(id, leaf).and_then(|v| v.as_f64()).unwrap_or(default)
    }

    fn has_trim(&self, id: NodeId) -> bool {
        self.get(id, "trim.end").is_some()
    }

    fn color(&self, id: NodeId, leaf: &str) -> Option<[f32; 4]> {
        self.get(id, leaf).and_then(|v| v.as_color())
    }

    fn name(&self, id: NodeId) -> Option<String> {
        self.get(id, "name.text").and_then(|v| v.as_str().map(str::to_owned)).filter(|s| !s.is_empty())
    }

    /// A unique element id: the name made XML-safe, else the type and a
    /// number. Never the node id, so a re-import exports the same ids.
    fn ident(&mut self, ty: &'static str, name: Option<&str>) -> String {
        let id = match name {
            Some(name) => {
                let mut base: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' }).collect();
                if !base.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                    base.insert_str(0, "n-");
                }
                let mut id = base.clone();
                let mut k = 2;
                while self.ids.contains(&id) {
                    id = format!("{base}-{k}");
                    k += 1;
                }
                id
            }
            None => loop {
                let k = self.unnamed.entry(ty).or_insert(0);
                *k += 1;
                let id = format!("{ty}-{k}");
                if !self.ids.contains(&id) {
                    break id;
                }
            },
        };
        self.ids.insert(id.clone());
        id
    }

    /// `id`, `data-iron-type`, `data-iron-name` and `transform`.
    fn head(&mut self, id: NodeId, ty: &'static str) -> Attrs {
        let name = self.name(id);
        let ident = self.ident(ty, name.as_deref());
        let mut a: Attrs = vec![("id", ident), ("data-iron-type", ty.to_owned())];
        if let Some(n) = name {
            a.push(("data-iron-name", n));
        }
        if let Some(t) = self.transform_attr(id) {
            a.push(("transform", t));
        }
        // Exact resolved optional paint survives an Iron SVG round trip;
        // ordinary SVG attributes beside it remain useful to other editors.
        let kinds = [FacetKind::Appearance, FacetKind::Gradient, FacetKind::GroupClip];
        if kinds.iter().any(|k| self.doc.facet(id, *k).is_some()) {
            let facets: Vec<_> = kinds.into_iter().chain([FacetKind::Fill]).filter_map(|kind| {
                let mut c = self.doc.facet(id, kind)?.clone();
                for field in c.field_names() {
                    if let Some(v) = self.get(id, &format!("{}.{field}", kind.name())) { let _ = c.set(field, iron_document::Slot::Const(v)); }
                }
                Some(c)
            }).collect();
            a.push(("data-iron-appearance", serde_json::to_string(&facets).expect("components serialize")));
        }
        let opacity = self.f(id, "appearance.opacity", 1.0).clamp(0.0, 1.0);
        if opacity != 1.0 { a.push(("opacity", num(opacity))); }
        a
    }

    fn trs(&self, id: NodeId) -> Option<[f64; 5]> {
        self.doc.facet(id, FacetKind::Transform2d)?;
        Some([self.f(id, "transform2d.x", 0.0), self.f(id, "transform2d.y", 0.0), self.f(id, "transform2d.rot", 0.0), self.f(id, "transform2d.sx", 1.0), self.f(id, "transform2d.sy", 1.0)])
    }

    /// `translate(x y) rotate(deg) scale(sx sy)`, leaving out what is the
    /// identity; `None` for no transform at all.
    fn transform_attr(&self, id: NodeId) -> Option<String> {
        let [x, y, rot, sx, sy] = self.trs(id)?;
        let mut parts = Vec::new();
        let (x, y) = (num(x), num(y));
        if x != "0" || y != "0" {
            parts.push(format!("translate({x} {y})"));
        }
        let deg = num(rot.to_degrees());
        if deg != "0" {
            parts.push(format!("rotate({deg})"));
        }
        let (sx, sy) = (num(sx), num(sy));
        if sx != "1" || sy != "1" {
            parts.push(if sx == sy { format!("scale({sx})") } else { format!("scale({sx} {sy})") });
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    fn local(&self, id: NodeId) -> Affine {
        self.trs(id).map_or(Affine::IDENTITY, |[x, y, rot, sx, sy]| Affine::new(Affine2::from_trs(x, y, rot, sx, sy).0))
    }

    /// Note what a node loses besides its geometry: bindings flattened,
    /// clips, figures of entities, and links.
    fn note_losses(&mut self, id: NodeId) {
        let bound = self.doc.facets_of(id).map(|c| c.field_names().iter().filter(|f| c.get(f).is_some_and(|s| s.expr().is_some())).count()).sum::<usize>();
        for _ in 0..bound {
            self.cuts.add("a bound value is exported at its current value");
        }
        if self.doc.relations_to(id).any(|r| r.rel == iron_document::RelKind::Animates) {
            self.cuts.add(format!("{id} is animated; the animation is not exported"));
        }
        if composition::figured_by(self.doc, id).is_some() {
            self.cuts.add("a figure of a model entity is exported as a plain shape");
        }
        if self.doc.facet(id, FacetKind::Blur).is_some() {
            self.cuts.add("a layer blur is not exported; the layer is exported sharp");
        }
    }

    fn node(&mut self, id: NodeId, parent: Affine, depth: usize, embeds: u32) {
        let Some(n) = self.doc.live(id) else { return };
        // A repeat's template is not drawn; its items are.
        if iron_document::expand::in_repeat_template(self.doc, id) {
            return;
        }
        let ty = n.ty.name();
        // A mask is not drawn; what it masks is exported unmasked.
        if self.doc.facet(id, FacetKind::Mask).is_some() {
            self.cuts.add("a mask is not exported; what it masks is exported unmasked");
            return;
        }
        self.note_losses(id);
        match ty {
            "group" | "use" | "empty" => {
                let mut attrs = self.head(id, "group");
                if let Some(frame) = iron_document::appearance::ClipFrame::read(self.store, id) {
                    self.clips += 1;
                    let cid = self.ident_raw(format!("clip-{}", self.clips));
                    let shape = if frame.ellipse {
                        element("ellipse", &vec![("cx", num(frame.w/2.0)), ("cy", num(frame.h/2.0)), ("rx", num(frame.w/2.0)), ("ry", num(frame.h/2.0))], true)
                    } else { element("rect", &vec![("width", num(frame.w)), ("height", num(frame.h)), ("rx", num(frame.radius))], true) };
                    self.defs.push(format!("<clipPath id=\"{cid}\">{shape}</clipPath>"));
                    attrs.push(("clip-path", format!("url(#{cid})")));
                }
                let here = parent * self.local(id);
                // A reference exports what it shows, its definition's
                // template, in place (instance-cache.md phase D).
                let kids = match iron_document::expand::reference_template(self.doc, id) {
                    Some(t) if depth < 64 => self.doc.children(t).to_vec(),
                    Some(_) => Vec::new(),
                    None => self.doc.children(id).to_vec(),
                };
                if kids.is_empty() {
                    self.line(depth, &element("g", &attrs, true));
                } else {
                    self.line(depth, &element("g", &attrs, false));
                    for c in kids {
                        self.node(c, here, depth + 1, embeds);
                    }
                    self.line(depth, "</g>");
                }
            }
            "rect" => self.shape(id, "rect", parent, depth),
            "ellipse" => self.shape(id, "ellipse", parent, depth),
            "path" => self.shape(id, "path", parent, depth),
            "slider" => self.slider(id, parent, depth),
            "text" => self.text(id, parent, depth),
            "embed" => self.embed(id, parent, depth, embeds),
            "constraint" => self.cuts.add("constraints are not exported"),
            other => self.cuts.add(format!("{other} {id} is not exported; only 2D shapes are")),
        }
    }

    fn shape(&mut self, id: NodeId, ty: &'static str, parent: Affine, depth: usize) {
        // Geometry first: a path with nothing to draw takes no id.
        let mut attrs: Attrs = Vec::new();
        let (mut open_filled, mut fill_outline) = (false, None::<BezPath>);
        let (tag, outline) = match ty {
            "rect" => {
                let (w, h) = (self.f(id, "size.w", 100.0), self.f(id, "size.h", 100.0));
                let radii = ["tl", "tr", "br", "bl"].map(|c| self.f(id, &format!("corners.{c}"), 0.0));
                let drawn = shape::clamp_radii(w, h, radii);
                let outline = shape::to_bez(&[shape::rect_outline(w, h, radii)]);
                if w >= 0.0 && h >= 0.0 && drawn.iter().all(|&r| num(r) == num(drawn[0])) {
                    attrs.push(("width", num(w)));
                    attrs.push(("height", num(h)));
                    if num(drawn[0]) != "0" {
                        attrs.push(("rx", num(drawn[0])));
                    }
                    ("rect", outline)
                } else {
                    attrs.push(("d", path_d(&outline)));
                    attrs.push(("data-iron-w", exact(w)));
                    attrs.push(("data-iron-h", exact(h)));
                    attrs.push(("data-iron-corners", radii.map(exact).join(" ")));
                    ("path", outline)
                }
            }
            "ellipse" => {
                let (rx, ry) = (self.f(id, "radius.rx", 50.0), self.f(id, "radius.ry", 50.0));
                let arc = self.doc.facet(id, FacetKind::Arc).map(|_| [self.f(id, "arc.start", 0.0), self.f(id, "arc.sweep", std::f64::consts::TAU), self.f(id, "arc.inner", 0.0)]);
                let outline = shape::to_bez(&shape::ellipse_outline(rx, ry, arc));
                match arc {
                    None if rx >= 0.0 && ry >= 0.0 => {
                        attrs.push(("rx", num(rx)));
                        attrs.push(("ry", num(ry)));
                        ("ellipse", outline)
                    }
                    _ => {
                        attrs.push(("d", path_d(&outline)));
                        attrs.push(("data-iron-rx", exact(rx)));
                        attrs.push(("data-iron-ry", exact(ry)));
                        if let Some(a) = arc {
                            attrs.push(("data-iron-arc", a.map(exact).join(" ")));
                        }
                        ("path", outline)
                    }
                }
            }
            _ => {
                // Each contour a subpath; the fill rule decides the holes.
                let geometry = contour::geometry(self.store, id);
                let contours = geometry.contours();
                if contours.iter().all(|c| c.anchors.len() < 2) {
                    self.cuts.add(format!("path {id} has fewer than two points and is left out"));
                    return;
                }
                if contour::fill_rule(self.store, id) == contour::FillRule::EvenOdd {
                    attrs.push(("fill-rule", "evenodd".into()));
                }
                let outline = (**geometry.outline()).clone();
                attrs.insert(0, ("d", path_d(&outline)));
                open_filled = contours.iter().any(|c| c.anchors.len() >= 2 && !c.draws_closed()) && contours.iter().any(|c| c.draws_closed());
                fill_outline = Some((**geometry.fill_outline()).clone());
                ("path", outline)
            }
        };
        let mut head = self.head(id, ty);
        head.append(&mut attrs);
        let mut attrs = head;
        // Paint, as `materialize` reads it: no fill facet, no fill; an
        // open contour has no inside to fill, though SVG fills it as if
        // closed.
        let open = fill_outline.as_ref().is_some_and(|f| f.elements().is_empty());
        let fill = self.color(id, "fill.color").filter(|_| !open);
        if fill.is_some() && open_filled {
            self.cuts.add(format!("path {id} mixes open and closed outlines; SVG fills the open ones too"));
        }
        if !open && let Some(start) = self.color(id, "gradient.start") {
            let end = self.color(id, "gradient.end").unwrap_or(start);
            let bounds = outline.bounding_box();
            let x0 = bounds.x0 + bounds.width() * self.f(id, "gradient.x0", 0.0);
            let y0 = bounds.y0 + bounds.height() * self.f(id, "gradient.y0", 0.0);
            let x1 = bounds.x0 + bounds.width() * self.f(id, "gradient.x1", 1.0);
            let y1 = bounds.y0 + bounds.height() * self.f(id, "gradient.y1", 1.0);
            let radial = self.get(id, "gradient.kind").and_then(|v| v.as_str().map(str::to_owned)).as_deref() == Some("radial");
            let gid = self.ident_raw(format!("gradient-{}", self.defs.len()+1));
            let mut ga = vec![("id", gid.clone()), ("gradientUnits", "userSpaceOnUse".into())];
            let tag = if radial {
                ga.extend([("cx", num(x0)), ("cy", num(y0)), ("r", num((x1-x0).hypot(y1-y0).max(0.001)))]);
                "radialGradient"
            } else {
                ga.extend([("x1", num(x0)), ("y1", num(y0)), ("x2", num(x1)), ("y2", num(y1))]);
                "linearGradient"
            };
            let stops: Vec<_> = [start, end].into_iter().enumerate().map(|(i,c)| {
                let (h,a) = hex(c);
                element("stop", &vec![("offset", i.to_string()), ("stop-color", h), ("stop-opacity", num(a))], true)
            }).collect();
            self.defs.push(format!("{}{}{} </{tag}>", element(tag, &ga, false), stops[0], stops[1]));
            attrs.push(("fill", format!("url(#{gid})")));
            let opacity = self.f(id, "fill.opacity", 1.0).clamp(0.0, 1.0);
            if opacity != 1.0 { attrs.push(("fill-opacity", num(opacity))); }
        } else {
        match fill {
            Some(c) => {
                let (h, a) = hex(c);
                attrs.push(("fill", h));
                let op = a * self.f(id, "fill.opacity", 1.0);
                if num(op) != "1" {
                    attrs.push(("fill-opacity", num(op)));
                }
            }
            None => attrs.push(("fill", "none".into())),
        }
        }
        let stroke = self.color(id, "stroke.color").map(|c| (c, self.f(id, "stroke.width", 1.0)));
        if let Some((c, width)) = stroke {
            let (h, a) = hex(c);
            attrs.push(("stroke", h));
            attrs.push(("stroke-width", num(width)));
            if num(a) != "1" {
                attrs.push(("stroke-opacity", num(a)));
            }
            let style = |leaf: &str, default: &str| self.get(id, leaf).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| default.to_owned());
            let join = style("stroke.join", "round");
            attrs.push(("stroke-linejoin", join.clone()));
            attrs.push(("stroke-linecap", style("stroke.cap", "round")));
            let miter = self.f(id, "stroke.miter", 4.0);
            if join == "miter" && num(miter) != "4" {
                attrs.push(("stroke-miterlimit", num(miter)));
            }
            let dash = crate::dashes(&style("stroke.dash", ""));
            if !dash.is_empty() && self.has_trim(id) && (self.f(id, "trim.start", 0.0) > 0.0 || self.f(id, "trim.end", 1.0) < 1.0) {
                self.cuts.add(format!("{id} is dashed and trimmed; SVG's dash carries the dashes, so the trim is left out"));
            }
            if !dash.is_empty() {
                attrs.push(("stroke-dasharray", dash.iter().map(|d| num(*d)).collect::<Vec<_>>().join(" ")));
                let offset = self.f(id, "stroke.dash_offset", 0.0);
                if num(offset) != "0" {
                    attrs.push(("stroke-dashoffset", num(offset)));
                }
                let nominal = self.f(id, "stroke.path_length", 0.0);
                if nominal > 0.0 {
                    attrs.push(("pathLength", num(nominal)));
                }
            } else if self.has_trim(id) {
                // Trim Paths as SVG's dash trick: a length-1 path, one dash the
                // kept length, offset back to where it starts.
                let (start, end, offset) = (self.f(id, "trim.start", 0.0), self.f(id, "trim.end", 1.0), self.f(id, "trim.offset", 0.0));
                if start > 0.0 || end < 1.0 {
                    let keep = (end - start).clamp(0.0, 1.0);
                    attrs.push(("pathLength", "1".to_owned()));
                    attrs.push(("stroke-dasharray", format!("{} {}", num(keep), num(1.0 - keep + 1e-9))));
                    attrs.push(("stroke-dashoffset", num(-(start + offset).rem_euclid(1.0))));
                }
            }
        }

        let local = self.local(id);
        let pad = stroke.map_or(0.0, |(_, w)| w.abs() * 0.5);
        let own = outline.bounding_box().inflate(pad, pad);
        self.bounds = union(self.bounds, (parent * local).transform_rect_bbox(own));

        let shadow = self.color(id, "shadow.color").filter(|c| c[3] > 0.0);
        match shadow {
            None => self.line(depth, &element(tag, &attrs, true)),
            Some(c) => {
                let (dx, dy, blur) = (self.f(id, "shadow.dx", 0.0), self.f(id, "shadow.dy", 4.0), self.f(id, "shadow.blur", 4.0).max(0.0));
                let (h, a) = hex(c);
                attrs.push(("data-iron-shadow", format!("{h} {} {} {} {}", num(a), num(dx), num(dy), num(blur))));
                // In the parent's space, as Iron offsets it (`render.rs`).
                let in_parent = local.transform_rect_bbox(own);
                let sigma = blur * 0.5;
                let region = in_parent.union((in_parent + Vec2::new(dx, dy)).inflate(3.0 * sigma, 3.0 * sigma));
                self.bounds = union(self.bounds, parent.transform_rect_bbox(region));
                self.filters += 1;
                let fid = self.ident_raw(format!("shadow-{}", self.filters));
                let fa: Attrs = vec![
                    ("id", fid.clone()),
                    ("filterUnits", "userSpaceOnUse".into()),
                    ("x", num(region.x0)),
                    ("y", num(region.y0)),
                    ("width", num(region.width())),
                    ("height", num(region.height())),
                    ("color-interpolation-filters", "sRGB".into()),
                ];
                let drop: Attrs = vec![("dx", num(dx)), ("dy", num(dy)), ("stdDeviation", num(sigma)), ("flood-color", h), ("flood-opacity", num(a))];
                self.defs.push(format!("{}\n      {}\n    </filter>", element("filter", &fa, false), element("feDropShadow", &drop, true)));
                self.line(depth, &format!("<g filter=\"url(#{fid})\">"));
                self.line(depth + 1, &element(tag, &attrs, true));
                self.line(depth, "</g>");
            }
        }
    }

    /// A text node as SVG `<text>` (plans/specs/text.md §9): one `<tspan>`
    /// per line and styled part, placed where Iron's layout put it, so
    /// wrapping and alignment survive in any viewer that has the font.
    /// `data-iron-text` keeps the node's own description for a round trip.
    fn text(&mut self, id: NodeId, parent: Affine, depth: usize) {
        use iron_document::text as t;
        let m = t::measure(self.store, id);
        let style = t::style(self.store, id);
        let runs = t::runs(self.store, id);
        let content = t::content(self.store, id);
        let mut attrs = self.head(id, "text");
        let family = |f: &str| format!("'{}', {}, sans-serif", f.replace('\'', ""), iron_text::DEFAULT_FAMILY);
        attrs.push(("font-family", family(&style.family)));
        attrs.push(("font-size", num(style.size as f64)));
        if style.weight != 400.0 {
            attrs.push(("font-weight", num(style.weight as f64)));
        }
        if style.italic {
            attrs.push(("font-style", "italic".into()));
        }
        if style.letter_spacing != 0.0 {
            attrs.push(("letter-spacing", num((style.letter_spacing / 100.0 * style.size) as f64)));
        }
        let deco = |u: bool, s: bool| match (u, s) {
            (true, true) => Some("underline line-through"),
            (true, false) => Some("underline"),
            (false, true) => Some("line-through"),
            _ => None,
        };
        if let Some(d) = deco(style.underline, style.strike) {
            attrs.push(("text-decoration", d.into()));
        }
        if style.tabular {
            attrs.push(("font-variant-numeric", "tabular-nums".into()));
        }
        if self.color(id, "gradient.start").is_some() {
            self.cuts.add("a text's gradient fill is exported as its solid fill");
        }
        match self.color(id, "fill.color") {
            Some(c) => {
                let (h, a) = hex(c);
                attrs.push(("fill", h));
                let op = a * self.f(id, "fill.opacity", 1.0);
                if num(op) != "1" {
                    attrs.push(("fill-opacity", num(op)));
                }
            }
            None => attrs.push(("fill", "none".into())),
        }
        if let Some(c) = self.color(id, "stroke.color") {
            let (h, a) = hex(c);
            attrs.push(("stroke", h));
            attrs.push(("stroke-width", num(self.f(id, "stroke.width", 1.0))));
            if num(a) != "1" {
                attrs.push(("stroke-opacity", num(a)));
            }
        }
        if self.color(id, "shadow.color").is_some() {
            self.cuts.add("a text's drop shadow is not exported");
        }
        attrs.push(("xml:space", "preserve".into()));
        let own = serde_json::json!({
            "content": content,
            "sizing": self.get(id, "text.sizing").map(|v| v.to_string()).unwrap_or_default(),
            "runs": iron_text::runs::to_json(&runs),
            "w": m.frame.width(),
            "h": m.frame.height(),
            "align": self.get(id, "font.align").map(|v| v.to_string()).unwrap_or_default(),
            "valign": self.get(id, "font.valign").map(|v| v.to_string()).unwrap_or_default(),
            "anchor": self.get(id, "text.anchor").map(|v| v.to_string()).unwrap_or_default(),
            "baseline": self.get(id, "text.baseline").map(|v| v.to_string()).unwrap_or_default(),
            "line_height": style.line_height,
        });
        attrs.push(("data-iron-text", own.to_string()));
        let breaks: Vec<usize> = runs.iter().flat_map(|r| [r.start, r.end]).collect();
        let pieces = m.layout.segments(&breaks);
        self.line(depth, &element("text", &attrs, false));
        for (range, x, baseline) in pieces {
            let r = iron_text::runs::of_char(&runs, range.start);
            let mut a: Attrs = vec![("x", num(x + m.offset.x)), ("y", num(baseline + m.offset.y))];
            if let Some(f) = &r.family {
                a.push(("font-family", family(f)));
            }
            if let Some(px) = r.size {
                a.push(("font-size", num(px as f64)));
            }
            if let Some(w) = r.weight {
                a.push(("font-weight", num(w as f64)));
            }
            if let Some(i) = r.italic {
                a.push(("font-style", if i { "italic" } else { "normal" }.into()));
            }
            if let Some(c) = r.color {
                let (h, op) = hex(c);
                a.push(("fill", h));
                if num(op) != "1" {
                    a.push(("fill-opacity", num(op)));
                }
            }
            if r.underline.is_some() || r.strike.is_some() {
                let d = deco(r.underline.unwrap_or(style.underline), r.strike.unwrap_or(style.strike));
                a.push(("text-decoration", d.unwrap_or("none").into()));
            }
            self.line(depth + 1, &format!("{}{}</tspan>", element("tspan", &a, false), escape(&content[range])));
        }
        self.line(depth, "</text>");
        self.bounds = union(self.bounds, (parent * self.local(id)).transform_rect_bbox(m.frame));
    }

    /// An id for a definition, unique among the element ids.
    fn ident_raw(&mut self, base: String) -> String {
        let mut id = base.clone();
        let mut k = 2;
        while self.ids.contains(&id) {
            id = format!("{base}-{k}");
            k += 1;
        }
        self.ids.insert(id.clone());
        id
    }

    /// A slider as it looks (`render.rs`): track, filled part, knob.
    fn slider(&mut self, id: NodeId, parent: Affine, depth: usize) {
        let attrs = self.head(id, "slider");
        let label = self.name(id).unwrap_or_else(|| id.to_string());
        self.cuts.add(format!("slider {label} is exported as a picture of itself; it imports as shapes"));
        let (w, h) = (self.f(id, "size.w", 200.0), self.f(id, "size.h", 24.0));
        let (min, max) = (self.f(id, "slider.min", 0.0), self.f(id, "slider.max", 1.0));
        let value = self.f(id, "slider.value", 0.0);
        let t = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
        let track = iron_document::slider::track(w, h).rect();
        let knob = iron_document::slider::thumb(w, h, t);
        let color = |leaf: &str| hex(self.color(id, leaf).unwrap_or([0.0; 4])).0;
        let (accent, background, thumb) = (color("slider.color"), color("slider.track_color"), color("slider.thumb_color"));
        self.line(depth, &element("g", &attrs, false));
        let bar = |width: f64, fill: &str| -> Attrs { vec![("y", num(track.y0)), ("width", num(width)), ("height", num(track.height())), ("rx", num(track.height() * 0.5)), ("fill", fill.into())] };
        self.line(depth + 1, &element("rect", &bar(w, &background), true));
        if t > 0.0 {
            self.line(depth + 1, &element("rect", &bar(w * t, &accent), true));
        }
        let r = knob.rect();
        let attrs: Attrs = vec![("x", num(r.x0)), ("y", num(r.y0)), ("width", num(r.width())), ("height", num(r.height())), ("rx", num(knob.radii().top_left)), ("fill", thumb), ("stroke", background), ("stroke-width", "0.75".into())];
        self.line(depth + 1, &element("rect", &attrs, true));
        self.line(depth, "</g>");
        let own = track.union(r.inflate(0.375, 0.375));
        self.bounds = union(self.bounds, (parent * self.local(id)).transform_rect_bbox(own));
    }

    /// Conservative painted bounds of a composition's shapes, in its space: what
    /// an embed without a frame shows (`nest::content_bounds`).
    fn content_bounds(&self, composition: NodeId) -> Option<Rect> {
        let mut out = None;
        for n in self.doc.descendants(composition) {
            let Some(node) = self.doc.live(n) else { continue };
            let bb = match node.ty.name() {
                "rect" | "ellipse" => shape::outline(self.store, n).map(|c| shape::to_bez(&c).bounding_box()),
                "slider" => Some(Rect::new(0.0, 0.0, self.f(n, "size.w", 200.0), self.f(n, "size.h", 24.0))),
                "text" => Some(iron_document::text::measure(self.store, n).frame),
                "path" => {
                    let pts: Vec<Point> = contour::geometry(self.store, n).contours().iter().flat_map(|c| &c.anchors).map(|a| a.at).collect();
                    pts.iter().map(|&p| Rect::from_points(p, p)).reduce(|a, b| a.union(b))
                }
                _ => None,
            };
            if let Some(bb) = bb {
                // Match automatic embed frames in the live bridge: strokes,
                // shadows and slider knobs must not be clipped to geometry.
                let mut pad = self.color(n, "stroke.color").map_or(0.0, |_| {
                    self.f(n, "stroke.width", 1.0) * 0.5 * self.f(n, "stroke.miter", 4.0).max(4.0)
                });
                if self.color(n, "shadow.color").is_some() {
                    pad += self.f(n, "shadow.dx", 0.0).abs().max(self.f(n, "shadow.dy", 4.0).abs())
                        + 1.5 * self.f(n, "shadow.blur", 4.0).max(0.0);
                }
                if node.ty.name() == "slider" {
                    pad = pad.max(iron_document::slider::thumb_half(self.f(n, "size.h", 24.0)) + 0.375);
                }
                out = union(out, Affine::new(self.store.world_affine(n).0).transform_rect_bbox(bb.inflate(pad, pad)));
            }
        }
        out
    }

    /// A 2D embed as a group of what it shows, clipped to its frame.
    fn embed(&mut self, id: NodeId, parent: Affine, depth: usize, embeds: u32) {
        let label = self.name(id).unwrap_or_else(|| id.to_string());
        let Some(source) = composition::embedded(self.doc, id) else {
            self.cuts.add(format!("embed {label} shows no composition and is left out"));
            return;
        };
        if composition::dims(self.doc, source) == Some(Dims::Three) {
            self.cuts.add(format!("embed {label} shows a 3D composition and is left out"));
            return;
        }
        if embeds >= MAX_DEPTH {
            self.cuts.add(format!("embed {label} is nested too deep and is left out"));
            return;
        }
        let region = match self.doc.facet(id, FacetKind::Frame) {
            Some(_) => Some(Rect::new(self.f(id, "frame.x0", 0.0), self.f(id, "frame.y0", 0.0), self.f(id, "frame.x1", 400.0), self.f(id, "frame.y1", 300.0))),
            None => self.content_bounds(source),
        };
        let Some(region) = region else {
            return; // An empty composition shows nothing.
        };
        let source_name = self.name(source).unwrap_or_else(|| source.to_string());
        self.cuts.add(format!("embed {label} is exported as a copy of {source_name}; it imports as shapes, not a live embed"));
        let mut attrs = self.head(id, "embed");
        self.clips += 1;
        let cid = self.ident_raw(format!("clip-{}", self.clips));
        let r: Attrs = vec![("x", num(region.x0)), ("y", num(region.y0)), ("width", num(region.width())), ("height", num(region.height()))];
        self.defs.push(format!("<clipPath id=\"{cid}\">\n      {}\n    </clipPath>", element("rect", &r, true)));
        attrs.push(("clip-path", format!("url(#{cid})")));
        let here = parent * self.local(id);
        // What shows is what is inside the frame.
        let outer = self.bounds.take();
        self.line(depth, &element("g", &attrs, false));
        for c in self.doc.children(source).to_vec() {
            self.node(c, here, depth + 1, embeds + 1);
        }
        self.line(depth, "</g>");
        let inner = self.bounds.take().and_then(|b| {
            let shown = b.intersect(here.transform_rect_bbox(region));
            (shown.width() >= 0.0 && shown.height() >= 0.0).then_some(shown)
        });
        self.bounds = match (outer, inner) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (a, b) => a.or(b),
        };
    }

    fn finish(self) -> Export {
        let b = self.bounds.unwrap_or(Rect::new(0.0, 0.0, 1.0, 1.0));
        let (x0, y0) = (b.x0.floor(), b.y0.floor());
        let (w, h) = ((b.x1.ceil() - x0).max(1.0), (b.y1.ceil() - y0).max(1.0));
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\" data-iron=\"1\">\n",
            num(w),
            num(h),
            num(x0),
            num(y0),
            num(w),
            num(h)
        );
        if !self.defs.is_empty() {
            svg.push_str("  <defs>\n");
            for d in &self.defs {
                svg.push_str("    ");
                svg.push_str(d);
                svg.push('\n');
            }
            svg.push_str("  </defs>\n");
        }
        svg.push_str(&self.body);
        svg.push_str("</svg>\n");
        Export { svg, cuts: self.cuts.into_lines() }
    }
}
