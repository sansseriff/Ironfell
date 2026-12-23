//! One transparent canvas. Each panel retains its own placements and each
//! camera its own forward buffers so all can be submitted together.
use super::*;
use display_list::{DrawCmd, Recorded};
use crate::solids::{Model, Shape};
use crate::damage::{self, Damage};
use crate::stage;
use glam::{Mat4, Vec3};
use iron_document::{
    Value as DocValue,
    composition::{self, Dims},
};
use kurbo::{Affine, Rect};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

// Selection lives in the session tree. Its relations affect chrome, while
// consumers of selection still report their resolved leaves in the same delta.
pub(super) fn scene_structure(doc: &Store, delta: &iron_document::Changes) -> bool {
    if scene_relations(doc, delta)
        || delta.geometry.everything()
        || !delta.removed.is_empty()
        || !delta.moved.is_empty()
        || !delta.loaded.is_empty()
        || !delta.unloaded.is_empty()
    {
        return true;
    }
    let metadata = |id: NodeId| {
        id.is_session()
            && doc
                .tree()
                .ty_of(id)
                .is_some_and(|t| matches!(t.name(), "session" | "selection"))
    };
    let selection_init = !delta.created.is_empty() && delta.created.iter().copied().all(metadata);
    (!delta.created.is_empty() && !selection_init)
        || delta
            .structure
            .iter()
            .chain(&delta.geometry.shaped)
            .any(|p| p.map_or(!selection_init, |id| !metadata(id)))
}

fn scene_relations(doc: &Store, delta: &iron_document::Changes) -> bool {
    delta.relations.iter().any(|&(id, _)| {
        !id.is_session() || doc.tree().ty_of(id).is_none_or(|t| t.name() != "selection")
    })
}

enum Output {
    Surface(Surface<'static>, SurfaceConfiguration),
    #[cfg(test)]
    Offscreen(Texture),
}

pub struct Panels {
    host: Host,
    output: Output,
    d: Device,
    q: Queue,
    present: RenderPipeline,
    chrome: RenderPipeline,
    renderer: mesh::Renderer,
    geometry: mesh::Geometry,
    panels: HashMap<String, Panel>,
    worlds: HashMap<NodeId, World>,
    pages: HashMap<NodeId, Page>,
    /// What stands in 3D pages, by its embed.
    planes: Planes,
    /// When the 3D pages were last composed. What is asked of them before the
    /// next frame is asked of what shows.
    clock: f64,
    /// `present` and `chrome` for a texture rather than the canvas.
    stack: [RenderPipeline; 2],
    /// A picture let go when its view moved, for the next move to draw into.
    spare: Option<TextureView>,
}

/// The 2D pages standing in 3D ones: how much of each shows, and its picture.
#[derive(Default)]
struct Planes {
    regions: HashMap<NodeId, Rect>,
    pictures: HashMap<NodeId, Rc<TextureView>>,
}

/// How a 3D page is seen: the camera's place, and its lens.
struct Lens {
    eye: Mat4,
    projection: Mat4,
}

/// The box a page's own camera frames, on its way to another.
#[derive(Clone, Copy)]
struct Framing {
    from: (Vec3, Vec3),
    to: (Vec3, Vec3),
    start: f64,
}
impl Framing {
    const TIME: f64 = 200.;
    fn at(&self, now: f64) -> (Vec3, Vec3) {
        let t = ((now - self.start) / Self::TIME).clamp(0., 1.) as f32;
        let t = t * t * (3. - 2. * t);
        (self.from.0.lerp(self.to.0, t), self.from.1.lerp(self.to.1, t))
    }
}

#[derive(Default)]
struct Panel {
    overlay: Option<tools::Overlay>,
    /// Pins, ports and controls, drawn beside the selection's box.
    marks: Vec<wiring::Mark>,
    hover: Vec<NodeId>,
    guides: kurbo::BezPath,
    policy: iron_document::contexts::Values,
    output: Option<TextureView>,
    rect: [u32; 4],
    stamp: Option<(NodeId, [u32; 2], Affine, [f32; 2], f64)>,
    /// The selected nodes this page draws.
    mark: Vec<NodeId>,
    chrome: Option<Chrome>,
    embeds: Vec<(NodeId, Option<NodeId>, NodeId, [u32; 2])>,
    binding: Option<(TextureView, BindGroup)>,
    scene: mesh::Scene,
    // When a zoom last reused `scene` at a scale it was not flattened for.
    rough: Option<f64>,
    /// When it was last drawn with the few samples that keep up with motion.
    coarse: Option<f64>,
    /// When a box of it was last drawn with few samples, over a fine rest.
    patchy: Option<f64>,
    /// The finer picture on its way.
    finer: Option<Finer>,
    // Page items drawn so far. A large new page fills in over several frames.
    drawn: usize,
    loading: bool,
    cameras: Vec<Camera>,
}

/// Pages this large zoom by scaling their kept geometry until the zoom has
/// paused for `SHARPEN_MS`, then redraw at the exact scale. Smaller pages
/// redraw exactly on every zoom frame.
const ROUGH_ITEMS: usize = 2_000;
const SHARPEN_MS: f64 = 120.;
/// How finely what has stopped moving is drawn once more: 36 samples a pixel.
const FINE: u32 = 3;
/// A page that gained this many items draws them as their geometry is built,
/// `SLICE_MS` at a time, so input and other panels keep running.
const LOADING_ITEMS: usize = 1_000;
const SLICE_MS: f64 = 40.;
impl Panel {
    fn sharpen_due(&self) -> bool {
        self.rough.is_some_and(|t| now_ms() - t >= SHARPEN_MS)
    }
    fn refine_due(&self) -> bool {
        [self.coarse, self.patchy].into_iter().flatten().any(|t| now_ms() - t >= SHARPEN_MS)
    }
}

/// A finer picture of a panel, drawn a tile a frame. What changes meanwhile is
/// drawn again once it is complete.
struct Finer {
    image: TextureView,
    tiles: u32,
    stale: Damage,
}

struct Chrome {
    bounds: Rect,
    image: TextureView,
    binding: BindGroup,
}

struct Raster {
    key: mesh::TextureId,
    view: Rc<TextureView>,
    pixels: Vec<u8>,
}
/// `len` items now stand where `old` were. A layer is still open after each
/// number of them in `open`.
struct Splice {
    old: std::ops::Range<usize>,
    len: usize,
    open: Vec<usize>,
}
impl Splice {
    fn new(old: std::ops::Range<usize>, new: &[(projection::Item, Arc<Recorded>)]) -> Self {
        let mut depth = 0isize;
        let mut open = vec![];
        for (i, (_, list)) in new.iter().enumerate() {
            for cmd in list.cmds() {
                depth += match cmd {
                    DrawCmd::PopLayer => -1,
                    DrawCmd::PushClip { .. }
                    | DrawCmd::PushBlend { .. }
                    | DrawCmd::PushOpacity { .. }
                    | DrawCmd::PushBlur { .. }
                    | DrawCmd::PushShadow { .. } => 1,
                    _ => 0,
                };
            }
            if depth != 0 {
                open.push(i + 1);
            }
        }
        Self { old, len: new.len(), open }
    }
    /// Where an item before the edit is after it, unless it was replaced.
    fn follow(&self, i: usize) -> Option<usize> {
        if i < self.old.start {
            Some(i)
        } else {
            (i >= self.old.end).then(|| i - self.old.len() + self.len)
        }
    }
}
/// A stretch of a page to project again, named by drawing path.
struct Part {
    path: Vec<NodeId>,
    old: std::ops::Range<usize>,
    /// The path no longer draws here.
    gone: bool,
}
/// The parts a change set touches. Item numbers are from before it.
#[derive(Default)]
struct Parts {
    /// Occurrences that stay where they are, with an item in each.
    here: BTreeMap<Vec<NodeId>, usize>,
    /// New places, with the item each comes before.
    new: BTreeMap<Vec<NodeId>, usize>,
    gone: Vec<(Vec<NodeId>, std::ops::Range<usize>)>,
    /// Which parents hold a mask.
    masked: HashMap<NodeId, bool>,
}
impl Parts {
    fn any(&self) -> bool {
        !(self.here.is_empty() && self.new.is_empty() && self.gone.is_empty())
    }
}
struct Page {
    missing: HashSet<String>,
    rasters: HashMap<NodeId, Raster>,
    dirty: bool,
    /// The items an edit redrew, when the rest of the page kept its drawing.
    patched: Option<Vec<usize>>,
    /// The edits this frame that gave a stretch of items another length or
    /// other layers, in the order they were made.
    splices: Vec<Splice>,
    /// A motion ended this frame, so shapes are in other frames than drawn.
    renumbered: bool,
    /// What this frame changed, before and after.
    damage: Damage,
    occurrences: HashMap<NodeId, Vec<usize>>,
    // A group may appear through multiple instances. Store compact painting
    // ranges rather than duplicating an ancestor index per descendant.
    groups: HashMap<NodeId, Vec<std::ops::Range<usize>>>,
    seen: projection::Seen,
    /// Placed on the page as it was projected; `motions` carry them since.
    items: Vec<(projection::Item, Arc<Recorded>)>,
    motions: Vec<motion::Motion>,
}
/// Which of these children to keep so that their ranks rise and they hold the
/// most shapes. Each is a rank and a number of shapes. No rank never stays.
fn in_order(children: &[(Option<usize>, usize)]) -> Vec<bool> {
    // The heaviest run ending at each rank, without those a lower rank beats.
    let mut ends = BTreeMap::<usize, (usize, usize)>::new();
    let mut last = vec![None; children.len()];
    for (i, &(rank, shapes)) in children.iter().enumerate() {
        let Some(rank) = rank else { continue };
        let before = ends.range(..rank).next_back().map(|(_, &run)| run);
        last[i] = before.map(|(_, i)| i);
        let total = before.map_or(0, |(total, _)| total) + shapes;
        while let Some((&next, _)) = ends.range(rank..).next().filter(|(_, run)| run.0 <= total) {
            ends.remove(&next);
        }
        ends.insert(rank, (total, i));
    }
    let mut out = vec![false; children.len()];
    let mut at = ends.last_key_value().map(|(_, run)| run.1);
    while let Some(i) = at {
        out[i] = true;
        at = last[i];
    }
    out
}
/// The innermost motion that carries the nodes at a drawing path.
fn around<'a>(motions: &'a [motion::Motion], path: &[NodeId]) -> Option<&'a motion::Motion> {
    let held = motions.iter().filter(|m| path.starts_with(&m.path));
    held.max_by_key(|m| m.path.len())
}
/// Keep each motion around its own items after an edit under `path`. True when
/// one ended, which renumbers the frames of the others.
fn carry_motions(
    motions: &mut Vec<motion::Motion>,
    splice: &Splice,
    path: &[NodeId],
    next: &[(projection::Item, Arc<Recorded>)],
) -> bool {
    let (old, len, count) = (&splice.old, splice.len, motions.len());
    // New items are already where such a group has gone.
    motions.retain(|m| {
        path.starts_with(&m.path) || m.range.start < old.start || m.range.end > old.end
    });
    for m in motions.iter_mut() {
        if path.starts_with(&m.path) {
            m.range.end = m.range.end - old.len() + len;
            for (item, _) in next {
                m.bounds = m.bounds.union(item.covers());
            }
        } else if m.range.start >= old.end {
            m.range = m.range.start - old.len() + len..m.range.end - old.len() + len;
        }
    }
    motions.len() != count
}
fn index_item(
    groups: &mut HashMap<NodeId, Vec<std::ops::Range<usize>>>,
    occurrences: &mut HashMap<NodeId, Vec<usize>>,
    i: usize,
    item: &projection::Item,
) {
    for &id in item.ancestors() {
        let ranges = groups.entry(id).or_default();
        if let Some(r) = ranges.last_mut().filter(|r| r.end == i) {
            r.end += 1;
        } else {
            ranges.push(i..i + 1);
        }
    }
    occurrences.entry(item.id).or_default().push(i);
}
impl Page {
    /// Where an item's group has gone since the page was projected.
    fn moved(&self, i: usize) -> Affine {
        motion::of(&self.motions, i).map_or(Affine::IDENTITY, |k| self.motions[k].m)
    }
    fn world(&self, i: usize) -> Affine {
        self.moved(i) * self.items[i].0.world
    }
    /// The frame an item is recorded in.
    fn frame(&self, i: usize) -> u32 {
        motion::of(&self.motions, i).map_or(mesh::PAGE, |k| mesh::GROUPS + k as u32)
    }

    fn index(&mut self) {
        self.occurrences.clear();
        self.groups.clear();
        for (i, (item, _)) in self.items.iter().enumerate() {
            index_item(&mut self.groups, &mut self.occurrences, i, item);
        }
    }

    /// One occurrence of a node, around an item in it: the items its drawing
    /// path covers.
    fn covers(&self, path: &[NodeId], seed: usize) -> std::ops::Range<usize> {
        let mut r = seed..seed;
        while r.end < self.items.len() && self.items[r.end].0.within(path) {
            r.end += 1;
        }
        while r.start > 0 && self.items[r.start - 1].0.within(path) {
            r.start -= 1;
        }
        r
    }

    /// The occurrences of a node that encloses others, as drawing paths and an
    /// item in each. Neighbouring instances share one stretch in `groups`.
    fn parts(&self, id: NodeId) -> Vec<(Vec<NodeId>, usize)> {
        let mut out = vec![];
        for r in self.groups.get(&id).into_iter().flatten() {
            let mut i = r.start;
            while i < r.end {
                let around = self.items[i].0.ancestors();
                let k = around.iter().position(|&n| n == id).unwrap();
                let path = around[..=k].to_vec();
                let end = self.covers(&path, i).end;
                out.push((path, i));
                i = end;
            }
        }
        out
    }

    /// Where a node that has drawn nothing so far would draw: its drawing
    /// paths, and the item it would come before.
    fn vacancies(
        &self,
        doc: &Store,
        page: NodeId,
        mut id: NodeId,
        unsettled: &HashSet<NodeId>,
    ) -> Option<Vec<(Vec<NodeId>, usize)>> {
        let tree = doc.tree();
        let holders = loop {
            let parent = tree.parent_of(id)?;
            if parent == page {
                break vec![(vec![], 0..self.items.len())];
            }
            let parts = self.parts(parent);
            if !parts.is_empty() {
                let ranged = |(path, seed): (Vec<_>, _)| {
                    let r = self.covers(&path, seed);
                    (path, r)
                };
                break parts.into_iter().map(ranged).collect();
            }
            // A shape drawn on its own holds what is under it.
            if let Some(items) = self.occurrences.get(&parent) {
                break items.iter().map(|&i| (self.items[i].0.path(), i..i + 1)).collect();
            }
            if !self.seen.nodes.contains(&parent) {
                return None;
            }
            id = parent;
        };
        let siblings = tree.children(tree.parent_of(id)?);
        let after = siblings.iter().position(|&n| n == id)? + 1;
        let first = |n: &NodeId, r: &std::ops::Range<usize>| {
            let own = self.occurrences.get(n).into_iter().flatten().copied();
            let held = self.groups.get(n).into_iter().flatten().map(|g| g.start);
            own.chain(held).filter(|i| r.contains(i)).min()
        };
        let place = |(mut path, r): (Vec<NodeId>, std::ops::Range<usize>)| {
            let settled = siblings[after..].iter().filter(|n| !unsettled.contains(n));
            let next = settled.into_iter().find_map(|n| first(n, &r));
            path.push(id);
            (path, next.unwrap_or(r.end))
        };
        Some(holders.into_iter().map(place).collect())
    }

    /// Project a node again wherever it draws, or would now.
    fn redo(
        &self,
        doc: &Store,
        page: NodeId,
        id: NodeId,
        unsettled: &HashSet<NodeId>,
        parts: &mut Parts,
    ) -> Result<(), (NodeId, &'static str)> {
        let tree = doc.tree();
        if let Some(items) = self.occurrences.get(&id) {
            parts.here.extend(items.iter().map(|&i| (self.items[i].0.path(), i)));
        }
        let held = self.parts(id);
        if !held.is_empty() {
            parts.here.extend(held);
        } else if self.occurrences.contains_key(&id) {
        } else if projection::can_draw(doc, id) {
            let places = self.vacancies(doc, page, id, unsettled);
            parts.new.extend(places.ok_or((id, "shape drawn from elsewhere"))?);
        } else {
            // A row or a point is part of the shape around it.
            let mut at = tree.parent_of(id);
            while let Some(n) = at.filter(|n| *n != page && !self.groups.contains_key(n)) {
                if let Some(items) = self.occurrences.get(&n) {
                    parts.here.extend(items.iter().map(|&i| (self.items[i].0.path(), i)));
                    break;
                }
                at = tree.parent_of(n);
            }
        }
        Ok(())
    }

    /// Nodes made, deleted, moved, or given or relieved of a facet. A parent's
    /// children that stay in order keep what they draw.
    fn rearrange(
        &self,
        doc: &Store,
        page: NodeId,
        delta: &iron_document::Changes,
        parts: &mut Parts,
        work: &mut Work,
    ) -> Result<HashSet<NodeId>, (NodeId, &'static str)> {
        let tree = doc.tree();
        let made: HashSet<_> = delta.created.iter().copied().collect();
        let moved: HashSet<_> = delta.moved.iter().map(|m| m.0).collect();
        // Moved nodes that their neighbours' new order leaves in place.
        let mut stay = HashSet::new();
        let here = |id: &NodeId| self.seen.nodes.contains(id) && tree.is_live(*id);
        // A relation can say what a `use` is a picture of.
        let ends = delta.relations.iter().flat_map(|r| [r.0, r.1]);
        let mut again: BTreeSet<_> = ends
            .filter(|n| here(n) && tree.ty_of(*n).is_some_and(|t| t.name() == "use"))
            .collect();
        // A new or lost facet reports its fields, which `update` reads, except
        // that a repeat's fields alone do not say its rows began or ended.
        let shaped = delta.geometry.shaped.iter().flatten().copied();
        let mut repeats = HashMap::<_, bool>::new();
        for leaf in &delta.slots {
            use iron_document::FacetKind::{Repeat, When};
            *repeats.entry(leaf.node).or_default() |= matches!(leaf.path.facet, Repeat | When);
        }
        for id in shaped.filter(|n| here(n) && !made.contains(n)) {
            let unsaid = || !delta.structure.contains(&Some(id));
            if repeats.get(&id).copied().unwrap_or_else(unsaid) {
                again.insert(id);
            }
        }
        for &parent in delta.structure.iter().flatten() {
            if !here(&parent) || made.contains(&parent) {
                continue;
            }
            let held = if parent == page {
                vec![(vec![], 0..self.items.len())]
            } else {
                let held = self.parts(parent).into_iter().map(|(path, i)| {
                    let r = self.covers(&path, i);
                    (path, r)
                });
                held.collect()
            };
            // A shape draws what is under it as part of itself.
            if held.is_empty() || self.occurrences.contains_key(&parent) {
                let children = projection::drawn_children(doc, parent);
                work.inserted += children.iter().filter(|n| made.contains(n)).count() as u64;
                again.insert(parent);
                continue;
            }
            let children = projection::drawn_children(doc, parent);
            let rank: HashMap<_, _> = children.iter().enumerate().map(|(i, &n)| (n, i)).collect();
            for (path, r) in held {
                let whole = (page, "the page is one layer");
                let layer = projection::layer_of(doc, &path, &self.seen, &mut parts.masked);
                if projection::masked(doc, &self.seen, parent, &mut parts.masked) {
                    if path.is_empty() {
                        return Err(whole);
                    }
                    parts.here.insert(path, r.start);
                    continue;
                }
                if let Some(n) = layer.map_err(|()| whole)? {
                    parts.here.insert(path[..n].to_vec(), r.start);
                    continue;
                }
                let below = |id: NodeId| [&path[..], &[id]].concat();
                let mut runs: Vec<(NodeId, std::ops::Range<usize>)> = vec![];
                for i in r.clone() {
                    let item = &self.items[i].0;
                    let id = item.ancestors().get(path.len()).copied().unwrap_or(item.id);
                    match runs.last_mut() {
                        Some(run) if run.0 == id => run.1.end = i + 1,
                        _ => runs.push((id, i..i + 1)),
                    }
                }
                // The children that stay, by their new order.
                let order = |id| rank.get(id).copied().filter(|_| !made.contains(id));
                let stays = in_order(&runs.iter().map(|(id, r)| (order(id), r.len())).collect::<Vec<_>>());
                let mut kept: Vec<(usize, usize)> = vec![];
                let mut lost = HashSet::new();
                for ((id, r), stays) in runs.into_iter().zip(stays) {
                    if stays {
                        kept.push((rank[&id], r.start));
                        if moved.contains(&id) {
                            stay.insert(id);
                        }
                    } else {
                        work.removed += u64::from(!tree.is_live(id));
                        lost.insert(id);
                        parts.gone.push((below(id), r));
                    }
                }
                work.kept += kept.len() as u64;
                let mut after = kept.iter().rev().peekable();
                let mut before = r.end;
                for (to, &id) in children.iter().enumerate().rev() {
                    if let Some(k) = after.next_if(|k| k.0 == to) {
                        before = k.1;
                    } else if (made.contains(&id) || moved.contains(&id) || lost.contains(&id))
                        && projection::can_draw(doc, id) {
                        work.inserted += u64::from(made.contains(&id));
                        parts.new.insert(below(id), before);
                    }
                }
            }
        }
        let mut unsettled = made;
        unsettled.extend(moved.difference(&stay));
        for id in again {
            self.redo(doc, page, id, &unsettled, parts)?;
        }
        Ok(unsettled)
    }

    /// Project the changed parts of the page again and put them where their
    /// old items were, or where they belong now.
    fn respan(
        &mut self,
        doc: &Store,
        mut parts: Parts,
        patched: &mut Vec<usize>,
        gpu: &mut Painter,
    ) -> Result<(), ()> {
        let under = |path: &[NodeId], set: &HashSet<Vec<NodeId>>, least: usize| {
            (1..=path.len() - least).any(|n| set.contains(&path[..n]))
        };
        // Nothing under a part that left is still where it was.
        let gone: HashSet<_> = parts.gone.iter().map(|g| g.0.clone()).collect();
        let new: HashSet<_> = parts.new.keys().cloned().collect();
        let mut here = BTreeMap::new();
        let mut places = vec![];
        for (path, seed) in std::mem::take(&mut parts.here) {
            if under(&path, &gone, 0) || under(&path, &new, 0) {
                continue;
            }
            let n = projection::layer_of(doc, &path, &self.seen, &mut parts.masked)?;
            here.entry(path[..n.unwrap_or(path.len())].to_vec()).or_insert(seed);
        }
        for (path, seed) in std::mem::take(&mut parts.new) {
            if under(&path, &gone, 1) || under(&path, &new, 1) {
                continue;
            }
            match projection::layer_of(doc, &path, &self.seen, &mut parts.masked)? {
                Some(n) if n < path.len() => {
                    here.entry(path[..n].to_vec()).or_insert(seed);
                }
                _ => places.push(Part { path, old: seed..seed, gone: false }),
            }
        }
        // A part covers any part inside it.
        let whole: HashSet<_> = here.keys().cloned().collect();
        places.retain(|p| !under(&p.path, &whole, 0));
        for (path, seed) in here {
            if !under(&path, &whole, 1) {
                places.push(Part { old: self.covers(&path, seed), path, gone: false });
            }
        }
        for (path, old) in std::mem::take(&mut parts.gone) {
            if !under(&path, &gone, 1) && !under(&path, &whole, 0) {
                places.push(Part { path, old, gone: true });
            }
        }
        places.sort_by(|a, b| {
            let place = |p: &Part| (p.old.start, p.old.end);
            place(a).cmp(&place(b)).then_with(|| {
                // New neighbours come in the order of the document.
                let tree = doc.tree();
                let k = a.path.iter().zip(&b.path).take_while(|(a, b)| a == b).count();
                let (Some(&x), Some(&y)) = (a.path.get(k), b.path.get(k)) else {
                    return a.path.len().cmp(&b.path.len());
                };
                (tree.order_of(x), x).cmp(&(tree.order_of(y), y))
            })
        });
        let mut fresh = Vec::with_capacity(places.len());
        for part in places {
            let base = around(&self.motions, &part.path[..part.path.len() - 1])
                .map_or(Affine::IDENTITY, |m| m.m.inverse());
            let items = if part.gone {
                vec![]
            } else {
                projection::project_part(doc, &part.path, base, &mut self.seen)
            };
            let mut next = Vec::with_capacity(items.len());
            for (k, mut item) in items.into_iter().enumerate() {
                let cmds = item.take_commands();
                self.picture(doc, item.id, &cmds, None, gpu);
                let same = |i: &usize| {
                    let (old, list) = &self.items[*i];
                    old.id == item.id && list.cmds() == cmds
                };
                let kept = Some(part.old.start + k)
                    .filter(|&i| i < self.items.len())
                    .filter(same)
                    .or_else(|| self.occurrences.get(&item.id)?.iter().copied().find(same));
                let list = kept.map(|i| self.items[i].1.clone()).unwrap_or_else(|| {
                    gpu.work.recordings += 1;
                    Arc::new(Recorded::of(cmds))
                });
                next.push((item, list));
            }
            fresh.push((part, next));
        }
        // The last part first, so earlier item numbers still hold.
        let mut reorder = false;
        let mut damage = std::mem::take(&mut self.damage);
        for (Part { path, old, .. }, next) in fresh.iter().rev() {
            gpu.work.parts += 1;
            gpu.work.note(|| {
                let id = path.last().unwrap();
                format!("Part {id} · {} shapes, now {}", old.len(), next.len())
            });
            let splice = Splice::new(old.clone(), next);
            let was = &self.items[old.clone()];
            let aligned = was.len() == next.len()
                && was.iter().zip(next).all(|((a, _), (b, _))| {
                    a.id == b.id && a.ancestors() == b.ancestors()
                });
            let mut touched: Vec<usize> = (0..next.len()).collect();
            if aligned {
                touched.retain(|&k| {
                    let ((a, x), (b, y)) = (&was[k], &next[k]);
                    !Arc::ptr_eq(x, y) || !b.same_place(a)
                });
            }
            let page = around(&self.motions, &path[..path.len() - 1])
                .map_or(Affine::IDENTITY, |m| m.m);
            if !touched.is_empty() || !aligned {
                let was = old.clone().map(|i| (self.moved(i), &self.items[i]));
                for (m, (item, _)) in was.chain(next.iter().map(|n| (page, n))) {
                    if !item.hidden {
                        damage.add(m.transform_rect_bbox(item.covers()));
                    }
                }
            }
            reorder |= !aligned;
            self.renumbered |= carry_motions(&mut self.motions, &splice, &path[..path.len() - 1], next);
            *patched = patched.iter().filter_map(|&i| splice.follow(i)).collect();
            patched.extend(touched.into_iter().map(|k| old.start + k));
            if !aligned || !splice.open.is_empty() {
                self.splices.push(splice);
            }
        }
        self.damage = damage;
        if fresh.iter().all(|(p, next)| p.old.len() == next.len()) {
            for (part, next) in fresh {
                self.items.splice(part.old, next);
            }
        } else {
            let mut rest = std::mem::take(&mut self.items).into_iter();
            let mut at = 0;
            for (part, next) in fresh {
                self.items.extend(rest.by_ref().take(part.old.start - at));
                rest.by_ref().take(part.old.len()).for_each(drop);
                self.items.extend(next);
                at = part.old.end;
            }
            self.items.extend(rest);
        }
        if reorder {
            self.index();
        }
        Ok(())
    }

    /// Have an image item's pixels ready to draw.
    fn picture(
        &mut self,
        doc: &Store,
        id: NodeId,
        commands: &[DrawCmd],
        prior: Option<Raster>,
        gpu: &mut Painter,
    ) {
        let pictures = |cmd: &DrawCmd| {
            matches!(cmd, DrawCmd::Texture { kind: display_list::TextureKind::Raster, .. })
        };
        if self.rasters.contains_key(&id) || !commands.iter().any(pictures) {
            return;
        }
        let raster = if let Some(DocValue::Asset(asset)) =
            get(doc, id, "raster.values")
        {
            asset.hash().and_then(|hash| {
                let view = gpu.photo(hash, &mut self.missing)?.0;
                Some(Raster {
                    key: mesh::TextureId(0),
                    view,
                    pixels: Vec::new(),
                })
            })
        } else {
            iron_document::raster::rgba(doc, id).map(|(w, h, pixels)| {
                gpu.upload(w, h, pixels, prior)
            })
        };
        if let Some(mut raster) = raster {
            let last = self.rasters.values().map(|r| r.key.0).min();
            raster.key = mesh::TextureId(last.unwrap_or(u64::MAX) - 1);
            self.rasters.insert(id, raster);
        }
    }

    fn project(doc: &Store, id: NodeId, mut old: Option<&mut Page>, gpu: &mut Painter) -> Self {
        let mut page = Self {
            missing: Default::default(),
            rasters: Default::default(),
            seen: Default::default(),
            items: Vec::new(),
            occurrences: Default::default(),
            groups: Default::default(),
            dirty: true,
            damage: Damage::all(),
            patched: None,
            splices: Vec::new(),
            renumbered: false,
            motions: Vec::new(),
        };
        let projected = projection::project_page(doc, id, &mut page.seen);
        for (i, mut item) in projected.into_iter().enumerate() {
            let commands = item.take_commands();
            let prior = old
                .as_deref_mut()
                .and_then(|p| p.rasters.remove(&item.id))
                .filter(|r| !r.pixels.is_empty());
            page.picture(doc, item.id, &commands, prior, gpu);
            let list = old
                .as_deref()
                .and_then(|p| {
                    // Retain the immutable recording even when an earlier sibling was inserted.
                    let same = |(old, list): &(projection::Item, Arc<Recorded>)| {
                        old.id == item.id && list.cmds() == commands
                    };
                    p.items.get(i).filter(|pair| same(pair)).or_else(|| {
                        p.occurrences.get(&item.id)?.iter().map(|&j| &p.items[j]).find(|pair| same(pair))
                    })
                })
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| {
                    gpu.work.recordings += 1;
                    Arc::new(Recorded::of(commands))
                });
            page.items.push((item, list));
        }
        page.index();
        page
    }

    /// Changes that name no part of the document to look at again.
    fn unscoped(delta: &iron_document::Changes) -> bool {
        delta.geometry.everything()
            || !delta.loaded.is_empty()
            || !delta.unloaded.is_empty()
            || (delta.structural() && delta.structure.is_empty())
    }

    fn update(
        &mut self,
        doc: &Store,
        page: NodeId,
        delta: &iron_document::Changes,
        gpu: &mut Painter,
    ) -> Result<(), (NodeId, &'static str)> {
        self.damage = Damage::default();
        self.patched = None;
        self.dirty = delta.intersects(&self.seen.nodes);
        if !self.dirty {
            return Ok(());
        }
        use iron_document::FacetKind;
        let mut roots = Parts::default();
        let unsettled = self.rearrange(doc, page, delta, &mut roots, gpu.work)?;
        let mut ids = BTreeMap::new();
        for leaf in delta.values.iter().chain(&delta.marks).chain(&delta.slots) {
            // Its background is under everything.
            if leaf.node == page {
                self.damage = Damage::all();
            }
            if !self.seen.nodes.contains(&leaf.node) || !doc.tree().is_live(leaf.node) {
                continue;
            }
            // Metadata drives other graph leaves. The resolved drawing
            // consumers, including newly materialized repeats, report changes.
            match leaf.path.facet {
                FacetKind::Raster => return Err((leaf.node, "raster source")),
                FacetKind::Track
                | FacetKind::Args
                | FacetKind::Query
                | FacetKind::Repeat
                | FacetKind::Item
                | FacetKind::Port => continue,
                facet => {
                    let state = ids.entry(&leaf.node).or_insert((true, false));
                    state.0 &= !projection::encloses(facet) || facet == FacetKind::Appearance;
                    state.1 |= facet == FacetKind::Appearance;
                }
            }
        }
        for id in delta.geometry.local.iter().chain(&delta.geometry.placement) {
            if self.seen.nodes.contains(id) && doc.tree().is_live(*id) {
                ids.entry(id).or_insert((true, false));
            }
        }
        let mut affected = BTreeSet::new();
        let mut moved = BTreeSet::new();
        let mut large = Vec::new();
        for (id, (pose, opacity)) in ids {
            if let Some(indices) = self.occurrences.get(id) {
                affected.extend(indices.iter().copied());
                continue;
            }
            let Some(ranges) = self.groups.get(id) else {
                self.redo(doc, page, *id, &unsettled, &mut roots)?;
                continue;
            };
            // A group's own layer is on its first and last shapes.
            let layered = |r: &std::ops::Range<usize>| self.items[r.start].0.opens_opacity(*id);
            let see_through = || number(doc, *id, "appearance.opacity", 1.);
            if !pose
                || opacity
                    && !(ranges.iter().all(layered) && (0. ..1.).contains(&see_through()) && see_through() > 0.)
            {
                roots.here.extend(self.parts(*id));
                continue;
            }
            if !(opacity || delta.geometry.placement.contains(id)) {
                continue;
            }
            for range in ranges {
                if !opacity && range.len() >= motion::LARGE {
                    large.push((*id, range.clone()));
                } else {
                    moved.extend(range.clone());
                }
            }
        }
        let mut marks = Vec::new();
        for (id, range) in large {
            if self.motions.iter().any(|m| m.is(id, &range)) {
                continue;
            }
            let items = self.items[range.clone()].iter().map(|(item, _)| item);
            if let Some(m) = motion::Motion::begin(doc, id, range.clone(), items) {
                // The list changes frame where the group starts and ends.
                marks.extend([range.start, range.end].into_iter().filter(|&i| i < self.items.len()));
                self.motions.push(m);
            } else {
                moved.extend(range);
            }
        }
        let mut carried = !marks.is_empty();
        for m in &mut self.motions {
            // One that was deleted ends with its items.
            if !m.path.iter().all(|n| doc.tree().is_live(*n)) {
                continue;
            }
            let (was, before) = (m.m, m.covers());
            if m.follow(doc).is_none() {
                return Err((page, "group far from where it was projected"));
            }
            if m.m != was {
                carried = true;
                self.damage.add(before);
                self.damage.add(m.covers());
            }
        }
        affected.extend(moved.iter().copied());
        let mut edits = Vec::with_capacity(affected.len());
        for i in affected {
            let page = moved.contains(&i).then(|| self.moved(i).inverse());
            let Some(item) = self.items[i].0.refresh(doc, page) else {
                roots.here.insert(self.items[i].0.path(), i);
                continue;
            };
            edits.push((i, item));
        }
        self.dirty = carried || !edits.is_empty() || roots.any();
        marks.extend(edits.iter().map(|(i, _)| *i));
        gpu.work.leaf_patches += edits.len() as u64;
        for (i, mut item) in edits {
            let moved = self.moved(i);
            let (old, list) = &mut self.items[i];
            for r in [&*old, &item].into_iter().filter(|i| !i.hidden).map(projection::Item::covers) {
                for m in self.motions.iter_mut().filter(|m| m.range.contains(&i)) {
                    m.bounds = m.bounds.union(r);
                }
                self.damage.add(moved.transform_rect_bbox(r));
            }
            let cmds = item.take_commands();
            if list.cmds() != cmds {
                gpu.work.recordings += 1;
                *list = Arc::new(Recorded::of(cmds));
            }
            *old = item;
        }
        if roots.any() && self.respan(doc, roots, &mut marks, gpu).is_err() {
            return Err((page, "the page is one layer"));
        }
        for (id, _) in &delta.removed {
            if !doc.tree().is_live(*id) {
                self.seen.nodes.remove(id);
                self.seen.masked.remove(id);
                self.rasters.remove(id);
            }
        }
        self.patched = (!self.renumbered).then_some(marks);
        Ok(())
    }
}

struct Camera {
    stamp: (NodeId, [f32; 28], u32),
    renderer: Forward,
    target: TextureView,
    image: TextureView,
}

// Panel images already contain premultiplied display-space bytes.
const PRESENT: &str = r#"
@group(0) @binding(0) var panel: texture_2d<f32>;
struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4f(uv * vec2f(2.,-2.) + vec2f(-1.,1.),0.,1.), uv);
}
@fragment fn fs(v: V) -> @location(0) vec4f {
    return textureLoad(panel, vec2i(v.uv * vec2f(textureDimensions(panel))), 0);
}
"#;

// A stroked path can enclose unrelated controls (e.g. L-shaped axes).
// Test the recorded, trimmed geometry only after bounds and clip rejection.
fn path_hit(commands: &[DrawCmd], point: kurbo::Point, screen: Affine, reach: f64) -> bool {
    use display_list::Shape;
    use kurbo::{ParamCurveNearest, Shape as _};
    commands.iter().any(|cmd| match cmd {
        DrawCmd::Fill {
            transform,
            shape: Shape::Path(path),
            fill_rule,
            ..
        } => {
            let winding = path.winding(transform.inverse() * point);
            match fill_rule {
                peniko::Fill::NonZero => winding != 0,
                peniko::Fill::EvenOdd => winding % 2 != 0,
            }
        }
        DrawCmd::Stroke {
            transform,
            shape,
            style,
            ..
        } => {
            let p = transform.inverse() * point;
            let radius = style.width * 0.5;
            match shape {
                Shape::Series(series) => series.contains(p, radius),
                // Only a round solid stroke is a constant-radius envelope.
                // For dashes, caps and corners use the renderer's stroker.
                Shape::Path(path)
                    if !style.dash_pattern.is_empty()
                        || style.start_cap != kurbo::Cap::Round
                        || style.end_cap != kurbo::Cap::Round
                        || style.join != kurbo::Join::Round =>
                {
                    mesh::stroke(path, style, 0.1).contains(p)
                }
                Shape::Path(path) => {
                    // Give fine round strokes a CSS-pixel target even under nonuniform transforms.
                    let m = screen * *transform;
                    path.segments().any(|seg| {
                        seg.nearest(p, 0.1).distance_sq <= radius * radius
                            || (m * seg).nearest(m * p, 0.1).distance_sq <= reach * reach
                    })
                }
                _ => false,
            }
        }
        _ => false,
    })
}

/// What is drawn under a point, and where on the page.
#[derive(Clone, Copy)]
pub struct Hit {
    pub id: NodeId,
    pub embed: bool,
    pub world: Affine,
}

impl Panels {
    /// Complete native readback callbacks without blocking the display link.
    pub fn poll(&self) {
        let _ = self.d.poll(PollType::Poll);
    }
    /// A panel needs a later frame: it shows scaled geometry, or part of a page.
    pub fn unfinished(&self) -> bool {
        self.panels.values().any(|p| p.rough.is_some() || p.coarse.is_some() || p.patchy.is_some() || p.loading) || self.worlds.values().any(|w| w.arrived)
    }
    pub fn finish_due(&self) -> bool {
        self.panels.values().any(|p| p.sharpen_due() || p.refine_due() || p.loading) || self.worlds.values().any(|w| w.arrived)
    }
    pub fn hit_changed(&self, view: &View, point: kurbo::Point) -> bool {
        let page = view.page;
        self.pages.get(&page).is_some_and(|p| {
            p.dirty
                && {
                    let reach = 5. * view.reach() / view.transform.as_coeffs()[0].abs().max(1e-9);
                    p.damage.touches(Rect::from_center_size(point, (2. * reach, 2. * reach)))
                }
        })
    }

    /// Bring the 3D pages up to the document, and settle on what each frames,
    /// before anything asks where things are. `hold` keeps the framing still.
    pub fn compose(
        &mut self,
        doc: &Store,
        regions: HashMap<NodeId, Rect>,
        delta: &iron_document::Changes,
        refresh: bool,
        hold: bool,
        work: &mut Work,
    ) {
        self.planes.regions = regions;
        let reset = refresh || scene_structure(doc, delta);
        let started = now_ms();
        // World membership comes from hierarchy, poses and mesh leaves.
        // Selection and animation links can drive those leaves but are not
        // themselves 3D geometry. Removed subtrees report their former parents.
        let scoped = reset
            && !refresh
            && !delta.geometry.everything()
            && delta.loaded.is_empty()
            && delta.unloaded.is_empty()
            && (!delta.structural() || !delta.structure.is_empty());
        let changed_pages = (scoped && !self.worlds.is_empty()).then(|| {
            delta
                .structure
                .iter()
                .chain(&delta.geometry.shaped)
                .flatten()
                .copied()
                .chain(
                    delta
                        .removed
                        .iter()
                        .chain(&delta.moved)
                        .filter_map(|(_, parent)| *parent),
                )
                .chain(
                    delta
                        .created
                        .iter()
                        .chain(delta.moved.iter().map(|(id, _)| id))
                        .copied(),
                )
                .filter_map(|id| composition::composition_of(doc.tree(), id))
                .collect::<HashSet<_>>()
        });
        for (&id, world) in &mut self.worlds {
            let rebuild = reset
                && changed_pages
                    .as_ref()
                    .is_none_or(|pages| pages.contains(&id));
            world.update(doc, id, delta, rebuild, &self.planes.regions, work);
        }
        self.clock = started;
        self.worlds.values_mut().for_each(|w| w.reframe(started, hold));
        work.spatial_ms += now_ms() - started;
    }

    /// A 3D page as a view shows it: its own, or the one in a frame at `m`.
    pub fn stage(&mut self, doc: &Store, view: &View, frame: Option<(NodeId, Affine)>) -> Option<stage::Stage> {
        let whole = [view.rect[2], view.rect[3]];
        let (page, cam, size, to_camera) = match frame {
            None => (view.page, None, whole, Affine::IDENTITY),
            Some((id, m)) => {
                let (page, cam, w, h) = composition::embed_3d_extent(doc, id)?;
                let size = frame_pixels(m, w, h);
                let fit = Affine::scale_non_uniform(size[0] as f64 / w, size[1] as f64 / h);
                (page, cam, size, fit * m.inverse())
            }
        };
        let framed = self.worlds.get_mut(&page)?.framed(self.clock);
        let frame = frame.map(|f| f.0);
        let Lens { eye, projection } = lens(doc, framed, cam, frame, view, size);
        let eye = glam::DAffine3::from_mat4(eye.as_dmat4());
        let clip = projection.as_dmat4() * glam::DMat4::from(eye.inverse());
        stage::Stage::new(view.id.clone(), page, frame, eye, clip, size, to_camera)
    }

    /// What a ray meets first on a 3D page, and where.
    pub fn cast(&self, doc: &Store, page: NodeId, ray: &stage::Ray) -> Option<(NodeId, glam::DVec3)> {
        self.worlds.get(&page)?.cast(doc, ray)
    }

    /// The middle and half the size of a solid, in its own space.
    pub fn own_box(&self, page: NodeId, id: NodeId) -> Option<(Vec3, Vec3)> {
        let shape = &self.worlds.get(&page)?.models.get(&id)?.shape;
        Some((shape.center(), shape.half()))
    }

    /// The solids a view of a 3D page holds.
    pub fn solids(&self, page: NodeId) -> Option<&HashMap<NodeId, Model>> {
        self.worlds.get(&page).map(|w| &w.models)
    }

    /// The topmost item a press at `point` reaches. A fixed one shadows
    /// nothing: whatever can be dragged under it takes the press.
    pub fn hit(&self, doc: &Store, view: &View, point: kurbo::Point) -> Option<Hit> {
        let page = view.page;
        let reach = 5. * view.reach();
        let page = self.pages.get(&page)?;
        let at = point;
        let mut under = page.items
            .iter()
            .enumerate()
            .rev()
            .filter(|&(i, (item, list))| {
                let moved = page.moved(i);
                let point = moved.inverse() * at;
                use kurbo::Shape as _;
                let screen = view.transform * moved * item.world;
                // Reject by place alone before asking the document anything.
                // A slider's thumb reaches 3 px past what it draws.
                let near = screen.transform_rect_bbox(item.bounds.inflate(3., 3.));
                if !near.inflate(reach, reach).contains(view.transform * at) {
                    return false;
                }
                let path = doc
                    .tree()
                    .ty_of(item.id)
                    .is_some_and(|t| t.name() == "path");
                item.hit(doc, point, if path { Some((screen, reach)) } else { None })
                    && list.cmds().iter().all(|cmd| match cmd {
                        DrawCmd::PushClip { transform, shape } => shape
                            .to_path()
                            .contains((*transform).inverse() * (item.world.inverse() * point)),
                        _ => true,
                    })
                    && interaction::pickable(doc, item.id)
                    && (!path || path_hit(list.cmds(), item.world.inverse() * point, screen, reach))
            });
        let top = under.next()?;
        let below = if drags::fixed(doc, top.1.0.id) {
            under.find(|(_, (item, _))| !item.embed && !drags::fixed(doc, item.id))
        } else {
            None
        };
        let (i, (item, _)) = below.unwrap_or(top);
        Some(Hit {
            id: item.id,
            embed: item.embed,
            world: page.world(i),
        })
    }

    pub async fn new(
        host: Host,
        instance: Instance,
        surface: Surface<'static>,
        [width, height]: [u32; 2],
    ) -> Result<Self, String> {
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let (d, q) = adapter
            .request_device(&DeviceDescriptor::default())
            .await
            .map_err(|e| e.to_string())?;
        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or_else(|| "No compatible surface format".to_owned())?;
        let caps = surface.get_capabilities(&adapter);
        // The compositor shader already writes display-encoded colour.
        config.format = caps.formats.iter().copied().find(|f| !f.is_srgb())
            .ok_or("No unorm surface format")?;
        if caps.alpha_modes.contains(&CompositeAlphaMode::PreMultiplied) {
            config.alpha_mode = CompositeAlphaMode::PreMultiplied;
        }
        surface.configure(&d, &config);
        let format = config.format;
        Ok(Self::with_output(host, d, q, Output::Surface(surface, config), format))
    }

    fn with_output(host: Host, d: Device, q: Queue, output: Output, format: TextureFormat) -> Self {
        Self {
            present: pipeline(&d, PRESENT.into(), "fs", format, None),
            chrome: pipeline(
                &d,
                PRESENT.into(),
                "fs",
                format,
                Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            ),
            renderer: mesh::Renderer::new(&d),
            geometry: Default::default(),
            panels: HashMap::new(),
            worlds: HashMap::new(),
            pages: HashMap::new(),
            planes: Default::default(),
            clock: 0.,
            spare: None,
            stack: [None, Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING)]
                .map(|blend| pipeline(&d, PRESENT.into(), "fs", TextureFormat::Rgba8Unorm, blend)),
            host,
            output,
            d,
            q,
        }
    }

    /// The box around everything a page draws.
    pub fn extent(&self, page: NodeId) -> Option<Rect> {
        let p = self.pages.get(&page)?;
        (0..p.items.len()).map(|i| p.world(i).transform_rect_bbox(p.items[i].0.bounds)).filter(|r| r.is_finite()).reduce(|a, b| a.union(b))
    }

    /// Where a page draws `id`, or the embeds that show its composition.
    pub fn bounds(&self, doc: &Store, page: NodeId, id: NodeId, home: NodeId) -> Option<Rect> {
        let p = self.pages.get(&page)?;
        let mut found = None;
        let mut add = |i: usize| {
            let (item, _) = &p.items[i];
            let r = p.world(i).transform_rect_bbox(item.bounds);
            found = Some(found.map_or(r, |b: Rect| b.union(r)));
        };
        p.occurrences
            .get(&id)
            .into_iter()
            .flatten()
            .for_each(|&i| add(i));
        p.groups
            .get(&id)
            .into_iter()
            .flatten()
            .cloned()
            .flatten()
            .for_each(&mut add);
        if found.is_none() && home != page {
            for (i, (item, _)) in p.items.iter().enumerate() {
                if item.embed && composition::embedded(doc.tree(), item.id) == Some(home) {
                    let r = p.world(i).transform_rect_bbox(item.bounds);
                    found = Some(found.map_or(r, |b: Rect| b.union(r)));
                }
            }
        }
        found
    }

    /// Paint one page into a private target and copy it out. Rows are padded
    /// to 256 bytes. Returns the page colour that shows behind its content.
    pub fn picture(
        &mut self,
        photos: &mut photos::Bin,
        doc: &Store,
        view: &super::View,
        camera: Option<NodeId>,
    ) -> (Buffer, [u8; 3]) {
        let size = [view.rect[2], view.rect[3]];
        let kept: HashSet<_> = self.worlds.keys().copied().collect();
        let mut enc = self.d.create_command_encoder(&Default::default());
        let mut work = Work::default();
        let boxes = &boxes::Boxes::default();
        // What stands in the page is drawn for the picture alone, without the
        // handles a panel may have on it.
        let mut standing = vec![];
        crate::editor::space::standing(doc.tree(), view.page, &mut standing);
        let mut planes = Planes::default();
        for &(embed, _) in &standing {
            let known = self.planes.regions.get(&embed).copied();
            let region = known.unwrap_or_else(|| crate::editor::space::region(doc, boxes, embed));
            planes.regions.insert(embed, region);
        }
        let mut gpu = Painter {
            host: &self.host,
            boxes,
            photos,
            d: &self.d,
            q: &self.q,
            enc: &mut enc,
            renderer: &mut self.renderer,
            geometry: &mut self.geometry,
            doc,
            worlds: &mut self.worlds,
            planes: &mut planes,
            clock: self.clock,
            spare: &mut self.spare,
            fine: FINE,
            work: &mut work,
        };
        for (embed, source) in standing {
            let mut view = super::View::standing(String::new(), embed, source, 1.);
            view.fit(gpu.planes.regions[&embed], 2.);
            let size = [view.rect[2], view.rect[3]];
            let page = Page::project(doc, source, None, &mut gpu);
            let picture = gpu.paint(&mut Panel::default(), &view, size, true, None, Some(&page), How::PICTURE);
            gpu.planes.pictures.insert(embed, Rc::new(picture));
        }
        let mut panel = Panel::default();
        let image = if composition::dims(doc.tree(), view.page) == Some(Dims::Three) {
            gpu.spatial(&mut panel.cameras, 0, size, view.page, camera, None, view)
        } else {
            let page = Page::project(doc, view.page, None, &mut gpu);
            gpu.paint(&mut panel, view, size, true, None, Some(&page), How::PICTURE)
        };
        let stride = (size[0] * 4).next_multiple_of(256);
        let buffer = self.d.create_buffer(&BufferDescriptor {
            label: Some("Picture readback"),
            size: u64::from(stride) * u64::from(size[1]),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            image.texture().as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            image.texture().size(),
        );
        self.q.submit([enc.finish()]);
        drop(panel);
        self.geometry.collect();
        self.worlds.retain(|id, _| kept.contains(id));
        let [r, g, b, _] = background(doc, view.page);
        (
            buffer,
            [r, g, b].map(|c| (c.clamp(0., 1.) * 255. + 0.5) as u8),
        )
    }

    pub fn arrived(&mut self, hash: &str) -> bool {
        let n = self.pages.len();
        self.pages.retain(|_, p| !p.missing.contains(hash));
        let mut found = n != self.pages.len();
        for world in self.worlds.values_mut() {
            if world.missing.remove(hash) {
                world.arrived = true;
                found = true;
            }
        }
        found
    }
    pub fn render(
        &mut self,
        [w, h]: [u32; 2],
        photos: &mut photos::Bin,
        doc: &Store,
        views: &[super::View],
        selected: &[NodeId],
        overlay: Option<&(&str, tools::Overlay)>,
        marks: &[(String, Vec<wiring::Mark>)],
        hovered: Option<(&str, NodeId)>,
        lit: &[NodeId],
        guides: Option<(&str, kurbo::BezPath)>,
        delta: &iron_document::Changes,
        boxes: &boxes::Boxes,
        refresh: bool,
        work: &mut Work,
        counts: &mut BTreeMap<String, u64>,
    ) -> bool {
        if w == 0 || h == 0 || views.is_empty() {
            self.panels.clear();
            self.worlds.clear();
            self.pages.clear();
            self.geometry.collect();
            self.renderer.trim_scratch(&[]);
            work.live_panels = 0;
            work.live_worlds = 0;
        }
        if w == 0 || h == 0 {
            return false;
        }
        let resized = match &mut self.output {
            Output::Surface(surface, config) if (w, h) != (config.width, config.height) => {
                config.width = w;
                config.height = h;
                surface.configure(&self.d, config);
                true
            }
            _ => false,
        };
        let mut enc = self.d.create_command_encoder(&Default::default());
        let mut outputs = Vec::new();
        let mut previous = std::mem::take(&mut self.panels);
        let mut pages = std::mem::take(&mut self.pages);
        let mut changed = views.is_empty() || refresh || previous.len() != views.len() || resized;
        let mut gpu = Painter {
            host: &self.host,
            boxes,
            photos,
            d: &self.d,
            q: &self.q,
            enc: &mut enc,
            renderer: &mut self.renderer,
            geometry: &mut self.geometry,
            doc,
            worlds: &mut self.worlds,
            planes: &mut self.planes,
            clock: self.clock,
            spare: &mut self.spare,
            fine: 1,
            work,
        };
        let mut collect = false;
        let mut trim = false;
        let mut refining = false;
        // What stands in a 3D page is drawn before the page, the innermost first.
        let (standing, flat): (Vec<_>, Vec<_>) = views.iter().partition(|v| v.plane.is_some());
        for view in standing.into_iter().chain(flat) {
            let [x, y, width, height] = view.rect;
            let size = if view.plane.is_some() {
                [width, height]
            } else {
                [
                    width.min(w.saturating_sub(x)),
                    height.min(h.saturating_sub(y)),
                ]
            };
            if size.contains(&0) {
                continue;
            }
            let mut panel = previous.remove(&view.id).unwrap_or_default();
            if panel.stamp.is_some_and(|s| s.0 != view.page) {
                panel.drawn = 0;
            }
            let start = now_ms();
            let page = if composition::dims(doc.tree(), view.page) == Some(Dims::Three) {
                None
            } else {
                Some(&*self.pages.entry(view.page).or_insert_with(|| {
                    let mut old = pages.remove(&view.page);
                    if let Some(p) = old.as_mut().filter(|_| !refresh && !Page::unscoped(delta)) {
                        p.splices.clear();
                        p.renumbered = false;
                        match p.update(doc, view.page, delta, &mut gpu) {
                            Ok(()) => return old.unwrap(),
                            Err((id, reason)) => gpu.work.note(|| {
                                format!(
                                    "Project {} · {reason} at {id} ({})",
                                    view.page,
                                    doc.tree().live(id).map_or("removed", |n| n.ty.name())
                                )
                            }),
                        }
                    } else {
                        let why = match (&old, refresh) {
                            (None, _) => "first observation",
                            (_, true) => "refresh",
                            _ => "document structure",
                        };
                        gpu.work.note(|| format!("Project {} · {why}", view.page));
                    }
                    gpu.work.projections += 1;
                    Page::project(doc, view.page, old.as_mut(), &mut gpu)
                }))
            };
            gpu.work.project_ms += now_ms() - start;
            let marked = |id: &&NodeId| page.is_some_and(|p| p.seen.nodes.contains(id));
            let mark: Vec<NodeId> = selected.iter().filter(marked).copied().collect();
            let stamp = (view.page, size, view.transform, view.orbit, view.dpr);
            let preview = overlay.filter(|(id, _)| *id == view.id).map(|(_, o)| o);
            let mut hover: Vec<NodeId> = hovered
                .filter(|(id, node)| {
                    *id == view.id
                        && !mark.contains(node)
                        && preview.is_none()
                        && !view.policy.is(iron_document::contexts::Field::HOVER, "off")
                })
                .map(|(_, n)| n)
                .into_iter()
                .collect();
            if let Some(page) = page {
                hover.extend(lit.iter().filter(|id| page.seen.nodes.contains(id)));
            }
            let paths = guides
                .as_ref()
                .filter(|(id, _)| *id == view.id)
                .map(|(_, p)| p.clone())
                .unwrap_or_default();
            let marks = marks.iter().find(|(id, _)| *id == view.id).map_or(&[][..], |(_, m)| m);
            let dirty = page.map_or(refresh, |p| p.dirty);
            let chrome_dirty = dirty
                || panel.stamp != Some(stamp)
                || panel.mark != mark
                || panel.overlay.as_ref() != preview
                || panel.marks != marks
                || panel.hover != hover
                || panel.guides != paths
                || panel.policy != view.policy;
            let selecting = !mark.is_empty();
            panel.mark = mark;
            panel.hover = hover;
            panel.guides = paths;
            if panel.policy != view.policy {
                panel.policy = view.policy.clone();
            }
            panel.overlay = preview.cloned();
            panel.marks = marks.to_vec();
            if let Some(page) = page.filter(|_| dirty) {
                panel.scene.carry(page.motions.iter().map(|m| m.m));
            }
            let strain = panel.scene.strain();
            let same = panel.stamp == Some(stamp);
            let placed = page.is_some()
                && panel.stamp.is_some_and(|(id, extent, m, orbit, dpr)| {
                    (id, extent, orbit, dpr) == (view.page, size, view.orbit, view.dpr)
                        && m != view.transform
                })
                && match panel.scene.place(
                    gpu.q,
                    view.transform,
                    page.is_some_and(|p| p.items.len() > ROUGH_ITEMS),
                ) {
                    Some(mesh::Placed::Exact) => {
                        gpu.work.pan_replays += u64::from(!dirty);
                        panel.rough = panel.rough.filter(|_| strain > 1.01);
                        true
                    }
                    Some(mesh::Placed::Rough) => {
                        gpu.work.zoom_replays += u64::from(!dirty);
                        panel.rough = Some(now_ms());
                        true
                    }
                    None => false,
                };
            // A growing group shows curves flattened for a smaller one until
            // it settles.
            if dirty && strain > 1.01 {
                panel.rough = Some(now_ms());
            }
            let translated = placed && !dirty;
            // Edits that kept every item in place redraw their segments alone,
            // and groups that only moved redraw none.
            let patch = page
                .filter(|_| {
                    dirty
                        && (same || placed)
                        && strain <= 2.
                        && !panel.sharpen_due()
                        && panel.embeds.is_empty()
                })
                .and_then(|p| {
                    let items = p.patched.as_deref()?;
                    if panel.loading && !p.splices.is_empty() {
                        return None;
                    }
                    let mut parts = BTreeSet::new();
                    for s in &p.splices {
                        parts.extend(panel.scene.splice(&s.old, s.len, &s.open)?);
                    }
                    if !items.is_empty() {
                        parts.extend(panel.scene.segments_of(items)?);
                    }
                    panel.scene.anchor()?;
                    Some(parts.into_iter().map(|i| (i, panel.scene.segment(i))).collect::<Vec<_>>())
                });
            let rebuild = (dirty && patch.is_none())
                || (!dirty && !translated && (panel.stamp != Some(stamp) || panel.sharpen_due()));
            let patched = patch.as_ref().map(Vec::len);
            let more = panel.loading && !dirty && !rebuild;
            // The picture it has is good for all that did not change.
            let by = panel.stamp.filter(|_| same || placed).and_then(|s| pixels_moved(s.2, view.transform, size));
            let kept = by.is_some()
                && page.is_some()
                && (dirty || !rebuild)
                && (same || !rebuild)
                && !panel.loading
                && strain <= 1.01
                && panel.rough.is_none()
                && panel.output.as_ref().is_some_and(|v| extent(v) == size)
                && panel.binding.is_some();
            if rebuild {
                panel.rough = None;
            }
            let mut redraw = dirty || rebuild || translated || more;
            if page.is_none() {
                redraw |= gpu.worlds.get(&view.page).is_none_or(|w| w.dirty);
                if let Some(w) = gpu.worlds.get_mut(&view.page) {
                    w.used = true;
                }
            } else if !rebuild {
                for (id, _, _, _) in &panel.embeds {
                    if let Some(w) = gpu.worlds.get_mut(id) {
                        w.used = true;
                        redraw |= w.dirty;
                    } else {
                        redraw = true;
                    }
                }
            }
            // What stands still is drawn finely though something else moves.
            let refine = (kept && same || !redraw) && panel.refine_due();
            let rect = [x, y, size[0], size[1]];
            changed |= panel.rect != rect;
            panel.rect = rect;
            refining |= refine;
            if refine {
                gpu.work.note(|| format!("Refine {}", view.id));
            }
            if redraw {
                changed = true;
                *counts.entry(view.id.clone()).or_default() += 1;
                collect |= rebuild || more || patched.is_some_and(|n| n > 0);
                panel.stamp = Some(stamp);
                gpu.work.note(|| {
                    format!(
                        "Redraw {} · {}",
                        view.id,
                        if page.is_none() {
                            "3D"
                        } else if translated {
                            "view replay"
                        } else if patched == Some(0) {
                            "group motion"
                        } else if patched.is_some() {
                            "page patch"
                        } else if dirty {
                            "page change"
                        } else if more {
                            "loading"
                        } else if rebuild {
                            "view placement"
                        } else {
                            "embedded camera"
                        }
                    )
                });
            }
            if redraw || refine {
                let how = How { kept: by.filter(|_| kept), redraw, refine, all: false };
                let image = gpu.paint(&mut panel, view, size, rebuild, patch, page, how);
                changed |= refine && panel.coarse.is_none();
                if panel.binding.as_ref().is_none_or(|(old, _)| old != &image) {
                    let group = self.d.create_bind_group(&BindGroupDescriptor {
                        label: None,
                        layout: &self.present.get_bind_group_layout(0),
                        entries: &[BindGroupEntry {
                            binding: 0,
                            resource: BindingResource::TextureView(&image),
                        }],
                    });
                    panel.binding = Some((image, group));
                }
            }
            let paper = view.plane.as_ref();
            if paper.is_none() {
                outputs.push((
                    rect,
                    panel.binding.as_ref().unwrap().1.clone(),
                    &self.present,
                ));
            }
            let mut stacked = redraw || refine && panel.coarse.is_none();
            if chrome_dirty {
                let old = panel.chrome.take();
                let had = old.is_some();
                if (page.is_some() || !panel.marks.is_empty())
                    && (selecting
                        || !panel.hover.is_empty()
                        || preview.is_some()
                        || !panel.marks.is_empty()
                        || !panel.guides.elements().is_empty())
                {
                    let start = now_ms();
                    panel.chrome = gpu.chrome(&panel, view, size, page, old, &self.chrome);
                    gpu.work.compose_ms += now_ms() - start;
                }
                if had || panel.chrome.is_some() {
                    stacked = true;
                    trim = true;
                    changed = true;
                    gpu.work.overlay_updates += 1;
                    gpu.work.note(|| {
                        format!(
                            "Interaction overlay {} · {}",
                            view.id,
                            if panel.chrome.is_some() {
                                "paint"
                            } else {
                                "clear"
                            }
                        )
                    });
                }
            }
            if let Some(embed) = paper {
                if stacked || !gpu.planes.pictures.contains_key(embed) {
                    let picture = stack(&self.d, gpu.enc, &self.stack, &panel, size);
                    gpu.planes.pictures.insert(*embed, Rc::new(picture));
                    for w in gpu.worlds.values_mut().filter(|w| w.slots.contains_key(embed)) {
                        w.dirty = true;
                    }
                }
            } else if let Some(c) = &panel.chrome {
                let [cw, ch] = extent(&c.image);
                outputs.push((
                    [x + c.bounds.x0 as u32, y + c.bounds.y0 as u32, cw, ch],
                    c.binding.clone(),
                    &self.chrome,
                ));
            }
            self.panels.insert(view.id.clone(), panel);
        }
        collect |= !previous.is_empty() || !pages.is_empty();
        changed |= !previous.is_empty();
        drop(previous);
        self.worlds.retain(|_, world| world.used);
        let live = |id: &NodeId| self.planes.regions.contains_key(id);
        self.planes.pictures.retain(|id, _| live(id));
        drop(pages);
        if collect {
            self.geometry.collect();
        }
        if collect || resized || trim {
            let active: Vec<_> = self
                .panels
                .values()
                .flat_map(|p| {
                    p.output
                        .iter()
                        .map(extent)
                        .chain(p.chrome.iter().map(|c| extent(&c.image)))
                })
                .collect();
            self.renderer.trim_scratch(&active);
        }
        work.live_panels = self.panels.len() as u64;
        work.live_worlds = self.worlds.len() as u64;
        let stats = self.geometry.point_stats;
        work.point_bytes = stats.uploaded_bytes;
        work.point_writes = stats.writes;
        work.point_allocations = stats.allocations;
        work.point_revisions = stats.revisions;
        work.point_draws = stats.draws;
        work.point_instances = stats.instances;
        let started = now_ms();
        if !changed {
            // Part of a finer picture has nothing to show yet.
            if refining {
                self.q.submit([enc.finish()]);
            }
            return true;
        }
        let (dst, frame) = match &self.output {
            Output::Surface(surface, config) => match surface.get_current_texture() {
                CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) =>
                    (f.texture.create_view(&Default::default()), Some(f)),
                _ => {
                    surface.configure(&self.d, config);
                    return false;
                }
            },
            #[cfg(test)]
            Output::Offscreen(image) => (image.create_view(&Default::default()), None),
        };

        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &dst,
                    resolve_target: None,
                    depth_slice: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            let (target_w, target_h) = (w, h);
            for ([x, y, w, h], group, pipeline) in &outputs {
                // A window resize can reach the surface before the DOM sends
                // its new panel bounds. Clip the old viewport to the drawable.
                if *x >= target_w || *y >= target_h { continue; }
                pass.set_pipeline(pipeline);
                pass.set_viewport(*x as f32, *y as f32, *w as f32, *h as f32, 0., 1.);
                pass.set_scissor_rect(*x, *y, (*w).min(target_w - *x), (*h).min(target_h - *y));
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        self.q.submit([enc.finish()]);
        if let Some(frame) = frame { self.q.present(frame); }
        work.submit_ms += now_ms() - started;
        work.presents += 1;
        true
    }
}

/// A plane's page with its handles over it, as one picture. Without handles it
/// is the page's own, drawn again in place, so it is wrapped anew each time to
/// tell the 3D views that it changed.
fn stack(d: &Device, enc: &mut CommandEncoder, pipes: &[RenderPipeline; 2], panel: &Panel, size: [u32; 2]) -> TextureView {
    let page = &panel.binding.as_ref().expect("a drawn plane").0;
    let Some(c) = &panel.chrome else {
        return page.clone();
    };
    let whole = texture(d, size, TextureFormat::Rgba8Unorm).create_view(&Default::default());
    let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment {
            view: &whole,
            resolve_target: None,
            depth_slice: None,
            ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
        })],
        ..Default::default()
    });
    let [cw, ch] = extent(&c.image);
    let over = [c.bounds.x0 as u32, c.bounds.y0 as u32, cw, ch];
    for ([x, y, w, h], view, pipe) in [([0, 0, size[0], size[1]], page, &pipes[0]), (over, &c.image, &pipes[1])] {
        // Each pipeline's layout is its own.
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: Some("Plane"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[BindGroupEntry { binding: 0, resource: BindingResource::TextureView(view) }],
        });
        pass.set_pipeline(pipe);
        pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0., 1.);
        pass.set_scissor_rect(x, y, w.min(size[0] - x), h.min(size[1] - y));
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
    drop(pass);
    whole
}

/// Record one retained drawing into a scene at `m`, filling its image slot.
fn replay(
    (device, queue): (&Device, &Queue),
    geometry: &mut mesh::Geometry,
    scene: &mut mesh::Scene,
    list: &Arc<Recorded>,
    owner: Option<NodeId>,
    m: Affine,
    embed: Option<(mesh::TextureId, Rect, Affine, bool)>,
) {
    let mut i = 0;
    while i < list.cmds().len() {
        use mesh::Effect;
        match &list.cmds()[i] {
            DrawCmd::Texture { .. } => {
                if let Some((key, r, src, nearest)) = embed {
                    scene.image(key, m, r, src, nearest, false);
                }
            }
            DrawCmd::PopLayer => scene.pop(),
            DrawCmd::PushBlend { mode } => scene.begin(Effect::Blend(*mode)),
            DrawCmd::PushOpacity { opacity, .. } => scene.begin(Effect::Opacity(*opacity)),
            DrawCmd::PushBlur {
                transform, std_dev, ..
            } => scene.begin(Effect::Blur(
                (std_dev * mesh::stretch(m * *transform)) as f32,
            )),
            DrawCmd::PushShadow {
                transform,
                offset,
                color,
                std_dev,
                ..
            } => {
                let t = m * *transform;
                let v = t * offset.to_point() - t * kurbo::Point::ORIGIN;
                scene.begin(Effect::Shadow(
                    (std_dev * mesh::stretch(t)) as f32,
                    [v.x as f32, v.y as f32],
                    *color,
                ));
            }
            _ => {
                i = geometry.run_item(device, queue, scene, list, i, m, owner);
                continue;
            }
        }
        i += 1;
    }
}

/// Grow an overlay's rectangle to one of a few sizes, so a view that moves
/// does not allocate targets every frame. One that covers much of the panel
/// takes the panel's own size and shares the page's multisampled target.
fn steady(r: Rect, size: [u32; 2]) -> Rect {
    let [w, h] = size.map(f64::from);
    if r.area() * 4. >= w * h {
        return Rect::new(0., 0., w, h);
    }
    let axis = |at: f64, len: f64, max: f64| {
        let step = (len.log2().ceil() - 3.).exp2().max(8.);
        let len = ((len / step).ceil() * step).min(max);
        (at.min(max - len), len)
    };
    let (x, w) = axis(r.x0, r.width(), w);
    let (y, h) = axis(r.y0, r.height(), h);
    Rect::new(x, y, x + w, y + h)
}

/// How to paint a panel.
struct How {
    /// The picture there is stays, but for what changed, moved by so many pixels.
    kept: Option<[i32; 2]>,
    redraw: bool,
    /// Draw a part of the finer picture as well.
    refine: bool,
    /// A picture for an agent: finely and at once, with no backdrop.
    all: bool,
}

impl How {
    const PICTURE: Self = Self { kept: None, redraw: true, refine: false, all: true };
}

struct Painter<'a> {
    host: &'a Host,
    boxes: &'a boxes::Boxes,
    photos: &'a mut photos::Bin,
    d: &'a Device,
    q: &'a Queue,
    enc: &'a mut CommandEncoder,
    renderer: &'a mut mesh::Renderer,
    geometry: &'a mut mesh::Geometry,
    doc: &'a Store,
    worlds: &'a mut HashMap<NodeId, World>,
    planes: &'a mut Planes,
    clock: f64,
    spare: &'a mut Option<TextureView>,
    /// Times larger each way to draw, then average.
    fine: u32,
    work: &'a mut Work,
}

/// How far a view moved, if by whole pixels, with some of it still in view.
fn pixels_moved(from: Affine, to: Affine, size: [u32; 2]) -> Option<[i32; 2]> {
    let (a, b) = (from.as_coeffs(), to.as_coeffs());
    let by = [b[4] - a[4], b[5] - a[5]];
    let whole = by.iter().zip(size).all(|(v, long)| (v - v.round()).abs() < 1e-3 && v.abs() < long as f64);
    (a[..4] == b[..4] && whole).then(|| by.map(|v| v.round() as i32))
}

/// Copy a picture to another of its size, `by` pixels over.
fn shift(enc: &mut CommandEncoder, from: &TextureView, to: &TextureView, by: [i32; 2]) {
    let [w, h] = extent(from);
    let mut source = from.texture().as_image_copy();
    let mut target = to.texture().as_image_copy();
    let corner = |by: [i32; 2]| Origin3d { x: by[0].max(0) as u32, y: by[1].max(0) as u32, z: 0 };
    (source.origin, target.origin) = (corner(by.map(|v| -v)), corner(by));
    let copied = Extent3d { width: w - by[0].unsigned_abs(), height: h - by[1].unsigned_abs(), depth_or_array_layers: 1 };
    enc.copy_texture_to_texture(source, target, copied);
}

fn extent(v: &TextureView) -> [u32; 2] {
    [v.texture().width(), v.texture().height()]
}

/// The camera of a 3D page: a node in it, or one that frames what is there,
/// turned by the frame it is seen in or by the view.
fn lens(
    doc: &Store,
    (lo, hi): (Vec3, Vec3),
    cam: Option<NodeId>,
    embed: Option<NodeId>,
    view: &super::View,
    size: [u32; 2],
) -> Lens {
    let aspect = size[0] as f32 / size[1] as f32;
    let param = |key, default| embed.map_or(default, |id| number(doc, id, key, default));
    let (eye, fov, near) = if let Some(id) = cam {
        // A frame's orbit turns it from where the camera stands, about what
        // it looks at.
        let eye = pose(doc, id);
        let (from, back) = (eye.w_axis.truncate(), eye.z_axis.truncate().normalize_or(Vec3::Z));
        let far = (from - (lo + hi) * 0.5).dot(back).max(0.01);
        let about = from - back * far;
        let up = back.y.clamp(-1., 1.).asin();
        let tilt = (up + param("orbit.pitch", PITCH) - PITCH).clamp(up.min(-1.5), up.max(1.5)) - up;
        let turn = Mat4::from_rotation_y(param("orbit.yaw", 0.)) * Mat4::from_axis_angle(eye.x_axis.truncate().normalize_or(Vec3::X), -tilt);
        let closer = far * (1. / param("orbit.zoom", 1.).clamp(0.05, 50.) - 1.);
        (
            Mat4::from_translation(about) * turn * Mat4::from_translation(back * closer - about) * eye,
            number(doc, id, "camera.fov", 0.8).clamp(0.01, 3.13),
            number(doc, id, "camera.near", 0.1).max(0.0001),
        )
    } else {
        let turned = if embed.is_none() { view.orbit } else { [0.; 2] };
        let yaw = param("orbit.yaw", 0.) + turned[0];
        let pitch = (param("orbit.pitch", PITCH) + turned[1]).clamp(-1.5, 1.5);
        let zoom = param("orbit.zoom", 1.).clamp(0.05, 50.);
        let fov = if embed.is_some() {
            0.8
        } else {
            std::f32::consts::FRAC_PI_3
        };
        let center = (lo + hi) * 0.5;
        let half = ((hi - lo) * 0.5).max(Vec3::splat(0.1));
        let basis = Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(-pitch);
        let radius = |axis: glam::Vec4| axis.truncate().abs().dot(half);
        let distance = radius(basis.y_axis).max(radius(basis.x_axis) / aspect) * 1.12
            / ((fov * 0.5).tan() * zoom)
            + radius(basis.z_axis);
        (
            Mat4::from_translation(center + basis.z_axis.truncate() * distance) * basis,
            fov,
            0.01,
        )
    };
    let mut projection = Mat4::perspective_infinite_reverse_rh(fov, aspect, near);
    // Embedded cameras already inherit the 2D panel transform during composition.
    if embed.is_none() {
        let [s, _, _, _, x, y] = view.transform.as_coeffs();
        let z = (s / view.dpr) as f32;
        let shift = Vec3::new(
            z - 1. + 2. * x as f32 / size[0] as f32,
            1. - z - 2. * y as f32 / size[1] as f32,
            0.,
        );
        projection =
            Mat4::from_translation(shift) * Mat4::from_scale(Vec3::new(z, z, 1.)) * projection;
    }
    Lens { eye, projection }
}
/// How far the framing camera looks down.
pub const PITCH: f32 = 0.5743;

/// The pixels a frame's camera draws, for its size placed by `m`.
fn frame_pixels(m: Affine, w: f64, h: f64) -> [u32; 2] {
    let [a, b, c, d, _, _] = m.as_coeffs();
    let dims = [a.hypot(b) * w, c.hypot(d) * h];
    let scale = 4096. / dims[0].max(dims[1]).max(4096.);
    dims.map(|s| (s * scale).round().max(1.) as u32)
}

impl Painter<'_> {
    /// An image's pixels on the GPU, shared by all that show it, and whether
    /// any of it is see-through. Asks for one that has not arrived, once.
    fn photo(&mut self, hash: &str, missing: &mut HashSet<String>) -> Option<(Rc<TextureView>, bool)> {
        let Some(photo) = self.photos.get_mut(hash) else {
            if missing.insert(hash.to_owned()) {
                self.host.emit(json!({"ty":"imageNeeded","hash":hash}));
            }
            return None;
        };
        let see_through = photo.see_through;
        if let Some(view) = photo.view.upgrade() {
            return Some((view, see_through));
        }
        let size = photo.size;
        let pixels = photo.pixels();
        let view = self.upload(size.x, size.y, pixels, None).view;
        self.photos.get_mut(hash)?.view = Rc::downgrade(&view);
        Some((view, see_through))
    }

    /// Give a 3D page's image planes the pictures that are here.
    fn hang(&mut self, page: NodeId) {
        let Some(world) = self.worlds.get_mut(&page) else { return };
        let mut stood = vec![];
        for (&id, picture) in &self.planes.pictures {
            if let Some(&i) = world.slots.get(&id)
                && let Some(p) = &mut world.frame.draws[i].picture
                && p.view.as_ref().is_none_or(|old| !Rc::ptr_eq(old, picture))
            {
                p.view = Some(picture.clone());
                p.see_through = true;
                stood.push(i);
            }
        }
        world.revision.advance(stood);
        if world.waiting.is_empty() {
            world.held.clear();
            return;
        }
        let waiting = std::mem::take(&mut world.waiting);
        let mut missing = std::mem::take(&mut world.missing);
        let found: Vec<_> = waiting.iter().map(|(_, hash)| self.photo(hash, &mut missing)).collect();
        let world = self.worlds.get_mut(&page).unwrap();
        world.missing = missing;
        let mut hung = vec![];
        for ((i, hash), found) in waiting.into_iter().zip(found) {
            if let Some((view, see_through)) = found {
                world.frame.draws[i].picture = Some(forward::Picture { view: Some(view), see_through });
                hung.push(i);
            } else {
                world.waiting.push((i, hash));
            }
        }
        world.revision.advance(hung);
        // The pictures of a page made again are held until here.
        world.held.clear();
    }

    fn upload(&mut self, w: u32, h: u32, mut pixels: Vec<u8>, prior: Option<Raster>) -> Raster {
        for p in pixels.chunks_exact_mut(4) {
            let a = p[3] as u16;
            for c in &mut p[..3] {
                *c = ((*c as u16 * a + 127) / 255) as u8;
            }
        }
        let mut raster = prior
            .filter(|r| extent(&r.view) == [w, h])
            .unwrap_or_else(|| {
                let tex = self.d.create_texture(&TextureDescriptor {
                    label: Some("Iron raster"),
                    size: Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: TextureFormat::Rgba8Unorm,
                    usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                Raster {
                    key: mesh::TextureId(0),
                    view: Rc::new(tex.create_view(&Default::default())),
                    pixels: vec![],
                }
            });
        if raster.pixels != pixels {
            let tex = raster.view.texture();
            self.q.write_texture(
                tex.as_image_copy(),
                &pixels,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * w),
                    rows_per_image: None,
                },
                tex.size(),
            );
            self.work.raster_bytes += pixels.len() as u64;
            raster.pixels = pixels;
        }
        raster
    }

    // Chrome has its own lifetime. Resolve only occurrences of the affected
    // identities and keep its transparent target clipped to the panel.
    fn chrome(
        &mut self,
        panel: &Panel,
        view: &super::View,
        size: [u32; 2],
        page: Option<&Page>,
        old: Option<Chrome>,
        pipeline: &RenderPipeline,
    ) -> Option<Chrome> {
        let doc = self.doc;
        let selected = &panel.mark;
        use iron_document::contexts::{self, Field};
        let lighting = |id, selected| {
            let chain = contexts::chain_of(doc.tree(), id);
            if chain.is_empty() {
                return "none".to_owned();
            }
            doc.resolver().lighting(&chain, chain.len() - 1, selected)
        };
        let mut hover_bounds = None;
        let mut hover_path = kurbo::BezPath::new();
        let shown = |id: NodeId| {
            let direct = page.into_iter().flat_map(move |p| p.occurrences.get(&id).into_iter().flatten().copied());
            let held = page.into_iter().flat_map(move |p| p.groups.get(&id).into_iter().flatten().cloned().flatten());
            direct.chain(held).filter(move |&i| page.is_some_and(|p| !p.items[i].0.hidden))
        };
        let screen = |i: usize| view.transform * page.unwrap().world(i);
        let covers = |i: usize| screen(i).transform_rect_bbox(page.unwrap().items[i].0.bounds);
        for &id in &panel.hover {
            let hover_mode = lighting(id, false);
            for i in shown(id) {
                let (item, list) = &page.unwrap().items[i];
                let (m, r) = (screen(i), covers(i));
                if hover_mode != "none" {
                    hover_bounds = Some(hover_bounds.map_or(r, |b: Rect| b.union(r)));
                    if id == item.id
                        && hover_mode == "shape"
                        && doc
                            .tree()
                            .ty_of(item.id)
                            .is_some_and(|t| matches!(t.name(), "path" | "ellipse" | "rect"))
                    {
                        for cmd in list.cmds() {
                            if let DrawCmd::Stroke {
                                transform, shape, ..
                            }
                            | DrawCmd::Fill {
                                transform, shape, ..
                            } = cmd
                                && !matches!(shape, display_list::Shape::Series(_))
                            {
                                hover_path.extend((m * *transform * shape.to_path()).into_iter());
                            }
                        }
                    }
                }
            }
        }
        let mut frame = tools::Overlay::default();
        // A tool's overlay replaces the selection's. A marquee goes over it.
        let tool = panel.overlay.as_ref().filter(|o| o.marquee.is_none());
        if tool.is_none() && selected.len() > 1 {
            let boxed: Vec<_> = selected
                .iter()
                .copied()
                .filter(|&id| lighting(id, true) != "none" && shown(id).next().is_some())
                .collect();
            if !doc.writes_frozen() {
                transform::overlay(doc, self.boxes, &boxed, view, kurbo::Point::ORIGIN, &mut frame);
            }
            frame.outline = view.transform * select::outline(doc, self.boxes, &boxed, view.page);
        } else if tool.is_none()
            && let Some(id) = selected.first().copied().filter(|&id| shown(id).next().is_some())
        {
            if !doc.writes_frozen() {
                transform::overlay(doc, self.boxes, &[id], view, kurbo::Point::ORIGIN, &mut frame);
            }
            if frame.outline.elements().is_empty() && lighting(id, true) != "none" {
                use kurbo::Shape;
                let r = shown(id).map(covers).reduce(|a, b| a.union(b));
                frame.outline = r.unwrap_or_default().to_path(0.1);
            }
        }
        let overlay = tool.unwrap_or(&frame);
        let k = view.dpr;
        let hex = view.policy.get(Field::ACCENT).trim_start_matches('#');
        let byte = |i| {
            hex.get(i..i + 2)
                .and_then(|v| u8::from_str_radix(v, 16).ok())
                .unwrap_or(255)
        };
        let blue = peniko::Color::from_rgba8(byte(0), byte(2), byte(4), byte(6));
        let thin = kurbo::Stroke::new(k);
        let grip_size = view
            .policy
            .get(Field::GRIP)
            .parse::<f64>()
            .unwrap_or(8.)
            .clamp(1., 100.)
            * k;
        let outline = Recorded::record(|b| {
            use kurbo::Shape;
            if let Some(r) = hover_bounds {
                let path = if hover_path.elements().is_empty() {
                    r.to_path(0.1)
                } else {
                    hover_path
                };
                b.stroke(Affine::IDENTITY, kurbo::Stroke::new(2. * k), blue, path);
            }
            if !overlay.outline.elements().is_empty() {
                b.stroke(
                    Affine::IDENTITY,
                    thin.clone(),
                    blue,
                    overlay.outline.clone(),
                );
            }
            if !overlay.highlight.elements().is_empty() {
                let tint = blue.with_alpha(0.25);
                b.fill(Affine::IDENTITY, tint, overlay.highlight.clone());
            }
            if let Some(line) = overlay.caret {
                // Readable on the page, whatever colour the text is.
                let [r, g, bl, _] = background(doc, view.page);
                let ink = if r + g + bl > 1.5 {
                    peniko::Color::BLACK
                } else {
                    peniko::Color::WHITE
                };
                b.stroke(Affine::IDENTITY, thin.clone(), ink, line);
            }
            if let Some(r) = panel.overlay.as_ref().and_then(|o| o.marquee) {
                b.fill(Affine::IDENTITY, blue.with_alpha(0.08), r);
                b.stroke(Affine::IDENTITY, thin.clone(), blue, r);
            }
            for &p in &overlay.radii {
                let shape = kurbo::Circle::new(p, 5. * k).to_path(0.1);
                b.fill(Affine::IDENTITY, peniko::Color::WHITE, shape.clone());
                b.stroke(Affine::IDENTITY, thin.clone(), blue, shape);
            }
            for &p in &overlay.anchors {
                let shape = if tool.is_some() || view.policy.is(Field::GRIP_SHAPE, "round")
                {
                    kurbo::Circle::new(p, grip_size / 2.).to_path(0.1)
                } else {
                    Rect::from_center_size(p, (grip_size, grip_size)).to_path(0.1)
                };
                let inside = if overlay.picked.contains(&p) { blue } else { peniko::Color::WHITE };
                b.fill(Affine::IDENTITY, inside, shape.clone());
                b.stroke(Affine::IDENTITY, thin.clone(), blue, shape);
            }
            for m in &panel.marks {
                let draw = |b: &mut display_list::DisplayListBuilder<'_>| {
                    if let Some(c) = m.fill {
                        b.fill(Affine::IDENTITY, peniko::Color::new(c), m.path.clone());
                    }
                    if let Some((width, c, dashed)) = m.stroke {
                        let line = kurbo::Stroke::new(width);
                        let line = if dashed { line.with_dashes(0., [5. * k, 4. * k]) } else { line };
                        b.stroke(Affine::IDENTITY, line, peniko::Color::new(c), m.path.clone());
                    }
                };
                match m.within {
                    Some(r) => b.clipped(Affine::IDENTITY, r, draw),
                    None => draw(b),
                }
            }
            if !panel.guides.elements().is_empty() {
                b.stroke(
                    Affine::IDENTITY,
                    thin,
                    peniko::Color::new([0.95, 0.28, 0.13, 1.]),
                    panel.guides.clone(),
                );
            }
        });

        let viewport = Rect::new(0., 0., size[0] as f64, size[1] as f64);
        let bounds = outline
            .bounds()?
            .inflate(1., 1.)
            .expand()
            .intersect(viewport);
        if bounds.is_zero_area() {
            return None;
        }
        let bounds = steady(bounds, size);
        let pixels = [bounds.width() as u32, bounds.height() as u32];
        let mut layer = old
            .filter(|c| extent(&c.image) == pixels)
            .unwrap_or_else(|| {
                let image = texture(self.d, pixels, TextureFormat::Rgba8Unorm)
                    .create_view(&Default::default());
                let binding = self.d.create_bind_group(&BindGroupDescriptor {
                    label: Some("Interaction overlay"),
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::TextureView(&image),
                    }],
                });
                Chrome {
                    bounds,
                    image,
                    binding,
                }
            });
        layer.bounds = bounds;
        let list = Arc::new(outline);
        let mut scene = mesh::Scene::default();
        let mut geometry = mesh::Geometry::default();
        let m = Affine::translate(-bounds.origin().to_vec2());
        replay((self.d, self.q), &mut geometry, &mut scene, &list, None, m, None);
        scene.pack(self.d, kurbo::Vec2::ZERO);
        self.work.overlay_pixels += u64::from(pixels[0]) * u64::from(pixels[1]);
        self.renderer.fine = 1;
        self.renderer.render(
            &mut scene,
            self.d,
            self.q,
            self.enc,
            &layer.image,
            &mesh::TextureBindings::default(),
        );
        Some(layer)
    }

    fn paint(
        &mut self,
        panel: &mut Panel,
        view: &super::View,
        size: [u32; 2],
        rebuild: bool,
        patch: Option<Vec<(usize, std::ops::Range<usize>)>>,
        page: Option<&Page>,
        how: How,
    ) -> TextureView {
        let doc = self.doc;
        let Panel {
            scene,
            embeds,
            cameras,
            output,
            drawn,
            loading,
            finer,
            coarse,
            patchy,
            ..
        } = panel;
        let backdrop = !how.all;
        if page.is_none() {
            *scene = Default::default();
            embeds.clear();
            *output = None;
            cameras.truncate(1);
            (*drawn, *loading) = (0, false);
            let fine = how.all || how.refine;
            (*finer, *coarse, *patchy) = (None, (!fine).then(now_ms), None);
            self.fine = if fine { FINE } else { 1 };
            let image = self.spatial(cameras, 0, size, view.page, None, None, view);
            self.fine = 1;
            return image;
        }
        let viewport = Rect::new(0., 0., size[0] as f64, size[1] as f64);
        let mut textures = mesh::TextureBindings::default();
        // Stable per-page slots, disjoint from camera indices.
        let page = page.unwrap();
        let more = *loading && !rebuild && patch.is_none();
        for raster in page.rasters.values() {
            textures.insert(raster.key, (*raster.view).clone());
        }
        let spatial_start = self.work.spatial_ms;
        let started = now_ms();
        if let Some(parts) = patch {
            self.patch(scene, page, parts, view.transform);
        } else if more {
            *drawn = self.append(scene, page, *drawn, view.transform);
            *loading = *drawn < page.items.len();
        }
        if rebuild {
            scene.reset();
            scene.carry(page.motions.iter().map(|m| m.m));
            embeds.clear();
            let mut complete = true;
            let bg = if view.plane.is_some() { [0.; 4] } else { background(doc, view.page) };
            let base =
                Recorded::record(|b| b.fill(Affine::IDENTITY, peniko::Color::new(bg), viewport));
            if backdrop {
                replay(
                    (self.d, self.q),
                    self.geometry,
                    scene,
                    &Arc::new(base),
                    None,
                    Affine::IDENTITY,
                    None,
                );
            }
            scene.cut(0, true);
            // A picture for an agent (no backdrop) and a page with 3D embeds,
            // whose list is only good for this view, draw whole.
            let sliced = backdrop
                && page.items.len() > *drawn + LOADING_ITEMS
                && !page.items.iter().any(|(item, _)| item.embed);
            let mut built = 0.;
            *drawn = page.items.len();
            for (i, (item, list)) in page.items.iter().enumerate() {
                let (before, tessellated) = (now_ms(), self.geometry.tessellated);
                if !page.motions.is_empty() {
                    scene.frame(page.frame(i));
                }
                complete &= self.item(scene, embeds, page, item, list, view.transform, viewport);
                // Replaying geometry that is already built never cuts the page short.
                if self.geometry.tessellated != tessellated {
                    built += now_ms() - before;
                }
                if sliced && built > SLICE_MS && scene.closed() {
                    *drawn = i + 1;
                    scene.cut(i + 1, true);
                    break;
                }
                scene.cut(i + 1, i + 1 == page.items.len());
            }
            *loading = *drawn < page.items.len();
            self.work.placements += *drawn as u64;
            cameras.truncate(embeds.len());
            self.work.batch_bytes += scene.pack(self.d, view.transform.translation()) as u64;
            self.work.prepared_draws += scene.draw_count() as u64;
            if complete {
                scene.retain(self.d, self.q, view.transform);
            }
        }
        let mut damage = if page.dirty { page.damage.clone() } else { Damage::default() };
        let pages = page;
        // Whether a 3D view was drawn with few samples.
        let mut views = false;
        for (i, &(page, cam, id, pixels)) in embeds.iter().enumerate() {
            let moving = self.worlds.get(&page).is_none_or(|w| w.dirty);
            // One that is moving is drawn quickly though its page is refined.
            self.fine = if how.all || how.refine && !moving { FINE } else { 1 };
            let tex = if rebuild || moving || self.fine > 1 {
                let drawn = self.work.cameras;
                let tex = self.spatial(cameras, i, pixels, page, cam, Some(id), view);
                if self.work.cameras != drawn {
                    let at = pages.occurrences.get(&id).into_iter().flatten();
                    at.for_each(|&i| damage.add(pages.moved(i).transform_rect_bbox(pages.items[i].0.covers())));
                    views |= self.fine == 1;
                }
                tex
            } else {
                cameras[i].image.clone()
            };
            textures.insert(mesh::TextureId(i as u64), tex);
        }
        self.fine = 1;
        if output.as_ref().is_none_or(|v| extent(v) != size) {
            *output = Some(
                texture(self.d, size, TextureFormat::Rgba8Unorm).create_view(&Default::default()),
            );
        }
        let now = Some(now_ms());
        let by = how.kept.unwrap_or_default();
        let boxes = how.kept.and_then(|by| {
            damage.pixels(view.transform, size, &damage::bared(size, by, scene.reach()))
        });
        let level = |boxes: &[_]| damage::fineness(boxes, size, mesh::fineness(self.d, size, FINE));
        let parts = boxes.and_then(|b| Some((level(&b)?, b)));
        if how.refine && coarse.is_none() {
            (*coarse, *patchy) = (*patchy, None);
        }
        let tiles = mesh::tiles(self.d, size, FINE);
        let whole = how.all || how.redraw && parts.is_none();
        if whole {
            // All of it, as quickly as can be. It is refined when it rests.
            self.renderer.fine = if how.all { FINE } else { 1 };
            self.renderer.render(scene, self.d, self.q, self.enc, output.as_ref().unwrap(), &textures);
            (*finer, *coarse, *patchy) = (None, now, None);
        } else if let Some((n, boxes)) = parts {
            if let Some(f) = finer {
                f.stale.join(&damage);
            }
            if by != [0, 0] {
                let old = output.take().unwrap();
                let new = self.spare.take().filter(|v| extent(v) == size).unwrap_or_else(|| {
                    texture(self.d, size, TextureFormat::Rgba8Unorm).create_view(&Default::default())
                });
                shift(self.enc, &old, &new, by);
                (*output, *self.spare) = (Some(new), Some(old));
                // What is to be drawn finely waits until the view rests.
                *finer = None;
                *coarse = coarse.and(now);
                *patchy = patchy.and(now);
            }
            // The last of a finer picture takes this one's place at once.
            let last = how.refine && finer.as_ref().map_or(0, |f| f.tiles) + 1 == tiles;
            let boxes = if last { vec![] } else { boxes };
            let dst = output.as_ref().unwrap();
            self.renderer.render_parts(scene, self.d, self.q, self.enc, dst, &textures, &boxes, n);
            self.work.boxes += boxes.len() as u64;
            if !boxes.is_empty() && (n < FINE || views) {
                *patchy = now;
            }
        }
        if how.refine && !whole {
            let f = finer.get_or_insert_with(|| Finer {
                image: texture(self.d, size, TextureFormat::Rgba8Unorm).create_view(&Default::default()),
                tiles: 0,
                stale: Damage::default(),
            });
            self.renderer.fine = FINE;
            self.renderer.only = Some(f.tiles);
            self.renderer.render(scene, self.d, self.q, self.enc, &f.image, &textures);
            self.renderer.only = None;
            f.tiles += 1;
            if f.tiles == tiles {
                let f = finer.take().unwrap();
                *coarse = None;
                // What moved while it was drawn.
                match f.stale.pixels(view.transform, size, &[]) {
                    Some(boxes) => {
                        let n = level(&boxes).unwrap_or(1);
                        self.renderer.render_parts(scene, self.d, self.q, self.enc, &f.image, &textures, &boxes, n);
                        *output = Some(f.image);
                        if !boxes.is_empty() && (n < FINE || views) {
                            *patchy = now;
                        }
                    }
                    None => *coarse = now,
                }
            }
        }
        let dst = output.as_ref().unwrap();
        self.work.passed += std::mem::take(&mut self.renderer.passed);
        self.work.compositions += 1;
        self.work.compose_ms += now_ms() - started - (self.work.spatial_ms - spatial_start);
        dst.clone()
    }

    /// Place one page item in the scene. False when it was culled, so the
    /// scene is only good for this view.
    fn item(
        &mut self,
        scene: &mut mesh::Scene,
        embeds: &mut Vec<(NodeId, Option<NodeId>, NodeId, [u32; 2])>,
        page: &Page,
        item: &projection::Item,
        list: &Arc<Recorded>,
        transform: Affine,
        viewport: Rect,
    ) -> bool {
        let doc = self.doc;
        let m = transform * item.world;
        let r = m.transform_rect_bbox(item.bounds);
        let mut image = page.rasters.get(&item.id).map(|raster| {
            let [w, h] = extent(&raster.view);
            let r = Rect::new(
                0.,
                0.,
                number(doc, item.id, "size.w", 100.) as f64,
                number(doc, item.id, "size.h", 100.) as f64,
            );
            let cell_grid = !raster.pixels.is_empty();
            let source = if cell_grid {
                Rect::new(0., 0., w as f64, h as f64)
            } else {
                let n = |key, d| number(doc, item.id, key, d) as f64;
                Rect::new(
                    n("frame.x0", 0.),
                    n("frame.y0", 0.),
                    n("frame.x1", w as f32),
                    n("frame.y1", h as f32),
                )
            };
            (
                raster.key,
                r,
                Affine::translate(source.origin().to_vec2())
                    * Affine::scale_non_uniform(
                        source.width() / r.width(),
                        source.height() / r.height(),
                    ),
                cell_grid,
            )
        });
        if item.embed
            && let Some((page, cam, w, h)) = composition::embed_3d_extent(doc, item.id)
        {
            if r.intersect(viewport).is_zero_area() || !(w > 0. && h > 0.) {
                replay(
                    (self.d, self.q),
                    self.geometry,
                    scene,
                    list,
                    Some(item.id),
                    m,
                    None,
                );
                return false;
            }
            let pixels = frame_pixels(m, w, h);
            let i = embeds.len();
            let key = mesh::TextureId(i as u64);
            embeds.push((page, cam, item.id, pixels));
            let src = Affine::scale_non_uniform(pixels[0] as f64 / w, pixels[1] as f64 / h);
            image = Some((key, item.bounds, src, false));
        }
        for clip in item.clips() {
            self.geometry.run(
                self.d,
                self.q,
                scene,
                &clip.recording,
                0,
                transform * clip.world,
            );
        }
        replay(
            (self.d, self.q),
            self.geometry,
            scene,
            list,
            Some(item.id),
            m,
            image,
        );
        for _ in item.clips() {
            scene.pop();
        }
        true
    }

    /// Draw the page's next items into its kept list for about `SLICE_MS`.
    fn append(
        &mut self,
        scene: &mut mesh::Scene,
        page: &Page,
        mut next: usize,
        view: Affine,
    ) -> usize {
        let anchor = scene.anchor().expect("kept list");
        let (started, len) = (now_ms(), page.items.len());
        let mut more = true;
        while more && next < len {
            let first = next;
            let mut fresh = scene.part();
            loop {
                if !page.motions.is_empty() {
                    fresh.frame(page.frame(next));
                }
                let (item, list) = &page.items[next];
                self.item(&mut fresh, &mut Vec::new(), page, item, list, anchor, Rect::ZERO);
                next += 1;
                more = now_ms() - started < SLICE_MS;
                if next == len
                    || fresh.closed() && (!more || next - first >= mesh::SEGMENT_ITEMS)
                {
                    break;
                }
            }
            self.work.placements += (next - first) as u64;
            self.work.batch_bytes += scene.append(self.d, first..next, fresh) as u64;
        }
        scene.retain(self.d, self.q, anchor);
        // During a rough zoom the kept list is already placed.
        scene.place(self.q, view, true);
        next
    }

    /// Redraw only the parts of a kept page that hold the changed items.
    fn patch(
        &mut self,
        scene: &mut mesh::Scene,
        page: &Page,
        parts: Vec<(usize, std::ops::Range<usize>)>,
        view: Affine,
    ) {
        let anchor = scene.anchor().expect("kept list");
        let changed = !parts.is_empty();
        for (index, items) in parts {
            let mut fresh = scene.part();
            self.work.placements += items.len() as u64;
            for i in items {
                let (item, list) = &page.items[i];
                if !page.motions.is_empty() {
                    fresh.frame(page.frame(i));
                }
                self.item(
                    &mut fresh,
                    &mut Vec::new(),
                    page,
                    item,
                    list,
                    anchor,
                    Rect::ZERO,
                );
            }
            self.work.batch_bytes += scene.replace(self.d, index, fresh) as u64;
        }
        if changed {
            scene.retain(self.d, self.q, anchor);
        }
        scene.place(self.q, view, true);
    }

    fn spatial(
        &mut self,
        cameras: &mut Vec<Camera>,
        i: usize,
        size: [u32; 2],
        page: NodeId,
        cam: Option<NodeId>,
        embed: Option<NodeId>,
        view: &super::View,
    ) -> TextureView {
        let doc = self.doc;
        let started = now_ms();
        let world = self.worlds.entry(page).or_insert_with(|| {
            self.work.rebuilds += 1;
            World::build(doc, page, HashMap::new(), &self.planes.regions)
        });
        world.used = true;
        self.hang(page);
        let world = self.worlds.get_mut(&page).unwrap();
        let framed = world.framed(self.clock);
        let revision = &world.revision;
        let buffers = &mut world.buffers;
        let frame = &mut world.frame;
        let camera_start = now_ms();
        let Lens { eye: world, projection } = lens(doc, framed, cam, embed, view, size);
        frame.camera[..16].copy_from_slice(&(projection * world.inverse()).to_cols_array());
        frame.camera[16..19].copy_from_slice(&world.w_axis.truncate().to_array());
        frame.camera[20..].copy_from_slice(&[8., 9., 16., 7_000_000., -8., 9., -10., 2_000_000.]);
        self.work.camera_ms += now_ms() - camera_start;
        let stamp = (page, frame.camera, self.fine);
        if let Some(c) = cameras.get(i)
            && c.renderer.has_revision(revision)
            && (c.stamp.0, c.stamp.1) == (stamp.0, stamp.1)
            // One drawn finely serves either way.
            && c.stamp.2 >= stamp.2
            && extent(&c.target) == size
        {
            self.work.spatial_ms += now_ms() - started;
            return c.image.clone();
        }
        if cameras.get(i).is_none_or(|c| extent(&c.target) != size) {
            // Store linear lighting through an sRGB attachment, then sample
            // the same bytes as display-space RGBA in the vector pipeline.
            let tex = self.d.create_texture(&TextureDescriptor {
                label: Some("3D view"),
                size: Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8UnormSrgb,
                view_formats: &[TextureFormat::Rgba8Unorm],
                mip_level_count: 1,
                sample_count: 1,
                usage: TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::TEXTURE_BINDING
                    | TextureUsages::COPY_SRC,
            });
            let target = tex.create_view(&Default::default());
            let image = tex.create_view(&TextureViewDescriptor {
                format: Some(TextureFormat::Rgba8Unorm),
                ..Default::default()
            });
            if let Some(camera) = cameras.get_mut(i) {
                camera.renderer.resize(self.d, &tex);
                camera.target = target;
                camera.image = image;
            } else {
                cameras.push(Camera {
                    stamp,
                    renderer: Forward::new(self.d, &tex, 4),
                    target,
                    image,
                });
            }
        }
        let camera = &mut cameras[i];
        camera.stamp = stamp;
        camera.renderer.fine = self.fine;
        self.work.bytes += camera.renderer.record_shared(
            self.d,
            self.q,
            self.enc,
            &camera.target,
            size,
            frame,
            Some(buffers),
            Some(revision),
        ) as u64;
        self.work.object_rows += camera.renderer.object_rows as u64;
        self.work.instances_3d += frame.draws.len() as u64;
        self.work.cameras += 1;
        self.work.spatial_ms += now_ms() - started;
        camera.image.clone()
    }
}

fn get(doc: &Store, id: NodeId, key: &str) -> Option<DocValue> {
    doc.resolved(id, key.parse().unwrap())
}
fn number(doc: &Store, id: NodeId, key: &str, default: f32) -> f32 {
    get(doc, id, key)
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}
fn background(doc: &Store, page: NodeId) -> [f32; 4] {
    if get(doc, page, "composition.background").is_some_and(|v| v.as_str() == Some("custom")) {
        return get(doc, page, "composition.background_color")
            .and_then(|v| v.as_color())
            .unwrap_or([1.; 4]);
    }
    if doc.dark() {
        [18. / 255., 19. / 255., 20. / 255., 1.]
    } else {
        [1.; 4]
    }
}
fn pose(doc: &Store, id: NodeId) -> Mat4 {
    Mat4::from(glam::Affine3A::from_cols_array(
        &doc.world_affine3(id).to_cols().map(|x| x as f32),
    ))
}
fn linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

// The order and mesh handles belong to the page. Each camera only owns its
// output and its own last uploaded uniforms. Apply the Store delta once.
struct World {
    frame: Frame,
    models: HashMap<NodeId, Model>,
    slots: HashMap<NodeId, usize>,
    prototypes: HashSet<NodeId>,
    buffers: forward::Buffers,
    revision: forward::Revision,
    bounds: Vec<(Vec3, Vec3)>,
    extent: Option<(Vec3, Vec3)>,
    dirty: bool,
    used: bool,
    /// Image planes without their picture, by draw, and its hash.
    waiting: Vec<(usize, String)>,
    /// Images asked for that have not come.
    missing: HashSet<String>,
    arrived: bool,
    /// What the page showed before it was made again.
    held: Vec<Rc<TextureView>>,
    framing: Option<Framing>,
    /// The size of each 2D page standing here.
    sheets: BTreeMap<NodeId, [u64; 2]>,
}
fn sheets(doc: &Store, page: NodeId, regions: &HashMap<NodeId, Rect>) -> BTreeMap<NodeId, [u64; 2]> {
    let here = regions.iter().filter(|r| composition::composition_of(doc.tree(), *r.0) == Some(page));
    here.map(|(&id, r)| (id, [r.width().to_bits(), r.height().to_bits()])).collect()
}
/// A 2D page standing here, `region` of it.
fn sheet(region: Rect, old: Option<Model>) -> Result<Model, String> {
    let data = DocValue::List([region.width(), region.height()].map(DocValue::Number).into());
    if let Some(old) = old.filter(|old| old.asset == "sheet" && old.data.as_ref() == Some(&data)) {
        return Ok(old);
    }
    let shape = Shape::new(crate::solids::sheet(region.width(), region.height()))?;
    Ok(Model { asset: "sheet".into(), data: Some(data), photo: None, shape })
}
fn object(doc: &Store, id: NodeId, model: &Model) -> Option<(Vec3, Vec3, Draw)> {
    let ty = doc.tree().live(id)?.ty.name();
    let world = pose(doc, id);
    let normal = world.inverse().transpose();
    if !normal.is_finite() {
        return None;
    }
    let center = world.transform_point3(model.shape.center());
    let half = world.x_axis.truncate().abs() * model.shape.half().x
        + world.y_axis.truncate().abs() * model.shape.half().y
        + world.z_axis.truncate().abs() * model.shape.half().z;

    let mut object = [0.; 40];
    object[..16].copy_from_slice(&world.to_cols_array());
    object[16..32].copy_from_slice(&normal.to_cols_array());
    // A direction has w=0. The unused last column carries the world half-space.
    let plane = model.shape.plane.map_or(glam::Vec4::W, |p| normal * p);
    object[28..32].copy_from_slice(&plane.to_array());
    let [r, g, b, a] = get(doc, id, "fill.color")
        .and_then(|v| v.as_color())
        .unwrap_or(if ty == "line3" {
            [0.2, 0.2, 0.2, 1.]
        } else {
            [1.; 4]
        });
    let look = get(doc, id, "mesh.look");
    let look = look.as_ref().and_then(DocValue::as_str);
    let glass = look == Some("glass");
    // A picture keeps its own colors.
    let pictured = model.photo.is_some() || model.asset == "sheet";
    let a = if pictured { 1. } else if glass && a >= 1. { 0.28 } else { a };
    object[32..36].copy_from_slice(&[
        linear(r),
        linear(g),
        linear(b),
        a * number(doc, id, "fill.opacity", 1.).clamp(0., 1.),
    ]);
    object[36] = number(doc, id, "mesh.roughness", if glass { 0.06 } else { 0.7 }).clamp(0., 1.);
    object[37] = number(doc, id, "mesh.metallic", 0.).clamp(0., 1.);
    object[38] = if pictured {
        forward::PICTURED
    } else {
        (ty == "line3" || look == Some("unlit")) as u8 as f32
    };
    object[39] = if glass { 0.9 } else { 0.5 };
    Some((
        center - half,
        center + half,
        Draw {
            geometry: model.shape.geometry.clone(),
            object,
            double_sided: glass || pictured,
            picture: pictured.then(Default::default),
        },
    ))
}
impl World {
    fn build(
        doc: &Store,
        page: NodeId,
        mut previous: HashMap<NodeId, Model>,
        regions: &HashMap<NodeId, Rect>,
    ) -> Self {
        let tree = doc.tree();
        let [r, g, b, _] = background(doc, page);
        let mut frame = Frame {
            camera: [0.; 28],
            scalars: vec![],
            draws: vec![],
            clear: Color {
                r: linear(r) as f64,
                g: linear(g) as f64,
                b: linear(b) as f64,
                a: 1.,
            },
        };

        // A primitive has no per-object geometry. Share its allocation
        // across occurrences and reuse the prior handle across reorders.
        let mut primitives = HashMap::new();
        for model in previous.values().filter(|m| m.data.is_none()) {
            primitives
                .entry(model.asset.clone())
                .or_insert_with(|| model.shape.clone());
        }
        let mut models = HashMap::new();
        let mut prototypes = HashSet::new();
        let mut copies = crate::solids::Copies::default();
        let mut entries = Vec::new();
        for id in tree.descendants(page).into_iter().rev() {
            let Some(node) = tree.live(id) else { continue };
            let ty = node.ty.name();
            let region = regions.get(&id).filter(|_| ty == "embed");
            if !matches!(ty, "mesh" | "line3") && region.is_none() {
                continue;
            }
            let mut child = id;
            let mut prototype = false;
            while let Some(p) = tree.parent_of(child) {
                if p == page {
                    break;
                }
                if iron_document::expand::is_item_owner(tree, p) && child.item_of(p).is_none() {
                    prototype = true;
                    break;
                }
                child = p;
            }
            if prototype {
                prototypes.insert(id);
                continue;
            }

            let old = previous.remove(&id);
            let read = match region {
                Some(r) => sheet(*r, old),
                None => Model::read(doc, id, ty, old, &mut primitives, &mut copies),
            };
            let Ok(model) = read
                .inspect_err(|e| log::debug!("{id} is not drawn: {e}"))
            else {
                continue;
            };
            if let Some((lo, hi, draw)) = object(doc, id, &model) {
                let cap = model.shape.cap.as_ref().map(|cap| {
                    let mut object = draw.object;
                    object[28..32].copy_from_slice(&glam::Vec4::W.to_array());
                    Draw { geometry: cap.geometry.clone(), object, double_sided: true, picture: None }
                });
                entries.push((id, lo, hi, draw));
                if let Some(cap) = cap { entries.push((id, lo, hi, cap)); }
            }
            models.insert(id, model);
        }
        entries.sort_by_key(|e| e.3.object[35] < 1.);
        let mut slots = HashMap::new();
        let mut waiting = Vec::new();
        let mut bounds = Vec::new();
        for (id, lo, hi, draw) in entries {
            if let Some(hash) = &models[&id].photo {
                waiting.push((frame.draws.len(), hash.clone()));
            }
            slots.entry(id).or_insert(frame.draws.len());
            bounds.push((lo, hi));
            frame.draws.push(draw);
        }
        Self {
            frame,
            models,
            slots,
            prototypes,
            buffers: Default::default(),
            revision: Default::default(),
            bounds,
            extent: None,
            dirty: true,
            used: true,
            waiting,
            missing: Default::default(),
            arrived: false,
            held: vec![],
            framing: None,
            sheets: sheets(doc, page, regions),
        }
    }

    /// The box round everything on the page.
    fn whole(&mut self) -> (Vec3, Vec3) {
        *self.extent.get_or_insert_with(|| {
            let none = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            let all = self.bounds.iter().fold(none, |(a, b), (l, h)| (a.min(*l), b.max(*h)));
            if all.0.is_finite() { all } else { (-Vec3::ONE, Vec3::ONE) }
        })
    }

    /// What the page's own camera frames now.
    fn framed(&mut self, now: f64) -> (Vec3, Vec3) {
        let whole = self.whole();
        self.framing.get_or_insert(Framing { from: whole, to: whole, start: f64::NEG_INFINITY }).at(now)
    }

    /// Turn to what is on the page when it has outgrown the framing. Not while
    /// someone holds something, or the view would run from the pointer.
    fn reframe(&mut self, now: f64, hold: bool) {
        let (Some(f), whole) = (self.framing, self.whole()) else { return };
        let ball = |(lo, hi): (Vec3, Vec3)| ((lo + hi) * 0.5, ((hi - lo) * 0.5).length().max(0.25));
        let ((c0, r0), (c, r)) = (ball(f.to), ball(whole));
        let slack = 0.05 * r0;
        if !hold && ((r - r0).abs() > slack || c.distance(c0) > slack) {
            self.framing = Some(Framing { from: f.at(now), to: whole, start: now });
            self.arrived = true;
        } else if now - f.start < Framing::TIME + 50. {
            self.dirty = true;
            self.arrived = true;
        }
    }

    /// The nearest solid along a ray, and where.
    fn cast(&self, doc: &Store, ray: &stage::Ray) -> Option<(NodeId, glam::DVec3)> {
        let mut best: Option<(NodeId, f64)> = None;
        for (&id, &i) in &self.slots {
            let far = best.map_or(f64::INFINITY, |b| b.1);
            let (lo, hi) = self.bounds[i];
            // A flat solid's box has no depth to enter without some.
            let slack = glam::DVec3::splat(1e-6);
            if ray.enters(lo.as_dvec3() - slack, hi.as_dvec3() + slack, far).is_none() {
                continue;
            }
            let hit = self.models.get(&id)?.shape.hit(&stage::pose(doc, id), ray);
            if let Some(h) = hit.filter(|h| h.distance < far) {
                best = Some((id, h.distance));
            }
        }
        best.map(|(id, d)| (id, ray.at(d)))
    }

    fn update(
        &mut self,
        doc: &Store,
        page: NodeId,
        delta: &iron_document::Changes,
        reset: bool,
        regions: &HashMap<NodeId, Rect>,
        work: &mut Work,
    ) {
        use iron_document::FacetKind as F;
        self.used = false;
        self.dirty = std::mem::take(&mut self.arrived);
        // Or a 2D page standing here came, went or changed size.
        let mut rebuild = reset || self.sheets != sheets(doc, page, regions);
        let mut changed = BTreeSet::new();
        for l in delta.values.iter().chain(&delta.marks).chain(&delta.slots) {
            if !matches!(
                l.path.facet,
                F::Transform3d | F::Mesh | F::Line3 | F::Fill | F::Camera | F::Composition
            ) {
                continue;
            }
            // Repeat prototypes also receive changed values. Only their
            // generated occurrences belong to this page's draw collection.
            if self.prototypes.contains(&l.node) {
                continue;
            }
            if let Some(&i) = self.slots.get(&l.node) {
                if matches!(l.path.facet, F::Mesh | F::Line3)
                    || self.models[&l.node].shape.cap.is_some()
                    || (l.path.facet == F::Transform3d && !doc.tree().children(l.node).is_empty())
                {
                    rebuild = true;
                    break;
                }
                changed.insert((l.node, i));
            } else if composition::composition_of(doc.tree(), l.node) == Some(page)
                || l.node == page
            {
                // A parent pose, a formerly singular transform, or new membership.
                if doc
                    .tree()
                    .live(l.node)
                    .is_some_and(|n| n.ty.name() == "camera")
                {
                    self.dirty = true;
                } else {
                    rebuild = true;
                    break;
                }
            }
        }
        let mut slots = Vec::new();
        if !rebuild {
            for (id, i) in changed {
                let Some((lo, hi, mut draw)) = object(doc, id, &self.models[&id]) else {
                    rebuild = true;
                    break;
                };
                let old = &mut self.frame.draws[i];
                if (draw.object[35] < 1.) != (old.object[35] < 1.) {
                    rebuild = true;
                    break;
                }
                draw.picture = old.picture.clone();
                if draw.object != old.object || draw.double_sided != old.double_sided {
                    *old = draw;
                    if self.bounds[i] != (lo, hi) {
                        self.extent = None;
                        self.bounds[i] = (lo, hi);
                    }
                    self.dirty = true;
                    slots.push(i);
                    work.patches += 1;
                }
            }
        }
        if rebuild {
            let buffers = std::mem::take(&mut self.buffers);
            let missing = std::mem::take(&mut self.missing);
            let pictures = self.frame.draws.iter_mut().filter_map(|d| d.picture.take()?.view);
            let held = pictures.chain(std::mem::take(&mut self.held)).collect();
            let framing = self.framing;
            *self = Self::build(doc, page, std::mem::take(&mut self.models), regions);
            self.framing = framing;
            self.buffers = buffers;
            self.missing = missing;
            self.held = held;
            self.used = false;
            work.rebuilds += 1;
        } else {
            self.revision.advance(slots);
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
#[path = "metal_test.rs"]
mod metal_test;
