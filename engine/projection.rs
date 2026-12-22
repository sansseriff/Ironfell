//! Painter-ordered drawing leaves of a settled composition. Register Inter
//! before settling so layout and the glyph outlines use the same metrics.
use crate::display_list::{DisplayListBuilder, DrawCmd, Recorded, Shape};
use iron_document::{
    Leaf, NodeId, Store, Value, appearance::ClipFrame, composition, contour, expand, facet::Frame,
    geometry, shape, slider, text,
};
use kurbo::{Affine, Cap, Ellipse, Join, ParamCurveArclen, Rect, Shape as _, Stroke};
use peniko::{BlendMode, Color, Compose, Fill, Mix};

use std::{rc::Rc, sync::Arc};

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
    boundary: Option<Box<Boundary>>,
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
        && (Paint { doc, id })
            .get("mask.enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
}

// The start is recorded even when there are no rows. Keep separate anchors
// for adjacent empty repeats. The path is per occurrence, not per definition.
pub struct Collection {
    pub owner: NodeId,
    pub start: usize,
    pub rows: Vec<(NodeId, usize)>,
    pub path: Vec<NodeId>,
    depth: usize,
}
impl Collection {
    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|r| r.1 == 0)
    }
    pub fn prepare(
        &self,
        doc: &Store,
        reads: &mut std::collections::HashSet<NodeId>,
        added: &[NodeId],
        base: Affine,
    ) -> Option<Vec<Vec<Item>>> {
        // A boundary can live on the first or last old leaf, or on another
        // sibling of a mask. Rebuild those balanced layers.
        if self.path.iter().any(|&id| {
            doc.tree().ty_of(id).is_some_and(|t| t.name() == "embed")
                || wraps(doc, id)
                || beside_mask(doc, id)
        }) {
            return None;
        }
        let mut scene = Scene::empty(doc, reads);
        let world = scene.enter(&self.path, base)?;
        added
            .iter()
            .map(|&id| {
                if is_mask(doc, id) {
                    return None;
                }
                scene.visit(id, world, self.depth);
                if !scene.collections.is_empty()
                    || scene.items.iter().any(|item| {
                        item.embed
                            || item
                                .commands
                                .iter()
                                .any(|c| matches!(c, DrawCmd::Texture { .. }))
                    })
                {
                    return None;
                }
                Some(std::mem::take(&mut scene.items))
            })
            .collect()
    }
}

pub fn project_tracked(
    doc: &Store,
    page: NodeId,
    reads: &mut std::collections::HashSet<NodeId>,
) -> (Vec<Item>, Vec<Collection>) {
    let mut scene = Scene::empty(doc, reads);
    scene.children(page, Affine::IDENTITY, 0);
    (scene.items, scene.collections)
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
    let paint = Paint { doc, id };
    paint.num("blur.radius", 0.) > 0. || paint.num("appearance.opacity", 1.) < 1.
}

/// Whether a node masks, or may be masked by, the ones beside it.
fn beside_mask(doc: &Store, id: NodeId) -> bool {
    let tree = doc.tree();
    let masks = |n| tree.has(n, iron_document::FacetKind::Mask);
    masks(id) || tree.parent_of(id).is_some_and(|p| tree.children(p).iter().any(|&n| masks(n)))
}

/// How much of a drawing path to project again when its last node changed:
/// up to the outermost layer around it, since a layer opens on its first shape
/// and closes on its last. None is the whole page. `masked` keeps what was
/// found under each parent.
pub fn part_of(
    doc: &Store,
    path: &[NodeId],
    masked: &mut std::collections::HashMap<Option<NodeId>, bool>,
) -> Option<usize> {
    for (i, &id) in path.iter().enumerate() {
        if *masked.entry(doc.tree().parent_of(id)).or_insert_with(|| beside_mask(doc, id)) {
            return (i > 0).then_some(i);
        }
        if wraps(doc, id) {
            return Some(i + 1);
        }
    }
    (!path.is_empty()).then_some(path.len())
}

/// Project one occurrence of one node: the last of `path`, whose other nodes
/// enclose it without making layers (`part_of`). `base` is the page's space.
pub fn project_part(
    doc: &Store,
    path: &[NodeId],
    base: Affine,
    reads: &mut std::collections::HashSet<NodeId>,
) -> Option<(Vec<Item>, Vec<Collection>)> {
    let (&id, around) = path.split_last()?;
    let mut scene = Scene::empty(doc, reads);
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
    Some((scene.items, scene.collections))
}

impl Item {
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
            && self.clips().len() == old.clips().len()
            && self.clips().iter().zip(old.clips()).all(|(a, b)| {
                a.world == b.world && a.recording.cmds() == b.recording.cmds()
            })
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
            let paint = Paint { doc, id: self.id };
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
    pub fn refresh(&self, doc: &Store, moved_group: Option<Affine>) -> Option<Self> {
        let mut base = self.inherited?;
        let mut reads = Default::default();
        let mut scene = Scene::empty(doc, &mut reads);
        if let Some(page) = moved_group {
            // Inherited filter bases require a new projection.
            if self.scope.path.iter().any(|&id| (Paint { doc, id }).num("blur.radius", 0.) > 0.) {
                return None;
            }
            base = scene.enter(&self.scope.path, page)?;
        } else {
            scene.clips = self.scope.clips.clone();
            scene.scope = self.scope.clone();
        }
        scene.visit(self.id, base, 0);
        let mut item = scene.items.pop()?;
        if item.id != self.id
            || item.inherited.is_none()
            || !scene.items.is_empty()
            || is_mask(doc, self.id) != self.mask
        {
            return None;
        }
        if let Some(boundary) = &self.boundary {
            for layer in &boundary.opens {
                let current = match *layer {
                    Layer::Opacity(id, _) => {
                        let alpha = (Paint { doc, id }).num("appearance.opacity", 1.);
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
        Some(item)
    }
}

struct Scene<'a> {
    collections: Vec<Collection>,
    doc: &'a Store,
    reads: &'a mut std::collections::HashSet<NodeId>,
    items: Vec<Item>,
    scope: Rc<Scope>,
    clips: Vec<Clip>,
}

impl<'a> Scene<'a> {
    fn empty(doc: &'a Store, reads: &'a mut std::collections::HashSet<NodeId>) -> Self {
        Self {
            doc,
            reads,
            items: vec![],
            clips: vec![],
            scope: Default::default(),
            collections: vec![],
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
        let tree = doc.tree();
        self.reads.insert(parent);
        let repeated = expand::is_item_owner(tree, parent);
        let start = self.items.len();
        let index = self.collections.len();
        let mut rows = Vec::new();
        let mut masks = Vec::new();
        for &id in tree.children(parent).iter() {
            // Only the generated items draw, never their prototypes.
            if repeated && id.item_of(parent).is_none() {
                continue;
            }
            let first = self.items.len();
            self.visit(id, base, depth);
            if repeated {
                rows.push((id, self.items.len() - first));
            }
            if is_mask(doc, id) {
                if let Some(item) = self.items.get_mut(first).filter(|item| item.id == id) {
                    item.mask = true;
                }
                masks.push((first, self.items.len()));
            }
        }
        // Mask compositing can truncate its whole source, including
        // recorded ranges. Never keep a dangling anchor in that source.
        if !masks.is_empty() {
            self.collections.truncate(index);
        }
        // Nested collections are updated at the inner boundary only.
        // A missing outer anchor forces full projection on an outer edit.
        if repeated
            && masks.is_empty()
            && index == self.collections.len()
            && self.scope.path.last() == Some(&parent)
        {
            self.collections.push(Collection {
                owner: parent,
                start,
                rows,
                path: self.scope.path.clone(),
                depth,
            });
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
            boundary: None,
        });
    }

    fn visit(&mut self, id: NodeId, base: Affine, depth: usize) {
        let doc = self.doc;
        let tree = doc.tree();
        let Some(node) = tree.live(id) else { return };
        let ty = node.ty.name();
        self.reads.insert(id);
        let world = base * Affine::new(doc.local_affine(id).0);
        if !world.is_finite() || world.determinant() == 0.0 {
            return;
        }
        let first = self.items.len();
        let paint = Paint { doc, id };
        let opacity = paint.num("appearance.opacity", 1.0).clamp(0.0, 1.0) as f32;
        let leaf = matches!(
            ty,
            "rect" | "ellipse" | "path" | "text" | "slider" | "table"
        ) && tree.children(id).is_empty();
        if opacity == 0.0 {
            if leaf && !is_mask(doc, id) {
                self.dormant(id, base, world);
            }
            return;
        }
        // Composite the subtree once. Per-leaf alpha double paints overlaps.
        let blur = paint.num("blur.radius", 0.).max(0.);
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
            let w = paint.num("size.w", 100.);
            let h = paint.num("size.h", 100.);
            if w > 0. && h > 0. && paint.get("raster.values").is_some() {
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
            if matches!(
                ty,
                "rect" | "ellipse" | "path" | "text" | "slider" | "table"
            ) {
                let list = Recorded::record(|b| {
                    if let Some(c) = paint.color("shadow.color") {
                        let delta = kurbo::Vec2::new(
                            paint.num("shadow.dx", 0.),
                            paint.num("shadow.dy", 4.),
                        );
                        let sigma = paint.num("shadow.blur", 4.).max(0.) * 0.5;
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
                    self.push(id, world, bounds, list, false, leaf.then_some(base));
                }
            }
            self.descend(id, id, world, outer, depth);
        }
        if leaf && first == self.items.len() && !is_mask(doc, id) {
            self.dormant(id, base, world);
        }
        self.clips.truncate(outer);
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
            boundary: None,
        });
    }
}

struct Paint<'a> {
    doc: &'a Store,
    id: NodeId,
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

    fn ink(&self, rgba: [f32; 4]) -> Option<Color> {
        (rgba[3] > 0.).then(|| Color::new(rgba))
    }

    fn color(&self, path: &str) -> Option<Color> {
        self.ink(self.get(path)?.as_color()?)
    }

    fn brush(&self, bounds: Rect, solid: Option<Color>) -> Option<crate::display_list::Brush> {
        let Some(mut a) = self.get("gradient.start").and_then(|v| v.as_color()) else {
            return solid.map(Into::into);
        };
        let mut b = self
            .get("gradient.end")
            .and_then(|v| v.as_color())
            .unwrap_or(a);
        let opacity = self.num("fill.opacity", 1.).clamp(0., 1.) as f32;
        a[3] *= opacity;
        b[3] *= opacity;
        let point = |x, y| {
            kurbo::Point::new(
                bounds.x0 + bounds.width() * x,
                bounds.y0 + bounds.height() * y,
            )
        };
        let start = point(self.num("gradient.x0", 0.), self.num("gradient.y0", 0.));
        let end = point(self.num("gradient.x1", 1.), self.num("gradient.y1", 1.));
        let g = if self.word("gradient.kind") == "radial" {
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
        if ty == "table" {
            let r = Rect::new(0., 0., self.num("size.w", 0.), self.num("size.h", 0.));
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
            if text::content(self.doc, self.id).is_empty() {
                return;
            }
            let m = text::measure(self.doc, self.id);
            let offset = Affine::translate(m.offset);
            // Words given no colour are readable on their page.
            let fill = fill.or_else(|| {
                self.get("fill.color")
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
                        .or_else(|| self.get("fill.color").and_then(|v| v.as_color()))
                        .unwrap_or([0., 0., 0., 1.]);
                    color_glyph(b, offset * *transform, &mut ops.iter(), fg);
                } else if let iron_text::TextPaint::Fill { color, path } = p {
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
        if fill.is_none() && stroke.is_none() && self.get("gradient.start").is_none() {
            return;
        }
        let outline: Shape = if ty == "path" {
            let g = contour::geometry(self.doc, self.id);
            if let Some(s) = g.series() {
                Shape::Series(s.clone())
            } else {
                if !g.fill_outline().elements().is_empty()
                    && let Some(c) = self.brush(g.fill_outline().bounding_box(), fill)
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
            if let Some(c) = self.brush(shape.bounding_box(), fill) {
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

    fn slider_geometry(&self) -> (f64, f64, f64) {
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
        (w, h, t)
    }
    fn slider(&self, b: &mut DisplayListBuilder<'_>) {
        let (w, h, t) = self.slider_geometry();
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
