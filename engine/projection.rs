//! Painter-ordered drawing leaves of a settled composition. Register Inter
//! before settling so layout and the glyph outlines use the same metrics.
use crate::display_list::{DisplayListBuilder, DrawCmd, Recorded, Shape};
use iron_document::{
    Leaf, LeafPath, NodeId, Store, Value, appearance::ClipFrame, composition, contour, expand, facet::Frame, reads::Reads,
    geometry, shape, slider, text,
};
use kurbo::{Affine, Cap, Ellipse, Join, ParamCurveArclen, Rect, Shape as _, Stroke};
use peniko::{BlendMode, Color, Compose, Fill, Mix};

use iron_document::tables::{HashMap, HashSet};
use std::{
    rc::Rc,
    sync::Arc,
};

#[derive(Clone)]
pub struct Clip {
    pub world: Affine,
    pub recording: Arc<Recorded>,
}

impl Clip {
    fn new(world: Affine, shape: Shape) -> Self {
        Self {
            world,
            recording: Arc::new(Recorded::of(vec![DrawCmd::PushClip {
                transform: Affine::IDENTITY,
                shape,
            }])),
        }
    }
    fn shape(&self) -> &Shape {
        let DrawCmd::PushClip { shape, .. } = &self.recording.cmds()[0] else {
            unreachable!()
        };
        shape
    }
}

// Shared by siblings. This is the actual projection path, including instances
// and embeds whose document parents differ from their drawing parents.
#[derive(Default)]
struct Scope {
    path: Vec<NodeId>,
    /// Each path node's placement on the page, and how many clips enclose it.
    placed: Vec<(Affine, usize)>,
    clips: Vec<Clip>,
}

pub struct Item {
    pub id: NodeId,
    pub world: Affine,
    pub bounds: Rect,
    pub embed: bool,
    pub commands: Vec<DrawCmd>,
    inherited: Option<Affine>,
    scope: Rc<Scope>,
    pub hidden: bool,
    shared_clips: bool,
    mask: bool,
    /// How far blurs spread it on the page: its own, and those round it.
    spread: [f64; 2],
    boundary: Option<Box<Boundary>>,
    /// What its node held when it was drawn, for a shape with nothing under it.
    kept: Kept,
    /// Its kind, for a shape with nothing under it that clips, masks and blurs
    /// nothing: while that is so its values are all it is drawn from.
    alone: Option<iron_document::TypeId>,
}

/// The properties a shape is drawn from. Each has a number, so that reading
/// one is not a search for its name.
const LEAVES: &[&str] = &[
    "appearance.opacity",
    "blur.radius",
    "corners.bl",
    "corners.br",
    "corners.tl",
    "corners.tr",
    "fill.color",
    "fill.opacity",
    "gradient.end",
    "gradient.kind",
    "gradient.start",
    "gradient.x0",
    "gradient.x1",
    "gradient.y0",
    "gradient.y1",
    "mask.enabled",
    "raster.values",
    "shadow.blur",
    "shadow.color",
    "shadow.dx",
    "shadow.dy",
    "size.h",
    "size.w",
    "slider.color",
    "slider.max",
    "slider.min",
    "slider.thumb_color",
    "slider.track_color",
    "slider.value",
    "stroke.cap",
    "stroke.color",
    "stroke.dash",
    "stroke.dash_offset",
    "stroke.join",
    "stroke.miter",
    "stroke.path_length",
    "stroke.width",
    "transform2d.rot",
    "transform2d.sx",
    "transform2d.sy",
    "transform2d.x",
    "transform2d.y",
    "trim.end",
    "trim.mode",
    "trim.offset",
    "trim.start",
];
/// One of `LEAVES`: `leaf!("size.w")`, worked out when this is compiled.
#[derive(Clone, Copy, PartialEq)]
struct At(u8);
const fn at(name: &str) -> At {
    let mut i = 0;
    while i < LEAVES.len() {
        let (a, b) = (LEAVES[i].as_bytes(), name.as_bytes());
        let mut k = 0;
        while a.len() == b.len() && k < a.len() && a[k] == b[k] {
            k += 1;
        }
        if a.len() == b.len() && k == a.len() {
            return At(i as u8);
        }
        i += 1;
    }
    panic!("not in LEAVES")
}
macro_rules! leaf {
    ($name:literal) => {
        const { at($name) }
    };
}
impl At {
    fn path(self) -> LeafPath {
        static PATHS: std::sync::LazyLock<Vec<LeafPath>> =
            std::sync::LazyLock::new(|| LEAVES.iter().map(|n| n.parse().expect("declared leaf")).collect());
        PATHS[self.0 as usize]
    }
}

/// The properties of one node that were read, found once and kept until they
/// change: drawing a shape again reads what changed and nothing else.
#[derive(Default)]
struct Kept(std::cell::RefCell<Vec<(LeafPath, Option<At>, Option<Value>)>>);
impl Kept {
    fn at(&self, at: At, find: impl FnOnce(LeafPath) -> Option<Value>) -> Option<Value> {
        if let Some((.., v)) = self.0.borrow().iter().find(|(_, a, _)| *a == Some(at)) {
            return v.clone();
        }
        let path = at.path();
        let v = self.read(path, || find(path));
        if let Some(k) = self.0.borrow_mut().iter_mut().find(|(p, ..)| *p == path) {
            k.1 = Some(at);
        }
        v
    }
    fn read(&self, path: LeafPath, find: impl FnOnce() -> Option<Value>) -> Option<Value> {
        if let Some((.., v)) = self.0.borrow().iter().find(|(p, ..)| *p == path) {
            return v.clone();
        }
        let v = find();
        self.0.borrow_mut().push((path, None, v.clone()));
        v
    }
    fn forget(&mut self, changed: &[LeafPath]) {
        self.0.get_mut().retain(|(p, ..)| !changed.contains(p));
    }
}

// Only records at the edge of an enclosing scope need this information.
// Keep ancestor blur bases in world space so a moving first leaf can rebase.
#[derive(Clone, Default)]
struct Boundary {
    opens: Vec<Layer>,
    closes: usize,
}

#[derive(Clone, Copy)]
enum Layer {
    Blur(Affine, f64),
    Opacity(NodeId, f32),
    Blend(BlendMode),
}

impl Layer {
    fn command(self, world: Affine) -> DrawCmd {
        match self {
            Self::Blur(basis, std_dev) => DrawCmd::PushBlur {
                transform: world.inverse() * basis,
                std_dev,
                bounds: Rect::ZERO,
            },
            Self::Opacity(_, opacity) => DrawCmd::PushOpacity {
                opacity,
                bounds: Rect::ZERO,
            },
            Self::Blend(mode) => DrawCmd::PushBlend { mode },
        }
    }
}

fn is_mask(doc: &Store, id: NodeId) -> bool {
    doc.tree()
        .facet(id, iron_document::FacetKind::Mask)
        .is_some()
        && Paint::of(doc, id)
            .get(leaf!("mask.enabled"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
}

/// What a projection visited.
#[derive(Default)]
pub struct Seen {
    pub nodes: HashSet<NodeId>,
    /// Parents one of whose children masks the ones after it.
    pub masked: HashSet<NodeId>,
}

/// Every drawing item of a page, in painter order.
pub fn project_page(doc: &Store, page: NodeId, seen: &mut Seen) -> Vec<Item> {
    let mut scene = Scene::empty(doc, seen);
    scene.children(page, Affine::IDENTITY, 0);
    scene.items
}

/// The children of a node that draw. A repeat draws its rows, never the
/// prototypes they are made from.
pub fn drawn_children(doc: &Store, parent: NodeId) -> Vec<NodeId> {
    let tree = doc.tree();
    let repeated = expand::is_item_owner(tree, parent);
    let children = tree.children(parent);
    let rows = children.iter().filter(|id| !repeated || id.is_item_scope());
    rows.copied().collect()
}

/// Whether changing this facet of a node changes how it encloses the nodes
/// under it, besides where it places them. Keep in step with `Scene::visit`.
pub fn encloses(facet: iron_document::FacetKind) -> bool {
    use iron_document::FacetKind::*;
    matches!(
        facet,
        Appearance | Blur | GroupClip | Mask | Frame | Embed | Composition | Instance | Use | Template
    )
}

/// Whether a node, or anything under it, can draw.
pub fn can_draw(doc: &Store, id: NodeId) -> bool {
    let tree = doc.tree();
    tree.ty_of(id).is_some_and(|t| {
        matches!(
            t.name(),
            "rect" | "ellipse" | "path" | "text" | "slider" | "table" | "raster" | "embed"
        )
    }) || expand::reference_template(tree, id).is_some()
        || tree.children(id).iter().any(|&n| can_draw(doc, n))
}

/// Whether a node draws the ones under it as one layer.
fn wraps(doc: &Store, id: NodeId) -> bool {
    let paint = Paint::of(doc, id);
    paint.num(leaf!("blur.radius"), 0.) > 0. || paint.num(leaf!("appearance.opacity"), 1.) < 1.
}

/// Whether a parent has, or had when it was projected, a child that masks the
/// ones after it. `known` keeps the answers.
pub fn masked(doc: &Store, seen: &Seen, parent: NodeId, known: &mut HashMap<NodeId, bool>) -> bool {
    *known.entry(parent).or_insert_with(|| {
        let tree = doc.tree();
        let mask = |&n: &NodeId| tree.has(n, iron_document::FacetKind::Mask);
        seen.masked.contains(&parent) || tree.children(parent).iter().any(mask)
    })
}

/// The outermost layer around the last node of a drawing path, itself
/// included, as a length of the path. A layer opens on its first shape and
/// closes on its last, so an edit inside it projects all of it again. None
/// when no layer does, and an error when the whole page is one.
pub fn layer_of(
    doc: &Store,
    path: &[NodeId],
    seen: &Seen,
    known: &mut HashMap<NodeId, bool>,
) -> Result<Option<usize>, ()> {
    for (i, &id) in path.iter().enumerate() {
        if doc.tree().parent_of(id).is_some_and(|p| masked(doc, seen, p, known)) {
            return if i > 0 { Ok(Some(i)) } else { Err(()) };
        }
        if wraps(doc, id) {
            return Ok(Some(i + 1));
        }
    }
    Ok(None)
}

/// Project one occurrence of one node: the last of `path`, whose other nodes
/// enclose it without making layers (`layer_of`). `base` is the page's space.
pub fn project_part(
    doc: &Store,
    path: &[NodeId],
    base: Affine,
    seen: &mut Seen,
) -> Vec<Item> {
    let Some((&id, around)) = path.split_last() else {
        return vec![];
    };
    let mut scene = Scene::empty(doc, seen);
    // Nothing draws under a placement that has collapsed.
    if let Some(world) = scene.enter(around, base) {
        let tree = doc.tree();
        let sources = around.iter().filter(|&&n| {
            tree.ty_of(n).is_some_and(|t| t.name() == "embed")
                || expand::reference_template(tree, n).is_some()
        });
        let depth = sources.count();
        scene.visit(id, world, depth);
    }
    scene.items
}

impl Item {
    /// All it may colour on the page it was projected on.
    pub fn covers(&self) -> Rect {
        if self.hidden {
            return Rect::ZERO;
        }
        let by = self.spread[0] + self.spread[1];
        self.world.transform_rect_bbox(self.bounds).inflate(by, by)
    }
    /// Go where its node has gone, when that is all that changed, and draw
    /// what it did: `list`. False, and nothing is done, when it is not all.
    pub fn go(&mut self, doc: &Store, list: &Recorded, changed: &[LeafPath]) -> bool {
        let moves = |p: &LeafPath| p.facet == iron_document::FacetKind::Transform2d;
        let clips = self.clips();
        let (Some(base), Some(bounds)) = (self.inherited, list.bounds()) else { return false };
        if self.alone.is_none() || self.hidden || self.boundary.is_some() || clips.len() != self.scope.clips.len() || !changed.iter().all(moves) {
            return false;
        }
        let mut kept = std::mem::take(&mut self.kept);
        kept.forget(changed);
        let paint = Paint { doc, id: self.id, kept: Some(kept) };
        let world = base * paint.pose();
        self.kept = paint.kept.unwrap_or_default();
        if !world.is_finite() || world.determinant() == 0.0 {
            return false;
        }
        let seen = |by: Rect, clip: &Clip| by.intersect((world.inverse() * clip.world).transform_rect_bbox(clip.shape().bounding_box()));
        let bounds = self.scope.clips.iter().fold(bounds, seen);
        if bounds.is_zero_area() && !self.scope.clips.is_empty() {
            return false;
        }
        (self.world, self.bounds) = (world, bounds);
        true
    }
    /// Whether this is the node at the end of a drawing path, or under it.
    pub fn within(&self, path: &[NodeId]) -> bool {
        let around = self.ancestors();
        around.starts_with(path)
            || path.split_last().is_some_and(|(id, rest)| *id == self.id && rest == around)
    }
    /// The drawing path of this item.
    pub fn path(&self) -> Vec<NodeId> {
        [self.ancestors(), &[self.id]].concat()
    }
    /// Whether this draws in the same place under the same clips as `old`.
    pub fn same_place(&self, old: &Self) -> bool {
        self.world == old.world
            && self.bounds == old.bounds
            && self.hidden == old.hidden
            && self.same_clips(old)
    }
    pub fn same_clips(&self, old: &Self) -> bool {
        let same = |(a, b): (&Clip, &Clip)| a.world == b.world && (Arc::ptr_eq(&a.recording, &b.recording) || a.recording.cmds() == b.recording.cmds());
        self.clips().len() == old.clips().len() && self.clips().iter().zip(old.clips()).all(same)
    }
    // When clips are outermost, keep their meshes in ancestor space.
    // Filters or masks can straddle leaves, so leave their order untouched.
    pub fn take_commands(&mut self) -> Vec<DrawCmd> {
        let mut commands = std::mem::take(&mut self.commands);
        crate::display_list::fold_opacity(&mut commands);
        let n = self.scope.clips.len();
        if n > 0
            && self.inherited.is_some()
            && self.boundary.is_none()
            && commands.len() >= n * 2
            && commands[..n]
                .iter()
                .all(|c| matches!(c, DrawCmd::PushClip { .. }))
        {
            commands.truncate(commands.len() - n);
            commands.drain(..n);
            self.shared_clips = true;
        }
        commands
    }
    pub fn clips(&self) -> &[Clip] {
        if self.shared_clips {
            &self.scope.clips
        } else {
            &[]
        }
    }
    pub fn opens_opacity(&self, id: NodeId) -> bool {
        self.boundary.as_ref().is_some_and(|b| {
            b.opens
                .iter()
                .any(|l| matches!(l,Layer::Opacity(n,_) if *n==id))
        })
    }

    pub fn hit(&self, doc: &Store, point: kurbo::Point, padding:Option<(Affine,f64)>) -> bool {
        if self.mask
            || self.hidden
            || self
                .clips()
                .iter()
                .any(|c| !c.shape().to_path().contains(c.world.inverse() * point))
        {
            return false;
        }
        let p = self.world.inverse() * point;
        if doc
            .tree()
            .live(self.id)
            .is_some_and(|node| node.ty.name() == "slider")
        {
            let paint = Paint::of(doc, self.id);
            let (w, h, t) = paint.slider_geometry();
            return slider::contains(w, h, t, p);
        }
        self.bounds.contains(p) || padding.is_some_and(|(m,r)| m.transform_rect_bbox(self.bounds).inflate(r,r).contains(m*p))
    }
    pub fn ancestors(&self) -> &[NodeId] {
        &self.scope.path
    }
    /// An ancestor's place in `ancestors`, its placement when projected, and
    /// how many clips enclose it.
    pub fn ancestor(&self, id: NodeId) -> Option<(usize, Affine, usize)> {
        let i = self.scope.path.iter().position(|&n| n == id)?;
        let (world, clips) = self.scope.placed[i];
        Some((i, world, clips))
    }

    // Retain inherited clips in world coordinates. A moved leaf only needs
    // to re-express them in its own local space. A group move invalidates
    // the bases on this occurrence's path, including descendant clips, and
    // gives the page space to measure them again in (`motion.rs`).
    /// `changed` are its properties that moved, or None when any may have.
    pub fn refresh(&mut self, doc: &Store, moved_group: Option<Affine>, changed: Option<&[LeafPath]>) -> Option<Self> {
        let mut base = self.inherited?;
        let mut seen = Seen::default();
        let mut scene = Scene::empty(doc, &mut seen);
        if let Some(page) = moved_group {
            // Inherited filter bases require a new projection.
            if self.scope.path.iter().any(|&id| Paint::of(doc, id).num(leaf!("blur.radius"), 0.) > 0.) {
                return None;
            }
            base = scene.enter(&self.scope.path, page)?;
        } else {
            scene.clips = self.scope.clips.clone();
            scene.scope = self.scope.clone();
        }
        if let Some(changed) = changed {
            scene.kept = std::mem::take(&mut self.kept);
            scene.kept.forget(changed);
        }
        let values = |c: &[LeafPath]| c.iter().all(|p| !encloses(p.facet) || p.facet == iron_document::FacetKind::Appearance);
        match self.alone.filter(|_| changed.is_some_and(values)) {
            Some(ty) => scene.alone(self.id, ty, base),
            None => scene.visit(self.id, base, 0),
        }
        let mut item = scene.items.pop()?;
        if item.id != self.id
            || item.inherited.is_none()
            || !scene.items.is_empty()
            || item.alone.is_none() && is_mask(doc, self.id) != self.mask
        {
            return None;
        }
        if let Some(boundary) = &self.boundary {
            for layer in &boundary.opens {
                let current = match *layer {
                    Layer::Opacity(id, _) => {
                        let alpha = Paint::of(doc, id).num(leaf!("appearance.opacity"), 1.);
                        if !(0. < alpha && alpha < 1.) {
                            return None;
                        }
                        Layer::Opacity(id, alpha as f32)
                    }
                    other => other,
                };
                item.commands.insert(0, current.command(item.world));
            }
            item.commands
                .extend((0..boundary.closes).map(|_| DrawCmd::PopLayer));
            item.boundary = Some(boundary.clone());
        }

        item.mask = self.mask;
        item.spread[1] = self.spread[1];
        Some(item)
    }
}

struct Scene<'a> {
    doc: &'a Store,
    seen: &'a mut Seen,
    items: Vec<Item>,
    scope: Rc<Scope>,
    clips: Vec<Clip>,
    /// What the leaf visited next held, but for what changed.
    kept: Kept,
}

impl<'a> Scene<'a> {
    fn empty(doc: &'a Store, seen: &'a mut Seen) -> Self {
        Self {
            doc,
            seen,
            items: vec![],
            clips: vec![],
            scope: Default::default(),
            kept: Default::default(),
        }
    }

    /// Stand where a drawing path leads: its clips, and the placement of its
    /// last node, from `base`. None when nothing there can draw.
    fn enter(&mut self, path: &[NodeId], base: Affine) -> Option<Affine> {
        let mut world = base;
        let mut placed = vec![];
        for &id in path {
            self.doc.tree().live(id)?;
            world *= Affine::new(self.doc.local_affine(id).0);
            if !world.is_finite() || world.determinant() == 0. {
                return None;
            }
            placed.push((world, self.clips.len()));
            self.clip(id, world);
            self.window(id, world);
        }
        self.scope = Rc::new(Scope {
            path: path.to_vec(),
            placed,
            clips: self.clips.clone(),
        });
        Some(world)
    }

    /// An embed shows the part of its composition inside its frame.
    fn window(&mut self, id: NodeId, world: Affine) {
        let tree = self.doc.tree();
        if tree.ty_of(id).is_some_and(|t| t.name() == "embed")
            && let Some(frame) = tree.get::<Frame>(id)
        {
            let n = |v: &iron_document::Slot| v.constant().and_then(Value::as_f64).unwrap_or(0.);
            let r = Rect::new(n(&frame.x0), n(&frame.y0), n(&frame.x1), n(&frame.y1));
            self.clips.push(Clip::new(world, r.into()));
        }
    }

    fn children(&mut self, parent: NodeId, base: Affine, depth: usize) {
        let doc = self.doc;
        self.seen.nodes.insert(parent);
        let mut masks = Vec::new();
        for id in drawn_children(doc, parent) {
            let first = self.items.len();
            self.visit(id, base, depth);
            if is_mask(doc, id) {
                self.seen.masked.insert(parent);
                if let Some(item) = self.items.get_mut(first).filter(|item| item.id == id) {
                    item.mask = true;
                }
                masks.push((first, self.items.len()));
            }
        }
        // The mask is the isolated backdrop. Composite all following siblings
        // as one source against its alpha. A later mask nests inside that source.
        for (first, source) in masks.into_iter().rev() {
            if first == source || source == self.items.len() {
                self.items.truncate(first);
                continue;
            }
            self.wrap(
                source,
                Layer::Blend(BlendMode::new(Mix::Normal, Compose::SrcIn)),
                true,
            );
            self.wrap(first, Layer::Blend(BlendMode::default()), true);
        }
    }

    fn wrap(&mut self, first: usize, layer: Layer, inherited: bool) {
        if let Layer::Blur(m, dev) = layer {
            let [a, b, c, d, ..] = m.as_coeffs();
            let by = 3. * dev * a.hypot(b).max(c.hypot(d));
            for item in &mut self.items[first..] {
                item.spread[usize::from(inherited)] += by;
            }
        }
        let begin = &mut self.items[first];
        begin.commands.insert(0, layer.command(begin.world));
        if inherited && begin.inherited.is_some() {
            begin
                .boundary
                .get_or_insert_with(Default::default)
                .opens
                .push(layer);
        }
        let end = self.items.last_mut().unwrap();
        end.commands.push(DrawCmd::PopLayer);
        if inherited && end.inherited.is_some() {
            end.boundary.get_or_insert_with(Default::default).closes += 1;
        }
    }

    fn clip(&mut self, id: NodeId, world: Affine) {
        if let Some(f) = ClipFrame::read(self.doc, id) {
            let r = Rect::new(0.0, 0.0, f.w, f.h);
            let clip: Shape = if f.ellipse {
                Ellipse::from_rect(r).to_path(0.1).into()
            } else if f.radius > 0.0 {
                r.to_rounded_rect(f.radius).into()
            } else {
                r.into()
            };
            self.clips.push(Clip::new(world, clip));
        }
    }

    /// `outer` is how many clips enclose `id` itself.
    fn descend(&mut self, id: NodeId, source: NodeId, world: Affine, outer: usize, depth: usize) {
        if self.doc.tree().children(source).is_empty() {
            return;
        }
        let parent = self.scope.clone();
        let mut path = parent.path.clone();
        path.push(id);
        let mut placed = parent.placed.clone();
        placed.push((world, outer));
        self.scope = Rc::new(Scope {
            path,
            placed,
            clips: self.clips.clone(),
        });
        self.children(source, world, depth);
        self.scope = parent;
    }

    // Keep a painter-order slot even for a temporarily empty, clipped-out
    // or transparent leaf. Never introduce placeholders for mask roots.
    fn dormant(&mut self, id: NodeId, base: Affine, world: Affine) {
        self.items.push(Item {
            id,
            world,
            bounds: Rect::ZERO,
            embed: false,
            commands: vec![],
            inherited: Some(base),
            scope: self.scope.clone(),
            hidden: true,
            shared_clips: false,
            mask: false,
            spread: [0.; 2],
            boundary: None,
            kept: Default::default(),
            alone: None,
        });
    }

    /// Draw a shape on its own, from its values.
    fn alone(&mut self, id: NodeId, ty: iron_document::TypeId, base: Affine) {
        let paint = Paint { doc: self.doc, id, kept: Some(std::mem::take(&mut self.kept)) };
        let world = base * paint.pose();
        if !world.is_finite() || world.determinant() == 0.0 {
            return;
        }
        let first = self.items.len();
        let opacity = paint.num(leaf!("appearance.opacity"), 1.0).clamp(0.0, 1.0) as f32;
        if opacity > 0. {
            self.shape(&paint, ty.name(), world, Some(base));
        }
        if first == self.items.len() {
            self.dormant(id, base, world);
        } else if opacity < 1. {
            self.wrap(first, Layer::Opacity(id, opacity), false);
        }
        self.items[first].kept = paint.kept.unwrap_or_default();
        self.items[first].alone = Some(ty);
    }

    fn shape(&mut self, paint: &Paint, ty: &str, world: Affine, leaf: Option<Affine>) {
        let list = Recorded::record(|b| {
            if let Some(c) = paint.color(leaf!("shadow.color")) {
                let delta = kurbo::Vec2::new(
                    paint.num(leaf!("shadow.dx"), 0.),
                    paint.num(leaf!("shadow.dy"), 4.),
                );
                let sigma = paint.num(leaf!("shadow.blur"), 4.).max(0.) * 0.5;
                let shape = Recorded::record(|b| paint.draw(b, ty));
                if let Some(bounds) = shape.bounds() {
                    b.shadowed(
                        Affine::IDENTITY,
                        c,
                        delta,
                        sigma,
                        bounds.union(bounds + delta).inflate(3. * sigma, 3. * sigma),
                        |b| paint.draw(b, ty),
                    );
                }
            } else {
                paint.draw(b, ty);
            }
        });
        if let Some(bounds) = list.bounds() {
            self.push(paint.id, world, bounds, list, false, leaf);
        }
    }

    fn visit(&mut self, id: NodeId, base: Affine, depth: usize) {
        let doc = self.doc;
        let tree = doc.tree();
        let Some(node) = tree.live(id) else { return };
        let ty = node.ty.name();
        self.seen.nodes.insert(id);
        let shape = matches!(ty, "rect" | "ellipse" | "path" | "text" | "slider" | "table");
        let leaf = shape && tree.children(id).is_empty();
        use iron_document::FacetKind::{Blur, GroupClip, Mask};
        if leaf && ![Blur, GroupClip, Mask].iter().any(|&f| tree.has(id, f)) && expand::reference_template(tree, id).is_none() {
            return self.alone(id, node.ty, base);
        }
        let paint = Paint { doc, id, kept: Some(std::mem::take(&mut self.kept)) };
        let world = base * paint.pose();
        if !world.is_finite() || world.determinant() == 0.0 {
            return;
        }
        let first = self.items.len();
        let opacity = paint.num(leaf!("appearance.opacity"), 1.0).clamp(0.0, 1.0) as f32;
        if opacity == 0.0 {
            if leaf && !is_mask(doc, id) {
                self.dormant(id, base, world);
            }
            return;
        }
        // Composite the subtree once. Per-leaf alpha double paints overlaps.
        let blur = paint.num(leaf!("blur.radius"), 0.).max(0.);
        let outer = self.clips.len();
        self.clip(id, world);
        if ty == "embed" {
            if let Some((_, _, w, h)) = composition::embed_3d_extent(doc, id) {
                let bounds = Rect::new(0., 0., w, h);
                let border = Recorded::record(|b| {
                    b.texture(
                        Affine::IDENTITY,
                        0,
                        glam::UVec2::ONE,
                        0,
                        crate::display_list::TextureKind::OpaqueCamera,
                    );
                    b.stroke(
                        Affine::IDENTITY,
                        Stroke::new(1.),
                        Color::new([0.55, 0.57, 0.62, 1.]),
                        bounds,
                    );
                });
                self.push(id, world, bounds, border, true, None);
            } else if depth < 32
                && let Some(source) = composition::embedded(tree, id)
            {
                self.window(id, world);
                self.descend(id, source, world, outer, depth + 1);
            }
        } else if ty == "raster" {
            let w = paint.num(leaf!("size.w"), 100.);
            let h = paint.num(leaf!("size.h"), 100.);
            if w > 0. && h > 0. && paint.get(leaf!("raster.values")).is_some() {
                let list = Recorded::record(|b| {
                    b.texture(
                        Affine::scale_non_uniform(w, h),
                        0,
                        glam::UVec2::ONE,
                        0,
                        crate::display_list::TextureKind::Raster,
                    )
                });
                self.push(id, world, Rect::new(0., 0., w, h), list, false, None);
            }
        } else if let Some(template) = expand::reference_template(tree, id) {
            if depth < 32 {
                self.descend(id, template, world, outer, depth + 1);
            }
        } else {
            if shape {
                self.shape(&paint, ty, world, leaf.then_some(base));
            }
            self.descend(id, id, world, outer, depth);
        }
        if leaf && first == self.items.len() && !is_mask(doc, id) {
            self.dormant(id, base, world);
        }
        self.clips.truncate(outer);
        if leaf && let Some(item) = self.items.get_mut(first) {
            item.kept = paint.kept.unwrap_or_default();
        }
        // Leaf effects regenerate on refresh. Only enclosing effects must
        // survive independently of the leaf that carries the boundary.
        if first < self.items.len() {
            let inherited = self.items[first].inherited.is_none() || self.items[first].id != id;
            if blur > 0. {
                self.wrap(first, Layer::Blur(world, blur), inherited);
            }
            if opacity < 1. {
                self.wrap(first, Layer::Opacity(id, opacity), inherited);
            }
        }
    }

    // Each retained leaf must be independently replayable under its ancestors' clips.
    fn push(
        &mut self,
        id: NodeId,
        world: Affine,
        bounds: Rect,
        list: Recorded,
        embed: bool,
        inherited: Option<Affine>,
    ) {
        let mut visible = bounds;
        let mut commands = Vec::with_capacity(list.cmds().len() + 2 * self.clips.len());
        for clip in &self.clips {
            let shape = clip.shape();
            let transform = world.inverse() * clip.world;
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
            bounds: if embed { bounds } else { visible },
            embed,
            commands,
            inherited,
            scope: self.scope.clone(),
            hidden: false,
            shared_clips: false,
            mask: false,
            spread: [0.; 2],
            boundary: None,
            kept: Default::default(),
            alone: None,
        });
    }
}

struct Paint<'a> {
    doc: &'a Store,
    id: NodeId,
    kept: Option<Kept>,
}

impl Reads for Paint<'_> {
    fn tree(&self) -> iron_document::Tree<'_> {
        self.doc.tree()
    }
    fn resolved(&self, id: NodeId, path: LeafPath) -> Option<Value> {
        let find = || self.doc.resolved(id, path);
        match &self.kept {
            Some(kept) if id == self.id => kept.read(path, find),
            _ => find(),
        }
    }
    fn layout_base(&self, id: NodeId, path: LeafPath) -> Option<Value> {
        self.doc.layout_base(id, path)
    }
    fn layout_preview(&self) -> Option<&iron_document::layout::Preview> {
        self.doc.layout_preview()
    }
}

impl<'a> Paint<'a> {
    fn of(doc: &'a Store, id: NodeId) -> Self {
        Self { doc, id, kept: None }
    }
    fn get(&self, at: At) -> Option<Value> {
        let find = |path| self.doc.resolved(self.id, path);
        match &self.kept {
            Some(kept) => kept.at(at, find),
            None => find(at.path()),
        }
    }
    /// Where it is in what encloses it.
    fn pose(&self) -> Affine {
        let [x, y, rot] = [leaf!("transform2d.x"), leaf!("transform2d.y"), leaf!("transform2d.rot")].map(|k| self.raw(k, 0.));
        Affine::new(iron_document::geom::Affine2::from_trs(x, y, rot, self.raw(leaf!("transform2d.sx"), 1.), self.raw(leaf!("transform2d.sy"), 1.)).0)
    }
    fn raw(&self, at: At, default: f64) -> f64 {
        self.get(at).and_then(|v| v.as_f64()).unwrap_or(default)
    }

    fn num(&self, at: At, default: f64) -> f64 {
        self.get(at)
            .and_then(|v| v.as_f64())
            .filter(|n| n.is_finite())
            .unwrap_or(default)
    }

    fn word(&self, at: At) -> String {
        self.get(at)
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    fn ink(&self, rgba: [f32; 4]) -> Option<Color> {
        (rgba[3] > 0.).then(|| Color::new(rgba))
    }

    fn color(&self, at: At) -> Option<Color> {
        self.ink(self.get(at)?.as_color()?)
    }

    fn brush(&self, bounds: Rect, solid: Option<Color>) -> Option<crate::display_list::Brush> {
        let Some(mut a) = self.get(leaf!("gradient.start")).and_then(|v| v.as_color()) else {
            return solid.map(Into::into);
        };
        let mut b = self
            .get(leaf!("gradient.end"))
            .and_then(|v| v.as_color())
            .unwrap_or(a);
        let opacity = self.num(leaf!("fill.opacity"), 1.).clamp(0., 1.) as f32;
        a[3] *= opacity;
        b[3] *= opacity;
        let point = |x, y| {
            kurbo::Point::new(
                bounds.x0 + bounds.width() * x,
                bounds.y0 + bounds.height() * y,
            )
        };
        let start = point(self.num(leaf!("gradient.x0"), 0.), self.num(leaf!("gradient.y0"), 0.));
        let end = point(self.num(leaf!("gradient.x1"), 1.), self.num(leaf!("gradient.y1"), 1.));
        let g = if self.word(leaf!("gradient.kind")) == "radial" {
            peniko::Gradient::new_radial(start, start.distance(end).max(0.001) as f32)
        } else if start != end {
            peniko::Gradient::new_linear(start, end)
        } else {
            return Some(Color::new(a).into());
        };
        Some(g.with_stops([Color::new(a), Color::new(b)]).into())
    }

    fn draw(&self, b: &mut DisplayListBuilder<'_>, ty: &str) {
        if ty == "slider" {
            return self.slider(b);
        }
        let fill = self
            .get(leaf!("fill.color"))
            .and_then(|v| v.as_color())
            .and_then(|mut c| {
                c[3] *= self.num(leaf!("fill.opacity"), 1.).clamp(0., 1.) as f32;
                self.ink(c)
            });
        let stroke = self
            .color(leaf!("stroke.color"))
            .filter(|_| self.num(leaf!("stroke.width"), 1.) > 0.);
        let at = Affine::IDENTITY;
        if ty == "table" {
            let r = Rect::new(0., 0., self.num(leaf!("size.w"), 0.), self.num(leaf!("size.h"), 0.));
            if let Some(brush) = self.brush(r, fill) {
                b.fill(at, brush, r);
            }
            if let Some(grid) = self.doc.table_grid(self.id) {
                let decor = iron_document::table::decor(self.doc, self.id, grid);
                for (rect, c) in decor.bands {
                    if let Some(c) = self.ink(c) {
                        b.fill(at, c, rect);
                    }
                }
                for (line, width, c) in decor.lines {
                    if let Some(c) = self.ink(c) {
                        b.stroke(at, Stroke::new(width).with_caps(Cap::Butt), c, line);
                    }
                }
            }
            return;
        }
        if ty == "text" {
            let m = text::measure(self, self.id);
            if m.layout.text().is_empty() {
                return;
            }
            let offset = Affine::translate(m.offset);
            // Words given no colour are readable on their page.
            let fill = fill.or_else(|| {
                self.get(leaf!("fill.color"))
                    .is_none()
                    .then(|| self.ink(text::readable(self.doc, self.id, self.doc.dark())))
                    .flatten()
            });
            for p in m.layout.paints.iter() {
                if let iron_text::TextPaint::Color {
                    transform,
                    ops,
                    foreground,
                } = p
                {
                    let fg = foreground
                        .or_else(|| self.get(leaf!("fill.color")).and_then(|v| v.as_color()))
                        .unwrap_or([0., 0., 0., 1.]);
                    color_glyph(b, offset * *transform, &mut ops.iter(), fg);
                } else if let iron_text::TextPaint::Fill { color, ink } = p {
                    let paint = match color {
                        Some(c) => self.ink(*c),
                        None => fill,
                    };
                    if let Some(c) = paint {
                        b.fill(offset, c, ink.clone());
                    }
                    if let Some(c) = stroke {
                        b.stroke(offset, self.style(&ink.clone().into()), c, ink.clone());
                    }
                }
            }
            return;
        }
        if fill.is_none() && stroke.is_none() && self.get(leaf!("gradient.start")).is_none() {
            return;
        }
        let outline: Shape = if ty == "path" {
            let g = contour::geometry(self, self.id);
            if let Some(s) = g.series() {
                Shape::Series(s.clone())
            } else {
                if !g.fill_outline().elements().is_empty()
                    && let Some(c) = self.brush(g.fill_outline().bounding_box(), fill)
                {
                    let rule = match contour::fill_rule(self, self.id) {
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
                let (w, h) = (self.num(leaf!("size.w"), 100.), self.num(leaf!("size.h"), 100.));
                let rect = Rect::new(0., 0., w, h);
                let radii = [leaf!("corners.tl"), leaf!("corners.tr"), leaf!("corners.br"), leaf!("corners.bl")]
                    .map(|p| self.num(p, 0.));
                let [tl, tr, br, bl] = shape::clamp_radii(w, h, radii);
                if radii == [0.; 4] {
                    rect.into()
                } else {
                    rect.to_rounded_rect((tl, tr, br, bl)).into()
                }
            } else {
                let Some(contours) = shape::outline(self, self.id) else {
                    return;
                };
                shape::to_bez(&contours).into()
            };
            if let Some(c) = self.brush(shape.bounding_box(), fill) {
                b.fill(at, c, shape.clone());
            }
            shape
        };
        if let Some(c) = stroke {
            let style = self.style(&outline);
            let start = self.num(leaf!("trim.start"), 0.);
            let end = self.num(leaf!("trim.end"), 1.);
            if start > 0. || end < 1. {
                let mode = geometry::TrimMode::named(&self.word(leaf!("trim.mode")));
                let path = geometry::trim(
                    &outline.to_path(),
                    start,
                    end,
                    self.num(leaf!("trim.offset"), 0.),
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
        let join = match self.word(leaf!("stroke.join")).as_str() {
            "miter" => Join::Miter,
            "bevel" => Join::Bevel,
            _ => Join::Round,
        };
        let cap = match self.word(leaf!("stroke.cap")).as_str() {
            "butt" => Cap::Butt,
            "square" => Cap::Square,
            _ => Cap::Round,
        };
        let style = Stroke::new(self.num(leaf!("stroke.width"), 1.))
            .with_join(join)
            .with_caps(cap)
            .with_miter_limit(self.num(leaf!("stroke.miter"), 4.));
        let mut dash: Vec<f64> = self
            .word(leaf!("stroke.dash"))
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|v| v.parse().ok())
            .collect();
        if dash.iter().all(|d| *d == 0.) || dash.iter().any(|d| *d < 0. || !d.is_finite()) {
            return style;
        }
        let nominal = self.num(leaf!("stroke.path_length"), 0.);
        let mut offset = self.num(leaf!("stroke.dash_offset"), 0.);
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

    fn slider_geometry(&self) -> (f64, f64, f64) {
        let (w, h) = (self.num(leaf!("size.w"), 200.), self.num(leaf!("size.h"), 24.));
        let (min, max) = (self.num(leaf!("slider.min"), 0.), self.num(leaf!("slider.max"), 1.));
        let value = self
            .doc
            .presented_number(Leaf {
                node: self.id,
                path: leaf!("slider.value").path(),
            })
            .unwrap_or(0.);
        let t = if max > min {
            ((value - min) / (max - min)).clamp(0., 1.)
        } else {
            0.
        };
        (w, h, t)
    }
    fn slider(&self, b: &mut DisplayListBuilder<'_>) {
        let (w, h, t) = self.slider_geometry();
        let at = Affine::IDENTITY;
        let thumb = slider::thumb(w, h, t);
        let track = self.color(leaf!("slider.track_color"));
        if let Some(c) = track {
            b.fill(at, c, slider::track(w, h));
        }
        if t > 0.
            && let Some(c) = self.color(leaf!("slider.color"))
        {
            b.fill(at, c, slider::track(w * t, h));
        }
        if let Some(c) = self.color(leaf!("slider.thumb_color")) {
            b.fill(at, c, thumb);
        }
        if let Some(c) = track {
            b.stroke(at, Stroke::new(0.75), c, thumb);
        }
    }
}

fn color_glyph<'a>(
    b: &mut crate::display_list::DisplayListBuilder<'_>,
    at: kurbo::Affine,
    ops: &mut impl Iterator<Item = &'a iron_text::ColorOp>,
    foreground: [f32; 4],
) {
    use iron_text::{ColorFill, ColorOp};
    while let Some(op) = ops.next() {
        match op {
            ColorOp::PushClip { transform, path } => {
                b.clipped(at * *transform, path.clone(), |b| {
                    color_glyph(b, at, ops, foreground)
                });
            }
            ColorOp::PushLayer(mode) => b.blended(*mode, |b| color_glyph(b, at, ops, foreground)),
            ColorOp::PopClip | ColorOp::PopLayer => return,
            ColorOp::Fill {
                transform,
                path,
                fill,
            } => {
                let brush: crate::display_list::Brush = match fill {
                    ColorFill::Solid(c) => peniko::Color::new(*c).into(),
                    ColorFill::Foreground(a) => peniko::Color::new([
                        foreground[0],
                        foreground[1],
                        foreground[2],
                        foreground[3] * a,
                    ])
                    .into(),
                    ColorFill::Gradient(g) => g.clone().into(),
                };
                b.fill(at * *transform, brush, path.clone());
            }
        }
    }
}
