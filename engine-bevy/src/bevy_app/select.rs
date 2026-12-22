//! The select tool (roadmap stage E): Figma's selection, drag and transform
//! semantics over the document's compositions (plans/specs/select-tool.md).
//!
//! Every hit carries its *chain*: the nodes from the panel composition's top
//! level down to the hit node, through groups and embeds. A click selects
//! one node along it: the outermost one whose container is not *open*. A
//! container is open while something inside it is selected (so a sibling of
//! the selection is one click away), and a top-level embed is always open,
//! like a top-level frame in Figma: its contents select directly and its
//! background selects the embed. Cmd/Ctrl-click selects the hit node itself;
//! a double-click enters one level; Shift adds or removes.
//!
//! Pressing a selected node, or inside the selection's box, drags the whole
//! selection through `Store::begin_drag`. The box's corners and edges resize
//! (Shift keeps the aspect, Alt resizes about the centre), just outside a
//! corner rotates (Shift snaps to 15°). Every gesture previews through the
//! store and closes as one transaction; none of the box is document state.
//!
//! Gestures this tool does not draw a box for keep their own paths in
//! `interaction`: dragging meshes in 3D, content on planes in 3D, sliders.

use iron_document::Tree;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use iron_document::composition::{self, Dims};
use iron_document::contexts::{Field, Resolver};
use iron_document::copy::{self, Fragment};
use iron_document::interaction;
use iron_document::{Actor, DragHandle, DragMode, GestureId, GestureStatus, Handle, LeafPath, NodeId, Op, Store, TransactionInput, Value};
use bevy::ecs::system::SystemParam;
use kurbo::{Affine, ParamCurve as _, Point, Rect, Shape as _};

use crate::bevy_app::manipulate::{self, DragCameras, Gizmo3d, Manip};
use crate::document_bridge::{DocumentPanelLayer, DocumentStore, GestureRequest, GestureRequests, NodeMap, PanelView, PanelViews, PendingTransactions, Shape2d, nest};
use crate::vector::{DisplayList, DisplayListRebuild, Overlay, VectorLayer, VectorView, order};

pub(crate) mod crop;
pub(crate) mod peers;

/// A node as reached in one panel: the chain from the panel composition's
/// top level down to it, through every group and embed on the way.
#[derive(Clone, Debug, PartialEq)]
pub struct Reach {
    pub panel: String,
    pub chain: Vec<NodeId>,
}

impl Reach {
    pub fn node(&self) -> NodeId {
        *self.chain.last().expect("a chain is never empty")
    }
}

/// Modifier keys as the shell last reported them (bits below): the browser
/// knows Alt and Cmd, which never arrive as keys.
#[derive(Resource, Default)]
pub struct ShellModifiers(pub u8);

pub const MOD_SHIFT: u8 = 1;
pub const MOD_CTRL: u8 = 2;
pub const MOD_ALT: u8 = 4;
pub const MOD_META: u8 = 8;

/// What the shell's keys and the menus ask of the tools, in order: named
/// keys with their modifier bits (Escape, Enter, Tab, arrows,
/// Delete/Backspace), tool picks (`tool:pen`), chords not yet routed
/// (`chord:mod+alt+g`, `view_focus::route_tool_keys`), command ids
/// (`wrap`, `undo`; iron_document `commands.rs`) and a right-click (`menu`).
#[derive(Resource, Default)]
pub struct ToolKeys(pub Vec<(String, u8)>);

/// Clipboard traffic (plans/specs/clipboard-and-assets.md). The system
/// clipboard belongs to the shell: Cmd+C answers it with the fragment's
/// text (`send_clipboard_from_worker`), and a paste event hands text back
/// here. Nothing is kept on this side but the last cut.
#[derive(Resource, Default)]
pub struct Clipboard {
    /// Text from paste events, placed on the next frame: an Iron fragment,
    /// or SVG to import; with a window point for Paste here.
    pub pastes: Vec<(String, Option<Vec2>)>,
    /// SVG already imported (`document_import_svg`), placed like a paste.
    pub imports: Vec<Fragment>,
    /// The last cut's text, until it is pasted once: that first paste moves
    /// what was cut (figures relink to their entities); later ones copy.
    cut: Option<String>,
}

/// Which tool the pointer drives (Figma's keys: V select, P pen, R
/// rectangle, O ellipse).
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActiveTool {
    #[default]
    Select,
    Pen,
    Rect,
    Ellipse,
    /// Making text, or editing it (`text_tool`).
    Text,
    /// Placing a port on a component's main, or an empty (`author_tool`).
    Port,
    Empty,
    /// Placing a table (`author_tool`; layout-and-tables.md §5.1).
    Table,
    /// Wiring pins together (`schematic_tool`; schematic.md §4).
    Wire,
    /// Placing a part, by its key in the parts library (`schematic_tool`).
    Place(&'static str),
}

impl ActiveTool {
    /// Its id in palettes and keymaps (`place:resistor`).
    pub fn name(self) -> String {
        match self {
            ActiveTool::Select => "select".into(),
            ActiveTool::Pen => "pen".into(),
            ActiveTool::Rect => "rect".into(),
            ActiveTool::Ellipse => "ellipse".into(),
            ActiveTool::Text => "text".into(),
            ActiveTool::Port => "port".into(),
            ActiveTool::Empty => "empty".into(),
            ActiveTool::Table => "table".into(),
            ActiveTool::Wire => "wire".into(),
            ActiveTool::Place(key) => format!("place:{key}"),
        }
    }
}

use crate::bevy_app::tolerances::DOUBLE_CLICK;
/// Grip sizes, CSS px (times [`crate::Dpr`] for window px), Figma's: a
/// corner's reach, an edge's, and how far outside a corner rotation reaches.
/// The drawn corner grip is the view's `chrome.grip`.
const CORNER_HIT: f64 = 8.0;
const EDGE_HIT: f64 = 5.0;
const ROTATE_HIT: f64 = 24.0;
/// A part's own handle (`chrome.handle="dot"`), diameter, CSS px; and how
/// many of a lit container's children are looked at for one.
const PART_DOT: f64 = 8.0;
const PART_SCAN: usize = 64;
/// A path point's drawn circle and a Bézier handle's end diamond, as
/// diameters, CSS px.
const POINT: f64 = 7.0;
const HANDLE_END: f64 = 7.0;
/// How near (CSS px) a press must land to a path's point or handle end.
const POINT_HIT: f64 = 7.0;
/// A selected edge's stroke while editing a path's points, CSS px.
const EDGE_WIDTH: f64 = 2.0;
/// CSS px from a control within which its name tag appears.
const EMPTY_NEAR: f64 = 52.0;

/// CSS px from a port's anchor within which it is hot, and within which a
/// dragged port snaps onto another (component-model.md §4.3).
const PORT_HIT: f64 = 9.0;
const PORT_SNAP: f64 = 24.0;
/// A port's own highlight: a teal ring, apart from the selection's blue.
const PORT_LIT: [f32; 4] = [0.05, 0.72, 0.58, 1.0];

/// Rotation snap with Shift.
const SNAP: f64 = std::f64::consts::PI / 12.0;

const BLUE: [f32; 4] = [0.05, 0.6, 1.0, 1.0];
/// Snap guides: Figma's red.
const SNAP_RED: [f32; 4] = [0.95, 0.28, 0.13, 1.0];
/// A component's own frame (component-authoring.md §0): a main solid violet,
/// an instance a lighter one; parts inside either keep the blue.
const MAIN_VIOLET: [f32; 4] = [0.49, 0.30, 1.0, 1.0];
const INSTANCE_VIOLET: [f32; 4] = [0.66, 0.55, 1.0, 1.0];

/// Whether `id` is a component main (`Some(true)`) or an instance's picture
/// (`Some(false)`), with the name its chip shows.
fn component_of(doc: Tree<'_>, id: NodeId) -> Option<(bool, String)> {
    if doc.live(id).map(|n| n.ty.name()) != Some("use") {
        return None;
    }
    let name = |n: NodeId| doc.get::<iron_document::facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
    if let Some(def) = iron_document::expand::main_definition(doc, id) {
        return Some((true, name(def).or_else(|| name(id)).unwrap_or_else(|| "component".into())));
    }
    let entity = iron_document::expand::use_entity(doc, id)?;
    let def = iron_document::expand::linked_definition(doc, entity)?;
    // An instance is tagged with its own name ("card 2"), as Layers lists it.
    Some((false, name(entity).or_else(|| name(id)).or_else(|| name(def)).unwrap_or_else(|| "component".into())))
}

fn component_tint(doc: Tree<'_>, id: NodeId) -> Option<peniko::Color> {
    component_of(doc, id).map(|(main, _)| peniko::Color::new(if main { MAIN_VIOLET } else { INSTANCE_VIOLET }))
}

/// A short label as a filled outline, `size` px high, and its width.
fn label_outline(text: &str, size: f32) -> Option<(kurbo::BezPath, f64)> {
    let style = iron_text::TextStyle { size, weight: 550.0, ..iron_text::TextStyle::default() };
    let l = iron_text::engine().layout(text, &style, &[], None);
    (!l.outline.elements().is_empty()).then(|| ((*l.outline).clone(), l.width))
}

/// A component's chip above its box (Figma's main and instance labels): a
/// violet tab holding the main's four diamonds or the instance's hollow
/// one, and the name. `at` is the box's top-left, window px.
/// The auto-keyframe frame: an inset border round the view and a chip at
/// its top left naming the mode.
fn draw_autokey(b: &mut crate::vector::DisplayListBuilder<'_>, rect: Rect, k: f64) {
    let red = peniko::Color::new(AUTOKEY_RED);
    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(3.0 * k), red, rect.inset(-1.5 * k).to_path(0.1));
    let size = 11.0 * k;
    let pad = 5.0 * k;
    let (text, w) = label_outline("Auto-keyframe", size as f32).unwrap_or_default();
    let h = size + 2.0 * pad;
    let chip = Rect::new(rect.x0 + 8.0 * k, rect.y0 + 8.0 * k, rect.x0 + 8.0 * k + w + 2.0 * pad, rect.y0 + 8.0 * k + h);
    b.fill(Affine::IDENTITY, red, kurbo::RoundedRect::from_rect(chip, 4.0 * k));
    // The outline's origin is the text's top-left.
    b.fill(Affine::translate((chip.x0 + pad, chip.y0 + pad)), peniko::Color::new([1.0, 1.0, 1.0, 1.0]), text);
}

/// Auto-keyframe's colour, After Effects' record red.
const AUTOKEY_RED: [f32; 4] = [0.9, 0.24, 0.22, 1.0];

fn draw_chip(b: &mut crate::vector::DisplayListBuilder<'_>, at: Point, main: bool, name: &str, k: f64) {
    let size = 11.0 * k;
    let pad = 4.0 * k;
    let icon = 9.0 * k;
    let (text, w) = label_outline(name, size as f32).unwrap_or_default();
    let h = size + 2.0 * pad;
    let r = Rect::new(at.x, at.y - h - 2.0 * k, at.x + pad * 3.0 + icon + w, at.y - 2.0 * k);
    let chip = kurbo::RoundedRect::from_rect(r, 3.0 * k);
    let tint = peniko::Color::new(if main { MAIN_VIOLET } else { INSTANCE_VIOLET });
    let white = peniko::Color::new([1.0, 1.0, 1.0, 1.0]);
    b.fill(Affine::IDENTITY, tint, chip);
    let c = Point::new(r.x0 + pad + icon * 0.5, r.y0 + h * 0.5);
    let diamond = |c: Point, r: f64| {
        let mut p = kurbo::BezPath::new();
        p.move_to((c.x, c.y - r));
        p.line_to((c.x + r, c.y));
        p.line_to((c.x, c.y + r));
        p.line_to((c.x - r, c.y));
        p.close_path();
        p
    };
    if main {
        let r = icon * 0.22;
        for (dx, dy) in [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)] {
            b.fill(Affine::IDENTITY, white, diamond(Point::new(c.x + dx * r * 1.1, c.y + dy * r * 1.1), r));
        }
    } else {
        b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.2 * k), white, diamond(c, icon * 0.45));
    }
    // The outline's origin is the text's top-left.
    b.fill(Affine::translate((r.x0 + pad * 2.0 + icon, r.y0 + pad)), white, text);
}
/// A Bézier handle's arm, Figma's grey.
const HANDLE_ARM: [f32; 4] = [0.7, 0.7, 0.7, 1.0];
/// The outline of a path being edited, Figma's grey.
const EDIT_OUTLINE: [f32; 4] = [0.6, 0.6, 0.6, 1.0];

/// A square standing on its corner, `r` from centre to each tip.
fn diamond(c: Point, r: f64) -> kurbo::BezPath {
    let mut d = kurbo::BezPath::new();
    d.move_to((c.x, c.y - r));
    d.line_to((c.x + r, c.y));
    d.line_to((c.x, c.y + r));
    d.line_to((c.x - r, c.y));
    d.close_path();
    d
}

/// Composition-space boxes and grip eligibility shared by drawing and cursor
/// testing. View pan/zoom is applied at use time, never baked into these boxes.
/// This conservative bridge-generation cache is a stopgap until bounds have
/// their own per-subtree revisions (roadmap H).
#[derive(Resource, Default)]
pub struct SelectionGeometryCache {
    selection: HashMap<String, CachedSelection>,
    /// Whether each panel's selection can be resized, by the document
    /// version it was worked out at: it reads which leaves are bound, never
    /// where they are, so a drag's previews keep it. Working it out walks
    /// every leaf of a selected group, tens of ms for a large import.
    resizable: HashMap<String, (iron_document::Version, Vec<Reach>, bool)>,
    hover: Option<(GeometryStamp, Reach, Option<Affine>)>,
    lit: HashMap<String, CachedLit>,
    /// Each panel's chains whose node shows its own handle
    /// (`chrome.handle`), by what decides it: the document version, the
    /// chains looked at, and the nodes' interaction states. Resolving them
    /// every frame cost 0.7 ms with a 10k group selected.
    handles: HashMap<String, CachedHandles>,
}

struct CachedHandles {
    version: iron_document::Version,
    looked: Vec<Vec<NodeId>>,
    states: std::collections::BTreeMap<NodeId, Vec<&'static str>>,
    dotted: Vec<Vec<NodeId>>,
}

/// What lights up in one panel for the current highlights.
struct CachedLit {
    stamp: GeometryStamp,
    highlights: (std::collections::BTreeSet<NodeId>, std::collections::BTreeSet<NodeId>),
    boxed: Vec<Vec<NodeId>>,
    marks: Vec<LitMark>,
}

/// One occurrence of a lit node, in panel document px: a leaf's outline,
/// or a group's or embed's frame (Figma outlines a group by its box, never
/// by its descendants).
struct LitMark {
    chain: Vec<NodeId>,
    selected: bool,
    shape: LitShape,
}

enum LitShape {
    /// Panel document px ← the leaf's space, and its outline there.
    Outline(Affine, kurbo::BezPath),
    /// The unit square onto the box.
    Frame(Affine),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct GeometryStamp {
    version: iron_document::Version,
    resolved: u64,
    time: u64,
}

impl GeometryStamp {
    fn new(store: &Store, revision: u64) -> Self {
        Self { version: store.authored().version(), resolved: revision, time: store.playhead_epoch() }
    }
}

struct CachedSelection {
    stamp: GeometryStamp,
    after_propagation: bool,
    reaches: Vec<Reach>,
    geometry: SelectionGeometry,
}

#[derive(Default)]
struct SelectionGeometry {
    frame: Option<Affine>,
    frames: Vec<Affine>,
    resizable: bool,
    rotatable: bool,
    /// One node offering `ends` (`affords.grips`): its two horizontal edges
    /// trim it, writing its own x and width (a timeline bar).
    ends: bool,
}

impl SelectionGeometryCache {
    fn selection<'a>(&'a mut self, geo: &Geo, panel: &str, items: &[&Reach], stamp: GeometryStamp, after_propagation: bool) -> &'a SelectionGeometry {
        let cached = self.selection.get(panel);
        // Embed bounds can read Bevy globals. A cache rebuilt by cursor testing
        // before propagation must be finalized by drawing afterwards, but the
        // next idle cursor test can reuse that finalized entry.
        if cached.is_none_or(|c| c.stamp != stamp || (after_propagation && !c.after_propagation) || c.reaches.len() != items.len()
            || c.reaches.iter().zip(items).any(|(a, b)| a != *b)) || geo.moving()
        {
            let timing = crate::perf::span(crate::perf::Phase::OverlayGeometry);
            if items.is_empty() { timing.discard(); }
            let frames: Vec<Affine> = items.iter().filter_map(|r| geo.frame(&r.chain)).collect();
            let frame = match items {
                [] => None,
                [_] => frames.first().copied(),
                _ => frames.iter().map(|f| f.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0)))
                    .reduce(|a, b| a.union(b)).map(unit),
            };
            let version = geo.store.authored().version();
            let resizable = match self.resizable.get(panel) {
                Some((v, reaches, known)) if *v == version && reaches.len() == items.len() && reaches.iter().zip(items).all(|(a, b)| a == *b) => *known,
                _ => {
                    let mut capabilities = Vec::new();
                    for r in items {
                        geo.resize_capabilities(&r.chain, &mut capabilities);
                    }
                    let known = !capabilities.is_empty() && capabilities.iter().all(|b| *b);
                    self.resizable.insert(panel.to_owned(), (version, items.iter().map(|r| (*r).clone()).collect(), known));
                    known
                }
            } && frame.is_some() && geo.boxed(items);
            let ends = frame.is_some() && matches!(items, [one] if geo.offers(&one.chain, "ends"));
            // Rotation writes the selected roots, unlike group resizing.
            let rotatable = frame.is_some() && geo.boxed(items) && !items.is_empty() && items.iter()
                .filter(|r| geo.space(&r.chain).is_some() && geo.local_box(r.node()).is_some())
                .all(|r| geo.free(r.node(), "transform2d.rot"));
            self.selection.insert(panel.to_owned(), CachedSelection {
                stamp, after_propagation, reaches: items.iter().map(|r| (*r).clone()).collect(),
                geometry: SelectionGeometry { frame, frames, resizable, rotatable, ends },
            });
        }
        &self.selection.get(panel).expect("cached selection").geometry
    }

    /// Every occurrence in `view` of every lit node, less the containers in
    /// `boxed` (already drawn as the selection's or the hover's box; a
    /// group's frame costs a walk of its descendants). Rebuilt when geometry
    /// or the highlights change; the scan is over the lit nodes and the
    /// document's embeds, never over a panel's content.
    fn lit<'a>(&'a mut self, geo: &Geo, view: &PanelView, embeds: &[NodeId], highlights: &crate::document_bridge::Highlights, boxed: Vec<Vec<NodeId>>, stamp: GeometryStamp) -> &'a [LitMark] {
        let key = (&highlights.selected, &highlights.hovered);
        if self.lit.get(&view.panel).is_none_or(|c| c.stamp != stamp || (&c.highlights.0, &c.highlights.1) != key || c.boxed != boxed) || geo.moving() {
            let timing = crate::perf::span(crate::perf::Phase::OverlayGeometry);
            if highlights.selected.is_empty() && highlights.hovered.is_empty() { timing.discard(); }
            let doc = geo.doc();
            let mut marks = Vec::new();
            let selected = highlights.selected.iter().map(|&n| (n, true));
            let hovered = highlights.hovered.iter().filter(|n| !highlights.selected.contains(n)).map(|&n| (n, false));
            for (id, selected) in selected.chain(hovered) {
                if !doc.is_live(id) {
                    continue;
                }
                for chain in occurrences(doc, view, embeds, id) {
                    let lit = geo.contexts().lighting(&chain, chain.len() - 1, selected);
                    let frame = lit == "frame";
                    let shape = match () {
                        _ if lit == "none" => None,
                        _ if frame && boxed.contains(&chain) => None,
                        _ if frame => geo.frame(&chain).map(LitShape::Frame),
                        _ if lit == "control" => geo.drawables.0.get(&id).and_then(|d| match d.shape {
                            Shape2d::Slider { w, h, t } => Some(LitShape::Outline(geo.space(&chain)? * geo.world(id), iron_document::slider::thumb(w as f64, h as f64, t as f64).to_path(0.1))),
                            _ => None,
                        }),
                        _ => geo.drawables.0.get(&id).and_then(|d| {
                            Some(LitShape::Outline(geo.space(&chain)? * geo.world(id), nest::shape_path(&d.shape)))
                        }),
                    };
                    if let Some(shape) = shape {
                        marks.push(LitMark { chain, selected, shape });
                    }
                }
            }
            self.lit.insert(view.panel.clone(), CachedLit { stamp, highlights: (highlights.selected.clone(), highlights.hovered.clone()), boxed, marks });
        }
        &self.lit.get(&view.panel).expect("cached lit").marks
    }

    fn hover(&mut self, geo: &Geo, reach: &Reach, stamp: GeometryStamp) -> Option<Affine> {
        if self.hover.as_ref().is_none_or(|(s, r, _)| *s != stamp || r != reach) || geo.moving() {
            let _timing = crate::perf::span(crate::perf::Phase::OverlayGeometry);
            self.hover = Some((stamp, reach.clone(), geo.frame(&reach.chain)));
        }
        self.hover.as_ref().and_then(|(_, _, f)| *f)
    }
}

/// Figma's vector edit mode. A click selects a path and shows its box; a
/// double-click (or Enter) edits its points instead: the box goes, the path
/// is outlined and its points show, with each selected point's handles and
/// its neighbours' facing ones. Points and segments (edges) are selected
/// and moved together: a click picks one, Shift-click adds or removes one,
/// a drag on empty space draws a marquee over points, and dragging any
/// selected part moves every selected point and both ends of every
/// selected edge. Esc or selecting anything else leaves. The pen adds
/// points to the path being edited.
#[derive(Resource, Default)]
pub struct PathEdit {
    pub reach: Option<Reach>,
    /// The selected points, in the order picked.
    pub points: Vec<NodeId>,
    /// The selected segments, each as its two end points in path order.
    pub edges: Vec<(NodeId, NodeId)>,
}

/// A part of the path being edited that can be selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditPart {
    Point(NodeId),
    Edge(NodeId, NodeId),
}

/// What a press on a part does to the selection if it is released without
/// a drag (a drag keeps the selection the press left, to move it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditClick {
    Keep,
    /// Select only this part (a plain click on a selected part).
    Only(EditPart),
    /// Take this part out (a Shift-click on a selected part).
    Remove(EditPart),
}

impl PathEdit {
    /// Editing `reach`'s points, nothing selected.
    pub(crate) fn of(reach: Reach) -> Self {
        Self { reach: Some(reach), ..Self::default() }
    }

    /// The path being edited in `panel`.
    pub(crate) fn path_in(&self, panel: &str) -> Option<&Reach> {
        self.reach.as_ref().filter(|r| r.panel == panel)
    }

    pub(crate) fn has(&self, part: EditPart) -> bool {
        match part {
            EditPart::Point(p) => self.points.contains(&p),
            EditPart::Edge(a, b) => self.edges.iter().any(|&e| e == (a, b) || e == (b, a)),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.points.is_empty() && self.edges.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.points.clear();
        self.edges.clear();
    }

    pub(crate) fn add(&mut self, part: EditPart) {
        if self.has(part) {
            return;
        }
        match part {
            EditPart::Point(p) => self.points.push(p),
            EditPart::Edge(a, b) => self.edges.push((a, b)),
        }
    }

    pub(crate) fn remove(&mut self, part: EditPart) {
        match part {
            EditPart::Point(p) => self.points.retain(|&q| q != p),
            EditPart::Edge(a, b) => self.edges.retain(|&e| e != (a, b) && e != (b, a)),
        }
    }

    pub(crate) fn only(&mut self, part: EditPart) {
        self.clear();
        self.add(part);
    }

    /// A press on `part`, Shift held or not (Figma's): an unselected part
    /// becomes the selection, or with Shift joins it; a selected one keeps
    /// the selection so a drag moves all of it, and a click then narrows to
    /// it, or with Shift takes it out.
    pub(crate) fn press(&mut self, part: EditPart, shift: bool) -> EditClick {
        match (self.has(part), shift) {
            (false, false) => {
                self.only(part);
                EditClick::Keep
            }
            (false, true) => {
                self.add(part);
                EditClick::Keep
            }
            (true, false) => EditClick::Only(part),
            (true, true) => EditClick::Remove(part),
        }
    }

    pub(crate) fn click(&mut self, click: EditClick) {
        match click {
            EditClick::Keep => {}
            EditClick::Only(part) => self.only(part),
            EditClick::Remove(part) => self.remove(part),
        }
    }

    /// The points a drag of the selection moves: the selected points and
    /// both ends of each selected edge, each once.
    pub(crate) fn moving(&self) -> Vec<NodeId> {
        let mut out: Vec<NodeId> = Vec::new();
        for p in self.points.iter().copied().chain(self.edges.iter().flat_map(|&(a, b)| [a, b])) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    /// The one selected point, when that is the whole selection.
    pub(crate) fn lone_point(&self) -> Option<NodeId> {
        match (&self.points[..], self.edges.is_empty()) {
            ([p], true) => Some(*p),
            _ => None,
        }
    }

    /// Forget points that are gone (deleted, undone) and edges that are no
    /// longer segments of the path (an end gone, a point added between).
    pub(crate) fn retain(&mut self, live: impl Fn(NodeId) -> bool, segment: impl Fn(NodeId, NodeId) -> bool) {
        self.points.retain(|&p| live(p));
        self.edges.retain(|&(a, b)| segment(a, b));
    }
}

#[derive(Resource, Default)]
pub struct SelectTool {
    /// The deepest node under the pointer, and the nodes at or above it
    /// that listen for `enter` or `leave` (the document's `on` actions).
    over: Option<NodeId>,
    inside: Vec<NodeId>,
    /// A press or release to tell the document's actions about.
    fired: Option<(NodeId, &'static str)>,
    /// How each selected node was reached. A selection made elsewhere (the
    /// shell, Show in) is resolved to a reach when first needed.
    pub reach: HashMap<NodeId, Reach>,
    pub hover: Option<Reach>,
    /// The marquee being drawn: its panel and its rectangle in document px.
    pub marquee: Option<(String, Rect)>,
    gesture: Gesture,
    /// A middle-button drag: `Some(None)` while held off any 2D view,
    /// `Some(Some(pan))` while it pans one. Apart from `gesture`, since it
    /// belongs to no tool.
    middle: Option<Option<MiddlePan>>,
    last_click: Option<(f64, Vec2, NodeId)>,
    /// A node a double-click entered whose context says entering edits its
    /// words (`affords.enter="edit"`), and where: the text tool starts there.
    pub(crate) enter_edit: Option<(NodeId, Option<Point>)>,
    /// A 3D embed a double-click entered (bitter-lesson BL-6): a drag on it
    /// orbits its view and the wheel zooms, until Esc or a press elsewhere.
    pub(crate) orbiting: Option<NodeId>,
    /// The last press, whatever it began, so a double-click on a selected
    /// shape edits it even on its box's grips.
    last_press: Option<(f64, Vec2)>,
    cursor: String,
    /// Nodes a paste or duplicate is creating, to select once their
    /// transaction has applied.
    select_when_live: Vec<NodeId>,
    /// The store's gesture behind the current one (`iron_document::gesture`):
    /// a conflicting edit, undo or Esc can end it while the button is down.
    owned: Option<GestureId>,
    /// The 3D transform gizmo, while the selection is meshes in a 3D view.
    gizmo: Option<Gizmo3d>,
    /// Active crop handles while a single 3D image plane is selected.
    image_crop: Option<crop::CropOverlayState>,
    /// The hot port under the pointer: its panel, anchor, and where it is
    /// in the panel's document px.
    port_hover: Option<(String, NodeId, Point)>,
    /// The pointer's panel and window px, for the empties' markers.
    pointer_at: Option<(String, Point)>,
    /// The joint under the pointer and the part of its handle hovered.
    joint_hover: Option<(String, Joint, Option<JointPart>)>,
    /// Object snapping turned off (`__iron.snapping(false)`; the setting of
    /// plans/specs/snapping.md phase 5 will own it).
    pub snap_off: bool,
    placement: Option<PivotPlacement>,
    controls_hidden: bool,
    pivot_guides: Vec<iron_spatial::snap::Guide>,
    pivot_preview: Option<(String, Point)>,
    /// The view the button went down in: its context says whether the
    /// gesture's commit records keys (`animate.keys`).
    press_panel: Option<String>,
}

struct PivotPlacement {
    reaches: Vec<Reach>,
    relocate: bool,
    version: iron_document::Version,
}

impl SelectTool {
    pub(crate) fn gizmo(&self) -> Option<&Gizmo3d> {
        self.gizmo.as_ref()
    }

    pub(crate) fn gizmo_mut(&mut self) -> Option<&mut Gizmo3d> {
        self.gizmo.as_mut()
    }

    /// The guides the current move lines up along.
    pub(crate) fn snap_guides(&self) -> &[iron_spatial::snap::Guide] {
        if self.placement.is_some() { return &self.pivot_guides; }
        match &self.gesture {
            Gesture::Edit(m) => m.snap().map_or(&[], |s| &s.guides[..]),
            _ => &[],
        }
    }
}

/// Panning a view with the middle button: the panel, where the press was,
/// and the pan then.
struct MiddlePan {
    panel: String,
    start: Vec2,
    pan: Vec2,
}

#[derive(Default)]
enum Gesture {
    #[default]
    Idle,
    /// Pressed, not yet dragged: a click if released here.
    Press { panel: String, start: Vec2, then: AfterPress },
    /// An edit of the document, 2D or 3D: one manipulator under the
    /// store's gesture (`manipulate`).
    Edit(Manip),
    Marquee { view: PanelView, start: Point, prefix: Vec<NodeId>, roots: Vec<NodeId>, base: Vec<Reach> },
    /// A marquee over the points of the path being edited: those inside it
    /// join `base`, the selection it began with.
    PathMarquee { view: PanelView, start: Point, base: Vec<NodeId> },
    /// Space-drag: the view's pan follows the pointer.
    Pan { panel: String, start: Vec2, pan: Vec2 },
    /// A line drawn from a component's pin (component-authoring.md §3).
    Link(LinkDrag),
    /// A standard component dragged out of the Library tab
    /// (component-authoring.md §6): its key, and the pointer, window px.
    Library { key: String, at: Point },
    /// An item of a container that lays its items out in sequence, dragged
    /// among them (`affords.drag="sequence"`, affordances.md §6).
    Sequence(Sequence),
    /// A control driving one of its node's own leaves (`affords.drives`):
    /// turned (`ring`) or slid (`track` along `axis`), through the leaf's
    /// binding (affordances.md §5.2, §5.4).
    Drive(Drive),
    /// A drag the document declares an action for (`on` with event
    /// `drag`, reactivity.md §13): each move's writes are previewed, the
    /// release commits them as one step named `label`.
    Action { view: PanelView, node: NodeId, last: Point, label: String },
    /// A stroke over a code model's scene item whose drag names an action
    /// (`drag: { action }`, bitter-lesson BL-5): each move sends the new
    /// point to the action, the release the whole path, with modifiers.
    /// `key` (the item's own scene key) and `start` are the press's, fixed
    /// for the stroke however often the scene re-renders under it.
    Stroke { view: PanelView, model: NodeId, action: String, key: String, start: [f64; 2], points: Vec<[f64; 2]> },
    /// A drag on the entered 3D embed: its `orbit` turns and tilts,
    /// previewed, one undo step on release.
    Orbit { view: PanelView, embed: NodeId, last: Vec2 },
    /// A trim by one of a node's `ends` (`affords.grips`): its own x and
    /// width, through their bindings (a timeline bar's clip start and
    /// duration, timeline.md §6).
    Ends(Ends),
}

pub(crate) struct Ends {
    view: PanelView,
    id: NodeId,
    /// The left edge (x and width change, the right edge stays) or the right.
    left: bool,
    /// Where the press was, panel document px, and the node's x and width
    /// then.
    start: Point,
    x0: f64,
    w0: f64,
    label: String,
}

/// Which of a frame's two horizontal edges `p` (window px) is on: 0 (left),
/// 1 (right), or neither.
fn ends_at(frame: Affine, p: Point, k: f64) -> Option<f64> {
    [0.0, 1.0].into_iter().find(|&u| {
        let (a, b) = (frame * Point::new(u, 0.0), frame * Point::new(u, 1.0));
        let t = ((p - a).dot(b - a) / (b - a).hypot2().max(1e-9)).clamp(0.0, 1.0);
        kurbo::Line::new(a, b).eval(t).distance(p) <= EDGE_HIT * 1.4 * k
    })
}

pub(crate) struct Drive {
    view: PanelView,
    id: NodeId,
    leaf: LeafPath,
    ring: bool,
    /// The leaf's value at the press, and the press, panel document px.
    v0: f64,
    start: Point,
    /// A ring's centre (the node's origin), panel px, and the angle turned
    /// so far, unwrapped; a track's direction (unit) and leaf units per px.
    origin: Point,
    last: f64,
    turned: f64,
    dir: kurbo::Vec2,
    per_px: f64,
    step: f64,
    label: String,
    /// A node with a `track` facet maps the pointer to a value absolutely:
    /// the press itself sets `v0` (timeline.md §7, a ruler scrubbing).
    jump: bool,
    /// The track's range (`track.min`, `track.max`; no upper end when `max`
    /// ≤ `min`), which the value never leaves.
    range: Option<(f64, f64)>,
}

impl Drive {
    fn clamp(&self, v: f64) -> f64 {
        match self.range {
            Some((lo, hi)) if hi > lo => v.clamp(lo, hi),
            Some((lo, _)) => v.max(lo),
            None => v,
        }
    }
}

/// What a press on a control does, if a node on the hit's chain (deepest
/// first, down to the target) declares one: a drive (`ring`, or `track`
/// with `drives`) or an activation. Controls stay live inside components,
/// as a slider's knob does.
enum Control {
    Drive(Drive),
    Activate { id: NodeId, leaf: LeafPath, kind: String, step: f64 },
    /// An action declared in the document (`on`, reactivity.md §5.2): the
    /// node that was pressed.
    Fire { node: NodeId },
    /// `affords.activate="edit"` (a `std:field`'s entry): a click types into
    /// `chain[..=upto]`'s last node.
    Edit { upto: usize },
    /// A code model's scene item whose drag names an action: a stroke.
    Stroke { model: NodeId, action: String, key: String },
    /// A part a kernel draws whose item's drag writes an overrides record
    /// (`std:plot`'s legend, BL-3 follow-up 4): the press takes
    /// `chain[..=upto]` and moves it (Handle::Entry), ahead of a pan the
    /// component listens for.
    Part { upto: usize },
}

/// Where the pointer is in a stroke's view, composition px to 0.01.
fn stroke_point(view: &PanelView, screen: Point) -> [f64; 2] {
    let p = view.affine().inverse() * screen;
    [(p.x * 100.0).round() / 100.0, (p.y * 100.0).round() / 100.0]
}

/// Add `p` to a stroke's path unless the pointer has not moved: whether it did.
fn stroke_push(points: &mut Vec<[f64; 2]>, p: [f64; 2]) -> bool {
    let moved = points.last() != Some(&p);
    if moved {
        points.push(p);
    }
    moved
}

/// A stroke action's args: `points` (the new one on a move, the whole path
/// at the end), modifiers, and the press's item `key` and `start` with the
/// pointer's `current` point and `delta` from the start.
fn stroke_args(phase: &str, key: &str, start: [f64; 2], points: &[[f64; 2]], mods: &dyn Fn(u8) -> bool) -> serde_json::Value {
    let current = points.last().copied().unwrap_or(start);
    let delta = [0, 1].map(|i| ((current[i] - start[i]) * 100.0).round() / 100.0);
    serde_json::json!({ "phase": phase, "points": points, "shift": mods(MOD_SHIFT), "alt": mods(MOD_ALT), "meta": mods(MOD_META), "key": key, "start": start, "current": current, "delta": delta })
}

/// Send a stroke's points to its code model's action (bitter-lesson BL-5).
#[allow(clippy::too_many_arguments)]
fn stroke_call(store: &mut iron_document::Store, model: NodeId, action: &str, phase: &str, key: &str, start: [f64; 2], points: &[[f64; 2]], mods: &dyn Fn(u8) -> bool, preview: bool) {
    if let Err(why) = store.call_action(model, action, stroke_args(phase, key, start, points, mods), preview) {
        warn!("stroke on {model}: {why}");
    }
}

/// End a stroke with no `end` (Esc, or its view closing): its action gets
/// `phase: 'cancel'` with the press's key and start and the whole path, as
/// a preview, so what it sets is ignored and the model drops its own
/// transient state.
fn stroke_cancel(store: &mut iron_document::Store, gesture: &Gesture, mods: &dyn Fn(u8) -> bool) {
    if let Gesture::Stroke { model, action, key, start, points, .. } = gesture {
        stroke_call(store, *model, action, "cancel", key, *start, points, mods, true);
    }
}

fn control_at(geo: &Geo, view: &PanelView, chain: &[NodeId], k: usize, start: Point) -> Option<Control> {
    // A part whose item's drag writes its overrides: moving it is the drag.
    let writes = |n: NodeId| geo.store.resolved(n, "item.value".parse().ok()?)?.field("drag")?.field("input")?.as_str().map(|_| ());
    if chain.len() > k + 1 && chain[k..].iter().any(|&n| writes(n).is_some()) {
        return Some(Control::Part { upto: chain.len() - 1 });
    }
    // The document's own actions: a press on something that listens.
    if let Some(&node) = chain.last()
        && geo.store.has_actions()
        && ["click", "press", "release", "drag"].iter().any(|e| geo.store.handlers(node, e).is_some())
    {
        return Some(Control::Fire { node });
    }
    // A scene item that strokes: its repeat copy's record names the action.
    if let Some(stroke) = chain.iter().rev().find_map(|&n| {
        let item = geo.store.resolved(n, "item.value".parse().ok()?)?;
        let action = item.field("drag")?.field("action")?.as_str()?.to_owned();
        // The key the program gave the item, not its repeat id (`itemId`).
        let key = item.field("key").and_then(Value::as_str).unwrap_or_default().to_owned();
        let scene = geo.doc().live(n)?.parent?;
        Some(Control::Stroke { model: iron_document::handle::model_of_scene(geo.doc(), geo.store.reactive(), scene)?, action, key })
    }) {
        return Some(stroke);
    }
    let cx = geo.contexts();
    for j in (k..chain.len()).rev() {
        let v = cx.values(chain, j);
        if v.is(Field::ACTIVATE, "edit") && v.is(Field::EDIT, "text") {
            return Some(Control::Edit { upto: j });
        }
        let drives = v.get(Field::DRIVES);
        if drives.is_empty() {
            continue;
        }
        let id = chain[j];
        let leaf_path: LeafPath = drives.parse().ok()?;
        let step = v.get(Field::STEP).parse::<f64>().unwrap_or(1.0);
        if v.get(Field::ACTIVATE) != "none" {
            return Some(Control::Activate { id, leaf: leaf_path, kind: v.get(Field::ACTIVATE).to_owned(), step });
        }
        let drag = v.get(Field::DRAG);
        if drag != "ring" && drag != "track" {
            continue;
        }
        let v0 = geo.store.resolved(id, leaf_path).and_then(|x| x.as_f64())?;
        let m = geo.space(&chain[..=j])? * geo.world(id);
        let origin = m * Point::ORIGIN;
        let unit = match v.get(Field::AXIS) {
            "y" => kurbo::Vec2::new(0.0, 1.0),
            "-x" => kurbo::Vec2::new(-1.0, 0.0),
            "-y" => kurbo::Vec2::new(0.0, -1.0),
            _ => kurbo::Vec2::new(1.0, 0.0),
        };
        let along = linear(m)(unit);
        let a0 = (start - origin).atan2();
        let verb = if drag == "ring" { "turn" } else { "set" };
        // A `track` facet lays its value along the node: the pointer's
        // local position along the axis is `origin + x · scale`.
        let track = |f: &str| LeafPath::new(iron_document::FacetKind::Track, f).ok().and_then(|p| geo.store.resolved(id, p)).and_then(|x| x.as_f64());
        let absolute = (drag == "track").then(|| Some((track("origin")?, track("scale")?))).flatten();
        let range = absolute.and(Some((track("min").unwrap_or(0.0), track("max").unwrap_or(0.0))));
        let (v0, per_px, jump) = match absolute {
            Some((o, scale)) => {
                let local = m.inverse() * start;
                let x = match v.get(Field::AXIS) {
                    "y" => local.y,
                    "-x" => -local.x,
                    "-y" => -local.y,
                    _ => local.x,
                };
                (o + x * scale, scale / along.hypot().max(1e-9), true)
            }
            None => (v0, 1.0 / along.hypot().max(1e-9), false),
        };
        return Some(Control::Drive(Drive {
            view: view.clone(),
            id,
            leaf: leaf_path,
            ring: drag == "ring",
            v0,
            start,
            origin,
            last: a0,
            turned: 0.0,
            dir: along.normalize(),
            per_px,
            step,
            label: format!("{verb} {}", drives),
            jump,
            range,
        }));
    }
    None
}

/// A reorder in progress: the item floats at the pointer while the store
/// lays its container out in the previewed order, the others opening a gap
/// where it would land (`layout::Preview`). Release commits one `Reorder`.
pub(crate) struct Sequence {
    view: PanelView,
    container: NodeId,
    item: NodeId,
    /// The container's other items, in order.
    others: Vec<NodeId>,
    /// Where the item was among all the items, and where it would land
    /// among the others.
    from: usize,
    index: usize,
    /// The press, panel document px, and panel px → the container's space.
    start: Point,
    inv: Affine,
    /// The item's position in its container at the press.
    base: [f64; 2],
    /// The others' midpoints along the axis, and the item's, panel px.
    mids: Vec<f64>,
    center: f64,
    axis: usize,
}

impl SelectTool {
    /// Whether a press is held (a click or a drag).
    pub(crate) fn pressing(&self) -> bool {
        !matches!(self.gesture, Gesture::Idle)
    }

    /// Whether the selection is being dragged (moved, driven, reordered).
    pub(crate) fn dragging(&self) -> bool {
        matches!(self.gesture, Gesture::Edit(_) | Gesture::Sequence(_) | Gesture::Drive(_) | Gesture::Ends(_) | Gesture::Action { .. } | Gesture::Stroke { .. } | Gesture::Orbit { .. })
    }
}

/// A reorder of the one selected item, if its context says a drag moves it
/// in sequence among its container's items.
fn sequence_drag(geo: &Geo, view: &PanelView, mine: &[&Reach], start: Point) -> Option<Sequence> {
    let [r] = mine else { return None };
    let chain = &r.chain;
    let i = chain.len() - 1;
    let cx = geo.contexts();
    if cx.get(chain, i, Field::DRAG) != "sequence" {
        return None;
    }
    let c = (0..i).rev().find(|&k| !cx.values(chain, k).is(Field::SELECT, "through"))?;
    let container = chain[c];
    let axis = if cx.get(chain, c, Field::NAV) == "list-x" { 0 } else { 1 };
    let sub = |n: NodeId| {
        let mut ch = chain[..=c].to_vec();
        ch.push(n);
        ch
    };
    let items: Vec<NodeId> = geo.doc().children(container).iter().copied().filter(|&n| selectable(&cx, &sub(n))).collect();
    let item = chain[i];
    let from = items.iter().position(|&n| n == item)?;
    let others: Vec<NodeId> = items.iter().copied().filter(|&n| n != item).collect();
    let mid = |n: NodeId| {
        let b = geo.frame(&sub(n))?.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0));
        Some(if axis == 0 { b.center().x } else { b.center().y })
    };
    let mids = others.iter().map(|&n| mid(n)).collect::<Option<Vec<_>>>()?;
    let num = |p: &str| geo.store.resolved(item, leaf(p)).and_then(|v| v.as_f64()).unwrap_or(0.0);
    Some(Sequence {
        view: view.clone(),
        container,
        item,
        others,
        from,
        index: from,
        start,
        inv: (geo.space(&chain[..=c])? * geo.world(container)).inverse(),
        base: [num("transform2d.x"), num("transform2d.y")],
        mids,
        center: mid(item)?,
        axis,
    })
}

/// A line being drawn from a pin: to another component's pin (a
/// connection) or, from a main's pin, to one of its parts (a link).
pub(crate) struct LinkDrag {
    panel: String,
    from: crate::bevy_app::links::Pin,
    /// The pointer, window px.
    at: Point,
    target: Option<LinkTarget>,
    /// Every pin a connection could land on, shown while drawing.
    targets: Vec<crate::bevy_app::links::Pin>,
}

#[derive(Clone, Debug, PartialEq)]
enum LinkTarget {
    Pin(crate::bevy_app::links::Pin),
    Part(Reach),
}

/// Figma's handles on a lone selected shape: a dot inside each of a rect's
/// corners sets the corner radius, and an ellipse's arc has a start, a
/// sweep (its end) and an inner ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ShapeGrip {
    Corner(usize),
    Start,
    Sweep,
    Inner,
}

/// CSS px a shape must span on screen, both ways, to show its handles,
/// and how far inside its outline they sit.
const SHAPE_GRIPS_MIN: f64 = 48.0;
const SHAPE_GRIP_INSET: f64 = 14.0;
/// A shape's corner-radius and arc dots, drawn diameter, CSS px (Figma's are
/// larger than path anchors).
const SHAPE_DOT: f64 = 10.0;
/// A rect's corners, clockwise from the top-left, as unit-square points.
const CORNERS: [(f64, f64); 4] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];

enum AfterPress {
    /// A drag moves the selection.
    Move { click: Click },
    /// A drag draws a marquee over `roots` (reached through `prefix`).
    Marquee { prefix: Vec<NodeId>, roots: Vec<NodeId>, click: Click },
    /// A drag plugs or unplugs the port at `anchor`, moving `body` (or the
    /// loose end itself).
    Plug { anchor: NodeId, body: NodeId, click: Click },
    /// A drag draws a line from a component's pin.
    Link { pin: crate::bevy_app::links::Pin, click: Click },
    /// A drag moves a joint of two loose ends by its held end.
    JointMove { anchor: NodeId, click: Click },
    /// A drag takes a standard component out of the Library tab.
    Library { key: String, click: Click },
    /// A click activates a control (`affords.activate`); a drag does nothing.
    Activate { id: NodeId, leaf: LeafPath, kind: String, step: f64 },
    /// A click runs the document's `on` actions for the pressed node.
    Fire { node: NodeId },
    /// On a part of the path being edited (its selection already updated):
    /// a drag moves the selected points, a click then applies `click`.
    PathParts { click: EditClick },
    /// On the path's fill or off it: a drag draws a marquee over its points
    /// (added to them unless `clear`); a click clears them, or leaves
    /// editing and applies `leave` to the selection.
    PathMarquee { leave: Option<Click>, clear: bool },
    /// Cmd on a point of the path being edited: a drag pulls out its
    /// handles, a click makes it a corner.
    PathCorner { point: NodeId, at: Point, to_local: Affine },
}

/// What a press that did not become a drag does on release.
enum Click {
    Keep,
    Only(Reach),
    Remove(NodeId),
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TransformKind {
    /// The grip in the box's unit square: corners and edge midpoints.
    Resize { grip: (f64, f64) },
    Rotate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    Resize(f64, f64),
    /// Outside this corner.
    Rotate(f64, f64),
    Body,
}

/// What resizing a node writes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// `size.w`, `size.h` (rects, sliders); `aspect` when a camera fixes h.
    Sized { aspect: bool },
    /// `radius.rx`, `radius.ry`; the origin is the centre.
    Ellipse,
    /// A 2D embed's window, `frame.*`, the content staying put.
    Window { frame: bool },
    /// Resized through its children; rotates as itself.
    Group,
    /// Nothing to write (a slider with no `size`).
    Fixed,
    /// A path: its points and their handles move, so its stroke keeps its
    /// width.
    Points,
    /// Text: `size.w`, `size.h`, and the box's sizing, which a resize
    /// changes as Figma's does (plans/specs/text.md §7): a width-only drag
    /// makes auto-width text wrap (auto height), any height change fixes
    /// the box.
    Text(iron_document::text::Sizing),
}

/// One node a resize or rotation writes, as it was when the gesture began.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    id: NodeId,
    kind: Kind,
    /// Document px of the panel ← the node's parent space.
    parent: Affine,
    trs: [f64; 5],
    bounds: Rect,
    /// A path's points: id, position, in and out handles (path space).
    points: Vec<(NodeId, Point, kurbo::Vec2, kurbo::Vec2)>,
    /// A packed path's geometry instead (packed-paths.md §5): a resize
    /// writes it whole, as `path.d`.
    packed: Option<std::sync::Arc<iron_document::geometry::Geometry>>,
}

/// Read access to everything geometry needs.
pub(crate) struct Geo<'a> {
    pub store: &'a Store,
    /// Shapes by node; placement comes from `spatial` and the store.
    pub drawables: &'a crate::document_bridge::Drawables,
    pub spatial: &'a crate::document_bridge::SpatialScene,
}


impl Geo<'_> {
    /// The store has moved since the last sync: what a geometry stamp
    /// cannot see yet. Changes the store still holds, or ones the spatial
    /// scene took that the reconciler has not used.
    fn moving(&self) -> bool {
        self.store.changes_pending() || self.spatial.unreconciled
    }
}

pub(crate) fn leaf(s: &str) -> LeafPath {
    s.parse().expect("declared leaf")
}

/// The unit square onto `r`.
fn unit(r: Rect) -> Affine {
    Affine::translate((r.x0, r.y0)) * Affine::scale_non_uniform(r.width().max(1e-6), r.height().max(1e-6))
}

fn wrap(a: f64) -> f64 {
    let t = std::f64::consts::TAU;
    a - t * ((a + std::f64::consts::PI) / t).floor()
}

impl Geo<'_> {
    /// What the contexts say about nodes (plans/specs/contexts.md).
    pub(crate) fn contexts(&self) -> Resolver<'_> {
        self.store.resolver()
    }

    /// Whether the node a chain ends at offers `grip` (`affords.grips`).
    pub(crate) fn offers(&self, chain: &[NodeId], grip: &str) -> bool {
        self.contexts().values(chain, chain.len() - 1).has(Field::GRIPS, grip)
    }

    /// Whether every item offers its box's grips: resize and rotate.
    fn boxed(&self, items: &[&Reach]) -> bool {
        items.iter().all(|r| self.offers(&r.chain, "box"))
    }

    /// Whether a node's geometry is points already (a path), so editing its
    /// points needs no conversion.
    pub(crate) fn is_points(&self, id: NodeId) -> bool {
        self.has(id, iron_document::FacetKind::PathShape)
    }

    /// What editing a node in place means (`affords.edit`).
    fn edits(&self, chain: &[NodeId]) -> String {
        self.contexts().get(chain, chain.len() - 1, Field::EDIT)
    }

    pub(crate) fn doc(&self) -> iron_document::Tree<'_> {
        self.store.tree()
    }

    fn num(&self, id: NodeId, path: &str) -> Option<f64> {
        self.store.resolved(id, leaf(path)).and_then(|v| v.as_f64())
    }

    /// `path`'s contours as ranges of [`Self::points`], each with its node and
    /// whether it is drawn closed.
    pub(crate) fn runs(&self, path: NodeId) -> Vec<(NodeId, bool, std::ops::Range<usize>)> {
        let mut start = 0;
        iron_document::contour::contours(self.store, path)
            .into_iter()
            .map(|c| {
                let r = start..start + c.points.len();
                start = r.end;
                (c.id, iron_document::contour::draws_closed(&c), r)
            })
            .collect()
    }

    /// The contour holding `point`, as its node, closedness and range.
    pub(crate) fn run_of(&self, path: NodeId, point: usize) -> Option<(NodeId, bool, std::ops::Range<usize>)> {
        self.runs(path).into_iter().find(|r| r.2.contains(&point))
    }

    /// Each segment of `path` as its two points' indices and its cubic, in
    /// the path's space; a closed contour's last runs back to its first.
    pub(crate) fn segments(&self, path: NodeId) -> Vec<(usize, usize, kurbo::CubicBez)> {
        let points = self.points(path);
        let mut out = Vec::new();
        for (_, closed, r) in self.runs(path) {
            let ends = r.clone().zip(r.clone().skip(1)).chain(closed.then(|| (r.end - 1, r.start)));
            for (i, j) in ends {
                let (a, b) = (points[i], points[j]);
                out.push((i, j, kurbo::CubicBez::new(a.1, a.1 + a.3, b.1 + b.2, b.1)));
            }
        }
        out
    }

    /// The segment of `path` under window point `at`, within `reach` window
    /// px, as its two points' indices and the curve parameter there; none
    /// when a point is that near, since the point wins. `to_screen` maps the
    /// path's space to window px.
    pub(crate) fn segment_at(&self, path: NodeId, to_screen: Affine, at: Point, reach: f64) -> Option<(usize, usize, f64)> {
        use kurbo::ParamCurveNearest as _;
        if self.points(path).iter().any(|p| (to_screen * p.1).distance(at) <= reach) {
            return None;
        }
        self.segments(path)
            .into_iter()
            .map(|(i, j, c)| (i, j, (to_screen * c).nearest(at, 0.01)))
            .filter(|(.., n)| n.distance_sq <= reach * reach)
            .min_by(|a, b| a.2.distance_sq.total_cmp(&b.2.distance_sq))
            .map(|(i, j, n)| (i, j, n.t))
    }

    /// `path`'s segments as their two end points' ids and their cubic.
    pub(crate) fn edges(&self, path: NodeId) -> Vec<(NodeId, NodeId, kurbo::CubicBez)> {
        let points = self.points(path);
        self.segments(path).into_iter().map(|(i, j, c)| (points[i].0, points[j].0, c)).collect()
    }

    /// The handles shown while editing `path` with `selected` points chosen,
    /// as (point, out): each selected point's both, and the facing one of
    /// each of its neighbours in its contour, each once. Zero handles are
    /// left out.
    pub(crate) fn shown_handles(&self, path: NodeId, selected: &[NodeId]) -> Vec<(NodeId, bool)> {
        if selected.is_empty() {
            return Vec::new();
        }
        let points = self.points(path);
        let runs = self.runs(path);
        let mut out: Vec<(usize, bool)> = Vec::new();
        let mut push = |x: (usize, bool)| {
            if !out.contains(&x) {
                out.push(x);
            }
        };
        for i in selected.iter().filter_map(|s| points.iter().position(|p| p.0 == *s)) {
            let Some((_, closed, r)) = runs.iter().find(|r| r.2.contains(&i)).cloned() else { continue };
            push((i, true));
            push((i, false));
            if i > r.start {
                push((i - 1, true));
            } else if closed {
                push((r.end - 1, true));
            }
            if i + 1 < r.end {
                push((i + 1, false));
            } else if closed {
                push((r.start, false));
            }
        }
        out.into_iter()
            .filter(|&(j, o)| if o { points[j].3 } else { points[j].2 } != kurbo::Vec2::ZERO)
            .map(|(j, o)| (points[j].0, o))
            .collect()
    }

    pub(crate) fn ty(&self, id: NodeId) -> &'static str {
        self.doc().live(id).map(|n| n.ty.name()).unwrap_or("")
    }

    pub(crate) fn world(&self, id: NodeId) -> Affine {
        nest::world_2d(self.store, self.spatial, id)
    }

    fn has(&self, id: NodeId, kind: iron_document::FacetKind) -> bool {
        self.doc().facet(id, kind).is_some()
    }

    /// Panel document px ← the space the chain's node is placed in (its
    /// composition's). `None` through anything 3D.
    pub(crate) fn space(&self, chain: &[NodeId]) -> Option<Affine> {
        let doc = self.doc();
        let mut a = Affine::IDENTITY;
        let (last, outer) = chain.split_last()?;
        for &e in outer {
            // A reference places its definition's template through itself.
            if nest::reference(doc, e).is_some() {
                a = a * self.world(e);
                continue;
            }
            if !nest::is_embed(doc, e) {
                continue;
            }
            let source = composition::embedded(doc, e)?;
            let placed_in = composition::composition_of(doc, e).and_then(|c| composition::dims(doc, c));
            if composition::dims(doc, source) != Some(Dims::Two) || placed_in == Some(Dims::Three) {
                return None;
            }
            a = a * self.world(e);
        }
        let in_3d = composition::composition_of(doc, *last).and_then(|c| composition::dims(doc, c)) == Some(Dims::Three);
        (!in_3d).then_some(a)
    }

    /// The node's box in its own space and what resizing it writes.
    fn local_box(&self, id: NodeId) -> Option<(Rect, Kind)> {
        use crate::document_bridge::EMPTY_HALF;
        use iron_document::FacetKind as K;
        let doc = self.doc();
        match self.ty(id) {
            "rect" => Some((Rect::new(0.0, 0.0, self.num(id, "size.w")?, self.num(id, "size.h")?), Kind::Sized { aspect: false })),
            "slider" => {
                if self.has(id, K::Size) {
                    return Some((Rect::new(0.0, 0.0, self.num(id, "size.w")?, self.num(id, "size.h")?), Kind::Sized { aspect: false }));
                }
                let d = self.drawables.0.get(&id)?;
                let Shape2d::Slider { w, h, .. } = d.shape.clone() else { return None };
                Some((Rect::new(0.0, 0.0, w as f64, h as f64), Kind::Fixed))
            }
            "ellipse" => {
                let (rx, ry) = (self.num(id, "radius.rx")?, self.num(id, "radius.ry")?);
                Some((Rect::new(-rx, -ry, rx, ry), Kind::Ellipse))
            }
            // The laid-out box, as drawn: its size follows the words unless
            // the text is fixed.
            "text" => {
                let Shape2d::Text { w, h, .. } = self.drawables.0.get(&id)?.shape.clone() else { return None };
                let sizing = iron_document::text::Sizing::parse(self.store.resolved(id, leaf("text.sizing")).and_then(|v| v.as_str().map(str::to_owned)).as_deref().unwrap_or(""));
                Some((Rect::new(0.0, 0.0, w as f64, h as f64), Kind::Text(sizing)))
            }
            "embed" => {
                if let Some((_, camera, w, h)) = nest::embed_3d(self.store, id) {
                    return Some((Rect::new(0.0, 0.0, w, h), Kind::Sized { aspect: camera.is_some() }));
                }
                let e = nest::embed_2d(self.store, self.spatial, id)?;
                Some((e.region, Kind::Window { frame: self.has(id, K::Frame) }))
            }
            "path" => {
                let outline = crate::document_bridge::path_outline(self.store, id);
                let r = outline.control_box();
                // Drawn by an expression (a bound `path.d`): framed, but
                // neither resized nor point-edited; its source is the binding.
                let kind = if iron_document::contour::bound(doc, id) { Kind::Fixed } else { Kind::Points };
                (r.width() > 0.0 || r.height() > 0.0 || outline.elements().len() > 0).then_some((r, kind))
            }
            // An empty's marker, with what hangs off it: picked and framed as
            // one, not resized.
            "empty" => {
                let inv = self.world(id).inverse();
                let marker = Rect::new(-EMPTY_HALF, -EMPTY_HALF, EMPTY_HALF, EMPTY_HALF);
                let r = doc.children(id).iter().filter_map(|&c| self.local_box(c).map(|(b, _)| (inv * self.world(c)).transform_rect_bbox(b))).fold(marker, |a, b| a.union(b));
                Some((r, Kind::Fixed))
            }
            // The spatial scene keeps every group's content union current
            // (render-cache.md §4.3): no walk of the subtree, which on a
            // large import cost tens of ms per hover. Leaves count by their
            // tight geometry, as snapping does. Without the index, walk.
            // A sized picture (plans/specs/plot.md §3) is one box of its own
            // size, resized by writing that size: its parts reflow through
            // their bindings, so text keeps its size and strokes their width.
            "use" if nest::reference(doc, id).is_none() && self.has(id, K::Size) && let (Some(w), Some(h)) = (self.num(id, "size.w"), self.num(id, "size.h")) => Some((Rect::new(0.0, 0.0, w, h), Kind::Sized { aspect: false })),
            // A reference's box is its template's content.
            "use" if nest::reference(doc, id).is_some() => {
                let t = nest::reference(doc, id)?;
                Some((self.spatial.group_content(t)?.geometry, Kind::Group))
            }
            // A group with its own size (no layout, which sizes it) is a
            // frame of that size: a timeline bar, whose readouts hang
            // outside it.
            "group" if self.has(id, K::Size) && !self.has(id, K::Layout) && let (Some(w), Some(h)) = (self.num(id, "size.w"), self.num(id, "size.h")) => Some((Rect::new(0.0, 0.0, w, h), Kind::Group)),
            "group" | "use" if self.spatial.enabled => Some((self.spatial.group_content(id)?.geometry, Kind::Group)),
            "group" | "use" => {
                let inv = self.world(id).inverse();
                let r = doc
                    .children(id)
                    .iter()
                    .filter_map(|&c| self.local_box(c).map(|(b, _)| (inv * self.world(c)).transform_rect_bbox(b)))
                    .reduce(|a, b| a.union(b))?;
                Some((r, Kind::Group))
            }
            _ => None,
        }
    }

    /// The unit square onto the node's box, in panel document px.
    pub(crate) fn frame(&self, chain: &[NodeId]) -> Option<Affine> {
        let id = *chain.last()?;
        let (b, _) = self.local_box(id)?;
        Some(self.space(chain)? * self.world(id) * unit(b))
    }

    /// The selection's box in `panel`: the node's own (oriented) box for
    /// one node, the bounding box of every node's for several.
    fn selection_frame(&self, items: &[&Reach]) -> Option<Affine> {
        match items {
            [] => None,
            [one] if self.ty(one.node()) == "empty" && self.doc().children(one.node()).is_empty() => None,
            [one] => self.frame(&one.chain),
            many => {
                let r = many
                    .iter()
                    .filter_map(|r| self.frame(&r.chain))
                    .map(|f| f.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0)))
                    .reduce(|a, b| a.union(b))?;
                Some(unit(r))
            }
        }
    }

    fn trs(&self, id: NodeId) -> [f64; 5] {
        let n = |f: &str, d: f64| self.num(id, &format!("transform2d.{f}")).unwrap_or(d);
        [n("x", 0.0), n("y", 0.0), n("rot", 0.0), n("sx", 1.0), n("sy", 1.0)]
    }

    /// The nodes a gesture on `chain`'s node writes: the node itself, or for
    /// a resize of a group, its leaves.
    fn parts(&self, chain: &[NodeId], resize: bool, out: &mut Vec<Part>) {
        let Some(&id) = chain.last() else { return };
        let Some((bounds, kind)) = self.local_box(id) else { return };
        let Some(space) = self.space(chain) else { return };
        if resize && kind == Kind::Group {
            for &c in self.doc().children(id).iter() {
                let mut sub = chain.to_vec();
                sub.push(c);
                self.parts(&sub, true, out);
            }
            return;
        }
        let parent = self.doc().live(id).and_then(|n| n.parent).map_or(Affine::IDENTITY, |p| self.world(p));
        let packed = (kind == Kind::Points).then(|| iron_document::contour::packed(self.doc(), id).cloned()).flatten();
        let points = if kind == Kind::Points && packed.is_none() { self.points(id) } else { Vec::new() };
        out.push(Part { id, kind, parent: space * parent, trs: self.trs(id), bounds, points, packed });
    }

    /// A path's points, contour after contour, in order: id, position, in
    /// and out handles. [`Self::runs`] says where each contour's are.
    pub(crate) fn points(&self, path: NodeId) -> Vec<(NodeId, Point, kurbo::Vec2, kurbo::Vec2)> {
        iron_document::contour::contours(self.store, path).into_iter().flat_map(|c| c.points).map(|(id, a)| (id, a.at, a.inn, a.out)).collect()
    }

    /// Whether a leaf can follow a gesture right now.
    fn free(&self, id: NodeId, path: &str) -> bool {
        self.doc().leaf(id, leaf(path)).is_some() && !matches!(self.store.handle(id, leaf(path)), Handle::Locked(_))
    }

    fn resizable(&self, parts: &[Part]) -> bool {
        !parts.is_empty()
            && parts.iter().all(|p| match p.kind {
                Kind::Sized { .. } => self.free(p.id, "size.w") || self.free(p.id, "size.h"),
                Kind::Text(_) => self.free(p.id, "text.sizing"),
                Kind::Ellipse => self.free(p.id, "radius.rx") || self.free(p.id, "radius.ry"),
                Kind::Window { frame } => frame,
                Kind::Points => true,
                Kind::Group | Kind::Fixed => false,
            })
    }

    /// Same eligibility as resize Parts, without allocating gesture poses or
    /// collecting path points. Detailed Parts are built only on a press.
    fn resize_capabilities(&self, chain: &[NodeId], out: &mut Vec<bool>) {
        let Some(&id) = chain.last() else { return };
        let Some((_, kind)) = self.local_box(id) else { return };
        // Groups resize through children. Controls move and rotate as one.
        if kind == Kind::Group {
            for &c in self.doc().children(id).iter() {
                let mut sub = chain.to_vec();
                sub.push(c);
                self.resize_capabilities(&sub, out);
            }
            return;
        }
        if self.space(chain).is_none() { return; }
        out.push(match kind {
            Kind::Sized { .. } => self.free(id, "size.w") || self.free(id, "size.h"),
            Kind::Text(_) => self.free(id, "text.sizing"),
            Kind::Ellipse => self.free(id, "radius.rx") || self.free(id, "radius.ry"),
            Kind::Window { frame } => frame,
            Kind::Points => true,
            Kind::Group | Kind::Fixed => false,
        });
    }

    /// A rect's corner radii or an ellipse's arc (start, sweep, inner), as
    /// resolved; an absent component reads as its defaults.
    fn radii(&self, id: NodeId) -> [f64; 4] {
        ["tl", "tr", "br", "bl"].map(|c| self.num(id, &format!("corners.{c}")).unwrap_or(0.0))
    }

    fn arc(&self, id: NodeId) -> [f64; 3] {
        [self.num(id, "arc.start").unwrap_or(0.0), self.num(id, "arc.sweep").unwrap_or(std::f64::consts::TAU), self.num(id, "arc.inner").unwrap_or(0.0)]
    }

    /// A lone shape's handles (`ShapeGrip`) and where they are on screen,
    /// given window px ← the shape's space and window px per CSS px; none
    /// while it is small there.
    pub(crate) fn shape_grips(&self, id: NodeId, to_screen: Affine, dpr: f64) -> Vec<(ShapeGrip, Point)> {
        let Some((b, _)) = self.local_box(id) else { return Vec::new() };
        let [a, bb, c, d, _, _] = to_screen.as_coeffs();
        // Window px per local unit along each axis.
        let (kx, ky) = (a.hypot(bb).max(1e-9), c.hypot(d).max(1e-9));
        let (min, inset) = (SHAPE_GRIPS_MIN * dpr, SHAPE_GRIP_INSET * dpr);
        if b.width() * kx < min || b.height() * ky < min {
            return Vec::new();
        }
        match self.ty(id) {
            "rect" => {
                let radii = iron_document::shape::clamp_radii(b.width(), b.height(), self.radii(id));
                CORNERS
                    .iter()
                    .zip(radii)
                    .enumerate()
                    .map(|(i, (&(u, v), r))| {
                        let inward = kurbo::Vec2::new(1.0 - 2.0 * u, 1.0 - 2.0 * v);
                        let dx = r.max(inset / kx).min(b.width() * 0.5);
                        let dy = r.max(inset / ky).min(b.height() * 0.5);
                        let corner = Point::new(b.x0 + u * b.width(), b.y0 + v * b.height());
                        (ShapeGrip::Corner(i), to_screen * (corner + kurbo::Vec2::new(inward.x * dx, inward.y * dy)))
                    })
                    .collect()
            }
            "ellipse" => {
                let (rx, ry) = (b.width() * 0.5, b.height() * 0.5);
                let [start, sweep, inner] = self.arc(id);
                // On the rim, pulled in so it stays clear of the box's edges.
                let rim = |t: f64| {
                    let p = Point::new(rx * t.cos(), ry * t.sin());
                    let screen_r = (to_screen * p).distance(to_screen * Point::ORIGIN).max(1.0);
                    let k = (1.0 - inset / screen_r).max(0.0);
                    to_screen * Point::new(p.x * k, p.y * k)
                };
                let full = sweep.abs() >= std::f64::consts::TAU - 1e-9;
                let mid = start + sweep * 0.5;
                let mut out = vec![(ShapeGrip::Sweep, rim(start + sweep))];
                if !full {
                    out.push((ShapeGrip::Start, rim(start)));
                }
                out.push((ShapeGrip::Inner, to_screen * Point::new(rx * inner * mid.cos(), ry * inner * mid.sin())));
                out
            }
            _ => Vec::new(),
        }
    }

    fn rotatable(&self, parts: &[Part]) -> bool {
        !parts.is_empty() && parts.iter().all(|p| self.free(p.id, "transform2d.rot"))
    }
}

/// Position, rotation, box size and whether `sy` flips, from the map of
/// the unit square (or of the node's local axes, for size 1) into the
/// parent's space; shear is dropped.
fn decompose(f: Affine, trs: [f64; 5]) -> (f64, f64, f64, f64, f64, bool) {
    let [a, b, c, d, e, g] = f.as_coeffs();
    let [_, _, rot0, sx, sy] = trs;
    let phi = b.atan2(a);
    let rot = rot0 + wrap(phi - if sx < 0.0 { std::f64::consts::PI } else { 0.0 } - rot0);
    let w = a.hypot(b) / sx.abs().max(1e-9);
    let (s, co) = phi.sin_cos();
    let y2 = -s * c + co * d;
    let h = y2 / sy * if sx < 0.0 { -1.0 } else { 1.0 };
    (e, g, rot, w, h.abs(), h < 0.0)
}

impl Part {
    /// The leaf values that apply `a` (panel document px) to this node, or
    /// to its points.
    pub(crate) fn apply(&self, a: Affine, resize: bool) -> Vec<(NodeId, &'static str, f64)> {
        let [x, y, rot, sx, sy] = self.trs;
        let q = self.parent.inverse() * a * self.parent;
        let l = Affine::translate((x, y)) * Affine::rotate(rot) * Affine::scale_non_uniform(sx, sy);
        let mut out = Vec::new();
        let id = self.id;
        // Every leaf the gesture may drive, not only the ones that differ
        // from the start: one that returns there must be previewed back.
        let mut put = |path: &'static str, _start: f64, new: f64| {
            if new.is_finite() {
                // A size to six decimals: a drag leaves 395, not
                // 395.00000000000006 (angles keep their exact snaps).
                out.push((id, path, if path.starts_with("size.") { (new * 1e6).round() / 1e6 } else { new }));
            }
        };
        let (bw, bh) = (self.bounds.width(), self.bounds.height());
        match (resize, self.kind) {
            (true, Kind::Sized { aspect }) => {
                let (nx, ny, nrot, w, h, flip) = decompose(q * l * Affine::scale_non_uniform(bw.max(1e-6), bh.max(1e-6)), self.trs);
                put("transform2d.x", x, nx);
                put("transform2d.y", y, ny);
                put("transform2d.rot", rot, nrot);
                put("size.w", bw, w);
                if !aspect {
                    put("size.h", bh, h);
                }
                put("transform2d.sy", sy, if flip { -sy } else { sy });
            }
            (true, Kind::Text(_)) => {
                let (nx, ny, nrot, w, h, flip) = decompose(q * l * Affine::scale_non_uniform(bw.max(1e-6), bh.max(1e-6)), self.trs);
                put("transform2d.x", x, nx);
                put("transform2d.y", y, ny);
                put("transform2d.rot", rot, nrot);
                put("size.w", bw, w);
                put("size.h", bh, h);
                put("transform2d.sy", sy, if flip { -sy } else { sy });
            }
            (true, Kind::Ellipse) => {
                // As a rect, about the centre: either axis stretches alone,
                // so a circle becomes an ellipse.
                let f = q * l * unit(self.bounds);
                let centre = f * Point::new(0.5, 0.5);
                let (_, _, nrot, w, h, flip) = decompose(f, self.trs);
                put("transform2d.x", x, centre.x);
                put("transform2d.y", y, centre.y);
                put("transform2d.rot", rot, nrot);
                put("radius.rx", bw * 0.5, w * 0.5);
                put("radius.ry", bh * 0.5, h * 0.5);
                put("transform2d.sy", sy, if flip { -sy } else { sy });
            }
            (true, Kind::Window { frame: true }) => {
                let r = (l.inverse() * q * l).transform_rect_bbox(self.bounds);
                put("frame.x0", self.bounds.x0, r.x0);
                put("frame.y0", self.bounds.y0, r.y0);
                put("frame.x1", self.bounds.x1, r.x1);
                put("frame.y1", self.bounds.y1, r.y1);
            }
            (true, Kind::Points) => {
                let m = self.path_map(a);
                let lin = linear(m);
                for &(pid, p, hi, ho) in &self.points {
                    let np = m * p;
                    out.push((pid, "transform2d.x", np.x));
                    out.push((pid, "transform2d.y", np.y));
                    if hi != kurbo::Vec2::ZERO || ho != kurbo::Vec2::ZERO {
                        let (ni, no) = (lin(hi), lin(ho));
                        out.extend([(pid, "handles.ix", ni.x), (pid, "handles.iy", ni.y), (pid, "handles.ox", no.x), (pid, "handles.oy", no.y)]);
                    }
                }
            }
            (true, _) => {}
            (false, _) => {
                let (nx, ny, nrot, ..) = decompose(q * l, self.trs);
                put("transform2d.x", x, nx);
                put("transform2d.y", y, ny);
                put("transform2d.rot", rot, nrot);
            }
        }
        out
    }
}

/// An affine's linear part, for handles, which are offsets.
fn linear(m: Affine) -> impl Fn(kurbo::Vec2) -> kurbo::Vec2 {
    let [a0, b0, c0, d0, _, _] = m.as_coeffs();
    move |v| kurbo::Vec2::new(a0 * v.x + c0 * v.y, b0 * v.x + d0 * v.y)
}

impl Part {
    /// What a resize by `a` does to a path's points: path space to path
    /// space. Its transform stays; the points move and the handles take the
    /// linear part, so the stroke keeps its width.
    fn path_map(&self, a: Affine) -> Affine {
        let [x, y, rot, sx, sy] = self.trs;
        let q = self.parent.inverse() * a * self.parent;
        let l = Affine::translate((x, y)) * Affine::rotate(rot) * Affine::scale_non_uniform(sx, sy);
        l.inverse() * q * l
    }

    /// The geometry a resize by `a` gives a packed path: its `path.d`,
    /// written whole. `None` for anything else.
    pub(crate) fn packed_d(&self, a: Affine, resize: bool) -> Option<(NodeId, iron_document::geometry::Geometry)> {
        let g = self.packed.as_ref().filter(|_| resize && self.kind == Kind::Points)?;
        let m = self.path_map(a);
        let lin = linear(m);
        Some((self.id, g.map_anchors(|p| iron_document::shape::Anchor { at: m * p.at, inn: lin(p.inn), out: lin(p.out) })))
    }

    /// The sizing a resize by `a` gives a text node (`Kind::Text`): fixed
    /// once its height changes, auto height once an auto-width text's width
    /// does, else as it was. `None` for anything else.
    pub(crate) fn text_sizing(&self, a: Affine, resize: bool) -> Option<(NodeId, &'static str)> {
        use iron_document::text::Sizing;
        let Kind::Text(sizing) = self.kind else { return None };
        if !resize {
            return None;
        }
        let [x, y, rot, sx, sy] = self.trs;
        let q = self.parent.inverse() * a * self.parent;
        let l = Affine::translate((x, y)) * Affine::rotate(rot) * Affine::scale_non_uniform(sx, sy);
        let (bw, bh) = (self.bounds.width(), self.bounds.height());
        let (.., w, h, _) = decompose(q * l * Affine::scale_non_uniform(bw.max(1e-6), bh.max(1e-6)), self.trs);
        let (dw, dh) = ((w - bw).abs() > 0.5, (h - bh).abs() > 0.5);
        Some((
            self.id,
            match sizing {
                Sizing::Fixed => "fixed",
                _ if dh => "fixed",
                Sizing::AutoWidth if dw => "auto_height",
                Sizing::AutoWidth => "auto_width",
                Sizing::AutoHeight => "auto_height",
            },
        ))
    }
}

/// Which node along `chain` a press selects (`interaction::target`): the
/// outermost one whose container the selection is not inside, or the hit
/// node itself (`deep`).
fn target_index(cx: &Resolver, chain: &[NodeId], selected: &[&Reach], deep: bool) -> usize {
    if deep {
        let normal = target_index(cx, chain, selected, false);
        if cx.values(chain, normal).is(Field::SELECTION, "modifier") {
            return normal;
        }
    }
    interaction::target(cx, chain, &|i| selected.iter().any(|r| r.chain.len() > i + 1 && r.chain[..=i] == chain[..=i]), deep)
}

/// Whether the node a chain ends at is selectable: by a marquee, select
/// all, or Enter.
fn selectable(cx: &Resolver, chain: &[NodeId]) -> bool {
    cx.values(chain, chain.len() - 1).selectable()
}

/// Where `id` shows in a 2D panel, for a selection made elsewhere: in a
/// panel showing its composition, or through embeds of it.
fn find_reach(doc: Tree<'_>, views: &PanelViews, id: NodeId) -> Option<Reach> {
    let comp = composition::composition_of(doc, id);
    let lineage = nest::lineage(doc, id);
    let views2d = || views.0.iter().filter(|v| v.dims == Dims::Two);
    if let Some(v) = views2d().find(|v| v.shows(comp)) {
        return Some(Reach { panel: v.panel.clone(), chain: lineage });
    }
    let comp = comp?;
    fn search(doc: Tree<'_>, roots: &[NodeId], prefix: &[NodeId], comp: NodeId, depth: u32) -> Option<Vec<NodeId>> {
        for &n in roots {
            let mut chain = prefix.to_vec();
            chain.push(n);
            if nest::is_embed(doc, n) {
                let Some(source) = composition::embedded(doc, n) else { continue };
                if source == comp {
                    return Some(chain);
                }
                if depth < nest::MAX_DEPTH
                    && let Some(found) = search(doc, &doc.children(source), &chain, comp, depth + 1)
                {
                    return Some(found);
                }
            } else if let Some(found) = search(doc, &doc.children(n), &chain, comp, depth) {
                return Some(found);
            }
        }
        None
    }
    for v in views2d() {
        if let Some(mut chain) = search(doc, &nest::panel_roots(doc, v), &[], comp, 0) {
            chain.extend(lineage);
            return Some(Reach { panel: v.panel.clone(), chain });
        }
    }
    None
}

/// Every chain by which `id` shows in `view`: directly, when the panel
/// shows its composition, and through each 2D embed of that composition
/// the panel shows, recursively. `embeds` is every embed in the document.
fn occurrences(doc: Tree<'_>, view: &PanelView, embeds: &[NodeId], id: NodeId) -> Vec<Vec<NodeId>> {
    fn prefixes(doc: Tree<'_>, view: &PanelView, embeds: &[NodeId], comp: Option<NodeId>, depth: u32) -> Vec<Vec<NodeId>> {
        let mut out = Vec::new();
        if view.shows(comp) {
            out.push(Vec::new());
        }
        let Some(comp) = comp.filter(|_| depth < nest::MAX_DEPTH) else { return out };
        for &e in embeds.iter().filter(|&&e| composition::embedded(doc, e) == Some(comp)) {
            for mut prefix in prefixes(doc, view, embeds, composition::composition_of(doc, e), depth + 1) {
                prefix.extend(nest::lineage(doc, e));
                out.push(prefix);
            }
        }
        out
    }
    let lineage = nest::lineage(doc, id);
    prefixes(doc, view, embeds, composition::composition_of(doc, id), 0)
        .into_iter()
        .map(|mut chain| {
            chain.extend_from_slice(&lineage);
            chain
        })
        .collect()
}

fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let l2 = ab.hypot2();
    if l2 < 1e-12 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Corners win over edges. If grips overlap, prefer the closest editable one.
fn resize_hit<T: Copy>(corners: [T; 4], edges: [T; 4], k: f64, distance: impl Fn(T) -> Option<f64>) -> Option<T> {
    for (grips, radius) in [(corners, CORNER_HIT), (edges, EDGE_HIT)] {
        if let Some((_, grip)) = grips.into_iter()
            .filter_map(|g| distance(g).map(|d| (d, g)))
            .filter(|(d, _)| *d <= radius * k)
            .min_by(|a, b| a.0.total_cmp(&b.0)) {
            return Some(grip);
        }
    }
    None
}

/// The grip under a window point for a box `frame` (window px), with `k`
/// window px per CSS px.
fn grip_at(frame: Affine, p: Point, resizable: bool, rotatable: bool, k: f64) -> Option<Grip> {
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let at = |u: f64, v: f64| frame * Point::new(u, v);
    let edges = [(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)];
    if resizable && let Some((u, v)) = resize_hit(corners, edges, k, |(u, v)| Some(
        if u == 0.5 { segment_distance(p, at(0.0, v), at(1.0, v)) }
        else if v == 0.5 { segment_distance(p, at(u, 0.0), at(u, 1.0)) }
        else { at(u, v).distance(p) }
    )) {
        return Some(Grip::Resize(u, v));
    }
    let q = frame.inverse() * p;
    let inside = (0.0..=1.0).contains(&q.x) && (0.0..=1.0).contains(&q.y);
    if inside {
        return Some(Grip::Body);
    }
    if rotatable {
        for &(u, v) in &corners {
            if at(u, v).distance(p) <= ROTATE_HIT * k {
                return Some(Grip::Rotate(u, v));
            }
        }
    }
    None
}

/// The cursor for a grip, as `cssCursor` (src-ui/cursors) reads it: Figma's
/// resize and rotate arrows turned to the box, `resize:<axis degrees>` and
/// `rotate:<degrees toward the corner>`.
fn cursor_for(frame: Affine, grip: Option<Grip>) -> String {
    match grip {
        Some(Grip::Resize(u, v)) => format!("resize:{:.0}", grip_angle(frame, u, v).rem_euclid(180.0)),
        Some(Grip::Rotate(u, v)) => format!("rotate:{:.0}", grip_angle(frame, u, v)),
        _ => "default".into(),
    }
}

/// Which way a grip at (`u`, `v`) of the unit box faces on screen, degrees
/// (y down): along the box's own axes, each normalised, so a corner reads as
/// the box's diagonal at 45° whatever its proportions, as Figma's do.
fn grip_angle(frame: Affine, u: f64, v: f64) -> f64 {
    let side = |t: f64| if t > 0.5 { 1.0 } else if t < 0.5 { -1.0 } else { 0.0 };
    let [a, b, c, d, _, _] = frame.as_coeffs();
    let unit = |w: kurbo::Vec2| if w.hypot() > 1e-9 { w.normalize() } else { kurbo::Vec2::ZERO };
    let w = unit(kurbo::Vec2::new(a, b)) * side(u) + unit(kurbo::Vec2::new(c, d)) * side(v);
    w.y.atan2(w.x).to_degrees()
}

/// Separating-axis test: does the parallelogram `f` (of the unit square)
/// touch the rectangle?
fn touches(f: Affine, r: Rect) -> bool {
    let poly = [f * Point::new(0.0, 0.0), f * Point::new(1.0, 0.0), f * Point::new(1.0, 1.0), f * Point::new(0.0, 1.0)];
    let rect = [Point::new(r.x0, r.y0), Point::new(r.x1, r.y0), Point::new(r.x1, r.y1), Point::new(r.x0, r.y1)];
    let axes = [kurbo::Vec2::new(1.0, 0.0), kurbo::Vec2::new(0.0, 1.0), (poly[1] - poly[0]).turn_90(), (poly[3] - poly[0]).turn_90()];
    axes.iter().all(|ax| {
        let span = |pts: &[Point; 4]| pts.iter().map(|p| p.to_vec2().dot(*ax)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| (lo.min(d), hi.max(d)));
        let (a0, a1) = span(&poly);
        let (b0, b1) = span(&rect);
        a1 >= b0 && b1 >= a0
    })
}

fn set_selection(sel: &mut crate::SelectionState, tool: &mut SelectTool, list: Vec<Reach>) {
    let ids: Vec<NodeId> = list.iter().map(Reach::node).collect();
    if sel.selected != ids {
        sel.selected = ids;
    }
    tool.reach = list.into_iter().map(|r| (r.node(), r)).collect();
}

fn selected_reaches(sel: &crate::SelectionState, tool: &SelectTool) -> Vec<Reach> {
    sel.selected.iter().filter_map(|id| tool.reach.get(id).cloned()).collect()
}

/// Selected nodes in `panel` that no other selected node contains: what a
/// gesture moves (a group and its child both selected move once).
fn movers<'a>(reaches: &'a [Reach], panel: &str) -> Vec<&'a Reach> {
    reaches
        .iter()
        .filter(|r| r.panel == panel)
        .filter(|r| !reaches.iter().any(|o| o.panel == r.panel && o.chain.len() < r.chain.len() && r.chain[..o.chain.len()] == o.chain[..]))
        .collect()
}

/// CSS px within which a moved box's edge or centre snaps.
pub(crate) const SNAP_REACH: f64 = 5.0;

/// A node's box for snapping, axis-aligned in panel document px: its
/// frame's bounds, or a path's tight bounds (its frame is the control box,
/// which overshoots a curve).
fn snap_box(geo: &Geo, chain: &[NodeId]) -> Option<Rect> {
    let id = *chain.last()?;
    if geo.is_points(id) {
        let b = iron_document::contour::geometry(geo.store, id).bounds();
        return Some((geo.space(chain)? * geo.world(id)).transform_rect_bbox(b));
    }
    Some(geo.frame(chain)?.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0)))
}

/// Snapping for a move of `mine` (plans/specs/snapping.md): the movers'
/// siblings on screen and the artboard each sits in, as Figma. A group
/// around a mover is not a target, since its box follows the mover.
fn snap_session(geo: &Geo, view: &PanelView, mine: &[&Reach], k: f64) -> Option<manipulate::SnapSession> {
    let doc = geo.doc();
    let own: Vec<Rect> = mine.iter().filter_map(|r| snap_box(geo, &r.chain)).collect();
    let start = own.iter().copied().reduce(|a, b| a.union(b))?;
    let visible = view.affine().inverse().transform_rect_bbox(view.rect.to_kurbo());
    // Nothing a mover is, or lies inside, or whose place or size is bound
    // to one (it moves with the drag, so its box at the press is stale).
    let movers: std::collections::BTreeSet<NodeId> = mine.iter().map(|r| r.node()).collect();
    let inside = |mut n: NodeId| loop {
        if movers.contains(&n) {
            break true;
        }
        match doc.live(n).and_then(|x| x.parent) {
            Some(p) => n = p,
            None => break false,
        }
    };
    let follows = |n: NodeId| {
        ["transform2d.x", "transform2d.y", "size.w", "size.h", "radius.rx", "radius.ry"]
            .iter()
            .any(|p| geo.store.reactive().transitive_deps(iron_document::Leaf { node: n, path: leaf(p) }).iter().any(|d| inside(d.node)))
    };
    // Nor anything in motion: placed or sized, itself or through a group
    // around it, by a clip while the playhead plays, a machine while one
    // runs, a trace or accumulator, an item entering or leaving, or a host,
    // directly or through a formula. Its box at the press is gone a frame
    // later, and snapping to it pulled the drag toward a phantom. Held
    // still (the playhead paused, machines at rest), it is a target.
    let machines = !geo.store.running_machines().is_empty();
    let in_motion = |n: NodeId| {
        use iron_document::ProducerId as P;
        let reactive = geo.store.reactive();
        let moves = |l: iron_document::Leaf| {
            reactive.signal(l).is_some_and(|s| match s.producer {
                // The clip's page's playhead, not the timeline's.
                P::CLIPS => iron_document::timeline_view::clip_of(geo.doc(), l).is_some_and(|(c, _)| iron_document::time::home(geo.doc(), c).is_some_and(|p| crate::document_bridge::clock::playing_on(geo.store, p))),
                P::MACHINES => machines,
                P::STEPS | P::PRESENCE => true,
                p => p.0 >= P::FIRST_HOST.0,
            })
        };
        let mut at = Some(n);
        while let Some(node) = at {
            if doc.live(node).is_none_or(|x| x.ty.name() == "composition") {
                break;
            }
            let placed = ["transform2d.x", "transform2d.y", "transform2d.rot", "transform2d.sx", "transform2d.sy", "size.w", "size.h", "radius.rx", "radius.ry"].iter().any(|p| {
                let Ok(path) = p.parse() else { return false };
                let l = iron_document::Leaf { node, path };
                moves(l) || reactive.transitive_deps(l).into_iter().any(moves)
            });
            if placed {
                return true;
            }
            at = doc.live(node).and_then(|x| x.parent);
        }
        false
    };
    let moving = |n: NodeId| mine.iter().any(|r| r.chain.contains(&n));
    let mut seen = std::collections::BTreeSet::new();
    let mut boxes = Vec::new();
    for r in mine {
        let prefix = &r.chain[..r.chain.len() - 1];
        let roots = match prefix.last() {
            None => nest::panel_roots(doc, view),
            Some(&c) if nest::is_embed(doc, c) => {
                if seen.insert(prefix.to_vec())
                    && let Some(b) = snap_box(geo, prefix)
                {
                    boxes.push(b);
                }
                composition::embedded(doc, c).map(|s| doc.children(s).to_vec()).unwrap_or_default()
            }
            Some(&c) if nest::reference(doc, c).is_some() => nest::reference(doc, c).map(|t| doc.children(t).to_vec()).unwrap_or_default(),
            Some(&c) => doc.children(c).to_vec(),
        };
        let Some(space) = geo.space(&r.chain) else { continue };
        let cx = geo.contexts();
        let mut chain = prefix.to_vec();
        for n in roots {
            chain.push(n);
            let target = cx.get(&chain, chain.len() - 1, Field::SNAP_TARGET) == "yes";
            chain.pop();
            if moving(n) || !target {
                continue;
            }
            // Off screen: not a target (Figma's rule, and it keeps a large
            // composition's press cheap).
            if geo.spatial.bounds(n).is_some_and(|b| !space.transform_rect_bbox(b.geometry).overlaps(visible)) {
                continue;
            }
            if follows(n) || in_motion(n) {
                continue;
            }
            let mut chain = prefix.to_vec();
            chain.push(n);
            if seen.insert(chain.clone())
                && let Some(b) = snap_box(geo, &chain)
            {
                boxes.push(b);
            }
        }
    }
    Some(manipulate::SnapSession::new(start, boxes, own, SNAP_REACH * k))
}

/// What the gizmo sits on: the selection's movers in its first panel, when
/// they are all meshes seen through one 3D camera (a 3D panel's, or a 3D
/// embed's in a 2D view); that camera, and where the gizmo may be hovered.
fn gizmo_target(
    doc: Tree<'_>,
    reaches: &[Reach],
    views: &PanelViews,
    panel_cams: &Query<(Entity, &crate::bevy_app::scene3d::PanelCamera)>,
    embed_cams: &Query<(Entity, &crate::bevy_app::scene3d::EmbedCam)>,
    embed_views: &crate::document_bridge::EmbedViews,
) -> Option<(String, Entity, Vec<NodeId>, Rect)> {
    let first = reaches.first()?;
    let mine = movers(reaches, &first.panel);
    if mine.is_empty() || mine.iter().any(|r| doc.live(r.node()).map(|n| n.ty.name()) != Some("mesh")) {
        return None;
    }
    let view = views.get(&first.panel)?;
    // The key `nest::collect_embed_views` gives the camera: the panel, then
    // every embed on the way in.
    let key = |r: &Reach| -> String {
        let embeds = r.chain[..r.chain.len() - 1].iter().filter(|&&n| nest::is_embed(doc, n)).map(|n| n.to_string());
        std::iter::once(r.panel.clone()).chain(embeds).collect::<Vec<_>>().join("/")
    };
    let k = key(mine[0]);
    if mine.iter().any(|r| key(r) != k) {
        return None;
    }
    let (camera, clip) = if view.dims == Dims::Three {
        (panel_cams.iter().find(|(_, c)| c.panel == view.panel)?.0, view.rect.to_kurbo())
    } else {
        let ev = embed_views.0.iter().find(|v| v.key == k)?;
        (embed_cams.iter().find(|(_, c)| c.key == k)?.0, ev.clip)
    };
    Some((first.panel.clone(), camera, mine.iter().map(|r| r.node()).collect(), clip))
}

/// Selected nodes no other selected node contains.
fn outermost(doc: Tree<'_>, selected: &[NodeId]) -> Vec<NodeId> {
    selected.iter().copied().filter(|&id| !selected.iter().any(|&o| o != id && doc.is_ancestor(o, id))).collect()
}

/// Where a paste goes, as in Figma: the view under the pointer (else the
/// selection's, else the first 2D view); beside the selection there, else
/// into the artboard under the pointer or the view's composition; at the
/// copied position when that is on screen, else centred in the view.
fn paste_placement(geo: &Geo, hits: &crate::PointerHits, views: &PanelViews, reaches: &[Reach], frag: &Fragment, share: bool, here: Option<Vec2>) -> Option<copy::Placement> {
    let doc = geo.doc();
    let two = |v: &&PanelView| v.dims == Dims::Two;
    let under = hits.panel.as_deref().and_then(|p| views.get(p)).filter(two);
    let view = under.or_else(|| reaches.first().and_then(|r| views.get(&r.panel)).filter(two)).or_else(|| views.0.iter().find(two))?;
    // The container, and view document px → its composition's space.
    let mine = movers(reaches, &view.panel);
    let (parent, to_comp) = match mine.last() {
        Some(r) => (doc.live(r.node()).and_then(|n| n.parent), geo.space(&r.chain)?.inverse()),
        None if under.is_some() => {
            let (c, a) = crate::bevy_app::pen::drop_target(geo, hits, view)?;
            (Some(c), a)
        }
        None => (view.composition, Affine::IDENTITY),
    };
    // An embed never goes inside the composition it shows (a cycle the
    // store refuses): from an artboard of that composition, paste beside it.
    let shows_target = |root: &NodeId| {
        let source = frag.doc.get::<iron_document::facet::Embed>(*root).and_then(|e| e.source.constant()).and_then(|v| v.as_ref());
        source.is_some() && source == parent.and_then(|p| composition::composition_of(doc, p))
    };
    let (parent, to_comp) = if frag.roots.iter().any(shows_target) { (view.composition, Affine::IDENTITY) } else { (parent, to_comp) };
    // What the view shows, in that space.
    let r = view.rect;
    let shown = (to_comp * view.affine().inverse()).transform_rect_bbox(Rect::new(r.x as f64, r.y as f64, (r.x + r.w) as f64, (r.y + r.h) as f64));
    // Where the copied roots were, by their origins.
    let origins: Vec<Point> = frag
        .roots
        .iter()
        .filter_map(|&root| {
            let t = frag.doc.facet(root, iron_document::FacetKind::Transform2d)?;
            let n = |f: &str| t.get(f).and_then(|s| s.constant()).and_then(|v| v.as_f64());
            let p = frag.parent_world.get(&root).copied().unwrap_or(iron_document::Affine2::IDENTITY).apply([n("x")?, n("y")?]);
            Some(Point::new(p[0], p[1]))
        })
        .collect();
    let offset = match origins.iter().map(|&p| Rect::from_points(p, p)).reduce(|a, b| a.union(b)) {
        // Paste here: the copied roots' top-left origin at the point.
        Some(b) if let Some(at) = here => {
            let p = to_comp * view.affine().inverse() * Point::new(at.x as f64, at.y as f64);
            [p.x - b.x0, p.y - b.y0]
        }
        Some(b) if !origins.iter().any(|p| shown.contains(*p)) => {
            let d = shown.center() - b.center();
            [d.x, d.y]
        }
        _ => [0.0, 0.0],
    };
    Some(copy::Placement { parent, beside: false, offset, share_entities: share })
}

/// A gesture's label when the nodes stand for clips (timeline segments
/// `projects` them, timeline.md §6): "retime slide", "trim clips". `None`
/// for ordinary nodes.
fn projected_label(doc: Tree<'_>, ids: &[NodeId], verb: &str) -> Option<String> {
    let subjects: Vec<NodeId> = ids.iter().filter_map(|&id| doc.relations_from(id).find(|r| r.rel == iron_document::RelKind::Projects).map(|r| r.to)).collect();
    let name = |id: NodeId| doc.get::<iron_document::facet::Name>(id).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
    let is_key = |id: NodeId| doc.live(id).is_some_and(|n| n.ty.name() == "key");
    match subjects.as_slice() {
        [] => None,
        // A key's diamond: the key moves, or goes ("move key of slide").
        [key] if is_key(*key) => {
            let clip = doc.live(*key).and_then(|n| n.parent).and_then(name).unwrap_or_else(|| "clip".into());
            Some(format!("{} key of {clip}", if verb == "retime" { "move" } else { verb }))
        }
        [clip] => Some(format!("{verb} {}", name(*clip).unwrap_or_else(|| "clip".into()))),
        many if many.iter().all(|&k| is_key(k)) => Some(format!("{} keys", if verb == "retime" { "move" } else { verb })),
        _ => Some(format!("{verb} clips")),
    }
}

fn type_label(doc: Tree<'_>, nodes: &[NodeId]) -> String {
    match nodes {
        [one] => doc.live(*one).map(|n| n.ty.name().to_owned()).unwrap_or_else(|| "node".into()),
        many => format!("{} nodes", many.len()),
    }
}

/// The container a chain's node sits in and its siblings there, with the
/// chain prefix that reaches them.
fn siblings(doc: Tree<'_>, views: &PanelViews, r: &Reach) -> (Vec<NodeId>, Vec<NodeId>) {
    let prefix = r.chain[..r.chain.len() - 1].to_vec();
    let roots = match prefix.last() {
        Some(&c) if nest::is_embed(doc, c) => composition::embedded(doc, c).map(|s| doc.children(s).to_vec()).unwrap_or_default(),
        Some(&c) if nest::reference(doc, c).is_some() => nest::reference(doc, c).map(|t| doc.children(t).to_vec()).unwrap_or_default(),
        Some(&c) => doc.children(c).to_vec(),
        None => views.get(&r.panel).map(|v| nest::panel_roots(doc, v)).unwrap_or_default(),
    };
    (prefix, roots)
}

/// Children of a node as chains: a group's children, an embed's content.
fn children(cx: &Resolver, r: &Reach) -> Vec<Reach> {
    let doc = cx.doc;
    let id = r.node();
    let kids = if nest::is_embed(doc, id) {
        composition::embedded(doc, id).map(|s| doc.children(s).to_vec()).unwrap_or_default()
    } else if let Some(t) = nest::reference(doc, id) {
        doc.children(t).to_vec()
    } else {
        doc.children(id).to_vec()
    };
    kids.into_iter()
        .flat_map(|k| {
            // Through a `through` node (a table's row) to its children.
            let mut chain = r.chain.clone();
            chain.push(k);
            let v = cx.values(&chain, chain.len() - 1);
            if v.is(Field::SELECT, "through") {
                children(cx, &Reach { panel: r.panel.clone(), chain })
            } else if v.selectable() {
                vec![Reach { panel: r.panel.clone(), chain }]
            } else {
                Vec::new()
            }
        })
        .collect()
}

fn queue_control(result: Result<(Vec<Op>, Option<NodeId>), String>, reaches: &[Reach], pending: &mut PendingTransactions, select: &mut Vec<NodeId>, events: &crate::host_events::HostEvents) {
    match result {
        Ok((ops, made)) => {
            if let Some(id) = made {
                let root = reaches[0].node().path().first().copied();
                *select = vec![root.filter(|_| reaches[0].node().is_expanded()).and_then(|m| NodeId::expanded(m,id)).unwrap_or(id)];
            }
            pending.0.push(TransactionInput { label: "place control pivot".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false });
        }
        Err(reason) => events.push(crate::host_events::EngineEvent::CommandFailed { id: "place-pivot".into(), reason }),
    }
}

fn control_name(geo: &Geo, id: NodeId) -> String {
    geo.doc().get::<iron_document::facet::Name>(id).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).unwrap_or("Control").to_owned()
}

fn control_handles(geo: &Geo, view: &PanelView, r: &Reach, k: f64) -> (Point, Point, Rect) {
    let at = view.affine() * geo.space(&r.chain).unwrap_or(Affine::IDENTITY) * geo.world(r.node()) * Point::ORIGIN;
    let width = label_outline(&control_name(geo,r.node()), (11.0*k) as f32).map_or(60.0*k, |(_,w)| w);
    let w = view.affine() * geo.space(&r.chain).unwrap_or(Affine::IDENTITY) * geo.world(r.node());
    let dy = w * Point::new(0.0,-1.0) - at;
    let tip = at + dy / dy.hypot().max(1e-9) * (34.0*k);
    (at, tip, Rect::new(at.x+16.0*k,at.y-22.0*k,at.x+26.0*k+width,at.y-3.0*k))
}

fn reachable_controls(geo: &Geo, view: &PanelView, reaches: &[Reach]) -> Vec<Reach> {
    let Some(comp) = view.composition else { return Vec::new() };
    let here: Vec<_> = reaches.iter().filter(|r| r.panel == view.panel).collect();
    // The empties under the composition's root, by its scoped index, not
    // every empty in the document (`EN-10`).
    let mut root = comp;
    while let Some(p) = geo.doc().live(root).and_then(|n| n.parent) {
        root = p;
    }
    let mut empties = geo.doc().nodes_of_type_in(root, iron_document::TypeId::lookup("empty").expect("registered"));
    empties.sort_unstable();
    empties.into_iter().filter_map(|e| {
        if geo.doc().facet(e, iron_document::FacetKind::Anchor).is_some() { return None; }
        let mut chain = vec![e];
        let mut up = e;
        while let Some(p) = geo.doc().live(up).and_then(|n| n.parent) {
            if p == comp { break; }
            chain.push(p); up = p;
        }
        if geo.doc().live(up).and_then(|n| n.parent) != Some(comp) { return None; }
        chain.reverse();
        if !here.iter().any(|r| r.node() == e) && target_index(&geo.contexts(), &chain, &here, false)+1 != chain.len() { return None; }
        Some(Reach { panel: view.panel.clone(), chain })
    }).collect()
}

/// The topmost hit under the pointer: its chain and how it was hit.
pub(crate) enum Source {
    Overlay(usize),
    World(usize),
    Embed3d,
}

pub(crate) fn top_hit(hits: &crate::PointerHits) -> Option<(Vec<NodeId>, Source)> {
    if let Some(h) = hits.overlay.first() {
        return Some((h.chain.clone(), Source::Overlay(0)));
    }
    if let Some(h) = hits.world3d.first() {
        return Some((h.chain.clone(), Source::World(0)));
    }
    (!hits.embed_chain.is_empty()).then(|| (hits.embed_chain.clone(), Source::Embed3d))
}

#[allow(clippy::too_many_arguments)]
/// The document side of the tool: the store, what it writes, and the
/// entities geometry reads.
#[derive(SystemParam)]
pub struct ToolDoc<'w> {
    store: ResMut<'w, DocumentStore>,
    gestures: ResMut<'w, GestureRequests>,
    pending: ResMut<'w, PendingTransactions>,
    history: ResMut<'w, crate::document_bridge::HistoryRequests>,
    map: Res<'w, NodeMap>,
    spatial: Res<'w, crate::document_bridge::SpatialScene>,
    drawables: Res<'w, crate::document_bridge::Drawables>,
    view_cameras: ResMut<'w, crate::document_bridge::ViewCameras>,
    keyboard: Res<'w, ButtonInput<KeyCode>>,
    geometry_revision: Res<'w, crate::document_bridge::GeometryRevision>,
    geometry_cache: ResMut<'w, SelectionGeometryCache>,
}

/// What the 3D side of the tool reads: cameras, planes, the 3D embeds'
/// views, and the window's density.
#[derive(SystemParam)]
pub struct Views3d<'w, 's> {
    cameras: DragCameras<'w, 's>,
    planes: manipulate::Planes<'w, 's>,
    panel_cams: Query<'w, 's, (Entity, &'static crate::bevy_app::scene3d::PanelCamera)>,
    embed_cams: Query<'w, 's, (Entity, &'static crate::bevy_app::scene3d::EmbedCam)>,
    embed_views: Res<'w, crate::document_bridge::EmbedViews>,
    image_assets: Option<Res<'w, crate::document_bridge::ImageAssets>>,
    dpr: Res<'w, crate::Dpr>,
}

pub fn select_tool_system(
    events: Res<crate::host_events::HostEvents>,
    pointer: Res<crate::PointerState>,
    hits: Res<crate::PointerHits>,
    time: Res<Time<Real>>,
    mut tool: ResMut<SelectTool>,
    mut keys: ResMut<ToolKeys>,
    mut sel: ResMut<crate::SelectionState>,
    views: Res<PanelViews>,
    active: Res<ActiveTool>,
    docp: ToolDoc,
    v3d: Views3d,
    mut clipboard: ResMut<Clipboard>,
    origin: Res<crate::document_bridge::DocumentOrigin>,
    (pen, mut edit, focus, mut menu): (Res<crate::bevy_app::pen::PenTool>, ResMut<PathEdit>, Res<crate::bevy_app::view_focus::ViewFocus>, ResMut<crate::bevy_app::commands::MenuRequest>),
) {
    let tool = &mut *tool;
    // The hovered view's tolerances (`tolerance.*`, its focus context).
    let tol = focus.tolerances(hits.panel.as_deref());
    let ToolDoc { mut store, mut gestures, mut pending, mut history, map, spatial, drawables, mut view_cameras, keyboard, geometry_revision, mut geometry_cache } = docp;
    // A load (which renews the origin) replaced the document under a
    // stroke: its model id is the old document's, so the stroke just stops,
    // with no move, cancel or end sent into the new one.
    if origin.is_changed() && matches!(tool.gesture, Gesture::Stroke { .. }) {
        tool.gesture = Gesture::Idle;
    }
    // What the last paste or duplicate made becomes the selection once it
    // exists (its reach is found below, like any selection made elsewhere).
    if !tool.select_when_live.is_empty() && tool.select_when_live.iter().all(|&id| store.0.tree().is_live(id)) {
        let ids = std::mem::take(&mut tool.select_when_live);
        tool.reach.retain(|id, _| ids.contains(id));
        sel.selected = ids;
    }
    let space = keyboard.pressed(KeyCode::Space);
    let Views3d { cameras, planes, panel_cams, embed_cams, embed_views, image_assets, dpr } = v3d;
    let k = dpr.0;
    // Keep a reach for every selected node, dropping the rest.
    {
        let doc = store.0.tree();
        tool.reach.retain(|id, r| sel.selected.contains(id) && r.chain.iter().all(|&n| doc.live(n).is_some()));
        for &id in &sel.selected {
            if !tool.reach.contains_key(&id)
                && let Some(r) = find_reach(doc, &views, id)
            {
                tool.reach.insert(id, r);
            }
        }
        if tool.hover.as_ref().is_some_and(|h| h.chain.iter().any(|&n| doc.live(n).is_none())) {
            tool.hover = None;
        }
        // Editing lasts while its path is the whole selection, and a path
        // with point nodes (or about to be: a rect's conversion or a packed
        // path's expansion still pending). Undoing the expansion leaves.
        if let Some(r) = &edit.reach {
            let id = r.node();
            let converting = pending.0.iter().any(|t| t.ops.iter().any(|o| matches!(o, Op::Create { id: c, .. } if *c == id) || matches!(o, Op::Set { id: c, path, .. } if *c == id && path.facet == iron_document::FacetKind::PathShape)));
            let editable = doc.facet(id, iron_document::FacetKind::PathShape).is_some() && iron_document::contour::packed(doc, id).is_none() && !iron_document::contour::bound(doc, id);
            if sel.selected != [id] || !(editable || converting) {
                *edit = PathEdit::default();
            } else if !edit.is_empty() && !matches!(tool.gesture, Gesture::Edit(_)) {
                // Points deleted or undone, edges no longer segments.
                let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
                let edges: Vec<(NodeId, NodeId)> = if edit.edges.is_empty() { Vec::new() } else { geo.edges(id).into_iter().map(|e| (e.0, e.1)).collect() };
                edit.retain(|p| doc.live(p).is_some(), |a, b| edges.contains(&(a, b)));
            }
        }
    }

    let mods = |bit: u8| match bit {
        MOD_SHIFT => pointer.modifiers.shift,
        MOD_ALT => pointer.modifiers.alt,
        _ => pointer.modifiers.ctrl || pointer.modifiers.meta,
    };

    // Keys and commands, in order.
    let mut menu_asked = false;
    for (key, m) in std::mem::take(&mut keys.0) {
        let shift = m & MOD_SHIFT != 0;
        let reaches = selected_reaches(&sel, tool);
        if matches!(key.as_str(), "create-control" | "place-pivot") {
            let ids: Vec<_> = reaches.iter().map(Reach::node).collect();
            let relocate = key == "place-pivot";
            let checked = if relocate {
                ids.first().filter(|_| ids.len() == 1).ok_or("Select one control".to_owned()).and_then(|&id| iron_document::author::relocate_pivot(&store.0, id, store.0.local_affine(id).translation()).map(|_| ()))
            } else { iron_document::author::create_control(&store.0, &ids, None).map(|_| ()) };
            match checked {
                Ok(()) if reaches.first().and_then(|r| views.get(&r.panel)).is_some_and(|v| v.dims == Dims::Two) => {
                    tool.placement = Some(PivotPlacement { reaches, relocate, version: store.0.authored().version() });
                    *edit = PathEdit::default();
                    events.push(crate::host_events::EngineEvent::ControlState { placing: if relocate { "pivot" } else { "create" }.into(), visible: !tool.controls_hidden });
                }
                other => events.push(crate::host_events::EngineEvent::CommandFailed { id: key.clone(), reason: other.err().unwrap_or_else(|| "Controls need a 2D canvas".into()) }),
            }
            continue;
        }
        if key == "show-controls" {
            tool.controls_hidden = !tool.controls_hidden;
            events.push(crate::host_events::EngineEvent::ControlState { placing: tool.placement.as_ref().map_or("", |p| if p.relocate { "pivot" } else { "create" }).into(), visible: !tool.controls_hidden });
            continue;
        }
        if tool.placement.is_some() && matches!(key.as_str(), "escape" | "cancel-pivot" | "undo" | "redo" | "pivot-centre") {
            if key == "pivot-centre" {
                let p = tool.placement.as_ref().expect("checked");
                let ids: Vec<_> = p.reaches.iter().map(Reach::node).collect();
                let result = if p.relocate {
                    let id = ids[0];
                    let centre = store.0.extent(id).map(|r| [r.center().x, r.center().y]).unwrap_or(store.0.local_affine(id).translation());
                    iron_document::author::relocate_pivot(&store.0, id, centre).map(|ops| (ops, None))
                } else { iron_document::author::create_control(&store.0, &ids, None).map(|(ops, id)| (ops, Some(id))) };
                queue_control(result, &p.reaches, &mut pending, &mut tool.select_when_live, &events);
            }
            tool.placement = None;
            tool.pivot_preview = None;
            tool.pivot_guides.clear();
            events.push(crate::host_events::EngineEvent::ControlState { placing: "".into(), visible: !tool.controls_hidden });
            if key != "undo" && key != "redo" { continue; }
        }
        // A command that is one transaction (`commands::plan`).
        let ids: Vec<NodeId> = reaches.iter().map(|r| r.node()).collect();
        let two_d = hits.panel.as_deref().and_then(|p| views.get(p)).or_else(|| reaches.first().and_then(|r| views.get(&r.panel))).is_some_and(|v| v.dims == Dims::Two);
        let planned = crate::bevy_app::commands::plan(&key, &crate::bevy_app::commands::Situation { store: &store.0, selected: &ids, two_d });
        if let Some(planned) = planned {
            match planned {
                Ok(p) => {
                    if !p.select.is_empty() {
                        tool.select_when_live = p.select;
                    }
                    pending.0.push(p.input);
                }
                Err(reason) => {
                    info!("{key}: {reason}");
                    events.push(crate::host_events::EngineEvent::CommandFailed { id: key.clone(), reason });
                }
            }
            continue;
        }
        let doc = store.0.tree();
        // Inside a container that navigates (`keys.nav`: a stack's list, a
        // table's grid; ARIA's composites, affordances.md §5.7), arrows, Tab
        // and Enter move among its items; elsewhere they keep their
        // free-canvas meanings below.
        let navigates = matches!(key.as_str(), "arrowleft" | "arrowright" | "arrowup" | "arrowdown" | "tab" | "enter") && matches!(tool.gesture, Gesture::Idle) && edit.reach.is_none() && reaches.len() == 1;
        let action = navigates
            .then(|| interaction::key(&store.0.resolver(), &reaches[0].chain, &key, shift, m & MOD_ALT != 0, &|t| store.0.table_grid(t).map(|g| g.cells.clone())))
            .flatten();
        if let Some(action) = action {
            match action {
                interaction::KeyAction::Select(chain) => set_selection(&mut sel, tool, vec![Reach { panel: reaches[0].panel.clone(), chain }]),
                interaction::KeyAction::Reorder { id, order } => {
                    let label = format!("reorder {}", type_label(doc, &[id]));
                    pending.0.push(TransactionInput { label, actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![Op::Reorder { id, order }], exact: false });
                }
                interaction::KeyAction::Edit(chain) => tool.enter_edit = chain.last().map(|&n| (n, None)),
                interaction::KeyAction::AddRow(table) => match iron_document::table::edit_ops(&store.0, table, "add_row", &[]) {
                    Ok((ops, label)) => {
                        // The new row's first cell, once it exists.
                        let text = iron_document::TypeId::lookup("text").expect("registered");
                        tool.select_when_live = ops.iter().find_map(|o| match o { Op::Create { id, ty, .. } if *ty == text => Some(*id), _ => None }).into_iter().collect();
                        pending.0.push(TransactionInput { label, actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false });
                    }
                    Err(e) => info!("add row: {e}"),
                },
                interaction::KeyAction::Stay => {}
            }
            continue;
        }
        match key.as_str() {
            // In key order with everything above (`engine_api::history_request`).
            "undo" => history.0.push(crate::document_bridge::HistoryOp::Undo),
            "redo" => history.0.push(crate::document_bridge::HistoryOp::Redo),
            "escape" if !matches!(tool.gesture, Gesture::Idle) => {
                // Esc mid-gesture puts everything back, an Alt-drag's
                // copies included.
                tool.owned = None;
                match std::mem::take(&mut tool.gesture) {
                    Gesture::Edit(Manip::Plug(d)) => store.0.cancel_plug(d.plugging),
                    Gesture::Edit(m) => {
                        m.end(&mut store.0);
                        store.0.cancel_gesture();
                        if let Some(v) = m.duplicate() {
                            store.0.retract(v, 0);
                        }
                    }
                    Gesture::Sequence(_) => store.0.set_layout_preview(None),
                    Gesture::Drive(_) | Gesture::Ends(_) | Gesture::Action { .. } | Gesture::Orbit { .. } => store.0.cancel_gesture(),
                    g @ Gesture::Stroke { .. } => stroke_cancel(&mut store.0, &g, &mods),
                    _ => {}
                }
                tool.marquee = None;
            }
            // Esc leaves an entered 3D embed's orbit, keeping it selected.
            "escape" if tool.orbiting.is_some() => tool.orbiting = None,
            // Esc leaves editing a path, keeping it selected.
            "escape" if edit.reach.is_some() => *edit = PathEdit::default(),
            // Enter edits a lone node's points where its context says editing
            // means points: a path's at once, a rect's or an ellipse's once
            // it is a path.
            "enter" if !shift && edit.reach.is_none() && reaches.len() == 1 && doc.facet(reaches[0].node(), iron_document::FacetKind::PathShape).is_some() && store.0.resolver().get(&reaches[0].chain, reaches[0].chain.len() - 1, Field::EDIT) == "points" => {
                expand_points(&store.0, &mut pending, reaches[0].node());
                *edit = PathEdit::of(reaches[0].clone());
            }
            "escape" | "enter" if key == "escape" || shift => {
                // Up a level: each node's container, or nothing at the top.
                let mut up: Vec<Reach> = Vec::new();
                for r in &reaches {
                    // Up past any `through` node (a row, to its table).
                    let n = interaction::up(&store.0.resolver(), &r.chain);
                    if r.chain.len() > 1 {
                        let p = Reach { panel: r.panel.clone(), chain: r.chain[..n].to_vec() };
                        if !up.contains(&p) {
                            up.push(p);
                        }
                    }
                }
                set_selection(&mut sel, tool, up);
            }
            "enter" if reaches.len() == 1 && iron_document::shape::convertible(&store.0, reaches[0].node()) && store.0.resolver().get(&reaches[0].chain, reaches[0].chain.len() - 1, Field::EDIT) == "points" => {
                if edit_as_path(&store.0, &mut pending, reaches[0].node(), &events) {
                    *edit = PathEdit::of(reaches[0].clone());
                }
            }
            "enter" => {
                let cx = store.0.resolver();
                let down: Vec<Reach> = reaches.iter().flat_map(|r| children(&cx, r)).collect();
                if !down.is_empty() {
                    set_selection(&mut sel, tool, down);
                }
            }
            "tab" => {
                let Some(r) = reaches.first() else { continue };
                let (prefix, roots) = siblings(doc, &views, r);
                let Some(i) = roots.iter().position(|&n| n == r.node()) else { continue };
                let n = roots.len();
                let next = roots[if shift { (i + n - 1) % n } else { (i + 1) % n }];
                let mut chain = prefix;
                chain.push(next);
                set_selection(&mut sel, tool, vec![Reach { panel: r.panel.clone(), chain }]);
            }
            // A right-click: answered once the hover is known (below).
            "menu" => menu_asked = true,
            "select-all" => {
                let (panel, prefix, roots) = match reaches.first() {
                    Some(r) => {
                        let (p, roots) = siblings(doc, &views, r);
                        (r.panel.clone(), p, roots)
                    }
                    None => {
                        let Some(v) = hits.panel.as_deref().and_then(|p| views.get(p)).filter(|v| v.dims == Dims::Two) else { continue };
                        (v.panel.clone(), Vec::new(), nest::panel_roots(doc, v))
                    }
                };
                let cx = store.0.resolver();
                let all = roots
                    .into_iter()
                    .map(|n| {
                        let mut chain = prefix.clone();
                        chain.push(n);
                        Reach { panel: panel.clone(), chain }
                    })
                    .filter(|r| selectable(&cx, &r.chain))
                    .collect();
                set_selection(&mut sel, tool, all);
            }
            "duplicate" => match copy::duplicate(&store.0, &sel.selected) {
                Ok(pasted) => {
                    for note in &pasted.notes {
                        info!("duplicate: {note}");
                    }
                    let label = format!("duplicate {}", type_label(doc, &sel.selected));
                    pending.0.push(TransactionInput { label, actor: Actor::Human, ts: 0, idempotency_key: None, ops: pasted.ops, exact: false });
                    tool.select_when_live = pasted.roots;
                }
                Err(e) => info!("duplicate: {e}"),
            },
            "copy" | "cut" => {
                let text = match copy::fragment(&store.0, &sel.selected, &origin.clipboard) {
                    Ok(frag) => {
                        for note in &frag.dropped {
                            info!("copy: {note}");
                        }
                        frag.to_text()
                    }
                    Err(e) => {
                        info!("copy: {e}");
                        String::new()
                    }
                };
                events.clipboard(text.clone());
                if key == "cut" && !text.is_empty() {
                    let ops = outermost(doc, &sel.selected).into_iter().map(|id| Op::Delete { id }).collect();
                    let label = format!("cut {}", type_label(doc, &sel.selected));
                    pending.0.push(TransactionInput { label, actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false });
                    set_selection(&mut sel, tool, Vec::new());
                    clipboard.cut = Some(text);
                } else if key == "copy" {
                    clipboard.cut = None;
                }
            }
            // Copy as SVG: the selection's SVG as clipboard text, for pasting
            // into Figma, a browser or a file.
            "copy-svg" => {
                let text = match iron_svg::export(&store.0, &iron_svg::Scope::Nodes(sel.selected.clone())) {
                    Ok(out) => {
                        for cut in &out.cuts {
                            info!("copy as SVG: {cut}");
                        }
                        out.svg
                    }
                    Err(e) => {
                        info!("copy as SVG: {e}");
                        String::new()
                    }
                };
                events.clipboard(text);
            }
            // Delete takes the selected points out of the path being edited,
            // which stays joined across each gap, as one transaction. Two
            // points at least stay in each contour: the first ones picked go
            // while more than two are left. Selected edges stay (opening a
            // contour at an edge is not built); the path is never deleted.
            "delete" | "backspace" if edit.reach.is_some() && !edit.is_empty() => {
                let ops = delete_points_ops(doc, &edit.points);
                if !ops.is_empty() {
                    let label = if ops.len() == 1 { "delete point" } else { "delete points" };
                    pending.0.push(TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false });
                }
                edit.clear();
            }
            "delete" | "backspace" => {
                // What deleting removes is the context's (`affords.delete`):
                // the node, or what it figures (a schematic's part and its
                // wires, `parts::delete_subject_ops`).
                let cx = store.0.resolver();
                let mut ops: Vec<Op> = Vec::new();
                for &id in sel.selected.iter().filter(|&&id| !sel.selected.iter().any(|&o| o != id && doc.descendants(o).contains(&id))) {
                    let chain = iron_document::contexts::chain_of(doc, id);
                    let subject = !chain.is_empty() && cx.get(&chain, chain.len() - 1, Field::DELETE) == "subject";
                    let more = if subject { iron_document::parts::delete_subject_ops(doc, id) } else { vec![Op::Delete { id }] };
                    for op in more {
                        if !ops.contains(&op) {
                            ops.push(op);
                        }
                    }
                }
                if ops.is_empty() {
                    continue;
                }
                let label = projected_label(doc, &sel.selected, "delete").unwrap_or_else(|| format!("delete {}", type_label(doc, &sel.selected)));
                pending.0.push(TransactionInput { label, actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false });
                set_selection(&mut sel, tool, Vec::new());
            }
            "arrowleft" | "arrowright" | "arrowup" | "arrowdown" if matches!(tool.gesture, Gesture::Idle) => {
                let step = if shift { 10.0 } else { 1.0 };
                let d = match key.as_str() {
                    "arrowleft" => (-step, 0.0),
                    "arrowright" => (step, 0.0),
                    "arrowup" => (0.0, -step),
                    _ => (0.0, step),
                };
                let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
                let mut parts = Vec::new();
                let mut moved = Vec::new();
                let panels: Vec<String> = reaches.iter().map(|r| r.panel.clone()).collect();
                for panel in panels.iter().take(1) {
                    for r in movers(&reaches, panel) {
                        geo.parts(&r.chain, false, &mut parts);
                        moved.push(r.node());
                    }
                }
                let writes: Vec<(NodeId, &'static str, f64)> = parts.iter().flat_map(|p| p.apply(Affine::translate(d), false)).collect();
                let label = format!("nudge {}", type_label(doc, &moved));
                preview_writes(&mut store.0, writes);
                gestures.0.push(GestureRequest::Commit(label));
            }
            _ => {}
        }
    }

    // Pasted text is an Iron fragment or SVG (plans/specs/svg-import-export.md);
    // an import from the driver arrives already parsed. Each is placed like a
    // paste and applied as one transaction.
    let mut arrivals: Vec<(Fragment, bool, &'static str, Option<Vec2>)> = std::mem::take(&mut clipboard.imports).into_iter().map(|f| (f, false, "import SVG", None)).collect();
    for (text, at) in std::mem::take(&mut clipboard.pastes) {
        if iron_svg::is_svg_text(&text) {
            match iron_svg::import(&text) {
                Ok(imported) => {
                    for cut in &imported.cuts {
                        info!("import SVG: {cut}");
                    }
                    arrivals.push((imported.fragment, false, "import SVG", at));
                }
                Err(e) => warn!("import SVG: {e}"),
            }
            continue;
        }
        if text.contains('\t') && !Fragment::is_fragment_text(&text) {
            // A spreadsheet's cells (layout-and-tables.md §5.1): into the
            // selected table from the selected cell, or a new table.
            let rows = iron_document::table::from_tsv(&text);
            if let Some((t, n)) = sel.selected.iter().find_map(|&n| iron_document::table::table_of(store.0.tree(), n).map(|t| (t, n))) {
                match iron_document::table::paste_ops(&store.0, t, (n != t).then_some(n), &rows) {
                    Ok(ops) => pending.0.push(TransactionInput { label: "paste into table".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }),
                    Err(e) => warn!("paste into table: {e}"),
                }
                continue;
            }
            let view = hits.panel.as_deref().and_then(|p| views.get(p)).filter(|v| v.dims == Dims::Two).or_else(|| views.0.iter().find(|v| v.dims == Dims::Two));
            let Some(view) = view else { continue };
            let r = view.rect;
            let c = view.affine().inverse() * Point::new((r.x + r.w * 0.5) as f64, (r.y + r.h * 0.5) as f64);
            match iron_document::table::fragment(rows, [c.x, c.y]) {
                Ok(f) => arrivals.push((f, false, "paste table", at)),
                Err(e) => warn!("paste table: {e}"),
            }
            continue;
        }
        if !Fragment::is_fragment_text(&text) {
            // Anything else is words: a text node, centred in the view the
            // pointer is over (Figma's paste of plain text).
            if text.trim().is_empty() {
                continue;
            }
            let view = hits.panel.as_deref().and_then(|p| views.get(p)).filter(|v| v.dims == Dims::Two).or_else(|| views.0.iter().find(|v| v.dims == Dims::Two));
            let Some(view) = view else { continue };
            let r = view.rect;
            let c = view.affine().inverse() * Point::new((r.x + r.w * 0.5) as f64, (r.y + r.h * 0.5) as f64);
            match iron_document::text::fragment(&text, [c.x, c.y], iron_document::Slot::Const(iron_document::Value::Color([0.0, 0.0, 0.0, 1.0]))) {
                Ok(f) => arrivals.push((f, false, "paste text", at)),
                Err(e) => warn!("paste text: {e}"),
            }
            continue;
        }
        let frag = match Fragment::from_text(&text) {
            Ok(f) => f,
            Err(e) => {
                warn!("paste: {e}");
                continue;
            }
        };
        let share = clipboard.cut.as_deref() == Some(text.as_str());
        if share {
            clipboard.cut = None;
        }
        arrivals.push((frag, share, "paste", at));
    }
    for (frag, share, verb, here) in arrivals {
        let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
        let reaches = selected_reaches(&sel, tool);
        let Some(place) = paste_placement(&geo, &hits, &views, &reaches, &frag, share, here) else {
            info!("{verb}: no 2D view to paste into");
            continue;
        };
        match copy::paste(&store.0, &frag, &place, &origin.clipboard) {
            Ok(pasted) => {
                for note in pasted.notes.iter().chain(&frag.dropped) {
                    info!("{verb}: {note}");
                }
                let label = if verb == "paste" { format!("paste {}", type_label(Tree::authored_only(&frag.doc), &frag.roots)) } else { verb.to_owned() };
                pending.0.push(TransactionInput { label, actor: Actor::Human, ts: 0, idempotency_key: None, ops: pasted.ops, exact: false });
                tool.select_when_live = pasted.roots;
            }
            Err(e) => warn!("{verb}: {e}"),
        }
    }

    // Middle-drag pans the 2D view it began over, as in Figma, whatever the
    // tool. While it does, nothing hovers.
    match (pointer.buttons.middle, &tool.middle) {
        (true, None) => {
            let view = hits.panel.as_deref().and_then(|p| views.get(p)).filter(|v| v.dims == Dims::Two);
            tool.middle = Some(view.map(|v| MiddlePan {
                panel: v.panel.clone(),
                start: pointer.screen,
                pan: view_cameras.0.get(&v.panel).map_or(Vec2::ZERO, |c| c.pan),
            }));
        }
        (true, Some(Some(m))) => {
            let (panel, start, pan) = (m.panel.clone(), m.start, m.pan);
            if views.get(&panel).is_some_and(|v| drag_pan_timeline(&mut store.0, v, pointer.screen - start)) {
                if let Some(Some(m)) = tool.middle.as_mut() {
                    m.start = pointer.screen;
                }
            } else {
                view_cameras.0.entry(panel).or_default().pan = pan + (pointer.screen - start);
            }
        }
        (false, Some(_)) => tool.middle = None,
        _ => {}
    }
    if matches!(tool.middle, Some(Some(_))) && matches!(tool.gesture, Gesture::Idle) {
        tool.hover = None;
        if sel.hovered.is_some() {
            sel.hovered = None;
        }
        if tool.cursor != "grabbing" {
            events.cursor("grabbing".into());
            tool.cursor = "grabbing".into();
        }
        return;
    }

    if *active != ActiveTool::Select && tool.placement.take().is_some() {
        tool.pivot_preview = None;
        tool.pivot_guides.clear();
        events.push(crate::host_events::EngineEvent::ControlState { placing: "".into(), visible: !tool.controls_hidden });
    }
    // Another tool has the pointer (`pen`, `shape_tool`); a gesture already
    // under way finishes.
    if *active != ActiveTool::Select && matches!(tool.gesture, Gesture::Idle) {
        if tool.hover.take().is_some() || sel.hovered.is_some() {
            sel.hovered = None;
        }
        let want = match *active {
            ActiveTool::Pen if pen.hover == crate::bevy_app::pen::PenHover::Close => "pen-close",
            ActiveTool::Pen if pen.hover == crate::bevy_app::pen::PenHover::Add => "pen-add",
            ActiveTool::Pen if pen.hover == crate::bevy_app::pen::PenHover::Remove => "pen-remove",
            ActiveTool::Pen => "pen",
            ActiveTool::Text => "text",
            _ => "crosshair",
        };
        if tool.cursor != want {
            events.cursor(want.into());
            tool.cursor = want.into();
        }
        return;
    }

    let now = time.elapsed_secs_f64();
    let screen = Point::new(pointer.screen.x as f64, pointer.screen.y as f64);
    let pointer_at = hits.panel.clone().map(|p| (p, screen));
    if tool.pointer_at != pointer_at {
        tool.pointer_at = pointer_at;
    }
    let doc_point = |v: &PanelView| v.affine().inverse() * screen;

    if let Some(p) = &tool.placement {
        let ids: Vec<_> = p.reaches.iter().map(Reach::node).collect();
        if ids != sel.selected || p.version != store.0.authored().version() || *active != ActiveTool::Select || views.get(&p.reaches[0].panel).is_none() {
            tool.placement = None;
            tool.pivot_preview = None;
            tool.pivot_guides.clear();
            events.push(crate::host_events::EngineEvent::ControlState { placing: "".into(), visible: !tool.controls_hidden });
        }
    }
    if let Some(p) = &tool.placement {
        let view = views.get(&p.reaches[0].panel).expect("live placement view");
        if hits.panel.as_deref() == Some(&view.panel) && !space {
            let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
            let mut at = doc_point(view);
            tool.pivot_guides.clear();
            if !tool.snap_off && !mods(MOD_META) {
                let mut targets = Vec::new();
                let prefix = &p.reaches[0].chain[..p.reaches[0].chain.len()-1];
                let roots = prefix.last().map_or_else(|| nest::panel_roots(geo.doc(), view), |&n| geo.doc().children(n).to_vec());
                let mut candidates: Vec<Vec<NodeId>> = roots.into_iter().map(|n| { let mut c = prefix.to_vec(); c.push(n); c }).collect();
                let mut i = 0;
                while i < candidates.len() {
                    let chain = candidates[i].clone();
                    let n = *chain.last().expect("candidate");
                    if geo.ty(n) == "empty" || geo.ty(n) == "group" {
                        for &child in geo.doc().children(n).iter() { let mut c = chain.clone(); c.push(child); candidates.push(c); }
                    }
                    i += 1;
                }
                for chain in candidates {
                    let n = *chain.last().expect("candidate");
                    if let Some(b) = snap_box(&geo, &chain) { targets.push(b); }
                    let Some(space) = geo.space(&chain) else { continue };
                    let world = space * geo.world(n);
                    if geo.ty(n) == "empty" { let c = world * Point::ORIGIN; targets.push(Rect::from_points(c, c)); }
                    if geo.is_points(n) {
                        for (_, q, _, _) in geo.points(n) { let c = world * q; targets.push(Rect::from_points(c,c)); }
                    }
                }
                let snap = iron_spatial::snap::Targets::new(targets).snap(Rect::from_points(at, at), SNAP_REACH * k / view.affine().as_coeffs()[0].hypot(view.affine().as_coeffs()[1]).max(1e-9), [true,true]);
                at += snap.delta; tool.pivot_guides = snap.guides;
            }
            tool.pivot_preview = Some((view.panel.clone(), at));
            if pointer.just_pressed_left {
                let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
                let id = p.reaches[0].node();
                let parent = geo.doc().live(id).and_then(|n| n.parent);
                let map = geo.space(&p.reaches[0].chain).unwrap_or(Affine::IDENTITY) * parent.map_or(Affine::IDENTITY, |n| geo.world(n));
                let local = map.inverse() * at;
                let ids: Vec<_> = p.reaches.iter().map(Reach::node).collect();
                let result = if p.relocate { iron_document::author::relocate_pivot(&store.0, id, [local.x, local.y]).map(|ops| (ops, None)) }
                    else { iron_document::author::create_control(&store.0, &ids, Some([local.x, local.y])).map(|(ops,id)| (ops,Some(id))) };
                queue_control(result, &p.reaches, &mut pending, &mut tool.select_when_live, &events);
                tool.placement = None; tool.pivot_preview = None; tool.pivot_guides.clear();
                events.push(crate::host_events::EngineEvent::ControlState { placing: "".into(), visible: !tool.controls_hidden });
            }
        }
        if tool.cursor != "crosshair" { events.cursor("crosshair".into()); tool.cursor = "crosshair".into(); }
        return;
    }

    // ---- The 3D gizmo and image-plane crop handles ----
    // While the selection is meshes in one 3D view, the transform gizmo
    // sits on them, fed the pointer every frame; a press on one of its
    // handles is a gizmo edit. A single selected image plane also exposes
    // perimeter crop handles, which hide the gizmo while dragged.
    {
        let reaches = selected_reaches(&sel, tool);
        let want = gizmo_target(store.0.tree(), &reaches, &views, &panel_cams, &embed_cams, &embed_views);
        let editing = matches!(tool.gesture, Gesture::Edit(Manip::Gizmo { .. }));
        let cropping = matches!(tool.gesture, Gesture::Edit(Manip::Crop(_)));
        match want.as_ref() {
            Some((panel, camera, targets, clip)) if *active == ActiveTool::Select && !cropping => {
                if !editing && tool.gizmo.as_ref().is_none_or(|g| g.panel != *panel || g.camera != *camera || g.targets != *targets) {
                    tool.gizmo = Some(Gizmo3d::new(panel.clone(), *camera, targets.clone()));
                }
                if !tool.gizmo.as_mut().is_some_and(|g| g.frame(&store.0, &pointer, &cameras, *clip, k as f32, editing)) {
                    tool.gizmo = None;
                }
            }
            _ if !editing => tool.gizmo = None,
            _ => {}
        }
        let gizmo_hot_now = tool.gizmo.as_ref().is_some_and(|g| g.focused());
        let active_crop = match &tool.gesture {
            Gesture::Edit(Manip::Crop(c)) => Some(c),
            _ => None,
        };
        tool.image_crop = crop::frame(
            &store.0,
            want.as_ref(),
            &cameras,
            image_assets.as_deref(),
            &pointer,
            *active == ActiveTool::Select,
            gizmo_hot_now,
            active_crop,
            k * tol.hit,
        );
    }
    let gizmo_hot = tool.gizmo.as_ref().is_some_and(|g| g.focused());

    // ---- Press ----
    if pointer.just_pressed_left && matches!(tool.gesture, Gesture::Idle) {
        tool.hover = None;
        tool.press_panel = hits.panel.clone();
        let view = hits.panel.as_deref().and_then(|p| views.get(p)).cloned();
        let reaches = selected_reaches(&sel, tool);
        let double = tool.last_press.is_some_and(|(t, p)| now - t <= tol.double_click && p.distance(pointer.screen) <= DOUBLE_CLICK.1);
        tool.last_press = Some((now, pointer.screen));
        'press: {
            let Some(view) = view else { break 'press };
            // Space held: the press pans the view instead.
            if space && view.dims == Dims::Two {
                let pan = view_cameras.0.get(&view.panel).map_or(Vec2::ZERO, |c| c.pan);
                tool.gesture = Gesture::Pan { panel: view.panel.clone(), start: pointer.screen, pan };
                break 'press;
            }
            // The gizmo's handles come before everything under them.
            if gizmo_hot && let Some(g) = &tool.gizmo {
                let targets = g.targets.clone();
                store.0.begin_gesture(&targets);
                tool.gesture = Gesture::Edit(Manip::Gizmo { targets, kind: None });
                break 'press;
            }
            // A selected image plane's perimeter crop handles.
            if let Some(drag) = crop::begin_drag(&mut store.0, tool.image_crop.as_ref(), &pointer, &cameras) {
                tool.gesture = Gesture::Edit(Manip::Crop(drag));
                break 'press;
            }
            let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
            // The Library tab (a session composition): a press takes the
            // entry under it; nothing there is edited. Other session
            // compositions (the timeline, timeline.md) edit what they
            // project through their bindings, like any view.
            let library = view.composition.is_some_and(|c| {
                c.is_session() && geo.doc().get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(iron_document::standard::LIBRARY)
            });
            if library {
                if let Some((chain, _)) = top_hit(&hits)
                    && let Some(key) = geo.doc().get::<iron_document::facet::Name>(chain[0]).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned)
                {
                    tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Library { key, click: Click::Keep } };
                }
                break 'press;
            }
            // A pin of the selected component: a drag draws a line from it,
            // before the box's grips (a pin sits on the box's edge).
            if *active == ActiveTool::Select
                && view.dims == Dims::Two
                && focus.chrome(&view.panel).component
                && let [r] = movers(&reaches, &view.panel)[..]
                && let Some(pin) = crate::bevy_app::links::pin_at(&crate::bevy_app::links::pins_of(&geo, &view, r, k), screen, k).cloned()
            {
                tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Link { pin, click: Click::Keep } };
                break 'press;
            }
            // The path being edited: its shown handles, points and segments
            // come first. A handle writes its point's `handles` leaves, and a
            // point Cmd-dragged pulls out fresh mirrored handles (Figma's).
            // A point or a segment (an edge) is picked, Shift adding it to
            // or taking it from the selection, and a drag moves every
            // selected point and both ends of every selected edge through
            // the store, as one transaction. A drag on the path's fill or on
            // empty space draws a marquee over its points; a click there
            // clears them (on empty space it also leaves editing), and a
            // press on anything else leaves editing and goes on as a plain
            // press.
            if view.dims == Dims::Two
                && let Some(r) = edit.path_in(&view.panel).cloned()
                && geo.is_points(r.node())
                && let Some(space) = geo.space(&r.chain)
            {
                let path = r.node();
                let to_screen = view.affine() * space * geo.world(path);
                let points = geo.points(path);
                let shift = mods(MOD_SHIFT);
                let mut handle: Option<(NodeId, Point, bool, kurbo::Vec2, kurbo::Vec2)> = None;
                for (pid, out) in geo.shown_handles(path, &edit.points) {
                    let Some(&(_, p, hi, ho)) = points.iter().find(|q| q.0 == pid) else { continue };
                    if handle.is_none() && (to_screen * (p + if out { ho } else { hi })).distance(screen) <= POINT_HIT * k {
                        handle = Some(if out { (pid, p, out, ho, hi) } else { (pid, p, out, hi, ho) });
                    }
                }
                // The other handle mirrors as it did before the press; Alt
                // breaks them apart, and they stay broken after.
                if let Some((point, at, out, mine, other)) = handle {
                    store.0.begin_gesture(&[point]);
                    let mirror = manipulate::Mirror::of(mine, other);
                    tool.gesture = Gesture::Edit(Manip::PathHandle { point, out, to_local: to_screen.inverse(), at, other, mirror });
                    break 'press;
                }
                let on_point = points.iter().find(|q| (to_screen * q.1).distance(screen) <= POINT_HIT * k).map(|q| (q.0, q.1));
                match on_point {
                    // Cmd (or Ctrl) on a point: a drag pulls out fresh
                    // mirrored handles, a click takes its handles away,
                    // making it a corner (Figma's).
                    Some((point, at)) if mods(MOD_META) => {
                        edit.only(EditPart::Point(point));
                        tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::PathCorner { point, at, to_local: to_screen.inverse() } };
                        break 'press;
                    }
                    Some((point, _)) => {
                        let click = edit.press(EditPart::Point(point), shift);
                        tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::PathParts { click } };
                        break 'press;
                    }
                    None => {}
                }
                if let Some((i, j, t)) = geo.segment_at(path, to_screen, screen, POINT_HIT * k) {
                    let (a, b) = (points[i].0, points[j].0);
                    // Cmd on a segment bends it.
                    if mods(MOD_META)
                        && let Some((.., curve)) = geo.segments(path).into_iter().find(|s| (s.0, s.1) == (i, j))
                    {
                        edit.clear();
                        store.0.begin_gesture(&[a, b]);
                        tool.gesture = Gesture::Edit(Manip::Bend { a, b, curve, t, to_local: to_screen.inverse() });
                        break 'press;
                    }
                    let click = edit.press(EditPart::Edge(a, b), shift);
                    tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::PathParts { click } };
                    break 'press;
                }
                // The fill, empty space or an artboard's background: a
                // marquee over the points; elsewhere editing ends.
                let leave = match top_hit(&hits) {
                    Some((chain, _)) if chain.contains(&path) => Some(None),
                    None => Some(Some(Click::Clear)),
                    Some((chain, source)) if !matches!(source, Source::Embed3d) && chain.len() == 1 && nest::is_embed(geo.doc(), chain[0]) => {
                        Some(Some(Click::Only(Reach { panel: view.panel.clone(), chain })))
                    }
                    Some(_) => None,
                };
                match leave {
                    Some(leave) => {
                        let leave = if shift { None } else { leave };
                        tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::PathMarquee { leave, clear: !shift } };
                        break 'press;
                    }
                    None => *edit = PathEdit::default(),
                }
            }
            // Screen-space control handles beat the artwork and selection box.
            if view.dims == Dims::Two && edit.reach.is_none() && !mods(MOD_META) {
                let controls = reachable_controls(&geo, &view, &reaches);
                if let Some((r, rotate)) = controls.into_iter().rev().find_map(|r| {
                    let selected = sel.selected.contains(&r.node());
                    if tool.controls_hidden && !selected { return None; }
                    let (at, tip, tag) = control_handles(&geo, &view, &r, k);
                    let named = selected || at.distance(screen) <= EMPTY_NEAR*k || tag.contains(screen);
                    if selected && tip.distance(screen) <= 10.0*k { return Some((r,true)); }
                    (at.distance(screen) <= 12.0*k || (named && tag.contains(screen))).then_some((r,false))
                }) {
                    if rotate {
                        let mut parts = Vec::new(); geo.parts(&r.chain, false, &mut parts);
                        if geo.rotatable(&parts) {
                            let at = geo.space(&r.chain).unwrap_or(Affine::IDENTITY) * geo.world(r.node()) * Point::ORIGIN;
                            let frame = Affine::translate((at.x-0.5, at.y-0.5));
                            let rot0 = parts.first().map(|p| p.trs[2]);
                            store.0.begin_gesture(&[r.node()]);
                            tool.gesture = Gesture::Edit(Manip::Transform(manipulate::Transform2 { label: "rotate control".into(), view: view.clone(), kind: TransformKind::Rotate, frame, start: doc_point(&view), parts, rot0, snap: None }));
                        }
                    } else {
                        set_selection(&mut sel, tool, vec![r]);
                        tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Move { click: Click::Keep } };
                    }
                    break 'press;
                }
            }
            // A lone rect's corner dots and a lone ellipse's arc handles
            // come before the box's grips too.
            if view.dims == Dims::Two
                && let [r] = movers(&reaches, &view.panel)[..]
                && geo.offers(&r.chain, "shape")
                && let Some(space) = geo.space(&r.chain)
            {
                let id = r.node();
                let to_screen = view.affine() * space * geo.world(id);
                let hit = geo.shape_grips(id, to_screen, k).into_iter().find(|(_, p)| p.distance(screen) <= POINT_HIT * k);
                if let Some((grip, _)) = hit {
                    let arc = geo.arc(id);
                    store.0.begin_gesture(&[id]);
                    tool.gesture = Gesture::Edit(Manip::ShapeGrip { id, grip, to_local: to_screen.inverse(), arc });
                    break 'press;
                }
            }
            // A double-click on a lone selected path, or a rect or ellipse
            // (made a path), edits its points, before its box's grips.
            if double
                && edit.reach.is_none()
                && view.dims == Dims::Two
                && let [r] = movers(&reaches, &view.panel)[..]
                && top_hit(&hits).is_some_and(|(chain, _)| chain.contains(&r.node()))
                && geo.edits(&r.chain) == "points"
                && (geo.is_points(r.node()) || (iron_document::shape::convertible(&store.0, r.node()) && edit_as_path(&store.0, &mut pending, r.node(), &events)))
            {
                // A packed path (an imported one) gets its point nodes first.
                if geo.is_points(r.node()) {
                    expand_points(&store.0, &mut pending, r.node());
                }
                *edit = PathEdit::of(r.clone());
                tool.last_click = None;
                tool.last_press = None;
                break 'press;
            }
            // The selection's grips come first.
            if view.dims == Dims::Two {
                let mine = movers(&reaches, &view.panel);
                if edit.reach.is_none()
                    && let Some(frame) = geo.selection_frame(&mine)
                {
                    let resize_parts = {
                        let mut v = Vec::new();
                        for r in &mine {
                            geo.parts(&r.chain, true, &mut v);
                        }
                        v
                    };
                    let rotate_parts = {
                        let mut v = Vec::new();
                        for r in &mine {
                            geo.parts(&r.chain, false, &mut v);
                        }
                        v
                    };
                    // A node offering `ends`: its edges trim it.
                    if let [r] = mine[..]
                        && geo.offers(&r.chain, "ends")
                        && let Some(u) = ends_at(view.affine() * frame, screen, k * tol.hit)
                    {
                        let id = r.node();
                        let n = |f: &str| geo.store.resolved(id, leaf(f)).and_then(|v| v.as_f64());
                        if let (Some(x0), Some(w0)) = (n("transform2d.x"), n("size.w")) {
                            let label = projected_label(geo.doc(), &[id], "trim").unwrap_or_else(|| format!("trim {}", type_label(geo.doc(), &[id])));
                            store.0.begin_gesture(&[id]);
                            tool.gesture = Gesture::Ends(Ends { view: view.clone(), id, left: u == 0.0, start: doc_point(&view), x0, w0, label });
                            break 'press;
                        }
                    }
                    let boxed = geo.boxed(&mine);
                    let grip = grip_at(view.affine() * frame, screen, boxed && geo.resizable(&resize_parts), boxed && geo.rotatable(&rotate_parts), k * tol.hit);
                    let ids: Vec<NodeId> = mine.iter().map(|r| r.node()).collect();
                    let start = doc_point(&view);
                    match grip {
                        Some(Grip::Resize(u, v)) => {
                            let label = projected_label(geo.doc(), &ids, "trim").unwrap_or_else(|| format!("resize {}", type_label(geo.doc(), &ids)));
                            let nodes: Vec<NodeId> = resize_parts.iter().map(|p| p.id).collect();
                            // A rotated box's edges are not on the axes: no snapping.
                            let mut snap = (!tool.snap_off && manipulate::axis_aligned(frame)).then(|| snap_session(&geo, &view, &mine, k)).flatten().map(|mut s| {
                                s.lines = false;
                                s
                            });
                            // On a grid, the moved edges land on its lines
                            // instead.
                            let grid = Some(focus.grid(&view.panel)).filter(|&g| g > 0.0).or_else(|| crate::bevy_app::view_focus::canvas_grid(geo.store, &view));
                            if let Some(g) = grid.filter(|_| manipulate::axis_aligned(frame)) {
                                let s = snap.get_or_insert_with(|| manipulate::SnapSession::new(Rect::ZERO, Vec::new(), Vec::new(), 0.0));
                                s.lines = false;
                                s.grid = Some((g, Point::ORIGIN));
                            }
                            store.0.begin_gesture(&nodes);
                            tool.gesture = Gesture::Edit(Manip::Transform(manipulate::Transform2 {
                                label,
                                view: view.clone(),
                                kind: TransformKind::Resize { grip: (u, v) },
                                frame,
                                start,
                                parts: resize_parts,
                                rot0: None,
                                snap,
                            }));
                            break 'press;
                        }
                        Some(Grip::Rotate(..)) => {
                            let frame = if let [r] = mine[..] && geo.ty(r.node()) == "empty" {
                                let at = geo.space(&r.chain).unwrap_or(Affine::IDENTITY) * geo.world(r.node()) * Point::ORIGIN;
                                Affine::translate((at.x - 0.5, at.y - 0.5))
                            } else { frame };
                            let rot0 = (rotate_parts.len() == 1).then(|| rotate_parts[0].trs[2]);
                            let label = format!("rotate {}", type_label(geo.doc(), &ids));
                            let nodes: Vec<NodeId> = rotate_parts.iter().map(|p| p.id).collect();
                            store.0.begin_gesture(&nodes);
                            tool.gesture = Gesture::Edit(Manip::Transform(manipulate::Transform2 { label, view: view.clone(), kind: TransformKind::Rotate, frame, start, parts: rotate_parts, rot0, snap: None }));
                            break 'press;
                        }
                        _ => {}
                    }
                }
            }

            // A joint (two ports plugged together): a half pulls its part
            // off, the centre moves the joint (component-authoring.md §5).
            if *active == ActiveTool::Select
                && view.dims == Dims::Two
                && !mods(MOD_SHIFT)
                && let Some((j, Some(part))) = {
                    let here: Vec<&Reach> = reaches.iter().filter(|r| r.panel == view.panel).collect();
                    joint_at(&geo, &view, screen, &here, mods(MOD_META), k)
                }
            {
                let side = |x: &iron_document::plug::PortAnchor, chain: &Vec<NodeId>| (x.anchor, Reach { panel: view.panel.clone(), chain: chain.clone() });
                let then = match part {
                    JointPart::A | JointPart::B => {
                        let (anchor, target) = if part == JointPart::A { side(&j.a, &j.a_chain) } else { side(&j.b, &j.b_chain) };
                        AfterPress::Plug { anchor, body: target.node(), click: Click::Only(target) }
                    }
                    JointPart::Centre if j.a.follow && j.b.follow => {
                        // Two loose ends: the held one carries the joint.
                        let held = j.a.connection.and_then(|c| iron_document::plug::held_end(geo.doc(), c));
                        let anchor = if held == Some(j.b.outer) { j.b.anchor } else { j.a.anchor };
                        AfterPress::JointMove { anchor, click: Click::Keep }
                    }
                    JointPart::Centre => {
                        // A rigid part moves, and what is plugged into it follows.
                        let (_, target) = if !j.a.follow { side(&j.a, &j.a_chain) } else { side(&j.b, &j.b_chain) };
                        set_selection(&mut sel, tool, vec![target]);
                        AfterPress::Move { click: Click::Keep }
                    }
                };
                tool.last_click = None;
                tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then };
                break 'press;
            }
            // A hot port: a drag plugs or unplugs it; a click selects the
            // part it belongs to.
            if *active == ActiveTool::Select
                && view.dims == Dims::Two
                && !mods(MOD_SHIFT)
                && let Some((port, to_body)) = {
                    let here: Vec<&Reach> = reaches.iter().filter(|r| r.panel == view.panel).collect();
                    hot_port(&geo, &view, screen, &here, mods(MOD_META), k)
                }
            {
                let target = Reach { panel: view.panel.clone(), chain: to_body };
                if !sel.selected.contains(&target.node()) {
                    set_selection(&mut sel, tool, vec![target.clone()]);
                }
                tool.last_click = None;
                tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Plug { anchor: port.anchor, body: target.node(), click: Click::Only(target) } };
                break 'press;
            }

            let top = top_hit(&hits);
            // The entered 3D embed (BL-6): a press on it orbits; anywhere else leaves it.
            if let Some(embed) = tool.orbiting {
                if let Some((chain, Source::Embed3d)) = &top
                    && chain.as_slice() == [embed]
                {
                    // An orbit is written on the embed's `orbit`, added first if it has none.
                    if !geo.doc().facets_of(embed).any(|f| f.kind() == iron_document::facet::FacetKind::Orbit) {
                        let mut orbit = iron_document::facet::Orbit::default();
                        orbit.yaw = iron_document::Slot::Const(Value::Number(0.0));
                        orbit.pitch = iron_document::Slot::Const(Value::Number(crate::bevy_app::scene3d::DEFAULT_PITCH as f64));
                        pending.0.push(TransactionInput { label: "orbit".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![Op::AddFacet { id: embed, facet: iron_document::facet::LeafStruct::wrap(orbit) }], exact: false });
                    }
                    store.0.begin_gesture(&[embed]);
                    tool.gesture = Gesture::Orbit { view: view.clone(), embed, last: pointer.screen };
                    break 'press;
                }
                tool.orbiting = None;
            }
            let shift = mods(MOD_SHIFT);
            let deep = mods(MOD_META) || mods(MOD_CTRL);
            let here: Vec<&Reach> = reaches.iter().filter(|r| r.panel == view.panel).collect();
            let inside_box = view.dims == Dims::Two
                && geo.selection_frame(&movers(&reaches, &view.panel)).is_some_and(|f| matches!(grip_at(view.affine() * f, screen, false, false, k * tol.hit), Some(Grip::Body)));

            let Some((chain, source)) = top else {
                // Empty canvas: drag the selection from inside its box, or
                // draw a marquee over the panel's top level.
                if inside_box {
                    tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Move { click: Click::Clear } };
                } else if view.dims == Dims::Two {
                    let roots = nest::panel_roots(geo.doc(), &view);
                    tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Marquee { prefix: Vec::new(), roots, click: if shift { Click::Keep } else { Click::Clear } } };
                } else if !shift {
                    set_selection(&mut sel, tool, Vec::new());
                }
                break 'press;
            };

            let cx = geo.contexts();
            let mut k = target_index(&cx, &chain, &here, deep);
            // A control on the chain takes the press (not with Cmd, which
            // selects what is under the pointer).
            if !deep && view.dims == Dims::Two && *active == ActiveTool::Select && let Some(control) = control_at(&geo, &view, &chain, k, doc_point(&view)) {
                match control {
                    Control::Drive(d) => match store.0.handle(d.id, d.leaf) {
                        Handle::Locked(why) => info!("{} cannot follow: {why}", d.id),
                        _ => {
                            store.0.begin_gesture(&[d.id]);
                            // A track jumps to the press, then scrubs.
                            if d.jump && let Err(why) = store.0.preview_target(d.id, d.leaf, Value::Number(d.clamp(d.v0))) {
                                info!("{} cannot follow: {why}", d.id);
                            }
                            tool.gesture = Gesture::Drive(d);
                            break 'press;
                        }
                    },
                    Control::Activate { id, leaf, kind, step } => {
                        tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Activate { id, leaf, kind, step } };
                        break 'press;
                    }
                    Control::Part { upto } => k = upto,
                    Control::Fire { node } => {
                        tool.fired = Some((node, "press"));
                        tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Fire { node } };
                        break 'press;
                    }
                    Control::Stroke { model, action, key } => {
                        let p = stroke_point(&view, screen);
                        stroke_call(&mut store.0, model, &action, "move", &key, p, &[p], &mods, true);
                        tool.gesture = Gesture::Stroke { view: view.clone(), model, action, key, start: p, points: vec![p] };
                        break 'press;
                    }
                    Control::Edit { upto } => {
                        // All its words selected, to type over (the text tool starts it).
                        set_selection(&mut sel, tool, vec![Reach { panel: view.panel.clone(), chain: chain[..=upto].to_vec() }]);
                        tool.enter_edit = Some((chain[upto], None));
                        break 'press;
                    }
                }
            }
            // A node its context declares not a target (`affords.select=
            // "none"` in a rule, not merely unlisted) blocks the press and
            // only clears the selection (a timeline's backdrop and row
            // headers, timeline.md §7).
            {
                let v = cx.values(&chain, k);
                if v.is(Field::SELECT, "none") && v.source(Field::SELECT).is_some() && view.dims == Dims::Two {
                    // A part of a target that was entered (a bar's rect, with
                    // one of its end values selected): the target it is part
                    // of takes the press.
                    match (0..k).rev().find(|&j| matches!(cx.values(&chain, j).get(Field::SELECT), "target" | "closed")) {
                        Some(j) => k = j,
                        None => {
                            if !shift {
                                set_selection(&mut sel, tool, Vec::new());
                            }
                            break 'press;
                        }
                    }
                }
            }
            // A double-click on a selected node enters it.
            let dbl = tool.last_click.is_some_and(|(t, p, id)| now - t <= tol.double_click && p.distance(pointer.screen) <= DOUBLE_CLICK.1 && id == chain[k]);
            // A 3D embed, entered: its view orbits (BL-6).
            if dbl && matches!(source, Source::Embed3d) && chain.len() == 1 && nest::embed_3d(&store.0, chain[0]).is_some() {
                tool.last_click = None;
                tool.orbiting = Some(chain[0]);
                set_selection(&mut sel, tool, vec![Reach { panel: view.panel.clone(), chain: chain.clone() }]);
                break 'press;
            }
            if dbl && sel.selected.contains(&chain[k]) && cx.values(&chain, k).is(Field::ENTER, "open") {
                // Its context says entering opens it: the shell opens what
                // it stands for (a timeline band, its transition).
                tool.last_click = None;
                let doc = store.0.tree();
                let name = doc.get::<iron_document::facet::Name>(chain[k]).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).unwrap_or("").to_owned();
                let stands_for = doc.relations_from(chain[k]).find(|r| r.rel == iron_document::RelKind::Projects).map(|r| r.to.to_string());
                events.push(crate::host_events::EngineEvent::Open { panel: view.panel.clone(), node: chain[k].to_string(), name, stands_for });
                break 'press;
            }
            if dbl && k + 1 < chain.len() && sel.selected.contains(&chain[k]) {
                // Entering stops only on a target: a timeline bar's rect is
                // a part of it, its end values are targets.
                let inner = interaction::enter(&cx, &chain, k);
                if cx.values(&chain, inner).selectable() {
                    k = inner;
                }
                tool.last_click = None;
                // Entering may start the node's edit, as its context says
                // (a document's `std:table` override: a cell's words).
                let v = cx.values(&chain, k);
                if v.is(Field::ENTER, "edit") && v.is(Field::EDIT, "text") {
                    set_selection(&mut sel, tool, vec![Reach { panel: view.panel.clone(), chain: chain[..=k].to_vec() }]);
                    tool.enter_edit = Some((chain[k], Some(screen)));
                    break 'press;
                }
            } else if dbl && sel.selected == [chain[k]] && geo.edits(&chain[..=k]) == "points" && geo.is_points(chain[k]) {
                // A double-click on a lone path edits its points.
                tool.last_click = None;
                expand_points(&store.0, &mut pending, chain[k]);
                *edit = PathEdit::of(Reach { panel: view.panel.clone(), chain: chain[..=k].to_vec() });
                break 'press;
            } else if dbl && sel.selected == [chain[k]] && geo.edits(&chain[..=k]) == "points" && iron_document::shape::convertible(&store.0, chain[k]) {
                // A double-click on a lone rect or ellipse makes it a path
                // and edits its points.
                tool.last_click = None;
                if edit_as_path(&store.0, &mut pending, chain[k], &events) {
                    *edit = PathEdit::of(Reach { panel: view.panel.clone(), chain: chain[..=k].to_vec() });
                }
                break 'press;
            }
            let target = Reach { panel: view.panel.clone(), chain: chain[..=k].to_vec() };
            let id = target.node();
            let is_selected = sel.selected.contains(&id);

            // Gestures the box does not cover: meshes, planes in 3D,
            // sliders, and anything in a 3D panel.
            let through = match source {
                Source::Overlay(i) => hits.overlay[i].through,
                _ => None,
            };
            // A 2D node is placed by the store; a 3D one has an entity.
            let flat = drawables.0.contains_key(&id);
            // A control: its context says a drag drives its value along its
            // track (`affords.drag`); a slider's shape says where that is.
            let track = |chain: &[NodeId]| cx.get(chain, chain.len() - 1, Field::DRAG) == "track";
            let is_slider = view.dims != Dims::Two && track(&chain[..=k]) && drawables.0.get(&id).is_some_and(|d| matches!(d.shape, Shape2d::Slider { .. }));
            let is_3d_target = matches!(source, Source::World(_)) && k + 1 == chain.len();
            // Input controls operate across the entire track. The selection
            // modifier bypasses operation and reaches their authoring box.
            let deepest = *chain.last().expect("a chain is never empty");
            if !deep && view.dims == Dims::Two
                && track(&chain)
                && cx.values(&chain, chain.len() - 1).is(Field::SELECTION, "modifier")
                && let Some(Shape2d::Slider { .. }) = drawables.0.get(&deepest).map(|d| d.shape.clone())
                && let Source::Overlay(i) = source
            {
                if let Some(m) = manipulate::hand_off(&mut store.0, deepest, view.panel.clone(), hits.overlay[i].space, None, None, true, &pointer, &spatial, &cameras, &views, &planes) {
                    tool.gesture = Gesture::Edit(m);
                }
                break 'press;
            }
            let legacy = view.dims == Dims::Three || through.is_some() || is_3d_target || (is_slider && k + 1 == chain.len());
            if legacy {
                if !(shift && is_selected) {
                    let mut list = if shift { selected_reaches(&sel, tool) } else { Vec::new() };
                    if !list.contains(&target) {
                        list.push(target.clone());
                    }
                    set_selection(&mut sel, tool, list);
                }
                if !flat && map.entity(id).is_none() && !is_3d_target {
                    break 'press;
                }
                // A 3D node reached through a plane (the plane itself, not
                // its content) drags in 3D through the camera that saw it.
                let (camera, through) = match source {
                    Source::World(i) => (Some(hits.world3d[i].camera), None),
                    _ if !flat && through.is_some() => (through.map(|t| t.0), None),
                    _ => (None, through),
                };
                let space = match source {
                    Source::Overlay(i) => hits.overlay[i].space,
                    _ => Affine::IDENTITY,
                };
                if let Some(m) = manipulate::hand_off(&mut store.0, id, view.panel.clone(), space, through, camera, is_slider, &pointer, &spatial, &cameras, &views, &planes) {
                    tool.gesture = Gesture::Edit(m);
                }
                break 'press;
            }

            // A top-level embed's background: a drag draws a marquee over
            // its content, a click selects it (Figma's top-level frame).
            let artboard = chain.len() == 1 && nest::is_embed(geo.doc(), id) && !matches!(source, Source::Embed3d);
            if artboard && !is_selected && !inside_box {
                let roots = composition::embedded(geo.doc(), id).map(|s| geo.doc().children(s).to_vec()).unwrap_or_default();
                let click = if shift {
                    let mut list = selected_reaches(&sel, tool);
                    list.push(target.clone());
                    set_selection(&mut sel, tool, list);
                    Click::Keep
                } else {
                    Click::Only(target.clone())
                };
                tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Marquee { prefix: chain.clone(), roots, click } };
                tool.last_click = Some((now, pointer.screen, id));
                break 'press;
            }

            let click = if is_selected {
                if shift { Click::Remove(id) } else if here.len() > 1 { Click::Only(target.clone()) } else { Click::Keep }
            } else {
                let mut list = if shift { selected_reaches(&sel, tool) } else { Vec::new() };
                list.push(target.clone());
                set_selection(&mut sel, tool, list);
                Click::Keep
            };
            tool.last_click = Some((now, pointer.screen, id));
            tool.gesture = Gesture::Press { panel: view.panel.clone(), start: pointer.screen, then: AfterPress::Move { click } };
        }
    }

    // ---- Gesture ownership ----
    // A gesture that edits the document is the store's: an edit it conflicts
    // with, undo, or a newer gesture can end it while the button is down.
    // Then it stops here, and its release commits nothing.
    if let Some(g) = tool.owned {
        match store.0.gesture_status(g) {
            GestureStatus::Active => {}
            status => {
                if let GestureStatus::Cancelled(why) = &status {
                    info!("gesture {g} cancelled: {why}");
                }
                tool.owned = None;
                if let Gesture::Edit(m) = &tool.gesture {
                    m.end(&mut store.0);
                }
                if !matches!(tool.gesture, Gesture::Pan { .. } | Gesture::Press { .. } | Gesture::Idle) {
                    tool.gesture = Gesture::Idle;
                    tool.marquee = None;
                }
            }
        }
    }
    // A gesture follows its view's pan and zoom; it ends if the view does.
    let follow = |view: &mut PanelView| match views.get(&view.panel) {
        Some(v) => {
            *view = v.clone();
            false
        }
        None => true,
    };
    let view_gone = match &mut tool.gesture {
        Gesture::Marquee { view, .. } => follow(view),
        Gesture::Sequence(q) => follow(&mut q.view),
        Gesture::Drive(d) => follow(&mut d.view),
        Gesture::Action { view, .. } => follow(view),
        Gesture::Stroke { view, .. } => follow(view),
        Gesture::Orbit { view, .. } => follow(view),
        Gesture::Ends(e) => follow(&mut e.view),
        Gesture::Edit(Manip::Crop(c)) => views.get(&c.panel).is_none(),
        Gesture::Edit(m) => m.view_mut().is_some_and(follow),
        _ => false,
    };
    if view_gone {
        info!("gesture cancelled: its view closed");
        if let Gesture::Edit(m) = &tool.gesture {
            m.end(&mut store.0);
        }
        stroke_cancel(&mut store.0, &tool.gesture, &mods);
        store.0.cancel_gesture();
        store.0.set_layout_preview(None);
        tool.owned = None;
        tool.gesture = Gesture::Idle;
        tool.marquee = None;
    }

    // ---- Drag ----
    // While held; the release frame only closes the gesture, as the pose
    // the pointer last showed is what commits.
    if pointer.buttons.left {
        let reaches = selected_reaches(&sel, tool);
        let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
        // A press that has travelled becomes its drag.
        if let Gesture::Press { panel, start, then } = &tool.gesture
            && pointer.screen.distance(*start) > focus.tolerances(Some(panel)).slop
            && let Some(view) = views.get(panel).cloned()
        {
            let p0 = view.affine().inverse() * Point::new(start.x as f64, start.y as f64);
            let mut sequence = matches!(then, AfterPress::Move { .. }).then(|| sequence_drag(&geo, &view, &movers(&reaches, &view.panel), p0)).flatten();
            match then {
                AfterPress::Move { .. } if sequence.is_some() => tool.gesture = Gesture::Sequence(sequence.take().expect("checked")),
                // A drag off a control is not a click: nothing happens.
                AfterPress::Activate { .. } => tool.gesture = Gesture::Idle,
                // A drag the document listens for; else a drag off is no click.
                AfterPress::Fire { node } if geo.store.listens_for(*node, "drag").is_some() => {
                    tool.gesture = Gesture::Action { view: view.clone(), node: *node, last: p0, label: String::new() };
                }
                AfterPress::Fire { node } => {
                    tool.fired = Some((*node, "release"));
                    tool.gesture = Gesture::Idle;
                }
                AfterPress::Move { .. } => {
                    let mine = movers(&reaches, &view.panel);
                    let mut drags = Vec::new();
                    let ids: Vec<NodeId> = mine.iter().map(|r| r.node()).collect();
                    let label = projected_label(geo.doc(), &ids, "retime").unwrap_or_else(|| format!("move {}", type_label(geo.doc(), &ids)));
                    let grabs: Vec<(NodeId, Affine, Point)> = mine
                        .iter()
                        .filter_map(|r| {
                            let inv = geo.space(&r.chain)?.inverse();
                            Some((r.node(), inv, geo.world(r.node()).inverse() * (inv * p0)))
                        })
                        .collect();
                    let mut snap = if tool.snap_off { None } else { snap_session(&geo, &view, &mine, k) };
                    // On a notation's grid (`snap.grid`), the lead mover's
                    // origin lands on it instead; on the composition's shown
                    // grid, the movers' box's top left corner.
                    let grid = focus.grid(&view.panel);
                    let on_grid = if grid > 0.0 {
                        mine.first().and_then(|lead| geo.space(&lead.chain).map(|space| (grid, space * geo.world(lead.node()) * Point::ORIGIN)))
                    } else {
                        crate::bevy_app::view_focus::canvas_grid(geo.store, &view)
                            .and_then(|g| mine.iter().filter_map(|r| snap_box(&geo, &r.chain)).reduce(|a, b| a.union(b)).map(|b| (g, b.origin())))
                    };
                    if let Some(on_grid) = on_grid {
                        let s = snap.get_or_insert_with(|| manipulate::SnapSession::new(Rect::ZERO, Vec::new(), Vec::new(), 0.0));
                        s.grid = Some(on_grid);
                    }
                    store.0.begin_gesture(&ids);
                    for (id, inv, anchor) in grabs {
                        let h = store.0.begin_drag(id, [anchor.x, anchor.y]);
                        match &h.mode {
                            DragMode::Locked(reasons) | DragMode::Axes { locked: reasons, .. } => {
                                for why in reasons {
                                    debug!(target: "iron_debug", "{id} locked for this drag: {why}");
                                }
                            }
                            DragMode::Cluster(c) => debug!(target: "iron_debug", "{id} dragged through cluster {c}"),
                        }
                        if !h.is_locked() {
                            drags.push((h, inv));
                        }
                    }
                    // A solved drag moves its cluster's other nodes and may not
                    // land where it is asked: no snapping through the solver yet.
                    let snap = snap.filter(|_| !drags.iter().any(|(h, _)| matches!(h.mode, DragMode::Cluster(_))));
                    tool.gesture = Gesture::Edit(Manip::Drag(manipulate::Drag { label, view, start: p0, drags, duplicable: true, duplicate: None, snap }));
                }
                // The selected points and edges of the path being edited
                // move together, snapping level or plumb with its other
                // points (Figma's).
                AfterPress::PathParts { .. } => {
                    tool.gesture = Gesture::Idle;
                    let moving = edit.moving();
                    if let Some(r) = edit.path_in(&view.panel).cloned()
                        && !moving.is_empty()
                        && let Some(space) = geo.space(&r.chain)
                    {
                        let to_panel = space * geo.world(r.node());
                        let (mine, others): (Vec<_>, Vec<_>) = geo.points(r.node()).into_iter().partition(|q| moving.contains(&q.0));
                        let dot = |q: &(NodeId, Point, kurbo::Vec2, kurbo::Vec2)| Rect::from_points(to_panel * q.1, to_panel * q.1);
                        let snap = (!tool.snap_off).then(|| {
                            let start = mine.iter().map(dot).reduce(|a, b| a.union(b)).unwrap_or(Rect::ZERO);
                            manipulate::SnapSession::new(start, others.iter().map(dot).collect(), Vec::new(), SNAP_REACH * k)
                        });
                        let label = match (edit.points.len(), edit.edges.len()) {
                            (1, 0) => "move point",
                            (0, 1) => "move edge",
                            (0, _) => "move edges",
                            _ => "move points",
                        };
                        let drags = begin_points_drag(&mut store.0, &spatial, &moving, space, p0);
                        if !drags.is_empty() {
                            tool.gesture = Gesture::Edit(Manip::Drag(manipulate::Drag { label: label.into(), view, start: p0, drags, duplicable: false, duplicate: None, snap }));
                        }
                    }
                }
                AfterPress::PathCorner { point, at, to_local } => {
                    let point = *point;
                    store.0.begin_gesture(&[point]);
                    tool.gesture = Gesture::Edit(Manip::PathHandle { point, out: true, to_local: *to_local, at: *at, other: kurbo::Vec2::ZERO, mirror: manipulate::Mirror::Full });
                }
                AfterPress::PathMarquee { clear, .. } => {
                    let base = if *clear { Vec::new() } else { edit.points.clone() };
                    if *clear {
                        edit.clear();
                    }
                    tool.gesture = Gesture::PathMarquee { view, start: p0, base };
                }
                AfterPress::Marquee { prefix, roots, click } => {
                    let base = if matches!(click, Click::Keep) { reaches.clone() } else { Vec::new() };
                    tool.gesture = Gesture::Marquee { view, start: p0, prefix: prefix.clone(), roots: roots.clone(), base };
                }
                AfterPress::Library { key, .. } => {
                    tool.gesture = Gesture::Library { key: key.clone(), at: Point::new(pointer.screen.x as f64, pointer.screen.y as f64) };
                }
                AfterPress::JointMove { anchor, .. } => {
                    let anchor = *anchor;
                    let grab = geo.world(anchor).inverse() * p0;
                    store.0.begin_gesture(&[anchor]);
                    let h = store.0.begin_drag(anchor, [grab.x, grab.y]);
                    tool.gesture = Gesture::Edit(Manip::Drag(manipulate::Drag { label: "move joint".into(), view, start: p0, drags: vec![(h, Affine::IDENTITY)], duplicable: false, duplicate: None, snap: None }));
                }
                AfterPress::Link { pin, .. } => {
                    tool.gesture = Gesture::Link(LinkDrag { panel: view.panel.clone(), from: pin.clone(), at: Point::new(pointer.screen.x as f64, pointer.screen.y as f64), target: None, targets: Vec::new() });
                }
                AfterPress::Plug { anchor, body, .. } => {
                    let (anchor, body) = (*anchor, *body);
                    match store.0.begin_plug(anchor, body) {
                        Ok(plugging) => {
                            let at = Point::new(plugging.from.world[0], plugging.from.world[1]);
                            let [a, b, c, d, ..] = view.affine().as_coeffs();
                            let zoom = (a * d - b * c).abs().sqrt().max(1e-9);
                            tool.gesture = Gesture::Edit(Manip::Plug(manipulate::PlugDrag {
                                offset: at - p0,
                                radius: PORT_SNAP * k / zoom,
                                targets: Vec::new(),
                                target: None,
                                at,
                                view,
                                plugging,
                            }));
                        }
                        Err(why) => {
                            info!("plug: {why}");
                            tool.gesture = Gesture::Idle;
                        }
                    }
                }
            }
        }
        // Alt during a move duplicates and drags the copies; Alt up takes
        // them back (Figma). The selection follows what is dragged.
        if let Gesture::Edit(Manip::Drag(d)) = &mut tool.gesture {
            let before: Vec<NodeId> = d.drags.iter().map(|(h, _)| h.node).collect();
            if let Some(now) = d.set_duplicate(&mut store.0, pointer.modifiers.alt) {
                tool.owned = store.0.active_gesture();
                let list: Vec<Reach> = before
                    .iter()
                    .zip(&now)
                    .filter_map(|(b, n)| {
                        let mut r = tool.reach.get(b).cloned()?;
                        *r.chain.last_mut().expect("a chain is never empty") = *n;
                        Some(r)
                    })
                    .collect();
                set_selection(&mut sel, tool, list);
            }
        }
        match &mut tool.gesture {
            Gesture::Pan { panel, start, pan } => {
                if views.get(panel).is_some_and(|v| drag_pan_timeline(&mut store.0, v, pointer.screen - *start)) {
                    *start = pointer.screen;
                } else {
                    view_cameras.0.entry(panel.clone()).or_default().pan = *pan + (pointer.screen - *start);
                }
            }
            Gesture::Library { at, .. } => *at = screen,
            Gesture::Action { view, node, last, label } => {
                let at = view.affine().inverse() * screen;
                let d = at - *last;
                if d.x != 0.0 || d.y != 0.0 {
                    // Where the pointer is in the listening node's own space.
                    let local = {
                        let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
                        geo.store.listens_for(*node, "drag").map_or(at, |l| geo.world(l).inverse() * at)
                    };
                    let timing = crate::perf::span(crate::perf::Phase::Action);
                    let acted = store.0.pointer_action(*node, "drag", [d.x, d.y, local.x, local.y, 0.0]);
                    drop(timing);
                    match acted {
                        Ok(Some(name)) => *label = name,
                        Ok(None) => {}
                        Err(why) => warn!("drag on {node}: {why}"),
                    }
                    *last = at;
                }
            }
            Gesture::Orbit { embed, last, .. } => {
                let d = pointer.screen - *last;
                if d != Vec2::ZERO {
                    *last = pointer.screen;
                    let read = |f: &str| store.0.resolved(*embed, format!("orbit.{f}").parse().expect("declared leaf")).and_then(|v| v.as_f64()).filter(|x| x.is_finite());
                    let yaw = read("yaw").unwrap_or(0.0) - d.x as f64 * 0.01;
                    let pitch = (read("pitch").unwrap_or(crate::bevy_app::scene3d::DEFAULT_PITCH as f64) + d.y as f64 * 0.01).clamp(-1.5, 1.5);
                    for (f, v) in [("yaw", yaw), ("pitch", pitch)] {
                        if let Err(why) = store.0.preview_target(*embed, format!("orbit.{f}").parse().expect("declared leaf"), Value::Number(v)) {
                            info!("{embed} cannot orbit: {why}");
                        }
                    }
                }
            }
            Gesture::Stroke { view, model, action, key, start, points } => {
                let p = stroke_point(view, screen);
                if stroke_push(points, p) {
                    stroke_call(&mut store.0, *model, action, "move", key, *start, &[p], &mods, true);
                }
            }
            Gesture::Drive(d) => {
                let at = d.view.affine().inverse() * screen;
                let v = if d.ring {
                    // Unwrapped across ±π, so a full turn keeps counting.
                    let a = (at - d.origin).atan2();
                    d.turned += (a - d.last + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
                    d.last = a;
                    let mut t = d.turned;
                    if mods(MOD_SHIFT) && d.step > 0.0 {
                        t = (t / d.step).round() * d.step;
                    }
                    d.v0 + t
                } else {
                    d.clamp(d.v0 + (at - d.start).dot(d.dir) * d.per_px)
                };
                if let Err(why) = store.0.preview_target(d.id, d.leaf, Value::Number(v)) {
                    info!("{} cannot follow: {why}", d.id);
                }
            }
            Gesture::Ends(e) => {
                let at = e.view.affine().inverse() * screen;
                let dx = at.x - e.start.x;
                // Never narrower than a few px: the edge does not cross over.
                let w = if e.left { e.w0 - dx } else { e.w0 + dx }.max(4.0);
                let mut writes = vec![("size.w", w)];
                if e.left {
                    writes.push(("transform2d.x", e.x0 + (e.w0 - w)));
                }
                for (path, v) in writes {
                    if let Err(why) = store.0.preview_target(e.id, leaf(path), Value::Number(v)) {
                        info!("{} cannot follow: {why}", e.id);
                    }
                }
            }
            // The item lands among the others where its centre passes their
            // midpoints; the store lays the container out so.
            Gesture::Sequence(q) => {
                let at = q.view.affine().inverse() * screen;
                let d = at - q.start;
                let along = q.center + if q.axis == 0 { d.x } else { d.y };
                q.index = q.mids.iter().filter(|&&m| m < along).count();
                let mut order = q.others.clone();
                order.insert(q.index, q.item);
                let moved = q.inv * at - q.inv * q.start;
                let floating = Some((q.item, [q.base[0] + moved.x, q.base[1] + moved.y]));
                store.0.set_layout_preview(Some(iron_document::layout::Preview { container: q.container, order, floating }));
            }
            Gesture::Link(l) => {
                let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
                l.at = screen;
                l.target = None;
                l.targets.clear();
                if let Some(view) = views.get(&l.panel) {
                    if l.from.main {
                        // A main's pin links to a part of that main.
                        if let Some((chain, _)) = top_hit(&hits)
                            && let Some(i) = chain.iter().position(|&n| n == l.from.owner)
                            && i + 1 < chain.len()
                        {
                            l.target = Some(LinkTarget::Part(Reach { panel: l.panel.clone(), chain: chain.clone() }));
                        }
                    } else {
                        let want = if l.from.dir == "out" { "in" } else { "out" };
                        l.targets = crate::bevy_app::links::components_in(geo.doc(), view)
                            .iter()
                            .filter(|r| r.node() != l.from.owner && iron_document::expand::main_definition(geo.doc(), r.node()).is_none())
                            // Every input, folded or not, that the line's
                            // type fits (types-and-units.md §3.5: a loose
                            // end fits anything).
                            .flat_map(|r| crate::bevy_app::links::pin_layout(&geo, view, r, k, true).0)
                            .filter(|p| p.dir == want && crate::bevy_app::links::fits(geo.doc(), &l.from, p))
                            .collect();
                        l.target = l.targets.iter().filter(|p| p.at.distance(screen) <= crate::bevy_app::links::PIN_HIT * 2.5 * k).min_by(|a, b| a.at.distance(screen).total_cmp(&b.at.distance(screen))).cloned().map(LinkTarget::Pin);
                    }
                }
            }
            Gesture::Edit(m) => {
                let mut cx = manipulate::Cx { store: &mut store.0, pointer: &pointer, views: &views, drawables: &drawables, spatial: &spatial, cameras: &cameras, planes: &planes, gizmo: tool.gizmo.as_mut() };
                m.update(&mut cx);
            }
            Gesture::PathMarquee { view, start, base } => {
                let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
                let rect = Rect::from_points(*start, doc_point(view));
                tool.marquee = Some((view.panel.clone(), rect));
                if let Some(r) = edit.path_in(&view.panel).cloned()
                    && let Some(space) = geo.space(&r.chain)
                {
                    let to_panel = space * geo.world(r.node());
                    let inside: Vec<NodeId> = geo.points(r.node()).into_iter().filter(|q| rect.contains(to_panel * q.1)).map(|q| q.0).collect();
                    edit.points = marquee_points(base, &inside);
                    edit.edges.clear();
                }
            }
            Gesture::Marquee { view, start, prefix, roots, base } => {
                let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
                // A marquee changes the selection, never the document.
                let rect = Rect::from_points(*start, doc_point(view));
                tool.marquee = Some((view.panel.clone(), rect));
                let mut list = base.clone();
                let cx = geo.contexts();
                for &n in roots.iter() {
                    let mut chain = prefix.clone();
                    chain.push(n);
                    if !selectable(&cx, &chain) {
                        continue;
                    }
                    if geo.frame(&chain).is_some_and(|f| touches(f, rect)) {
                        let r = Reach { panel: view.panel.clone(), chain };
                        if !list.contains(&r) {
                            list.push(r);
                        }
                    }
                }
                set_selection(&mut sel, tool, list);
            }
            _ => {}
        }
    }

    // The first preview or drag of a document gesture starts the store's
    // gesture; this tool owns it from then until release.
    let edits = matches!(tool.gesture, Gesture::Edit(_));
    if edits && tool.owned.is_none() {
        tool.owned = store.0.active_gesture();
    }

    // ---- Release ----
    if pointer.just_released_left {
        tool.owned = None;
        if tool.press_panel.take().and_then(|p| focus.offer(&p).map(|o| !o.record_keys)).unwrap_or(false) {
            store.0.unkeyed_gesture();
        }
        match std::mem::take(&mut tool.gesture) {
            Gesture::Press { then: AfterPress::Activate { id, leaf, kind, step }, .. } => {
                let now = store.0.resolved(id, leaf);
                let next = match (kind.as_str(), now) {
                    ("toggle", Some(Value::Bool(b))) => Some(Value::Bool(!b)),
                    ("step", Some(Value::Number(n))) => Some(Value::Number(n + step)),
                    ("cycle", Some(Value::Enum(e))) => leaf.facet.options(leaf.field).and_then(|o| {
                        let i = o.iter().position(|x| *x == e).map_or(0, |i| (i + 1) % o.len());
                        Some(Value::Enum(o[i].to_owned()))
                    }),
                    _ => None,
                };
                match next {
                    Some(v) => {
                        if let Err(why) = store.0.set_through_handle(id, leaf, v, format!("{kind} {leaf}"), Actor::Human, crate::host_services::unix_millis()) {
                            info!("{id} cannot follow: {why}");
                        }
                    }
                    None => info!("{id}: {kind} needs a {} leaf", match kind.as_str() { "toggle" => "yes/no", "step" => "number", _ => "choice" }),
                }
            }
            Gesture::Press { then: AfterPress::Fire { node }, .. } => {
                let ts = crate::host_services::unix_millis();
                for event in ["release", "click"] {
                    if let Err(why) = store.0.fire(node, event, Actor::Human, ts) {
                        warn!("{event} on {node}: {why}");
                    }
                }
            }
            Gesture::Press { then: AfterPress::PathParts { click }, .. } => edit.click(click),
            Gesture::Press { then: AfterPress::PathCorner { point, .. }, .. } => {
                let ops = corner_ops(&store.0, point);
                if !ops.is_empty() {
                    pending.0.push(TransactionInput { label: "make corner".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false });
                }
            }
            Gesture::Press { then: AfterPress::PathMarquee { leave, clear }, .. } => {
                if clear {
                    edit.clear();
                }
                match leave {
                    Some(Click::Only(r)) => {
                        *edit = PathEdit::default();
                        set_selection(&mut sel, tool, vec![r]);
                    }
                    Some(_) => {
                        *edit = PathEdit::default();
                        set_selection(&mut sel, tool, Vec::new());
                    }
                    None => {}
                }
            }
            Gesture::Press { then, .. } => {
                let click = match then {
                    AfterPress::Move { click } | AfterPress::Marquee { click, .. } | AfterPress::Plug { click, .. } | AfterPress::Link { click, .. } | AfterPress::JointMove { click, .. } | AfterPress::Library { click, .. } => click,
                    AfterPress::Activate { .. } | AfterPress::Fire { .. } | AfterPress::PathParts { .. } | AfterPress::PathMarquee { .. } | AfterPress::PathCorner { .. } => Click::Keep,
                };
                match click {
                    Click::Keep => {}
                    Click::Only(r) => set_selection(&mut sel, tool, vec![r]),
                    Click::Remove(id) => {
                        let list = selected_reaches(&sel, tool).into_iter().filter(|r| r.node() != id).collect();
                        set_selection(&mut sel, tool, list);
                    }
                    Click::Clear => set_selection(&mut sel, tool, Vec::new()),
                }
            }
            Gesture::Edit(Manip::Plug(d)) => {
                if let Err(why) = store.0.finish_plug(d.plugging, d.target) {
                    warn!("plug rejected: {why}");
                }
            }
            Gesture::Library { key, .. } => {
                // Dropped on a 2D composition (not the library): placed there.
                if let Some(view) = hits.panel.as_deref().and_then(|p| views.get(p)).filter(|v| v.dims == Dims::Two)
                    && let Some(comp) = view.composition.filter(|c| !c.is_session())
                {
                    let p = view.affine().inverse() * screen;
                    match store.0.place_standard(&key, comp, [p.x, p.y], Actor::Human) {
                        Ok(u) => set_selection(&mut sel, tool, vec![Reach { panel: view.panel.clone(), chain: vec![u] }]),
                        Err(e) => warn!("library: {e}"),
                    }
                }
            }
            Gesture::Link(l) => match l.target {
                // To a part of the main: the shell asks how (the mapping).
                Some(LinkTarget::Part(part)) => {
                    events.push(crate::host_events::EngineEvent::LinkDrop { spec: l.from.port.to_string(), node: part.node().to_string(), x: (l.at.x / k) as f32, y: (l.at.y / k) as f32 });
                }
                Some(LinkTarget::Pin(to)) => {
                    let read = |leaf: iron_document::Leaf| store.0.resolved(leaf.node, leaf.path);
                    let (a, b) = if l.from.dir == "out" { (l.from.port, to.port) } else { (to.port, l.from.port) };
                    match iron_document::author::connect(store.0.tree(), &read, a, b) {
                        Ok(ops) => pending.0.push(TransactionInput { label: format!("connect {} to {}", l.from.name, to.name), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }),
                        Err(e) => warn!("connect: {e}"),
                    }
                }
                None => {}
            },
            Gesture::Edit(m) => {
                m.end(&mut store.0);
                let label = m.label(&store.0);
                gestures.0.push(match m.duplicate() {
                    // An Alt-drag's duplicate and its move are one edit.
                    Some(v) => GestureRequest::CommitMerged(label, v),
                    None => GestureRequest::Commit(label),
                });
            }
            Gesture::Marquee { .. } | Gesture::PathMarquee { .. } => tool.marquee = None,
            Gesture::Drive(d) => gestures.0.push(GestureRequest::Commit(d.label)),
            // The release point ends the path even with no move before it.
            Gesture::Stroke { view, model, action, key, start, mut points } => {
                stroke_push(&mut points, stroke_point(&view, screen));
                stroke_call(&mut store.0, model, &action, "end", &key, start, &points, &mods, false);
            }
            Gesture::Orbit { .. } => gestures.0.push(GestureRequest::Commit("orbit".into())),
            Gesture::Action { label, .. } => gestures.0.push(GestureRequest::Commit(if label.is_empty() { "drag".into() } else { label })),
            Gesture::Ends(e) => gestures.0.push(GestureRequest::Commit(e.label)),
            // Dropped where it started: nothing to write.
            Gesture::Sequence(q) => {
                store.0.set_layout_preview(None);
                if q.index != q.from {
                    let doc = store.0.tree();
                    let order_of = |n: NodeId| doc.live(n).map(|x| x.order.clone());
                    let before = q.index.checked_sub(1).and_then(|p| order_of(q.others[p]));
                    let after = q.others.get(q.index).and_then(|&n| order_of(n));
                    if let Ok(order) = iron_document::OrderKey::between(before.as_ref(), after.as_ref()) {
                        let label = format!("reorder {}", type_label(doc, &[q.item]));
                        pending.0.push(TransactionInput { label, actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![Op::Reorder { id: q.item, order }], exact: false });
                    }
                }
            }
            Gesture::Pan { .. } | Gesture::Idle => {}
        }
    }

    // ---- Hover and cursor, between gestures ----
    if matches!(tool.gesture, Gesture::Idle) {
        let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
        let reaches = selected_reaches(&sel, tool);
        let view = hits.panel.as_deref().and_then(|p| views.get(p));
        let mut cursor = if space { "grab" } else { "default" }.to_owned();
        let mut on_grip = false;
        if let Some(view) = view.filter(|v| v.dims == Dims::Two) {
            let mine = movers(&reaches, &view.panel);
            let cached = geometry_cache.selection(&geo, &view.panel, &mine, GeometryStamp::new(&store.0, geometry_revision.of_view(geo.doc(), view)), false);
            if edit.reach.is_none()
                && let Some(frame) = cached.frame
            {
                let f = view.affine() * frame;
                let end = cached.ends.then(|| ends_at(f, screen, k * tol.hit)).flatten();
                let grip = match end {
                    Some(u) => Some(Grip::Resize(u, 0.5)),
                    None => grip_at(f, screen, cached.resizable, cached.rotatable, k * tol.hit),
                };
                on_grip = matches!(grip, Some(Grip::Resize(..) | Grip::Rotate(..)));
                if !space {
                    // An end trims: Figma's trim cursors (timeline.md §12.5),
                    // kept through the drag.
                    cursor = match end {
                        Some(u) if u == 0.0 => "trim-start".into(),
                        Some(_) => "trim-end".into(),
                        None => cursor_for(f, grip),
                    };
                }
            }
            // A lone shape's corner dots and arc handles.
            if !space
                && *active == ActiveTool::Select
                && let [r] = mine[..]
                && geo.offers(&r.chain, "shape")
                && let Some(space) = geo.space(&r.chain)
                && geo.shape_grips(r.node(), view.affine() * space * geo.world(r.node()), k).iter().any(|(_, p)| p.distance(screen) <= POINT_HIT * k)
            {
                cursor = "radius".into();
                on_grip = true;
            }
            // The path being edited: no hover light on it; the plain arrow
            // over its points and shown handles, with Cmd over a point (a
            // drag pulls out its handles, a click makes it a corner) the
            // adjust cursor, with Alt over a handle (a drag breaks it from
            // its pair) the break cursor.
            if !space
                && *active == ActiveTool::Select
                && let Some(r) = edit.path_in(&view.panel)
                && geo.is_points(r.node())
                && let Some(space) = geo.space(&r.chain)
            {
                let path = r.node();
                let to_screen = view.affine() * space * geo.world(path);
                let near = |q: Point| (to_screen * q).distance(screen) <= POINT_HIT * k;
                let points = geo.points(path);
                on_grip = top_hit(&hits).is_some_and(|(chain, _)| chain.contains(&path));
                let on_handle = geo.shown_handles(path, &edit.points).into_iter().any(|(pid, out)| {
                    points.iter().find(|q| q.0 == pid).is_some_and(|&(_, p, hi, ho)| near(p + if out { ho } else { hi }))
                });
                if on_handle {
                    // Alt over a handle: a drag breaks it from its pair.
                    cursor = if mods(MOD_ALT) { "break" } else { "default" }.into();
                    on_grip = true;
                } else if points.iter().any(|&(_, p, ..)| near(p)) {
                    cursor = if mods(MOD_META) { "point" } else { "default" }.into();
                    on_grip = true;
                } else if mods(MOD_META) && geo.segment_at(path, to_screen, screen, POINT_HIT * k).is_some() {
                    // Cmd on a segment: a drag bends it.
                    cursor = "bend".into();
                    on_grip = true;
                }
            }
        }
        if let Some(view) = view.filter(|v| v.dims == Dims::Two && !space && !mods(MOD_META) && edit.reach.is_none()) {
            for r in reachable_controls(&geo, view, &reaches).into_iter().rev() {
                let selected = sel.selected.contains(&r.node());
                if tool.controls_hidden && !selected { continue; }
                let (at,tip,tag) = control_handles(&geo,view,&r,k);
                if selected && tip.distance(screen) <= 10.0*k {
                    cursor = "rotate:0".into(); on_grip = true; break;
                }
                if at.distance(screen) <= 12.0*k || ((selected || at.distance(screen) <= EMPTY_NEAR*k || tag.contains(screen)) && tag.contains(screen)) {
                    cursor = "move".into(); on_grip = true; break;
                }
            }
        }
        if !space && !on_grip && !gizmo_hot && let Some(c) = tool.image_crop.as_ref().and_then(crop::hover_cursor) {
            cursor = c;
            on_grip = true;
        }
        // A joint shows its handle; a lone hot port its ring.
        let joint = view
            .filter(|v| v.dims == Dims::Two && *active == ActiveTool::Select && !space && !on_grip && !gizmo_hot && edit.reach.is_none())
            .and_then(|v| {
                let here: Vec<&Reach> = reaches.iter().filter(|r| r.panel == v.panel).collect();
                joint_at(&geo, v, screen, &here, mods(MOD_META), k).map(|(j, part)| (v.panel.clone(), j, part))
            });
        if joint.as_ref().is_some_and(|(_, _, part)| part.is_some()) {
            cursor = "grab".into();
        }
        if tool.joint_hover != joint {
            tool.joint_hover = joint;
        }
        // A hot port lights on its own; the part it belongs to does not.
        let port = view
            .filter(|v| v.dims == Dims::Two && *active == ActiveTool::Select && !space && !on_grip && !gizmo_hot && edit.reach.is_none())
            .and_then(|v| {
                let here: Vec<&Reach> = reaches.iter().filter(|r| r.panel == v.panel).collect();
                hot_port(&geo, v, screen, &here, mods(MOD_META), k).map(|(a, _)| (v.panel.clone(), a.anchor, Point::new(a.world[0], a.world[1])))
            });
        if port.is_some() {
            cursor = "grab".into();
        }
        if tool.port_hover != port {
            tool.port_hover = port;
        }
        let hover = match (view, top_hit(&hits)) {
            (_, _) if tool.port_hover.is_some() || tool.joint_hover.as_ref().is_some_and(|j| j.2.is_some()) => None,
            (Some(view), Some((chain, _))) if !on_grip && !gizmo_hot => {
                let here: Vec<&Reach> = reaches.iter().filter(|r| r.panel == view.panel).collect();
                let cx = geo.contexts();
                let mut k = target_index(&cx, &chain, &here, mods(MOD_META) || mods(MOD_CTRL));
                if !mods(MOD_META) && !mods(MOD_CTRL) && cx.values(&chain, k).is(Field::SELECTION, "modifier") {
                    k = chain.len() - 1;
                }
                Some(Reach { panel: view.panel.clone(), chain: chain[..=k].to_vec() })
            }
            _ => None,
        };
        // What the hovered node's context says its press does, when the arrow
        // would not say it (`affords.cursor`: a clip's first and last keys).
        if !space
            && !on_grip
            && let Some(r) = &hover
        {
            let c = geo.contexts().values(&r.chain, r.chain.len() - 1).get(Field::CURSOR).to_owned();
            if c != "auto" {
                cursor = c;
            }
        }
        if tool.hover != hover {
            tool.hover = hover;
        }
        // The deepest node under the pointer, for `enter` and `leave`.
        let over = match (view, top_hit(&hits)) {
            (Some(_), Some((chain, _))) if !on_grip && !gizmo_hot => chain.last().copied(),
            _ => None,
        };
        if tool.over != over {
            tool.over = over;
        }
        if tool.cursor != cursor {
            events.cursor(cursor.clone());
            tool.cursor = cursor;
        }
    } else {
        if !matches!(tool.gesture, Gesture::Press { .. }) && tool.hover.is_some() {
            tool.hover = None;
        }
        if !matches!(tool.gesture, Gesture::Press { .. }) && tool.port_hover.is_some() {
            tool.port_hover = None;
        }
        if !matches!(tool.gesture, Gesture::Press { .. }) && tool.joint_hover.is_some() {
            tool.joint_hover = None;
        }
        if matches!(tool.gesture, Gesture::Edit(Manip::Plug(_)) | Gesture::Library { .. }) && tool.cursor != "grabbing" {
            events.cursor("grabbing".into());
            tool.cursor = "grabbing".into();
        }
        if matches!(tool.gesture, Gesture::Pan { .. }) && tool.cursor != "grabbing" {
            events.cursor("grabbing".into());
            tool.cursor = "grabbing".into();
        }
        if let Gesture::Edit(Manip::Crop(c)) = &tool.gesture && tool.cursor != c.cursor() {
            let cur = c.cursor().to_owned();
            events.cursor(cur.clone());
            tool.cursor = cur;
        }
        // A rotation turns its arrow with the box: the grabbed corner's
        // direction at the press, plus how far the pointer has swung round
        // the centre since.
        if let Gesture::Edit(Manip::Transform(t)) = &tool.gesture
            && matches!(t.kind, TransformKind::Rotate)
        {
            let centre = t.frame * Point::new(0.5, 0.5);
            let corner = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
                .into_iter()
                .min_by(|a, b| (t.frame * Point::new(a.0, a.1)).distance(t.start).total_cmp(&(t.frame * Point::new(b.0, b.1)).distance(t.start)))
                .unwrap_or((0.0, 0.0));
            let at = |p: Point| (p.y - centre.y).atan2(p.x - centre.x).to_degrees();
            let swing = at(t.view.affine().inverse() * screen) - at(t.start);
            let cursor = format!("rotate:{:.0}", grip_angle(t.frame, corner.0, corner.1) + swing);
            if tool.cursor != cursor {
                events.cursor(cursor.clone());
                tool.cursor = cursor;
            }
        }
    }
    // A right-click selects what it is on, as Figma's does: a hovered node
    // not selected replaces the selection, empty canvas clears it, and on
    // the selection (or a grip of it) it stays. Then the view's menu.
    if menu_asked {
        let view = hits.panel.as_deref().and_then(|p| views.get(p)).map(|v| v.panel.clone());
        match &tool.hover {
            Some(h) if !sel.selected.contains(&h.node()) => {
                let h = h.clone();
                set_selection(&mut sel, tool, vec![h]);
            }
            None if view.is_some() && top_hit(&hits).is_none() && !tool.pressing() => set_selection(&mut sel, tool, Vec::new()),
            _ => {}
        }
        menu.0 = view;
    }
    let hovered = tool.hover.as_ref().map(Reach::node).or(sel.probe);
    if sel.hovered != hovered {
        sel.hovered = hovered;
    }
    // The document's actions (reactivity.md §5.2): a press or a drag-off
    // noted above, and the pointer coming and going.
    if store.0.has_actions() || !tool.inside.is_empty() {
        let ts = crate::host_services::unix_millis();
        if let Some((node, event)) = tool.fired.take()
            && let Err(why) = store.0.fire(node, event, Actor::Human, ts)
        {
            warn!("{event} on {node}: {why}");
        }
        let inside = tool.over.map(|n| store.0.hover_listeners(n)).unwrap_or_default();
        if inside != tool.inside {
            let was = std::mem::replace(&mut tool.inside, inside.clone());
            for n in was.iter().filter(|n| !inside.contains(n)) {
                if let Err(why) = store.0.fire_at(*n, "leave", Actor::Human, ts) {
                    warn!("leave on {n}: {why}");
                }
            }
            for n in inside.iter().rev().filter(|n| !was.contains(n)) {
                if let Err(why) = store.0.fire_at(*n, "enter", Actor::Human, ts) {
                    warn!("enter on {n}: {why}");
                }
            }
        }
    } else {
        tool.fired = None;
    }
}

/// Preview each leaf that differs from what it reads now. A locked leaf
/// holds still; why is logged at debug level, every frame it is asked.
/// What dragging a shape's handle to `p` (the shape's space) writes. A
/// corner dot sets every corner's radius (Alt: its own only) to the
/// pointer's distance along the corner's diagonal; the arc's handles set its
/// end or start by the pointer's angle (Shift: 15° steps) and its inner
/// ratio by the pointer's distance. Every arc leaf is written, so a commit
/// that adds the `arc` component carries all three.
/// Start dragging `points` of a path together from `p0`, the press in the
/// panel's document px, `space` mapping the path's composition space there.
/// One store gesture holds them all, so the release commits one
/// transaction; a point that cannot move stays.
pub(crate) fn begin_points_drag(store: &mut Store, spatial: &crate::document_bridge::SpatialScene, points: &[NodeId], space: Affine, p0: Point) -> Vec<(DragHandle, Affine)> {
    let inv = space.inverse();
    let grabs: Vec<(NodeId, Point)> = points.iter().map(|&id| (id, nest::world_2d(store, spatial, id).inverse() * (inv * p0))).collect();
    store.begin_gesture(points);
    grabs
        .into_iter()
        .filter_map(|(id, at)| {
            let h = store.begin_drag(id, [at.x, at.y]);
            (!h.is_locked()).then_some((h, inv))
        })
        .collect()
}

/// A path point made a corner: its handles set to zero, or nothing when
/// they are already.
pub(crate) fn corner_ops(store: &Store, point: NodeId) -> Vec<Op> {
    if store.tree().live(point).is_none() {
        return Vec::new();
    }
    ["handles.ix", "handles.iy", "handles.ox", "handles.oy"]
        .into_iter()
        .filter_map(|leaf| {
            let path: LeafPath = leaf.parse().expect("declared leaf");
            let now = store.resolved(point, path).and_then(|v| v.as_f64()).unwrap_or(0.0);
            (now != 0.0).then(|| Op::Set { id: point, path, slot: iron_document::Slot::Const(Value::Number(0.0)) })
        })
        .collect()
}

/// Deleting `points` from their contours, keeping two at least in each.
pub(crate) fn delete_points_ops(doc: Tree<'_>, points: &[NodeId]) -> Vec<Op> {
    let mut left: HashMap<NodeId, usize> = HashMap::default();
    let mut ops = Vec::new();
    for &point in points {
        let Some(contour) = doc.live(point).and_then(|n| n.parent) else { continue };
        let n = left.entry(contour).or_insert_with(|| doc.children(contour).iter().filter(|&&p| doc.live(p).is_some_and(|n| n.ty.name() == "point")).count());
        if *n > 2 {
            *n -= 1;
            ops.push(Op::Delete { id: point });
        }
    }
    ops
}

/// A point marquee's selection: what it began with, then the points inside
/// it, each once.
pub(crate) fn marquee_points(base: &[NodeId], inside: &[NodeId]) -> Vec<NodeId> {
    let mut out = base.to_vec();
    for &p in inside {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

pub(crate) fn shape_grip_writes(geo: &Geo, id: NodeId, grip: ShapeGrip, p: Point, arc: [f64; 3], alt: bool, shift: bool) -> Vec<(NodeId, &'static str, f64)> {
    use std::f64::consts::TAU;
    let Some((b, _)) = geo.local_box(id) else { return Vec::new() };
    let snap = |a: f64| if shift { (a / SNAP).round() * SNAP } else { a };
    match grip {
        ShapeGrip::Corner(i) => {
            let (u, v) = CORNERS[i];
            let corner = Point::new(b.x0 + u * b.width(), b.y0 + v * b.height());
            let d = p - corner;
            let r = ((d.x * (1.0 - 2.0 * u) + d.y * (1.0 - 2.0 * v)) * 0.5).clamp(0.0, b.width().min(b.height()) * 0.5);
            let all = ["corners.tl", "corners.tr", "corners.br", "corners.bl"];
            if alt { vec![(id, all[i], r)] } else { all.iter().map(|&leaf| (id, leaf, r)).collect() }
        }
        _ => {
            let (rx, ry) = (b.width().max(1e-9) * 0.5, b.height().max(1e-9) * 0.5);
            let t = snap((p.y / ry).atan2(p.x / rx));
            let [start, sweep, inner] = arc;
            // A sweep that closes up within a degree is the whole ellipse.
            let positive = |a: f64| {
                let a = a.rem_euclid(TAU);
                if a < 1f64.to_radians() || a > TAU - 1f64.to_radians() { TAU } else { a }
            };
            let (start, sweep, inner) = match grip {
                ShapeGrip::Sweep => (start, positive(t - start), inner),
                ShapeGrip::Start => (t, positive(start + sweep - t), inner),
                _ => (start, sweep, (p.x / rx).hypot(p.y / ry).clamp(0.0, 0.99)),
            };
            vec![(id, "arc.start", start), (id, "arc.sweep", sweep), (id, "arc.inner", inner)]
        }
    }
}

/// Edit a path's points: a packed one gets its point nodes first, in one
/// transaction that one undo takes back (packed-paths.md §4), as a rect's
/// conversion is.
fn expand_points(store: &Store, pending: &mut PendingTransactions, id: NodeId) {
    let ops = iron_document::contour::expand_points(store, id);
    if !ops.is_empty() {
        pending.0.push(TransactionInput { label: "edit points".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false });
    }
}

/// Edit a rect's or an ellipse's points: it becomes a path with the same id,
/// in one transaction (`iron_document::shape`). When that would cut a
/// binding or a clip, the shell asks first and converts on a yes.
/// Whether it converted now (rather than asking first, or failing).
fn edit_as_path(store: &Store, pending: &mut PendingTransactions, id: NodeId, events: &crate::host_events::HostEvents) -> bool {
    let ty = store.tree().live(id).map_or("", |n| n.ty.name());
    match iron_document::shape::to_path(store, id) {
        Ok(c) if c.cuts.is_empty() => {
            pending.0.push(TransactionInput { label: format!("convert {ty} to path"), actor: Actor::Human, ts: 0, idempotency_key: None, ops: c.ops, exact: false });
            true
        }
        Ok(c) => {
            info!("{id}: converting to a path would cut {}", c.cuts.join("; "));
            events.convert_question(serde_json::json!({"node": id.to_string(), "type": ty, "cuts": c.cuts}).to_string());
            false
        }
        Err(e) => {
            warn!("{e}");
            false
        }
    }
}

pub(crate) fn preview_writes(store: &mut Store, writes: Vec<(NodeId, &'static str, f64)>) {
    for (id, path, v) in writes {
        let current = store.resolved(id, leaf(path)).and_then(|x| x.as_f64());
        if current.is_some_and(|c| (c - v).abs() < 1e-9) {
            continue;
        }
        if let Err(reason) = store.preview_target(id, leaf(path), Value::Number(v)) {
            debug!("{id}.{path}: {reason}");
        }
    }
}

/// The editor's feedback in each 2D panel: lit nodes' outlines and frames
/// (hover, selection and cross-probe highlights), the selection's box and
/// grips, path points, the marquee. Its own [`Overlay`] view over the
/// panel's, so a feedback change re-encodes only this list, never the
/// panel's content; an unchanged list stays clean.
#[derive(Component)]
pub struct SelectOverlay {
    panel: String,
}

#[allow(clippy::too_many_arguments)]
/// The hot port nearest `screen` in `view` (component-model.md §4.3), with
/// the chain down to the part it belongs to. A port is hot when its anchor
/// is within `PORT_HIT`, nothing outside is sealed off from it, and the
/// part it belongs to is what a click there would select: a top-level
/// instance, not one whose inside is open. With `deep` (Cmd), any port.
fn hot_port(geo: &Geo, view: &PanelView, screen: Point, here: &[&Reach], deep: bool, k: f64) -> Option<(iron_document::plug::PortAnchor, Vec<NodeId>)> {
    hot_port_within(geo, view, screen, here, deep, PORT_HIT * k)
}

fn hot_port_within(geo: &Geo, view: &PanelView, screen: Point, here: &[&Reach], deep: bool, radius: f64) -> Option<(iron_document::plug::PortAnchor, Vec<NodeId>)> {
    let doc = geo.doc();
    let comp = view.composition?;
    let mut best: Option<(f64, iron_document::plug::PortAnchor, Vec<NodeId>)> = None;
    for a in geo.store.port_anchors(comp) {
        if a.sealed {
            continue;
        }
        // Two ports on one spot (a fiber's end on the meter it plugs
        // into): the one drawn on top, as for picking.
        let d = (view.affine() * Point::new(a.world[0], a.world[1])).distance(screen) - 1e-3 * doc.children(comp).iter().position(|&c| c == a.body).unwrap_or(0) as f64;
        if d > radius || best.as_ref().is_some_and(|b| b.0 <= d) {
            continue;
        }
        // The chain from the composition's top level down to the anchor.
        let mut chain = vec![a.anchor];
        let mut at = a.anchor;
        while let Some(p) = doc.live(at).and_then(|n| n.parent) {
            if p == comp {
                break;
            }
            chain.push(p);
            at = p;
        }
        if doc.live(at).and_then(|n| n.parent) != Some(comp) {
            continue;
        }
        chain.reverse();
        let Some(b) = chain.iter().position(|&n| n == a.body) else { continue };
        if !deep && target_index(&geo.contexts(), &chain, here, false) != b {
            continue;
        }
        let to_body = chain[..=b].to_vec();
        best = Some((d, a, to_body));
    }
    best.map(|(_, a, chain)| (a, chain))
}

/// Two connected ports on one spot, as the joint handle sees them
/// (component-authoring.md §5): `a` the hot one, `b` its partner, each with
/// the chain down to the part it belongs to; `axis` (document space, unit)
/// points from `b`'s part's centre towards `a`'s.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Joint {
    a: iron_document::plug::PortAnchor,
    a_chain: Vec<NodeId>,
    b: iron_document::plug::PortAnchor,
    b_chain: Vec<NodeId>,
    at: Point,
    axis: kurbo::Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum JointPart {
    A,
    B,
    Centre,
}

/// CSS px: the joint handle's half length and half thickness, its centre's
/// radius.
const JOINT_HALF: f64 = 26.0;
const JOINT_THICK: f64 = 10.0;
const JOINT_CENTRE: f64 = 8.0;

/// The joint under `screen`, if a hot port there is connected to a port
/// drawn on the same spot.
fn joint_at(geo: &Geo, view: &PanelView, screen: Point, here: &[&Reach], deep: bool, k: f64) -> Option<(Joint, Option<JointPart>)> {
    let (a, a_chain) = hot_port_within(geo, view, screen, here, deep, JOINT_HALF * k)?;
    let partner = a.partner?;
    let comp = view.composition?;
    let doc = geo.doc();
    let b = geo.store.port_anchors(comp).into_iter().find(|b| b.outer == partner && b.anchor != a.anchor)?;
    let mut chain = vec![b.anchor];
    let mut up = b.anchor;
    while let Some(p) = doc.live(up).and_then(|n| n.parent) {
        if p == comp {
            break;
        }
        chain.push(p);
        up = p;
    }
    chain.reverse();
    let b_chain = chain[..=chain.iter().position(|&n| n == b.body)?].to_vec();
    let centre = |x: &iron_document::plug::PortAnchor| geo.store.extent(x.body).map(|r| r.center());
    let at = Point::new(a.world[0], a.world[1]);
    // Along the way the port faces, its A half toward a's part. Not along
    // the line between the parts' box centres: a box holding a readout
    // under a dial has its centre low, which tilted the handle.
    let facing = kurbo::Vec2::new(a.facing.cos(), a.facing.sin());
    let axis = match (centre(&a), centre(&b)) {
        (Some(ca), Some(cb)) if facing.dot(ca - cb) < 0.0 => -facing,
        _ => facing,
    };
    let j = Joint { a, a_chain, b, b_chain, at, axis };
    let part = joint_part(&j, view, screen, k);
    Some((j, part))
}

/// Which part of the joint handle `screen` is over.
fn joint_part(j: &Joint, view: &PanelView, screen: Point, k: f64) -> Option<JointPart> {
    let c = view.affine() * j.at;
    let ax = (view.affine() * (j.at + j.axis)) - c;
    let ax = ax / ax.hypot().max(1e-9);
    let d = screen - c;
    let (t, n) = (d.dot(ax), d.cross(ax).abs());
    if n > (JOINT_THICK + 2.0) * k || t.abs() > (JOINT_HALF + 2.0) * k {
        return None;
    }
    Some(if t.abs() <= JOINT_CENTRE * k { JointPart::Centre } else if t > 0.0 { JointPart::A } else { JointPart::B })
}

/// The joint handle: a pill along the joint's axis, a half on each part's
/// side with a grip of dots, and a circle in the middle.
fn draw_joint(b: &mut crate::vector::DisplayListBuilder<'_>, view: &PanelView, j: &Joint, hot: Option<JointPart>, k: f64) {
    let c = view.affine() * j.at;
    let ax = (view.affine() * (j.at + j.axis)) - c;
    let angle = ax.y.atan2(ax.x);
    let at = Affine::translate(c.to_vec2()) * Affine::rotate(angle);
    let (h, w) = (JOINT_HALF * k, JOINT_THICK * k);
    let pill = kurbo::RoundedRect::new(-h, -w, h, w, w);
    b.fill(at, peniko::Color::new([0.96, 0.96, 0.975, 0.97]), pill);
    let lit = peniko::Color::new([PORT_LIT[0], PORT_LIT[1], PORT_LIT[2], 0.18]);
    for (part, sign) in [(JointPart::A, 1.0), (JointPart::B, -1.0)] {
        if hot == Some(part) {
            let half = if sign > 0.0 { kurbo::RoundedRect::new(0.0, -w, h, w, kurbo::RoundedRectRadii::new(0.0, w, w, 0.0)) } else { kurbo::RoundedRect::new(-h, -w, 0.0, w, kurbo::RoundedRectRadii::new(w, 0.0, 0.0, w)) };
            b.fill(at, lit, half);
        }
        for t in [12.0, 19.0] {
            for n in [-5.0, 0.0, 5.0] {
                b.fill(at, peniko::Color::new([0.72, 0.73, 0.78, 1.0]), kurbo::Circle::new((sign * t * k, n * k), 1.6 * k));
            }
        }
    }
    b.stroke(at, kurbo::Stroke::new(1.0 * k), peniko::Color::new([0.78, 0.79, 0.84, 1.0]), pill);
    let teal = peniko::Color::new(PORT_LIT);
    let r = if hot == Some(JointPart::Centre) { JOINT_CENTRE + 1.5 } else { JOINT_CENTRE };
    b.fill(Affine::IDENTITY, teal, kurbo::Circle::new(c, r * k));
    b.fill(Affine::IDENTITY, peniko::Color::new([1.0, 1.0, 1.0, 1.0]), kurbo::Circle::new(c, r * 0.62 * k));
    b.fill(Affine::IDENTITY, teal, kurbo::Circle::new(c, r * 0.32 * k));
}

/// Snap guides (Figma's): a line through what lined up (unless `lines` is
/// off, as for a resize), and a cross at each aligned point. `guides` are in
/// the view's document px; lines sit on the pixel grid so they stay crisp.
fn draw_guides(b: &mut crate::vector::DisplayListBuilder<'_>, to_screen: Affine, guides: &[iron_spatial::snap::Guide], lines: bool, k: f64) {
    let red = peniko::Color::new(SNAP_RED);
    let thin = kurbo::Stroke::new(k);
    let crisp = |v: f64| (v - 0.5 * k).round() + 0.5 * k;
    let arm = 2.5 * k;
    for g in guides {
        let at = |along: f64| {
            let q = to_screen * if g.vertical { Point::new(g.at, along) } else { Point::new(along, g.at) };
            if g.vertical { Point::new(crisp(q.x), q.y) } else { Point::new(q.x, crisp(q.y)) }
        };
        let (lo, hi) = g.span();
        if lines {
            b.stroke(Affine::IDENTITY, thin.clone(), red, kurbo::Line::new(at(lo), at(hi)));
        }
        for &m in &g.marks {
            let c = at(m);
            b.stroke(Affine::IDENTITY, thin.clone(), red, kurbo::Line::new(c + kurbo::Vec2::new(-arm, -arm), c + kurbo::Vec2::new(arm, arm)));
            b.stroke(Affine::IDENTITY, thin.clone(), red, kurbo::Line::new(c + kurbo::Vec2::new(-arm, arm), c + kurbo::Vec2::new(arm, -arm)));
        }
    }
}

pub fn draw_select_overlay(
    mut commands: Commands,
    panel_layers: Query<(&DocumentPanelLayer, &VectorView), Without<SelectOverlay>>,
    mut overlays: Query<(Entity, &SelectOverlay, &mut DisplayList, &mut VectorView), Without<DocumentPanelLayer>>,
    tool: Res<SelectTool>,
    sel: Res<crate::SelectionState>,
    views: Res<PanelViews>,
    store: Res<DocumentStore>,
    drawables: Res<crate::document_bridge::Drawables>,
    (pen, shapes, edit, text_tool, schematic): (Res<crate::bevy_app::pen::PenTool>, Res<crate::bevy_app::shape_tool::ShapeTool>, Res<PathEdit>, Res<crate::bevy_app::text_tool::TextTool>, Res<crate::bevy_app::schematic_tool::SchematicTool>),
    active: Res<ActiveTool>,
    geometry_revision: Res<crate::document_bridge::GeometryRevision>,
    mut geometry_cache: ResMut<SelectionGeometryCache>,
    (highlights, spatial, dpr, focus): (Res<crate::document_bridge::Highlights>, Res<crate::document_bridge::SpatialScene>, Res<crate::Dpr>, Res<crate::bevy_app::view_focus::ViewFocus>),
    mut peer_draw: peers::PeerDraw,
    mut crop_draw: crop::CropOverlayParams,
) {
    geometry_cache.selection.retain(|panel, _| views.get(panel).is_some());
    geometry_cache.lit.retain(|panel, _| views.get(panel).is_some());
    geometry_cache.handles.retain(|panel, _| views.get(panel).is_some());
    peers::advance_cursors(&mut peer_draw, &views, dpr.0);
    for (e, o, ..) in &overlays {
        if !panel_layers.iter().any(|(l, _)| l.panel == o.panel) {
            commands.entity(e).despawn();
        }
    }
    for (layer, panel_view) in &panel_layers {
        match overlays.iter_mut().find(|(_, o, ..)| o.panel == layer.panel) {
            Some((.., mut v)) => {
                if *v != *panel_view {
                    *v = *panel_view;
                }
            }
            None => {
                let e = commands.spawn((DisplayList::default(), SelectOverlay { panel: layer.panel.clone() }, *panel_view, Overlay)).id();
                commands.entity(e).insert(VectorLayer::screen(order::EDITOR_OVERLAY).in_view(e));
            }
        }
    }
    let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
    let reaches = selected_reaches(&sel, &tool);
    // Sizes are CSS px; `k` makes them window px.
    let k = dpr.0;
    let thin = kurbo::Stroke::new(k);
    let square = Rect::new(0.0, 0.0, 1.0, 1.0).to_path(0.1);
    for (_, o, mut list, _) in &mut overlays {
        let Some(view) = views.get(&o.panel) else { continue };
        // How this view's chrome looks (`chrome.*`, its focus context).
        let chrome = focus.chrome(&o.panel);
        let blue = peniko::Color::new(chrome.accent.unwrap_or(BLUE));
        let hover = tool.hover.as_ref().filter(|r| chrome.hover && geo.contexts().lighting(&r.chain, r.chain.len() - 1, false) != "none");
        // Only what this panel shows invalidates its cached boxes.
        let stamp = GeometryStamp::new(&store.0, geometry_revision.of_view(geo.doc(), view));
        let to_screen = view.affine();
        // Lit leaves by their outline and lit containers by their box, in
        // screen px so the width holds under zoom. Frames already drawn as
        // the selection's box or the hover box are skipped.
        let boxed = reaches.iter().chain(hover).filter(|r| r.panel == o.panel).map(|r| r.chain.clone()).collect();
        // The path being edited here shows no box and no selection light:
        // its points are its feedback.
        let editing = edit.path_in(&o.panel).map(Reach::node);
        // Cross-probing promotes a component part to its entity's figures.
        // Keep the actual hovered control too, for its local handle feedback.
        let local_highlights = hover.filter(|h| h.panel == o.panel && geo.contexts().lighting(&h.chain, h.chain.len() - 1, false) == "control")
            .map(|h| crate::document_bridge::Highlights {
                selected: highlights.selected.clone(),
                hovered: highlights.hovered.iter().copied().chain(std::iter::once(h.node())).collect(),
            });
        let lit: Vec<(peniko::Color, f64, kurbo::BezPath)> = geometry_cache
            .lit(&geo, view, spatial.embeds(), local_highlights.as_ref().unwrap_or(&highlights), boxed, stamp)
            .iter()
            .filter(|m| editing.is_none_or(|e| m.chain.last() != Some(&e)))
            .filter(|m| m.selected || chrome.hover)
            .filter_map(|m| match &m.shape {
                LitShape::Outline(a, path) => {
                    if !m.selected && geo.contexts().lighting(&m.chain, m.chain.len() - 1, false) == "control" {
                        let id = *m.chain.last()?;
                        let c = geo.store.resolved(id, leaf("slider.color"))?.as_color()?;
                        return Some((peniko::Color::new(c), k, (to_screen * *a) * path.clone()));
                    }
                    let c = if m.selected { crate::document_bridge::LIT_SELECTED } else { crate::document_bridge::LIT_HOVERED };
                    let c = chrome.accent.map_or(c, |a| [a[0], a[1], a[2], a[3] * c[3]]);
                    Some((peniko::Color::new(c), 2.0 * k, (to_screen * *a) * path.clone()))
                }
                LitShape::Frame(f) => {
                    let c = m.chain.last().filter(|_| chrome.component).and_then(|&n| component_tint(geo.doc(), n)).unwrap_or(blue);
                    Some((c, if m.selected { 1.0 } else { 1.5 } * k, (to_screen * *f) * square.clone()))
                }
            })
            .collect();
        let hover_frame = hover.filter(|h| h.panel == o.panel && !sel.selected.contains(&h.node()))
            .filter(|h| geo.contexts().lighting(&h.chain, h.chain.len() - 1, false) == "frame")
            .and_then(|h| geometry_cache.hover(&geo, h, stamp));
        let mine = movers(&reaches, &o.panel);
        // Parts' own handles (`chrome.handle`): a dot at each one's origin
        // while it or its container is selected or hovered.
        let mut part_dots: Vec<Point> = Vec::new();
        if editing.is_none() {
            let looked: Vec<Vec<NodeId>> = mine.iter().copied().chain(hover.filter(|h| h.panel == o.panel)).map(|r| r.chain.clone()).collect();
            let version = geo.doc().version();
            let states = geo.store.interaction();
            if geometry_cache.handles.get(&o.panel).is_none_or(|c| c.version != version || c.looked != looked || &c.states != states) {
                let r = geo.contexts();
                let mut dotted = Vec::new();
                for chain in &looked {
                    let kids = geo.doc().children(chain[chain.len() - 1]);
                    let parts = kids.iter().take(PART_SCAN).map(|&c| [&chain[..], &[c]].concat());
                    for chain in std::iter::once(chain.clone()).chain(parts) {
                        if r.get(&chain, chain.len() - 1, Field::HANDLE) == "dot" && !dotted.contains(&chain) {
                            dotted.push(chain);
                        }
                    }
                }
                geometry_cache.handles.insert(o.panel.clone(), CachedHandles { version, looked, states: states.clone(), dotted });
            }
            for chain in &geometry_cache.handles[&o.panel].dotted {
                if let Some(space) = geo.space(chain) {
                    let at = to_screen * space * geo.world(chain[chain.len() - 1]) * Point::ORIGIN;
                    if !part_dots.contains(&at) {
                        part_dots.push(at);
                    }
                }
            }
        }
        let cached = geometry_cache.selection(&geo, &o.panel, &mine, stamp, true);
        // A component's frames are violet, and it wears its chip, while it
        // is selected or hovered.
        let hover_tint = hover.filter(|_| chrome.component).and_then(|h| component_tint(geo.doc(), h.node())).unwrap_or(blue);
        let box_tint = match &mine[..] {
            [] => blue,
            [_, ..] if !chrome.component => blue,
            [first, rest @ ..] => match component_tint(geo.doc(), first.node()) {
                Some(c) if rest.iter().all(|r| component_tint(geo.doc(), r.node()) == Some(c)) => c,
                _ => blue,
            },
        };
        let mut chips: Vec<(Point, bool, String)> = Vec::new();
        for r in mine.iter().copied().chain(hover.filter(|h| h.panel == o.panel)) {
            if chrome.component
                && let Some((main, name)) = component_of(geo.doc(), r.node())
                && let Some(f) = geo.frame(&r.chain)
                && !chips.iter().any(|c| c.2 == name && c.1 == main && (to_screen * f).transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0)).origin() == c.0)
            {
                chips.push(((to_screen * f).transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0)).origin(), main, name));
            }
        }
        // Ports selected, or hot: a short arrow the way each faces.
        let mut facing: Vec<(Point, kurbo::Vec2)> = Vec::new();
        for &e in sel.selected.iter().chain(tool.port_hover.iter().filter(|h| h.0 == o.panel).map(|h| &h.1)) {
            if geo.doc().facet(e, iron_document::FacetKind::Anchor).is_some() {
                let w = to_screen * geo.world(e);
                let at = w * Point::ORIGIN;
                let d = (w * Point::new(1.0, 0.0)) - at;
                if d.hypot() > 1e-9 {
                    facing.push((at, d / d.hypot()));
                }
            }
        }
        // Auto-keyframe is a visible mode (timeline.md §12.2): every view a
        // drag could key, the timeline aside, wears its frame and chip.
        let autokey = iron_document::timeline_view::autokey(geo.store) && view.composition != iron_document::timeline_view::find(geo.store);
        let peer_chrome = peers::prepare_panel(&mut peer_draw, &geo, view, spatial.embeds(), stamp, k);
        list.rebuild(|b| {
            b.clipped(Affine::IDENTITY, view.rect.to_kurbo(), |b| {
                for (c, width, path) in lit {
                    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(width), c, path);
                }
                if autokey {
                    draw_autokey(b, view.rect.to_kurbo(), k);
                }
                peers::draw_selections(b, &peer_chrome, to_screen, &square, k);
                // The hovered node's box, for what has no outline of its own.
                if let Some(f) = hover_frame {
                    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.5 * k), hover_tint, (to_screen * f) * square.clone());
                }
                for (at, main, name) in &chips {
                    draw_chip(b, *at, *main, name, k);
                }
                for (at, d) in &facing {
                    let tip = *at + *d * (22.0 * k);
                    let teal = peniko::Color::new(PORT_LIT);
                    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.5 * k), teal, kurbo::Line::new(*at, tip));
                    let n = kurbo::Vec2::new(-d.y, d.x);
                    let mut head = kurbo::BezPath::new();
                    head.move_to(tip + *d * (5.0 * k));
                    head.line_to(tip + n * (4.0 * k));
                    head.line_to(tip - n * (4.0 * k));
                    head.close_path();
                    b.fill(Affine::IDENTITY, teal, head);
                }
                if mine.len() > 1 && editing.is_none() {
                    for &f in &cached.frames {
                            b.stroke(Affine::IDENTITY, thin.clone(), blue, (to_screen * f) * square.clone());
                    }
                }
                if editing.is_none()
                    && let Some(frame) = cached.frame
                {
                    let f = to_screen * frame;
                    b.stroke(Affine::IDENTITY, thin.clone(), box_tint, f * square.clone());
                    let fill = if cached.resizable { peniko::Color::new([1.0, 1.0, 1.0, 1.0]) } else { peniko::Color::new([0.8, 0.82, 0.85, 1.0]) };
                    let [a, bb, ..] = f.as_coeffs();
                    let angle = bb.atan2(a);
                    let grip = if chrome.round {
                        kurbo::Circle::new(Point::ORIGIN, chrome.grip * 0.5 * k).to_path(0.1)
                    } else {
                        Rect::from_center_size(Point::ORIGIN, (chrome.grip * k, chrome.grip * k)).to_path(0.1)
                    };
                    if cached.ends {
                        // Two edge handles, the height of the box (a timeline
                        // bar's trim, `affords.grips="ends"`).
                        let h = (f * Point::new(0.0, 1.0) - f * Point::new(0.0, 0.0)).hypot();
                        let handle = kurbo::RoundedRect::from_rect(Rect::from_center_size(Point::ORIGIN, (4.0 * k, h + 4.0 * k)), 2.0 * k).to_path(0.1);
                        for u in [0.0, 1.0] {
                            let c = f * Point::new(u, 0.5);
                            let at = Affine::translate(c.to_vec2()) * Affine::rotate(angle);
                            b.fill(at, fill, handle.clone());
                            b.stroke(at, thin.clone(), box_tint, handle.clone());
                        }
                    } else {
                        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                            let c = f * Point::new(u, v);
                            let at = Affine::translate(c.to_vec2()) * Affine::rotate(angle);
                            b.fill(at, fill, grip.clone());
                            b.stroke(at, thin.clone(), box_tint, grip.clone());
                        }
                    }
                }
                for &at in &part_dots {
                    let dot = kurbo::Circle::new(at, PART_DOT * 0.5 * k);
                    b.fill(Affine::IDENTITY, peniko::Color::new([1.0, 1.0, 1.0, 1.0]), dot);
                    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.5 * k), blue, dot);
                }
                // A path's points and handles, Figma's way: anchors are
                // circles (the active one filled), handle ends diamonds on
                // grey arms; the path being edited's, and the one the pen is
                // drawing.
                let white = peniko::Color::new([1.0, 1.0, 1.0, 1.0]);
                let grey = peniko::Color::new(HANDLE_ARM);
                let anchor = |b: &mut crate::vector::DisplayListBuilder<'_>, c: Point, active: bool| {
                    let dot = kurbo::Circle::new(c, POINT * 0.5 * k);
                    b.fill(Affine::IDENTITY, if active { blue } else { white }, dot);
                    b.stroke(Affine::IDENTITY, thin.clone(), blue, dot);
                };
                let handle = |b: &mut crate::vector::DisplayListBuilder<'_>, c: Point, e: Point, arm: peniko::Color| {
                    b.stroke(Affine::IDENTITY, thin.clone(), arm, kurbo::Line::new(c, e));
                    let d = diamond(e, HANDLE_END * 0.5 * k);
                    b.fill(Affine::IDENTITY, white, d.clone());
                    b.stroke(Affine::IDENTITY, thin.clone(), blue, d);
                };
                let draw_points = |b: &mut crate::vector::DisplayListBuilder<'_>, to_screen: Affine, path: NodeId, active: Option<NodeId>| {
                    let points = geo.points(path);
                    for &(_, p, hi, ho) in &points {
                        for h in [hi, ho].into_iter().filter(|h| *h != kurbo::Vec2::ZERO) {
                            handle(b, to_screen * p, to_screen * (p + h), grey);
                        }
                    }
                    for &(id, p, ..) in &points {
                        anchor(b, to_screen * p, Some(id) == active);
                    }
                };
                // A lone shape's corner dots or arc handles.
                if *active == ActiveTool::Select
                    && let [r] = movers(&reaches, &o.panel)[..]
                    && geo.offers(&r.chain, "shape")
                    && let Some(space) = geo.space(&r.chain)
                {
                    for (_, at) in geo.shape_grips(r.node(), to_screen * space * geo.world(r.node()), k) {
                        let dot = kurbo::Circle::new(at, SHAPE_DOT * 0.5 * k);
                        b.fill(Affine::IDENTITY, white, dot);
                        b.stroke(Affine::IDENTITY, thin.clone(), blue, dot);
                    }
                }
                // The path being edited: outlined in grey, its points, and the
                // selected point's handles with its neighbours' facing ones.
                if matches!(*active, ActiveTool::Select | ActiveTool::Pen)
                    && let Some(r) = edit.path_in(&o.panel)
                    && geo.is_points(r.node())
                    && let Some(space) = geo.space(&r.chain)
                {
                    let path = r.node();
                    let to_screen = to_screen * space * geo.world(path);
                    let outline = crate::document_bridge::path_outline(geo.store, path);
                    b.stroke(Affine::IDENTITY, thin.clone(), peniko::Color::new(EDIT_OUTLINE), to_screen * &*outline);
                    let points = geo.points(path);
                    // Selected edges: the segment drawn over in the
                    // selection's blue.
                    if !edit.edges.is_empty() {
                        let wide = kurbo::Stroke::new(EDGE_WIDTH * k);
                        for (a, c, curve) in geo.edges(path) {
                            if edit.has(EditPart::Edge(a, c)) {
                                b.stroke(Affine::IDENTITY, wide.clone(), blue, (to_screen * curve).into_path(0.1));
                            }
                        }
                    }
                    for (pid, out) in geo.shown_handles(path, &edit.points) {
                        if let Some(&(_, p, hi, ho)) = points.iter().find(|q| q.0 == pid) {
                            handle(b, to_screen * p, to_screen * (p + if out { ho } else { hi }), grey);
                        }
                    }
                    for &(id, p, ..) in &points {
                        anchor(b, to_screen * p, edit.points.contains(&id));
                    }
                }
                // The pen's press: the new point sits where it landed, and a
                // drag pulls out its two mirrored handles.
                let press = pen.press.as_ref().filter(|(p, ..)| *active == ActiveTool::Pen && p == &o.panel).map(|(_, start, now)| {
                    let out = if start.distance(*now) > 3.0 * k { *now - *start } else { kurbo::Vec2::ZERO };
                    (*start + pen.offset, out)
                });
                if *active == ActiveTool::Pen
                    && let Some((path, panel, to_comp)) = pen.path.as_ref().filter(|(id, p, _)| p == &o.panel && geo.doc().live(*id).is_some())
                {
                    let _ = panel;
                    let to_screen = to_screen * to_comp.inverse() * geo.world(*path);
                    let points = geo.points(*path);
                    // The segment to come: to the press while one is held
                    // (its in-handle mirrors the drag), else to the pointer.
                    let end = press.or_else(|| pen.pointer.as_ref().filter(|(pp, _)| pp == &o.panel).map(|(_, at)| (*at, kurbo::Vec2::ZERO)));
                    if let (Some(&(_, p, _, ho)), Some((at, out))) = (points.last(), end) {
                        let from = to_screen * p;
                        let c1 = if ho == kurbo::Vec2::ZERO { from } else { to_screen * (p + ho) };
                        let mut line = kurbo::BezPath::new();
                        line.move_to(from);
                        if c1 == from && out == kurbo::Vec2::ZERO { line.line_to(at) } else { line.curve_to(c1, at - out, at) }
                        b.stroke(Affine::IDENTITY, thin.clone(), blue, line);
                    }
                    let last = if press.is_some() { None } else { points.last().map(|p| p.0) };
                    draw_points(b, to_screen, *path, last);
                }
                if let Some((start, out)) = press {
                    if out != kurbo::Vec2::ZERO {
                        let arm = blue.with_alpha(0.35);
                        handle(b, start, start - out, arm);
                        handle(b, start, start + out, arm);
                    }
                    anchor(b, start, true);
                }
                // A part being placed, a pin about to be wired, a wire in
                // progress.
                crate::bevy_app::schematic_tool::draw(b, &schematic, *active, &o.panel, to_screen, k, blue);
                // The box the rectangle or ellipse tool is dragging out.
                if let Some(press) = shapes.press.as_ref().filter(|p| p.panel == o.panel)
                    && let Some(r) = press.rect
                {
                    let a = to_screen * press.to_comp.inverse();
                    let outline = if *active == ActiveTool::Ellipse { kurbo::Ellipse::from_rect(r).to_path(0.1) } else { r.to_path(0.1) };
                    b.stroke(Affine::IDENTITY, thin.clone(), blue, a * outline);
                }
                // The box the text tool is dragging out.
                if let Some((panel, to_comp, r)) = text_tool.drag_box()
                    && panel == o.panel
                {
                    b.stroke(Affine::IDENTITY, thin.clone(), blue, (to_screen * to_comp.inverse()) * r.to_path(0.1));
                }
                // Control chrome is constructed in window pixels: constant CSS size.
                for r in reachable_controls(&geo, view, &reaches) {
                    let selected = sel.selected.contains(&r.node());
                    if tool.controls_hidden && !selected { continue; }
                    let (at, tip, tag) = control_handles(&geo, view, &r, k);
                    let hot = tool.pointer_at.as_ref().is_some_and(|(p,q)| p == &o.panel && (at.distance(*q) <= EMPTY_NEAR*k || tag.contains(*q)));
                    let c = if selected || hot { blue } else { peniko::Color::new([0.45,0.55,0.75,0.85]) };
                    b.fill(Affine::IDENTITY, peniko::Color::new([1.0,1.0,1.0,0.9]), kurbo::Circle::new(at, 7.0*k));
                    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.5*k), c, kurbo::Circle::new(at, 7.0*k));
                    let mut cross = kurbo::BezPath::new();
                    let y = (tip-at) / 34.0;
                    let x = kurbo::Vec2::new(-y.y,y.x);
                    cross.move_to(at - x*11.0); cross.line_to(at + x*22.0);
                    cross.move_to(at - y*11.0); cross.line_to(tip);
                    b.stroke(Affine::IDENTITY, thin.clone(), c, cross);
                    if selected {
                        b.fill(Affine::IDENTITY, c, kurbo::Circle::new(tip, 4.0*k));
                    }
                    if selected || hot {
                        b.fill(Affine::IDENTITY, c, kurbo::RoundedRect::from_rect(tag, 3.0*k));
                        if let Some((text,_)) = label_outline(&control_name(&geo,r.node()), (11.0*k) as f32) {
                            b.fill(Affine::translate((tag.x0+5.0*k,tag.y0+4.0*k)), peniko::Color::new([1.0,1.0,1.0,1.0]), text);
                        }
                    }
                }
                if let Some((panel,at)) = &tool.pivot_preview && panel == &o.panel {
                    let p = to_screen * *at;
                    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(2.0*k), blue, kurbo::Circle::new(p, 10.0*k));
                }
                // A standard component on its way out of the Library tab.
                if let Gesture::Library { key, at } = &tool.gesture
                    && tool.pointer_at.as_ref().is_some_and(|(p, _)| p == &o.panel)
                    && view.composition.is_some_and(|c| !c.is_session())
                {
                    let ghost = Rect::from_origin_size(*at, (110.0 * k, 70.0 * k));
                    b.fill(Affine::IDENTITY, peniko::Color::new([MAIN_VIOLET[0], MAIN_VIOLET[1], MAIN_VIOLET[2], 0.08]), ghost);
                    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.5 * k).with_dashes(0.0, [5.0 * k, 4.0 * k]), peniko::Color::new(INSTANCE_VIOLET), ghost);
                    let name = iron_document::standard::ENTRIES.iter().find(|e| e.key == key).map_or(key.as_str(), |e| e.name);
                    draw_chip(b, *at, false, name, k);
                }
                // Pins and lines of the selected component, and the line being
                // drawn (component-authoring.md §3).
                {
                    let dashed = kurbo::Stroke::new(1.5 * k).with_dashes(0.0, [5.0 * k, 4.0 * k]);
                    let teal = peniko::Color::new(PORT_LIT);
                    let violet = peniko::Color::new(MAIN_VIOLET);
                    let pin_dot = |b: &mut crate::vector::DisplayListBuilder<'_>, p: &crate::bevy_app::links::Pin, hot: bool| {
                        let c = kurbo::Circle::new(p.at, if hot { 6.0 } else { 4.5 } * k);
                        b.fill(Affine::IDENTITY, white, c);
                        b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.5 * k), if p.dir == "out" { violet } else { teal }, c);
                    };
                    let label = |b: &mut crate::vector::DisplayListBuilder<'_>, p: &crate::bevy_app::links::Pin| {
                        if let Some((path, w)) = label_outline(&p.name, (10.0 * k) as f32) {
                            let x = if p.dir == "out" { p.at.x + 8.0 * k } else { p.at.x - 8.0 * k - w };
                            b.fill(Affine::translate((x, p.at.y - 6.0 * k)), peniko::Color::new([0.35, 0.35, 0.42, 1.0]), path);
                        }
                    };
                    if let [r] = &mine[..]
                        && chrome.component
                        && !matches!(tool.gesture, Gesture::Edit(_))
                    {
                        for (a, bb, link) in crate::bevy_app::links::lines_of(&geo, view, r, k) {
                            let line = crate::bevy_app::links::noodle(a, bb);
                            if link { b.stroke(Affine::IDENTITY, dashed.clone(), violet, line) } else { b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.5 * k), teal, line) }
                        }
                        let (pins, folded) = crate::bevy_app::links::pin_layout(&geo, view, r, k, false);
                        for p in &pins {
                            pin_dot(b, p, false);
                            label(b, p);
                        }
                        // Inputs folded away (types-and-units.md §6): a pill
                        // under the pins; they are in the inspector, by group.
                        if folded > 0
                            && let Some(at) = crate::bevy_app::links::more_at(&geo, view, r, k, &pins)
                            && let Some((path, w)) = label_outline(&format!("+{folded} more"), (10.0 * k) as f32)
                        {
                            let pill = kurbo::RoundedRect::new(at.x - w - 18.0 * k, at.y - 8.0 * k, at.x - 4.0 * k, at.y + 8.0 * k, 8.0 * k);
                            b.fill(Affine::IDENTITY, white, pill);
                            b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.0 * k), teal, pill);
                            b.fill(Affine::translate((at.x - w - 11.0 * k, at.y - 6.0 * k)), peniko::Color::new([0.35, 0.35, 0.42, 1.0]), path);
                        }
                    }
                    if let Gesture::Link(l) = &tool.gesture
                        && l.panel == o.panel
                    {
                        for p in &l.targets {
                            pin_dot(b, p, false);
                            label(b, p);
                        }
                        let end = match &l.target {
                            Some(LinkTarget::Pin(p)) => {
                                pin_dot(b, p, true);
                                p.at
                            }
                            Some(LinkTarget::Part(part)) => {
                                if let Some(f) = geo.frame(&part.chain) {
                                    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(1.5 * k), violet, (to_screen * f) * square.clone());
                                }
                                l.at
                            }
                            None => l.at,
                        };
                        b.stroke(Affine::IDENTITY, if l.from.main { dashed.clone() } else { kurbo::Stroke::new(1.5 * k) }, if l.from.main { violet } else { teal }, crate::bevy_app::links::noodle(l.from.at, end));
                        pin_dot(b, &l.from, true);
                    }
                }
                // Ports: the hot one under the pointer; while one is
                // dragged, every port it could plug into, the one it snaps
                // to, and the dragged port itself.
                let teal = |a: f32| peniko::Color::new([PORT_LIT[0], PORT_LIT[1], PORT_LIT[2], a]);
                let ring = |b: &mut crate::vector::DisplayListBuilder<'_>, at: Point, r: f64, width: f64, halo: f32| {
                    if halo > 0.0 {
                        b.fill(Affine::IDENTITY, teal(halo), kurbo::Circle::new(at, (r + 5.0) * k));
                    }
                    let c = kurbo::Circle::new(at, r * k);
                    b.fill(Affine::IDENTITY, white, c);
                    b.stroke(Affine::IDENTITY, kurbo::Stroke::new(width * k), teal(1.0), c);
                };
                let joint_shown = tool.joint_hover.as_ref().filter(|(p, ..)| p == &o.panel);
                if let Some((_, j, part)) = joint_shown {
                    draw_joint(b, view, j, *part, k);
                } else if let Some((_, _, at)) = tool.port_hover.as_ref().filter(|(p, ..)| p == &o.panel) {
                    ring(b, to_screen * *at, 6.0, 2.0, 0.22);
                    b.fill(Affine::IDENTITY, teal(1.0), kurbo::Circle::new(to_screen * *at, 2.5 * k));
                }
                if let Gesture::Edit(Manip::Plug(d)) = &tool.gesture
                    && d.view.panel == o.panel
                {
                    for t in &d.targets {
                        if d.target.as_ref().is_some_and(|s| s.anchor == t.anchor) {
                            continue;
                        }
                        ring(b, to_screen * Point::new(t.world[0], t.world[1]), 4.5, 1.5, 0.0);
                    }
                    if let Some(t) = &d.target {
                        ring(b, to_screen * Point::new(t.world[0], t.world[1]), 8.0, 2.5, 0.3);
                    }
                    b.fill(Affine::IDENTITY, teal(1.0), kurbo::Circle::new(to_screen * d.at, 3.5 * k));
                }
                if let Some((p, r)) = &tool.marquee
                    && p == &o.panel
                {
                    let r = to_screen.transform_rect_bbox(*r);
                    b.fill(Affine::IDENTITY, peniko::Color::new([0.05, 0.6, 1.0, 0.08]), r);
                    b.stroke(Affine::IDENTITY, thin.clone(), blue, r);
                }
                // Snap guides: the current move's or resize's, and the pen's.
                if let Gesture::Edit(m) = &tool.gesture
                    && let Some(s) = m.snap()
                    && let Some(guide_view) = match m {
                        Manip::Drag(d) => Some(&d.view),
                        Manip::Transform(t) => Some(&t.view),
                        _ => None,
                    }
                    && guide_view.panel == o.panel
                {
                    draw_guides(b, to_screen, &s.guides, s.lines, k);
                }
                if *active == ActiveTool::Pen && pen.pointer.as_ref().is_some_and(|(p, _)| p == &o.panel) {
                    draw_guides(b, to_screen, &pen.guides, true, k);
                }
                peers::draw_cursors_and_frame(b, &peer_chrome, view.rect.to_kurbo(), k);
            });
        });
    }
    crop::draw_overlay(&mut commands, &tool.image_crop, &views, &store.0, &focus, &mut crop_draw, k);
}

/// Zoom limits, window px per document px.
pub(crate) const ZOOM: (f32, f32) = (0.05, 64.0);

/// Drag-pan `view` by `d` window px since the last frame. The timeline
/// (timeline.md §6) never pans in 2D, so its ruler and headers stay put:
/// a drag's x pans time on its axis and its y scrolls the rows (`axis.y0`),
/// as grabbing the content would. Returns whether it was the timeline.
fn drag_pan_timeline(store: &mut iron_document::Store, view: &PanelView, d: Vec2) -> bool {
    let timeline = iron_document::timeline_view::find(store);
    if timeline.is_none() || view.composition != timeline {
        return false;
    }
    let s = view.zoom.max(1e-6) as f64;
    let r = iron_document::timeline_view::navigate(store, -d.x as f64 / s, 0.0, 0.0).and_then(|_| iron_document::timeline_view::scroll(store, -d.y as f64 / s));
    if let Err(e) = r {
        warn!("timeline pan: {e}");
    }
    true
}

/// Keep `doc` (document px) under `screen` (window px) at zoom `z`.
fn pan_keeping(view: &PanelView, doc: Vec2, screen: Vec2, z: f32) -> Vec2 {
    screen - Vec2::new(view.rect.x, view.rect.y) - doc * z
}

/// Pan and zoom 2D views, Figma's way: the wheel or a trackpad pans (Shift
/// turns vertical into horizontal), Ctrl/Cmd+wheel and pinch zoom about the
/// pointer, Shift+1 fits the content, Shift+2 fits the selection, Shift+0 is
/// 100%, +/− (with or without Cmd/Ctrl) zoom about the view's centre.
/// Space-drag and middle-drag pan (`select_tool_system`).
#[allow(clippy::too_many_arguments)]
pub fn navigate_views(
    pointer: Res<crate::PointerState>,
    hits: Res<crate::PointerHits>,
    scroll: Res<crate::bevy_app::AccumulatedScroll>,
    views: Res<PanelViews>,
    tool: Res<SelectTool>,
    sel: Res<crate::SelectionState>,
    mut keys: ResMut<ToolKeys>,
    mut cameras: ResMut<crate::document_bridge::ViewCameras>,
    mut store: ResMut<DocumentStore>,
    spatial: Res<crate::document_bridge::SpatialScene>,
    drawables: Res<crate::document_bridge::Drawables>,
    dpr: Res<crate::Dpr>,
    time: Res<Time>,
    mut gestures: ResMut<GestureRequests>,
    mut wheeling: Local<Option<(f64, String)>>,
    mut peer_nav: peers::PeerNav,
) {
    let under = hits.panel.as_deref().and_then(|p| views.get(p)).filter(|v| v.dims == Dims::Two);
    // The wheel over something that listens for it (`on` with event
    // `wheel`) is the document's: its writes are previewed, and commit as
    // one step once the wheel has rested. Ctrl/Cmd+wheel still zooms the view.
    let now = time.elapsed_secs_f64();
    let mut taken = false;
    if scroll.delta != Vec2::ZERO
        && !(pointer.modifiers.ctrl || pointer.modifiers.meta)
        && !tool.pressing()
        && let Some(view) = under
        && let Some(node) = tool.over
        && let Some(listens) = store.0.listens_for(node, "wheel")
    {
        let px = match scroll.unit {
            bevy::input::mouse::MouseScrollUnit::Line => scroll.delta.y * 16.0,
            bevy::input::mouse::MouseScrollUnit::Pixel => scroll.delta.y,
        };
        let at = view.affine().inverse() * Point::new(pointer.screen.x as f64, pointer.screen.y as f64);
        let local = Geo { store: &store.0, drawables: &drawables, spatial: &spatial }.world(listens).inverse() * at;
        let timing = crate::perf::span(crate::perf::Phase::Action);
        let acted = store.0.pointer_action(node, "wheel", [0.0, 0.0, local.x, local.y, px as f64]);
        drop(timing);
        match acted {
            Ok(Some(name)) => {
                *wheeling = Some((now, name));
                taken = true;
            }
            Ok(None) => {}
            Err(why) => warn!("wheel on {node}: {why}"),
        }
    }
    if let Some((at, name)) = wheeling.as_ref()
        && (now - at > 0.3 || !!tool.pressing())
    {
        gestures.0.push(GestureRequest::Commit(name.clone()));
        *wheeling = None;
    }
    // The wheel over the entered 3D embed zooms its view (BL-6), committed once it rests.
    if !taken
        && scroll.delta != Vec2::ZERO
        && !tool.pressing()
        && let Some(embed) = tool.orbiting
        && hits.embed_chain.as_slice() == [embed]
        && store.0.tree().facets_of(embed).any(|f| f.kind() == iron_document::facet::FacetKind::Orbit)
    {
        let px = match scroll.unit {
            bevy::input::mouse::MouseScrollUnit::Line => scroll.delta.y * 16.0,
            bevy::input::mouse::MouseScrollUnit::Pixel => scroll.delta.y,
        };
        let leaf: iron_document::LeafPath = "orbit.zoom".parse().expect("declared leaf");
        let zoom = store.0.resolved(embed, leaf).and_then(|v| v.as_f64()).filter(|x| x.is_finite() && *x > 0.0).unwrap_or(1.0);
        if wheeling.is_none() {
            store.0.begin_gesture(&[embed]);
        }
        match store.0.preview_target(embed, leaf, Value::Number((zoom * (-px as f64 * 0.002).exp()).clamp(0.05, 50.0))) {
            Ok(()) => {
                *wheeling = Some((now, "zoom".into()));
                taken = true;
            }
            Err(why) => info!("{embed} cannot zoom: {why}"),
        }
    }
    let under = if taken { None } else { under };
    // The timeline (timeline.md §6) navigates time on its axis, so text
    // and corners never stretch: the wheel's horizontal part pans `t0`,
    // Ctrl/Cmd zooms `pps` about the pointer, and only the rows scroll.
    let timeline = iron_document::timeline_view::find(&store.0);
    // A camera's zoom is CSS px per document px; `k` is window px per CSS px.
    let k = dpr.0 as f32;
    // The timeline's camera never moves: it scrolls on its axis instead.
    if timeline.is_some() {
        for view in views.0.iter().filter(|v| v.composition == timeline) {
            if let Some(c) = cameras.0.get_mut(&view.panel)
                && (c.pan != Vec2::ZERO || c.zoom != 1.0)
            {
                *c = Default::default();
            }
        }
    }
    if let Some(view) = under
        && scroll.delta != Vec2::ZERO
        && timeline.is_some()
        && view.composition == timeline
    {
        let px = match scroll.unit {
            bevy::input::mouse::MouseScrollUnit::Line => scroll.delta * 16.0,
            bevy::input::mouse::MouseScrollUnit::Pixel => scroll.delta,
        };
        let camera = cameras.0.entry(view.panel.clone()).or_default();
        let at = ((pointer.screen.x - view.rect.x - camera.pan.x) / camera.scale(dpr.0)) as f64;
        let result = if pointer.modifiers.ctrl || pointer.modifiers.meta {
            iron_document::timeline_view::navigate(&mut store.0, 0.0, scroll.zoom as f64, at)
        } else {
            let d = if pointer.modifiers.shift && px.x == 0.0 { Vec2::new(px.y, 0.0) } else { px };
            let s = camera.scale(dpr.0);
            let r = if d.x != 0.0 { iron_document::timeline_view::navigate(&mut store.0, (d.x / s) as f64, 0.0, at) } else { Ok(()) };
            r.and_then(|_| if d.y != 0.0 { iron_document::timeline_view::scroll(&mut store.0, (d.y / s) as f64) } else { Ok(()) })
        };
        if let Err(e) = result {
            warn!("timeline navigation: {e}");
        }
    } else if let Some(view) = under
        && scroll.delta != Vec2::ZERO
    {
        let px = match scroll.unit {
            bevy::input::mouse::MouseScrollUnit::Line => scroll.delta * 16.0,
            bevy::input::mouse::MouseScrollUnit::Pixel => scroll.delta,
        };
        let camera = cameras.0.entry(view.panel.clone()).or_default();
        if pointer.modifiers.ctrl || pointer.modifiers.meta {
            let doc = (pointer.screen - Vec2::new(view.rect.x, view.rect.y) - camera.pan) / camera.scale(dpr.0);
            let z = (camera.zoom * (-scroll.zoom).exp()).clamp(ZOOM.0, ZOOM.1);
            camera.pan = pan_keeping(view, doc, pointer.screen, z * k);
            camera.zoom = z;
        } else {
            let d = if pointer.modifiers.shift && px.x == 0.0 { Vec2::new(px.y, 0.0) } else { px };
            camera.pan -= d;
        }
    }
    let mut user_navigated = under.is_some() && (scroll.delta != Vec2::ZERO || pointer.just_pressed_left || pointer.buttons.middle);

    // The zoom keys act on the view under the pointer, else the one holding
    // the selection, else the main viewer; Shift+2 prefers the selection's.
    let selection_view = sel.selected.first().and_then(|id| tool.reach.get(id)).and_then(|r| views.get(&r.panel));
    let to_selection = keys.0.iter().any(|(k, _)| k == "zoom-selection");
    let target = (if to_selection { selection_view.or(under) } else { under.or(selection_view) })
        .or_else(|| views.get(crate::panels::VIEWER_PANEL))
        .filter(|v| v.dims == Dims::Two)
        .cloned();
    let mut rest = Vec::new();
    for (key, m) in std::mem::take(&mut keys.0) {
        if key == "escape"
            && matches!(tool.gesture, Gesture::Idle)
            && peer_nav.peers.as_deref().is_some_and(|p| p.is_following())
        {
            if let Some(p) = peer_nav.peers.as_deref_mut() {
                p.stop_following();
            }
            user_navigated = true;
            continue;
        }
        let on_timeline = timeline.is_some() && target.as_ref().is_some_and(|v| v.composition == timeline);
        let Some(view) = target.as_ref().filter(|_| matches!(key.as_str(), "zoom-fit" | "zoom-selection" | "zoom-100" | "zoom-in" | "zoom-out") && (key == "zoom-fit" || !on_timeline)) else {
            rest.push((key, m));
            continue;
        };
        user_navigated = true;
        let size = Vec2::new(view.rect.w, view.rect.h);
        let centre = Vec2::new(view.rect.x, view.rect.y) + size * 0.5;
        let camera = cameras.0.entry(view.panel.clone()).or_default();
        let at_centre = (size * 0.5 - camera.pan) / camera.scale(dpr.0);
        // Fitting the timeline fits its clips in time (`F`, Shift+1).
        if key == "zoom-fit" && timeline.is_some() && view.composition == timeline {
            if let Err(e) = iron_document::timeline_view::fit(&mut store.0, (size.x / camera.scale(dpr.0)) as f64) {
                warn!("timeline fit: {e}");
            }
            camera.pan = Vec2::ZERO;
            continue;
        }
        match key.as_str() {
            "zoom-fit" | "zoom-selection" => {
                let geo = Geo { store: &store.0, drawables: &drawables, spatial: &spatial };
                // Boxes in the panel's document px: its top-level nodes, or
                // the selection as reached in this panel.
                let frames: Vec<Affine> = if key == "zoom-selection" {
                    sel.selected.iter().filter_map(|id| tool.reach.get(id)).filter(|r| r.panel == view.panel).filter_map(|r| geo.frame(&r.chain)).collect()
                } else {
                    nest::panel_roots(store.0.tree(), view).iter().filter_map(|&n| geo.frame(&[n])).collect()
                };
                let Some(r) = frames
                    .iter()
                    .map(|f| f.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0)))
                    .reduce(|a, b| a.union(b))
                else {
                    continue;
                };
                let z = ((size.x / (r.width() as f32 * 1.1)).min(size.y / (r.height() as f32 * 1.1)) / k).clamp(ZOOM.0, ZOOM.1);
                let c = Vec2::new(r.center().x as f32, r.center().y as f32);
                camera.pan = pan_keeping(view, c, centre, z * k);
                camera.zoom = z;
            }
            "zoom-100" => {
                camera.pan = pan_keeping(view, at_centre, centre, k);
                camera.zoom = 1.0;
            }
            _ => {
                let z = (camera.zoom * if key == "zoom-in" { 2.0 } else { 0.5 }).clamp(ZOOM.0, ZOOM.1);
                camera.pan = pan_keeping(view, at_centre, centre, z * k);
                camera.zoom = z;
            }
        }
    }
    keys.0 = rest;
    peers::apply_follow(&mut peer_nav, &views, &mut cameras, &sel, &tool, &hits, dpr.0, timeline, user_navigated);
}

/// The selection's record is the store's session tier (a `selection` node
/// with `selects` relations, plans/specs/panels-and-session.md); `SelectionState`
/// and the tool's reaches are the frame's working copy. Whatever changed
/// the session elsewhere (a load, the shell, later undo) is read back;
/// otherwise a change here is written there, once per frame.
pub fn sync_session_selection(
    mut store: ResMut<DocumentStore>,
    mut sel: ResMut<crate::SelectionState>,
    mut tool: ResMut<SelectTool>,
    mut seen: Local<Option<u64>>,
    mut synced: Local<Vec<(NodeId, std::collections::BTreeMap<String, Value>)>>,
) {
    let version = store.0.session_version();
    // The session changes for other reasons too (a duplicated instance
    // gets a timeline lane in the frame it is selected): only a selection
    // that differs from the one last synced was changed elsewhere.
    if seen.is_some_and(|v| v != version) && store.0.selection() != *synced {
        let doc = store.0.tree();
        let mut reach = HashMap::default();
        let ids: Vec<NodeId> = store
            .0
            .selection()
            .into_iter()
            .map(|(id, data)| {
                let panel = data.get("panel").and_then(|v| v.as_str()).map(str::to_owned);
                let chain: Option<Vec<NodeId>> = data.get("chain").and_then(|v| v.as_str()).map(|c| c.split(' ').filter_map(|s| s.parse().ok()).collect());
                if let (Some(panel), Some(chain)) = (panel, chain)
                    && chain.last() == Some(&id)
                    && chain.iter().all(|&n| doc.live(n).is_some())
                {
                    reach.insert(id, Reach { panel, chain });
                }
                id
            })
            .collect();
        if sel.selected != ids {
            sel.selected = ids;
        }
        tool.reach = reach;
    } else if sel.is_changed() {
        let items: Vec<(NodeId, std::collections::BTreeMap<String, Value>)> = sel
            .selected
            .iter()
            .map(|id| {
                let mut data = std::collections::BTreeMap::new();
                if let Some(r) = tool.reach.get(id) {
                    data.insert("panel".to_owned(), Value::Str(r.panel.clone()));
                    data.insert("chain".to_owned(), Value::Str(r.chain.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ")));
                }
                (*id, data)
            })
            .collect();
        if let Err(e) = store.0.set_selection(&items) {
            warn!("selection not recorded in the session: {e}");
        }
    }
    *seen = Some(store.0.session_version());
    *synced = store.0.selection();
}


#[cfg(test)]
mod tests {
    use super::*;
    use iron_document::facet::{PathShape, Transform2d};
    use iron_document::shape::Anchor;
    use iron_document::{LeafStruct as _, OrderKey, Slot, TypeId, contour};

    fn ids(n: u32) -> Vec<NodeId> {
        let store = Store::new();
        store.authored().next_ids(n as usize)
    }

    #[test]
    fn stroke_args_carry_key_start_current_and_delta() {
        let none = |_: u8| false;
        let shift = |m: u8| m == MOD_SHIFT;
        let (key, start) = ("cell 3/b", [10.25, 20.0]);
        // The press (and a click's only move): current is the start, no delta.
        let a = stroke_args("move", key, start, &[start], &none);
        assert_eq!(a, serde_json::json!({ "phase": "move", "points": [start], "shift": false, "alt": false, "meta": false, "key": key, "start": start, "current": start, "delta": [0.0, 0.0] }));
        // A move sends only its point, measured from the press.
        let a = stroke_args("move", key, start, &[[15.35, 18.9]], &shift);
        assert_eq!((&a["points"], &a["current"], &a["delta"], &a["shift"]), (&serde_json::json!([[15.35, 18.9]]), &serde_json::json!([15.35, 18.9]), &serde_json::json!([5.1, -1.1]), &serde_json::json!(true)));
        // The end sends the whole path; current is its last point.
        let path = [start, [12.0, 21.0], [30.0, 25.5]];
        let a = stroke_args("end", key, start, &path, &none);
        assert_eq!((&a["phase"], &a["points"], &a["key"], &a["start"], &a["current"], &a["delta"]), (&serde_json::json!("end"), &serde_json::json!(path), &serde_json::json!(key), &serde_json::json!(start), &serde_json::json!([30.0, 25.5]), &serde_json::json!([19.75, 5.5])));
    }

    #[test]
    fn stroke_release_point_ends_the_path() {
        // A click: the release where the press was adds nothing.
        let mut points = vec![[1.0, 2.0]];
        assert!(!stroke_push(&mut points, [1.0, 2.0]));
        assert_eq!(points, [[1.0, 2.0]]);
        // A release away from the last move's point, with no move between,
        // still ends the path there.
        assert!(stroke_push(&mut points, [4.0, 6.0]));
        assert_eq!(stroke_args("end", "k", [1.0, 2.0], &points, &|_| false)["delta"], serde_json::json!([3.0, 4.0]));
        assert_eq!(points, [[1.0, 2.0], [4.0, 6.0]]);
    }

    #[test]
    fn a_cancelled_stroke_previews_its_whole_path_once() {
        let mut store = Store::new();
        let intents = serde_json::json!([
            { "op": "create", "type": "composition", "id": "$c", "props": { "name": "main", "dims": "2d" } },
            { "op": "create", "type": "code_model", "in": "$c", "id": "$m", "props": { "name": "m", "model": "code:js", "source": "defineModel({ run() { return {} } })" } },
        ]);
        let plan = iron_document::edit::plan_intents(&store, &intents).unwrap_or_else(|f| panic!("{}", f.message()));
        store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        let model = plan.aliases["$m"];
        store.advance_queries(0.0);
        store.take_action_requests();
        let view = PanelView { panel: "p".into(), rect: crate::panels::PanelRect { x: 0.0, y: 0.0, w: 100.0, h: 100.0 }, composition: None, dims: Dims::Two, layer: 0, pan: Vec2::ZERO, zoom: 1.0, observes: None };
        let (start, path) = ([1.0, 2.0], vec![[1.0, 2.0], [3.0, 5.0], [7.0, 4.5]]);
        let stroke = Gesture::Stroke { view, model, action: "turn".into(), key: "dial".into(), start, points: path.clone() };
        stroke_cancel(&mut store, &stroke, &|m| m == MOD_ALT);
        let calls = store.take_action_requests();
        assert_eq!(calls.len(), 1, "one cancel, no end");
        let a = calls[0].action.as_ref().expect("an action");
        assert_eq!((calls[0].node, a.name.as_str(), a.preview), (model, "turn", true), "a preview: its set is ignored");
        assert_eq!(a.args, stroke_args("cancel", "dial", start, &path, &|m| m == MOD_ALT));
        assert_eq!((&a.args["points"], &a.args["current"], &a.args["delta"]), (&serde_json::json!(path), &serde_json::json!([7.0, 4.5]), &serde_json::json!([6.0, 2.5])));
        // Anything else cancels no stroke.
        stroke_cancel(&mut store, &Gesture::Idle, &|_| false);
        assert!(store.take_action_requests().is_empty());
    }

    #[test]
    fn shift_adds_and_removes_points_and_edges() {
        let [a, b, c, d] = ids(4)[..] else { unreachable!() };
        let mut e = PathEdit::default();
        // A plain press picks one; another plain press replaces it.
        assert_eq!(e.press(EditPart::Point(a), false), EditClick::Keep);
        assert_eq!(e.points, [a]);
        e.press(EditPart::Point(b), false);
        assert_eq!(e.points, [b]);
        // Shift adds points and an edge.
        e.press(EditPart::Point(a), true);
        e.press(EditPart::Edge(c, d), true);
        assert_eq!((e.points.clone(), e.edges.clone()), (vec![b, a], vec![(c, d)]));
        assert!(e.has(EditPart::Edge(d, c)), "an edge is the same either way round");
        assert_eq!(e.moving(), [b, a, c, d]);
        // Pressing a selected part keeps the selection, so a drag moves it
        // all; the click after narrows to it, or with Shift takes it out.
        let click = e.press(EditPart::Point(a), true);
        assert_eq!(click, EditClick::Remove(EditPart::Point(a)));
        assert_eq!(e.points, [b, a], "kept until the release");
        e.click(click);
        assert_eq!(e.points, [b]);
        let click = e.press(EditPart::Edge(d, c), false);
        assert_eq!(click, EditClick::Only(EditPart::Edge(d, c)));
        assert_eq!(e.moving(), [b, c, d]);
        e.click(click);
        assert!(e.points.is_empty());
        assert_eq!(e.edges, [(d, c)]);
        assert_eq!(e.lone_point(), None);
    }

    #[test]
    fn moving_counts_a_shared_point_once() {
        let [a, b, c] = ids(3)[..] else { unreachable!() };
        let mut e = PathEdit::default();
        e.add(EditPart::Edge(a, b));
        e.add(EditPart::Edge(b, c));
        e.add(EditPart::Point(b));
        assert_eq!(e.moving(), [b, a, c]);
        // Gone points and edges that stopped being segments are forgotten.
        e.retain(|p| p != c, |x, y| (x, y) == (a, b));
        assert_eq!((e.points.clone(), e.edges.clone()), (vec![b], vec![(a, b)]));
        assert_eq!(marquee_points(&[a], &[b, a, c]), [a, b, c]);
    }

    /// A square path at (100, 50) of four point nodes.
    fn square() -> (Store, NodeId, Vec<NodeId>) {
        let mut store = Store::new();
        let [page, path] = store.authored().next_ids(2)[..] else { unreachable!() };
        let mut t = Transform2d::default();
        (t.x, t.y) = (Slot::Const(Value::Number(100.0)), Slot::Const(Value::Number(50.0)));
        let corner = |x, y| Anchor { at: Point::new(x, y), inn: kurbo::Vec2::ZERO, out: kurbo::Vec2::ZERO };
        let runs = vec![(vec![corner(0.0, 0.0), corner(10.0, 0.0), corner(10.0, 10.0), corner(0.0, 10.0)], true)];
        let mut next = store.authored().next_ids(2 + contour::ids_needed(&runs)).into_iter().skip(2);
        let mut ops = vec![
            Op::Create { id: page, ty: TypeId::lookup("composition").unwrap(), parent: None, order: OrderKey::first(), facets: {
                let mut name = iron_document::facet::Name::default();
                name.text = Slot::Const(Value::Str("page".into()));
                let mut c = iron_document::facet::Composition::default();
                c.dims = Slot::Const(Value::Enum("2d".into()));
                vec![name.wrap(), c.wrap()]
            } },
            Op::Create { id: path, ty: TypeId::lookup("path").unwrap(), parent: Some(page), order: OrderKey::first(), facets: vec![t.wrap(), PathShape::default().wrap()] },
        ];
        ops.extend(contour::contours_ops(path, &runs, &mut next));
        store.apply(TransactionInput { label: "draw".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }).unwrap();
        let points = contour::contours(&store, path).into_iter().flat_map(|c| c.points).map(|p| p.0).collect();
        (store, path, points)
    }

    fn at(store: &Store, path: NodeId) -> Vec<Point> {
        contour::contours(store, path).into_iter().flat_map(|c| c.points).map(|p| p.1.at).collect()
    }

    #[test]
    fn an_edge_and_a_point_move_together_as_one_transaction() {
        let (mut store, path, points) = square();
        let spatial = crate::document_bridge::SpatialScene::default();
        let mut e = PathEdit::default();
        e.press(EditPart::Edge(points[1], points[2]), false);
        e.press(EditPart::Point(points[0]), true);
        // Grabbed at the first point (panel px), dragged by (5, 3).
        let p0 = Point::new(100.0, 50.0);
        let drags = begin_points_drag(&mut store, &spatial, &e.moving(), Affine::IDENTITY, p0);
        assert_eq!(drags.len(), 3);
        for (h, inv) in &drags {
            let q = *inv * (p0 + kurbo::Vec2::new(5.0, 3.0));
            store.drag_to(h, [q.x, q.y]);
        }
        let before = store.history().past().len();
        store.commit_gesture("move points", Actor::Human, 0).expect("something moved").expect("applies");
        assert_eq!(store.history().past().len(), before + 1, "one transaction");
        assert_eq!(at(&store, path), [Point::new(5.0, 3.0), Point::new(15.0, 3.0), Point::new(15.0, 13.0), Point::new(0.0, 10.0)]);
        store.undo(0).expect("undoes").expect("applies");
        assert_eq!(at(&store, path), [Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 10.0), Point::new(0.0, 10.0)]);
    }

    #[test]
    fn deleting_points_keeps_two_in_each_contour() {
        let (store, _, points) = square();
        let ops = delete_points_ops(store.tree(), &points);
        assert_eq!(ops.len(), 2);
        assert!(matches!(ops[..], [Op::Delete { id: a }, Op::Delete { id: b }] if a == points[0] && b == points[1]));
    }

    #[test]
    fn mirroring_follows_the_handles_at_the_press() {
        use manipulate::Mirror;
        let v = kurbo::Vec2::new;
        assert_eq!(Mirror::of(v(0.0, 0.0), v(0.0, 0.0)), Mirror::Full, "a corner's handles pull out mirrored");
        assert_eq!(Mirror::of(v(10.0, 5.0), v(-10.0, -5.0)), Mirror::Full);
        assert_eq!(Mirror::of(v(10.0, 5.0), v(-20.0, -10.0)), Mirror::Angle);
        assert_eq!(Mirror::of(v(10.0, 5.0), v(-10.0, 5.0)), Mirror::Free, "broken stays broken");
        assert_eq!(Mirror::of(v(10.0, 5.0), v(0.0, 0.0)), Mirror::Free);
        let (to, other) = (v(0.0, 30.0), v(-20.0, 0.0));
        assert_eq!(Mirror::Full.follow(to, other, false), v(0.0, -30.0));
        assert_eq!(Mirror::Angle.follow(to, other, false), v(0.0, -20.0));
        assert_eq!(Mirror::Free.follow(to, other, false), other);
        assert_eq!(Mirror::Full.follow(to, other, true), other, "Alt breaks them for the drag");
    }

    #[test]
    fn a_corner_click_zeroes_the_handles_once() {
        let (mut store, _, points) = square();
        let p = points[1];
        let set = |leaf: &str, v: f64| Op::Set { id: p, path: leaf.parse().unwrap(), slot: Slot::Const(Value::Number(v)) };
        store.apply(TransactionInput { label: "curve".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![set("handles.ix", -4.0), set("handles.ox", 4.0), set("handles.oy", 2.0)], exact: false }).unwrap();
        let ops = corner_ops(&store, p);
        assert_eq!(ops.len(), 3, "only the handles' nonzero leaves");
        store.apply(TransactionInput { label: "make corner".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }).unwrap();
        let h = |leaf: &str| store.resolved(p, leaf.parse().unwrap()).and_then(|v| v.as_f64());
        assert!(["handles.ix", "handles.iy", "handles.ox", "handles.oy"].iter().all(|l| h(l).unwrap_or(0.0) == 0.0));
        assert!(corner_ops(&store, p).is_empty(), "already a corner: nothing to do");
    }
}
