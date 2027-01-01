use super::*;
#[path = "capture.rs"]
mod capture;
#[path = "clipboard.rs"]
mod clipboard;
#[path = "commands.rs"]
mod commands;
#[path = "hands.rs"]
mod hands;
#[path = "probe.rs"]
mod probe;
#[path = "rooms.rs"]
mod rooms;
#[path = "space.rs"]
pub(crate) mod space;
use iron_document::composition::{self, Dims};
use iron_document::contexts::{self, Field, Focus, Values};
use commands::ZOOM;
use kurbo::{Affine, Point, Rect, Shape, Vec2};
use std::collections::BTreeMap;
use tools::{Drawing, Tool};

pub struct View {
    pub(crate) id: String,
    pub(crate) page: NodeId,
    pub(crate) rect: [u32; 4],
    pub(crate) transform: Affine,
    /// How far a 3D page is turned and tilted, from its own framing.
    pub(crate) orbit: [f32; 2],
    /// The embed it is the picture of, standing in a 3D page.
    pub(crate) plane: Option<NodeId>,
    /// How much of its page that shows.
    pub(crate) region: Rect,
    /// The canvas's pixels to its page, as the pointer sees it there.
    pub(crate) through: Option<glam::DMat3>,
    /// The pointer is on something that stands in it.
    pub(crate) covered: bool,
    pub(crate) dpr: f64,
    pub(crate) policy: Values,
    /// What a pan has yet to move, under half a pixel.
    pub(crate) rest: kurbo::Vec2,
    pub(crate) fit: Fit,
}

/// Whether a view keeps its whole page in sight. A page larger than its view
/// opens fitted, never magnified, and stays so as the panel is resized until
/// someone presses, scrolls or zooms in it.
#[derive(Clone, Copy, PartialEq)]
pub enum Fit {
    No,
    /// Since this time (ms): the page's code models are still answering, so
    /// its size may change.
    Settling(f64),
    To(Rect),
    /// On its way to what it was asked to show, since this time (ms).
    Glide { from: Affine, to: Affine, since: f64 },
}
const GLIDE_MS: f64 = 500.;

pub struct Editor {
    host: Host,
    pub(crate) doc: Store,
    pub(crate) selection: Vec<NodeId>,
    pub(crate) instance: String,
    pub(crate) views: Vec<View>,
    pub(crate) changed: bool,
    pub(crate) gpu: Option<panels::Panels>,
    /// The room this document is shared in.
    pub(super) room: Option<rooms::Live>,
    size: [u32; 2],
    dpr: f64,
    ahead: f64,
    start: f64,
    specs: BTreeMap<String, (String, [u32; 4])>,
    /// Empty-source views follow the first 2D page in document order.
    default_page: Option<NodeId>,
    /// Where the views now hidden were looking, by panel and page.
    pub(crate) left: BTreeMap<(String, NodeId), (Affine, f64)>,
    observed: BTreeMap<NodeId, iron_document::ObserverId>,
    pointer: Point,
    drawing: Drawing,
    points: Option<tools::Points>,
    boxes: boxes::Boxes,
    /// Kept between questions about a 3D page.
    pub(crate) solids: sight::Solids,
    crop: Option<(String, crop::Crop)>,
    /// What the last cut put on the clipboard. Its first paste moves it.
    cut: Option<String>,
    /// A click off the path being edited ends the edit. A drag does not.
    leave_points: bool,
    /// Space is down: a press pans.
    panning: bool,
    /// The node whose `on` actions the held press is for.
    pressed: Option<NodeId>,
    /// The nodes hearing `enter` and `leave` that the pointer is inside.
    inside: Vec<NodeId>,
    text: Option<text::TextEdit>,
    /// The text edit as the page last heard it.
    text_sent: Option<Value>,
    photos: photos::Bin,
    hovered: Option<NodeId>,
    /// Nodes an HTML panel points at, wherever they are drawn.
    probe: Vec<NodeId>,
    marked: Vec<NodeId>,
    captures: capture::Captures,
    hover_panel: Option<String>,
    cursor: String,
    snapping: bool,
    /// What the gesture under way lines up with.
    snap: Option<snap::Snap>,
    /// What the pointer is over ahead of the shapes, and in which view.
    hot: Option<(String, wiring::Hot)>,
    placing: Option<wiring::Placing>,
    controls_hidden: bool,
    /// The theme the Library is drawn in. None until something shows it.
    library: Option<bool>,
    press_origin: Point,
    editing_panel: Option<String>,
    hover_dirty: bool,
    last_press: Option<(Point, f64)>,
    gesture: Option<(String, Gesture)>,
    space: space::Space,
    modifiers: u8,
    version: u64,
    session: u64,
    revision: u64,
    pub(super) reset: bool,
    dark: bool,
    announced: Vec<NodeId>,
    pub(super) marks: narrative::Marks,
    interests: iron_document::tables::HashSet<NodeId>,
    all: bool,
    live: request::Live,
    live_nodes: iron_document::tables::HashSet<NodeId>,
    /// What the panels that hold still have not heard of yet.
    unsent: Unsent,
    motion: Option<&'static str>,
    counts: BTreeMap<String, u64>,
    ticks: u64,
    continuous: bool,
    layout: bool,
    refresh: bool,
    work: Work,
    trace: Option<Trace>,

    timeline: Option<(NodeId, iron_document::timeline_view::Plan)>,
    keymaps: BTreeMap<String, String>,
}
/// What changed since the held panels were last told.
#[derive(Default)]
struct Unsent {
    nodes: std::collections::BTreeSet<NodeId>,
    structure: bool,
    compositions: bool,
    narratives: bool,
    entities: bool,
    session: bool,
    /// The marks were not compared, so the next look compares them all.
    marks: bool,
}
impl Unsent {
    fn add(&mut self, now: Unsent, nodes: impl Iterator<Item = NodeId>) {
        self.nodes.extend(nodes);
        self.structure |= now.structure;
        self.compositions |= now.compositions;
        self.narratives |= now.narratives;
        self.entities |= now.entities;
        self.session |= now.session;
    }
    fn any(&self) -> bool {
        !self.nodes.is_empty() || self.structure || self.compositions || self.narratives || self.entities || self.session
    }
}
// Serialize only on a diagnostic read. No frame wake or shared memory required.
#[derive(serde::Serialize)]
struct Sample {
    tick: u64,
    at: f64,
    ms: f64,
    input: Vec<f64>,
    work: Work,
    render: Vec<String>,
    graph: Vec<String>,
    changes: Vec<String>,
    changed: usize,
    interaction: Option<String>,
}
struct Trace {
    token: String,
    detailed: bool,
    released: Option<String>,
    previous: Work,
    frames: std::collections::VecDeque<Sample>,
    dropped: u64,
}
impl Work {
    fn since(&self, old: &Self) -> Self {
        macro_rules! diff {
            ($($key:ident),*)=>{Self{$($key:self.$key-old.$key,)*live_panels:self.live_panels,live_worlds:self.live_worlds,shadow_maps:self.shadow_maps,trace:None}}
        }
        diff!(
            layout_ms,
            graph_ms,
            model_collect_ms,
            project_ms,
            compose_ms,
            spatial_ms,
            camera_ms,
            submit_ms,
            asks,
            projections,
            placements,
            overwritten,
            recordings,
            inserted,
            removed,
            kept,
            leaf_patches,
            parts,
            boxes,
            passed,
            pan_replays,
            zoom_replays,
            prepared_draws,
            batch_bytes,
            overlay_updates,
            overlay_pixels,
            compositions,
            cameras,
            rebuilds,
            patches,
            object_rows,
            light_writes,
            shadow_passes,
            shadow_draws,
            pose_rows,
            material_rows,
            geometry_bytes,
            bytes,
            presents,
            raster_bytes,
            instances_3d,
            point_bytes,
            point_writes,
            point_allocations,
            point_revisions,
            point_draws,
            point_instances
        )
    }
}
struct MoveDrag {
    /// Every selected node moves with the first, the one pressed.
    handles: Vec<iron_document::DragHandle>,
    into_page: Affine,
    duplicate: Option<(iron_document::Version, Vec<NodeId>)>,
    click: Click,
}
/// What a press on the selection does when it is released without a drag.
enum Click {
    Keep,
    Only(NodeId),
    Remove(NodeId),
    Clear,
}
enum Gesture {
    /// Holding something that waits for the pointer to move.
    Reach(wiring::Hot),
    Link(wiring::Link),
    Plug(wiring::Plug),
    /// A standard component on its way out of the Library.
    Library(String),
    Crop,
    Draw(tools::Press),
    Grip(tools::Grip),
    /// Selecting characters in the text edit.
    Text,
    Control(interaction::Control, Affine, Point),
    Pan,
    /// Turning a 3D page, in a panel or in a frame, and whether it has moved.
    Orbit(Option<NodeId>, bool),
    /// Moving, turning or scaling in a 3D page.
    Space(Box<crate::gizmo::Drag>, Click),
    Slide(space::Slide),
    Transform(transform::Grip, Option<NodeId>),
    Drag(MoveDrag),
    Marquee(select::Marquee),
    /// Notches of the wheel on something that listens for it: one step once it
    /// has rested. When it last turned, and what the step is called.
    Wheel(f64, String),
    /// Over the points of the path being edited, added to those given.
    PointMarquee(Point, Vec<NodeId>),
    Ends(drags::Ends),
    Sequence(drags::Sequence, Click),
    Stroke(drags::Stroke),
}
/// Tell the code models what changed, which are no longer shown, and which
/// are not to run yet.
fn queries(host: &Host, doc: &mut Store, requests: Vec<query::Request>, work: &mut Work) {
    work.asks += requests.len() as u64;
    if work.trace.is_some() {
        for r in requests.iter().take(8) {
            work.note(|| {
                format!(
                    "Request {} / {} · {}",
                    r.node,
                    r.seq,
                    r.model.chars().take(48).collect::<String>()
                )
            });
        }
    }
    for n in doc.ended_feeds() {
        host.feed(&n.to_string(), None);
    }
    let (feeds, requests): (Vec<_>, Vec<_>) = requests.into_iter().partition(|r| *r.model == *query::FEED);
    for r in feeds {
        if !host.feed(&r.node.to_string(), Some((r.seq, &r.source, tell_value(&r.input)))) {
            doc.resolve_query(r.node, r.seq, Err("a feed runs in the web app only, so far".into()));
        }
    }
    if requests.is_empty() {
        return;
    }
    let jobs: Vec<_> = requests.into_iter().map(|r| json!({"node": r.node, "seq": r.seq, "model": &*r.model, "input": query::to_plain(&r.input)})).collect();
    host.emit(json!({"ty":"queries","requests":jobs,"reset":false}));
}
impl View {
    /// Move by whole device pixels, carrying the rest to the next move, so
    /// kept layers and edges stay on the pixel grid they were drawn on.
    fn pan(&mut self, by: kurbo::Vec2) {
        let by = by + self.rest;
        let whole = kurbo::Vec2::new(by.x.round(), by.y.round());
        self.rest = by - whole;
        self.transform = Affine::translate(whole) * self.transform;
    }
    pub(crate) fn reach(&self) -> f64 {
        self.policy
            .get(Field::HIT)
            .parse::<f64>()
            .unwrap_or(1.)
            .max(0.)
            * self.dpr
    }
    fn slop(&self) -> f64 {
        self.policy
            .get(Field::SLOP)
            .parse::<f64>()
            .unwrap_or(3.)
            .max(0.)
            * self.dpr
    }
    /// NaN for a plane the point is not on, or not in front of.
    fn local(&self, p: Point) -> Point {
        if self.plane.is_none() {
            return p - kurbo::Vec2::new(self.rect[0] as f64, self.rect[1] as f64);
        }
        let on = self.through.map(|m| m * glam::DVec3::new(p.x, p.y, 1.));
        on.filter(|q| q.z > 0.)
            .map_or(Point::new(f64::NAN, f64::NAN), |q| self.transform * Point::new(q.x / q.z, q.y / q.z))
    }
    pub(crate) fn world(&self, p: Point) -> Point {
        self.transform.inverse() * self.local(p)
    }
    fn contains(&self, p: Point) -> bool {
        !self.covered && self.over(p)
    }
    fn over(&self, p: Point) -> bool {
        let p = self.local(p);
        p.x >= 0. && p.y >= 0. && p.x < self.rect[2] as f64 && p.y < self.rect[3] as f64
    }
}
impl Editor {
    pub(crate) fn new(host: Host, size: [u32; 2], dpr: f64) -> Self {
        Self {
            host,
            doc: Store::new(),
            selection: vec![],
            instance: crate::host::instance(),
            views: vec![],
            changed: true,
            gpu: None,
            room: None,
            size,
            dpr,
            ahead: 0.,
            start: now_ms(),
            specs: BTreeMap::new(),
            default_page: None,
            left: BTreeMap::new(),
            observed: BTreeMap::new(),
            pointer: Point::ZERO,
            drawing: Drawing::default(),
            points: None,
            solids: Default::default(),
            boxes: Default::default(),
            cut: None,
            panning: false,
            leave_points: false,
            pressed: None,
            inside: vec![],
            crop: None,
            text: None,
            text_sent: None,
            photos: Default::default(),
            hovered: None,
            probe: vec![],
            marked: vec![],
            captures: Default::default(),
            hover_panel: None,
            cursor: String::new(),
            snapping: true,
            snap: None,
            hot: None,
            placing: None,
            controls_hidden: false,
            library: None,
            press_origin: Point::ORIGIN,
            editing_panel: None,
            hover_dirty: false,
            last_press: None,
            gesture: None,
            space: Default::default(),
            modifiers: 0,
            version: 0,
            session: 0,
            revision: 0,
            reset: true,
            dark: false,
            announced: vec![],
            marks: Default::default(),
            interests: Default::default(),
            all: false,
            live: Default::default(),
            live_nodes: Default::default(),
            unsent: Default::default(),
            motion: None,
            counts: BTreeMap::new(),
            ticks: 0,
            continuous: false,
            layout: true,
            refresh: true,
            work: Work::default(),
            trace: None,
            timeline: None,
            keymaps: BTreeMap::new(),
        }
    }
    /// A new shell owns all panel and input state. Keep the document and
    /// history, discard the old reader and withdraw unfinished gestures.
    pub fn reset_session(&mut self) {
        self.finish(true);
        self.finish_text(true);
        self.finish_crop(true);
        self.doc.cancel_gesture();
        self.cancel_captures();
        self.doc.disconnect_models();
        self.specs.clear();
        self.sync_views();
        self.left.clear();
        self.interests.clear();
        self.marks = Default::default();
        self.all = false;
        self.live = Default::default();
        self.live_nodes.clear();
        self.unsent = Default::default();
        self.motion = None;
        self.modifiers = 0;
        self.panning = false;
        self.pressed = None;
        self.reset = true;
        self.changed = true;
        self.refresh = true;
        self.reset_input();
    }
    pub fn presents(&self) -> u64 { self.work.presents }
    pub fn has_views(&self) -> bool { !self.views.is_empty() }
    pub fn dragging(&self) -> bool { self.gesture.is_some() || self.doc.active_gesture().is_some() }

    pub fn resize(&mut self, size: [u32; 2]) {
        self.size = size;
        self.changed = true;
    }
    pub fn set_scale_factor(&mut self, dpr: f64) {
        for v in &mut self.views {
            v.transform = Affine::scale(dpr / self.dpr) * v.transform;
        }
        self.layout = true;
        self.dpr = dpr;
        self.changed = true;
    }
    pub fn set_frame_time(&mut self, ahead: f64) {
        self.ahead = if ahead.is_finite() { ahead } else { 0. };
    }
    pub fn fonts_changed(&mut self) {
        self.refresh = true;
        self.changed = true;
    }
    fn sync_views(&mut self) {
        let tree = self.doc.tree();
        let mut old = std::mem::take(&mut self.views);
        for (id, (spec, rect)) in &self.specs {
            let page = if spec.is_empty() {
                if self.default_page.is_none() {
                    let mut pages = tree.roots().iter().copied().filter(|&n| tree.ty_of(n).is_some_and(|ty| ty.name() == "composition"));
                    self.default_page = pages.clone().find(|&c| composition::dims(tree, c) == Some(Dims::Two)).or_else(|| pages.next());
                }
                self.default_page
            } else {
                document::page(tree, spec)
            };
            let Some(page) = page else { continue };
            let mut v = if let Some(i) = old.iter().position(|v| v.id == *id && v.page == page) {
                old.swap_remove(i)
            } else {
                let left = self.left.remove(&(id.clone(), page));
                let full = !page.is_session() && composition::dims(tree, page) == Some(Dims::Two) && !tree.children(page).is_empty();
                View {
                    id: id.clone(),
                    page,
                    rect: *rect,
                    transform: left.map_or(Affine::scale(self.dpr), |(m, dpr)| Affine::scale(self.dpr / dpr) * m),
                    fit: if left.is_none() && full { Fit::Settling(now_ms()) } else { Fit::No },
                    orbit: [0.; 2],
                    plane: None,
                    region: Rect::ZERO,
                    through: None,
                    covered: false,
                    dpr: self.dpr,
                    policy: Values::default(),
                    rest: Default::default(),
                }
            };
            v.dpr = self.dpr;
            v.rect = *rect;
            self.views.push(v);
        }
        // A fitted page is fitted again when it is next shown.
        for v in old.iter().filter(|v| v.plane.is_none() && v.fit == Fit::No) {
            self.left.insert((v.id.clone(), v.page), (v.transform, v.dpr));
        }
        self.stand(old);
        let tree = self.doc.tree();
        let visible =
            composition::shown(tree, &self.views.iter().map(|v| v.page).collect::<Vec<_>>());
        self.observed.retain(|p, o| {
            if visible.contains(p) {
                true
            } else {
                self.doc.unobserve(*o);
                false
            }
        });
        for page in visible {
            self.observed.entry(page).or_insert_with(|| {
                self.doc.observe(Interest::Region {
                    composition: page,
                    rect: [-1e9, -1e9, 2e9, 2e9],
                    zoom: 1.,
                })
            });
        }
    }
    fn fit_views(&mut self) {
        let Some(gpu) = &self.gpu else { return };
        // Drawn, with nothing left to answer or to draw.
        let still = !self.changed && !self.doc.has_pending_queries();
        for v in &mut self.views {
            let page = match v.fit {
                Fit::No => continue,
                Fit::To(r) => Some(r),
                Fit::Settling(_) => gpu.extent(v.page),
                Fit::Glide { from, to, since } => {
                    let u = iron_document::time::ease("ease_in_out", ((now_ms() - since) / GLIDE_MS).clamp(0., 1.));
                    // The middle of the view goes straight there, and the zoom evenly.
                    let c = Point::new(v.rect[2] as f64 / 2., v.rect[3] as f64 / 2.);
                    let (a, b) = (from.as_coeffs()[0], to.as_coeffs()[0]);
                    let (p, z) = ((from.inverse() * c).lerp(to.inverse() * c, u), a * (b / a).powf(u));
                    v.transform = if u < 1. { Affine::translate(c.to_vec2() - p.to_vec2() * z) * Affine::scale(z) } else { to };
                    v.fit = if u < 1. { v.fit } else { Fit::No };
                    self.changed = true;
                    self.continuous |= u < 1.;
                    continue;
                }
            };
            let Some(r) = page.filter(|r| r.area() > 0.) else { continue };
            if matches!(v.fit, Fit::Settling(since) if still || now_ms() - since > 2000.) {
                v.fit = Fit::To(r);
            }
            let (w, h) = (v.rect[2] as f64, v.rect[3] as f64);
            let z = (w / r.width()).min(h / r.height()).min(v.dpr).max(ZOOM.0 * v.dpr);
            // A page that fits as it is stays where it is.
            let at = if z == v.dpr { Vec2::ZERO } else { Point::new(w / 2., h / 2.).to_vec2() - r.center().to_vec2() * z };
            let to = Affine::translate((at.x.round(), at.y.round())) * Affine::scale(z);
            self.changed |= to != v.transform;
            v.transform = to;
        }
    }
    /// The view under the pointer is the person's to place from now on.
    fn unfit(&mut self) {
        if let Some(i) = self.panel_at() {
            self.views[i].fit = Fit::No;
        }
    }
    fn view_focus(&self, v: &View) -> Focus {
        let tree = self.doc.tree();
        let mut scope = self
            .selection
            .first()
            .filter(|&&id| composition::composition_of(tree, id) == Some(v.page))
            .map(|&id| contexts::chain_of(tree, id))
            .unwrap_or_default();
        scope.pop();
        let mut states = Vec::new();
        if self.editing_panel.as_ref() == Some(&v.id) {
            states.push("editing-points");
        }
        if self.text.as_ref().is_some_and(|e| e.panel == v.id) {
            states.push("editing-text");
        }
        if tree
            .children(v.page)
            .iter()
            .any(|&c| iron_document::expand::main_definition(tree, c).is_some())
        {
            states.push("main");
        }
        Focus {
            world: Some(v.page),
            scope,
            states,
        }
    }
    fn publish_focus(&mut self) {
        let previous = std::mem::take(&mut self.keymaps);
        let r = self.doc.resolver();
        let global = r.workspace_values();
        self.editing_panel = self.points.as_ref().map(|p| p.panel.clone());
        let focuses: Vec<_> = self.views.iter().map(|v| self.view_focus(v)).collect();
        for (v, focus) in self.views.iter_mut().zip(focuses) {
            let policy = r.view_values(&focus);
            let changed = v.policy != policy;
            v.policy = policy;
            let values = &v.policy;
            let commands = iron_document::commands::merge_keymaps(
                global.get(Field::COMMAND_KEYS),
                values.get(Field::COMMAND_KEYS),
            );
            self.keymaps.insert(v.id.clone(), commands.clone());
            if !changed && previous.get(&v.id) == Some(&commands) && !self.reset {
                continue;
            }
            self.host.emit(
                json!({"ty":"focus","panel":v.id,"palette":values.get(Field::PALETTE),"keys":values.get(Field::KEYS),"commands":commands}),
            );
        }
    }
    fn trace_command(&mut self, args: &[Value]) -> Result<String, String> {
        let [Value::String(action), Value::String(token)] = args else {
            return Err("Expected trace action and owner".into());
        };
        match action.as_str() {
            "start" | "detail" => {
                let detailed = action == "detail";
                self.doc.set_frame_trace(false);
                self.doc.set_frame_trace(detailed);
                self.work.trace = Some(Vec::new());
                self.trace = Some(Trace {
                    token: token.clone(),
                    detailed,
                    released: None,
                    previous: self.work.clone(),
                    frames: Default::default(),
                    dropped: 0,
                });
            }
            "read" | "stop" => {
                let Some(t) = self.trace.as_mut().filter(|t| t.token == *token) else {
                    return Ok("null".into());
                };
                let frames = std::mem::take(&mut t.frames);
                let dropped = std::mem::take(&mut t.dropped);
                if action == "stop" {
                    self.doc.set_frame_trace(false);
                    self.work.trace = None;
                    self.trace = None;
                }
                return serde_json::to_string(&(frames, dropped)).map_err(|e| e.to_string());
            }
            _ => return Err("Unknown trace action".into()),
        }
        Ok("true".into())
    }

    fn update_hover(&mut self) {
        self.hover_dirty = false;
        if self.hover_space() {
            return;
        }
        let view = self.views.iter().find(|v| v.contains(self.pointer));
        let hit = view.and_then(|v| Some((v, self.gpu.as_ref()?.hit(&self.doc, v, v.world(self.pointer))?)));
        let hot = view.and_then(|v| Some((v.id.clone(), self.hot_at(v)?)));
        let covered = hot.as_ref().is_some_and(|(_, h)| h.covers());
        let near = view.is_some_and(|v| self.placing.as_ref().is_some_and(|p| p.panel == v.id));
        let hover = hit.filter(|_| !covered && !near).and_then(|(v, hit)| {
            let at = hit.world.inverse() * v.world(self.pointer);
            interaction::target(
                &self.doc,
                interaction::cell(&self.doc, hit.id, at),
                &self.selection,
                self.modifiers & 10 != 0,
                false,
            )
        });
        let over = hit.map(|(_, hit)| hit.id);
        let panel = view.filter(|_| hover.is_some()).map(|v| v.id.clone());
        self.changed |= near || self.hot != hot;
        self.hot = hot;
        self.cross(over);
        if self.hovered != hover || panel != self.hover_panel || self.reset {
            self.hovered = hover;
            self.hover_panel = panel;
            self.changed = true;
            self.host.emit(json!({"ty":"hover","list":hover.into_iter().collect::<Vec<_>>()}));
        }
    }
    /// Tell the document's actions what the pointer came into and left.
    fn cross(&mut self, over: Option<NodeId>) {
        if self.inside.is_empty() && !self.doc.has_actions() {
            return;
        }
        let inside = over.map(|n| self.doc.hover_listeners(n)).unwrap_or_default();
        if inside == self.inside {
            return;
        }
        let was = std::mem::replace(&mut self.inside, inside.clone());
        for &n in was.iter().filter(|n| !inside.contains(n)) {
            self.fire(n, "leave", true);
        }
        for &n in inside.iter().rev().filter(|n| !was.contains(n)) {
            self.fire(n, "enter", true);
        }
    }
    fn fire(&mut self, node: NodeId, event: &str, at: bool) {
        let ts = crate::host::timestamp();
        let human = iron_document::Actor::Human;
        let fired = if at {
            self.doc.fire_at(node, event, human, ts)
        } else {
            self.doc.fire(node, event, human, ts)
        };
        if let Err(why) = fired {
            log::warn!("{event} on {node}: {why}");
        }
        self.changed = true;
    }
    fn update_cursor(&mut self) {
        let next = (|| -> Option<String> {
            let v = self.views.iter().find(|v| v.contains(self.pointer))?;
            let at = v.world(self.pointer);
            if self.crop.as_ref().is_some_and(|(id, _)| *id == v.id) {
                return Some("crosshair".into());
            }
            if let (None, Some(_)) = (&self.gesture, &self.space.stage) {
                return self.space.hot.map(|_| "grab".into());
            }
            match &self.gesture {
                Some((_, Gesture::Space(..) | Gesture::Orbit(..) | Gesture::Slide(_))) => return Some("grabbing".into()),
                Some((_, Gesture::Transform(g, ..))) => return Some(g.cursor().into()),
                Some((_, Gesture::Pan | Gesture::Drag(..))) => return Some("grabbing".into()),
                Some((_, Gesture::Ends(e))) => return Some(e.cursor().into()),
                Some((_, Gesture::Sequence(..))) => return Some("grabbing".into()),
                Some((_, Gesture::Marquee(_) | Gesture::PointMarquee(..))) => return None,
                Some((_, Gesture::Link(_))) => return Some("crosshair".into()),
                Some((_, Gesture::Plug(_) | Gesture::Library(_))) => return Some("grabbing".into()),
                _ if self.panning => return Some("grab".into()),
                _ if self.placing.as_ref().is_some_and(|p| p.panel == v.id) => return Some("crosshair".into()),
                _ => {}
            }
            if self
                .text
                .as_ref()
                .is_some_and(|e| e.panel == v.id && e.contains(&self.doc, at))
            {
                return Some("text".into());
            }
            if let Some(c) = self.hot.as_ref().filter(|(panel, _)| *panel == v.id).and_then(|(_, h)| h.cursor()) {
                return Some(c.into());
            }
            match self.drawing.tool {
                Tool::Rect | Tool::Ellipse | Tool::Table | Tool::Empty | Tool::Port | Tool::Wire | Tool::Place(_) => {
                    return Some("crosshair".into());
                }
                Tool::Text => return Some("text".into()),
                Tool::Pen => {
                    return Some(
                        self.drawing
                            .pen
                            .cursor(&self.doc, v.transform, v.transform * at, 6. * v.reach())
                            .into(),
                    );
                }
                Tool::Select => {}
            }
            if let Some(edit) = &self.points {
                let mods = self.modifiers;
                if edit.panel == v.id
                    && let Some(grip) = edit.overlay(&self.doc, v, Some((at, mods))).1
                {
                    return Some(grip.cursor(mods).into());
                }
            } else if let Some(id) = commands::lone(&self.selection)
                && !self.doc.writes_frozen()
                && let Some(ends) = drags::Ends::hit(&self.doc, &self.boxes, v, id, at)
            {
                return Some(ends.cursor().into());
            } else if !self.doc.writes_frozen()
                && !self.selection.is_empty()
                && let ids = select::outermost(self.doc.tree(), &self.selection)
                && let Some(grip) =
                    transform::overlay(&self.doc, &self.boxes, &ids, v, at, &mut tools::Overlay::default())
            {
                return Some(grip.cursor().into());
            }
            let chain = contexts::chain_of(self.doc.tree(), self.hovered?);
            let fields = self
                .doc
                .resolver()
                .values(&chain, chain.len().checked_sub(1)?);
            let cursor = fields.get(Field::CURSOR);
            if cursor != "auto" {
                return Some(cursor.into());
            }
            matches!(fields.get(Field::DRAG), "track" | "ring").then(|| "grab".into())
        })()
        .unwrap_or_else(|| "default".into());
        if self.cursor != next {
            self.cursor = next;
            self.host.emit(json!({"ty":"cursor","cursor":self.cursor}));
        }
    }
    /// Take in what programs answered, which the host may wait for a little.
    /// Whether anything came.
    fn take_answers(&mut self) -> bool {
        let start = now_ms();
        let answers = self.host.live();
        self.work.model_collect_ms += now_ms() - start;
        for bytes in &answers {
            match self.doc.take_in(bytes) {
                Ok(taken) => self.changed |= taken,
                Err(why) => self.work.note(|| why),
            }
        }
        !answers.is_empty()
    }
    pub fn tick(&mut self) {
        if self.crop.as_ref().is_some_and(|(panel, c)| {
            !self.selection.contains(&c.id())
                || !self.views.iter().any(|v| {
                    v.id == *panel
                        && composition::composition_of(self.doc.tree(), c.id()) == Some(v.page)
                })
        }) {
            self.finish_crop(true);
        }
        if self.text.as_ref().is_some_and(|e| {
            !self.selection.contains(&e.id)
                || !self.doc.tree().is_live(e.id)
                || !self.views.iter().any(|v| v.id == e.panel)
        }) {
            self.finish_text(false);
        }
        let start = now_ms();
        self.ticks += 1;
        if matches!(self.gesture, Some((_, Gesture::Wheel(at, _))) if start - at > 300.) {
            self.finish(false);
        }
        if self.reset {
            if let Some(t) = &self.trace {
                self.doc.set_frame_trace(t.detailed);
            }
            self.doc.set_theme(self.dark);
            self.doc.set_motion(true);
            self.doc.set_observe_all(false);
        }
        // A family that arrived measures differently from its stand-in.
        self.changed |= self.doc.refresh_text();
        self.sync_library();
        self.check_holds();
        let version = self.doc.authored().version().0;
        if self.reset { self.default_page = None; }
        if self.layout || self.reset || version != self.version {
            self.sync_views();
        }
        if self.reset
            || self.layout
            || self.refresh
            || version != self.version
            || self.doc.session_version() != self.session
        {
            let _ = iron_document::timeline_view::sync_themed(
                &mut self.doc,
                &mut self.timeline,
                !self.dark,
            );
        }
        self.layout = false;
        let settled = now_ms();
        self.work.layout_ms += settled - start;
        let now = (now_ms() - self.start + self.ahead) / 1000.;
        let out = self.doc.advance(now);
        self.continuous = out.wake.continuous;
        queries(&self.host, &mut self.doc, out.queries, &mut self.work);
        // One batch of programs is out at a time, and what it answers may be
        // work for others. Go round until none has any, or the host has
        // waited as long as a frame allows and brings nothing.
        // What came before the next batch goes is not about that one.
        self.take_answers();
        loop {
            if let Some(batch) = self.doc.hand_out(now) {
                self.work.asks += batch.turns.len() as u64;
                self.host.ask(self.doc.tell(&batch));
            }
            if !self.take_answers() {
                break;
            }
        }
        // An answer may have started a clock, and then the next frame is its first.
        self.continuous |= self.doc.programs_tick();
        // What asks a Model of something a program or a drag moved.
        let due = self.doc.advance_queries(now);
        queries(&self.host, &mut self.doc, due, &mut self.work);
        let version = self.doc.authored().version().0;
        let session = self.doc.session_version();
        let authored = version != self.version;
        let reset = self.reset;
        let motion = if self.gesture.is_some() || self.doc.gesture_in_progress() {
            Some("drag")
        } else {
            self.continuous.then_some("play")
        };
        // A commit reaches every panel, whatever goes on moving.
        let moving = motion.is_some() && !authored && !reset;
        let read_marks = !moving || self.live.expressions;
        if read_marks {
            self.marks.catch_up(&mut self.doc);
        }
        let delta = self.doc.take_changes();
        let expressions = if read_marks {
            let missed = std::mem::take(&mut self.unsent.marks);
            self.marks.changed(&self.doc, (!missed).then_some(&delta))
        } else {
            self.unsent.marks = true;
            vec![]
        };
        // Fonts and loads change boxes without changing a node.
        if self.reset || self.refresh {
            self.boxes.clear();
        } else {
            self.boxes.changed(&self.doc, &delta.geometry);
        }
        self.work.graph_ms += now_ms() - settled;
        let structure = reset || panels::scene_structure(&self.doc, &delta);
        let (compositions, narratives, entities) = document::lists_changed(self.doc.tree(), &delta);
        let default_changed = compositions && self.default_page.take().is_some();
        if structure || default_changed {
            self.sync_views();
        }
        self.fit_views();
        if structure
            || authored
            || self.announced != self.selection
            || self.editing_panel.as_ref() != self.points.as_ref().map(|p| &p.panel)
            || self.views.len() != self.keymaps.len()
            || self.views.iter().any(|v| !self.keymaps.contains_key(&v.id))
        {
            self.publish_focus();
        }
        if self.points.as_ref().is_some_and(|edit| {
            !self.selection.contains(&edit.path)
                || self
                    .doc
                    .tree()
                    .ty_of(edit.path)
                    .is_none_or(|t| t.name() != "path")
        }) {
            self.points = None;
            self.changed = true;
        }
        self.meet_peers();
        let input_changed = self.hover_dirty || self.changed || reset || authored;
        if self.hover_dirty && self.gesture.is_none() && !reset && !authored && !structure {
            self.update_hover();
        }
        if self.changed || reset || self.announced != self.selection {
            let mut states = BTreeMap::<NodeId, Vec<&'static str>>::new();
            if let Some(h) = self.hovered {
                states.entry(h).or_default().push("hovered");
            }
            for &id in &self.selection {
                let s = states.entry(id).or_default();
                s.push("selected");
                if matches!(
                    self.gesture,
                    Some((
                        _,
                        Gesture::Drag(..)
                            | Gesture::Transform(..)
                            | Gesture::Grip(_)
                            | Gesture::Ends(_)
                            | Gesture::Sequence(..)
                            | Gesture::Space(..)
                    ))
                ) {
                    s.push("pressed");
                    if self.press_origin.distance(self.pointer) > 3. * self.dpr {
                        s.push("dragged");
                    }
                }
            }
            if self.doc.interaction() != &states {
                let mut values = BTreeMap::new();
                let old = self.doc.interaction();
                for &node in old.keys().chain(states.keys()) {
                    if old.get(&node) == states.get(&node)
                        || !self
                            .doc
                            .tree()
                            .has(node, iron_document::FacetKind::Interaction)
                    {
                        continue;
                    }
                    for field in ["hovered", "selected", "pressed", "dragged"] {
                        let on = states.get(&node).is_some_and(|s| s.contains(&field));
                        values.insert(
                            iron_document::Leaf {
                                node,
                                path: format!("interaction.{field}").parse().unwrap(),
                            },
                            iron_document::Value::Bool(on),
                        );
                    }
                }
                self.doc.set_interaction(states);
                if !values.is_empty() {
                    let producer = self
                        .doc
                        .producer("interaction")
                        .unwrap_or_else(|| self.doc.register_producer("interaction"));
                    self.doc.publish_delta(producer, values, &[]);
                }
            }
        }
        let mut retry = false;
        let finish = self.gpu.as_ref().is_some_and(panels::Panels::finish_due);
        if self.changed || reset || authored || !delta.is_empty() || out.changed || finish {
            let again = self.fit_planes(&delta, self.refresh || reset);
            let marks = self.marks();
            if let Some(gpu) = &mut self.gpu {
                // The pen's next point, before it is pressed.
                let hovering = self.snapping && self.gesture.is_none();
                let pen = self.views.iter().filter(|_| hovering).find_map(|v| {
                    v.contains(self.pointer).then_some(())?;
                    let (to, guides) = self.drawing.align(&self.doc, v, v.world(self.pointer), self.modifiers)?;
                    Some((v.id.as_str(), to, guides))
                });
                let aim = pen.as_ref().map(|p| p.1);
                let pivot = self.placing.as_ref().map(|p| (p.panel.as_str(), p.guides()));
                let aligned = pen.map(|(id, _, guides)| (id, guides)).or(pivot);
                let overlay = if let Some((panel, c)) = &self.crop {
                    self.views
                        .iter()
                        .find(|v| v.id == *panel)
                        .map(|v| (v.id.as_str(), c.overlay(&self.doc, v)))
                } else if let Some(edit) = &self.text {
                    self.views
                        .iter()
                        .find(|v| v.id == edit.panel)
                        .map(|v| (v.id.as_str(), edit.overlay(&self.doc, v)))
                } else if let Some((panel, Gesture::Marquee(m))) = &self.gesture {
                    self.views.iter().find(|v| v.id == *panel).map(|v| {
                        let overlay = tools::Overlay {
                            marquee: Some(v.transform.transform_rect_bbox(m.rect())),
                            ..Default::default()
                        };
                        (v.id.as_str(), overlay)
                    })
                } else if let Some(edit) = &self.points {
                    self.views.iter().find(|v| v.id == edit.panel).map(|v| {
                        let mut overlay = edit.overlay(&self.doc, v, None).0;
                        if let Some((_, Gesture::PointMarquee(from, _))) = &self.gesture {
                            let r = Rect::from_points(*from, v.world(self.pointer));
                            overlay.outline.extend(v.transform.transform_rect_bbox(r).to_path(0.1));
                        }
                        (v.id.as_str(), overlay)
                    })
                } else {
                    let placing = matches!(self.drawing.tool, Tool::Wire | Tool::Place(_));
                    let over = self.views.iter().filter(|_| placing).find(|v| v.contains(self.pointer));
                    let panel = over.map(|v| &v.id).or(self.drawing.destination.as_ref().map(|d| &d.0));
                    panel.and_then(|id| {
                        let view = self.views.iter().find(|v| v.id == *id)?;
                        let press = match &self.gesture {
                            Some((_, Gesture::Draw(p))) => Some(p),
                            _ => None,
                        };
                        self.drawing
                            .preview(
                                &self.doc,
                                view,
                                press,
                                aim.unwrap_or_else(|| view.world(self.pointer)),
                                self.modifiers,
                            )
                            .map(|o| (id.as_str(), o))
                    })
                };
                retry = !gpu.render(
                    self.size,
                    &mut self.photos,
                    &self.doc,
                    &self.views,
                    &self.selection,
                    overlay.as_ref(),
                    &marks,
                    self.hover_panel.as_deref().zip(self.hovered),
                    &[&self.probe[..], &self.marked[..]].concat(),
                    aligned.or_else(|| {
                        let (panel, _) = self.gesture.as_ref()?;
                        Some((panel.as_str(), self.snap.as_ref()?.guides()))
                    }),
                    &delta,
                    &self.boxes,
                    self.refresh || reset,
                    &mut self.work,
                    &mut self.counts,
                );
            }
            self.hover_dirty |= self.changed
                || self.announced != self.selection
                || self.gesture.is_some()
                || reset
                || authored
                || structure
                || self.refresh
                || self
                    .views
                    .iter()
                    .find(|v| v.contains(self.pointer))
                    .is_some_and(|v| {
                        self.gpu
                            .as_ref()
                            .is_some_and(|gpu| gpu.hit_changed(v, v.world(self.pointer)))
                    });
            self.changed = retry || again;
        }
        self.report();
        self.advance_captures();
        if self.gesture.is_none() && self.hover_dirty {
            self.update_hover();
        }
        if input_changed || self.changed {
            self.update_cursor();
        }
        self.publish_text();
        let fonts: Vec<_> = iron_text::engine()
            .take_wanted()
            .into_iter()
            .map(|f| json!({"family":f.name,"file":f.file}))
            .collect();
        if !fonts.is_empty() {
            let generation = iron_text::engine().generation();
            self.host.emit(json!({"ty":"fonts","fonts":fonts}));
            // A bundled family can arrive synchronously inside the callback.
            if iron_text::engine().generation() != generation {
                self.fonts_changed();
            }
        }
        if authored && !reset {
            self.host.emit(json!({"ty":"documentChanged","version":version}));
        }
        // A marquee's selection is not one yet.
        let sweeping = matches!(self.gesture, Some((_, Gesture::Marquee(_) | Gesture::PointMarquee(..))));
        if reset || (self.announced != self.selection && !sweeping) {
            self.announced = self.selection.clone();
            self.host.emit(json!({"ty":"selection","list":self.selection}));
        }
        let nodes = delta.nodes();
        // Session chrome has its own revision.
        if reset || authored || nodes.iter().any(|n| !n.is_session()) {
            self.revision += 1;
        }
        if motion != self.motion {
            self.motion = motion;
            self.host.emit(json!({"ty":"motion","motion":motion}));
        }
        // Who waits for a model hears that it rests, also if nothing came of its turn.
        let rested = self.doc.take_rested();
        let say = |nodes: &[NodeId], expressions: &[String], s: &Unsent, moving: bool| {
            self.host.emit(
                json!({"ty":"stateChanged","version":version,"sessionVersion":session,"resolvedVersion":self.revision,"nodes":nodes,"expressions":expressions,
            "authored":authored,"structure":s.structure,"compositions":s.compositions,"narratives":s.narratives,"entities":s.entities,"reset":reset,"moving":moving,
            "canUndo":self.doc.history().can_undo() || self.doc.can_untry(),"canRedo":self.doc.history().can_redo()}),
            );
        };
        let now = Unsent {
            structure,
            compositions,
            narratives,
            entities,
            session: session != self.session,
            ..Default::default()
        };
        // Only a commit concerns nodes nobody asked to follow.
        let heard = nodes.iter().copied().filter(|n| authored || self.all || self.interests.contains(n));
        self.unsent.add(now, heard.chain(rested.iter().copied()));
        if !moving {
            let all = std::mem::take(&mut self.unsent);
            if authored || reset || all.any() || !expressions.is_empty() {
                say(&Vec::from_iter(all.nodes.iter().copied()), &expressions, &all, false);
            }
        } else if self.live.all || self.live.expressions || !self.live_nodes.is_empty() || !rested.is_empty() {
            let live: Vec<_> = nodes.iter().copied().filter(|n| self.live.all || self.live_nodes.contains(n)).chain(rested).collect();
            if structure || !live.is_empty() || !expressions.is_empty() {
                let now = Unsent { structure, ..Default::default() };
                say(&live, &expressions, &now, true);
            }
        }
        let active = self.trace.as_ref().and_then(|_| self.gesture_label());
        if let Some(trace) = &mut self.trace {
            let released = trace.released.take();
            let input = self.host.trace_input(start);
            let mut render = std::mem::take(self.work.trace.as_mut().unwrap());
            let mut changes = Vec::new();
            if trace.detailed || now_ms() - input[1] > 5. {
                for l in delta.values.iter().take(24) {
                    let name = self
                        .doc
                        .tree()
                        .get::<iron_document::facet::Name>(l.node)
                        .and_then(|n| n.text.constant())
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    changes.push(format!(
                        "{} {} · {}",
                        l.node,
                        name.chars().take(48).collect::<String>(),
                        l.path
                    ));
                }
            }
            let graph = if trace.detailed {
                self.doc.take_frame_trace()
            } else {
                Vec::new()
            };
            if trace.frames.len() == 256 {
                trace.frames.pop_front();
                trace.dropped += 1;
            }
            if render.len() == 32 {
                render.push("Further renderer events may be omitted".into());
            }
            // Worker and window use different performance.timeOrigin values.
            let started = input[1];
            trace.frames.push_back(Sample {
                interaction: active.or(released),
                tick: self.ticks,
                at: input[0] + started,
                ms: now_ms() - started,
                input,
                work: self.work.since(&trace.previous),
                render,
                graph,
                changes,
                changed: delta.values.len(),
            });
            trace.previous.clone_from(&self.work);
        }
        self.version = version;
        self.session = session;
        self.refresh = retry;
        self.reset = false;
        if reset {
            self.host.emit(json!({"ty":"scopeReady"}));
        }
    }
    pub fn dispatch(&mut self, name: &str, args: &[Value]) -> Result<String, String> {
        let reply = self.dispatch_inner(name, args)?;
        #[cfg(debug_assertions)]
        crate::reply_checks::validate(name, &reply)?;
        Ok(reply)
    }

    fn dispatch_inner(&mut self, name: &str, args: &[Value]) -> Result<String, String> {
        if self.trace.is_some() {
            match (name, args) {
                (
                    "inspect_scrub",
                    [
                        Value::String(id),
                        Value::String(leaf),
                        Value::String(phase),
                        ..,
                    ],
                ) => self
                    .work
                    .note(|| format!("Inspector {phase} · {id} · {leaf}")),
                ("clock_set" | "timeline_axis" | "timeline_key" | "inspect_animate", _) => {
                    self.work.note(|| format!("Timeline · {name}"))
                }
                _ => {}
            }
        }
        let text = match name {
            "import_svg" | "import_svg_flat" => {
                let [Value::String(text)] = args else {
                    return Err("Expected SVG text".into());
                };
                self.import_svg(text, name == "import_svg", None)
                    .unwrap_or_else(|error| json!({"ok":false,"error":error}))
            }
            "image_asset" => {
                let [Value::String(hash), Value::String(png)] = args else {
                    return Err("Expected hash and PNG".into());
                };
                let size = photos::supply(&mut self.photos, hash, png)?;
                self.changed |= self.gpu.as_mut().is_some_and(|g| g.arrived(hash));
                json!({"ok":true,"hash":hash,"width":size.x,"height":size.y})
            }
            "import_image_plane" => {
                let [Value::String(page), Value::String(name), Value::String(hash)] = args else {
                    return Err("Expected a composition, name and hash".into());
                };
                let size = self.photos.get(hash).ok_or("Image asset is not loaded")?.size;
                photos::stand(&mut self.doc, page, hash, name, size)
                    .unwrap_or_else(|error| json!({"ok":false,"error":error}))
            }
            "picture" => {
                let (source, region, density, panel): (String, _, _, _) =
                    serde_json::from_value(json!(args)).map_err(|e| e.to_string())?;
                match self.picture(&source, region, density, panel) {
                    Ok(ticket) => json!({"ok":true,"ticket":ticket}),
                    Err(error) => json!({"ok":false,"error":error}),
                }
            }
            "latency" => self.latency(args)?,
            "picture_poll" => {
                let (ticket, cancel) =
                    serde_json::from_value(json!(args)).map_err(|e| e.to_string())?;
                self.picture_poll(ticket, cancel)
            }
            "narrative_go" => {
                use iron_document::reading::How;
                let (source, step, how): (String, String, String) =
                    serde_json::from_value(json!(args)).map_err(|e| e.to_string())?;
                match how.as_str() {
                    "play" => self.narrative_go(&source, &step, How::Play),
                    "on" => self.narrative_go(&source, &step, How::On),
                    _ => Err(format!("a step is come to by play or on, not {how:?}")),
                }
                .unwrap_or_else(|error| json!({"ok":false,"error":error}))
            }
            "narrative_at" => {
                let (source, step, far): (String, String, f64) =
                    serde_json::from_value(json!(args)).map_err(|e| e.to_string())?;
                self.narrative_go(&source, &step, iron_document::reading::How::At(far))
                    .unwrap_or_else(|error| json!({"ok":false,"error":error}))
            }
            "narrative_stop" => {
                let [Value::String(source)] = args else {
                    return Err("expected one string".into());
                };
                // Another panel may be reading by now.
                if source.is_empty() || iron_document::narrative::find(self.doc.tree(), source) == self.doc.read_now() {
                    self.changed = true;
                    self.doc.stop_reading();
                }
                json!({"ok":true})
            }
            "narrative_probe" => {
                let (node, action): (String, String) =
                    serde_json::from_value(json!(args)).map_err(|e| e.to_string())?;
                self.narrative_probe(&node, &action)
            }
            "focus" | "view_context" => {
                let [Value::String(arg)] = args else {
                    return Err("expected one string".into());
                };
                match if name == "focus" {
                    self.focus(arg).map(|()| json!({"ok":true}))
                } else {
                    self.view_context(arg)
                } {
                    Ok(v) => v,
                    Err(error) => json!({"ok":false,"error":error}),
                }
            }
            "frame_trace" => return self.trace_command(args),
            "clock_read" if args.is_empty() => clock::clock_read(&mut self.doc)?,
            "machine_view" | "clock_set" | "timeline_axis" => {
                let [Value::String(arg)] = args else {
                    return Err("expected one string".into());
                };
                match name {
                    "machine_view" => clock::machine_view(&self.doc, arg)?,
                    "clock_set" => clock::clock_set(&mut self.doc, arg)?,
                    _ => clock::timeline_axis(&mut self.doc, arg)?,
                }
            }
            "state_key" => {
                let [Value::String(key)] = args else {
                    return Err("expected key id".into());
                };
                timeline::state_key(&self.doc, key)
                    .unwrap_or_else(|error| json!({"ok":false,"error":error}))
            }
            "timeline_rows" => {
                let Some((comp, plan)) = self.timeline.as_ref().filter(|(_, p)| !p.is_stale())
                else {
                    return Ok(json!({"ok":false}).to_string());
                };
                let zoom = self
                    .views
                    .iter()
                    .find(|v| Some(v.id.as_str()) == args.first().and_then(Value::as_str))
                    .map_or(1., |v| v.transform.as_coeffs()[0] / self.dpr);
                timeline::rows(&self.doc, *comp, plan, zoom)
            }
            "timeline_key" | "inspect_animate" => {
                let result = match (name, args) {
                    ("timeline_key", [Value::String(action), Value::String(clip)]) => {
                        timeline::key(&mut self.doc, action, clip)
                    }
                    (
                        "inspect_animate",
                        [
                            Value::String(node),
                            Value::String(leaf),
                            Value::String(action),
                        ],
                    ) => timeline::animate(&mut self.doc, node, leaf, action),
                    _ => Err(format!("invalid arguments to {name}")),
                }?;
                self.changed = true;
                result
            }
            "query_result" => {
                let (node, seq, ok, payload) =
                    serde_json::from_value::<(NodeId, u64, bool, Value)>(json!(args))
                        .map_err(|e| e.to_string())?;
                let answer = if ok { Ok(query::from_plain(&payload)) } else { Err(payload.as_str().map_or_else(|| payload.to_string(), str::to_owned)) };
                let taken = self.doc.resolve_query(node, seq, answer);
                self.work.note(|| {
                    format!("Async reply {node} / {seq} · accepted {taken} · success {ok}")
                });
                self.changed |= taken;
                json!({"taken":taken})
            }
            "view_camera" => {
                let Some(v) = self
                    .views
                    .iter()
                    .find(|v| args.first().and_then(Value::as_str) == Some(&v.id))
                else {
                    return Ok(json!({"ok":false}).to_string());
                };
                let p = v.transform.inverse()
                    * Point::new(v.rect[2] as f64 / 2., v.rect[3] as f64 / 2.);
                json!({"ok":true,"composition":v.page,"orbit":v.orbit[0],"pitch":v.orbit[1],"x":p.x,"y":p.y,"zoom":v.transform.as_coeffs()[0]/self.dpr,
            "dims":if composition::dims(self.doc.tree(),v.page)==Some(Dims::Three){"3d"}else{"2d"}})
            }
            "build_info" | "frame_stats" => {
                let t = (now_ms() - self.start) / 1000.;
                let build = json!({"profile":"retained","opt":env!("IRON_OPT_LEVEL"),"simd":cfg!(target_feature="simd128"),"fast":env!("IRON_OPT_LEVEL")=="3","gfx":host::GRAPHICS});
                if name == "build_info" {
                    build
                } else {
                    // Nothing more will be drawn unless something changes.
                    let settled = !self.restless();
                    json!({"t":t,"settled":settled,"work":self.work,"ticks":self.ticks,"views":self.counts,"canvas":self.size,"build":build,"tick_fps":self.ticks as f64/t.max(0.001)})
                }
            }
            "snapping" => {
                self.snapping = args
                    .first()
                    .and_then(Value::as_bool)
                    .ok_or("expected enabled")?;
                json!({"enabled":self.snapping,"lined_up":self.snap.as_ref().is_some_and(|s| !s.guides().is_empty())})
            }
            // Characters selected in the text edit take a style before the node.
            "text_style" if self.text.is_some() && self.style_range(args) => {
                json!({"ok":true,"range":true})
            }
            _ => {
                if matches!(name, "undo" | "redo") {
                    self.finish_text(false);
                }
                let version = self.doc.authored().version();
                if let Some(reply) = ops::call(&mut self.doc, name, args) {
                    if self.doc.authored().version() != version {
                        self.changed = true;
                        self.selection.retain(|&id| self.doc.tree().is_live(id));
                        if name == "text_style"
                            && let Some((id, patch)) = text_patch(args)
                            && let Some(edit) = self.text.as_mut().filter(|e| e.id == id)
                        {
                            edit.restyled(&mut self.doc, &patch);
                        }
                    }
                    return reply;
                }
                let (before, scope) = (self.instance.clone(), self.doc.scope());
                let reply = self.call(name, args)?;
                if self.instance != before {
                    self.reset = true;
                    if matches!(name, "load" | "scope_open" | "room_open") {
                        self.timeline = None;
                        self.observed.clear();
                        // A reconnect brings the same document, seen from where it was.
                        if name != "room_open" || self.doc.scope() != scope {
                            self.views.clear();
                        }
                        self.gesture = None;
                        self.host.emit(json!({"ty":"queries","requests":[],"reset":true}));
                    }
                }
                return Ok(reply);
            }
        };
        Ok(text.to_string())
    }
    fn style_range(&mut self, args: &[Value]) -> bool {
        let Some((id, patch)) = text_patch(args) else {
            return false;
        };
        let edit = self.text.as_mut().filter(|e| e.id == id);
        let styled = edit.is_some_and(|e| e.style(&mut self.doc, &patch));
        self.changed |= styled;
        styled
    }
    /// A feed's next frame (`Store::take_frame`). False: keep it.
    pub fn take_frame(&mut self, node: &str, seq: u64, bytes: &[u8]) -> bool {
        // One the host has not heard is gone has nobody to give it to.
        node.parse().map_or(true, |node| self.doc.take_frame(node, seq, bytes))
    }
    /// Whether the next frame may differ from this one.
    pub fn restless(&self) -> bool {
        self.reset
            || self.changed
            || self.hover_dirty && self.gesture.is_none()
            || self.continuous
            || matches!(self.gesture, Some((_, Gesture::Wheel(..))))
            || self.captures.waiting()
            || self.report_due()
            || self.gpu.as_ref().is_some_and(panels::Panels::unfinished)
            || self.doc.changes_pending()
            || self.doc.query_tick_due()
            || self.doc.authored().version().0 != self.version
            || self.doc.session_version() != self.session
    }
    fn select_one(&mut self, id: Option<NodeId>) {
        self.select(id.into_iter().collect());
    }
    fn begin_crop(&mut self, id: NodeId) -> bool {
        if self.doc.writes_frozen() || id.is_expanded() || !self.selection.contains(&id) {
            return false;
        }
        let chain = contexts::chain_of(self.doc.tree(), id);
        if chain.is_empty()
            || !self
                .doc
                .resolver()
                .values(&chain, chain.len() - 1)
                .is(Field::EDIT, "crop")
        {
            return false;
        }
        let Some(view) = self
            .views
            .iter()
            .filter(|v| {
                !v.page.is_session()
                    && composition::composition_of(self.doc.tree(), id) == Some(v.page)
            })
            .max_by_key(|v| v.contains(self.pointer))
        else {
            return false;
        };
        let Some(c) = crop::Crop::begin(&mut self.doc, id) else {
            return false;
        };
        self.crop = Some((view.id.clone(), c));
        self.points = None;
        self.last_press = None;
        self.changed = true;
        true
    }
    fn finish_crop(&mut self, cancel: bool) {
        if let Some((_, c)) = self.crop.take() {
            c.finish(&mut self.doc, cancel, crate::host::timestamp());
            self.changed = true;
            self.hover_dirty = true;
            self.host.emit(json!({"ty":"scopeReady"}));
        }
    }
    /// Edit a text node's words in a panel, with the word at `at` (in the
    /// view's page) or everything selected.
    fn begin_text(
        &mut self,
        panel: String,
        id: NodeId,
        into_page: Affine,
        at: Option<Point>,
        created: Option<iron_document::Version>,
    ) -> bool {
        self.finish_text(false);
        let unkeyed = self
            .views
            .iter()
            .any(|v| v.id == panel && v.policy.is(Field::ANIMATE_KEYS, "off"));
        let Some(edit) = text::TextEdit::begin(&mut self.doc, panel, id, into_page, at, created)
        else {
            return false;
        };
        if unkeyed {
            self.doc.unkeyed_gesture();
        }
        self.select_one(Some(id));
        self.points = None;
        self.last_press = None;
        self.text = Some(edit);
        self.publish_focus();
        true
    }
    fn finish_text(&mut self, cancel: bool) {
        let Some(edit) = self.text.take() else {
            return;
        };
        if matches!(self.gesture, Some((_, Gesture::Text))) {
            self.gesture = None;
        }
        let id = edit.id;
        match edit.finish(&mut self.doc, cancel, crate::host::timestamp()) {
            text::End::Kept => {}
            text::End::Removed if self.selection.contains(&id) => self.select_one(None),
            text::End::Removed => {}
            text::End::Failed(reason) => {
                self.host.emit(json!({"ty":"commandFailed","id":"text","reason":reason}))
            }
        }
        self.changed = true;
        self.hover_dirty = true;
        self.publish_focus();
        self.host.emit(json!({"ty":"scopeReady"}));
    }
    /// Tell the page's textarea what the edit is now.
    fn publish_text(&mut self) {
        let now = self.text.as_ref().and_then(|e| {
            let view = self.views.iter().find(|v| v.id == e.panel)?;
            Some(e.event(&self.doc, view))
        });
        if now != self.text_sent {
            self.host.emit(now.clone().unwrap_or_else(|| {
                json!({"ty":"textEdit","active":false,"node":"","text":"","anchor":0,"focus":0,"caret":[0,0,0],"seq":0})
            }));
            self.text_sent = now;
        }
    }
    fn switch_tool(&mut self, tool: Tool) {
        self.finish_text(false);
        self.finish_crop(false);
        self.last_press = None;
        let editing = self.points.take().or(self.drawing.resume.take());
        self.drawing = Drawing {
            tool,
            ..Default::default()
        };
        let editing = editing.filter(|p| self.selection == [p.path] && interaction::point_editable(&self.doc, p.path));
        match tool {
            Tool::Pen => self.drawing.resume = editing,
            Tool::Select => self.points = editing,
            _ => {}
        }
        if tool == Tool::Pen
            && let Some(&id) = self.selection.first()
            && interaction::point_editable(&self.doc, id)
        {
            self.drawing.pen.edit(&self.doc, id);
        }
        self.changed = true;
        self.host.emit(json!({"ty":"tool","tool":tool.name()}));
    }
    pub(super) fn reset_input(&mut self) {
        self.crop = None;
        self.text = None;
        self.photos.clear();
        self.space.entered = None;
        self.gesture = None;
        self.last_press = None;
        self.switch_tool(Tool::Select);
    }
    fn tool_key(&mut self, key: &str) {
        let Some(view) = self
            .views
            .iter()
            .find(|v| v.contains(self.pointer))
            .or_else(|| self.views.first())
        else {
            return;
        };
        let values = &view.policy;
        let tool = key.strip_prefix("tool:").or_else(|| {
            contexts::keymap(values.get(Field::KEYS))
                .into_iter()
                .find_map(|(k, t)| (k == key).then_some(t))
        });
        let Some(tool) = tool.and_then(Tool::named) else {
            return;
        };
        self.finish(true);
        self.switch_tool(tool);
    }
    // Switch the gesture target only at an Alt transition. Rebase at the
    // original local grab point so the cursor stays attached to the shape.
    fn retarget_drag(&mut self) -> Result<(), String> {
        let Some((panel, Gesture::Drag(drag))) = &mut self.gesture else {
            return Ok(());
        };
        let alt = self.modifiers & 4 != 0;
        if alt == drag.duplicate.is_some() {
            return Ok(());
        }
        let Some(view) = self.views.iter().find(|v| v.id == *panel) else {
            return Ok(());
        };
        let ids: Vec<_> = drag.handles.iter().map(|h| h.node).collect();
        if view.page.is_session()
            || ids.iter().any(|id| id.is_session() || id.is_expanded())
            || (alt && self.press_origin.distance(self.pointer) <= view.slop())
        {
            return Ok(());
        }
        for h in &drag.handles {
            self.doc.end_drag(h);
        }
        self.doc.cancel_gesture();
        let targets = if let Some((version, original)) = drag.duplicate.take() {
            if !self.doc.retract(version, crate::host::timestamp()) {
                return Err("Another edit followed the duplicate".into());
            }
            original
        } else {
            let copy = iron_document::copy::duplicate(&self.doc, &ids)?;
            if copy.roots.is_empty() {
                return Err("No editable shape to duplicate".into());
            }
            let version =
                crate::document::commit_human(&mut self.doc, "Duplicate".into(), copy.ops)?;
            drag.duplicate = Some((iron_document::Version(version), ids));
            copy.roots
        };
        drag.click = Click::Keep;
        let (space, from) = (drag.into_page.inverse(), view.world(self.press_origin));
        self.snap = snap::Snap::begin(&self.doc, &self.boxes, view, space, &targets, from, self.snapping);
        self.doc.begin_gesture(&targets);
        if view.policy.is(Field::ANIMATE_KEYS, "off") {
            self.doc.unkeyed_gesture()
        }
        let grab = drag.into_page * view.world(self.press_origin);
        drag.handles = grabs(&mut self.doc, &targets, grab);
        self.select(targets);
        Ok(())
    }
    pub fn motion(&mut self, x: f32, y: f32) {
        let at = Point::new(x as f64 * self.dpr, y as f64 * self.dpr);
        let delta = at - self.pointer;
        self.pointer = at;
        self.hover_dirty |= delta != kurbo::Vec2::ZERO;
        if delta != Vec2::ZERO && self.views.iter().any(|v| v.page.is_session()
            && self.specs.get(&v.id).is_some_and(|(s, _)| s == iron_document::standard::LATENCY))
        {
            self.changed = true;
        }
        if self
            .last_press
            .is_some_and(|(p, _)| p.distance(at) > 4. * self.dpr)
        {
            self.last_press = None;
        }
        if self.drawing.tool == Tool::Pen && self.drawing.destination.is_some()
            || matches!(self.drawing.tool, Tool::Wire | Tool::Place(_))
        {
            self.changed = true;
        }
        if let Err(reason) = self.retarget_drag() {
            self.gesture = None;
            self.changed = true;
            self.host.emit(json!({"ty":"commandFailed","id":"duplicate","reason":reason}));
            return;
        }
        if matches!(self.gesture, Some((_, Gesture::Reach(_)))) && self.press_origin.distance(at) > 3. * self.dpr {
            self.pointer = self.press_origin;
            self.pull();
            self.pointer = at;
        }
        if matches!(self.gesture, Some((_, Gesture::Link(_)))) {
            self.draw_link();
        }
        if matches!(self.gesture, Some((_, Gesture::Orbit(..) | Gesture::Space(..) | Gesture::Slide(_)))) {
            self.drag_space(delta);
            return;
        }
        let Some((panel, g)) = &mut self.gesture else {
            return;
        };
        let Some(v) = self.views.iter_mut().find(|v| v.id == *panel) else {
            return;
        };
        // Past the horizon of a plane there is nowhere on it to be.
        if v.plane.is_some() && !v.local(at).is_finite() {
            return;
        }
        match g {
            Gesture::Crop => {
                if let Some((_, c)) = &mut self.crop {
                    c.motion(&mut self.doc, v.world(at));
                }
            }
            Gesture::Text => {
                if let Some(edit) = &mut self.text {
                    edit.press(&self.doc, v.world(at), false, true);
                }
            }
            Gesture::Grip(g) => {
                let to = v.world(at);
                let to = self.snap.as_mut().map_or(to, |s| s.update(v, to, self.modifiers));
                g.update(&mut self.doc, to, self.modifiers)
            }
            Gesture::Draw(_)
            | Gesture::Wheel(..)
            | Gesture::Reach(_)
            | Gesture::Link(_)
            | Gesture::Library(_)
            | Gesture::Orbit(..)
            | Gesture::Slide(_)
            | Gesture::Space(..) => {}
            Gesture::Plug(p) => p.drag(&mut self.doc, v, v.world(at)),
            Gesture::Control(drive, into_page, start) => drive.update(
                &mut self.doc,
                *into_page * v.world(at),
                at.distance(*start) > v.slop(),
            ),
            Gesture::Pan
                if self
                    .timeline
                    .as_ref()
                    .is_some_and(|(page, _)| *page == v.page) =>
            {
                timeline::navigate(
                    &mut self.doc,
                    -delta.x / self.dpr,
                    -delta.y / self.dpr,
                    0.,
                    0.,
                );
            }
            Gesture::Pan => v.pan(delta),
            Gesture::Transform(g, ..) => {
                let mut to = v.world(at);
                if let Some((s, (frame, grip, stays))) = self.snap.as_mut().zip(g.edges(self.modifiers)) {
                    to = s.resize(v, frame, grip, stays, to, self.modifiers);
                }
                g.update(&mut self.doc, to, self.modifiers)
            }
            Gesture::PointMarquee(from, base) => {
                if let Some(edit) = &mut self.points {
                    let r = Rect::from_points(*from, v.world(at));
                    let mut picked = base.clone();
                    picked.extend(edit.within(&self.doc, r).into_iter().filter(|p| !base.contains(p)));
                    edit.selected = picked;
                }
            }
            Gesture::Ends(e) => e.update(&mut self.doc, v.world(at)),
            Gesture::Sequence(s, _) => {
                if self.press_origin.distance(at) > v.slop() {
                    s.update(&mut self.doc, v.world(at));
                }
            }
            Gesture::Stroke(s) => s.update(&mut self.doc, v.world(at), self.modifiers),
            Gesture::Marquee(m) => {
                let ids = m.drag(v.world(at));
                if ids != self.selection {
                    self.select(ids);
                }
            }
            Gesture::Drag(MoveDrag {
                handles,
                into_page,
                ..
            }) => {
                let point = v.world(at);
                let p = *into_page
                    * self
                        .snap
                        .as_mut()
                        .map_or(point, |s| s.update(v, point, self.modifiers));
                for h in handles {
                    self.doc.drag_to(h, [p.x, p.y]);
                }
            }
        }
        self.changed = true;
    }
    fn press_text(&mut self) -> bool {
        let (Some(edit), Some(v)) = (
            &mut self.text,
            self.views.iter().find(|v| v.contains(self.pointer)),
        ) else {
            return false;
        };
        let at = v.world(self.pointer);
        if v.id != edit.panel || !edit.contains(&self.doc, at) {
            return false;
        }
        let word = double_press(self.last_press, self.pointer, v);
        edit.press(&self.doc, at, word, self.modifiers & 1 != 0);
        self.press_origin = self.pointer;
        self.last_press = Some((self.pointer, now_ms()));
        if !word {
            self.gesture = Some((v.id.clone(), Gesture::Text));
        }
        self.changed = true;
        true
    }
    /// Give a turn of the wheel to what is under the pointer, if it listens.
    /// With Ctrl or Command it is the view's.
    fn turn(&mut self, delta: f64) -> bool {
        let idle = matches!(self.gesture, None | Some((_, Gesture::Wheel(..))));
        if !idle || self.modifiers & 10 != 0 || self.doc.writes_frozen() {
            return false;
        }
        if self.zoom_space(delta) {
            return true;
        }
        let Some(v) = self.views.iter().find(|v| v.contains(self.pointer)) else {
            return false;
        };
        let world = v.world(self.pointer);
        let hit = self.gpu.as_ref().and_then(|gpu| gpu.hit(&self.doc, v, world));
        let Some((hit, node)) = hit.and_then(|h| Some((h, self.doc.listens_for(h.id, "wheel")?))) else {
            return false;
        };
        let into_page = Affine::new(self.doc.world_affine(hit.id).0) * hit.world.inverse();
        let local = Affine::new(self.doc.world_affine(node).0).inverse() * into_page * world;
        if !local.is_finite() {
            return false;
        }
        let panel = v.id.clone();
        if self.gesture.is_none() {
            self.doc.begin_gesture(&[node]);
        }
        match self.doc.pointer_action(node, "wheel", [0., 0., local.x, local.y, delta]) {
            Ok(Some(label)) => {
                self.gesture = Some((panel, Gesture::Wheel(now_ms(), label)));
                self.changed = true;
                true
            }
            other => {
                if let Err(why) = other {
                    log::warn!("wheel on {node}: {why}");
                }
                if self.gesture.is_none() {
                    self.doc.cancel_gesture();
                }
                false
            }
        }
    }
    fn down(&mut self, pan: bool) {
        if matches!(self.gesture, Some((_, Gesture::Wheel(..)))) {
            self.finish(false);
        }
        if self.gesture.is_some() {
            return;
        }
        self.aim();
        self.unfit();
        // A press in the edited text moves its caret. Any other ends the edit
        // and then means what it would have.
        if !pan && self.text.is_some() {
            if self.press_text() {
                return;
            }
            self.finish_text(false);
        }
        let Some(v) = self.views.iter().find(|v| v.contains(self.pointer)) else {
            return;
        };
        let panel = v.id.clone();
        self.press_origin = self.pointer;
        self.snap = None;
        if pan || self.panning {
            self.gesture = self.panel_at().map(|i| (self.views[i].id.clone(), Gesture::Pan));
            return;
        }
        self.settle();
        let Some(v) = self.views.iter().find(|v| v.id == panel) else {
            return;
        };
        if let Some((owner, c)) = &mut self.crop {
            if *owner == panel && c.press(&self.doc, v.world(self.pointer), v) {
                self.gesture = Some((panel, Gesture::Crop));
            } else {
                self.finish_crop(false);
            }
            return;
        }
        if self.space.stage.is_some() {
            self.press_space();
            return;
        }
        if composition::dims(self.doc.tree(), v.page) == Some(Dims::Three) {
            return;
        }
        if self.placing.as_ref().is_some_and(|p| p.panel == panel) {
            self.put_pivot(false);
            return;
        }
        if let Some(entry) = self.entry(v) {
            self.gesture = entry.map(|key| (panel, Gesture::Library(key)));
            return;
        }
        if let Some(hot) = self.hot_at(v).filter(wiring::Hot::covers) {
            self.last_press = None;
            self.hold(panel, hot);
            return;
        }
        let world = v.world(self.pointer);
        if self.drawing.tool != Tool::Select && !v.page.is_session() {
            let values = &v.policy;
            if !contexts::palette(values.get(Field::PALETTE))
                .into_iter()
                .flatten()
                .any(|t| t == self.drawing.tool.name())
            {
                return;
            }
            if self.doc.writes_frozen() {
                return;
            }
            let made = match self.drawing.tool {
                Tool::Place(_) | Tool::Wire if !schematic::sheet(&self.doc, v.page) => return,
                Tool::Place(key) => self.drawing.schematic.place(&mut self.doc, v, key, world),
                Tool::Wire => match self.drawing.schematic.wire(&self.doc, v, world) {
                    Ok(Some(ops)) => crate::document::commit_human(&mut self.doc, "wire".into(), ops).map(|_| ()),
                    Ok(None) => Ok(()),
                    Err(e) => Err(e),
                },
                _ => Err(String::new()),
            };
            if matches!(self.drawing.tool, Tool::Place(_) | Tool::Wire) {
                if let Err(reason) = made {
                    self.host.emit(json!({"ty":"commandFailed","id":self.drawing.tool.name(),"reason":reason}));
                }
                self.changed = true;
                return;
            }
            let world = match self.drawing.align(&self.doc, v, world, self.modifiers) {
                Some((to, _)) if self.snapping => to,
                _ => world,
            };
            if let Some(press) = self.drawing.press(&self.doc, v, world, self.pointer)
            {
                self.gesture = Some((panel, Gesture::Draw(press)));
                self.changed = true;
            }
            return;
        }
        let hit = self
            .gpu
            .as_ref()
            .and_then(|gpu| gpu.hit(&self.doc, v, world));
        let was_editing = self.points.is_some();
        if let Some(mut edit) = self.points.take() {
            self.changed = true;
            let shift = self.modifiers & 1 != 0;
            if edit.panel == panel
                && !self.doc.writes_frozen()
                && let Some(mut grip) = edit.overlay(&self.doc, v, Some((world, self.modifiers))).1
            {
                // Shift adds a point, or a segment's ends, or takes them away. A
                // press on what is selected moves everything that is.
                let held = grip.points();
                let had = held.iter().all(|p| edit.selected.contains(p));
                if !held.is_empty() && had && shift {
                    edit.selected.retain(|p| !held.contains(p));
                } else if !had {
                    if !shift {
                        edit.selected.clear();
                    }
                    edit.selected.retain(|p| !held.contains(p));
                    edit.selected.extend(held);
                }
                self.snap = self.snapping.then(|| edit.snap(&self.doc, &grip, world)).flatten();
                grip.start(&mut self.doc, &edit.selected);
                self.points = Some(edit);
                self.gesture = Some((panel, Gesture::Grip(grip)));
                return;
            }
            // A click on the same stroke stays inside vector editing.
            let on_path = hit.is_some_and(|item| item.id == edit.path);
            if edit.panel == panel && (on_path || hit.is_none()) {
                // A drag from the path or beside it selects points.
                let base = if shift { std::mem::take(&mut edit.selected) } else { vec![] };
                edit.selected = base.clone();
                self.gesture = Some((panel, Gesture::PointMarquee(world, base)));
                self.points = Some(edit);
                self.leave_points = !on_path && !shift;
                return;
            }
        }
        if hit.is_some_and(|l| self.announce(l.id)) {
            return;
        }
        let Some(v) = self.views.iter().find(|v| v.id == panel) else {
            return;
        };
        let hit = self.gpu.as_ref().and_then(|gpu| gpu.hit(&self.doc, v, world));
        if self.modifiers == 0
            && let Some(l) = hit
        {
            let into_page = Affine::new(self.doc.world_affine(l.id).0) * l.world.inverse();
            if !self.doc.writes_frozen()
                && let Some(stroke) = drags::Stroke::begin(&mut self.doc, l.id, world, self.modifiers)
            {
                self.gesture = Some((panel, Gesture::Stroke(stroke)));
                self.changed = true;
                return;
            }
            // A one-line field is typed over: all its words are selected.
            if let Some(id) = text::entry(&self.doc, l.id) {
                self.begin_text(panel, id, into_page, None, None);
                return;
            }
            if let Some(drive) = interaction::Control::begin(&mut self.doc, l.id, into_page * world)
            {
                self.gesture = Some((panel, Gesture::Control(drive, into_page, self.pointer)));
                self.changed = true;
                return;
            }
        }
        let dbl = double_press(self.last_press, self.pointer, v);
        self.last_press = Some((self.pointer, now_ms()));
        let picked = hit.and_then(|l| {
            let part = interaction::cell(&self.doc, l.id, l.world.inverse() * world);
            let id = interaction::target(
                &self.doc,
                part,
                &self.selection,
                self.modifiers & 10 != 0,
                dbl,
            )?;
            let into_page = Affine::new(self.doc.world_affine(l.id).0) * l.world.inverse();
            Some((id, into_page, l.embed))
        });
        let session = v.page.is_session();
        if dbl
            && let Some((id, _, _)) = picked
            && self.selection.contains(&id)
        {
            let tree = self.doc.tree();
            let chain = iron_document::contexts::chain_of(tree, id);
            if !chain.is_empty()
                && self
                    .doc
                    .resolver()
                    .values(&chain, chain.len() - 1)
                    .is(iron_document::contexts::Field::ENTER, "open")
            {
                let name = tree
                    .get::<iron_document::facet::Name>(id)
                    .and_then(|n| n.text.constant())
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let subject = tree
                    .relations_from(id)
                    .find(|r| r.rel == iron_document::RelKind::Projects)
                    .map(|r| r.to.to_string());
                self.host.emit(json!({"ty":"open","panel":panel,"node":id,"name":name,"stands_for":subject}));
                return;
            }
        }
        if dbl
            && !session
            && let Some((id, _, _)) = picked
            && self.selection.contains(&id)
            && composition::composition_of(self.doc.tree(), id) == Some(v.page)
            && !id.is_expanded()
            && !self.doc.writes_frozen()
            && self
                .doc
                .tree()
                .ty_of(id)
                .is_some_and(|t| t.name() == "raster")
        {
            self.begin_crop(id);
            return;
        }
        if dbl
            && !session
            && let Some((id, into_page, _)) = picked
            && (self.selection.contains(&id) || text::enters(&self.doc, id))
            && text::editable(&self.doc, id)
        {
            self.begin_text(panel, id, into_page, Some(world), None);
            return;
        }
        if dbl
            && !session
            && let Some((id, into_page, _)) = picked
            && self.can_edit(id)
        {
            self.enter_points(panel, id, into_page);
            return;
        }
        if !was_editing
            && !self.doc.writes_frozen()
            && let Some(id) = commands::lone(&self.selection)
            && let Some(ends) = drags::Ends::hit(&self.doc, &self.boxes, v, id, world)
        {
            ends.begin(&mut self.doc);
            if session || v.policy.is(Field::ANIMATE_KEYS, "off") {
                self.doc.unkeyed_gesture();
            }
            self.gesture = Some((panel, Gesture::Ends(ends)));
            self.changed = true;
            return;
        }
        if !was_editing
            && !session
            && !self.doc.writes_frozen()
            && let ids = select::outermost(self.doc.tree(), &self.selection)
            && let Some(mut grip) =
                transform::overlay(&self.doc, &self.boxes, &ids, v, world, &mut tools::Overlay::default())
        {
            let home = composition::composition_of(self.doc.tree(), ids[0]);
            self.snap = home
                .filter(|_| grip.edges(0).is_some())
                .and_then(|c| select::space(&self.doc, c, v.page))
                .and_then(|space| snap::Snap::begin(&self.doc, &self.boxes, v, space, &ids, world, self.snapping));
            grip.start(&mut self.doc, &self.boxes);
            self.gesture = Some((panel, Gesture::Transform(grip, picked.map(|p| p.0))));
            self.changed = true;
            return;
        }
        let shift = self.modifiers & 1 != 0;
        let page = v.page;
        let within = !self.selection.is_empty() && !session && self.in_selection(v);
        let Some((id, into_page, embed)) = picked else {
            // Empty canvas. Inside the selection's box a drag moves it, else
            // one selects what it touches.
            if within {
                self.begin_move(panel, page, None, Affine::IDENTITY, Click::Clear);
                return;
            }
            let before = self.selection.clone();
            let base = if shift { before.clone() } else { vec![] };
            if !shift {
                self.select(vec![]);
            }
            if !session {
                let m = select::Marquee::begin(&self.doc, &self.boxes, page, world, before, base);
                self.gesture = Some((panel, Gesture::Marquee(m)));
            }
            return;
        };
        if dbl && embed && self.selection.contains(&id) && hit.is_some_and(|l| l.id == id) {
            self.go_into(id);
            return;
        }
        let click = self.pick(id);
        self.begin_move(panel, page, Some(id), into_page, click);
    }
    /// Tell a node that listens for presses of one, and whether that is all the
    /// press does.
    fn announce(&mut self, id: NodeId) -> bool {
        let listens = |e: &&str| self.doc.listens_for(id, e).is_some();
        if self.modifiers & 10 != 0 || !["click", "press", "release"].iter().any(listens) {
            return false;
        }
        let drags = self.doc.listens_for(id, "drag").is_some();
        self.pressed = Some(id);
        self.fire(id, "press", false);
        !drags
    }
    /// Select what was pressed, and say what its release does.
    fn pick(&mut self, id: NodeId) -> Click {
        let shift = self.modifiers & 1 != 0;
        if !self.selection.contains(&id) {
            let mut ids = if shift { self.selection.clone() } else { vec![] };
            ids.push(id);
            self.select(ids);
            Click::Keep
        } else if shift {
            Click::Remove(id)
        } else if self.selection.len() > 1 {
            Click::Only(id)
        } else {
            Click::Keep
        }
    }
    /// Start moving the selection, `lead` (the pressed node) first.
    fn begin_move(&mut self, panel: String, page: NodeId, lead: Option<NodeId>, into_page: Affine, click: Click) {
        let ids = if self.doc.writes_frozen() { vec![] } else { self.movers(lead) };
        let view = self.views.iter().find(|v| v.id == panel);
        let (Some(&first), Some(v)) = (ids.first(), view) else {
            // Nothing here moves, so the press is only its click.
            self.click(click);
            return;
        };
        let world = v.world(self.pointer);
        if let &[id] = &ids[..]
            && let Some(s) = drags::Sequence::begin(&self.doc, &self.boxes, page, id, world)
        {
            self.gesture = Some((panel, Gesture::Sequence(s, click)));
            return;
        }
        // A drag from beside the shapes has no hit to say how the page shows them.
        let into_page = match lead {
            Some(_) => into_page,
            None => composition::composition_of(self.doc.tree(), first)
                .and_then(|c| select::space(&self.doc, c, page))
                .map_or(into_page, |m| m.inverse()),
        };
        self.snap = (!page.is_session())
            .then(|| snap::Snap::begin(&self.doc, &self.boxes, v, into_page.inverse(), &ids, world, self.snapping))
            .flatten();
        let unkeyed = page.is_session() || v.policy.is(Field::ANIMATE_KEYS, "off");
        self.doc.begin_gesture(&ids);
        if unkeyed {
            self.doc.unkeyed_gesture();
        }
        let handles = grabs(&mut self.doc, &ids, into_page * world);
        if handles.is_empty() {
            self.doc.cancel_gesture();
            return;
        }
        self.gesture = Some((
            panel,
            Gesture::Drag(MoveDrag {
                handles,
                into_page,
                duplicate: None,
                click,
            }),
        ));
    }
    fn click(&mut self, click: Click) {
        match click {
            Click::Keep => {}
            Click::Only(id) => self.select_one(Some(id)),
            Click::Remove(id) => {
                let rest = self.selection.iter().copied().filter(|&n| n != id).collect();
                self.select(rest);
            }
            Click::Clear => self.select(vec![]),
        }
    }
    fn can_edit(&self, id: NodeId) -> bool {
        !self.doc.writes_frozen()
            && !id.is_expanded()
            && self.selection.contains(&id)
            && interaction::point_editable(&self.doc, id)
            && self
                .doc
                .tree()
                .ty_of(id)
                .is_some_and(|t| matches!(t.name(), "rect" | "ellipse" | "path"))
    }
    /// A view of a node, the one under the pointer first, and what takes that
    /// view's page to the node's.
    fn shows(&self, id: NodeId) -> Option<(String, Affine)> {
        let home = composition::composition_of(self.doc.tree(), id)?;
        let at = |v: &View| {
            let space = select::space(&self.doc, home, v.page).filter(|_| !v.page.is_session())?;
            Some((v.id.clone(), space.inverse()))
        };
        let under = self.views.iter().filter(|v| v.contains(self.pointer)).find_map(at);
        under.or_else(|| self.views.iter().find_map(at))
    }
    fn enter_points(&mut self, panel: String, id: NodeId, into_page: Affine) {
        let ty = self.doc.tree().ty_of(id).unwrap().name();
        let ops = match ty {
            "path" if !iron_document::contour::bound(self.doc.tree(), id) => {
                Some(iron_document::contour::expand_points(&self.doc, id))
            }
            "rect" | "ellipse" => {
                let result = document::convert_path(&mut self.doc, id, false);
                if result["ok"] != true {
                    if let Some(cuts) = result.get("cuts") {
                        self.host.emit(
                            json!({"ty":"convertQuestion","question":{"node":id,"type":ty,"cuts":cuts}}),
                        );
                    } else {
                        self.host.emit(json!({"ty":"commandFailed","id":"to_path","reason":result["error"]}));
                    }
                    return;
                }
                Some(vec![])
            }
            _ => None,
        };
        if let Some(ops) = ops {
            if !ops.is_empty()
                && self
                    .doc
                    .apply(iron_document::TransactionInput {
                        label: "edit as path".into(),
                        actor: iron_document::Actor::Human,
                        ts: crate::host::timestamp(),
                        idempotency_key: None,
                        ops,
                        exact: false,
                    })
                    .is_err()
            {
                return;
            }
            self.points = Some(tools::Points {
                panel,
                path: id,
                into_page,
                selected: vec![],
            });
            self.changed = true;
            self.last_press = None;
            return;
        }
    }
    fn gesture_label(&self) -> Option<String> {
        let (panel, gesture) = self.gesture.as_ref()?;
        let (kind, id, path) = match gesture {
            Gesture::Crop => ("crop", self.selection.first().copied(), None),
            Gesture::Text => ("select text", self.selection.first().copied(), None),
            Gesture::Grip(_) => ("edit point", self.selection.first().copied(), None),
            Gesture::Draw(_) => ("draw", None, None),
            Gesture::PointMarquee(..) => ("select points", None, None),
            Gesture::Ends(_) => ("trim", self.selection.first().copied(), None),
            Gesture::Sequence(..) => ("reorder", self.selection.first().copied(), None),
            Gesture::Stroke(_) => ("stroke", None, None),
            Gesture::Wheel(_, label) => (label.as_str(), None, None),
            Gesture::Reach(_) => ("hold", None, None),
            Gesture::Link(_) => ("link", None, None),
            Gesture::Plug(_) => ("plug", None, None),
            Gesture::Library(_) => ("place", None, None),
            Gesture::Pan => ("pan", None, None),
            Gesture::Orbit(..) => ("orbit", None, None),
            Gesture::Slide(_) => ("drag", None, None),
            Gesture::Space(d, _) => (d.part.map_or("move", |p| p.verb()), d.ids().first().copied(), None),
            Gesture::Transform(..) => ("transform", self.selection.first().copied(), None),
            Gesture::Marquee(_) => ("marquee", None, None),
            Gesture::Drag(..) => ("drag", self.selection.first().copied(), None),
            Gesture::Control(
                interaction::Control::Action {
                    listener, label, ..
                },
                ..,
            ) => (label.as_str(), Some(*listener), None),
            Gesture::Control(c, ..) => {
                let (kind, leaf) = c.trace_target();
                (kind, leaf.map(|l| l.node), leaf.map(|l| l.path))
            }
        };
        let mut label = format!("{panel} · {kind}");
        if let Some(id) = id {
            let name = self
                .doc
                .tree()
                .get::<iron_document::facet::Name>(id)
                .and_then(|n| n.text.constant())
                .and_then(|v| v.as_str())
                .unwrap_or("");
            label.push_str(&format!(
                " · {id} {}",
                name.chars().take(48).collect::<String>()
            ));
            if let Some(path) = path {
                label.push_str(&format!(" · {path}"));
            }
        }
        Some(label)
    }
    fn finish(&mut self, cancel: bool) {
        if self.trace.is_some()
            && let Some(label) = self.gesture_label()
        {
            self.trace.as_mut().unwrap().released = Some(format!(
                "{label} · {}",
                if cancel { "cancel" } else { "release" }
            ));
        }
        let near = |v: &View| self.press_origin.distance(self.pointer) <= v.slop();
        let still = self.views.iter().find(|v| v.contains(self.pointer)).is_some_and(near);
        if let Some(node) = self.pressed.take() {
            self.fire(node, "release", false);
            if !cancel && still {
                self.fire(node, "click", false);
            }
        }
        let Some((panel, gesture)) = self.gesture.take() else {
            return;
        };
        let ts = crate::host::timestamp();
        match gesture {
            Gesture::PointMarquee(..) => {
                if !cancel && still && std::mem::take(&mut self.leave_points) {
                    self.points = None;
                    self.select(vec![]);
                }
                self.changed = true;
                return;
            }
            Gesture::Reach(hot) => {
                let body = match &hot {
                    wiring::Hot::Port(p) => Some(p),
                    wiring::Hot::Joint(j) => j.pulls(),
                    _ => None,
                };
                if let Some(p) = body.filter(|_| !cancel) {
                    self.select_one(Some(p.port.body));
                }
            }
            Gesture::Link(link) if !cancel => self.finish_link(link),
            Gesture::Library(key) if !cancel => self.drop_entry(&key),
            Gesture::Link(_) | Gesture::Library(_) => {}
            Gesture::Plug(p) => {
                if let Err(reason) = p.finish(&mut self.doc, cancel) {
                    self.host.emit(json!({"ty":"commandFailed","id":"connect","reason":reason}));
                }
            }
            Gesture::Wheel(_, label) => {
                if cancel {
                    self.doc.cancel_gesture();
                } else if let Some(Err(e)) = self.doc.commit_gesture(label, iron_document::Actor::Human, ts) {
                    log::warn!("Cannot commit wheel: {e:?}");
                }
            }
            Gesture::Ends(e) => {
                let label = e.label(&self.doc);
                if cancel || still {
                    self.doc.cancel_gesture();
                } else if let Some(Err(e)) = self.doc.commit_gesture(label, iron_document::Actor::Human, ts) {
                    self.host.emit(json!({"ty":"commandFailed","id":"trim","reason":format!("{e:?}")}));
                }
            }
            Gesture::Sequence(s, click) => {
                match s.finish(&mut self.doc, cancel) {
                    Some(step) => {
                        self.commit("reorder", step);
                    }
                    None if !cancel && still => self.click(click),
                    None => {}
                }
                self.changed = true;
                self.hover_dirty = true;
                return;
            }
            Gesture::Stroke(s) => {
                s.finish(&mut self.doc, cancel, self.modifiers);
                self.changed = true;
                return;
            }
            Gesture::Marquee(m) => {
                if cancel {
                    self.select(m.before);
                }
                self.changed = true;
                self.hover_dirty = true;
                return;
            }
            Gesture::Crop => {
                if cancel {
                    self.finish_crop(true)
                } else if let Some((_, c)) = &mut self.crop {
                    c.release()
                }
                self.changed = true;
                return;
            }
            Gesture::Text => {
                self.changed = true;
                return;
            }
            Gesture::Grip(g) => g.finish(&mut self.doc, cancel, still, crate::host::timestamp()),
            Gesture::Draw(press) => {
                if !cancel && let Some(v) = self.views.iter().find(|v| v.id == panel) {
                    let clicked = press.screen.distance(self.pointer) <= v.slop();
                    let (parent, local) = (press.dest.parent, press.dest.local);
                    match self.drawing.release(
                        &mut self.doc,
                        press,
                        v.world(self.pointer),
                        self.modifiers,
                        clicked,
                        crate::host::timestamp(),
                    ) {
                        Ok(id) if self.drawing.tool == Tool::Text => {
                            let version = self.doc.authored().version();
                            let into_page = Affine::new(self.doc.world_affine(parent).0) * local;
                            self.switch_tool(Tool::Select);
                            self.begin_text(panel, id, into_page, None, Some(version));
                            return;
                        }
                        Ok(id) => self.select_one(Some(id)),
                        Err(e) => self.host.emit(
                            json!({"ty":"commandFailed","id":self.drawing.tool.name(),"reason":e}),
                        ),
                    }
                }
                if self.drawing.pen.path.is_none() {
                    self.drawing.destination = None;
                }
                if self.drawing.tool != Tool::Pen || cancel {
                    self.switch_tool(Tool::Select);
                }
            }
            Gesture::Control(drive, _, _) => {
                drive.finish(&mut self.doc, cancel, crate::host::timestamp())
            }
            Gesture::Slide(s) => self.finish_slide(s, cancel),
            Gesture::Space(drag, click) => self.finish_space(*drag, click, cancel),
            Gesture::Orbit(frame, moved) => self.finish_orbit(frame, moved, cancel),
            Gesture::Pan => {
                self.hover_dirty = true;
                self.changed = true;
                return;
            }
            Gesture::Transform(g, under) => {
                let click = self
                    .views
                    .iter()
                    .find(|v| v.id == panel)
                    .is_some_and(|v| self.press_origin.distance(self.pointer) <= v.slop());
                g.finish(&mut self.doc, cancel || click, crate::host::timestamp());
                if !cancel && click && under.is_some() {
                    self.select_one(under);
                }
            }
            Gesture::Drag(drag) if !cancel && still && !matches!(drag.click, Click::Keep) => {
                for h in &drag.handles {
                    self.doc.end_drag(h);
                }
                self.doc.cancel_gesture();
                self.click(drag.click);
            }
            Gesture::Drag(drag) => {
                for h in &drag.handles {
                    self.doc.end_drag(h);
                }
                let ts = crate::host::timestamp();
                let mut rollback = cancel;
                if cancel {
                    self.doc.cancel_gesture();
                } else if let Some(result) =
                    self.doc
                        .commit_gesture("Move", iron_document::Actor::Human, ts)
                {
                    match result {
                        Ok(_) => {
                            if let Some((version, _)) = &drag.duplicate {
                                let version = *version;
                                self.doc.merge_with_previous(version, "Duplicate and move");
                            }
                        }
                        Err(e) => {
                            rollback = true;
                            self.host.emit(
                                json!({"ty":"commandFailed","id":"move","reason":format!("{e:?}")}),
                            );
                        }
                    }
                }
                if rollback && let Some((version, ids)) = drag.duplicate {
                    if !self.doc.retract(version, ts) {
                        self.host.emit(
                            json!({"ty":"commandFailed","id":"duplicate","reason":"Another edit followed the duplicate"}),
                        );
                    }
                    self.select(ids);
                }
            }
        }
        self.changed = true;
        self.host.emit(json!({"ty":"scopeReady"}));
    }
    pub fn message(&mut self, r: request::Request) -> Value {
        use request::Request::*;
        let (ty, id, result) = match r {
            DocumentCall {
                request_id,
                r#fn,
                args,
            } => ("documentCall", request_id, self.dispatch(&r#fn, &args)),
            DocumentSave { request_id } => {
                ("documentSaved", request_id, self.dispatch("save", &[]))
            }
            DocumentLoad { request_id, text } => (
                "documentLoaded",
                request_id,
                self.dispatch("load", &[json!(text)]),
            ),
            DocumentView { request_id, query } => (
                "documentView",
                request_id,
                self.dispatch("view", &[json!(query.to_string())]),
            ),
            _ => {
                match r {
                    SetPanelViewport {
                        id,
                        kind,
                        composition,
                        x,
                        y,
                        w,
                        h,
                    } => {
                        self.layout = true;
                        if kind == "composition" && w > 0. && h > 0. {
                            self.specs.insert(
                                id,
                                (composition, [x as u32, y as u32, w as u32, h as u32]),
                            );
                        } else {
                            if self.gesture.as_ref().is_some_and(|g| g.0 == id) {
                                self.finish(true);
                            }
                            self.specs.remove(&id);
                        }
                        self.changed = true;
                    }
                    DespawnPanel { id } => {
                        self.layout = true;
                        if self.gesture.as_ref().is_some_and(|g| g.0 == id) {
                            self.finish(true);
                        }
                        self.specs.remove(&id);
                        self.changed = true;
                    }
                    SetUiInterest { all, nodes, expressions, live, .. } => {
                        self.live_nodes = live.nodes.iter().filter_map(|n| n.parse().ok()).collect();
                        self.live = live;
                        self.marks.subscribe(expressions);
                        self.all = all;
                        self.interests = nodes.into_iter().filter_map(|n| n.parse().ok()).collect();
                    }
                    Theme { dark } => {
                        self.refresh = true;
                        self.dark = dark;
                        self.doc.set_theme(dark);
                        self.changed = true;
                    }
                    Mousemove { x, y } => self.motion(x, y),
                    LeftBtDown { x, y } => {
                        if let Some((x, y)) = x.zip(y) {
                            self.motion(x, y);
                        }
                        self.down(false);
                    }
                    LeftBtUp | MiddleBt { down: false } => self.finish(false),
                    MiddleBt { down: true } => self.down(true),
                    Modifiers { m } => {
                        self.hover_dirty |= self.modifiers != m;
                        let toggle = (self.modifiers ^ m) & 4 != 0;
                        self.modifiers = m;
                        if toggle && matches!(self.gesture, Some((_, Gesture::Drag(_)))) {
                            self.motion(
                                (self.pointer.x / self.dpr) as f32,
                                (self.pointer.y / self.dpr) as f32,
                            );
                        }
                    }
                    MouseWheel { dy, mode, .. } if self.turn(dy as f64 * if mode == 0 { 1. } else { 16. }) => {}
                    MouseWheel { dx, dy, mode } => {
                        self.unfit();
                        let over = self.views.iter().position(|v| v.contains(self.pointer));
                        // The panel moves, whatever stands in it. A crop is of
                        // what is right under the pointer.
                        let cropping = |i: &usize| self.crop.as_ref().is_some_and(|c| c.0 == self.views[*i].id);
                        if let Some(i) = over.filter(cropping).or_else(|| self.panel_at()) {
                            let v = &mut self.views[i];
                            self.work
                                .note(|| format!("Wheel {} · dx {dx} dy {dy}", v.id));
                            let unit = if mode == 0 { 1. } else { 16. };
                            let at = v.local(self.pointer).to_vec2();
                            if let Some((panel, c)) = &mut self.crop
                                && *panel == v.id
                            {
                                c.zoom(&mut self.doc, v.world(self.pointer), dy as f64 * unit);
                            } else if self
                                .timeline
                                .as_ref()
                                .is_some_and(|(page, _)| *page == v.page)
                            {
                                let (x, y) = (dx as f64 * unit, dy as f64 * unit);
                                if self.modifiers & 14 != 0 {
                                    timeline::navigate(
                                        &mut self.doc,
                                        0.,
                                        0.,
                                        y * 0.003,
                                        at.x / self.dpr,
                                    );
                                } else if self.modifiers & 1 != 0 && x == 0. {
                                    timeline::navigate(&mut self.doc, y, 0., 0., 0.);
                                } else {
                                    timeline::navigate(&mut self.doc, x, y, 0., 0.);
                                }
                            } else if self.modifiers & 14 != 0 {
                                let z = v.transform.as_coeffs()[0] / self.dpr;
                                v.transform = Affine::translate(at)
                                    * Affine::scale(
                                        (z * (-dy as f64 * unit * 0.003).exp()).clamp(0.05, 64.)
                                            / z,
                                    )
                                    * Affine::translate(-at)
                                    * v.transform;
                            } else {
                                v.pan(kurbo::Vec2::new(-dx as f64, -dy as f64) * self.dpr * unit);
                            }
                            self.changed = true;
                        }
                    }
                    ToolKey { key, .. } if key.starts_with("chord:") => {
                        let view = self
                            .views
                            .iter()
                            .find(|v| v.contains(self.pointer))
                            .or(self.views.first());
                        if let Some(map) = view.and_then(|v| self.keymaps.get(&v.id)) {
                            if let Some((_, id)) = iron_document::commands::keymap(map)
                                .into_iter()
                                .find(|(c, _)| c == &key[6..])
                            {
                                return self.message(Command { id: id.into() });
                            }
                        }
                    }
                    TextInput {
                        text,
                        anchor,
                        focus,
                        seq,
                    } => {
                        if let Some(edit) = &mut self.text {
                            let done = edit.replace(&mut self.doc, text, anchor, focus, seq);
                            self.changed = true;
                            if done {
                                self.finish_text(false);
                            }
                        }
                    }
                    TextMotion { motion, extend } => {
                        if let Some(edit) = &mut self.text {
                            edit.motion(&self.doc, &motion, extend);
                            self.changed = true;
                        }
                    }
                    TextToggle { what } => {
                        if let Some(edit) = &mut self.text {
                            edit.toggle(&mut self.doc, &what);
                            self.changed = true;
                        }
                    }
                    Paste { text, x, y } => self.paste_shapes(&text, x.zip(y)),
                    Command { id } if id == "undo" || id == "redo" => {
                        self.finish(true);
                        self.finish_crop(true);
                        // Typed words are the first step taken back.
                        self.finish_text(false);
                        let _ = self.call(&id, &[]);
                    }
                    Command { id } => self.command(&id),
                    Menu => self.menu(),
                    Keydown { key } if key == " " && matches!(self.drawing.tool, Tool::Wire | Tool::Place(_)) => {
                        self.drawing.schematic.turn();
                        self.changed = true;
                    }
                    Keydown { key } if key == " " => {
                        self.panning = true;
                        self.changed = true;
                    }
                    Keyup { key } if key == " " => {
                        self.panning = false;
                        self.changed = true;
                    }
                    ToolKey { key, m } if self.select_key(&key, m) => {}
                    ToolKey { key, .. } | Keydown { key }
                        if key == "Escape" || key == "escape" || key == "enter" =>
                    {
                        if key != "enter" && self.stop_following() {
                        } else if key != "enter" && self.placing.take().is_some() {
                            self.control_state();
                        } else if self.text.is_some() {
                            if key != "enter" {
                                self.finish_text(false);
                            }
                        } else if self.gesture.is_some() {
                            self.finish(true);
                        } else if self.crop.is_some() {
                            self.finish_crop(key != "enter");
                        } else if key == "enter"
                            && self.drawing.tool == Tool::Select
                            && commands::lone(&self.selection)
                                .is_some_and(|id| self.begin_crop(id))
                        {
                            return Value::Null;
                        } else if self.points.take().is_some() || self.drawing.schematic.cancel() {
                            self.changed = true;
                        } else if self.drawing.tool == Tool::Pen && self.drawing.pen.path.is_some()
                        {
                            self.drawing.pen.path = None;
                            self.drawing.destination = None;
                            self.changed = true;
                        } else if key == "enter"
                            && self.drawing.tool == Tool::Select
                            && commands::lone(&self.selection)
                                .is_some_and(|id| self.edit_text(id))
                        {
                            return Value::Null;
                        } else if key == "enter"
                            && self.drawing.tool == Tool::Select
                            && let Some(id) = commands::lone(&self.selection)
                            && self.can_edit(id)
                            && let Some((view, into_page)) = self.shows(id)
                        {
                            self.enter_points(view, id, into_page);
                        } else if key != "enter" {
                            // Esc puts a tool down before it leaves anything.
                            let tool = self.drawing.tool;
                            self.switch_tool(Tool::Select);
                            if tool == Tool::Select {
                                self.climb();
                            }
                        } else if self.drawing.tool == Tool::Select {
                            let inner: Vec<_> =
                                self.selection.iter().flat_map(|&id| select::within(&self.doc, id)).collect();
                            if !inner.is_empty() {
                                self.select(inner);
                            }
                        }
                    }
                    ToolKey { key, .. } => self.tool_key(&key),
                    _ => {}
                }
                return Value::Null;
            }
        };
        let mut out = match result {
            Ok(text) => json!({"ty":ty,"requestId":id,"ok":true,"text":text}),
            Err(error) => json!({"ty":ty,"requestId":id,"ok":false,"error":error}),
        };
        out["version"] = json!(self.doc.authored().version().0);
        out["sessionVersion"] = json!(self.doc.session_version());
        out["ack"] = json!("completed");
        out
    }
}
/// Take hold of each node where `at` (in its page) falls on it.
fn grabs(doc: &mut Store, ids: &[NodeId], at: Point) -> Vec<iron_document::DragHandle> {
    let mut out = Vec::new();
    for &id in ids {
        let p = Affine::new(doc.world_affine(id).0).inverse() * at;
        if p.is_finite() {
            out.push(doc.begin_drag(id, [p.x, p.y]));
        }
    }
    out
}
/// A `text_style` call for one node.
fn text_patch(args: &[Value]) -> Option<(NodeId, iron_text::RunStyle)> {
    let options: Value = serde_json::from_str(args.get(1)?.as_str()?).ok()?;
    let many = options.get("nodes").and_then(Value::as_array);
    if many.is_some_and(|n| n.len() > 1) {
        return None;
    }
    let id = args.first()?.as_str()?.parse().ok()?;
    Some((id, serde_json::from_value(options).ok()?))
}
fn double_press(last: Option<(Point, f64)>, at: Point, v: &View) -> bool {
    last.is_some_and(|(p, t)| {
        now_ms() - t < v.policy.get(Field::DOUBLE_CLICK).parse().unwrap_or(400.)
            && p.distance(at) <= v.slop().max(4. * v.dpr)
    })
}
