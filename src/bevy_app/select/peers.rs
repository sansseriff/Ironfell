//! Peer presence chrome, local presence readout, and view following (audit §2.1).
//!
//! Peers' selections, cursors, and follow frame are drawn inside
//! `select::draw_select_overlay` on the engine's screen overlay layer in the
//! same frame as local chrome, using cached composition-space geometry and
//! `PanelView::affine()`. Following a peer drives `ViewCameras` through
//! `select::navigate_views` using the same `pan_keeping` math as local
//! navigation, and cancels as soon as the local user navigates or presses Esc.

use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use iron_document::composition::Dims;
use iron_document::NodeId;
use kurbo::{Affine, BezPath, Point, Rect, RoundedRect, Shape as _, Stroke};
use iron_sync::{PresenceState, PresenceView, PresencePoint, PeerPresence as Notice};
use iron_sync::protocol::PRESENCE_MAX_SELECTION as SELECTION_LIMIT;
use std::sync::Arc;

use super::{Geo, GeometryStamp, SelectTool, ZOOM, label_outline, occurrences, pan_keeping};
use crate::document_bridge::{DocumentStore, PanelView, PanelViews, ViewCameras};
use crate::vector::DisplayListBuilder;


/// Exponential smoothing time constant (seconds) for remote cursor motion.
const CURSOR_TAU: f64 = 0.045;
/// Snap interpolated cursor to target once within this distance in CSS px.
const CURSOR_SNAP_CSS_PX: f64 = 0.25;
/// Skip building cursor shapes for off-screen cursors farther than this (CSS px).
const CURSOR_CULL_MARGIN_CSS_PX: f64 = 240.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PeerView {
    pub composition: NodeId,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Peer {
    pub client: u32,
    pub selection: Vec<NodeId>,
    pub view: Option<PeerView>,
    pub cursor: Option<Point>,
}

#[derive(Clone, Copy, Debug)]
struct CursorMotion {
    composition: NodeId,
    /// Rendered cursor position in composition document px.
    current: Point,
    /// Latest target position from `update_peers` in composition document px.
    target: Point,
}

struct CachedPeerFrames {
    stamp: GeometryStamp,
    key: Vec<(u32, Vec<NodeId>)>,
    /// `(client, frame)` where `frame` maps the unit square to the node's box in panel doc px.
    frames: Vec<(u32, Affine)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CamPose {
    pan: Vec2,
    zoom: f32,
}

impl CamPose {
    fn scale(self, dpr: f64) -> f32 {
        self.zoom * dpr as f32
    }
}

#[derive(Resource, Default)]
pub(crate) struct PeerPresence {
    peers: Vec<Peer>,
    heard: HashMap<u32, f64>,
    sent: Option<PresenceState>,
    next_send: f64,
    roster: (Vec<u32>, Option<u32>),
    following: Option<u32>,
    /// The panel actively following `following` (and wearing the follow border).
    follow_panel: Option<String>,
    /// Last camera state written (or confirmed settled) by `apply_follow`, used
    /// to notice external camera moves (Space-drag, middle-pan, FocusRequests).
    last_applied: Option<(String, CamPose)>,
    cursors: HashMap<u32, CursorMotion>,
    selection_cache: HashMap<String, CachedPeerFrames>,
    label_cache: HashMap<(u32, u32), Option<(Arc<BezPath>, f64)>>,
}

impl PeerPresence {
    pub(crate) fn is_following(&self) -> bool {
        self.following.is_some()
    }

    pub(crate) fn stop_following(&mut self) {
        self.following = None;
        self.follow_panel = None;
        self.last_applied = None;
    }

    fn peer(&self, client: u32) -> Option<&Peer> {
        self.peers.iter().find(|p| p.client == client)
    }

    fn label_outline(&mut self, client: u32, size_px: f32) -> Option<(Arc<BezPath>, f64)> {
        let key = (client, (size_px * 10.0).round().max(1.0) as u32);
        if let Some(cached) = self.label_cache.get(&key) {
            return cached.clone();
        }
        let text = format!("Guest {client}");
        let built = label_outline(&text, size_px).map(|(p, w)| (Arc::new(p), w));
        if self.label_cache.len() > 256 {
            self.label_cache.clear();
        }
        self.label_cache.insert(key, built.clone());
        built
    }
}

/// SystemParam bundle for `select::navigate_views` so it stays within Bevy's
/// parameter limit and never panics when `PeerPresence` or `ViewFocus` are absent.
#[derive(SystemParam)]
pub(crate) struct PeerNav<'w> {
    pub peers: Option<ResMut<'w, PeerPresence>>,
    pub focus: Option<Res<'w, crate::bevy_app::view_focus::ViewFocus>>,
}

/// SystemParam bundle for `select::draw_select_overlay`.
#[derive(SystemParam)]
pub(crate) struct PeerDraw<'w> {
    pub peers: Option<ResMut<'w, PeerPresence>>,
    pub time: Option<Res<'w, Time>>,
    pub activity: Option<ResMut<'w, crate::ActivityControl>>,
}

fn wake_frames(world: &mut World, frames: u32) {
    if let Some(mut active) = world.get_resource_mut::<crate::ActivityControl>() {
        active.remaining_frames = active.remaining_frames.max(frames);
    }
}

pub(crate) fn receive(world: &mut World, notice: Notice) {
    let now = world.get_resource::<Time<Real>>().map_or(0., |t| t.elapsed_secs_f64());
    let mut state = world.get_resource_or_init::<PeerPresence>();
    let client = notice.client();
    match notice {
        Notice::Leave { .. } => {
            state.heard.remove(&client);
            state.peers.retain(|p| p.client != client);
            state.cursors.remove(&client);
            if state.following == Some(client) { state.stop_following(); }
        }
        Notice::Update { state: input, .. } => {
            state.heard.insert(client, now);
            let mut selection = Vec::new();
            for id in input.selection.iter().filter_map(|id| id.parse().ok()) {
                if !selection.contains(&id) { selection.push(id); }
            }
            let view = input.view.and_then(|v| Some(PeerView {
                composition: v.composition.parse().ok()?, x: v.x, y: v.y, zoom: v.zoom,
            }));
            let cursor = input.cursor.map(|p| Point::new(p.x, p.y));
            if let (Some(v), Some(target)) = (&view, cursor) {
                let composition = v.composition;
                match state.cursors.get_mut(&client) {
                    Some(m) if m.composition == composition => m.target = target,
                    _ => { state.cursors.insert(client, CursorMotion { composition, current: target, target }); }
                }
            } else { state.cursors.remove(&client); }
            let next = Peer { client, selection, view, cursor };
            match state.peers.binary_search_by_key(&client, |p| p.client) {
                Ok(i) if state.peers[i] == next => return,
                Ok(i) => state.peers[i] = next,
                Err(i) => state.peers.insert(i, next),
            }
        }
    }
    wake_frames(world, 10);
}

/// Sample after navigation. Only encoded changes and roster IDs cross the host boundary.
pub(crate) fn publish(world: &mut World) {
    use crate::host_events::{EngineEvent, HostEvents};
    let Some(peers) = world.get_resource::<PeerPresence>() else { return };
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    let expired: Vec<_> = peers.heard.iter().filter_map(|(&id,&t)| (now-t > 12.).then_some(id)).collect();
    for client in expired { receive(world, Notice::Leave { client }); }
    let mut peers = world.resource_mut::<PeerPresence>();
    let roster = (peers.peers.iter().map(|p| p.client).collect::<Vec<_>>(), peers.following);
    let changed = roster != peers.roster;
    if changed { peers.roster = roster.clone(); }
    let due = now >= peers.next_send;
    if changed {
        world.resource::<HostEvents>().push(EngineEvent::Peers { clients: roster.0, following: roster.1 });
    }
    if !due { return; }
    let local = local_presence(world);
    let mut peers = world.resource_mut::<PeerPresence>();
    if peers.sent.as_ref() != Some(&local) && let Ok(frame) = iron_sync::encode_local_presence(&local) {
        peers.next_send = now + 1. / 30.;
        peers.sent = Some(local);
        world.resource::<HostEvents>().push(EngineEvent::Presence { frame });
    }
}

/// Follow a peer's 2D view through `navigate_views`; `client == 0` disables following.
pub(crate) fn follow_peer(world: &mut World, client: u32) {
    let mut state = world.get_resource_or_init::<PeerPresence>();
    let next = (client != 0).then_some(client);
    if state.following != next {
        state.following = next;
        state.follow_panel = None;
        state.last_applied = None;
        wake_frames(world, 10);
    }
}

/// Whether `view` is a real 2D document panel that participates in room presence
/// (not 3D, not a render inspector, not a session-only view like the timeline).
fn is_presence_view(view: &PanelView) -> bool {
    view.dims == Dims::Two
        && view.observes.is_none()
        && view.rect.w > 0.0
        && view.rect.h > 0.0
        && view.composition.is_some_and(|c| !c.is_session())
}

fn camera_for(view: &PanelView, cameras: Option<&ViewCameras>, dpr: f64) -> CamPose {
    cameras
        .and_then(|c| c.0.get(&view.panel).map(|cam| CamPose { pan: cam.pan, zoom: cam.zoom }))
        .unwrap_or(CamPose { pan: view.pan, zoom: (view.zoom / dpr as f32).clamp(ZOOM.0, ZOOM.1) })
}

fn pick_active_2d_view<'a>(
    views: &'a PanelViews,
    hits: Option<&crate::PointerHits>,
    focus: Option<&crate::bevy_app::view_focus::ViewFocus>,
    sel: Option<&crate::SelectionState>,
    tool: Option<&SelectTool>,
) -> Option<&'a PanelView> {
    let candidate = |panel: &str| views.get(panel).filter(|v| is_presence_view(v));
    hits.and_then(|h| h.panel.as_deref())
        .and_then(candidate)
        .or_else(|| focus.and_then(|f| f.last_panel.as_deref()).and_then(candidate))
        .or_else(|| {
            sel.and_then(|s| s.selected.first())
                .and_then(|id| tool.and_then(|t| t.reach.get(id)))
                .and_then(|r| candidate(&r.panel))
        })
        .or_else(|| candidate(crate::panels::VIEWER_PANEL))
        .or_else(|| views.0.iter().find(|v| is_presence_view(v)))
}

/// Read this client's presence `{selection, view, cursor}` directly from the
/// engine's authoritative selection, camera, and pointer state.
fn local_presence(world: &World) -> PresenceState {
    let store = world.get_resource::<DocumentStore>();
    let sel = world.get_resource::<crate::SelectionState>();
    let mut selection: Vec<String> = Vec::new();
    if let Some(sel) = sel {
        for &id in &sel.selected {
            if selection.len() >= SELECTION_LIMIT {
                break;
            }
            if store.is_some_and(|s| !s.0.tree().is_live(id)) {
                continue;
            }
            let s = id.to_string();
            if !selection.contains(&s) {
                selection.push(s);
            }
        }
    }

    let dpr = world.get_resource::<crate::Dpr>().map_or(1.0, |d| d.0);
    let views = world.get_resource::<PanelViews>();
    let cameras = world.get_resource::<ViewCameras>();
    let hits = world.get_resource::<crate::PointerHits>();
    let focus = world.get_resource::<crate::bevy_app::view_focus::ViewFocus>();
    let tool = world.get_resource::<SelectTool>();
    let pointer = world.get_resource::<crate::PointerState>();

    let mut camera_view = None;
    let mut cursor = None;

    if dpr > 0.0
        && dpr.is_finite()
        && let Some(views) = views
        && let Some(view) = pick_active_2d_view(views, hits, focus, sel, tool)
        && let Some(comp) = view.composition
    {
        let camera = camera_for(view, cameras, dpr);
        let scale = camera.scale(dpr);
        if scale.is_finite() && scale > 0.0 && camera.zoom.is_finite() && camera.zoom > 0.0 {
            let middle = Vec2::new(view.rect.w, view.rect.h) * 0.5;
            let centre = (middle - camera.pan) / scale;
            if centre.is_finite() {
                camera_view = Some(PresenceView { composition: comp.to_string(), x: centre.x as f64, y: centre.y as f64, zoom: camera.zoom as f64 });
                if let Some(pointer) = pointer
                    && hits.is_some_and(|h| h.panel.as_deref() == Some(view.panel.as_str()))
                    && view.rect.contains(pointer.screen)
                {
                    let origin = Vec2::new((view.rect.x + camera.pan.x).round(), (view.rect.y + camera.pan.y).round());
                    let doc = (pointer.screen - origin) / scale;
                    if doc.is_finite() {
                        cursor = Some(PresencePoint { x: doc.x as f64, y: doc.y as f64 });
                    }
                }
            }
        }
    }

    PresenceState { selection, view: camera_view, cursor }
}

/// Two cameras that differ by less than half a CSS px and 0.1% zoom are the
/// same view: prevents feedback loops when two clients follow each other.
fn same_view(current_centre: Vec2, current_zoom: f32, target_x: f32, target_y: f32, target_zoom: f32) -> bool {
    let max_z = current_zoom.max(target_zoom);
    (current_zoom - target_zoom).abs() <= max_z * 1e-3
        && (current_centre.x - target_x).abs() * max_z < 0.5
        && (current_centre.y - target_y).abs() * max_z < 0.5
}

fn cameras_differ(a: CamPose, b: CamPose) -> bool {
    (a.pan - b.pan).length_squared() > 1e-4 || (a.zoom - b.zoom).abs() > 1e-5
}

/// Pick the local 2D panel that should follow a peer looking at `composition`.
fn pick_follow_panel<'a>(
    views: &'a PanelViews,
    composition: NodeId,
    hits: &crate::PointerHits,
    focus: Option<&crate::bevy_app::view_focus::ViewFocus>,
    sel: &crate::SelectionState,
    tool: &SelectTool,
    timeline: Option<NodeId>,
) -> Option<&'a PanelView> {
    let matches = |v: &PanelView| is_presence_view(v) && v.composition == Some(composition) && timeline != Some(composition);
    let candidate = |panel: &str| views.get(panel).filter(|v| matches(v));
    focus
        .and_then(|f| f.last_panel.as_deref())
        .and_then(candidate)
        .or_else(|| hits.panel.as_deref().and_then(candidate))
        .or_else(|| {
            sel.selected
                .first()
                .and_then(|id| tool.reach.get(id))
                .and_then(|r| candidate(&r.panel))
        })
        .or_else(|| candidate(crate::panels::VIEWER_PANEL))
        .or_else(|| views.0.iter().find(|v| matches(v)))
}

/// Called from `select::navigate_views`: stops following on local navigation or
/// external camera changes, otherwise keeps the matching 2D view aligned with
/// the followed peer via `pan_keeping`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_follow(
    nav: &mut PeerNav<'_>,
    views: &PanelViews,
    cameras: &mut ViewCameras,
    sel: &crate::SelectionState,
    tool: &SelectTool,
    hits: &crate::PointerHits,
    dpr: f64,
    timeline: Option<NodeId>,
    user_navigated: bool,
) {
    let Some(state) = nav.peers.as_deref_mut() else { return };
    if user_navigated {
        if state.is_following() {
            state.stop_following();
        }
        return;
    }
    let Some(followed_client) = state.following else {
        state.follow_panel = None;
        state.last_applied = None;
        return;
    };
    // If something outside follow (e.g., Space-drag, middle-pan, FocusRequests)
    // moved the followed panel's camera since last frame, stop following.
    if let Some((panel, expected)) = &state.last_applied {
        let current = cameras
            .0
            .get(panel)
            .map_or(CamPose { pan: Vec2::ZERO, zoom: 1.0 }, |c| CamPose { pan: c.pan, zoom: c.zoom });
        if cameras_differ(current, *expected) {
            state.stop_following();
            return;
        }
    }
    let Some(peer_view) = state.peer(followed_client).and_then(|p| p.view.clone()) else {
        state.follow_panel = None;
        return;
    };
    if dpr <= 0.0 || !dpr.is_finite() {
        state.follow_panel = None;
        return;
    }
    let Some(view) = pick_follow_panel(views, peer_view.composition, hits, nav.focus.as_deref(), sel, tool, timeline) else {
        state.follow_panel = None;
        return;
    };

    let k = dpr as f32;
    let target_zoom = (peer_view.zoom as f32).clamp(ZOOM.0, ZOOM.1);
    let size = Vec2::new(view.rect.w, view.rect.h);
    let centre = Vec2::new(view.rect.x, view.rect.y) + size * 0.5;
    let doc_centre = Vec2::new(peer_view.x as f32, peer_view.y as f32);
    let target_pan = pan_keeping(view, doc_centre, centre, target_zoom * k);
    if !target_pan.is_finite() {
        state.follow_panel = None;
        return;
    }

    let current = cameras
        .0
        .get(&view.panel)
        .map_or(CamPose { pan: Vec2::ZERO, zoom: 1.0 }, |c| CamPose { pan: c.pan, zoom: c.zoom });
    let current_scale = current.scale(dpr);
    let current_centre = if current_scale > 0.0 && current_scale.is_finite() {
        (size * 0.5 - current.pan) / current_scale
    } else {
        Vec2::NAN
    };
    let applied = if current_centre.is_finite() && same_view(current_centre, current.zoom, doc_centre.x, doc_centre.y, target_zoom) {
        current
    } else {
        let entry = cameras.0.entry(view.panel.clone()).or_default();
        entry.pan = target_pan;
        entry.zoom = target_zoom;
        CamPose { pan: target_pan, zoom: target_zoom }
    };
    state.follow_panel = Some(view.panel.clone());
    state.last_applied = Some((view.panel.clone(), applied));
}

/// Golden-angle hue per client, matching `guestHue` in `src-ui/views/presence_map.ts`.
pub(crate) fn guest_hue(client: u32) -> f64 {
    ((client as f64) * 137.508).rem_euclid(360.0).round() % 360.0
}

/// `hsl(guestHue(client) 80% 50%)` as sRGB, matching `PresenceLayer.svelte`.
pub(crate) fn peer_color(client: u32) -> peniko::Color {
    let h = guest_hue(client);
    let s = 0.80_f64;
    let l = 0.50_f64;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    peniko::Color::new([(r + m) as f32, (g + m) as f32, (b + m) as f32, 1.0])
}

/// Advance cursor interpolation once per frame before drawing overlays, and
/// prune selection cache entries for closed panels.
pub(crate) fn advance_cursors(draw: &mut PeerDraw<'_>, views: &PanelViews, dpr: f64) {
    let Some(state) = draw.peers.as_deref_mut() else { return };
    state.selection_cache.retain(|panel, _| views.get(panel).is_some());
    if state.cursors.is_empty() {
        return;
    }
    let dt = draw.time.as_deref().map_or(0.0, |t| t.delta_secs_f64()).clamp(0.0, 0.1);
    let snap_px = CURSOR_SNAP_CSS_PX * dpr.max(1.0);
    let mut moving = false;
    for motion in state.cursors.values_mut() {
        if motion.current == motion.target {
            continue;
        }
        let max_zoom = views
            .showing(motion.composition)
            .filter(|v| is_presence_view(v))
            .map(|v| v.zoom as f64)
            .fold(0.0_f64, f64::max)
            .max(1.0);
        if motion.current.distance(motion.target) * max_zoom <= snap_px {
            motion.current = motion.target;
            continue;
        }
        if dt > 0.0 {
            let alpha = 1.0 - (-dt / CURSOR_TAU).exp();
            let next = Point::new(
                motion.current.x + (motion.target.x - motion.current.x) * alpha,
                motion.current.y + (motion.target.y - motion.current.y) * alpha,
            );
            if next.distance(motion.target) * max_zoom <= snap_px {
                motion.current = motion.target;
            } else {
                motion.current = next;
                moving = true;
            }
        } else {
            moving = true;
        }
    }
    if moving && let Some(active) = draw.activity.as_deref_mut() {
        active.remaining_frames = active.remaining_frames.max(2);
    }
}

pub(crate) struct PeerCursorDraw {
    pub at: Point,
    pub color: peniko::Color,
    pub label: Option<(Arc<BezPath>, f64)>,
}

#[derive(Default)]
pub(crate) struct PeerPanelChrome {
    /// `(color, frame)` where `frame` maps the unit square into panel document px.
    pub selections: Vec<(peniko::Color, Affine)>,
    pub cursors: Vec<PeerCursorDraw>,
    pub following: Option<peniko::Color>,
}

/// Prepare cached peer selection frames, cursor screen positions, and follow
/// frame state for one 2D panel.
pub(super) fn prepare_panel(
    draw: &mut PeerDraw<'_>,
    geo: &Geo<'_>,
    view: &PanelView,
    embeds: &[NodeId],
    stamp: GeometryStamp,
    k: f64,
) -> PeerPanelChrome {
    let mut out = PeerPanelChrome::default();
    if !is_presence_view(view) {
        return out;
    }
    let Some(state) = draw.peers.as_deref_mut() else { return out };
    if state.peers.is_empty() && state.following.is_none() {
        return out;
    }

    // 1. Peer selection boxes (cached in panel document px; pan/zoom reuses cache).
    let key: Vec<(u32, Vec<NodeId>)> = state
        .peers
        .iter()
        .filter(|p| !p.selection.is_empty())
        .map(|p| (p.client, p.selection.clone()))
        .collect();
    if !key.is_empty() {
        let stale = state
            .selection_cache
            .get(&view.panel)
            .is_none_or(|c| c.stamp != stamp || c.key != key)
            || geo.moving();
        if stale {
            let timing = crate::perf::span(crate::perf::Phase::OverlayGeometry);
            let doc = geo.doc();
            let mut frames = Vec::new();
            for (client, ids) in &key {
                for &id in ids {
                    if !doc.is_live(id) {
                        continue;
                    }
                    for chain in occurrences(doc, view, embeds, id) {
                        if let Some(frame) = geo.frame(&chain) {
                            frames.push((*client, frame));
                        }
                    }
                }
            }
            drop(timing);
            state.selection_cache.insert(view.panel.clone(), CachedPeerFrames { stamp, key, frames });
        }
        if let Some(cached) = state.selection_cache.get(&view.panel) {
            out.selections = cached.frames.iter().map(|&(c, f)| (peer_color(c), f)).collect();
        }
    } else {
        state.selection_cache.remove(&view.panel);
    }

    // 2. Peer cursors in this composition, transformed into window px.
    let to_screen = view.affine();
    let cull_rect = view.rect.to_kurbo().inflate(CURSOR_CULL_MARGIN_CSS_PX * k, CURSOR_CULL_MARGIN_CSS_PX * k);
    let label_size = (11.0 * k) as f32;
    let cursor_clients: Vec<(u32, Point)> = state
        .peers
        .iter()
        .filter_map(|p| {
            let motion = state.cursors.get(&p.client)?;
            (Some(motion.composition) == view.composition).then_some((p.client, motion.current))
        })
        .collect();
    for (client, doc_pt) in cursor_clients {
        let at = to_screen * doc_pt;
        if !cull_rect.contains(at) {
            continue;
        }
        let label = state.label_outline(client, label_size);
        out.cursors.push(PeerCursorDraw { at, color: peer_color(client), label });
    }

    // 3. Follow frame border on the panel actively following a peer.
    if let Some(client) = state.following
        && state.follow_panel.as_deref() == Some(view.panel.as_str())
        && state.peer(client).and_then(|p| p.view.as_ref()).is_some_and(|v| Some(v.composition) == view.composition)
    {
        out.following = Some(peer_color(client));
    }

    out
}

/// Draw peers' selection frames inside the panel clip, before local selection grips.
pub(crate) fn draw_selections(
    b: &mut DisplayListBuilder<'_>,
    chrome: &PeerPanelChrome,
    to_screen: Affine,
    square: &BezPath,
    k: f64,
) {
    if chrome.selections.is_empty() {
        return;
    }
    let stroke = Stroke::new(1.5 * k);
    for &(color, frame) in &chrome.selections {
        b.stroke(Affine::IDENTITY, stroke.clone(), color, (to_screen * frame) * square.clone());
    }
}

/// Crisp pointer arrow with tip at `at` (window px), scaled by `k`.
fn cursor_arrow(at: Point, k: f64) -> BezPath {
    let pt = |dx: f64, dy: f64| Point::new(at.x + dx * k, at.y + dy * k);
    let mut p = BezPath::new();
    p.move_to(pt(0.0, 0.0));
    p.line_to(pt(4.5, 15.5));
    p.line_to(pt(7.5, 10.0));
    p.line_to(pt(13.5, 8.5));
    p.close_path();
    p
}

/// Draw peers' cursors (arrow + name pill) and the active follow border on top
/// of local overlay chrome.
pub(crate) fn draw_cursors_and_frame(
    b: &mut DisplayListBuilder<'_>,
    chrome: &PeerPanelChrome,
    panel_rect: Rect,
    k: f64,
) {
    let white = peniko::Color::new([1.0, 1.0, 1.0, 1.0]);
    if let Some(color) = chrome.following {
        b.stroke(Affine::IDENTITY, Stroke::new(2.0 * k), color, panel_rect.inset(-1.0 * k).to_path(0.1));
    }
    let halo = Stroke::new(1.5 * k).with_join(kurbo::Join::Round);
    let size = 11.0 * k;
    let pad_x = 5.0 * k;
    let pad_y = 2.0 * k;
    for cursor in &chrome.cursors {
        let arrow = cursor_arrow(cursor.at, k);
        b.stroke(Affine::IDENTITY, halo.clone(), white, arrow.clone());
        b.fill(Affine::IDENTITY, cursor.color, arrow);
        if let Some((path, w)) = &cursor.label {
            let x0 = cursor.at.x + 11.0 * k;
            let y0 = cursor.at.y + 12.0 * k;
            let h = size + 2.0 * pad_y;
            let pill = RoundedRect::from_rect(Rect::new(x0, y0, x0 + *w + 2.0 * pad_x, y0 + h), 4.0 * k);
            b.fill(Affine::IDENTITY, cursor.color, pill);
            b.fill(Affine::translate((x0 + pad_x, y0 + pad_y)), white, path.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bevy_app::view_focus::ViewFocus;
    use crate::document_bridge::{Drawables, GeometryRevision, GestureRequests, SpatialScene};
    use crate::panels::PanelRect;
    use iron_document::facet::{Composition, Name, Size, Transform2d};
    use iron_document::{Actor, LeafStruct as _, Op, OrderKey, Slot, Store, TransactionInput, TypeId, Value};

    fn make_doc_with_rect() -> (Store, NodeId, NodeId) {
        let mut store = Store::new();
        let [comp, rect] = store.authored().next_ids(2)[..] else { unreachable!() };
        let mut cname = Name::default();
        cname.text = Slot::Const(Value::Str("page".into()));
        let mut cfacet = Composition::default();
        cfacet.dims = Slot::Const(Value::Enum("2d".into()));
        let mut t = Transform2d::default();
        t.x = Slot::Const(Value::Number(100.0));
        t.y = Slot::Const(Value::Number(50.0));
        let mut sz = Size::default();
        sz.w = Slot::Const(Value::Number(80.0));
        sz.h = Slot::Const(Value::Number(40.0));
        store
            .apply(TransactionInput {
                label: "init".into(),
                actor: Actor::Human,
                ts: 0,
                idempotency_key: None,
                ops: vec![
                    Op::Create { id: comp, ty: TypeId::lookup("composition").unwrap(), parent: None, order: OrderKey::first(), facets: vec![cname.wrap(), cfacet.wrap()] },
                    Op::Create { id: rect, ty: TypeId::lookup("rect").unwrap(), parent: Some(comp), order: OrderKey::first(), facets: vec![t.wrap(), sz.wrap()] },
                ],
                exact: false,
            })
            .unwrap();
        (store, comp, rect)
    }

    fn panel_view(panel: &str, comp: NodeId, rect: PanelRect, pan: Vec2, zoom_css: f32, dpr: f64) -> PanelView {
        PanelView {
            panel: panel.into(),
            rect,
            composition: Some(comp),
            dims: Dims::Two,
            layer: 0,
            pan,
            zoom: zoom_css * dpr as f32,
            observes: None,
        }
    }

    fn setup_nav_app(store: Store, view: PanelView, dpr: f64) -> App {
        let mut app = App::new();
        app.insert_resource(DocumentStore(store));
        app.insert_resource(PanelViews(vec![view]));
        app.insert_resource(ViewCameras::default());
        app.insert_resource(crate::Dpr(dpr));
        app.insert_resource(crate::PointerState::default());
        app.insert_resource(crate::PointerHits::default());
        app.insert_resource(crate::bevy_app::AccumulatedScroll::default());
        app.insert_resource(SelectTool::default());
        app.insert_resource(crate::SelectionState::default());
        app.insert_resource(crate::bevy_app::select::ToolKeys::default());
        app.insert_resource(SpatialScene::default());
        app.insert_resource(Drawables::default());
        app.insert_resource(Time::<()>::default());
        app.insert_resource(GestureRequests::default());
        app.insert_resource(ViewFocus::default());
        app.insert_resource(crate::ActivityControl::new());
        app.add_systems(Update, crate::bevy_app::select::navigate_views);
        app
    }

    fn update_peers(world: &mut World, json: &str) {
        for mut value in serde_json::from_str::<Vec<serde_json::Value>>(json).unwrap() {
            value["type"] = "presence".into();
            receive(world, iron_sync::decode_peer_presence(&value.to_string()).unwrap());
        }
    }

    #[test]
    fn leave_clears_follow_and_cursor() {
        let mut world = World::new();
        update_peers(&mut world, r##"[{"client":5,"selection":["#2"],"view":{"composition":"#1","x":10,"y":20,"zoom":1.5},"cursor":{"x":12,"y":22}}]"##);
        follow_peer(&mut world, 5);
        receive(&mut world, Notice::Leave { client: 5 });
        let state = world.resource::<PeerPresence>();
        assert!(state.peers.is_empty() && state.cursors.is_empty() && !state.is_following());
    }

    #[test]
    fn local_presence_reads_selection_camera_and_cursor_across_dprs() {
        for dpr in [1.0, 2.0] {
            let (store, comp, rect) = make_doc_with_rect();
            let mut world = World::new();
            let vp = PanelRect { x: 300.0, y: 50.0, w: 900.0, h: 500.0 };
            let zoom = 2.0_f32;
            let pan = Vec2::new(450.0, 250.0) - Vec2::new(-5.0, 16.0) * (zoom * dpr as f32);
            let mut cams = ViewCameras::default();
            let entry = cams.0.entry("viewer".into()).or_default();
            entry.pan = pan;
            entry.zoom = zoom;
            world.insert_resource(DocumentStore(store));
            world.insert_resource(PanelViews(vec![panel_view("viewer", comp, vp, pan, zoom, dpr)]));
            world.insert_resource(cams);
            world.insert_resource(crate::Dpr(dpr));
            world.insert_resource(crate::SelectionState { selected: vec![rect], ..Default::default() });
            world.insert_resource(crate::PointerHits { panel: Some("viewer".into()), ..Default::default() });
            // Put pointer at panel centre -> should map to composition (-5, 16).
            world.insert_resource(crate::PointerState {
                screen: Vec2::new(vp.x + vp.w * 0.5, vp.y + vp.h * 0.5),
                ..Default::default()
            });

            let p = serde_json::to_value(local_presence(&world)).unwrap();
            assert_eq!(p["selection"], serde_json::json!([rect.to_string()]));
            assert_eq!(p["view"]["composition"], comp.to_string());
            assert!((p["view"]["x"].as_f64().unwrap() - (-5.0)).abs() < 1e-4);
            assert!((p["view"]["y"].as_f64().unwrap() - 16.0).abs() < 1e-4);
            assert!((p["view"]["zoom"].as_f64().unwrap() - 2.0).abs() < 1e-4);
            assert!((p["cursor"]["x"].as_f64().unwrap() - (-5.0)).abs() < 0.5);
            assert!((p["cursor"]["y"].as_f64().unwrap() - 16.0).abs() < 0.5);

            // Moving pointer off the panel clears cursor while keeping the last view.
            world.get_resource_or_init::<ViewFocus>().last_panel = Some("viewer".into());
            world.resource_mut::<crate::PointerHits>().panel = None;
            let p2 = serde_json::to_value(local_presence(&world)).unwrap();
            assert_eq!(p2["view"]["composition"], comp.to_string());
            assert!(p2["cursor"].is_null());
        }
    }

    #[test]
    fn follow_peer_drives_navigate_views_and_cancels_on_user_input() {
        for dpr in [1.0, 2.0] {
            let (store, comp, _) = make_doc_with_rect();
            let vp = PanelRect { x: 300.0, y: 50.0, w: 900.0, h: 500.0 };
            let mut app = setup_nav_app(store, panel_view("viewer", comp, vp, Vec2::ZERO, 1.0, dpr), dpr);
            let peer_json = serde_json::json!([{
                "client": 7,
                "selection": [],
                "view": { "composition": comp.to_string(), "x": -5.0, "y": 16.0, "zoom": 2.0 },
                "cursor": { "x": 10.0, "y": 20.0 }
            }])
            .to_string();
            update_peers(app.world_mut(), &peer_json);
            follow_peer(app.world_mut(), 7);
            app.update();

            let cam = app.world().resource::<ViewCameras>().0["viewer"];
            let expected_pan = Vec2::new(450.0, 250.0) - Vec2::new(-5.0, 16.0) * (2.0 * dpr as f32);
            assert!((cam.pan - expected_pan).length() < 1e-3);
            assert!((cam.zoom - 2.0).abs() < 1e-5);
            assert_eq!(app.world().resource::<PeerPresence>().follow_panel.as_deref(), Some("viewer"));

            // Second frame with tiny sub-half-pixel peer drift settles without rewriting.
            let near_json = serde_json::json!([{
                "client": 7,
                "selection": [],
                "view": { "composition": comp.to_string(), "x": -5.05, "y": 16.05, "zoom": 2.0005 },
                "cursor": null
            }])
            .to_string();
            update_peers(app.world_mut(), &near_json);
            app.update();
            assert_eq!(app.world().resource::<ViewCameras>().0["viewer"], cam);

            // Pressing Escape stops following and consumes the key.
            app.world_mut().resource_mut::<crate::bevy_app::select::ToolKeys>().0.push(("escape".into(), 0));
            app.update();
            assert!(!app.world().resource::<PeerPresence>().is_following());
            assert!(app.world().resource::<crate::bevy_app::select::ToolKeys>().0.is_empty());

            // Wheel scroll over the view also stops following.
            follow_peer(app.world_mut(), 7);
            app.update();
            assert!(app.world().resource::<PeerPresence>().is_following());
            app.world_mut().resource_mut::<crate::PointerHits>().panel = Some("viewer".into());
            app.world_mut().resource_mut::<crate::bevy_app::AccumulatedScroll>().delta = Vec2::new(0.0, 24.0);
            app.update();
            assert!(!app.world().resource::<PeerPresence>().is_following());

            // External camera change (e.g. FocusRequests / Space-drag) stops following.
            app.world_mut().resource_mut::<crate::bevy_app::AccumulatedScroll>().delta = Vec2::ZERO;
            follow_peer(app.world_mut(), 7);
            app.update();
            assert!(app.world().resource::<PeerPresence>().is_following());
            app.world_mut().resource_mut::<ViewCameras>().0.get_mut("viewer").unwrap().pan += Vec2::new(50.0, 0.0);
            app.update();
            assert!(!app.world().resource::<PeerPresence>().is_following());
        }
    }

    #[test]
    fn cursor_interpolates_and_settles_and_caches_selection_geometry() {
        let (store, comp, rect) = make_doc_with_rect();
        let vp = PanelRect { x: 0.0, y: 0.0, w: 800.0, h: 600.0 };
        let view = panel_view("viewer", comp, vp, Vec2::ZERO, 1.0, 1.0);
        let views = PanelViews(vec![view.clone()]);

        let mut world = World::new();
        world.insert_resource(crate::ActivityControl::new());

        // First update snaps directly to (10, 20).
        let j1 = serde_json::json!([{
            "client": 3,
            "selection": [rect.to_string()],
            "view": { "composition": comp.to_string(), "x": 0.0, "y": 0.0, "zoom": 1.0 },
            "cursor": { "x": 10.0, "y": 20.0 }
        }])
        .to_string();
        update_peers(&mut world, &j1);
        assert_eq!(world.resource::<PeerPresence>().cursors[&3].current, Point::new(10.0, 20.0));

        // Second update moves target to (110, 20); interpolation moves smoothly then snaps.
        let j2 = serde_json::json!([{
            "client": 3,
            "selection": [rect.to_string()],
            "view": { "composition": comp.to_string(), "x": 0.0, "y": 0.0, "zoom": 1.0 },
            "cursor": { "x": 110.0, "y": 20.0 }
        }])
        .to_string();
        update_peers(&mut world, &j2);
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_millis(16));
        world.insert_resource(time);

        // Run advance_cursors via SystemState.
        let mut sys = bevy::ecs::system::SystemState::<PeerDraw>::new(&mut world);
        {
            let mut pd = sys.get_mut(&mut world).unwrap();
            advance_cursors(&mut pd, &views, 1.0);
        }
        let mid = world.resource::<PeerPresence>().cursors[&3].current;
        assert!(mid.x > 10.0 && mid.x < 110.0, "interpolated between start and target: {mid:?}");
        assert!(world.resource::<crate::ActivityControl>().remaining_frames >= 2);

        // Advance enough time to settle completely.
        for _ in 0..30 {
            world.resource_mut::<Time<()>>().advance_by(std::time::Duration::from_millis(20));
            let mut pd = sys.get_mut(&mut world).unwrap();
            advance_cursors(&mut pd, &views, 1.0);
        }
        assert_eq!(world.resource::<PeerPresence>().cursors[&3].current, Point::new(110.0, 20.0));

        // Cached selection geometry + drawing via Recorded::record.
        let drawables = Drawables::default();
        let spatial = SpatialScene::default();
        let geo = Geo { store: &store, drawables: &drawables, spatial: &spatial };
        let stamp = GeometryStamp::new(&store, GeometryRevision::default().of_view(geo.doc(), &view));
        follow_peer(&mut world, 3);
        world.resource_mut::<PeerPresence>().follow_panel = Some("viewer".into());

        let chrome = {
            let mut pd = sys.get_mut(&mut world).unwrap();
            prepare_panel(&mut pd, &geo, &view, spatial.embeds(), stamp, 1.0)
        };
        assert_eq!(chrome.selections.len(), 1);
        assert_eq!(chrome.cursors.len(), 1);
        assert!(chrome.following.is_some());
        let bbox = chrome.selections[0].1.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0));
        assert_eq!(bbox, Rect::new(100.0, 50.0, 180.0, 90.0));

        let square = Rect::new(0.0, 0.0, 1.0, 1.0).to_path(0.1);
        let rec = crate::vector::Recorded::record(|b| {
            draw_selections(b, &chrome, view.affine(), &square, 1.0);
            draw_cursors_and_frame(b, &chrome, view.rect.to_kurbo(), 1.0);
        });
        assert!(!rec.cmds().is_empty());
    }
}
