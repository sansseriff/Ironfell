//! The document's 2D content as one display-list layer, in painter order.
//!
//! One layer for all 2D nodes is the batched tier of
//! `plans/specs/document-spine.md` §10: many small primitives share one DisplayList
//! entity and the layer rebuilds when any of them changed. Finer chunking is
//! the raster cache's job later (doc 07 §4.2).
//!
//! What triggers a rebuild is the reconciler's changed-node set
//! ([`DocumentChanges`]), not a boolean: the layer knows which nodes moved,
//! consumes independently prepared bounds/index ([`SpatialScene`]), and
//! emits only visible candidates in painter order. Each affected view still
//! rebuilds its visible display list; partial encoding/rasterization is later.
//!
//! Each 2D composition panel draws its own composition's nodes, offset to
//! and clipped by its rectangle (ECM §7.1); a node outside every composition
//! draws in the viewer panel. An embed of a 2D composition draws that
//! composition in place, through the embed's transform and clipped to its
//! region, recursively (ECM §7.4).
//!
//! Panels draw content only: hover and selection feedback is the editor
//! overlay's, in its own view (`bevy_app::select::draw_select_overlay`), so
//! a feedback change leaves every panel's content list, and its encoding,
//! untouched. A plane's view still draws lit nodes outlined, since it has
//! no overlay of its own.

use iron_document::Tree;
use super::{SpatialScene, Doc2d, DocumentChanges, DocumentStore, Highlights, PanelViews, Shape2d, nest};
use super::chunks::{ChunkLayer, Chunks, Place, panel_homes};
use iron_document::composition::Dims;
use crate::vector::{DisplayList, DisplayListRebuild, Recorded, VectorLayer, VectorView, order};
use bevy::prelude::*;
use iron_document::NodeId;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// The clip a chunk records under: none. A chunk is recorded once for
/// every panel, so it cannot be cut to any one view; the backend culls
/// per layer and per command instead.
const UNCLIPPED: kurbo::Rect = kurbo::Rect::new(-1e9, -1e9, 1e9, 1e9);

/// Which chunks `nodes` changed, home by home: to record again (`dirty`),
/// to place again (`reframe`), or, for a node no chunk holds, a home to cut
/// again (`recut`). With `only`, just those homes, cut this frame: a node no
/// chunk holds records the home whole.
#[allow(clippy::too_many_arguments)]
fn find_changed(chunks: &Chunks, store: &iron_document::Store, drawables: &super::Drawables, wanted: &BTreeSet<nest::Home>, nodes: &BTreeSet<NodeId>, only: Option<&BTreeSet<nest::Home>>, dirty: &mut BTreeMap<nest::Home, BTreeSet<usize>>, reframe: &mut BTreeMap<nest::Home, BTreeSet<usize>>, recut: &mut BTreeSet<nest::Home>) {
    let doc = store.tree();
    for &n in nodes {
        // Inside a definition's template: every chunk that shows it
        // through a reference (instance-cache.md phase D).
        if let Some(t) = template_of(doc, n) {
            for (home, part) in chunks.homes.iter().filter(|(h, _)| only.is_none_or(|o| o.contains(h))) {
                if let Some(shown) = part.shows_template.get(&t) {
                    dirty.entry(*home).or_default().extend(shown.iter().copied());
                }
            }
            continue;
        }
        let home = nest::home(doc, n);
        if !wanted.contains(&home) || only.is_some_and(|o| !o.contains(&home)) {
            continue;
        }
        match chunks.chunk_of(home, n) {
            // An instance moved as a whole: its runs are recorded
            // relative to it, so only its frame changes.
            Some(Place::Chunk(i)) if chunks.homes.get(&home).and_then(|p| p.chunks.get(i)).is_some_and(|c| !c.runs.is_empty() && c.roots[0] == n) => {
                reframe.entry(home).or_default().insert(i);
            }
            Some(Place::Chunk(i)) => {
                dirty.entry(home).or_default().insert(i);
            }
            // A split group changed: it draws nothing itself, so only
            // its placement can matter, which its chunks' frames carry
            // (instance-cache.md §2). No re-recording, no cutting again.
            Some(Place::Split(range)) if !chunks.must_cut_again(store, drawables, n) && clip_as_cut(chunks, store, home, n, &range) => {
                // Pieces recorded under a clip, its own or one above it,
                // drew that clip relative to their frame: record them.
                // A group whose clip was just removed is among those.
                let clipped = iron_document::appearance::ClipFrame::read(store, n).is_some() || chunks.homes.get(&home).is_some_and(|p| p.chunks.get(range.clone()).is_some_and(|cs| cs.iter().any(|c| !c.clips.is_empty())));
                if clipped {
                    dirty.entry(home).or_default().extend(range);
                } else {
                    reframe.entry(home).or_default().extend(range);
                }
            }
            // A split group that must now be drawn whole, or a node no
            // chunk holds (the composition itself): cut again, or when just
            // cut, record the home whole, as a fresh cut does.
            _ if only.is_some() => {
                let all = chunks.homes.get(&home).map_or(0, |p| p.chunks.len());
                dirty.entry(home).or_default().extend(0..all);
            }
            _ => {
                recut.insert(home);
            }
        }
    }
}

/// Whether split group `n` has a clip exactly when its pieces were cut
/// under it: one turned on or off since is cut again, since the cut decides
/// which pieces may be instance runs and which clips each records.
fn clip_as_cut(chunks: &Chunks, store: &iron_document::Store, home: nest::Home, n: NodeId, range: &std::ops::Range<usize>) -> bool {
    let now = iron_document::appearance::ClipFrame::read(store, n).is_some();
    let then = chunks.homes.get(&home).and_then(|p| p.chunks.get(range.clone())).is_some_and(|cs| cs.iter().any(|c| c.clips.contains(&n)));
    now == then
}

/// A group's clip frame as a shape in its own space.
fn clip_shape(frame: &iron_document::appearance::ClipFrame) -> crate::vector::Shape {
    let (w, h, r) = (frame.w, frame.h, frame.radius);
    if frame.ellipse {
        use kurbo::Shape;
        kurbo::Ellipse::new((w / 2.0, h / 2.0), (w / 2.0, h / 2.0), 0.0).to_path(0.1).into()
    } else {
        crate::vector::Shape::RoundedRect(kurbo::Rect::new(0.0, 0.0, w, h).to_rounded_rect(r))
    }
}

/// One document layer per 2D panel, each its own [`VectorView`]: it renders
/// into a texture the panel's size and re-renders only when its own content
/// changed (plans/specs/view-textures.md).
#[derive(Component, Debug)]
pub struct DocumentPanelLayer {
    pub panel: String,
}

/// Keep one panel layer per 2D composition panel, at the panel's rectangle.
pub(super) fn sync_document_views(
    mut commands: Commands,
    views: Res<PanelViews>,
    mut layers: Query<(Entity, &DocumentPanelLayer, &mut VectorView)>,
) {
    let wanted: Vec<_> = views.0.iter().filter(|v| v.dims == Dims::Two).collect();
    for (e, layer, _) in &layers {
        if !wanted.iter().any(|v| v.panel == layer.panel) {
            commands.entity(e).despawn();
        }
    }
    for view in wanted {
        let r = view.rect;
        let next = VectorView { pos: UVec2::new(r.x.max(0.0) as u32, r.y.max(0.0) as u32), size: UVec2::new(r.w.max(1.0) as u32, r.h.max(1.0) as u32) };
        match layers.iter_mut().find(|(_, l, _)| l.panel == view.panel) {
            Some((_, _, mut v)) => {
                if *v != next {
                    *v = next;
                }
            }
            None => {
                let e = commands.spawn((DisplayList::default(), next, DocumentPanelLayer { panel: view.panel.clone() })).id();
                commands.entity(e).insert(VectorLayer::screen(order::DOCUMENT_2D).in_view(e));
            }
        }
    }
}

/// Infinite editor grid: visible viewport only, with stable document-space
/// origin and CSS-pixel marks. Thin out by powers of two when zoomed out so
/// neither lines nor dots become an unbounded amount of work.
/// A composition's page colour, sRGB: its custom background, else the
/// theme's canvas colour (`theme`, the clear colour). Views draw it behind
/// the content and captures flatten onto it, so a picture shows the page a
/// person sees in either theme.
pub(crate) fn page_colour(store: &iron_document::Store, id: iron_document::NodeId, theme: Color) -> [f32; 4] {
    let value = |path: &str| store.resolved(id, path.parse().expect("composition leaf"));
    let custom = value("composition.background").is_some_and(|v| v.as_str() == Some("custom"));
    match value("composition.background_color") {
        Some(iron_document::Value::Color(c)) if custom => c,
        _ => theme.to_srgba().to_f32_array(),
    }
}

fn draw_backdrop(b: &mut crate::vector::DisplayListBuilder<'_>, store: &iron_document::Store, view: &super::panel_views::PanelView, theme: Color, dpr: f64) {
    let Some(id) = view.composition else { return };
    let value = |path: &str| store.resolved(id, path.parse().expect("composition leaf"));
    let bg = peniko::Color::new(page_colour(store, id, theme));
    let r = view.rect;
    let rect = kurbo::Rect::new(r.x as f64, r.y as f64, (r.x + r.w) as f64, (r.y + r.h) as f64);
    b.fill(kurbo::Affine::IDENTITY, bg, rect);
    let mode = value("composition.grid");
    let mode = mode.as_ref().and_then(|v| v.as_str()).unwrap_or("off");
    if mode == "off" { return; }
    let spacing = value("composition.grid_spacing").and_then(|v| v.as_f64()).unwrap_or(20.0);
    if !spacing.is_finite() || spacing <= 0.0 || !view.zoom.is_finite() || view.zoom <= 0.0 { return; }
    let mut step = spacing * view.zoom as f64;
    let min = 16.0 * dpr;
    if step < min { step *= 2.0_f64.powf((min / step).log2().ceil()); }
    if !step.is_finite() || step <= 0.0 { return; }
    let origin = view.affine() * kurbo::Point::ORIGIN;
    let x0 = rect.x0 + (origin.x - rect.x0).rem_euclid(step);
    let y0 = rect.y0 + (origin.y - rect.y0).rem_euclid(step);
    // Contrast follows the chosen background, including custom colours.
    let c = bg.components;
    let light = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] > 0.5;
    let ink = if light { 0.0 } else { 1.0 };
    let opacity = value("composition.grid_opacity").and_then(|v| v.as_f64()).filter(|o| o.is_finite()).unwrap_or(0.15).clamp(0.0, 1.0);
    if opacity == 0.0 { return; }
    let color = peniko::Color::new([ink, ink, ink, opacity as f32]);
    let cols = ((rect.x1 - x0) / step).ceil().max(0.0) as usize;
    let rows = ((rect.y1 - y0) / step).ceil().max(0.0) as usize;
    // Marks are clamped to the view rather than clipped: a clip layer would
    // cost a viewport-sized pass every frame the view pans.
    let mark = |b: &mut crate::vector::DisplayListBuilder<'_>, brush: crate::vector::Brush, r: kurbo::Rect| {
        let r = r.intersect(rect);
        if r.width() > 0.0 && r.height() > 0.0 {
            b.fill(kurbo::Affine::IDENTITY, brush, r);
        }
    };
    if mode == "dots" {
        // One rect per row, painted with a gradient that repeats every
        // `step` px along x: the GPU makes the dots per pixel, so the cost
        // is the rows (about 45 in a 700 px view), not rows × columns
        // (thousands of circle paths, re-encoded on every pan and zoom
        // because this layer is screen space and never raster cached).
        // Each dot is `w` wide with a one-pixel ramp either side, the same
        // coverage a rasterised square of side `w` would have.
        let w = dpr * 1.6;
        let (inner, outer) = (((w * 0.5 - 0.5).max(0.0) / step) as f32, ((w * 0.5 + 0.5) / step) as f32);
        let clear = peniko::Color::new([ink, ink, ink, 0.0]);
        let mut stops = vec![(0.0, color)];
        if inner > 0.0 {
            stops.push((inner, color));
        }
        stops.extend([(outer, clear), (1.0 - outer, clear)]);
        if inner > 0.0 {
            stops.push((1.0 - inner, color));
        }
        stops.push((1.0, color));
        let mut gradient = peniko::Gradient::new_linear((x0, 0.0), (x0 + step, 0.0)).with_stops(stops.as_slice());
        gradient.extend = peniko::Extend::Repeat;
        let brush = crate::vector::Brush::Gradient(gradient);
        for y in 0..rows {
            let y = y0 + y as f64 * step;
            mark(b, brush.clone(), kurbo::Rect::new(rect.x0, y - w * 0.5, rect.x1, y + w * 0.5));
        }
    } else {
        for x in 0..cols {
            let x = x0 + x as f64 * step;
            mark(b, color.into(), kurbo::Rect::new(x, rect.y0, x + dpr, rect.y1));
        }
        for y in 0..rows {
            let y = y0 + y as f64 * step;
            mark(b, color.into(), kurbo::Rect::new(rect.x0, y, rect.x1, y + dpr));
        }
    }
}

/// A chunk's key for the backend's raster cache (`VectorLayer::cache`): its
/// home and first root, which stay while a re-cut keeps it, and whether it
/// is a render inspector's tinted copy, which must not share its tiles.
fn cache_key(home: nest::Home, first: NodeId, tinted: bool) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (home, first, tinted).hash(&mut h);
    h.finish()
}

/// The definition template `n` belongs to, if it is inside one.
fn template_of(doc: Tree<'_>, n: NodeId) -> Option<NodeId> {
    // The template itself counts: a child moved out names it as the parent.
    let mut at = Some(n);
    while let Some(p) = at {
        let node = doc.node(p)?;
        match node.ty.name() {
            "template" => return Some(p),
            "composition" => return None,
            _ => at = node.parent,
        }
    }
    None
}

/// Two keys made one.
fn mix(a: u64, b: u64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (a, b).hash(&mut h);
    h.finish()
}

/// How many changed node ids a redraw line names before summarising.
const LOG_IDS: usize = 12;

#[allow(clippy::too_many_arguments)]
pub fn render_document_layer(
    mut commands: Commands,
    mut panel_layers: Query<(Entity, &mut DisplayList, &DocumentPanelLayer), (Without<super::planes::PlaneLayer>, Without<ChunkLayer>)>,
    mut plane_layers: Query<(&mut DisplayList, &super::planes::PlaneLayer, &VectorView, Has<super::capture::CaptureView>), (Without<DocumentPanelLayer>, Without<ChunkLayer>)>,
    mut chunk_layers: Query<(Entity, &ChunkLayer, &mut DisplayList, &mut VectorLayer), (Without<DocumentPanelLayer>, Without<super::planes::PlaneLayer>)>,
    mut chunks: ResMut<Chunks>,
    time: Res<Time>,
    inspector: Res<super::inspector::InspectorOptions>,
    new_panels: Query<(), Or<(Added<DocumentPanelLayer>, Changed<super::planes::PlaneLayer>)>>,
    drawables: Res<super::Drawables>,
    store: Res<DocumentStore>,
    mut changes: ResMut<DocumentChanges>,
    spatial: Res<SpatialScene>,
    views: Res<PanelViews>,
    highlights: Res<Highlights>,
    embed_images: Res<super::EmbedImages>,
    (clear, dpr, raster_images): (Res<ClearColor>, Res<crate::Dpr>, Res<super::raster_images::RasterImages>),
) {
    let reason = if !changes.is_empty() {
        "document"
    } else if spatial.is_changed() {
        "spatial projection"
    } else if views.is_changed() || inspector.is_changed() || clear.is_changed() || dpr.is_changed() {
        "panel layout"
    } else if !new_panels.is_empty() {
        "new view"
    } else if embed_images.is_changed() {
        "embedded view"
    } else if raster_images.is_changed() {
        "raster"
    } else if highlights.is_changed() {
        // Only planes draw highlights; panels' lists would rebuild equal.
        "selection"
    } else {
        return;
    };
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    {
        crate::vector::probe::count(reason, 1);
        if crate::vector::probe::lifecycle::is("frozen") { return; }
    }
    let planes_only = reason == "selection";
    let _timing = crate::perf::span(crate::perf::Phase::DisplayList);
    let changed = changes.take();
    let doc = store.0.tree();

    // Damage belongs to the independently prepared canonical compositions.
    // It is diagnostic here; per-view damage mapping/partial rasterization is later.
    let damage = spatial.damage.iter().copied().reduce(|a,b| a.union(b));
    let mut cx = Draw { cameras: Vec::new(), nested_2d: false, store: &store.0, embed_images: &embed_images, raster_images: &raster_images, doc, drawables: &drawables, highlights: None, spatial: &spatial, drawn: 0, relative: None };
    // Where the changed nodes draw, when only the document changed: a
    // panel rebuilds only for changes it shows (render-cache.md §4.3), so a
    // Stats tick does not rebuild a 29k-node drawing beside it. Any other
    // reason, or a structure change with no nodes named, rebuilds every
    // panel. A panel that does rebuild unchanged gets equal commands, so its
    // view does not re-render.
    // An edit inside a definition's template shows wherever it is
    // referenced: every panel rebuilds.
    let in_templates = changed.nodes.iter().any(|&n| template_of(doc, n).is_some());
    let homes: Option<std::collections::BTreeSet<nest::Home>> = (reason == "document" && !changed.nodes.is_empty() && !in_templates)
        // A copy removed outright is not in the tree; its parent is named
        // with it, so where it drew is counted.
        .then(|| changed.nodes.iter().filter(|&&n| doc.node(n).is_some()).map(|&n| nest::home(doc, n)).collect())
        .filter(|h: &std::collections::BTreeSet<nest::Home>| !h.contains(&nest::Home::Unknown));
    let shows = |composition: Option<NodeId>| {
        homes.as_ref().is_none_or(|homes| {
            let shown = nest::shown_compositions(doc, composition);
            homes.iter().any(|h| match h {
                nest::Home::Composition(c) => shown.contains(c),
                nest::Home::Outside => false,
                nest::Home::Unknown => true,
            })
        })
    };
    let mut skipped = 0_usize;
    'content: {
        if planes_only { break 'content; }
        // Panels draw chunks (render-cache.md §4): cut what they show,
        // re-record only the chunks whose nodes changed, and give each panel
        // a layer per chunk under its own pan and zoom.
        let wanted: BTreeSet<nest::Home> = views.0.iter().filter(|v| v.dims == Dims::Two).flat_map(panel_homes).collect();
        // A camera publication affects its readers only. Spatial projection
        // and raster assets can change arbitrary chunks without naming nodes.
        let everything = raster_images.is_changed() || reason == "spatial projection";
        // A structure change cuts again only the homes it touched (a
        // repeat re-expanding on a hidden page leaves a shown one alone);
        // one naming nothing, or something homeless, cuts every home.
        let shaped: Option<BTreeSet<nest::Home>> = (changed.structure && !changed.shaped.is_empty())
            .then(|| {
                let mut homes: BTreeSet<nest::Home> = changed.shaped.iter().filter(|&&n| doc.node(n).is_some()).map(|&n| nest::home(doc, n)).collect();
                // A template that changed shape: the homes showing it through
                // a reference, whose cut knows which templates they show.
                let templates: BTreeSet<NodeId> = changed.shaped.iter().filter_map(|&n| template_of(doc, n)).collect();
                if !templates.is_empty() {
                    homes.extend(chunks.homes.iter().filter(|(_, p)| templates.iter().any(|t| p.shows_template.contains_key(t))).map(|(h, _)| *h));
                }
                homes
            })
            .filter(|h| !h.contains(&nest::Home::Unknown));
        if changed.structure && changed.shaped.is_empty() {
            chunks.forget_heat();
        }
        let mut recut: BTreeSet<nest::Home> = wanted.iter().copied().filter(|h| !chunks.homes.contains_key(h) || (changed.structure && shaped.as_ref().is_none_or(|s| s.contains(h)))).collect();
        // What changes frame after frame gets chunks of its own (`Chunks::heat`).
        let now = time.elapsed_secs_f64();
        let placement = |n: NodeId| {
            doc.facet(n, iron_document::FacetKind::Transform2d)?;
            let read = |l: iron_document::Leaf| store.0.resolved(l.node, l.path);
            Some(iron_document::geom::local_affine(doc, &read, n).0)
        };
        recut.extend(chunks.heat(doc, &drawables, now, &changed.nodes, &placement).into_iter().filter(|h| wanted.contains(h)));
        let mut dirty: BTreeMap<nest::Home, BTreeSet<usize>> = BTreeMap::new();
        // Chunks whose frame may have moved, with nothing they draw changed.
        let mut reframe: BTreeMap<nest::Home, BTreeSet<usize>> = BTreeMap::new();
        find_changed(&chunks, &store.0, &drawables, &wanted, &changed.nodes, None, &mut dirty, &mut reframe, &mut recut);
        // A new cut keeps the recordings of chunks it did not change, which
        // were found above by the old cut's numbering: find them by the new,
        // and carry over by roots what the old cut alone could find (a
        // deleted template's references).
        let mut carried: Vec<(nest::Home, Vec<NodeId>, bool)> = Vec::new();
        for &home in &recut {
            if let Some(part) = chunks.homes.get(&home) {
                for (marks, is_dirty) in [(dirty.remove(&home), true), (reframe.remove(&home), false)] {
                    for i in marks.into_iter().flatten() {
                        if let Some(c) = part.chunks.get(i) {
                            carried.push((home, c.roots.clone(), is_dirty));
                        }
                    }
                }
            }
            chunks.partition(&store.0, &drawables, home);
        }
        for (home, roots, is_dirty) in carried {
            if let Some(i) = chunks.homes.get(&home).and_then(|p| p.chunks.iter().position(|c| c.roots == roots)) {
                if is_dirty { &mut dirty } else { &mut reframe }.entry(home).or_default().insert(i);
            }
        }
        if !recut.is_empty() {
            let mut again = BTreeSet::new();
            find_changed(&chunks, &store.0, &drawables, &wanted, &changed.nodes, Some(&recut), &mut dirty, &mut reframe, &mut again);
        }
        // Check the complete read set before acknowledging any new version.
        // A changed binding, layout or nested page needs normal reconciliation.
        if !everything && !changed.structure && recut.is_empty()
            && dirty.values().all(BTreeSet::is_empty) && reframe.values().all(BTreeSet::is_empty)
            && !views.is_changed() && !inspector.is_changed() && new_panels.is_empty()
            && chunks.per_panel.values().all(|r| !r.nested_2d && !r.cameras.is_empty()
                && chunk_layers.contains(r.entity) && r.pixels_changed(&embed_images).is_some())
        {
            for (_, mut list, layer) in &mut panel_layers {
                if let Some(view) = views.get(&layer.panel) {
                    list.rebuild(|b| draw_backdrop(b, &store.0, view, clear.0, dpr.0));
                }
            }
            let Chunks { per_panel, pending, .. } = &mut *chunks;
            for entry in per_panel.values_mut() {
                if entry.refresh(&embed_images) == Some(true) {
                    chunk_layers.get_mut(entry.entity).unwrap().2.set_changed();
                    pending.get_mut().unwrap().insert(entry.entity);
                }
            }
            break 'content;
        }
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        crate::vector::probe::count("chunk reconciliation", chunk_layers.iter().len());
        chunks.homes.retain(|h, _| wanted.contains(h));
        let Chunks { homes: chunk_homes, shared, .. } = &mut *chunks;
        for (home, part) in chunk_homes.iter_mut() {
            for (i, chunk) in part.chunks.iter_mut().enumerate() {
                let mut record = chunk.fresh() || everything || dirty.get(home).is_some_and(|d| d.contains(&i));
                if !chunk.runs.is_empty() {
                    // An instance: recorded relative to its own position.
                    if record || reframe.get(home).is_some_and(|d| d.contains(&i)) {
                        let [a, b, c, d, e, f] = cx.world(chunk.roots[0]).as_coeffs();
                        let basis = kurbo::Affine::new([a, b, c, d, 0.0, 0.0]);
                        record |= basis != chunk.basis;
                        chunk.basis = basis;
                        chunk.frame = kurbo::Affine::translate((e, f));
                    }
                    if record && cx.record_instance(chunk, *home, shared) {
                        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
                        crate::vector::probe::count("instance changes", 1);
                        chunk.recorded_at = now;
                    }
                    continue;
                }
                // The frame is the parent's position only: a chunk is
                // recorded with its parent's turn and scale applied, so its
                // coordinates stay composition-sized and a large import's
                // raw ones never meet a large opposite translation in f32.
                // A parent that turned or scaled is recorded again.
                if !chunk.embeds && (record || reframe.get(home).is_some_and(|d| d.contains(&i))) {
                    let w = cx.parent_world(chunk.roots[0]);
                    let [a, b, c, d, e, f] = w.as_coeffs();
                    let basis = kurbo::Affine::new([a, b, c, d, 0.0, 0.0]);
                    record |= basis != chunk.basis;
                    chunk.basis = basis;
                    chunk.frame = kurbo::Affine::translate((e, f));
                }
                if chunk.embeds || !record {
                    continue;
                }
                let into = chunk.frame.inverse();
                #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
                crate::vector::probe::count("plain recordings", 1);
                let rec = Recorded::record(|b| cx.chunk(b, &chunk.roots, into));
                if chunk.recorded.as_deref() != Some(&rec) {
                    chunk.recorded = Some(Arc::new(rec));
                    chunk.recorded_at = now;
                }
            }
        }
        shared.collect();
        // Each panel's layers: its homes' chunks in painter order. An embed
        // chunk is recorded per panel, and only when the panel shows the
        // change.
        let mut want: HashMap<(String, nest::Home, NodeId, u32), (Arc<Recorded>, u32, kurbo::Affine, Entity, Option<u64>)> = HashMap::new();
        let mut per_panel = std::mem::take(&mut chunks.per_panel);
        let mut kept = HashMap::new();
        let mut pixel_wakes = BTreeSet::new();
        let mut tinted = HashMap::new();
        let mut inspected: Vec<(Arc<Recorded>, NodeId, (String, nest::Home, NodeId, u32))> = Vec::new();
        for (entity, mut panel_list, layer) in &mut panel_layers {
            let Some(view) = views.get(&layer.panel) else { continue };
            // Screen-space backdrop precedes every content chunk; it is never
            // raster cached with document geometry or included in exports.
            panel_list.rebuild(|b| draw_backdrop(b, &store.0, view, clear.0, dpr.0));
            let panel_shows = shows(view.composition);
            if !panel_shows {
                skipped += 1;
            }
            let mut sub = 1_u32;
            for home in panel_homes(view) {
                let Some(part) = chunks.homes.get(&home) else { continue };
                for (i, chunk) in part.chunks.iter().enumerate() {
                    let first = chunk.roots[0];
                    let tint = view.observes.is_some() && inspector.0.get(&view.panel).is_none_or(|o| o.tint);
                    // An instance: a layer per run, a static or keyed one
                    // cached under the run's key, which equal instances
                    // share.
                    if !chunk.runs.is_empty() {
                        for (r, run) in chunk.runs.iter().enumerate() {
                            let Some(rec) = run.recorded.clone() else { continue };
                            let key = (view.panel.clone(), home, first, r as u32);
                            if tint {
                                inspected.push((rec.clone(), first, key.clone()));
                            }
                            // A live run is known to change: drawn live,
                            // never grouped with what is baked around it.
                            let cache = run.share.map(|_| if tint { mix(run.key, 1) } else { run.key });
                            want.insert(key, (rec, sub, view.affine() * chunk.frame, entity, cache));
                            sub += 1;
                        }
                        continue;
                    }
                    // A chunk that draws an embed changes with it (a 3D
                    // view's texture), so only the others may be cached.
                    let cache = (!chunk.embeds).then(|| cache_key(home, first, tint));
                    let rec = if chunk.embeds {
                        let key = (view.panel.clone(), first);
                        let mut old = per_panel.remove(&key);
                        // Check image dependencies even when a simultaneous edit
                        // belongs to another home. Nested 2D content can depend
                        // on nodes outside the partition, so keep its broad wake.
                        let refresh = old.as_mut().and_then(|entry| {
                            if everything || changed.structure || recut.contains(&home)
                                || dirty.get(&home).is_some_and(|d| d.contains(&i))
                                || reframe.get(&home).is_some_and(|d| d.contains(&i))
                                || (panel_shows && (entry.nested_2d || entry.cameras.is_empty()))
                            {
                                return None;
                            }
                            entry.refresh(&embed_images)
                        });
                        let entry = if let Some(wake) = refresh {
                            if wake {
                                pixel_wakes.insert(key.clone());
                            }
                            old.unwrap()
                        } else {
                            cx.cameras.clear();
                            cx.nested_2d = false;
                            let into = chunk.frame.inverse();
                            #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
                            crate::vector::probe::count("embed recordings", 1);
                            let rec = Recorded::record(|b| cx.branches(b, &chunk.roots, into, UNCLIPPED, &view.panel, 0, None));
                            let list = match old {
                                Some(old) if *old.list == rec => old.list,
                                _ => Arc::new(rec),
                            };
                            super::chunks::PanelRecording {
                                entity: Entity::PLACEHOLDER, list, cameras: std::mem::take(&mut cx.cameras), nested_2d: cx.nested_2d,
                            }
                        };
                        let list = entry.list.clone();
                        kept.insert(key, entry);
                        list
                    } else {
                        let Some(rec) = chunk.recorded.clone() else { continue };
                        rec
                    };
                    // A render inspector shows each chunk in its own colour.
                    if tint {
                        inspected.push((rec.clone(), first, (view.panel.clone(), home, first, 0)));
                    }
                    want.insert((view.panel.clone(), home, first, 0), (rec, sub, view.affine() * chunk.frame, entity, cache));
                    sub += 1;
                }
            }
        }
        chunks.per_panel = kept;
        for (rec, first, key) in inspected {
            let t = chunks.tinted(&rec, first, &mut tinted);
            if let Some(w) = want.get_mut(&key) {
                w.0 = t;
            }
        }
        chunks.keep_tinted(tinted);
        for (e, layer, mut list, mut vl) in &mut chunk_layers {
            let Some((rec, sub, affine, view, cache)) = want.remove(&(layer.panel.clone(), layer.home, layer.first, layer.run)) else {
                commands.entity(e).despawn();
                continue;
            };
            if layer.run == 0 && let Some(entry) = chunks.per_panel.get_mut(&(layer.panel.clone(), layer.first)) {
                entry.entity = e;
            }
            let mut update = list.set(rec);
            #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
            if update && vl.affine != affine && views.is_changed() {
                crate::vector::probe::count("content and camera", 1);
            }
            if !update && !pixel_wakes.is_empty() && layer.run == 0 && pixel_wakes.remove(&(layer.panel.clone(), layer.first)) {
                list.set_changed();
                update = true;
            }
            if vl.sub != sub || vl.affine != affine || vl.view != Some(view) || vl.cache != cache {
                vl.sub = sub;
                vl.affine = affine;
                vl.view = Some(view);
                vl.cache = cache;
                update = true;
            }
            if update {
                chunks.pending.get_mut().unwrap().insert(e);
            }
        }
        for ((panel, home, first, run), (rec, sub, affine, view, cache)) in want {
            let mut vl = VectorLayer::screen(order::DOCUMENT_2D).in_view(view);
            vl.sub = sub;
            vl.affine = affine;
            vl.cache = cache;
            let entry = chunks.per_panel.get_mut(&(panel.clone(), first));
            let e = commands.spawn((DisplayList::from(rec), vl, ChunkLayer { panel, home, first, run })).id();
            if run == 0 && let Some(entry) = entry { entry.entity = e; }
        }
    }
    // A plane's view: its composition's region, at its density, into its
    // own texture (`planes`), lit nodes outlined.
    cx.highlights = Some(&highlights);
    for (mut plane_list, layer, vview, capture) in &mut plane_layers {
        cx.highlights = if capture { None } else { Some(&highlights) };
        if !capture && !planes_only && !shows(Some(layer.source)) {
            skipped += 1;
            continue;
        }
        let roots: Vec<NodeId> = doc.children(layer.source).to_vec();
        let key = format!("plane/{}", layer.embed);
        let clip = kurbo::Rect::new(0.0, 0.0, vview.size.x as f64, vview.size.y as f64);
        plane_list.rebuild(|b| {
            b.clipped(kurbo::Affine::IDENTITY, clip, |b| cx.walk(b, &roots, layer.affine(), clip, &key, 0));
        });
    }
    let drawn = cx.drawn;
    // A frame that rebuilt nothing leaves the last count standing.
    if drawn > 0 || skipped == 0 {
        crate::perf::set_drawn(drawn as u32);
    }

    let mut ids: Vec<String> = changed.nodes.iter().take(LOG_IDS).map(|id| id.to_string()).collect();
    if changed.nodes.len() > LOG_IDS {
        ids.push(format!("+{} more", changed.nodes.len() - LOG_IDS));
    }
    let damage = damage.map(|r| format!("{:.0},{:.0}–{:.0},{:.0}", r.x0, r.y0, r.x1, r.y1)).unwrap_or_else(|| "none".into());
    if drawn == 0 && skipped > 0 {
        // Only views that show none of it: nothing rebuilt, nothing to say.
        return;
    }
    // One line per rebuilt frame: DEBUG on the `iron_debug` target, shown by
    // `?bevy=debuglog` (web) or RUST_LOG=info,iron_debug=debug (native).
    debug!(
        target: "iron_debug",
        "redraw ({reason}{}): {} of {drawn} nodes changed [{}]; damage {damage}",
        if changed.structure { ", structure" } else { "" },
        changed.nodes.len(),
        ids.join(" "),
    );
}

/// One rebuild's walk: draws a composition's nodes in painter order and
/// recurses into 2D embeds through their placement, clipped to their region.
struct Draw<'a> {
    store: &'a iron_document::Store,
    embed_images: &'a super::EmbedImages,
    cameras: Vec<(String, Option<super::EmbedImage>)>,
    nested_2d: bool,
    raster_images: &'a super::raster_images::RasterImages,
    doc: Tree<'a>,
    drawables: &'a super::Drawables,
    /// Set for plane views only; panels leave feedback to the overlay.
    highlights: Option<&'a Highlights>,
    spatial: &'a SpatialScene,
    drawn: usize,
    /// While an instance's runs record: the instance and its turn and scale.
    /// Its parts are then placed relative to it, from the template's own
    /// local transforms, so equal instances record equal lists wherever they
    /// are.
    relative: Option<(NodeId, kurbo::Affine)>,
}

impl Draw<'_> {
    fn walk(&mut self, b: &mut crate::vector::DisplayListBuilder<'_>, roots: &[NodeId], base: kurbo::Affine, clip: kurbo::Rect, key: &str, depth: u32) {
        // Expand in device space for antialiasing, then conservatively map the
        // clip AABB back through the view/occurrence affine. Exact clips remain
        // in the display list, so rotation cannot expose extra pixels.
        let visible = base.inverse().transform_rect_bbox(clip.inflate(2.0, 2.0));
        let candidates = if self.spatial.enabled {
            self.spatial.candidates(roots, None, visible)
        } else { nest::preorder(self.doc, roots) };
        // Preserve the spatial query, then restore ancestor scopes around its
        // painter-ordered leaves. A group composites once, not once per leaf.
        let mut allowed = std::collections::BTreeSet::new();
        for id in candidates {
            let mut at = Some(id);
            while let Some(n) = at {
                if !allowed.insert(n) { break; }
                at = self.doc.live(n).and_then(|n| n.parent);
            }
        }
        self.branches(b, roots, base, clip, key, depth, Some(&allowed));
    }

    fn number(&self, id: NodeId, leaf: &str, fallback: f64) -> f64 {
        self.store.resolved(id, leaf.parse().expect("declared leaf")).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(fallback)
    }

    /// Draw a chunk's roots under the clips of the groups above them: a
    /// clipped group split around a hot node (`chunks`) clips each piece
    /// as it clipped them together.
    fn chunk(&mut self, b: &mut crate::vector::DisplayListBuilder<'_>, roots: &[NodeId], base: kurbo::Affine) {
        let mut clips = Vec::new();
        let mut at = roots.first().and_then(|&r| self.doc.live(r)).and_then(|n| n.parent);
        while let Some(p) = at {
            let Some(node) = self.doc.live(p) else { break };
            if node.ty.name() == "composition" {
                break;
            }
            if let Some(frame) = iron_document::appearance::ClipFrame::read(self.store, p) {
                clips.push((p, frame));
            }
            at = node.parent;
        }
        clips.reverse();
        self.under_clips(b, &clips, roots, base);
    }

    fn under_clips(&mut self, b: &mut crate::vector::DisplayListBuilder<'_>, clips: &[(NodeId, iron_document::appearance::ClipFrame)], roots: &[NodeId], base: kurbo::Affine) {
        let Some(((group, frame), rest)) = clips.split_first() else {
            self.branches(b, roots, base, UNCLIPPED, "", 0, None);
            return;
        };
        let affine = base * self.world(*group);
        b.clipped(affine, clip_shape(frame), |b| self.under_clips(b, rest, roots, base));
    }

    /// Draw `roots` with their subtrees in painter order: every node, or
    /// only those in `allowed` (a view's culled set).
    fn branches(&mut self, b: &mut crate::vector::DisplayListBuilder<'_>, roots: &[NodeId], base: kurbo::Affine, clip: kurbo::Rect, key: &str, depth: u32, allowed: Option<&BTreeSet<NodeId>>) {
        for (i, &id) in roots.iter().enumerate() {
            if allowed.is_some_and(|a| !a.contains(&id)) { continue; }
            if self.is_mask(id) {
                // Use as mask: the siblings after it, drawn in a layer of
                // their own, then the mask composited onto them by its alpha
                // (DestIn), so they show only where it is opaque.
                let rest = &roots[i + 1..];
                b.blended(peniko::BlendMode::default(), |b| {
                    self.branches(b, rest, base, clip, key, depth, allowed);
                    b.blended(peniko::BlendMode::new(peniko::Mix::Normal, peniko::Compose::DestIn), |b| self.branch(b, id, base, clip, key, depth, allowed));
                });
                return;
            }
            self.branch(b, id, base, clip, key, depth, allowed);
        }
    }

    /// Whether `id` is used as a mask (the `mask` facet).
    fn is_mask(&self, id: NodeId) -> bool {
        self.doc.facet(id, iron_document::FacetKind::Mask).is_some()
            && self.store.resolved(id, "mask.enabled".parse().expect("declared leaf")).and_then(|v| v.as_bool()).unwrap_or(true)
    }

    /// One node with its subtree, under its opacity, clip frame and blur.
    fn branch(&mut self, b: &mut crate::vector::DisplayListBuilder<'_>, id: NodeId, base: kurbo::Affine, clip: kurbo::Rect, key: &str, depth: u32, allowed: Option<&BTreeSet<NodeId>>) {
        let opacity = self.number(id, "appearance.opacity", 1.0).clamp(0.0, 1.0) as f32;
        let frame = iron_document::appearance::ClipFrame::read(self.store, id);
        let blur = if self.doc.facet(id, iron_document::FacetKind::Blur).is_some() { self.number(id, "blur.radius", 0.0).max(0.0) } else { 0.0 };
        b.opacity(opacity, clip, |b| {
            let blur_space = if blur > 0.0 { base * self.world(id) } else { base };
            b.blurred(blur_space, blur, |b| {
                if let Some(frame) = frame {
                    let rect = kurbo::Rect::new(0.0, 0.0, frame.w, frame.h);
                    let placement = self.world(id);
                    let affine = base * placement;
                    let inner_clip = clip.intersect(affine.transform_rect_bbox(rect));
                    b.clipped(affine, clip_shape(&frame), |b| self.content(b, id, base, inner_clip, key, depth, allowed));
                } else {
                    self.content(b, id, base, clip, key, depth, allowed);
                }
            });
        });
    }

    fn content(&mut self, b: &mut crate::vector::DisplayListBuilder<'_>, id: NodeId, base: kurbo::Affine, clip: kurbo::Rect, key: &str, depth: u32, allowed: Option<&BTreeSet<NodeId>>) {
            // A reference: its definition's template, in place, placed
            // through it (instance-cache.md phase D).
            if let Some(template) = nest::reference(self.doc, id) {
                if depth >= nest::MAX_DEPTH {
                    return;
                }
                let outer = self.relative;
                self.relative = Some((template, self.world(id)));
                let kids: Vec<NodeId> = self.doc.children(template).to_vec();
                self.branches(b, &kids, base, clip, key, depth + 1, None);
                self.relative = outer;
                return;
            }
            if nest::is_embed(self.doc, id) {
                if depth >= nest::MAX_DEPTH {
                    return;
                }
                let key = format!("{key}/{id}");
                if let Some(e) = nest::embed_2d(self.store, self.spatial, id) {
                    self.nested_2d = true;
                    let inner = base * e.placement;
                    let kids: Vec<NodeId> = self.doc.children(e.source).to_vec();
                    let inner_clip = clip.intersect(inner.transform_rect_bbox(e.region));
                    b.clipped(inner, e.region, |b| self.walk(b, &kids, inner, inner_clip, &key, depth + 1));
                } else if let Some((_, _, w, h)) = nest::embed_3d(self.store, id) {
                    // The 3D view: its camera's texture (`EmbedImages`), drawn
                    // in painter order under the embed's whole transform, so
                    // it rotates, scales and clips like the 2D around it.
                    let placement = self.world(id);
                    let image = self.embed_images.0.get(&key);
                    self.cameras.push((key, image.cloned()));
                    if let Some(img) = image {
                        let to_embed = kurbo::Affine::scale_non_uniform(w / img.size.x.max(1) as f64, h / img.size.y.max(1) as f64);
                        b.texture(base * placement * to_embed, img.image.clone(), img.size, img.version, crate::vector::TextureKind::OpaqueCamera);
                    }
                    let frame = kurbo::Rect::new(0.0, 0.0, w, h);
                    let lit = self.lit(id).is_some();
                    let c = if lit { [0.1, 0.4, 1.0, 1.0] } else { [0.55, 0.57, 0.62, 1.0] };
                    b.stroke(base * placement, kurbo::Stroke::new(1.0), peniko::Color::new(c), frame);
                }
                return;
            }
            self.node(b, id, base);
            self.branches(b, &self.doc.children(id), base, clip, key, depth, allowed);
    }

    /// A node's placement in its composition's space (`nest::world_2d`), or
    /// inside an instance being recorded, relative to the instance.
    fn world(&self, id: NodeId) -> kurbo::Affine {
        if let Some((root, basis)) = self.relative {
            let read = |l: iron_document::Leaf| self.store.resolved(l.node, l.path);
            let mut chain = Vec::new();
            let mut at = Some(id);
            while let Some(n) = at.filter(|&n| n != root) {
                chain.push(n);
                at = self.doc.live(n).and_then(|x| x.parent);
            }
            if at == Some(root) {
                return chain.iter().rev().fold(basis, |acc, &n| acc * kurbo::Affine::new(iron_document::geom::local_affine(self.doc, &read, n).0));
            }
        }
        nest::world_2d(self.store, self.spatial, id)
    }

    /// Record an instance chunk's runs, relative to it. A static or keyed
    /// run shares the recording of every equal instance: its analysis key
    /// and the instance's turn and scale say which instances may be equal,
    /// and among those, each distinct recording is a variant with a layer
    /// key of its own ([`super::chunks::Shared`]), so one key always means
    /// one content, whatever the analysis missed (a font that loaded since).
    /// Returns whether any run's recording changed.
    fn record_instance(&mut self, chunk: &mut super::chunks::Chunk, home: nest::Home, shared: &mut super::chunks::Shared) -> bool {
        // The classes can change without a re-cut (an input wired or
        // unwired), so the runs are worked out again.
        if let Some(runs) = super::chunks::instance_runs(self.store, chunk.roots[0]) {
            let same = runs.len() == chunk.runs.len() && runs.iter().zip(&chunk.runs).all(|(a, b)| a.parts == b.parts && a.share == b.share);
            if !same {
                chunk.runs = runs;
            }
        }
        let into = kurbo::Affine::IDENTITY;
        let [a, b, c, d, ..] = chunk.basis.as_coeffs();
        let basis = mix(mix(a.to_bits(), b.to_bits()), mix(c.to_bits(), d.to_bits()));
        let mut changed = false;
        for (r, run) in chunk.runs.iter_mut().enumerate() {
            self.relative = Some((run.root, chunk.basis));
            let rec = Recorded::record(|bl| {
                for (&p, &whole) in run.parts.iter().zip(&run.whole) {
                    if whole {
                        self.branches(bl, &[p], into, UNCLIPPED, "", 0, None);
                    } else {
                        // A part that draws itself keeps its own opacity, as
                        // `branches` gives every node outside an instance.
                        let opacity = self.number(p, "appearance.opacity", 1.0).clamp(0.0, 1.0) as f32;
                        bl.opacity(opacity, UNCLIPPED, |bl| self.node(bl, p, into));
                    }
                }
            });
            let own = mix(cache_key(home, chunk.roots[0], false), r as u64);
            let (key, arc) = match run.share.map(|s| mix(s, basis)) {
                Some(k) => shared.find_or_add(k, rec),
                None => match &run.recorded {
                    Some(have) if run.key == own && **have == rec => (own, have.clone()),
                    _ => (own, Arc::new(rec)),
                },
            };
            if run.key != key || run.recorded.as_ref().is_none_or(|have| !Arc::ptr_eq(have, &arc)) {
                changed = true;
            }
            run.key = key;
            run.recorded = Some(arc);
        }
        self.relative = None;
        changed
    }

    /// The placement of the parent a chunk starting at `root` hangs from,
    /// in its composition: identity for a composition's own children.
    fn parent_world(&self, root: NodeId) -> kurbo::Affine {
        let Some(parent) = self.doc.live(root).and_then(|n| n.parent) else { return kurbo::Affine::IDENTITY };
        if self.doc.live(parent).is_none_or(|p| p.ty.name() == "composition") {
            return kurbo::Affine::IDENTITY;
        }
        let w = self.world(parent);
        if w.as_coeffs().iter().all(|c| c.is_finite()) { w } else { kurbo::Affine::IDENTITY }
    }

    fn node(&mut self, b: &mut crate::vector::DisplayListBuilder<'_>, id: NodeId, base: kurbo::Affine) {
        let Some(d) = self.drawables.0.get(&id) else { return };
        self.drawn += 1;
        // Node-local placement; `base` adds the panel offset and any embeds
        // only at emit time, so bounds stay in the node's composition space.
        let local = self.world(id);
        let affine = base * local;
        // A raster is its image, one texel a cell, stretched over its box.
        if let Some(img) = self.raster_images.0.get(&id)
            && let Shape2d::Rect { w, h, .. } = d.shape
        {
            let to_box = kurbo::Affine::scale_non_uniform(w as f64 / img.size.x.max(1) as f64, h as f64 / img.size.y.max(1) as f64);
            b.texture(affine * to_box, img.image.clone(), img.size, img.version, crate::vector::TextureKind::Raster);
            return;
        }
        let shape = nest::draw_shape(&d.shape);
        // What fill, stroke and shadow paint: the shape, or a text's glyphs
        // (its `shape` is its box, which only picking and outlines use).
        let painted = match &d.shape {
            Shape2d::Text { glyphs, .. } => glyphs.clone().into(),
            _ => shape.clone(),
        };
        if let Shape2d::Table { decor, .. } = &d.shape {
            // Under its cells: its background, its bands, then its lines
            // (layout-and-tables.md §3.2), butt-capped so hairlines meet.
            if let Some(brush) = self.fill_brush(id, d, &shape) {
                b.fill(affine, brush, shape.clone());
            }
            for (rect, c) in &decor.bands {
                b.fill(affine, peniko::Color::new(*c), *rect);
            }
            for (line, width, c) in &decor.lines {
                let style = kurbo::Stroke::new(*width).with_caps(kurbo::Cap::Butt);
                b.stroke(affine, style, peniko::Color::new(*c), *line);
            }
            return;
        }
        if let Shape2d::Slider { w, h, t } = d.shape.clone() {
            // Shared geometry also supplies export and the overflowing thumb hit.
            let (w, h, t) = (w as f64, h as f64, t as f64);
            let color = |leaf: &str| peniko::Color::new(self.store.resolved(id, leaf.parse().unwrap()).and_then(|v| v.as_color()).unwrap_or([0.0; 4]));
            b.fill(affine, color("slider.track_color"), iron_document::slider::track(w, h));
            if t > 0.0 {
                b.fill(affine, color("slider.color"), iron_document::slider::track(w * t, h));
            }
            b.fill(affine, color("slider.thumb_color"), iron_document::slider::thumb(w, h, t));
            b.stroke(affine, kurbo::Stroke::new(0.75), color("slider.track_color"), iron_document::slider::thumb(w, h, t));
        } else {
            // A path fills its closed contours by its rule; an open contour
            // has no inside.
            let paint = |b: &mut crate::vector::DisplayListBuilder<'_>| {
                // Text paints its own pieces: outline glyphs in the node's
                // fill or a run's colour (and the node's stroke), colour
                // glyphs in their own colours.
                if let Shape2d::Text { paints, offset, .. } = &d.shape {
                    let at = affine * kurbo::Affine::translate((offset[0] as f64, offset[1] as f64));
                    let node_brush = self.fill_brush(id, d, &shape);
                    let node_color = d.fill.unwrap_or([0.0, 0.0, 0.0, 1.0]);
                    for p in paints.iter() {
                        match p {
                            iron_text::TextPaint::Fill { color, path } => {
                                let path: crate::vector::Shape = path.clone().into();
                                let brush = match color {
                                    Some(c) => Some(peniko::Color::new(*c).into()),
                                    None => node_brush.clone(),
                                };
                                if let Some(brush) = brush {
                                    b.fill(at, brush, path.clone());
                                }
                                if let Some((c, style)) = &d.stroke {
                                    b.stroke(at, style.clone(), peniko::Color::new(*c), path);
                                }
                            }
                            iron_text::TextPaint::Color { transform, ops, foreground } => {
                                color_glyph(b, at * *transform, &mut ops.iter(), foreground.unwrap_or(node_color));
                            }
                        }
                    }
                    return;
                }
                if let Some(brush) = self.fill_brush(id, d, &shape) {
                    match &d.shape {
                        Shape2d::Path { fill: Some(f), even_odd, .. } => {
                            let rule = if *even_odd { peniko::Fill::EvenOdd } else { peniko::Fill::NonZero };
                            b.fill_with_rule(affine, brush, rule, f.clone());
                        }
                        Shape2d::Series(_) | Shape2d::Path { fill: None, .. } => {}
                        _ => b.fill(affine, brush, painted.clone()),
                    }
                }
                if let Some((c, style)) = &d.stroke {
                    b.stroke(affine, style.clone(), peniko::Color::new(*c), painted.clone());
                }
            };
            match d.shadow.filter(|s| s.color[3] > 0.0) {
                None => paint(b),
                Some(s) => {
                    // The offset is in the parent's space, so the shadow
                    // stays below a rotated shape, as in Figma.
                    let parent = self.doc.live(id).and_then(|n| n.parent).map(|p| self.world(p)).unwrap_or(kurbo::Affine::IDENTITY);
                    let offset = kurbo::Vec2::new(s.dx as f64, s.dy as f64);
                    let color = peniko::Color::new(s.color);
                    let std_dev = s.std_dev as f64;
                    // Plain and evenly rounded rectangles can describe their
                    // shadow with a single blurred shape. Other shadows
                    // use the painted group's alpha as their source.
                    let analytic = match &painted {
                        crate::vector::Shape::Rect(r) => Some((*r, 0.0)),
                        crate::vector::Shape::RoundedRect(r) => r.radii().as_single_radius().map(|radius| (r.rect(), radius)),
                        _ => None,
                    };
                    match analytic {
                        Some((rect, radius)) => {
                            let shifted = base * parent * kurbo::Affine::translate(offset) * parent.inverse() * local;
                            b.blurred_rect(shifted, color, rect, radius, std_dev);
                            paint(b);
                        }
                        None => {
                            let in_parent = parent.inverse() * local;
                            let pad = d.stroke.as_ref().map_or(0.0, |(_, st)| st.width);
                            let own = in_parent.transform_rect_bbox(painted.bounding_box().union(shape.bounding_box()).inflate(pad, pad));
                            let blur = 3.0 * std_dev;
                            let bounds = own.union((own + offset).inflate(blur, blur));
                            b.shadowed(base * parent, color, offset, std_dev, bounds, paint);
                        }
                    }
                }
            }
        }
        if let Some(c) = self.lit(id) {
            b.stroke(affine, kurbo::Stroke::new(2.0), peniko::Color::new(c), shape.clone());
        }
    }

    fn fill_brush(&self, id: NodeId, d: &Doc2d, shape: &crate::vector::Shape) -> Option<crate::vector::Brush> {
        let color = |leaf: &str| self.store.resolved(id, leaf.parse().unwrap()).and_then(|v| v.as_color());
        let Some(mut start) = color("gradient.start") else { return d.fill.map(|c| peniko::Color::new(c).into()); };
        let mut end = color("gradient.end").unwrap_or(start);
        let opacity = self.number(id, "fill.opacity", 1.0).clamp(0.0, 1.0) as f32;
        start[3] *= opacity;
        end[3] *= opacity;
        let bounds = shape.bounding_box();
        let point = |x, y| kurbo::Point::new(bounds.x0 + bounds.width() * x, bounds.y0 + bounds.height() * y);
        let p0 = point(self.number(id, "gradient.x0", 0.0), self.number(id, "gradient.y0", 0.0));
        let p1 = point(self.number(id, "gradient.x1", 1.0), self.number(id, "gradient.y1", 1.0));
        let radial = self.store.resolved(id, "gradient.kind".parse().unwrap()).and_then(|v| v.as_str().map(str::to_owned)).as_deref() == Some("radial");
        let gradient = if radial { peniko::Gradient::new_radial(p0, p0.distance(p1).max(0.001) as f32) }
            else { peniko::Gradient::new_linear(p0, if p0 == p1 { p1 + kurbo::Vec2::new(0.001, 0.0) } else { p1 }) };
        Some(gradient.with_stops([peniko::Color::new(start), peniko::Color::new(end)]).into())
    }

    /// The outline colour of a lit node on a plane, if it is lit there.
    fn lit(&self, id: NodeId) -> Option<[f32; 4]> {
        match self.highlights?.covers(self.doc, id) {
            (true, _) => Some(LIT_SELECTED),
            (_, true) => Some(LIT_HOVERED),
            _ => None,
        }
    }
}

/// Replay a colour glyph's ops (`iron_text::ColorOp`), placed by `at`,
/// until the op that closes the current scope: a clip nests what follows
/// up to its `PopClip`, a layer up to its `PopLayer`.
fn color_glyph<'a>(b: &mut crate::vector::DisplayListBuilder<'_>, at: kurbo::Affine, ops: &mut impl Iterator<Item = &'a iron_text::ColorOp>, foreground: [f32; 4]) {
    use iron_text::{ColorFill, ColorOp};
    while let Some(op) = ops.next() {
        match op {
            ColorOp::PushClip { transform, path } => {
                b.clipped(at * *transform, path.clone(), |b| color_glyph(b, at, ops, foreground));
            }
            ColorOp::PushLayer(mode) => b.blended(*mode, |b| color_glyph(b, at, ops, foreground)),
            ColorOp::PopClip | ColorOp::PopLayer => return,
            ColorOp::Fill { transform, path, fill } => {
                let brush: crate::vector::Brush = match fill {
                    ColorFill::Solid(c) => peniko::Color::new(*c).into(),
                    ColorFill::Foreground(a) => peniko::Color::new([foreground[0], foreground[1], foreground[2], foreground[3] * a]).into(),
                    ColorFill::Gradient(g) => g.clone().into(),
                };
                b.fill(at * *transform, brush, path.clone());
            }
        }
    }
}

/// Outline colours of selected and hovered leaves, shared with the overlay.
pub const LIT_SELECTED: [f32; 4] = [0.1, 0.4, 1.0, 1.0];
pub const LIT_HOVERED: [f32; 4] = [0.1, 0.4, 1.0, 0.5];


