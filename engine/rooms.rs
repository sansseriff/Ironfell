//! A document shared with others: its replica of the server's order
//! (`iron_sync::Room`), and who else is here. Presence is never an edit. It is
//! not logged, saved or undone.
use super::*;
use iron_document::ScopeId;
use iron_sync::{PeerPresence as Notice, PresencePoint, PresenceState, PresenceView, protocol::PRESENCE_MAX_SELECTION};
use kurbo::{BezPath, RoundedRect};
use crate::wiring::{self, Mark};
use serde_json::{Value as Json, json};

/// How quickly a cursor glides to where it was last heard of.
const GLIDE_MS: f64 = 45.;
/// Between two of our own reports.
const REPORT_MS: f64 = 1000. / 30.;
/// Someone not heard of for so long has gone. They speak every 4 s.
const SILENT_MS: f64 = 12_000.;

struct Peer {
    selection: Vec<NodeId>,
    /// The page they look at, the point in its middle and its zoom.
    view: Option<(NodeId, Point, f64)>,
    /// Where their cursor is drawn, and where it is.
    cursor: Option<(Point, Point)>,
    heard: f64,
}

#[derive(Default)]
struct Peers {
    all: BTreeMap<u32, Peer>,
    /// Who is followed, and where that left the view.
    following: Option<(u32, Option<(String, Affine)>)>,
    /// The roster as the page last heard it.
    announced: (Vec<u32>, Option<u32>),
    sent: Option<PresenceState>,
    /// Ours has changed since it was sent, which was too recent.
    waiting: bool,
    reported: f64,
    glided: f64,
    /// The view the pointer was last in.
    last: Option<String>,
}

pub struct Live {
    scope: ScopeId,
    replica: iron_sync::Room,
    peers: Peers,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    id: String,
    body: String,
    frames: Vec<String>,
    previous: Option<String>,
    version: u64,
    after: u64,
    outbox: String,
    /// They may look and follow, and not edit.
    viewer: bool,
}

fn scope(id: &str) -> Result<ScopeId, String> {
    id.parse().map_err(|e: iron_document::id::IdParseError| e.to_string())
}

/// Each guest's own colour, round the wheel by the golden angle.
fn color(client: u32) -> [f32; 4] {
    let h = (client as f64 * 137.508).rem_euclid(360.) / 30.;
    let channel = |n: f64| {
        let k = (n + h) % 12.;
        (0.5 - 0.4 * (k - 3.).min(9. - k).clamp(-1., 1.)) as f32
    };
    [channel(0.), channel(8.), channel(4.), 1.]
}

impl Peers {
    fn hear(&mut self, notice: Notice, now: f64) {
        let client = notice.client();
        let Notice::Update { state, .. } = notice else {
            return self.lose(client);
        };
        let mut selection: Vec<NodeId> = Vec::new();
        for id in state.selection.iter().filter_map(|id| id.parse().ok()) {
            if !selection.contains(&id) {
                selection.push(id);
            }
        }
        let view = state.view.and_then(|v| Some((v.composition.parse().ok()?, Point::new(v.x, v.y), v.zoom)));
        let old = self.all.remove(&client);
        let page = |v: Option<(NodeId, Point, f64)>| v.map(|v| v.0);
        let from = old.filter(|p| page(p.view) == page(view)).and_then(|p| p.cursor);
        let cursor = state.cursor.map(|p| Point::new(p.x, p.y)).map(|to| (from.map_or(to, |c| c.0), to));
        self.all.insert(client, Peer { selection, view, cursor, heard: now });
    }
    fn lose(&mut self, client: u32) {
        self.all.remove(&client);
        if self.following.as_ref().is_some_and(|f| f.0 == client) {
            self.following = None;
        }
    }
    /// Move the cursors on. Whether one has further to go.
    fn glide(&mut self, now: f64) -> bool {
        let step = 1. - (-(now - self.glided).clamp(0., 100.) / GLIDE_MS).exp();
        self.glided = now;
        let mut moving = false;
        for p in self.all.values_mut() {
            let zoom = p.view.map_or(1., |v| v.2);
            if let Some((at, to)) = p.cursor.as_mut().filter(|c| c.0 != c.1) {
                *at = at.lerp(*to, step);
                if at.distance(*to) * zoom.max(1.) < 0.25 {
                    *at = *to;
                }
                moving = true;
            }
        }
        moving
    }
}

/// A view others see and can follow: a 2D page of the document.
fn shared(doc: &Store, v: &View) -> bool {
    v.plane.is_none() && !v.page.is_session() && composition::dims(doc.tree(), v.page) == Some(Dims::Two)
}
fn middle(v: &View) -> Point {
    Point::new(v.rect[2] as f64 / 2., v.rect[3] as f64 / 2.)
}

impl Editor {
    pub(crate) fn room_open(&mut self, request: Json) -> Result<(Store, Live, Json), String> {
        let Open { id, body, frames, previous, version, after, outbox, viewer } =
            serde_json::from_value(request).map_err(|e| e.to_string())?;
        let id = scope(&id)?;
        let mut session = iron_sync::Session::new();
        for frame in frames {
            let message = serde_json::from_str(&frame).map_err(|_| "invalid room frame")?;
            session.receive(message).map_err(|e| format!("{e:?}"))?;
        }
        let (replica, mut store, recovered) = iron_sync::Room::open(session, id, &body, after, &outbox)
            .map_err(|_| "room recovery failed; local outbox retained")?;
        if viewer {
            store.set_viewing();
        }
        let previous = previous.as_deref().map(scope).transpose()?;
        if self.doc.active_gesture().is_some()
            || self.doc.scope() != previous
            || self.doc.authored().version().0 != version
        {
            return Err("document changed during room open".into());
        }
        let reply = json!({"client":replica.client(),"version":replica.version(),"local":store.authored().version().0,
                "after":replica.after(),"outbox":replica.outbox(),"pending":replica.pending_len(),
            "pushes":recovered.push.into_iter().collect::<Vec<_>>(),"rejected":recovered.rejected.len()});
        Ok((store, Live { scope: id, replica, peers: Peers::default() }, reply))
    }

    /// The room of this scope and connection, or an error for a late caller.
    fn live(&mut self, id: &str, client: u32) -> Result<&mut Live, String> {
        let id = scope(id)?;
        let live = self.room.as_mut().filter(|r| r.scope == id && r.replica.client() == client);
        live.ok_or_else(|| "room replaced".into())
    }
    pub(crate) fn is_live(&mut self, id: &str, client: u32) -> Result<(), String> {
        self.live(id, client).map(|_| ())
    }

    pub(crate) fn room_exchange(&mut self, id: &str, client: u32, mut frames: Vec<String>) -> Result<Json, String> {
        let live = self.live(id, client)?;
        let now = now_ms();
        let mut met = false;
        frames.retain(|frame| {
            let presence = iron_sync::ServerMsgKind::parse(frame).is_ok_and(|kind| kind.is_presence());
            if let Some(notice) = presence.then(|| iron_sync::decode_peer_presence_for(frame, client).ok().flatten()).flatten() {
                live.peers.hear(notice, now);
                met = true;
            }
            !presence
        });
        self.changed |= met;
        let (live, doc) = (self.room.as_mut().unwrap(), &mut self.doc);
        if doc.scope() != Some(live.scope) {
            return Err("document replaced".into());
        }
        // Tried again when the gesture ends (`scopeReady`).
        if doc.active_gesture().is_some() {
            return Ok(json!({"deferred":true}));
        }
        let (after, before) = (live.replica.after(), doc.authored().version());
        let receipt = match live.replica.exchange(doc, &frames) {
            Ok(receipt) => receipt,
            Err(iron_sync::RoomError::Reload { after, outbox, .. }) => {
                self.changed = true;
                return Ok(json!({"reload":true,"after":after,"outbox":outbox,"local":self.doc.authored().version().0}));
            }
            Err(_) => {
                doc.freeze_writes();
                self.changed = true;
                return Err("room log unavailable".into());
            }
        };
        let local = doc.authored().version();
        let mut reply = json!({"local":local.0,"version":live.replica.version(),"after":live.replica.after(),
            "pending":live.replica.pending_len(),"pushes":receipt.push.iter().collect::<Vec<_>>(),
            "rejected":receipt.rejected.len()});
        if live.replica.after() != after || receipt.push.is_some() {
            reply["outbox"] = live.replica.outbox().into();
        }
        if local != before {
            self.selection.retain(|&id| self.doc.tree().is_live(id));
            self.changed = true;
        }
        Ok(reply)
    }

    /// Keep a view on what `client` looks at. 0 stops.
    pub(crate) fn follow_peer(&mut self, client: u32) -> Json {
        let Some(live) = &mut self.room else {
            return json!({"ok":false,"error":"no shared scope"});
        };
        live.peers.following = live.peers.all.contains_key(&client).then_some((client, None));
        self.changed = true;
        json!({"ok":true})
    }
    /// Whether someone was being followed.
    pub(crate) fn stop_following(&mut self) -> bool {
        let stopped = self.room.as_mut().is_some_and(|r| r.peers.following.take().is_some());
        self.changed |= stopped;
        stopped
    }
    pub(crate) fn clear_peers(&mut self, id: &str, client: u32) {
        if let Ok(live) = self.live(id, client) {
            let announced = std::mem::take(&mut live.peers.announced);
            live.peers = Peers { announced, ..Default::default() };
            self.changed = true;
        }
    }

    /// Before a frame is drawn: carry the followed view, and glide cursors.
    pub(crate) fn meet_peers(&mut self) {
        let Some(live) = &mut self.room else { return };
        let (peers, now) = (&mut live.peers, now_ms());
        let gone: Vec<_> = peers.all.iter().filter(|(_, p)| now - p.heard > SILENT_MS).map(|(&c, _)| c).collect();
        self.changed |= peers.glide(now) || !gone.is_empty();
        gone.into_iter().for_each(|c| peers.lose(c));
        let pointed = self.views.iter().find(|v| v.contains(self.pointer) && shared(&self.doc, v));
        if let Some(v) = pointed {
            peers.last = Some(v.id.clone());
        }
        let Some((client, left)) = &mut peers.following else { return };
        // Someone who moves the view themselves has stopped following.
        if let Some((id, m)) = left
            && self.views.iter().any(|v| v.id == *id && v.transform != *m)
        {
            peers.following = None;
            self.changed = true;
            return;
        }
        let Some((page, at, zoom)) = peers.all.get(client).and_then(|p| p.view) else { return };
        let choices = [left.as_ref().map(|l| l.0.clone()), peers.last.clone(), Some("viewer".into())];
        let on = |v: &View| v.page == page && shared(&self.doc, v);
        let named = choices.iter().flatten().find_map(|id| self.views.iter().position(|v| v.id == *id && on(v)));
        let Some(i) = named.or_else(|| self.views.iter().position(on)) else {
            *left = None;
            return;
        };
        let v = &mut self.views[i];
        let scale = zoom.clamp(0.05, 64.) * v.dpr;
        let now = v.transform * at;
        // Two who follow each other must not push each other along.
        let off = (v.transform.as_coeffs()[0] / scale - 1.).abs() > 1e-3 || now.distance(middle(v)) > 0.5 * v.dpr;
        if off {
            let by = middle(v).to_vec2() - at.to_vec2() * scale;
            v.transform = Affine::translate(by.round()) * Affine::scale(scale);
            v.rest = Default::default();
            v.fit = crate::editor::Fit::No;
            self.changed = true;
            self.hover_dirty = true;
        }
        *left = Some((v.id.clone(), v.transform));
    }

    /// After a frame: tell the page who is here, and the others where we are.
    pub(crate) fn report(&mut self) {
        let Some(live) = &mut self.room else { return };
        let peers = &mut live.peers;
        let roster = (peers.all.keys().copied().collect::<Vec<_>>(), peers.following.as_ref().map(|f| f.0));
        if roster != peers.announced {
            self.host.emit(json!({"ty":"peers","clients":roster.0,"following":roster.1}));
            peers.announced = roster;
        }
        let tree = self.doc.tree();
        let selected = self.selection.iter().filter(|id| tree.is_live(**id) && !id.is_session());
        let selection = selected.take(PRESENCE_MAX_SELECTION).map(ToString::to_string).collect();
        let find = |id: &str| self.views.iter().find(|v| v.id == id && shared(&self.doc, v));
        let view = peers.last.as_deref().and_then(find).or_else(|| find("viewer"));
        let view = view.or_else(|| self.views.iter().find(|v| shared(&self.doc, v)));
        let state = PresenceState {
            selection,
            view: view.map(|v| {
                let at = v.transform.inverse() * middle(v);
                PresenceView { composition: v.page.to_string(), x: at.x, y: at.y, zoom: v.transform.as_coeffs()[0] / v.dpr }
            }),
            cursor: view.filter(|v| v.contains(self.pointer)).map(|v| {
                let at = v.world(self.pointer);
                PresencePoint { x: at.x, y: at.y }
            }),
        };
        peers.waiting = peers.sent.as_ref() != Some(&state);
        let now = now_ms();
        if !peers.waiting || now - peers.reported < REPORT_MS {
            return;
        }
        if let Ok(frame) = iron_sync::encode_local_presence(&state) {
            self.host.emit(json!({"ty":"presence","frame":frame}));
        }
        (peers.sent, peers.reported, peers.waiting) = (Some(state), now, false);
    }
    /// Whether there is more to say than was sent.
    pub(crate) fn report_due(&self) -> bool {
        self.room.as_ref().is_some_and(|r| r.peers.waiting)
    }

    /// The others in this view: what they selected, their cursors, and a frame
    /// round it while it follows one.
    pub(crate) fn peer_marks(&self, v: &View, out: &mut Vec<Mark>) {
        let Some(peers) = self.room.as_ref().map(|r| &r.peers).filter(|p| !p.all.is_empty()) else { return };
        let k = v.dpr;
        for (&client, peer) in &peers.all {
            for &id in &peer.selection {
                let place = select::placed(&self.doc, id, v.page).zip(select::own(&self.doc, &self.boxes, id));
                if let Some((m, r)) = place {
                    out.push(wiring::drawn(v.transform * m * r.to_path(0.1), 1.5 * k, color(client), false));
                }
            }
        }
        for (&client, peer) in &peers.all {
            if let Some((at, _)) = peer.cursor.filter(|_| peer.view.is_some_and(|p| p.0 == v.page)) {
                cursor(out, v.transform * at, client, k);
            }
        }
        if let Some((client, Some((id, _)))) = &peers.following
            && *id == v.id
        {
            let all = Rect::new(0., 0., v.rect[2] as f64, v.rect[3] as f64);
            out.push(wiring::drawn(all.inset(-k), 2. * k, color(*client), false));
        }
    }
}

/// An arrow with its tip at `at`, and whose it is.
fn cursor(out: &mut Vec<Mark>, at: Point, client: u32, k: f64) {
    let mut arrow = BezPath::new();
    arrow.move_to(at);
    for (x, y) in [(4.5, 15.5), (7.5, 10.), (13.5, 8.5)] {
        arrow.line_to(at + kurbo::Vec2::new(x, y) * k);
    }
    arrow.close_path();
    out.push(wiring::drawn(arrow.clone(), 1.5 * k, wiring::WHITE, false));
    out.push(wiring::filled(arrow, color(client)));
    let (name, w) = wiring::words(&format!("Guest {client}"), 11. * k);
    let pill = Rect::from_origin_size(at + kurbo::Vec2::new(11., 12.) * k, (w + 10. * k, 17. * k));
    out.push(wiring::filled(RoundedRect::from_rect(pill, 4. * k), color(client)));
    out.push(wiring::filled(Affine::translate((pill.x0 + 5. * k, pill.y0 + 2. * k)) * name, wiring::WHITE));
}
