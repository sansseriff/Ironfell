//! Shared engine operations. Hosts decode arguments and borrow the engine only
//! on its owner thread; neither wasm pointers nor transport types enter here.
use iron_document::Tree;
use crate::{ActivityControl, WorkerApp};
use crate::panels::{PanelRect, Panels};
use bevy::prelude::*;
use bevy::input::{ButtonState, keyboard::{Key, KeyCode as BevyKeyCode, KeyboardInput}, mouse::{MouseButton, MouseButtonInput, MouseScrollUnit, MouseWheel}};
use bevy::window::CursorMoved;

/// A replacement host session keeps authored state but loses its old viewports
/// and input ownership. Cancellation still runs through the ordinary tool system.
/// The views the host session has open (a native host shows its surface
/// once the page's views have drawn).
pub fn panel_count(app: &WorkerApp) -> usize {
    app.world().get_resource::<Panels>().map_or(0, |panels| panels.iter().count())
}

pub fn reset_host_session(app: &mut WorkerApp) {
    if let Some(mut changes) = app.world_mut().get_resource_mut::<crate::document_bridge::ui::UiChanges>() { changes.reset_reader(); }
    if let Some(mut interests) = app.world_mut().get_resource_mut::<crate::document_bridge::ui::UiInterests>() { *interests = Default::default(); }
    let panels = app.world().resource::<Panels>().iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
    for id in panels { despawn_panel(app, id); }
    tool_key(app, "escape".into(), 0);
    left_bt_up(app);
    middle_bt(app, false);
    set_modifiers(app, 0);
    app.world_mut().resource_mut::<ButtonInput<BevyKeyCode>>().release_all();
    app.world().resource::<crate::host_events::HostEvents>().drain();
}

pub fn set_panel_viewport(app: &mut WorkerApp, id: String, kind: String, composition: String, x: f32, y: f32, w: f32, h: f32) {
    let Some(mut panels) = app.world_mut().get_resource_mut::<Panels>() else {
        return;
    };
    panels.upsert(&id, &kind, &composition, PanelRect { x, y, w, h });

    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

pub fn despawn_panel(app: &mut WorkerApp, id: String) {
    let Some(mut panels) = app.world_mut().get_resource_mut::<Panels>() else {
        return;
    };
    panels.remove(&id);

    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

pub fn mouse_move(app: &mut WorkerApp, x: f32, y: f32) {
    // 提前将逻辑像转换成物理像素
    let position = app.to_physical_size(x, y);
    let cursor_move = CursorMoved {
        window: app.window,
        position,
        delta: None,
    };
    app.world_mut().write_message(cursor_move);

    let mut active_info = app
        .world_mut()
        .get_resource_mut::<ActivityControl>()
        .unwrap();
    active_info.remaining_frames = 10;
}

pub fn mouse_wheel(app: &mut WorkerApp, delta_x: f32, delta_y: f32, delta_mode: u32) {

    let unit = match delta_mode {
        0 => MouseScrollUnit::Pixel, // DOM_DELTA_PIXEL
        1 => MouseScrollUnit::Line,  // DOM_DELTA_LINE
        2 => MouseScrollUnit::Line,  // DOM_DELTA_PAGE (treat as lines for simplicity)
        _ => MouseScrollUnit::Line,
    };

    let event = MouseWheel {
        // This event is read by Bevy's accumulate_mouse_scroll_system
        unit,
        x: delta_x,
        y: delta_y,
        window: app.window,
        // bevy 0.19 added a touch phase. Per its own docs, a mouse is always Moved.
        phase: bevy::input::touch::TouchPhase::Moved,
    };
    app.world_mut().write_message(event);

    let mut active_info = app
        .world_mut()
        .get_resource_mut::<ActivityControl>()
        .unwrap();
    active_info.remaining_frames = 10;
}

pub fn set_dark_mode(app: &mut WorkerApp, dark: bool) {
    let colour = if dark { crate::bevy_app::CANVAS_DARK } else { crate::bevy_app::CANVAS_LIGHT };
    app.world_mut().insert_resource(ClearColor(colour));
    // Tokens switch now, not next frame, so a read after this message (a
    // preview's `settled`) already sees the models the switch made busy.
    if let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() {
        store.0.set_theme(dark);
    }
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

pub fn set_scale_factor(app: &mut WorkerApp, scale_factor: f32) {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        app.scale_factor = scale_factor;
        app.insert_resource(crate::Dpr(scale_factor as f64));
    }
}

pub fn left_bt_down(app: &mut WorkerApp) {
    let event = MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
        window: app.window,
    };
    app.world_mut().write_message(event);
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

pub fn left_bt_down_at(app: &mut WorkerApp, x: f32, y: f32) {
    let position = app.to_physical_size(x, y);
    if let Some(mut press) = app.world_mut().get_resource_mut::<crate::bevy_app::PressPosition>() {
        press.0 = Some(position);
    }
    left_bt_down(app);
}

pub fn left_bt_up(app: &mut WorkerApp) {
    // Only the event crosses here. Drag end is decided by the interaction
    // systems from this event, which is what lets the release commit the
    // drag as a transaction (document_bridge); clearing `DragState` from the
    // FFI pre-empted that.
    let event = MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Released,
        window: app.window,
    };
    app.world_mut().write_message(event);

    // If you need to modify active_info again, get it again
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

pub fn middle_bt(app: &mut WorkerApp, down: bool) {
    let state = if down { ButtonState::Pressed } else { ButtonState::Released };
    let window = app.window;
    app.world_mut().write_message(MouseButtonInput { button: MouseButton::Middle, state, window });
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

pub fn set_auto_animation(app: &mut WorkerApp, needs_animate: u32) {
    let mut active_info = app
        .world_mut()
        .get_resource_mut::<ActivityControl>()
        .unwrap();
    active_info.auto_animate = needs_animate > 0;
}

fn map_key_str_to_bevy_key(key_str: &str) -> Option<(BevyKeyCode, Key)> {
    // This is a simplified mapping. A more comprehensive one might be needed.
    // The `Key` (logical key) part can be more complex depending on desired behavior.
    match key_str.to_lowercase().as_str() {
        "w" => Some((BevyKeyCode::KeyW, Key::Character("w".into()))),
        "a" => Some((BevyKeyCode::KeyA, Key::Character("a".into()))),
        "s" => Some((BevyKeyCode::KeyS, Key::Character("s".into()))),
        "d" => Some((BevyKeyCode::KeyD, Key::Character("d".into()))),
        "g" => Some((BevyKeyCode::KeyG, Key::Character("g".into()))),
        "f" => Some((BevyKeyCode::KeyF, Key::Character("f".into()))),
        " " | "space" => Some((BevyKeyCode::Space, Key::Space)),
        "shift" | "shiftleft" => Some((BevyKeyCode::ShiftLeft, Key::Shift)), // Assuming ShiftLeft
        "control" | "controlleft" => Some((BevyKeyCode::ControlLeft, Key::Control)), // Assuming ControlLeft
        // Add more mappings as needed
        _ => None,
    }
}

pub fn document_save(app: &mut WorkerApp) -> String {
    // Hidden pages' clusters are solved before a save (`EN-18` step 5).
    app.world_mut()
        .get_resource_mut::<crate::document_bridge::DocumentStore>()
        .map(|mut s| {
            s.0.solve_resting();
            s.0.save()
        })
        .unwrap_or_default()
}

pub fn document_load(app: &mut WorkerApp, text: String) -> Result<(), String> {
    let store = iron_document::Store::load(&text).map_err(|e| String::from(&e.to_string()))?;
    install(app, store)
}

/// Queue `store` to replace the current one at the next sync.
fn install(app: &mut WorkerApp, store: iron_document::Store) -> Result<(), String> {
    app.world_mut().remove_resource::<LiveRoom>();
    app.world_mut().remove_resource::<crate::bevy_app::select::peers::PeerPresence>();
    let mut load = app
        .world_mut()
        .get_resource_mut::<crate::document_bridge::PendingLoad>()
        .ok_or_else(|| String::from("document bridge not installed"))?;
    load.0 = Some(store);
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    Ok(())
}

#[derive(bevy::prelude::Resource)]
struct LiveRoom {
    scope: iron_document::ScopeId,
    replica: iron_sync::Room,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomOpen {
    id: String,
    body: String,
    frames: Vec<String>,
    previous: Option<String>,
    version: u64,
    after: u64,
    outbox: String,
}

pub fn scope_info(app: &mut WorkerApp) -> String {
    let store = &app.world().resource::<crate::document_bridge::DocumentStore>().0;
    serde_json::json!({
        "schema": iron_document::serial::SCHEMA,
        "scope": store.scope().map(|id| id.to_string()),
        "version": store.authored().version().0,
        "frozen": store.writes_frozen(),
        "busy": store.active_gesture().is_some() || app.world().resource::<crate::document_bridge::PendingLoad>().0.is_some()
    }).to_string()
}

pub fn room_open(app: &mut WorkerApp, request: RoomOpen) -> Result<String, String> {
    let RoomOpen { id, body, frames, previous, version, after, outbox } = request;
    let scope = scope_id(&id)?;
    let mut session = iron_sync::Session::new();
    for frame in frames {
        session.receive(serde_json::from_str(&frame).map_err(|_| "invalid room frame")?).map_err(|error| format!("{error:?}"))?;
    }
    let (replica, store, recovered) = iron_sync::Room::open(session, scope, &body, after, &outbox)
        .map_err(|_| "room recovery failed; local outbox retained")?;
    let current = &app.world().resource::<crate::document_bridge::DocumentStore>().0;
    if current.active_gesture().is_some() || current.scope() != previous.as_deref().map(scope_id).transpose()? || current.authored().version().0 != version
        || app.world().resource::<crate::document_bridge::PendingLoad>().0.is_some() {
        return Err("document changed during room open".into());
    }
    let receipt = serde_json::json!({"client":replica.client(),"version":replica.version(),
        "local":store.authored().version().0, "after":replica.after(), "outbox":replica.outbox(),
        "pending":replica.pending_len(), "pushes":recovered.push.into_iter().collect::<Vec<_>>(),
        "rejected":recovered.rejected.len()});
    install(app, store)?;
    app.world_mut().insert_resource(LiveRoom { scope, replica });
    app.world_mut().init_resource::<crate::bevy_app::select::peers::PeerPresence>();
    Ok(receipt.to_string())
}

pub fn room_exchange(app: &mut WorkerApp, id: String, client: u32, frames: Vec<String>) -> Result<String, String> {
    let world = app.world_mut();
    let scope = scope_id(&id)?;
    if !world.get_resource::<LiveRoom>().is_some_and(|room| room.scope == scope && room.replica.client() == client) {
        return Err("room replaced".into());
    }
    let mut frames = frames;
    frames.retain(|frame| {
        if !iron_sync::ServerMsgKind::parse(frame).is_ok_and(|kind| kind.is_presence()) { return true; }
        if let Ok(Some(peer)) = iron_sync::decode_peer_presence_for(frame, client) {
            crate::bevy_app::select::peers::receive(world, peer);
        }
        false
    });
    let store = &world.resource::<crate::document_bridge::DocumentStore>().0;
    if store.scope() != Some(scope) || world.resource::<crate::document_bridge::PendingLoad>().0.is_some() {
        return Err("document replaced".into());
    }
    if store.active_gesture().is_some() {
        world.resource_mut::<crate::document_bridge::ui::UiChanges>().waiting = true;
        return Ok(r#"{"deferred":true}"#.into());
    }
    world.resource_scope(|world, mut room: Mut<LiveRoom>| {
        let store = &mut world.resource_mut::<crate::document_bridge::DocumentStore>().0;
        let previous_after = room.replica.after();
        let before = store.authored().version();
        let receipt = match room.replica.exchange(store, &frames) {
            Ok(receipt) => receipt,
            Err(iron_sync::RoomError::Reload { after, outbox, .. }) => {
                return Ok(serde_json::json!({"reload":true, "after":after, "outbox":outbox,
                    "local":store.authored().version().0}).to_string());
            }
            Err(_) => {
                store.freeze_writes();
                return Err("room log unavailable".into());
            }
        };
        let local = store.authored().version();
        let after = room.replica.after();
        let mut reply = serde_json::json!({"local":local.0, "version":room.replica.version(),
            "after":after, "pending":room.replica.pending_len(), "pushes":receipt.push.iter().collect::<Vec<_>>(),
            "rejected":receipt.rejected.len()});
        if after != previous_after || receipt.push.is_some() {
            reply["outbox"] = room.replica.outbox().into();
        }
        if local != before {
            world.resource_mut::<ActivityControl>().remaining_frames = 10;
        }
        Ok(reply.to_string())
    })
}

/// Revoke authoring before releasing the browser lock. Room callbacks
/// additionally identify the replica so a late failure cannot fence its successor.
pub fn scope_freeze(app: &mut WorkerApp, id: String, client: Option<u32>) -> Result<String, String> {
    let world = app.world_mut();
    let scope = scope_id(&id)?;
    if let Some(client) = client
        && !world.get_resource::<LiveRoom>().is_some_and(|r| r.scope == scope && r.replica.client() == client)
    {
        return Err("room replaced".into());
    }
    let freeze = |store: &mut iron_document::Store| {
        if store.scope() != Some(scope) { return Err("document replaced".into()); }
        store.freeze_writes();
        Ok(r#"{"frozen":true}"#.into())
    };
    if let Some(store) = world.resource_mut::<crate::document_bridge::PendingLoad>().0.as_mut() {
        freeze(store)
    } else {
        freeze(&mut world.resource_mut::<crate::document_bridge::DocumentStore>().0)
    }
}

fn scope_id(id: &str) -> Result<iron_document::ScopeId, String> {
    id.parse().map_err(|e: iron_document::id::IdParseError| e.to_string())
}

/// Open a scope (plans/specs/scopes.md §4.3): load its snapshot, replay the
/// logged transactions newer than it in order, name it `id`, and start with
/// empty history. A transaction that fails stops the replay and keeps what
/// loaded; the reply says where, so the host can set the rest aside.
/// `{"version", "replayed", "skipped", "failed": null | {"index", "message"}}`,
/// `index` counting `log` lines.
pub fn scope_open(app: &mut WorkerApp, id: String, snapshot: String, log: Vec<String>, read_only: bool) -> Result<String, String> {
    let id = scope_id(&id)?;
    let mut store = iron_document::Store::load(&snapshot).map_err(|e| e.to_string())?;
    let (mut replayed, mut skipped, mut failed) = (0usize, 0usize, serde_json::Value::Null);
    for (index, line) in log.iter().enumerate() {
        let tx: iron_document::Transaction = match serde_json::from_str(line) {
            Ok(t) => t,
            Err(e) => {
                failed = serde_json::json!({"index": index, "message": format!("unreadable: {e}")});
                break;
            }
        };
        let current = store.authored().version();
        if tx.version <= current {
            skipped += 1;
            continue;
        }
        if tx.version != current.next() {
            failed = serde_json::json!({"index": index, "message": format!("version {} follows {}", tx.version.0, current.0)});
            break;
        }
        if let Err(errors) = store.replay(&tx) {
            let message = errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
            failed = serde_json::json!({"index": index, "message": message});
            break;
        }
        replayed += 1;
    }
    store.clear_history();
    if read_only { store.freeze_writes(); }
    store.set_scope(Some(id));
    let version = store.authored().version().0;
    install(app, store)?;
    Ok(serde_json::json!({"version": version, "replayed": replayed, "skipped": skipped, "failed": failed}).to_string())
}

/// A new scope's starting document (the scope menu's New, scopes.md §6), as
/// snapshot text, built in a fresh store so the open document is untouched:
/// `"empty"` holds a `main` 2D composition, a library and a model; `"demo"`
/// is the demo scene with the contexts showcase. `{"snapshot"}`.
pub fn scope_template(_app: &mut WorkerApp, kind: String) -> Result<String, String> {
    let snapshot = crate::document_bridge::template_snapshot(&kind)?;
    Ok(serde_json::json!({"snapshot": snapshot}).to_string())
}

/// Name the current document's scope (`""`: none), as creating a scope from
/// what is open does. Applies to a load still waiting for the next sync,
/// if there is one, since that is what will be open.
pub fn scope_assign(app: &mut WorkerApp, id: String) -> Result<String, String> {
    let scope = if id.is_empty() { None } else { Some(scope_id(&id)?) };
    let reply = serde_json::json!({"scope": scope.map(|s| s.to_string())}).to_string();
    let world = app.world_mut();
    if let Some(mut load) = world.get_resource_mut::<crate::document_bridge::PendingLoad>()
        && let Some(store) = load.0.as_mut()
    {
        store.set_scope(scope);
        return Ok(reply);
    }
    let mut store = world
        .get_resource_mut::<crate::document_bridge::DocumentStore>()
        .ok_or_else(|| String::from("document bridge not installed"))?;
    store.0.set_scope(scope);
    if let Some(mut origin) = world.get_resource_mut::<crate::document_bridge::DocumentOrigin>() {
        *origin = crate::document_bridge::DocumentOrigin::for_scope(scope);
    }
    Ok(reply)
}

/// The durable log's feed (scopes.md §4.2): the open scope's committed
/// transactions after `since`, one JSON line each.
/// `{"scope", "version", "pending", "gap", "ndjson", "count"}`. `pending`: a
/// load has not yet been installed, so ask again after `documentChanged`.
/// `gap`: the history horizon dropped some, so write a snapshot instead.
pub fn scope_log(app: &mut WorkerApp, since: u64) -> Result<String, String> {
    let world = app.world();
    if world
        .get_resource::<crate::document_bridge::PendingLoad>()
        .is_some_and(|l| l.0.is_some())
    {
        app.world_mut().resource_mut::<crate::document_bridge::ui::UiChanges>().waiting = true;
        return Ok(serde_json::json!({"pending": true}).to_string());
    }
    let store = &world
        .get_resource::<crate::document_bridge::DocumentStore>()
        .ok_or_else(|| String::from("document bridge not installed"))?
        .0;
    let scope = store.scope().map(|s| s.to_string());
    let version = store.authored().version().0;
    let (gap, ndjson, count) = match store.log_since(iron_document::Version(since)) {
        None => (true, String::new(), 0),
        Some(txs) => {
            let mut out = String::new();
            for t in &txs {
                out.push_str(&serde_json::to_string(t).map_err(|e| e.to_string())?);
                out.push('\n');
            }
            (false, out, txs.len())
        }
    };
    Ok(serde_json::json!({"pending": false, "scope": scope, "version": version, "gap": gap, "ndjson": ndjson, "count": count}).to_string())
}

/// Every node id a command's arguments name (`#…`), at any depth: what it
/// acts on. Other strings (a table cell, a state's name) are not ids.
fn named_nodes(args: &serde_json::Value) -> Vec<iron_document::NodeId> {
    match args {
        serde_json::Value::String(s) if s.starts_with('#') => s.parse().into_iter().collect(),
        serde_json::Value::String(_) => Vec::new(),
        serde_json::Value::Array(xs) => xs.iter().flat_map(named_nodes).collect(),
        serde_json::Value::Object(m) => m.values().flat_map(named_nodes).collect(),
        _ => Vec::new(),
    }
}

pub fn document_view(app: &mut WorkerApp, query_json: String) -> Result<String, String> {
    let query: iron_document::ViewQuery = serde_json::from_str(&query_json).map_err(|e| e.to_string())?;
    let mut store = app
        .world_mut()
        .get_resource_mut::<crate::document_bridge::DocumentStore>()
        .ok_or_else(|| String::from("document bridge not installed"))?;
    // The agent reads to write back: what it sees of a hidden composition
    // is current (reactive-engine.md §8.9). Only the pages it covers are
    // brought up to date (`EN-9`).
    store.0.view_current(&query).map_err(|e| e.to_string())
}

pub fn document_apply(app: &mut WorkerApp, transaction_json: String, expect_version: u32, instance: String) -> String {
    if let Err(reply) = check_instance(app, &instance) {
        return reply;
    }
    let input: iron_document::TransactionInput = match serde_json::from_str(&transaction_json) {
        Ok(t) => t,
        Err(e) => {
            return serde_json::json!({"ok": false, "errors": [{"op": null, "kind": "parse", "message": e.to_string()}]})
                .to_string();
        }
    };
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "errors": [{"op": null, "kind": "no_store", "message": "document bridge not installed"}]}).to_string();
    };
    let current = store.0.authored().version().0 as u32;
    if expect_version != 0 && expect_version != current {
        return serde_json::json!({
            "ok": false,
            "version": current,
            "errors": [{"op": null, "kind": "stale", "message": format!("expected version {expect_version}, document is at {current}; re-read before retrying")}]
        })
        .to_string();
    }
    let result = match store.0.apply(input) {
        Ok(applied) => match applied.solver {
            // Causes, not effects (CS §9.2): which clusters re-solved, which
            // nodes moved, and any requested value the solver did not honour.
            Some(solver) => serde_json::json!({"ok": true, "version": applied.version.0, "solver": solver}),
            None => serde_json::json!({"ok": true, "version": applied.version.0}),
        },
        Err(errors) => serde_json::json!({"ok": false, "version": current, "errors": errors}),
    };
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    result.to_string()
}

pub fn document_build_info(_app: &mut WorkerApp) -> String {
    let (profile, opt, simd, fast) = crate::document_bridge::stats::build_profile();
    serde_json::json!({
        "profile": profile,
        "opt": opt,
        "simd": simd,
        "fast": fast,
        "gfx": crate::host_services::graphics_backend(),
    })
    .to_string()
}

/// Settings → Developer → Problems: what is wrong in the document, by cause
/// (`Store::problem_causes`), each with the node to select, its name, the
/// composition it is in, and the nodes failing because of it. Computed now,
/// on request; the `problems` event says when to ask again.
pub fn document_problems(app: &mut WorkerApp) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "causes": []}).to_string();
    };
    let doc = store.0.tree();
    let name = |n: iron_document::NodeId| doc.get::<iron_document::facet::Name>(n).and_then(|x| x.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
    let causes: Vec<serde_json::Value> = store
        .0
        .problem_causes()
        .iter()
        .map(|c| {
            let (comp, select) = crate::document_bridge::problems::seen_at(doc, c.shown);
            serde_json::json!({
                "kind": c.kind,
                "node": c.node.to_string(),
                "shown": c.shown.to_string(),
                "select": select.to_string(),
                "name": name(c.shown),
                "type": doc.live(c.shown).map(|n| n.ty.name()),
                "composition": comp.map(|c| c.to_string()),
                "composition_name": comp.and_then(name),
                "leaf": c.leaf,
                "message": c.message,
                "readers": c.readers.len(),
                "reader_nodes": c.readers.iter().take(50).map(|r| r.to_string()).collect::<Vec<_>>(),
                "line": crate::document_bridge::problems::describe(c),
            })
        })
        .collect();
    serde_json::json!({"ok": true, "causes": causes}).to_string()
}

/// Settings → Developer → Log: the engine's warnings and errors after `since`
/// (a line's `seq`; 0 for every line kept), `engine_log::read`.
pub fn engine_log(_app: &mut WorkerApp, since: u64) -> String {
    crate::engine_log::read(since).to_string()
}

/// Forget the engine log's lines (the Log's Clear).
pub fn engine_log_clear(_app: &mut WorkerApp) -> String {
    crate::engine_log::clear();
    serde_json::json!({"ok": true}).to_string()
}

/// The FPS readout's data (a composition view's settings menu, "Show FPS"):
/// every panel's render count so far (`view_rates`; the shell divides two
/// readings' difference by their `t`s), the app's tick rate, and what draws.
pub fn document_frame_stats(app: &mut WorkerApp) -> String {
    use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
    let world = app.world_mut();
    let t = world.get_resource::<Time<Real>>().map_or(0.0, |t| t.elapsed_secs_f64());
    let tick = world.get_resource::<DiagnosticsStore>().and_then(|d| d.get(&FrameTimeDiagnosticsPlugin::FPS)).and_then(|d| d.smoothed());
    let canvas = world.query_filtered::<&bevy::window::Window, With<bevy::window::PrimaryWindow>>().iter(world).next().map(|w| [w.physical_size().x, w.physical_size().y]);
    let panel_of: Vec<(Entity, String)> = world.query::<(Entity, &crate::document_bridge::render::DocumentPanelLayer)>().iter(world).map(|(e, l)| (e, l.panel.clone())).collect();
    let (profile, opt, simd, fast) = crate::document_bridge::stats::build_profile();
    serde_json::json!({
        "t": t,
        "views": crate::view_rates::counts(&panel_of),
        "tick_fps": tick,
        "canvas": canvas,
        "build": {"profile": profile, "opt": opt, "simd": simd, "fast": fast, "gfx": crate::host_services::graphics_backend()},
    })
    .to_string()
}

/// The instance-cache benchmark's `meters` composition (`?meters=N`,
/// `__iron.meters(n)`): `n` dial meters, the first driven by a slider.
pub fn document_meters(app: &mut WorkerApp, n: u32) -> String {
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "document bridge not installed"}).to_string();
    };
    let out = crate::document_bridge::stress::meters_scene(&mut store.0, n as usize).unwrap_or_else(|e| serde_json::json!({"ok": false, "error": e}));
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    out.to_string()
}

pub fn document_stress(app: &mut WorkerApp, shapes: u32) -> String {
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "document bridge not installed"}).to_string();
    };
    let (input, ids) = crate::document_bridge::stress::stress_scene(&store.0, shapes as usize);
    let result = match store.0.apply(input) {
        Ok(applied) => serde_json::json!({
            "ok": true,
            "version": applied.version.0,
            "composition": ids.composition.to_string(),
            "slider": ids.slider.to_string(),
            "field": ids.field.to_string(),
            "sample": ids.sample.to_string(),
            "sample_at": [ids.sample_at.0, ids.sample_at.1],
            "nodes": ids.nodes,
            "width": ids.width,
            "height": ids.height,
        }),
        Err(errors) => serde_json::json!({"ok": false, "errors": errors}),
    };
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    result.to_string()
}

/// Object snapping on or off for the select tool (plans/specs/snapping.md),
/// and the guides of the move in progress.
pub fn document_snapping(app: &mut WorkerApp, enabled: bool) -> String {
    let mut tool = app.world_mut().resource_mut::<crate::bevy_app::select::SelectTool>();
    tool.snap_off = !enabled;
    // The current move's guides, `x=…` or `y=…` with their marks' count.
    let guides: Vec<String> = tool.snap_guides().iter().map(|g| format!("{}={} ({})", if g.vertical { "x" } else { "y" }, g.at, g.marks.len())).collect();
    serde_json::json!({"enabled": enabled, "guides": guides}).to_string()
}

pub fn document_spatial(app: &mut WorkerApp, enabled: bool) -> String {
    let mut scene = app.world_mut().resource_mut::<crate::document_bridge::SpatialScene>();
    if scene.enabled != enabled { scene.enabled = enabled; }
    let (enabled, generation, nodes) = (scene.enabled, scene.generation, scene.len());
    let entities = app.world().resource::<crate::document_bridge::NodeMap>().len();
    let live = app.world().resource::<crate::document_bridge::Modes>().live.len();
    let hits = app.world().resource::<crate::PointerHits>();
    let hits = serde_json::json!({
        "overlay": hits.overlay.iter().map(|h| serde_json::json!({
            "chain": h.chain.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "background": h.background, "through_plane": h.through.is_some()
        })).collect::<Vec<_>>(),
        "embed": hits.embed, "embed_chain": hits.embed_chain.iter().map(ToString::to_string).collect::<Vec<_>>()
    });
    let result = serde_json::json!({"enabled": enabled, "generation": generation, "nodes": nodes, "entities": entities, "live": live, "hits": hits});
    if let Some(mut active) = app.world_mut().get_resource_mut::<ActivityControl>() { active.remaining_frames = 10; }
    result.to_string()
}

/// The runtime signal layer (vision 10 §4): registered producers, every
/// published signal with its producer, and conflicts.
pub fn document_signals(app: &mut WorkerApp) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "document bridge not installed"}).to_string();
    };
    let gas = app.world().resource::<crate::document_bridge::gas::GasSim>();
    let producers: Vec<_> = [(iron_document::ProducerId::CLIPS, "clips".to_owned()), (iron_document::ProducerId::NETWORK, "network".to_owned())]
        .into_iter()
        .chain(store.0.producers().map(|(p, n)| (p, n.to_owned())))
        .map(|(p, name)| {
            let running = if name == crate::document_bridge::gas::PRODUCER { Some(gas.running) } else { None };
            serde_json::json!({"id": p.0, "name": name, "running": running, "held": store.0.signals().values().filter(|s| s.producer == p).count()})
        })
        .collect();
    let signals: Vec<_> = store
        .0
        .signals()
        .iter()
        .map(|(leaf, s)| serde_json::json!({"leaf": leaf.to_string(), "value": s.value, "producer": store.0.producer_name(s.producer)}))
        .collect();
    let errors: Vec<_> = store.0.signal_errors().iter().map(|(leaf, e)| serde_json::json!({"leaf": leaf.to_string(), "message": e})).collect();
    let result = serde_json::json!({"ok": true, "producers": producers, "signals": signals, "errors": errors, "gas": {"frames": gas.frames, "pressure": gas.pressure}});
    if let Some(mut active) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active.remaining_frames = 10;
    }
    result.to_string()
}

/// Control a host producer: `freeze` commits what it publishes as one
/// transaction and stops it, `stop` only stops it, `run` starts it again.
pub fn document_producer(app: &mut WorkerApp, name: String, action: String) -> String {
    use crate::document_bridge::gas;
    if name != gas::PRODUCER {
        return serde_json::json!({"ok": false, "error": format!("unknown producer {name:?}; only {:?} exists", gas::PRODUCER)}).to_string();
    }
    let now = app.world().resource::<Time>().elapsed().as_millis() as u64;
    let world = app.world_mut();
    let mut sim = world.resource_mut::<gas::GasSim>();
    let result = match action.as_str() {
        "run" => {
            sim.running = true;
            serde_json::json!({"ok": true, "running": true})
        }
        "stop" => {
            sim.running = false;
            serde_json::json!({"ok": true, "running": false})
        }
        "freeze" => {
            sim.running = false;
            let mut store = world.resource_mut::<crate::document_bridge::DocumentStore>();
            let producer = gas::producer_id(&mut store.0);
            match store.0.freeze(producer, format!("freeze {name}"), iron_document::Actor::Human, now) {
                None => serde_json::json!({"ok": true, "running": false, "frozen": 0}),
                Some(Ok(applied)) => serde_json::json!({"ok": true, "running": false, "frozen": 1, "version": applied.version.0}),
                Some(Err(errors)) => serde_json::json!({"ok": false, "errors": errors}),
            }
        }
        other => serde_json::json!({"ok": false, "error": format!("unknown action {other:?}; use run, stop or freeze")}),
    };
    if let Some(mut active) = world.get_resource_mut::<ActivityControl>() {
        active.remaining_frames = 10;
    }
    result.to_string()
}

/// Turn raster layers on or off (`vector::raster`); off draws every view
/// live. `budget_mb` sets the atlas budget, `0` the default. Returns the
/// raster report.
pub fn document_raster(app: &mut WorkerApp, enabled: bool, budget_mb: u32) -> String {
    crate::vector::raster::set_enabled(enabled, budget_mb as u64);
    if let Some(mut active) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active.remaining_frames = 10;
    }
    crate::vector::raster::report(false).to_string()
}

/// The frame-phase timings, with the raster cache's state and counters
/// under `raster` (`vector::raster::report`).
pub fn document_timings(_app: &mut WorkerApp, reset: bool) -> String {
    let mut out = crate::perf::report(reset);
    out["raster"] = crate::vector::raster::report(reset);
    out.to_string()
}

/// Make a component of the selected pictures (component-model.md §5.5):
/// `ids` is a JSON array of node ids. One transaction.
pub fn document_make_component(app: &mut WorkerApp, ids: String, name: String) -> String {
    let run = || -> Result<serde_json::Value, String> {
        let ids: Vec<String> = serde_json::from_str(&ids).map_err(|e| e.to_string())?;
        let ids = ids.iter().map(|s| s.parse::<iron_document::NodeId>().map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        // A command authors from values: current ones, not stale (§8.9).
        store.0.pull_nodes(&ids);
        let name = if name.trim().is_empty() { "component".to_owned() } else { name };
        let (made, mut input) = store.0.make_component(&ids, &name, iron_document::Actor::Human)?;
        input.ts = crate::host_services::unix_millis();
        let applied = store.0.apply(input).map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
        // What was made is selected, in place of what went into it.
        if let Some(mut sel) = app.world_mut().get_resource_mut::<crate::SelectionState>() {
            sel.selected = vec![made.picture];
        }
        Ok(serde_json::json!({"ok": true, "version": applied.version.0, "entity": made.entity.to_string(), "picture": made.picture.to_string(), "definition": made.definition.to_string()}))
    };
    let result = run();
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// Component authoring from the UI (component-authoring.md): one entry for
/// its verbs, each one transaction. `args` is a JSON object:
///
/// - `add_port {main, x, y, dir?, follow?}`: a port on a main at (x, y) in
///   the main's space;
/// - `add_input {def, name, default?}`: a setting;
/// - `edit_port {spec, patch}`: `author::PortPatch`;
/// - `create-control {ids, x?, y?}`: siblings under a control at the chosen pivot;
/// - `place-pivot {node, x, y}`: relocate a static control without moving its contents;
/// - `connect {a, b}`: two ports, by a line;
/// - `add_empty {parent, x, y}`: an empty in `parent` (a main: its definition).
pub fn document_author(app: &mut WorkerApp, verb: String, args: String) -> String {
    let mut run = || -> Result<serde_json::Value, String> {
        use iron_document::author;
        let a: serde_json::Value = serde_json::from_str(&args).map_err(|e| e.to_string())?;
        let id = |k: &str| -> Result<iron_document::NodeId, String> { a.get(k).and_then(|v| v.as_str()).ok_or_else(|| format!("{k} missing"))?.parse().map_err(|e| format!("{k}: {e}")) };
        let num = |k: &str| a.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let picked_point = app.world().get_resource::<crate::bevy_app::select::PathEdit>().and_then(|e| e.lone_point()).map(|p| p.to_string());
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        // A command authors from values: current ones, not stale (§8.9).
        // The pages of the nodes it names are brought up to date (`EN-9`).
        store.0.pull_nodes(&named_nodes(&a));
        let doc = store.0.tree();
        if verb == "attachment_info" {
            let target = id("target")?;
            let main = target.path()[0];
            let template = iron_document::expand::main_template(doc, main).ok_or("Select a main component or one of its parts")?;
            let name = |n| doc.get::<iron_document::facet::Name>(n).and_then(|v| v.text.constant()).and_then(|v| v.as_str()).unwrap_or("").to_owned();
            let shown = |n| iron_document::NodeId::expanded(main, n).unwrap().to_string();
            let controls: Vec<_> = doc.descendants(template).into_iter().filter(|&n| !n.is_expanded() && doc.live(n).is_some_and(|v| v.ty.name() == "empty")).map(|n| serde_json::json!({"id": shown(n), "name": name(n), "port": doc.get::<iron_document::facet::Anchor>(n).is_some()})).collect();
            let paths: Vec<_> = doc.descendants(template).into_iter().filter(|&n| !n.is_expanded() && doc.live(n).is_some_and(|v| v.ty.name() == "path")).map(|n| {
                let points: Vec<_> = iron_document::contour::contours(&store.0, n).into_iter().flat_map(|c| c.points).enumerate().map(|(i, (p, _))| {
                    let attachment = doc.get::<iron_document::facet::Attachment>(p).map(|v| serde_json::json!({"control": v.control.constant().and_then(|v| v.as_ref()).map(shown), "dx": store.0.resolved(p, "attachment.dx".parse().unwrap()).and_then(|v| v.as_f64()), "dy": store.0.resolved(p, "attachment.dy".parse().unwrap()).and_then(|v| v.as_f64())}));
                    serde_json::json!({"id": shown(p), "index": i + 1, "attachment": attachment})
                }).collect();
                serde_json::json!({"id": shown(n), "name": name(n), "packed": iron_document::contour::packed(doc, n).is_some(), "points": points})
            }).collect();
            return Ok(serde_json::json!({"ok": true, "main": main.to_string(), "name": name(main), "controls": controls, "paths": paths, "picked_point": picked_point}));
        }
        // Make clips a behaviour (promote.rs, `EN-22`): `dry` plans it and
        // says what it would do, or why not; otherwise it is applied.
        // Without `clips`, every clip on the instance's parts.
        if verb == "promote" {
            use iron_document::promote;
            let entity = id("entity")?;
            let words = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").split_whitespace().map(str::to_owned).collect::<Vec<_>>();
            let all = promote::clips_of(doc, entity);
            let clips: Vec<iron_document::NodeId> = match a.get("clips").and_then(|v| v.as_array()) {
                Some(xs) => xs.iter().filter_map(|x| x.as_str()?.parse().ok()).collect(),
                None => all.clone(),
            };
            let name = |n: iron_document::NodeId| doc.get::<iron_document::facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()).map_or_else(|| n.to_string(), str::to_owned);
            let listed: Vec<_> = all.iter().map(|&c| serde_json::json!({"id": c.to_string(), "name": name(c), "prop": doc.get::<iron_document::facet::Clip>(c).and_then(|x| x.prop.constant()).and_then(|v| v.as_str()).map(str::to_owned)})).collect();
            let ask = promote::Ask {
                entity,
                clips,
                machine: a.get("machine").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                states: words("states"),
                at: words("at").iter().filter_map(|w| w.parse().ok()).collect(),
                inputs: Vec::new(),
            };
            let plan = match promote::plan(doc, &ask) {
                Ok(p) => p,
                Err(e) if a.get("dry").and_then(|v| v.as_bool()).unwrap_or(false) => return Ok(serde_json::json!({"ok": true, "instance": name(entity), "clips": listed, "error": e})),
                Err(e) => return Err(e),
            };
            let summary = serde_json::json!({"ok": true, "instance": name(entity), "clips": listed, "definition": plan.definition.to_string(), "component": name(plan.definition), "states": plan.states, "stops": plan.stops, "changes": plan.changes.iter().map(|&c| name(c)).collect::<Vec<_>>()});
            if a.get("dry").and_then(|v| v.as_bool()).unwrap_or(false) {
                return Ok(summary);
            }
            store.0.apply(iron_document::TransactionInput { label: "make it a behaviour".into(), actor: iron_document::Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops: plan.ops, exact: false }).map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
            return Ok(summary);
        }
        // Pin a state on its main (session only, machines.md §6): no
        // transaction.
        // `scrub: {from, to, progress}` shows a moment of a transition on
        // the main instead (the machine panel's transition playhead).
        // The slices the timeline's selected bars and diamonds stand for
        // (machines.md §6): the editor's easing and stagger act on them.
        if verb == "selected_slices" {
            let nodes: Vec<iron_document::NodeId> = a.get("nodes").and_then(|v| v.as_array()).map(|xs| xs.iter().filter_map(|x| x.as_str()?.parse().ok()).collect()).unwrap_or_default();
            let mut out: Vec<serde_json::Value> = Vec::new();
            let mut seen = std::collections::BTreeSet::new();
            for n in nodes {
                // A slice's bar or diamond stands for its tween; a part's bar
                // for all of the part's (its `with`).
                for w in iron_document::timeline_view::projected_tweens(doc, n) {
                    if seen.insert(w) {
                        let t = doc.get::<iron_document::facet::Tween>(w);
                        out.push(serde_json::json!({"tween": w.to_string(), "channel": t.and_then(|t| t.channel.constant()).and_then(|v| v.as_str())}));
                    }
                }
            }
            return Ok(serde_json::json!({"ok": true, "slices": out}));
        }
        if verb == "pin_state" {
            let scrub = a.get("scrub").filter(|v| v.is_object()).map(|v| {
                let t = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_owned();
                (t("from"), t("to"), v.get("progress").and_then(|x| x.as_f64()).unwrap_or(0.0))
            });
            let pin = match a.get("state").and_then(|v| v.as_str()) {
                Some(state) => Some(iron_document::machine::Pinned { def: id("def")?, machine: id("machine")?, state: state.to_owned(), scrub }),
                None => None,
            };
            store.0.pin_state(pin);
            return Ok(serde_json::json!({"ok": true}));
        }
        if verb == "add_state" {
            let def = id("def")?;
            let word = |k: &str| a.get(k).and_then(|v| v.as_str()).map(str::to_owned);
            let (ops, name) = iron_document::machine::add_named_state_ops(doc, def, word("first").as_deref(), word("name").as_deref())?;
            let label = format!("add state {name}");
            store.0.apply(iron_document::TransactionInput { label, actor: iron_document::Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops, exact: false }).map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
            // The new state is pinned, so the next edits shape it.
            let doc = store.0.tree();
            if let Some(&(machine, _)) = iron_document::machine::machines(doc, def).first() {
                store.0.pin_state(Some(iron_document::machine::Pinned::state(def, machine, name.clone())));
            }
            return Ok(serde_json::json!({"ok": true, "state": name}));
        }
        // A pin that a rename moves, set once the rename has applied.
        let mut repin: Option<iron_document::machine::Pinned> = None;
        let (label, ops, made): (String, Vec<iron_document::Op>, Option<iron_document::NodeId>) = match verb.as_str() {
            "rename_state" => {
                let state = id("state")?;
                let ops = iron_document::machine::rename_state_ops(doc, state, a.get("name").and_then(|v| v.as_str()).unwrap_or(""))?;
                // A pin on the old name follows the rename.
                let old = doc.get::<iron_document::facet::Name>(state).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
                let new = ops.iter().find_map(|o| match o {
                    iron_document::Op::Set { id, slot, .. } if *id == state => slot.constant().and_then(|v| v.as_str()).map(str::to_owned),
                    _ => None,
                });
                // A pin on the old name (of this machine) follows the rename,
                // the scrubbed transition's ends too.
                let machine = doc.live(state).and_then(|n| n.parent);
                if let (Some(old), Some(new), Some(mut pin)) = (old, new, store.0.pinned_state().cloned())
                    && Some(pin.machine) == machine
                {
                    let swap = |s: &mut String| if *s == old { *s = new.clone() };
                    swap(&mut pin.state);
                    if let Some((f, t, _)) = &mut pin.scrub {
                        swap(f);
                        swap(t);
                    }
                    repin = Some(pin);
                }
                ("rename state".into(), ops, None)
            }
            // The machine panel (machines.md §6): one pair of states its own
            // timing; a channel its own slice of a transition, or not.
            "add_transition" => {
                let read = |l: iron_document::Leaf| store.0.resolved(l.node, l.path);
                let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
                let (ops, t) = iron_document::machine::add_transition_ops(doc, &read, id("def")?, id("machine")?, &s("from"), &s("to"))?;
                ("add transition".into(), ops, Some(t))
            }
            // The state editor (machines.md §6): a pair's timing, edited as
            // one step (its own transition made first when it used the
            // default), or copied from another, mirrored for a reverse leg.
            "edit_pair" | "copy_timing" => {
                use iron_document::machine;
                let read = |l: iron_document::Leaf| store.0.resolved(l.node, l.path);
                let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
                let edit = if verb == "copy_timing" {
                    machine::copied_timing(doc, &read, id("source")?, a.get("mirrored").and_then(|v| v.as_bool()).unwrap_or(false))?
                } else {
                    let f = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_f64());
                    let t = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
                    machine::PairEdit {
                        ms: f(&a, "ms"),
                        ease: t(&a, "ease"),
                        name: t(&a, "name"),
                        slices: a.get("slices").and_then(|v| v.as_array()).map(|xs| xs.iter().map(|x| machine::Slice { channel: t(x, "channel").unwrap_or_default(), start: f(x, "start"), end: f(x, "end"), ease: t(x, "ease") }).collect()).unwrap_or_default(),
                        follow: a.get("follow").and_then(|v| v.as_array()).map(|xs| xs.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
                        only: false,
                    }
                };
                let (ops, t) = machine::edit_pair_ops(doc, &read, id("def")?, id("machine")?, &s("from"), &s("to"), &edit)?;
                (a.get("label").and_then(|v| v.as_str()).map_or_else(|| verb.replace('_', " "), str::to_owned), ops, Some(t))
            }
            "copy_pose" => {
                let read = |l: iron_document::Leaf| store.0.resolved(l.node, l.path);
                ("copy look".into(), iron_document::machine::copy_pose_ops(doc, &read, id("state")?, id("from")?)?, None)
            }
            "set_value" => {
                let channel = a.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                (format!("set {channel}"), iron_document::machine::set_value_ops(doc, id("state")?, channel, a.get("value").and_then(|v| v.as_str()).unwrap_or(""))?, None)
            }
            "reset_value" => ("reset value".into(), iron_document::machine::reset_value_ops(doc, id("state")?, a.get("channel").and_then(|v| v.as_str()).unwrap_or(""))?, None),
            // Shared values (patches.md §3.4): one state's own, a patch
            // widened to or narrowed from a state, some values moved to
            // other states.
            "own_value" => {
                let read = |l: iron_document::Leaf| store.0.resolved(l.node, l.path);
                ("only in this state".into(), iron_document::machine::own_value_ops(doc, &read, id("state")?, a.get("channel").and_then(|v| v.as_str()).unwrap_or(""))?, None)
            }
            "widen" | "narrow" => {
                let state = a.get("state").and_then(|v| v.as_str()).unwrap_or("");
                (format!("{verb} to {state}"), iron_document::machine::widen_ops(doc, id("patch")?, state, verb == "widen")?, None)
            }
            "split" => {
                let fields: Vec<String> = a.get("channels").and_then(|v| v.as_array()).map(|xs| xs.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
                let region = iron_document::variation::Region::parse(a.get("states").and_then(|v| v.as_str()).unwrap_or(""));
                ("share values".into(), iron_document::machine::split_ops(doc, id("patch")?, &fields, &region)?, None)
            }
            "delete_state" => ("delete state".into(), iron_document::machine::delete_state_ops(doc, id("state")?)?, None),
            "set_default_state" => ("set default state".into(), iron_document::machine::set_default_state_ops(doc, id("state")?)?, None),
            "add_tween" => {
                let (ops, w) = iron_document::machine::add_tween_ops(doc, id("transition")?, a.get("channel").and_then(|v| v.as_str()).unwrap_or(""))?;
                ("add tween".into(), ops, Some(w))
            }
            "remove_node" => {
                let n = id("node")?;
                if !matches!(doc.live(n).map(|x| x.ty.name()), Some("tween" | "transition")) {
                    return Err("remove_node takes a tween or a transition".into());
                }
                (format!("remove {}", doc.live(n).map_or("", |x| x.ty.name())), vec![iron_document::Op::Delete { id: n }], None)
            }
            "attach_points" | "detach_points" => {
                let points: Vec<iron_document::NodeId> = serde_json::from_value(a.get("points").cloned().ok_or("points missing")?).map_err(|e| e.to_string())?;
                let ops = if verb == "attach_points" { iron_document::attachment::attach(&store.0, id("control")?, &points)? }
                    else { iron_document::attachment::detach(&store.0, &points)? };
                (verb.replace('_', " "), ops, None)
            }
            "expose_control" => ("expose control as port".into(), author::expose_control(store.0.tree(), store.0.authored(), id("control")?, a.get("dir").and_then(|v| v.as_str()).unwrap_or("in"), true)?, None),
            "expand_path_points" => {
                let path = iron_document::attachment::authored(doc, id("path")?)?;
                ("expand path points".into(), iron_document::contour::expand_points(&store.0, path), None)
            }
            "add_port" => {
                let main = id("main")?;
                let dir = a.get("dir").and_then(|v| v.as_str()).unwrap_or("in");
                let follow = a.get("follow").and_then(|v| v.as_bool()).unwrap_or(false);
                let (ops, _, anchor) = author::add_port(store.0.authored(), main, [num("x"), num("y")], dir, follow)?;
                ("add port".into(), ops, iron_document::NodeId::expanded(main, anchor))
            }
            "add_input" => {
                let def = id("def")?;
                let default = match a.get("default").and_then(|v| v.as_str()) {
                    Some(t) => t.trim().parse::<f64>().map(iron_document::Value::Number).or_else(|_| iron_document::Value::parse_quantity(t)).map_err(|_| format!("{t:?} is not a number or quantity"))?,
                    None => iron_document::Value::Number(0.0),
                };
                let (ops, spec) = author::add_input(store.0.authored(), def, a.get("name").and_then(|v| v.as_str()).unwrap_or("input"), default)?;
                ("add input".into(), ops, Some(spec))
            }
            "edit_port" => {
                let patch: author::PortPatch = serde_json::from_value(a.get("patch").cloned().unwrap_or_default()).map_err(|e| e.to_string())?;
                ("edit port".into(), author::edit_port(store.0.authored(), id("spec")?, &patch)?, None)
            }
            "create-control" => {
                let ids: Vec<iron_document::NodeId> = a.get("ids").and_then(|v| v.as_array()).ok_or("ids missing")?.iter().map(|v| v.as_str().ok_or("Invalid selection id".to_owned())?.parse().map_err(|e| format!("Invalid selection id: {e}"))).collect::<Result<_,_>>()?;
                let pivot = match (a.get("x"), a.get("y")) {
                    (None, None) => None,
                    (Some(x), Some(y)) => Some([x.as_f64().ok_or("Invalid pivot x")?, y.as_f64().ok_or("Invalid pivot y")?]),
                    _ => return Err("Specify both pivot x and y".into()),
                };
                let (ops, empty) = author::create_control(&store.0, &ids, pivot)?;
                // Inside a main the empty lands in the definition: select its picture there.
                let parent = ids.first().and_then(|&n| store.0.tree().live(n)).and_then(|n| n.parent);
                let shown = parent.and_then(|p| p.path().first().copied()).filter(|&m| iron_document::expand::main_definition(store.0.tree(), m).is_some()).and_then(|m| iron_document::NodeId::expanded(m, empty));
                ("create control".into(), ops, Some(shown.unwrap_or(empty)))
            }
            "place-pivot" => ("place control pivot".into(), author::relocate_pivot(&store.0, id("node")?, [a.get("x").and_then(|v| v.as_f64()).ok_or("Pivot x missing")?, a.get("y").and_then(|v| v.as_f64()).ok_or("Pivot y missing")?])?, None),
            "resizable" => {
                let def = id("def")?;
                let on = a.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
                let extent = |n: iron_document::NodeId| store.0.extent(n);
                (if on { "make resizable" } else { "make fixed size" }.into(), author::resizable(store.0.tree(), def, on, &extent)?, None)
            }
            "add_token" => {
                // A new colour token (palette.rs) in the document's palette,
                // made if there is none: light and dark as hex.
                let name: String = a.get("name").and_then(|v| v.as_str()).map(|n| n.trim().trim_start_matches('@').to_owned()).filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).ok_or("a token's name is letters, digits, - and _ (series-9)")?;
                if iron_document::palette::tokens(doc).contains_key(&name) {
                    return Err(format!("@{name} already exists"));
                }
                let colour = |k: &str| a.get(k).and_then(|v| v.as_str()).map(|h| iron_document::palette::hex(h)).ok_or(format!("{k} missing"));
                (format!("add token @{name}"), iron_document::palette::add_ops(doc, &name, colour("light")?, colour("dark")?), None)
            }
            "rename" => {
                let node = id("node")?;
                let name = a.get("name").and_then(|v| v.as_str()).map(str::trim).filter(|n| !n.is_empty()).ok_or("a name is needed")?;
                ("rename".into(), vec![iron_document::Op::Set { id: node, path: "name.text".parse().expect("declared leaf"), slot: iron_document::Slot::Const(iron_document::Value::Str(name.to_owned())) }], None)
            }
            "picture_here" => {
                let (ops, picture) = iron_document::compose::picture_ops(doc, id("entity")?, id("page")?, [num("x"), num("y")])?;
                ("picture here".into(), ops, Some(picture))
            }
            "delete_entity" => ("delete entity".into(), author::delete_entity_ops(doc, id("entity")?)?, None),
            "connect" => {
                let read = |l: iron_document::Leaf| store.0.resolved(l.node, l.path);
                ("connect".into(), author::connect(store.0.tree(), &read, id("a")?, id("b")?)?, None)
            }
            "add_empty" => {
                let parent = id("parent")?;
                let e = doc.next_id();
                let mut t = iron_document::facet::Transform2d::default();
                t.x = iron_document::Slot::Const(iron_document::Value::Number(num("x")));
                t.y = iron_document::Slot::Const(iron_document::Value::Number(num("y")));
                let mut name = iron_document::facet::Name::default();
                name.text = iron_document::Slot::Const(iron_document::Value::Str("empty".into()));
                use iron_document::LeafStruct;
                let order = doc.children(parent).iter().filter(|c| !c.is_expanded()).filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max().map_or_else(iron_document::OrderKey::first, |k| iron_document::OrderKey::after(&k));
                let shown = if iron_document::expand::main_definition(doc, parent).is_some() { iron_document::NodeId::expanded(parent, e) } else { None };
                ("add empty".into(), vec![iron_document::Op::Create { id: e, ty: iron_document::TypeId::lookup("empty").expect("registered"), parent: Some(parent), order, facets: vec![t.wrap(), name.wrap()] }], Some(shown.unwrap_or(e)))
            }
            "reset_crop" => {
                let ops = iron_document::crop::reset_crop(&store.0, id("node")?)?;
                if ops.is_empty() { return Ok(serde_json::json!({"ok": true})); }
                ("reset crop".into(), ops, None)
            }
            "new_composition" => {
                // A root composition (ECM §5), made from the "+" menu's New
                // composition: a name no other composition has, 2D or 3D, and
                // its notation (free or schematic).
                let name = a.get("name").and_then(|v| v.as_str()).map(str::trim).filter(|n| !n.is_empty()).ok_or("a name is needed")?;
                let name_of = |c: iron_document::NodeId| doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
                if iron_document::composition::compositions(doc).into_iter().any(|c| name_of(c).as_deref() == Some(name)) {
                    return Err(format!("a composition named {name:?} already exists"));
                }
                let dims = a.get("dims").and_then(|v| v.as_str()).unwrap_or("2d");
                if !matches!(dims, "2d" | "3d") {
                    return Err(format!("dims {dims:?}: 2d or 3d"));
                }
                let notation = a.get("notation").and_then(|v| v.as_str()).unwrap_or("free");
                if !matches!(notation, "free" | "schematic") || (notation == "schematic" && dims == "3d") {
                    return Err(format!("notation {notation:?}: free, or schematic in 2D"));
                }
                use iron_document::LeafStruct;
                let mut c = iron_document::facet::Composition::default();
                c.dims = iron_document::Slot::Const(iron_document::Value::Enum(dims.into()));
                c.notation = iron_document::Slot::Const(iron_document::Value::Str(notation.into()));
                let mut n = iron_document::facet::Name::default();
                n.text = iron_document::Slot::Const(iron_document::Value::Str(name.into()));
                let id = doc.next_id();
                let order = doc.roots().iter().filter(|r| !r.is_session()).filter_map(|&r| doc.live(r)).map(|r| r.order.clone()).max().map_or_else(iron_document::OrderKey::first, |k| iron_document::OrderKey::after(&k));
                ("new composition".into(), vec![iron_document::Op::Create { id, ty: iron_document::TypeId::lookup("composition").expect("registered"), parent: None, order, facets: vec![n.wrap(), c.wrap()] }], Some(id))
            }
            "delete_composition" => {
                // The composition and everything in it, as one undoable entry.
                let node = id("node")?;
                if node.is_session() || !iron_document::composition::compositions(doc).contains(&node) {
                    return Err(format!("{node} is not a composition of the document"));
                }
                ("delete composition".into(), vec![iron_document::Op::Delete { id: node }], None)
            }
            other => return Err(format!("no authoring verb {other:?}")),
        };
        let applied = store.0
            .apply(iron_document::TransactionInput { label, actor: iron_document::Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops, exact: false })
            .map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
        if repin.is_some() {
            store.0.pin_state(repin);
        }
        Ok(serde_json::json!({"ok": true, "version": applied.version.0, "made": made.map(|m| m.to_string())}))
    };
    let result = run();
    if verb != "attachment_info" {
        if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// Make or rewrite a table (layout-and-tables.md §5.2): `spec` is JSON,
/// `{parent, x, y, rows, preset?, header?, label_col?, emphasis?, align?,
/// caption?, actor?}` to make one, where `rows` is a list of rows of cells
/// or text with one row per line and cells split by `|`, and `emphasis` is
/// 0-based. With `id`, the table's words are replaced (`table::replace_ops`),
/// and a `header` or a different `preset` is applied in the same history
/// entry. A `caption` puts the caption and the table in a vertical stack.
/// Returns the table's id.
pub fn document_table(app: &mut WorkerApp, spec: String) -> String {
    let mut run = || -> Result<serde_json::Value, String> {
        use iron_document::{table, Actor, NodeId, Op, OrderKey, Slot, TransactionInput, Value};
        let v: serde_json::Value = serde_json::from_str(&spec).map_err(|e| e.to_string())?;
        let id_of = |k: &str| v.get(k).and_then(|p| p.as_str()).map(|p| p.parse::<NodeId>().map_err(|e| format!("{k}: {e}"))).transpose();
        let rows: Vec<Vec<String>> = match v.get("rows") {
            Some(serde_json::Value::String(text)) => table::parse_rows(text),
            Some(serde_json::Value::Array(rows)) => rows.iter().map(|r| r.as_array().map(|r| r.iter().map(|c| c.as_str().map(str::to_owned).unwrap_or_else(|| c.to_string())).collect()).unwrap_or_default()).collect(),
            _ => return Err("rows: a list of rows, or text with one row per line".into()),
        };
        let actor = if v.get("actor").and_then(|a| a.as_str()) == Some("model") { Actor::Model } else { Actor::Human };
        let tx = |label: &str, ops| TransactionInput { label: label.into(), actor, ts: crate::host_services::unix_millis(), idempotency_key: None, ops, exact: false };
        let err = |es: Vec<iron_document::op::ApplyError>| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ");
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        // A command authors from values: current ones, not stale (§8.9).
        // The pages of the nodes it names are brought up to date (`EN-9`).
        store.0.pull_nodes(&named_nodes(&v));
        if let Some(t) = id_of("id")? {
            let mut ops = table::replace_ops(&store.0, t, &rows)?;
            if let Some(h) = v.get("header").and_then(|h| h.as_u64()) {
                ops.push(Op::Set { id: t, path: "table.header".parse().expect("declared leaf"), slot: Slot::Const(Value::Number(h as f64)) });
            }
            let first = store.0.apply(tx("replace table", ops)).map_err(err)?.version;
            let mut version = first;
            let now = store.0.resolved(t, "table.preset".parse().expect("declared leaf")).and_then(|p| p.as_str().map(str::to_owned));
            if let Some(p) = v.get("preset").and_then(|p| p.as_str()).filter(|p| Some(*p) != now.as_deref()) {
                let (ops, _) = table::edit_ops(&store.0, t, &format!("preset:{p}"), &[])?;
                version = store.0.apply(tx("replace table", ops)).map_err(err)?.version;
                store.0.merge_with_previous(first, "replace table");
            }
            return Ok(serde_json::json!({"ok": true, "version": version.0, "table": t.to_string()}));
        }
        let parent = id_of("parent")?;
        let spec = table::Spec {
            rows,
            preset: table::Preset::parse(v.get("preset").and_then(|p| p.as_str()).unwrap_or("light")),
            header: v.get("header").and_then(|h| h.as_u64()).unwrap_or(1) as usize,
            label_col: v.get("label_col").and_then(|b| b.as_bool()).unwrap_or(false),
            emphasis: v.get("emphasis").and_then(|e| e.as_u64()).map(|e| e as usize),
            align: v.get("align").and_then(|a| a.as_str()).map(|a| a.split_whitespace().map(str::to_owned).collect()).unwrap_or_default(),
        };
        let at = [v.get("x").and_then(|x| x.as_f64()).unwrap_or(0.0), v.get("y").and_then(|y| y.as_f64()).unwrap_or(0.0)];
        let doc = store.0.tree();
        // Last among its siblings: drawn on top.
        let siblings = match parent {
            Some(p) => doc.children(p).to_vec(),
            None => doc.roots().to_vec(),
        };
        let order = siblings.iter().filter(|c| !c.is_expanded()).filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max().map_or_else(OrderKey::first, |k| OrderKey::after(&k));
        let caption = v.get("caption").and_then(|c| c.as_str()).filter(|c| !c.trim().is_empty());
        let (ops, made) = table::captioned_ops(doc, parent, order, at, &spec, caption)?;
        let applied = store.0.apply(tx("add table", ops)).map_err(err)?;
        Ok(serde_json::json!({"ok": true, "version": applied.version.0, "table": made.to_string()}))
    };
    let result = run();
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// Edit a table's structure (layout-and-tables.md §5.1): `verb` is one of
/// `table::edit_ops`'s, `cells` a JSON list of the selected cells (for merge
/// and split). One transaction.
pub fn document_table_edit(app: &mut WorkerApp, table: String, verb: String, cells: String) -> String {
    let mut run = || -> Result<serde_json::Value, String> {
        let table = table.parse::<iron_document::NodeId>().map_err(|e| e.to_string())?;
        let cells: Vec<String> = serde_json::from_str(&cells).map_err(|e| e.to_string())?;
        let cells = cells.iter().map(|s| s.parse::<iron_document::NodeId>().map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        // A command authors from values: current ones, not stale (§8.9).
        store.0.pull_nodes(&[&[table][..], &cells[..]].concat());
        let (ops, label) = iron_document::table::edit_ops(&store.0, table, &verb, &cells)?;
        let applied = store.0
            .apply(iron_document::TransactionInput { label, actor: iron_document::Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops, exact: false })
            .map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
        Ok(serde_json::json!({"ok": true, "version": applied.version.0}))
    };
    let result = run();
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// Plan one `<edit>`, the model's write surface (iron_document::edit;
/// plans/specs/markup.md): its ops as one transaction, not applied, with
/// the verb that wrote each op, the edit's `$names` and what to tell the
/// model once it applies. `{"ok": true, "plan": …}`, or `{"ok": false,
/// "version", "errors": [{op, kind, message, verb}]}`, or `{"ok": false,
/// "version", "failure": markup}` (a question for the model).
pub fn document_edit_plan(app: &mut WorkerApp, xml: String) -> String {
    plan_edit(app, &xml, None)
}

pub fn document_edit_math_sources(app: &mut WorkerApp, xml: String) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return "[]".into();
    };
    serde_json::to_string(&iron_document::edit::math_sources(store.0.tree(), &xml)).expect("source list")
}

pub fn document_edit_plan_math(app: &mut WorkerApp, xml: String, equations: serde_json::Value) -> String {
    let math = |index: usize, source: &str, font: &str, size: f64| {
        let answer = equations.get(index.to_string()).ok_or("missing MathJax result")?;
        if answer.get("source").and_then(serde_json::Value::as_str) != Some(source)
            || answer.get("font").and_then(serde_json::Value::as_str) != Some(font) {
            return Err("LaTeX source or font changed while typesetting. Specify both and retry.".into());
        }
        if let Some(error) = answer.get("error").and_then(serde_json::Value::as_str) {
            return Err(error.to_owned());
        }
        let svg = answer.get("svg").and_then(serde_json::Value::as_str).ok_or("missing MathJax SVG")?;
        iron_svg::import_math(svg, size)
    };
    plan_edit(app, &xml, Some(&math))
}

fn plan_edit(app: &mut WorkerApp, xml: &str, math: Option<iron_document::edit::MathImport<'_>>) -> String {
    use iron_document::edit::{self, Failure};
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "errors": [{"op": null, "kind": "no_store", "message": "document bridge not installed"}]}).to_string();
    };
    let version = store.0.authored().version().0;
    let svg = |text: &str| iron_svg::import(text).map(|i| (i.fragment, i.cuts));
    match edit::plan_with_math(&store.0, xml, Some(&svg), math) {
        Ok(plan) => serde_json::json!({"ok": true, "version": version, "plan": plan}),
        Err(Failure::Errors(errors)) => serde_json::json!({"ok": false, "version": version, "errors": errors}),
        Err(Failure::Markup(failure)) => serde_json::json!({"ok": false, "version": version, "failure": failure}),
    }
    .to_string()
}

/// What an agent reads first (`EN-19`): the document's index, the pages to
/// show it in full (the shown compositions and the pages of `focus`, the
/// selection's node ids), and which of those pages are schematic sheets.
/// `{"ok": true, "index": xml, "pages": ["#…"], "sheets": ["#…"]}`. Pulls
/// nothing: viewing each page brings it up to date (`view`).
pub fn document_index(app: &mut WorkerApp, focus: Vec<String>) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "document bridge not installed"}).to_string();
    };
    let focus: Vec<iron_document::NodeId> = focus.iter().filter_map(|s| s.parse().ok()).collect();
    let (index, pages) = store.0.index_view(&focus);
    let doc = store.0.tree();
    let sheets: Vec<String> = pages.iter().filter(|&&c| iron_document::composition::notation(doc, c).as_deref() == Some(iron_document::parts::NOTATION)).map(|c| c.to_string()).collect();
    let pages: Vec<String> = pages.iter().map(|c| c.to_string()).collect();
    serde_json::json!({"ok": true, "index": index, "pages": pages, "sheets": sheets}).to_string()
}

/// The netlists of `sheets` (`parts::netlist`), by name: what is wired to
/// what, and the solved voltages. `{"ok": true, "netlists": [{"sheet",
/// "netlist"}]}`. A sheet that is not a live schematic composition is
/// skipped.
pub fn document_netlists(app: &mut WorkerApp, sheets: Vec<String>) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "document bridge not installed"}).to_string();
    };
    let doc = store.0.tree();
    let netlists: Vec<serde_json::Value> = sheets
        .iter()
        .filter_map(|s| s.parse::<iron_document::NodeId>().ok())
        .filter(|&c| iron_document::composition::notation(doc, c).as_deref() == Some(iron_document::parts::NOTATION))
        .map(|c| {
            let sheet = doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| c.to_string());
            serde_json::json!({"sheet": sheet, "netlist": iron_document::parts::netlist(&store.0, c)})
        })
        .collect();
    serde_json::json!({"ok": true, "netlists": netlists}).to_string()
}

/// A sheet's netlist, SPICE-like, with each net's solved voltage
/// (schematic.md §5; `parts::netlist`). `sheet` is a composition's id or
/// name.
pub fn document_netlist(app: &mut WorkerApp, sheet: String) -> String {
    let run = || -> Result<serde_json::Value, String> {
        let store = app.world().get_resource::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        let doc = store.0.tree();
        let id = match sheet.parse::<iron_document::NodeId>() {
            Ok(id) if sheet.starts_with('#') => id,
            _ => iron_document::parts::sheet_named(doc, &sheet)?,
        };
        Ok(serde_json::json!({"ok": true, "netlist": iron_document::parts::netlist(&store.0, id)}))
    };
    run().unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// What the contexts resolve for a node, each value with the rule that set
/// it (contexts.md §2.6), through the node's own containers.
pub fn document_computed(app: &mut WorkerApp, node: String) -> String {
    let run = || -> Result<serde_json::Value, String> {
        let id = node.parse::<iron_document::NodeId>().map_err(|e| e.to_string())?;
        let store = app.world().get_resource::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        let doc = store.0.tree();
        if !doc.is_live(id) {
            return Err(format!("{id} is not a live node"));
        }
        let chain = iron_document::contexts::chain_of(doc, id);
        let r = iron_document::contexts::Resolver::new(doc, store.0.contexts());
        let i = chain.len() - 1;
        let values: Vec<serde_json::Value> = r.computed(&chain, i).into_iter().map(|(f, v, by)| serde_json::json!({"field": f, "value": v, "by": by})).collect();
        Ok(serde_json::json!({"ok": true, "values": values, "text": r.computed_markup(&chain, i)}))
    };
    run().unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

fn camera_panel(world: &World, panel: &str) -> Option<(iron_document::NodeId, Vec2, f64)> {
    let view = world.resource::<crate::document_bridge::PanelViews>().get(panel)?;
    if view.dims != iron_document::composition::Dims::Two || view.observes.is_some() {
        return None;
    }
    let size = Vec2::new(view.rect.w, view.rect.h);
    let dpr = world.resource::<crate::Dpr>().0;
    if size.min_element() <= 0.0 || dpr <= 0.0 {
        return None;
    }
    Some((view.composition?, size * 0.5, dpr))
}

pub fn view_camera(app: &mut WorkerApp, panel: String) -> String {
    let world = app.world();
    let Some((composition, middle, dpr)) = camera_panel(world, &panel) else {
        return r#"{"ok":false}"#.into();
    };
    let camera = world.resource::<crate::document_bridge::ViewCameras>().0.get(&panel).copied().unwrap_or_default();
    let centre = (middle - camera.pan) / camera.scale(dpr);
    serde_json::json!({"ok":true,"composition":composition.to_string(),"dims":"2d",
        "x":centre.x,"y":centre.y,"zoom":camera.zoom}).to_string()
}

pub fn follow_peer(app: &mut WorkerApp, client: u32) -> String {
    if !app.world().contains_resource::<LiveRoom>() { return err_json("no shared scope"); }
    crate::bevy_app::select::peers::follow_peer(app.world_mut(), client);
    r#"{"ok":true}"#.into()
}

pub fn clear_peers(app: &mut WorkerApp, id: String, client: u32) -> String {
    let world = app.world_mut();
    if world.get_resource::<LiveRoom>().is_some_and(|r| r.scope.to_string() == id && r.replica.client() == client) {
        world.remove_resource::<crate::bevy_app::select::peers::PeerPresence>();
        world.resource_mut::<ActivityControl>().remaining_frames = 10;
    }
    "{}".into()
}

/// What a view offers and why (contexts.md §2.7): its focus (world, open
/// scope, states) and each view field's value with the rule that set it.
pub fn document_view_context(app: &mut WorkerApp, panel: String) -> String {
    let run = || -> Result<serde_json::Value, String> {
        let store = app.world().get_resource::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        let focus = app.world().get_resource::<crate::bevy_app::view_focus::ViewFocus>().ok_or("no view focus")?;
        let (_, f, offer) = focus.views.iter().find(|(p, ..)| *p == panel).ok_or_else(|| format!("no view {panel}"))?;
        let r = iron_document::contexts::Resolver::new(store.0.tree(), store.0.contexts());
        Ok(serde_json::json!({
            "ok": true,
            "world": f.world.map(|w| w.to_string()),
            "scope": f.scope.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "states": f.states,
            "palette": offer.palette,
            "keys": offer.keys,
            "text": r.computed_view_markup(&panel, f),
        }))
    };
    run().unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// Fill the open document with the demo scene (`document_bridge::
/// demo_scene`), one transaction: what a page showing the demo (`?demo`, a
/// benchmark, the native build) opens with. The engine starts empty; a
/// stored scope is never preceded by the demo. A document that already
/// holds anything is left alone (`already`): the native engine keeps its
/// document across webview reloads, and the demo never lands on top of one.
pub fn document_demo(app: &mut WorkerApp) -> String {
    let mut run = || -> Result<serde_json::Value, String> {
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        if store.0.tree().live_nodes().any(|n| !n.id.is_session()) {
            return Ok(serde_json::json!({"ok": true, "already": true}));
        }
        let tx = crate::document_bridge::demo_scene(&store.0);
        let applied = store.0.apply(tx).map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
        Ok(serde_json::json!({"ok": true, "version": applied.version.0}))
    };
    let result = run();
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// Add the contexts showcase (`document_bridge::demo::showcase`): the
/// gallery, outline, data and circuit compositions, one transaction.
pub fn document_showcase(app: &mut WorkerApp) -> String {
    let mut run = || -> Result<serde_json::Value, String> {
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        let doc = store.0.tree();
        if iron_document::composition::compositions(doc).iter().any(|&c| doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned))).as_deref() == Some("circuit")) {
            return Ok(serde_json::json!({"ok": true, "already": true}));
        }
        let tx = crate::document_bridge::showcase(&store.0)?;
        let applied = store.0.apply(tx).map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
        Ok(serde_json::json!({"ok": true, "version": applied.version.0}))
    };
    let result = run();
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// The built-in contexts (`std:*`) in their markup: how things behave
/// before a document says otherwise.
pub fn document_contexts(_app: &mut WorkerApp) -> String {
    serde_json::json!({"ok": true, "markup": iron_document::contexts::Library::builtin().print()}).to_string()
}

/// Detach a linked instance (component-model.md §5.2): what it derives
/// becomes authored, one transaction.
pub fn document_detach(app: &mut WorkerApp, entity: String) -> String {
    let mut run = || -> Result<serde_json::Value, String> {
        let id = entity.parse::<iron_document::NodeId>().map_err(|e| e.to_string())?;
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
        // A command authors from values: current ones, not stale (§8.9).
        store.0.pull_nodes(&[id]);
        let ops = iron_document::definition::detach_ops(store.0.tree(), id)?;
        let applied = store.0
            .apply(iron_document::TransactionInput { label: "detach instance".into(), actor: iron_document::Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops, exact: false })
            .map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
        Ok(serde_json::json!({"ok": true, "version": applied.version.0}))
    };
    let result = run();
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

pub fn document_link(app: &mut WorkerApp, a: String, b: String, keep: String, actor: String) -> String {
    use iron_document::composition::{self, LinkError};
    use iron_document::NodeId;
    let parse = |s: &str| s.parse::<NodeId>().map_err(|e| e.to_string());
    let (a, b) = match (parse(&a), parse(&b)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return serde_json::json!({"ok": false, "error": e}).to_string(),
    };
    let keep = if keep.is_empty() {
        None
    } else {
        match parse(&keep) {
            Ok(k) => Some(k),
            Err(e) => return serde_json::json!({"ok": false, "error": e}).to_string(),
        }
    };
    let actor = if actor == "model" { iron_document::Actor::Model } else { iron_document::Actor::Human };
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "document bridge not installed"}).to_string();
    };
    // A command authors from values: current ones, not stale (§8.9).
    // The pages of what it links are brought up to date (`EN-9`).
    store.0.pull_nodes(&[a, b].into_iter().chain(keep).collect::<Vec<_>>());
    let result = match store.0.link(a, b, keep, actor) {
        Err(LinkError::Question(q)) => serde_json::json!({"ok": false, "question": q}),
        Err(e @ LinkError::AlreadyLinked(entity)) => serde_json::json!({"ok": false, "error": e.to_string(), "entity": entity.to_string()}),
        Err(e) => serde_json::json!({"ok": false, "error": e.to_string()}),
        Ok(tx) => match store.0.apply(tx) {
            Ok(applied) => {
                let entity = composition::figure_of(store.0.tree(), a).map(|(_, e)| e.to_string());
                serde_json::json!({"ok": true, "version": applied.version.0, "entity": entity})
            }
            Err(errors) => serde_json::json!({"ok": false, "error": errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")}),
        },
    };
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    result.to_string()
}

pub fn document_counterparts(app: &mut WorkerApp, node: String) -> String {
    use iron_document::composition;
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"entity": null, "figures": []}).to_string();
    };
    let doc = store.0.tree();
    let Some((_, entity)) = node.parse().ok().and_then(|n| composition::figure_of(doc, n)) else {
        return serde_json::json!({"entity": null, "figures": []}).to_string();
    };
    let figures: Vec<_> = composition::figures_of(doc, entity)
        .into_iter()
        .map(|f| {
            let c = composition::composition_of(doc, f);
            let name = c
                .and_then(|c| doc.get::<iron_document::facet::Name>(c))
                .and_then(|n| n.text.constant())
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            serde_json::json!({"node": f.to_string(), "composition": c.map(|c| c.to_string()), "name": name})
        })
        .collect();
    serde_json::json!({"entity": entity.to_string(), "figures": figures}).to_string()
}

pub fn document_to_path(app: &mut WorkerApp, node: String, force: bool) -> String {
    let Ok(id) = node.parse::<iron_document::NodeId>() else {
        return serde_json::json!({"ok": false, "error": format!("bad id {node:?}")}).to_string();
    };
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "no document"}).to_string();
    };
    // What it bakes (its outline, its readers' values) is current, not
    // stale: the readers may rest in other compositions.
    let ty = store.0.tree().live(id).map(|n| n.ty.name()).unwrap_or("");
    let conversion = match store.0.current(|s| iron_document::shape::to_path(s, id)) {
        Ok(c) => c,
        Err(e) => return serde_json::json!({"ok": false, "error": e}).to_string(),
    };
    if !force && !conversion.cuts.is_empty() {
        return serde_json::json!({"ok": false, "cuts": conversion.cuts}).to_string();
    }
    let label = format!("convert {ty} to path");
    if let Some(mut pending) = app.world_mut().get_resource_mut::<crate::document_bridge::PendingTransactions>() {
        pending.0.push(iron_document::TransactionInput { label, actor: iron_document::Actor::Human, ts: 0, idempotency_key: None, ops: conversion.ops, exact: false });
    }
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    serde_json::json!({"ok": true, "cuts": conversion.cuts}).to_string()
}

pub fn document_export_svg(app: &mut WorkerApp, scope: String) -> String {
    use iron_document::composition;
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "no document"}).to_string();
    };
    let doc = store.0.tree();
    let name_of = |c: iron_document::NodeId| doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
    let scope = if scope == "selection" {
        iron_svg::Scope::Nodes(store.0.selection().into_iter().map(|(id, _)| id).collect())
    } else if scope.starts_with('#')
        && let Ok(id) = scope.parse::<iron_document::NodeId>()
    {
        match doc.live(id).map(|n| n.ty.name()) {
            Some("composition") => iron_svg::Scope::Composition(id),
            Some(_) => iron_svg::Scope::Nodes(vec![id]),
            None => return serde_json::json!({"ok": false, "error": format!("no node {id}")}).to_string(),
        }
    } else {
        match composition::compositions(doc).into_iter().find(|&c| name_of(c).is_some_and(|n| n.eq_ignore_ascii_case(&scope))) {
            Some(c) => iron_svg::Scope::Composition(c),
            None => return serde_json::json!({"ok": false, "error": format!("no composition named {scope:?}")}).to_string(),
        }
    };
    // The resting pages it draws solve their clusters first, as all do
    // before a save (`EN-18` step 5).
    let pages: std::collections::BTreeSet<iron_document::NodeId> = match &scope {
        iron_svg::Scope::Composition(c) => [*c].into(),
        iron_svg::Scope::Nodes(ids) => ids.iter().filter_map(|&n| composition::composition_of(doc, n)).collect(),
    };
    for page in pages {
        store.0.solve_resting_for(page);
    }
    // A file handed to the user: what it draws is current, pulled page by
    // page as the export reads it (`EN-9`).
    match store.0.current(|s| iron_svg::export(s, &scope)) {
        Ok(out) => serde_json::json!({"ok": true, "svg": out.svg, "cuts": out.cuts}).to_string(),
        Err(e) => serde_json::json!({"ok": false, "error": e}).to_string(),
    }
}

fn image_store(app: &mut WorkerApp) -> Result<Mut<'_, crate::document_bridge::DocumentStore>, String> {
    let world = app.world_mut();
    if world.get_resource::<crate::document_bridge::PendingLoad>().is_some_and(|load| load.0.is_some()) {
        return Err("Document is changing; retry the image edit".into());
    }
    if let Some(mut active) = world.get_resource_mut::<ActivityControl>() {
        active.remaining_frames = 10;
    }
    world.get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or_else(|| "document bridge not installed".into())
}

/// Verify `png` (standard base64) hashes to lowercase SHA-256 `hash`, decode
/// and cache it in [`crate::document_bridge::ImageAssets`], and invalidate any
/// live image mesh referencing `hash` whose texture was missing.
pub fn image_asset(app: &mut WorkerApp, hash: String, png: String) -> Result<String, String> {
    let world = app.world_mut();
    if !world.contains_resource::<crate::document_bridge::ImageAssets>() {
        world.init_resource::<crate::document_bridge::ImageAssets>();
    }
    let (size, newly_added) = world.resource_mut::<crate::document_bridge::ImageAssets>().insert(&hash, &png)?;
    let needs_invalidation = newly_added || crate::document_bridge::has_missing_image_entity(world, &hash);
    if needs_invalidation {
        world.resource_mut::<crate::document_bridge::ImageAssets>().mark_arrived(&hash);
        if let Some(mut active) = world.get_resource_mut::<ActivityControl>() {
            active.remaining_frames = 10;
        }
    }
    Ok(serde_json::json!({"ok": true, "hash": hash, "width": size.x, "height": size.y}).to_string())
}

/// The portable manifest of the captured revision
/// `snapshot`: every content hash an authored slot of a live node names,
/// inactive choices included, as a sorted JSON string array
/// (`assets::required_hashes`). Not what the renderer needs now.
pub fn image_assets(_app: &mut WorkerApp, snapshot: String) -> Result<String, String> {
    let store = iron_document::Store::load(&snapshot).map_err(|e| e.to_string())?;
    serde_json::to_string(&iron_document::assets::required_hashes(&store)).map_err(|e| e.to_string())
}

/// Live texture demand follows the same visible pages as materialization.
/// A capture requests its own composition, including embedded pages.
pub fn image_demand(app: &mut WorkerApp, source: Option<String>) -> Result<String, String> {
    use iron_document::{composition::composition_of, assets};
    let world = app.world();
    let store = world.get_resource::<crate::document_bridge::PendingLoad>()
        .and_then(|load| load.0.as_ref())
        .or_else(|| world.get_resource::<crate::document_bridge::DocumentStore>().map(|s| &s.0))
        .ok_or_else(|| "document bridge not installed".to_owned())?;
    let doc = store.tree();
    let pages = if let Some(source) = source {
        let (root, _, _) = crate::document_bridge::capture::target(doc, &source)?;
        Some(store.pages_shown_from(root))
    } else {
        store.shown_compositions().map(|pages| pages.into_iter().flat_map(|c| store.pages_shown_from(c)).collect())
    };
    let hashes: std::collections::BTreeSet<_> = assets::images(store)
        .filter(|(id, _)| pages.as_ref().is_none_or(|p| composition_of(doc, *id).is_some_and(|c| p.contains(&c))))
        .filter_map(|(_, asset)| asset.hash().map(str::to_owned)).collect();
    serde_json::to_string(&hashes).map_err(|e| e.to_string())
}

pub fn import_image_plane(app: &mut WorkerApp, composition: String, name: String, hash: String) -> Result<String, String> {
    use iron_document::composition::{Dims, dims};
    if !iron_document::assets::is_valid_hash(&hash) {
        return Err("Invalid image hash".into());
    }
    let size = app
        .world()
        .get_resource::<crate::document_bridge::ImageAssets>()
        .and_then(|assets| assets.size_of(&hash))
        .ok_or_else(|| "Image asset is not loaded".to_owned())?;
    let mut doc = image_store(app)?;
    let parent = composition.parse::<iron_document::NodeId>().map_err(|_| "Invalid composition")?;
    if parent.is_session() || dims(doc.0.tree(), parent) != Some(Dims::Three) {
        return Err("Import an image into a 3D composition".into());
    }
    let plan = iron_document::edit::plan_intents(&doc.0, &serde_json::json!([
        {"op":"create", "type":"mesh", "in":composition, "id":"$image",
         "props":{
             "name": name,
             "mesh.asset": "image",
             "mesh.look": "unlit",
             "mesh.image": hash,
             "mesh.image_width": size.x,
             "mesh.image_height": size.y
         }}
    ])).map_err(|error| error.message())?;
    let id = plan.aliases["$image"];
    let version = apply_ops(&mut doc.0, "Import image", "human", plan.ops)?;
    Ok(serde_json::json!({"ok":true, "id":id.to_string(), "version":version}).to_string())
}

#[cfg(test)]
mod image_asset_tests {
    use super::*;
    use base64::Engine;
    use iron_document::{Actor, NodeId, Op, Slot, Store, TransactionInput, Value, edit};
    use serde_json::{Value as Json, json};

    fn make_png(width: u32, height: u32, rgba: [u8; 4]) -> (String, String) {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let data: Vec<u8> = (0..(width * height) as usize).flat_map(|_| rgba).collect();
            writer.write_image_data(&data).unwrap();
        }
        let hash = crate::document_bridge::image_plane_sha256_for_test(&bytes);
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        (hash, b64)
    }

    fn app_with_3d_comp() -> (WorkerApp, NodeId) {
        let mut store = Store::new();
        let plan = edit::plan_intents(&store, &json!([
            { "op": "create", "type": "composition", "id": "$c", "props": { "name": "world", "dims": "3d" } },
        ])).unwrap();
        store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        let comp = plan.aliases["$c"];
        let mut app = bevy::prelude::App::new();
        app.insert_resource(crate::document_bridge::DocumentStore(store));
        app.init_resource::<crate::document_bridge::PendingLoad>();
        app.init_resource::<crate::document_bridge::ImageAssets>();
        (WorkerApp::new(app, bevy::prelude::Entity::PLACEHOLDER), comp)
    }

    #[test]
    fn image_asset_import_and_required_hashes_keep_binary_out_of_document() {
        let (mut app, comp) = app_with_3d_comp();
        let (hash, b64) = make_png(40, 20, [255, 10, 20, 255]);

        // Unloaded hash cannot be imported yet.
        assert!(import_image_plane(&mut app, comp.to_string(), "photo".into(), hash.clone()).is_err());
        // Mismatched hash is rejected.
        assert!(image_asset(&mut app, "0".repeat(64), b64.clone()).is_err());

        let reply: Json = serde_json::from_str(&image_asset(&mut app, hash.clone(), b64.clone()).unwrap()).unwrap();
        assert_eq!(reply, json!({"ok": true, "hash": hash, "width": 40, "height": 20}));

        let imported: Json = serde_json::from_str(&import_image_plane(&mut app, comp.to_string(), "photo".into(), hash.clone()).unwrap()).unwrap();
        assert_eq!(imported["ok"], json!(true));
        let id: NodeId = imported["id"].as_str().unwrap().parse().unwrap();

        // Required hashes lists the imported hash once (even when imported twice).
        let _ = import_image_plane(&mut app, comp.to_string(), "photo-2".into(), hash.clone()).unwrap();
        let required: Vec<String> = serde_json::from_str(&image_demand(&mut app, None).unwrap()).unwrap();
        assert_eq!(required, vec![hash.clone()]);

        // Saved canonical JSON holds the hash and dimensions, never the PNG bytes, and uses the current schema.
        let saved = app.world().resource::<crate::document_bridge::DocumentStore>().0.save();
        assert!(saved.starts_with(&format!("{{\"schema\": {},", iron_document::serial::SCHEMA)));
        assert!(saved.contains(&hash));
        assert!(!saved.contains(&b64));
        let store = &app.world().resource::<crate::document_bridge::DocumentStore>().0;
        assert_eq!(store.resolved(id, "mesh.image".parse().unwrap()), Some(Value::Asset(iron_document::AssetRef::parse(&hash).unwrap())));
        assert_eq!(store.resolved(id, "mesh.image_width".parse().unwrap()), Some(Value::Number(40.0)));
        assert_eq!(store.resolved(id, "mesh.image_height".parse().unwrap()), Some(Value::Number(20.0)));
        assert_eq!(crate::document_bridge::image_half_size(store, id), Some(Vec3::new(1.0, 0.5, 0.0)));

        // PendingLoad is visible to `image_demand` immediately before the next sync.
        let reloaded = Store::load(&saved).unwrap();
        app.world_mut().resource_mut::<crate::document_bridge::PendingLoad>().0 = Some(reloaded);
        let pending_required: Vec<String> = serde_json::from_str(&image_demand(&mut app, None).unwrap()).unwrap();
        assert_eq!(pending_required, vec![hash]);
    }

    #[test]
    fn hidden_image_travels_with_document_but_is_only_requested_on_demand() {
        let (mut app, comp) = app_with_3d_comp();
        let (hash, png) = make_png(4, 2, [12, 34, 56, 255]);
        image_asset(&mut app, hash.clone(), png).unwrap();
        import_image_plane(&mut app, comp.to_string(), "photo".into(), hash.clone()).unwrap();
        let snapshot = {
            let mut ds = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>();
            ds.0.set_observe_all(false);
            ds.0.save()
        };
        assert_eq!(image_demand(&mut app, None).unwrap(), "[]");
        assert_eq!(image_assets(&mut app, snapshot).unwrap(), json!([hash]).to_string());
        assert_eq!(image_demand(&mut app, Some(comp.to_string())).unwrap(), json!([hash]).to_string());
        assert_eq!(image_demand(&mut app, Some("World".into())).unwrap(), json!([hash]).to_string());
        assert!(image_demand(&mut app, Some("missing".into())).unwrap_err().contains("no composition"));
    }

    #[test]
    fn snapshot_dependencies_exclude_deleted_images_without_changing_the_live_view() {
        let (mut app, comp) = app_with_3d_comp();
        let (hash, png) = make_png(4, 2, [12, 34, 56, 255]);
        image_asset(&mut app, hash.clone(), png).unwrap();
        let imported: Json = serde_json::from_str(&import_image_plane(&mut app, comp.to_string(), "photo".into(), hash.clone()).unwrap()).unwrap();
        let id = imported["id"].as_str().unwrap().parse().unwrap();
        let mut copy = Store::load(&app.world().resource::<crate::document_bridge::DocumentStore>().0.save()).unwrap();
        apply_ops(&mut copy, "delete", "human", vec![iron_document::Op::Delete { id }]).unwrap();
        let saved = copy.save();
        assert!(saved.contains(&hash), "the tombstone still owns a serialized facet");
        assert_eq!(image_assets(&mut app, saved).unwrap(), "[]");
        assert_eq!(image_demand(&mut app, None).unwrap(), json!([hash]).to_string());
    }

    #[test]
    fn reset_crop_writes_one_rectangle_and_preserves_bindings() {
        let (mut app, comp) = app_with_3d_comp();
        let (hash, b64) = make_png(40, 20, [0, 128, 255, 255]);
        image_asset(&mut app, hash.clone(), b64).unwrap();
        let imported: Json = serde_json::from_str(&import_image_plane(&mut app, comp.to_string(), "photo".into(), hash.clone()).unwrap()).unwrap();
        let id_str = imported["id"].as_str().unwrap().to_owned();
        let id: NodeId = id_str.parse().unwrap();

        // No-op crop leaves version unchanged.
        let v_before = app.world().resource::<crate::document_bridge::DocumentStore>().0.authored().version().0;
        let reset = |app: &mut WorkerApp| serde_json::from_str::<Json>(&document_author(app, "reset_crop".into(), json!({"node":id_str}).to_string())).unwrap();
        assert_eq!(reset(&mut app), json!({"ok":true}));
        assert_eq!(app.world().resource::<crate::document_bridge::DocumentStore>().0.authored().version().0, v_before);
        let changes = [("mesh.crop_left", 0.25), ("mesh.crop_bottom", 0.5)].map(|(path, v)| Op::Set {
            id, path: path.parse().unwrap(), slot: Slot::Const(Value::Number(v)),
        });
        apply_ops(&mut app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>().0, "crop", "human", changes.to_vec()).unwrap();
        assert_eq!(reset(&mut app)["ok"], true);
        let store = &app.world().resource::<crate::document_bridge::DocumentStore>().0;
        let last_tx = store.history().log().last().unwrap();
        assert_eq!(last_tx.ops.len(), 2, "only the two changed edges are authored");
        assert_eq!(store.resolved(id, "mesh.crop_left".parse().unwrap()), Some(Value::Number(0.0)));
        assert_eq!(store.resolved(id, "mesh.crop_top".parse().unwrap()), Some(Value::Number(0.0)));
        assert_eq!(store.resolved(id, "mesh.crop_right".parse().unwrap()), Some(Value::Number(1.0)));
        assert_eq!(store.resolved(id, "mesh.crop_bottom".parse().unwrap()), Some(Value::Number(1.0)));
        assert_eq!(crate::document_bridge::image_half_size(store, id), Some(Vec3::new(1.0, 0.5, 0.0)));

        // Bound crop leaf cannot be overwritten by reset.
        app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>().0.apply(TransactionInput {
            label: "bind".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false,
            ops: vec![Op::Set { id, path: "mesh.crop_left".parse().unwrap(), slot: Slot::bound(iron_document::expr::Expr::parse("0.1").unwrap()) }],
        }).unwrap();
        assert_eq!(reset(&mut app)["ok"], true);
        let store = &app.world().resource::<crate::document_bridge::DocumentStore>().0;
        assert!(matches!(store.tree().leaf(id, "mesh.crop_left".parse().unwrap()), Some(Slot::Bound(_))));
    }

    #[test]
    fn image_asset_invalidates_missing_referenced_images_on_sync() {
        use bevy::ecs::system::RunSystemOnce;
        use crate::document_bridge::{
            ChangeInbox, CompositionLayers, DocumentChanges, DocumentOrigin, DocumentStore, Drawables,
            GeometryRevision, GestureRequests, HistoryRequests, ImageAssets, LatencyRequested, Modes,
            NodeMap, PendingLoad, PendingTransactions, SpatialScene, SyncedVersion, sync_document,
        };

        let (hash, b64) = make_png(8, 4, [20, 200, 80, 255]);
        let mut store = Store::new();
        let plan = edit::plan_intents(&store, &json!([
            { "op": "create", "type": "composition", "id": "$c", "props": { "name": "world", "dims": "3d" } },
            { "op": "create", "type": "mesh", "in": "$c", "id": "$m", "props": {
                "name": "photo", "mesh.asset": "image", "mesh.look": "unlit",
                "mesh.image": hash, "mesh.image_width": 8, "mesh.image_height": 4
            } },
        ])).unwrap();
        store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        let id = plan.aliases["$m"];

        let mut app = bevy::prelude::App::new();
        app.insert_resource(DocumentStore(store));
        app.init_resource::<crate::host_events::HostEvents>();
        app.init_resource::<PendingTransactions>();
        app.init_resource::<HistoryRequests>();
        app.init_resource::<PendingLoad>();
        app.init_resource::<GestureRequests>();
        app.init_resource::<SyncedVersion>();
        app.init_resource::<NodeMap>();
        app.init_resource::<DocumentChanges>();
        app.init_resource::<GeometryRevision>();
        app.init_resource::<CompositionLayers>();
        app.init_resource::<Time>();
        app.init_resource::<DocumentOrigin>();
        app.init_resource::<Drawables>();
        app.init_resource::<Modes>();
        app.init_resource::<crate::document_bridge::ui::UiChanges>();
        app.insert_resource(ClearColor(crate::bevy_app::CANVAS_LIGHT));
        app.init_resource::<LatencyRequested>();
        app.init_resource::<SpatialScene>();
        app.init_resource::<ChangeInbox>();
        app.init_resource::<ImageAssets>();
        app.init_resource::<Assets<Mesh>>();
        app.init_resource::<Assets<Image>>();
        app.init_resource::<Assets<StandardMaterial>>();
        app.world_mut().run_system_once(crate::document_bridge::setup_mesh_assets).unwrap();
        let mut worker = WorkerApp::new(app, bevy::prelude::Entity::PLACEHOLDER);
        let sync = worker.world_mut().register_system(sync_document);

        // Initial sync before asset bytes arrive: entity exists, no mesh/box yet.
        worker.world_mut().run_system(sync).unwrap();
        let entity = worker.world().resource::<NodeMap>().entity(id).unwrap();
        assert!(worker.world().get::<Mesh3d>(entity).is_none());
        assert!(worker.world().get::<crate::bevy_app::scene3d::Shape>(entity).is_none());

        // Host discovers required hash and supplies bytes via `image_asset`.
        let required: Vec<String> = serde_json::from_str(&image_demand(&mut worker, None).unwrap()).unwrap();
        assert_eq!(required, vec![hash.clone()]);
        image_asset(&mut worker, hash.clone(), b64).unwrap();

        // Next sync invalidates and builds the missing referenced image plane.
        worker.world_mut().run_system(sync).unwrap();
        assert!(worker.world().get::<Mesh3d>(entity).is_some());
        let crate::bevy_app::scene3d::Shape::Box(bounds, _) = worker.world().get::<crate::bevy_app::scene3d::Shape>(entity).unwrap().clone();
        assert_eq!(bounds.half_size, Vec3::new(1.0, 0.5, 0.0));

        // Cropping updates the plane's mesh and box on sync.
        let first_mesh = worker.world().get::<Mesh3d>(entity).unwrap().0.clone();
        apply_ops(&mut worker.world_mut().resource_mut::<crate::document_bridge::DocumentStore>().0, "crop", "human",
            vec![Op::Set { id, path: "mesh.crop_left".parse().unwrap(), slot: Slot::Const(Value::Number(0.5)) }]).unwrap();
        worker.world_mut().run_system(sync).unwrap();
        assert_ne!(worker.world().get::<Mesh3d>(entity).unwrap().0, first_mesh);
        let crate::bevy_app::scene3d::Shape::Box(bounds, _) = worker.world().get::<crate::bevy_app::scene3d::Shape>(entity).unwrap().clone();
        assert_eq!(bounds.half_size, Vec3::new(0.5, 0.5, 0.0));
    }
}

pub fn document_import_svg(app: &mut WorkerApp, text: String) -> String {
    import_svg(app, text, true)
}

/// [`document_import_svg`] with every repeated piece drawn out in full, no
/// references: what the references are checked against.
pub fn document_import_svg_flat(app: &mut WorkerApp, text: String) -> String {
    import_svg(app, text, false)
}

fn import_svg(app: &mut WorkerApp, text: String, share: bool) -> String {
    let imported = match iron_svg::import_with(&text, share) {
        Ok(i) => i,
        Err(e) => return serde_json::json!({"ok": false, "error": e}).to_string(),
    };
    for cut in &imported.cuts {
        info!("import SVG: {cut}");
    }
    let Some(mut clip) = app.world_mut().get_resource_mut::<crate::bevy_app::select::Clipboard>() else {
        return serde_json::json!({"ok": false, "error": "no select tool"}).to_string();
    };
    clip.imports.push(imported.fragment);
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    serde_json::json!({"ok": true, "cuts": imported.cuts, "nodes": imported.nodes, "anchors": imported.anchors, "definitions": imported.definitions, "references": imported.references}).to_string()
}

pub fn document_focus(app: &mut WorkerApp, node: String) -> String {
    use iron_document::composition;
    let Ok(id) = node.parse::<iron_document::NodeId>() else {
        return serde_json::json!({"ok": false, "error": format!("bad id {node:?}")}).to_string();
    };
    let Some(c) = app.world().get_resource::<crate::document_bridge::DocumentStore>().and_then(|s| composition::composition_of(s.0.tree(), id)) else {
        return serde_json::json!({"ok": false, "error": format!("{id} is not in a composition")}).to_string();
    };
    let _ = c;
    if let Some(mut focus) = app.world_mut().get_resource_mut::<crate::document_bridge::FocusRequests>() {
        focus.0.push(id);
    }
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    serde_json::json!({"ok": true}).to_string()
}

// ---- The agent SDK's typed RPCs (bitter-lesson plan 1, `BL-10`) --------
//
// Scoped reads as plain DTOs, typed intents in, and no whole-document save
// or markup on the way (`src-ui/model/code-tools.ts`, `iron_document::agent_api`).

fn err_json(message: impl std::fmt::Display) -> String {
    serde_json::json!({"ok": false, "error": message.to_string()}).to_string()
}

/// The pages under `nodes` (every composition when empty) pulled up to
/// date, then the spatial scene flushed so bounds follow the last commit.
fn agent_current(app: &mut WorkerApp, nodes: &[iron_document::NodeId], bounds: bool) {
    if let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() {
        let pages = if nodes.is_empty() { iron_document::composition::compositions(store.0.tree()) } else { nodes.to_vec() };
        store.0.pull_nodes(&pages);
    }
    if bounds {
        crate::document_bridge::flush_spatial(app.world_mut());
    }
}

/// Each node's bounds in its composition's space, `[x0, y0, x1, y1]`.
fn bounds_json(app: &WorkerApp, id: iron_document::NodeId) -> serde_json::Value {
    let r = app.world().get_resource::<crate::document_bridge::SpatialScene>().and_then(|s| s.bounds(id)).map(|b| b.geometry);
    r.map_or(serde_json::Value::Null, |r| serde_json::json!([r.x0, r.y0, r.x1, r.y1]))
}

fn with_bounds(app: &WorkerApp, mut answer: serde_json::Value) -> serde_json::Value {
    if let Some(nodes) = answer.get_mut("nodes").and_then(|n| n.as_array_mut()) {
        for n in nodes {
            if let Some(id) = n.get("id").and_then(|i| i.as_str()).and_then(|i| i.parse().ok()) {
                n["bounds"] = bounds_json(app, id);
            }
        }
    }
    answer
}

/// A subtree (`agent_api::TreeQuery`, plus `includeBounds`):
/// `{"version", "nodes", "truncated", "total"}` or `{"ok": false, "error"}`.
pub fn doc_tree(app: &mut WorkerApp, query_json: String) -> String {
    let raw: serde_json::Value = match serde_json::from_str(&query_json) { Ok(v) => v, Err(e) => return err_json(e) };
    let q: iron_document::agent_api::TreeQuery = match serde_json::from_value(raw.clone()) { Ok(q) => q, Err(e) => return err_json(e) };
    let bounds = raw.get("includeBounds").and_then(|b| b.as_bool()).unwrap_or(false);
    let scope: Vec<iron_document::NodeId> = q.scope.iter().filter_map(|s| s.parse().ok()).collect();
    agent_current(app, &scope, bounds);
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else { return err_json("document bridge not installed") };
    match store.0.agent_tree(&q) {
        Ok(a) => {
            let v = serde_json::to_value(a).expect("tree serialises");
            (if bounds { with_bounds(app, v) } else { v }).to_string()
        }
        Err(e) => err_json(e),
    }
}

/// Every group that draws a code model's scene, independent of the bounded
/// document browser. Reads the actual expanded items, so omissions and
/// repeat budgets match the editor. `model_id` keeps the groups that read
/// that model's scene.
///
/// Reply: `[{group, model, models, composition, items}]`.
/// - `model: string | null`: the single code model an edit or drag of this
///   scene targets (`handle::scene_model_of`); `null` when there is none,
///   such as a repeat over several models' scenes. Never a guess.
/// - `models: string[]`: every code model whose `'scene'` list the repeat
///   reads, in id order, never empty (`scenes::scene_sources`).
/// - `composition: string`: the page the group is drawn on.
/// - `items` (empty unless `include_items`): `{id, key, kind, name, meta,
///   bounds, drag}` per drawn item, where `bounds: [x0, y0, x1, y1] | null`
///   is the item's placed geometry in its composition's space, the same
///   space and values as `spatial_query` hits and `includeBounds`, with
///   every enclosing transform applied; `null` when nothing of it is drawn.
pub fn scene_views(app: &mut WorkerApp, include_items: bool, model_id: Option<String>) -> String {
    use iron_document::{composition::composition_of, handle::scene_model_of, query::to_plain, scenes::scene_sources};
    use serde_json::json;
    let target = match model_id.map(|m| m.parse::<iron_document::NodeId>()) {
        Some(Ok(m)) => Some(m),
        Some(Err(_)) => return "[]".into(),
        None => None,
    };
    agent_current(app, &[], include_items);
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else { return err_json("document bridge not installed") };
    let scene = app.world().get_resource::<crate::document_bridge::SpatialScene>();
    let (doc, reactive) = (store.0.tree(), store.0.reactive());
    let group_ty = iron_document::TypeId::lookup("group").expect("registered");
    let path = "item.value".parse().unwrap();
    let mut views = vec![];
    // Only repeats can draw a scene: the facet index, not every node and
    // every drawn item in the document.
    for group in doc.nodes_with(iron_document::facet::FacetKind::Repeat) {
        if group.is_session() || group.is_item_scope() || doc.ty_of(group) != Some(group_ty) {
            continue;
        }
        let Some(models) = scene_sources(doc, reactive, group) else { continue };
        if target.is_some_and(|m| !models.contains(&m)) {
            continue;
        }
        let Some(page) = composition_of(doc, group) else { continue };
        let mut items = vec![];
        if include_items {
            for &id in doc.children(group).iter().filter(|id| id.is_item_scope()) {
                if let Some(value) = store.0.resolved(id, path) {
                    // Scene inspection needs labels and affordances, never the geometry columns.
                    let text = |key| value.field(key).and_then(iron_document::Value::as_str);
                    let metadata = |key| value.field(key).map(to_plain);
                    let drag = metadata("drag").is_some_and(|d| !d.is_null() && d != false);
                    let bounds = scene.and_then(|s| s.bounds(id)).map(|b| b.geometry).map_or(serde_json::Value::Null, |r| json!([r.x0, r.y0, r.x1, r.y1]));
                    items.push(json!({"id": id, "key": text("key").or_else(|| text("id")).unwrap_or_default(), "kind": text("kind").unwrap_or("item"), "name": metadata("name"),
                        "meta": metadata("meta"), "bounds": bounds, "drag": drag}));
                }
            }
        }
        views.push(json!({"group": group, "model": scene_model_of(doc, reactive, group), "models": models, "composition": page, "items": items}));
    }
    json!(views).to_string()
}

/// Nodes matching a filter (`agent_api::FindQuery`, plus `includeBounds`).
pub fn doc_find(app: &mut WorkerApp, query_json: String) -> String {
    let raw: serde_json::Value = match serde_json::from_str(&query_json) { Ok(v) => v, Err(e) => return err_json(e) };
    let q: iron_document::agent_api::FindQuery = match serde_json::from_value(raw.clone()) { Ok(q) => q, Err(e) => return err_json(e) };
    let bounds = raw.get("includeBounds").and_then(|b| b.as_bool()).unwrap_or(false);
    let scope: Vec<iron_document::NodeId> = q.within.iter().filter_map(|s| s.parse().ok()).collect();
    agent_current(app, &scope, bounds);
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else { return err_json("document bridge not installed") };
    match store.0.agent_find(&q) {
        Ok(a) => {
            let v = serde_json::to_value(a).expect("find serialises");
            (if bounds { with_bounds(app, v) } else { v }).to_string()
        }
        Err(e) => err_json(e),
    }
}

/// What changed after `since`, from the log (`agent_api::AgentChanges`).
pub fn doc_changes(app: &mut WorkerApp, since: u64) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else { return err_json("document bridge not installed") };
    serde_json::to_string(&store.0.agent_changes(since)).expect("changes serialise")
}

/// 2D spatial reads, after a flush (plan 1 §1.5, item 6). One of:
/// `{"ids": [...]}` each id's bounds; `{"in": comp, "rect": [x0,y0,x1,y1]}`
/// what meets the rect; `{"in": comp, "point": [x,y], "radius"?: r}` what is
/// under the point, or within `r` of it. Hits are `{"id", "bounds"}` in
/// painter order, derived items (a code model's scene) included.
pub fn spatial_query(app: &mut WorkerApp, query_json: String) -> String {
    let q: serde_json::Value = match serde_json::from_str(&query_json) { Ok(v) => v, Err(e) => return err_json(e) };
    let id = |v: &serde_json::Value| v.as_str().and_then(|s| s.parse::<iron_document::NodeId>().ok());
    let nums = |k: &str| q.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect::<Vec<_>>());
    if let Some(ids) = q.get("ids").and_then(|v| v.as_array()) {
        let ids: Vec<_> = ids.iter().filter_map(id).collect();
        agent_current(app, &ids, true);
        let out: serde_json::Map<String, serde_json::Value> = ids.iter().map(|i| (i.to_string(), bounds_json(app, *i))).collect();
        return serde_json::Value::Object(out).to_string();
    }
    let Some(comp) = q.get("in").and_then(id) else { return err_json("give ids, or in (a composition) with rect or point") };
    agent_current(app, &[comp], true);
    let world = app.world();
    let (Some(store), Some(scene)) = (world.get_resource::<crate::document_bridge::DocumentStore>(), world.get_resource::<crate::document_bridge::SpatialScene>()) else {
        return err_json("document bridge not installed");
    };
    if q.get("scene3d").is_some() {
        return inspect_meshes(world, &store.0, comp, &q).unwrap_or_else(err_json);
    }
    let roots: Vec<_> = store.0.tree().children(comp).iter().copied().collect();
    if let Some(view) = nums("report").filter(|v| v.len() == 2) {
        return layout_report(&store.0, scene, &roots, kurbo::Rect::new(0.0, 0.0, view[0], view[1])).to_string();
    }
    let (point, rect, radius) = match (nums("rect"), nums("point")) {
        (Some(r), _) if r.len() == 4 => (None, kurbo::Rect::new(r[0], r[1], r[2], r[3]), None),
        (_, Some(p)) if p.len() == 2 => {
            let r = q.get("radius").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0);
            let pt = kurbo::Point::new(p[0], p[1]);
            if r > 0.0 { (None, kurbo::Rect::new(p[0] - r, p[1] - r, p[0] + r, p[1] + r), Some((pt, r))) } else { (Some(pt), kurbo::Rect::from_points(pt, pt), None) }
        }
        _ => return err_json("rect is [x0, y0, x1, y1]; point is [x, y]"),
    };
    let hits: Vec<serde_json::Value> = scene
        .candidates(&roots, point, rect)
        .into_iter()
        .filter_map(|h| Some((h, scene.bounds(h)?.geometry)))
        .filter(|(_, b)| radius.is_none_or(|(p, r)| {
            let dx = (b.x0 - p.x).max(0.0).max(p.x - b.x1);
            let dy = (b.y0 - p.y).max(0.0).max(p.y - b.y1);
            dx * dx + dy * dy <= r * r
        }))
        .map(|(h, b)| {
            let mut hit = serde_json::json!({"id": h.to_string(), "bounds": [b.x0, b.y0, b.x1, b.y1]});
            if h.is_expanded() {
                use iron_document::agent_api::{owners, OwnerDto};
                if let Some(item) = owners(store.0.tree(), store.0.reactive(), h).into_iter().find_map(|o| match o {
                    OwnerDto::Item { models, item, .. } if !models.is_empty() => Some(item),
                    _ => None,
                }) {
                    hit["sceneItem"] = item.into();
                }
            }
            hit
        })
        .collect();
    serde_json::Value::Array(hits).to_string()
}

fn inspect_meshes(world: &World, store: &iron_document::Store, comp: iron_document::NodeId, query: &serde_json::Value) -> Result<String, String> {
    use crate::bevy_app::picking::{
        DEFAULT_NEAR, PerspectiveView, MeshGeometry, ray_hits_aabb_padded,
    };
    use iron_document::composition::{dims, Dims};
    use serde_json::json;
    let doc = store.tree();
    if comp.is_session() || dims(doc, comp) != Some(Dims::Three) {
        return Err("expected a 3D composition id".into());
    }
    let assets = world.get_resource::<crate::document_bridge::MeshAssets>().ok_or("mesh resources unavailable")?;
    let meshes = world.get_resource::<Assets<Mesh>>().ok_or("mesh data unavailable")?;
    let image_assets = world.get_resource::<crate::document_bridge::ImageAssets>();

    let mut camera_view: Option<(PerspectiveView, f64)> = None;
    let pick_ray = if let Some(camera) = query.get("camera") {
        let camera_id = camera
            .as_str()
            .and_then(|value| value.parse::<iron_document::NodeId>().ok())
            .ok_or("expected a camera in this composition")?;
        let [width, height] = serde_json::from_value::<[f32; 2]>(query["viewport"].clone()).map_err(|_| "expected [width,height]")?;
        let near_f64 = match query.get("near") {
            Some(value) if !value.is_null() => {
                let n = value.as_f64().ok_or("visibility: near must be a positive number")?;
                if !n.is_finite() || n <= 0.0 {
                    return Err("visibility: near must be a positive number".into());
                }
                n
            }
            _ => DEFAULT_NEAR as f64,
        };
        let view = PerspectiveView::from_document_camera(store, comp, camera_id, Vec2::new(width, height), near_f64 as f32)?;
        if let Some(point) = query.get("project") {
            let target = serde_json::from_value::<[f32; 3]>(point.clone()).map_err(|_| "expected world [x,y,z]")?;
            return Ok(json!(view.project(Vec3::from_array(target))?.to_array()).to_string());
        }
        if query.get("visibility").is_some() {
            camera_view = Some((view, near_f64));
            None
        } else {
            let [left, top] = serde_json::from_value::<[f32; 2]>(query["pixel"].clone()).map_err(|_| "expected pixel [x,y]")?;
            if let Some(depth) = query.get("depth") {
                let depth = depth.as_f64().ok_or("expected positive camera depth")? as f32;
                return Ok(json!(view.unproject(Vec2::new(left, top), depth)?.to_array()).to_string());
            }
            let ray = view.ray(Vec2::new(left, top))?;
            let origin_offset = (ray.origin - view.transform.translation()).length();
            Some((ray, origin_offset))
        }
    } else if let Some(input) = query.get("ray") {
        let vector = |key: &str| serde_json::from_value::<[f32; 3]>(input[key].clone()).ok().map(Vec3::from_array)
            .filter(|value| value.is_finite()).ok_or_else(|| format!("ray {key} must be three finite numbers"));
        let origin = vector("origin")?;
        let dir = Dir3::new(vector("direction")?).map_err(|_| "invalid ray direction".to_owned())?;
        Some((Ray3d::new(origin, dir), 0.0))
    } else {
        None
    };

    struct Entry<'a> {
        id: String,
        parent: Option<String>,
        asset: String,
        pose: bevy::math::Affine3A,
        min: Vec3,
        max: Vec3,
        geometry: MeshGeometry<'a>,
    }
    impl Entry<'_> {
        fn hit(&self, ray: Ray3d) -> Result<Option<crate::bevy_app::picking::MeshRayHit>, String> {
            if !ray_hits_aabb_padded(ray, self.min, self.max) { return Ok(None); }
            self.geometry.hit(ray, self.pose).map_err(|error| format!("{}: {error}", self.id))
        }
    }
    let mut entries = Vec::new();
    let mut unavailable: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for id in doc.descendants(comp) {
        if id.is_session() || !doc.live(id).is_some_and(|node| node.ty.name() == "mesh") || iron_document::expand::in_repeat_template(doc, id) { continue; }
        let asset = store.resolved(id, "mesh.asset".parse().unwrap()).and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_else(|| "torus".into());
        let cols = store.world_affine3(id).to_cols().map(|value| value as f32);
        let pose = bevy::math::Affine3A::from_cols_array(&cols);
        let geometry = match MeshGeometry::resolve(store, id, &asset, assets, meshes, image_assets) {
            Ok(geometry) => geometry,
            Err(reason) => {
                unavailable.insert(id.to_string(), reason);
                continue;
            }
        };
        let Some((min, max)) = geometry.world_aabb(pose) else {
            unavailable.insert(id.to_string(), format!("invalid mesh bounds: {id}"));
            continue;
        };
        entries.push(Entry { id: id.to_string(), parent: doc.parent_of(id).map(|p| p.to_string()), asset, pose, min, max, geometry });
    }

    if let Some((view, near_f64)) = camera_view {
        let target = query["visibility"].as_str().ok_or("visibility: expected target mesh id")?;
        let grid = match query.get("grid").and_then(|v| v.as_f64()) {
            Some(g) if g.is_finite() => (g.round() as i32).clamp(1, 8) as usize,
            _ => 4,
        };
        let Some(target_entry) = entries.iter().find(|e| e.id == target) else {
            if let Some(reason) = unavailable.get(target) {
                return Err(format!("visibility: {reason}"));
            }
            return Err(format!("visibility: {target} is not an evaluated mesh in {comp} (see iron.scene3d)"));
        };
        let projected = view.project_aabb(target_entry.min, target_entry.max)?;
        let Some(screen) = projected.screen else {
            return Ok(json!({
                "target": target,
                "status": "outside-frame",
                "reason": "behind-near-plane",
                "evidence": "geometric-samples",
                "near": near_f64,
                "screen": null,
                "inFrame": null,
                "nearClipped": projected.near_clipped,
                "depth": null,
                "counts": { "samples": 0, "nearest": 0, "occluded": 0, "miss": 0 },
                "occluders": [],
                "samples": [],
            }).to_string());
        };
        let Some(frame) = projected.in_frame else {
            return Ok(json!({
                "target": target,
                "status": "outside-frame",
                "reason": "off-screen",
                "evidence": "geometric-samples",
                "near": near_f64,
                "screen": screen,
                "inFrame": null,
                "nearClipped": projected.near_clipped,
                "depth": projected.depth,
                "counts": { "samples": 0, "nearest": 0, "occluded": 0, "miss": 0 },
                "occluders": [],
                "samples": [],
            }).to_string());
        };
        let mut samples = Vec::with_capacity(grid * grid);
        let mut blockers: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let (mut nearest_count, mut occluded_count, mut miss_count) = (0usize, 0usize, 0usize);
        for j in 0..grid {
            for i in 0..grid {
                let px = frame[0] + ((i as f32 + 0.5) / grid as f32) * (frame[2] - frame[0]);
                let py = frame[1] + ((j as f32 + 0.5) / grid as f32) * (frame[3] - frame[1]);
                let ray = view.ray(Vec2::new(px, py))?;
                let origin_offset = (ray.origin - view.transform.translation()).length();
                let mut hits: Vec<(&str, f32, Vec3)> = Vec::new();
                for entry in &entries {
                    if let Some(hit) = entry.hit(ray)?
                        && view.axial_depth(hit.point) >= view.near * (1.0 - 1e-6)
                    {
                        hits.push((entry.id.as_str(), hit.distance + origin_offset, hit.point));
                    }
                }
                hits.sort_by(|left, right| left.1.total_cmp(&right.1));
                let Some(&(_, mine_distance, mine_point)) = hits.iter().find(|h| h.0 == target) else {
                    miss_count += 1;
                    samples.push(json!({ "pixel": [px, py], "hit": "miss" }));
                    continue;
                };
                let tol = 1e-5_f32 * mine_distance.max(1.0);
                let by: Vec<&str> = hits.iter().filter(|h| h.0 != target && h.1 < mine_distance - tol).map(|h| h.0).collect();
                let tied: Vec<&str> = hits.iter().filter(|h| h.0 != target && (h.1 - mine_distance).abs() <= tol).map(|h| h.0).collect();
                for &blocker in &by {
                    *blockers.entry(blocker.to_owned()).or_insert(0) += 1;
                }
                let hit_kind = if by.is_empty() { nearest_count += 1; "nearest" } else { occluded_count += 1; "occluded" };
                let mut sample = json!({ "pixel": [px, py], "hit": hit_kind, "depth": view.axial_depth(mine_point) });
                if !by.is_empty() { sample["by"] = json!(by); }
                if !tied.is_empty() { sample["tied"] = json!(tied); }
                samples.push(sample);
            }
        }
        let mut occluders: Vec<(String, usize)> = blockers.into_iter().collect();
        occluders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        occluders.truncate(10);
        let occluders_json: Vec<serde_json::Value> = occluders.into_iter().map(|(id, samples)| json!({ "id": id, "samples": samples })).collect();
        let status = if nearest_count > 0 { "nearest" } else if occluded_count > 0 { "occluded" } else { "no-sample-hits" };
        return Ok(json!({
            "target": target,
            "status": status,
            "evidence": "geometric-samples",
            "near": near_f64,
            "screen": screen,
            "inFrame": frame,
            "nearClipped": projected.near_clipped,
            "depth": projected.depth,
            "counts": { "samples": samples.len(), "nearest": nearest_count, "occluded": occluded_count, "miss": miss_count },
            "occluders": occluders_json,
            "samples": samples,
        }).to_string());
    }

    let mut rows = Vec::new();
    for entry in entries {
        let mut row = json!({"id":entry.id, "parent":entry.parent, "asset":entry.asset, "world":entry.pose.to_cols_array(),
            "min":entry.min.to_array(), "max":entry.max.to_array()});
        if let Some((ray, origin_offset)) = pick_ray {
            let Some(hit) = entry.hit(ray)? else { continue };
            row["distance"] = json!(hit.distance + origin_offset);
            row["point"] = json!(hit.point.to_array());
            row["triangle"] = json!(hit.triangle);
        }
        rows.push(row);
    }
    if pick_ray.is_some() { rows.sort_by(|left, right| left["distance"].as_f64().partial_cmp(&right["distance"].as_f64()).unwrap_or(std::cmp::Ordering::Equal)); }
    Ok(serde_json::Value::Array(rows).to_string())
}

#[test]
fn triangle_hits_are_forward_two_sided_and_bounded() {
    use crate::bevy_app::picking::triangle_distance;
    let face = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let start = Vec3::new(0.25, 0.25, 2.0);
    assert_eq!(triangle_distance(start, -Vec3::Z, face), Some(2.0));
    assert_eq!(triangle_distance(start - Vec3::Z * 4.0, Vec3::Z, face), Some(2.0));
    assert_eq!(triangle_distance(start, Vec3::Z, face), None);
    assert_eq!(triangle_distance(start, Vec3::X, face), None);
    assert_eq!(triangle_distance(start + Vec3::X, -Vec3::Z, face), None);
    assert_eq!(triangle_distance(start, -Vec3::Z, [Vec3::ZERO; 3]), None);
}

#[test]
fn inspect_meshes_uses_validated_indexed_geometry_without_allocating_meshes() {
    use iron_document::{Actor, Dim, Op, Slot, Store, TransactionInput, Value, edit};
    use serde_json::{Value as Json, json};

    let mut store = Store::new();
    let plan = edit::plan_intents(&store, &json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "world", "dims": "3d" } },
        { "op": "create", "type": "camera", "in": "$c", "id": "$cam", "props": { "name": "cam", "transform3d.pos": [12.0, 1.0, 6.0] } },
        { "op": "create", "type": "mesh", "in": "$c", "id": "$m", "props": {
            "name": "sheet", "mesh.asset": "indexed", "transform3d.pos": [10.0, 0.0, 0.0]
        } },
    ])).unwrap();
    store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
    let (comp, cam_id, mesh_id) = (plan.aliases["$c"], plan.aliases["$cam"], plan.aliases["$m"]);
    let set_geom = |store: &mut Store, geom: Value| {
        store.apply(TransactionInput {
            label: "g".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false,
            ops: vec![Op::Set { id: mesh_id, path: "mesh.geometry".parse().unwrap(), slot: Slot::Const(geom) }],
        }).unwrap();
    };
    let series = |data: Vec<f64>| Value::series(data, Dim::NONE);
    // Off-center overlapping triangles at z = 0 (tri 0), z = 1 (tri 1), z = -1 (tri 2).
    set_geom(&mut store, Value::record("indexed", [
        ("positions", series(vec![
            1.0, 0.0,  0.0,  3.0, 0.0,  0.0,  1.0, 2.0,  0.0,
            1.0, 0.0,  1.0,  3.0, 0.0,  1.0,  1.0, 2.0,  1.0,
            1.0, 0.0, -1.0,  3.0, 0.0, -1.0,  1.0, 2.0, -1.0,
        ])),
        ("indices", series(vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0])),
    ]));

    let mut world = World::new();
    let mut meshes = Assets::<Mesh>::default();
    let cube = meshes.add(Cuboid::from_size(Vec3::ONE).mesh());
    let mesh_count_before = meshes.len();
    world.insert_resource(meshes);
    world.insert_resource(crate::document_bridge::MeshAssets {
        torus: cube.clone(), torus_bounds: Cuboid::from_size(Vec3::ONE),
        cube: cube.clone(), cylinder: cube.clone(), sphere: cube,
        material: Handle::default(), gas_material: Handle::default(),
    });

    // Off-center bounds include local center offset + node translation [10, 0, 0].
    let listed: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({})).unwrap()).unwrap();
    assert_eq!(listed[0]["min"], json!([11.0, 0.0, -1.0]));
    assert_eq!(listed[0]["max"], json!([13.0, 2.0, 1.0]));

    // Nearest triangle index is preserved from both directions without creating Bevy Mesh assets.
    let front: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({
        "ray": { "origin": [11.5, 0.5, 5.0], "direction": [0.0, 0.0, -1.0] }
    })).unwrap()).unwrap();
    assert_eq!(front[0]["triangle"], json!(1));
    assert_eq!(front[0]["distance"], json!(4.0));
    assert_eq!(front[0]["point"], json!([11.5, 0.5, 1.0]));

    let back: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({
        "ray": { "origin": [11.5, 0.5, -5.0], "direction": [0.0, 0.0, 1.0] }
    })).unwrap()).unwrap();
    assert_eq!(back[0]["triangle"], json!(2));
    assert_eq!(back[0]["distance"], json!(4.0));
    assert_eq!(back[0]["point"], json!([11.5, 0.5, -1.0]));

    let miss: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({
        "ray": { "origin": [0.0, 0.0, 5.0], "direction": [0.0, 0.0, -1.0] }
    })).unwrap()).unwrap();
    assert_eq!(miss, json!([]));
    assert_eq!(world.resource::<Assets<Mesh>>().len(), mesh_count_before);

    // Invalid geometry is isolated from scene listings while targeted visibility reports the specific failure.
    for (invalid, expected) in [
        (Value::record("indexed", [("positions", series(vec![0.0; 9])), ("indices", series(vec![0.0, 1.0, 3.0]))]), "vertex index 3 out of range"),
        (Value::record("indexed", [("positions", series(vec![0.0; 9])), ("indices", series(vec![0.0, 1.0, 2.0])), ("normals", series(vec![0.0; 3]))]), "invalid geometry.normals length"),
        (Value::record("indexed", [("positions", series(vec![0.0; 9])), ("indices", series(vec![0.0, 1.0, 2.0])), ("normals", Value::list(vec![]))]), "geometry.normals must be a numeric series"),
        (Value::record("indexed", [("positions", series(vec![0.0; 9])), ("indices", series(vec![0.0, 1.0, 2.0])), ("colors", series(vec![1.5; 12]))]), "geometry.colors values must be in [0, 1]"),
    ] {
        set_geom(&mut store, invalid);
        let listed: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({})).unwrap()).unwrap();
        assert_eq!(listed, json!([]));
        let err = inspect_meshes(&world, &store, comp, &json!({
            "camera": cam_id.to_string(),
            "viewport": [400, 300],
            "visibility": mesh_id.to_string(),
        })).unwrap_err();
        assert!(err.starts_with(&format!("visibility: invalid indexed geometry: {mesh_id}: ")), "{err}");
        assert!(err.contains(expected), "expected {expected:?} in {err:?}");
    }
}

#[test]
fn inspect_meshes_isolates_invalid_and_unloaded_meshes_and_uses_exact_bounds() {
    use base64::Engine;
    use iron_document::{Actor, Dim, Op, Slot, Store, TransactionInput, Value, edit};
    use serde_json::{Value as Json, json};

    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, 40, 20);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let data: Vec<u8> = (0..(40 * 20)).flat_map(|_| [255u8, 0, 0, 255]).collect();
        writer.write_image_data(&data).unwrap();
    }
    let hash = crate::document_bridge::image_plane_sha256_for_test(&png_bytes);
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);

    let mut store = Store::new();
    let plan = edit::plan_intents(&store, &json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "world", "dims": "3d" } },
        { "op": "create", "type": "camera", "in": "$c", "id": "$cam", "props": { "name": "cam", "transform3d.pos": [0.0, 0.0, 6.0] } },
        { "op": "create", "type": "mesh", "in": "$c", "id": "$cube", "props": {
            "name": "cube", "mesh.asset": "cube", "transform3d.pos": [0.0, 0.0, 0.0]
        } },
        { "op": "create", "type": "mesh", "in": "$c", "id": "$bad_indexed", "props": {
            "name": "bad", "mesh.asset": "indexed", "transform3d.pos": [0.0, 0.0, 2.0]
        } },
        { "op": "create", "type": "mesh", "in": "$c", "id": "$img", "props": {
            "name": "front-img", "mesh.asset": "image", "mesh.image": hash,
            "mesh.image_width": 40, "mesh.image_height": 20, "transform3d.pos": [0.0, 0.0, 2.0]
        } },
        { "op": "create", "type": "mesh", "in": "$c", "id": "$bad_crop", "props": {
            "name": "bad-crop", "mesh.asset": "image", "mesh.image": hash,
            "mesh.image_width": 40, "mesh.image_height": 20, "transform3d.pos": [4.0, 0.0, 0.0]
        } },
    ])).unwrap();
    store.apply(TransactionInput { label: "seed".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
    let comp = plan.aliases["$c"];
    let cam = plan.aliases["$cam"];
    let cube = plan.aliases["$cube"];
    let bad_indexed = plan.aliases["$bad_indexed"];
    let img = plan.aliases["$img"];
    let bad_crop = plan.aliases["$bad_crop"];

    // Make `$bad_indexed` malformed and `$bad_crop` evaluate to an invalid formula-driven crop (0.8 > 0.5).
    store.apply(TransactionInput {
        label: "invalid".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false,
        ops: vec![
            Op::Set {
                id: bad_indexed,
                path: "mesh.geometry".parse().unwrap(),
                slot: Slot::Const(Value::record("indexed", [
                    ("positions", Value::series(vec![0.0; 9], Dim::NONE)),
                    ("indices", Value::series(vec![0.0, 1.0, 9.0], Dim::NONE)),
                ])),
            },
            Op::Set {
                id: bad_crop,
                path: "mesh.crop_right".parse().unwrap(),
                slot: Slot::Const(Value::Number(0.5)),
            },
            Op::Set {
                id: bad_crop,
                path: "mesh.crop_left".parse().unwrap(),
                slot: Slot::bound(iron_document::expr::Expr::parse("0.8").unwrap()),
            },
        ],
    }).unwrap();

    let mut world = World::new();
    let mut meshes = Assets::<Mesh>::default();
    let cube_mesh = meshes.add(Cuboid::from_size(Vec3::ONE).mesh());
    world.insert_resource(meshes);
    world.insert_resource(crate::document_bridge::MeshAssets {
        torus: cube_mesh.clone(), torus_bounds: Cuboid::from_size(Vec3::ONE),
        cube: cube_mesh.clone(), cylinder: cube_mesh.clone(), sphere: cube_mesh,
        material: Handle::default(), gas_material: Handle::default(),
    });
    world.init_resource::<crate::document_bridge::ImageAssets>();

    // Before image bytes load: malformed meshes and unloaded image do not suppress or occlude the valid cube.
    let listed: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({})).unwrap()).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["id"], json!(cube.to_string()));

    let ray_hits: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({
        "ray": { "origin": [0.0, 0.0, 6.0], "direction": [0.0, 0.0, -1.0] }
    })).unwrap()).unwrap();
    assert_eq!(ray_hits.as_array().unwrap().len(), 1);
    assert_eq!(ray_hits[0]["id"], json!(cube.to_string()));

    let cube_vis: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({
        "camera": cam.to_string(), "viewport": [400, 300], "visibility": cube.to_string(), "grid": 3
    })).unwrap()).unwrap();
    assert_eq!(cube_vis["status"], json!("nearest"));
    assert_eq!(cube_vis["occluders"], json!([]));

    // Targeting each unavailable mesh directly names the affected object and reason.
    let bad_idx_err = inspect_meshes(&world, &store, comp, &json!({
        "camera": cam.to_string(), "viewport": [400, 300], "visibility": bad_indexed.to_string()
    })).unwrap_err();
    assert!(bad_idx_err.contains(&bad_indexed.to_string()) && bad_idx_err.contains("vertex index 9 out of range"), "{bad_idx_err}");
    let bad_crop_err = inspect_meshes(&world, &store, comp, &json!({
        "camera": cam.to_string(), "viewport": [400, 300], "visibility": bad_crop.to_string()
    })).unwrap_err();
    assert!(bad_crop_err.contains(&bad_crop.to_string()) && bad_crop_err.contains("invalid image plane"), "{bad_crop_err}");
    let unloaded_err = inspect_meshes(&world, &store, comp, &json!({
        "camera": cam.to_string(), "viewport": [400, 300], "visibility": img.to_string()
    })).unwrap_err();
    assert!(unloaded_err.contains(&img.to_string()) && unloaded_err.contains("image asset not loaded"), "{unloaded_err}");

    // Supply PNG bytes: `$img` now participates in bounds, raycast and occlusion while malformed neighbors stay isolated.
    world.resource_mut::<crate::document_bridge::ImageAssets>().insert(&hash, &b64).unwrap();
    let listed: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({})).unwrap()).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 2);
    let img_row = listed.as_array().unwrap().iter().find(|r| r["id"] == json!(img.to_string())).unwrap();
    assert_eq!(img_row["min"], json!([-1.0, -0.5, 2.0]));
    assert_eq!(img_row["max"], json!([1.0, 0.5, 2.0]));

    let ray_hits: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({
        "ray": { "origin": [0.0, 0.0, 6.0], "direction": [0.0, 0.0, -1.0] }
    })).unwrap()).unwrap();
    assert_eq!(ray_hits[0]["id"], json!(img.to_string()));
    assert_eq!(ray_hits[0]["distance"], json!(4.0));
    assert_eq!(ray_hits[1]["id"], json!(cube.to_string()));

    let cube_vis_after: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({
        "camera": cam.to_string(), "viewport": [400, 300], "visibility": cube.to_string(), "grid": 3
    })).unwrap()).unwrap();
    assert_eq!(cube_vis_after["status"], json!("occluded"));
    assert_eq!(cube_vis_after["occluders"][0]["id"], json!(img.to_string()));

    // Flipped transform on `$img` preserves exact bounds and two-sided ray hits.
    store.apply(TransactionInput {
        label: "flip".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false,
        ops: vec![Op::Set { id: img, path: "transform3d.scale".parse().unwrap(), slot: Slot::Const(Value::Vec3([-1.0, 1.0, 1.0])) }],
    }).unwrap();
    let flipped_hits: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({
        "ray": { "origin": [0.25, 0.1, 6.0], "direction": [0.0, 0.0, -1.0] }
    })).unwrap()).unwrap();
    assert_eq!(flipped_hits[0]["id"], json!(img.to_string()));
    assert_eq!(flipped_hits[0]["distance"], json!(4.0));

    // Rotated indexed triangle produces exact vertex world AABB (tighter than rotating its local box).
    store.apply(TransactionInput {
        label: "rot_tri".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false,
        ops: vec![
            Op::Set {
                id: bad_indexed,
                path: "mesh.geometry".parse().unwrap(),
                slot: Slot::Const(Value::record("indexed", [
                    ("positions", Value::series(vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0], Dim::NONE)),
                    ("indices", Value::series(vec![0.0, 1.0, 2.0], Dim::NONE)),
                ])),
            },
            Op::Set {
                id: bad_indexed,
                path: "transform3d.rot".parse().unwrap(),
                slot: Slot::Const(Value::Vec3([0.0, 0.0, std::f64::consts::FRAC_PI_4])),
            },
        ],
    }).unwrap();
    let listed: Json = serde_json::from_str(&inspect_meshes(&world, &store, comp, &json!({})).unwrap()).unwrap();
    let tri_row = listed.as_array().unwrap().iter().find(|r| r["id"] == json!(bad_indexed.to_string())).unwrap();
    let max_y = tri_row["max"][1].as_f64().unwrap();
    assert!((max_y - std::f64::consts::SQRT_2).abs() < 1e-4, "expected exact rotated max.y ≈ √2, got {max_y}");
}

/// What a page's layout gets wrong, from the spatial index (bitter-lesson
/// `BL-16`), for the agent after each commit: texts that overlap, texts
/// running past their container, what runs past the view's edge, and the
/// largest empty part of the view.
fn layout_report(store: &iron_document::Store, scene: &crate::document_bridge::SpatialScene, roots: &[iron_document::NodeId], view: kurbo::Rect) -> serde_json::Value {
    use iron_document::facet::FacetKind;
    use kurbo::Shape;
    use serde_json::json;
    let doc = store.tree();
    let num = |id: iron_document::NodeId, leaf: &str, d: f64| store.resolved(id, leaf.parse().expect("declared")).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(d);
    let word = |id: iron_document::NodeId, leaf: &str| store.resolved(id, leaf.parse().expect("declared")).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    let world_of = |id: iron_document::NodeId| scene.world_affine(id).unwrap_or_else(|| kurbo::Affine::new(store.world_affine(id).0));
    let clip_of = |id: iron_document::NodeId| -> Option<kurbo::Rect> {
        let mut clip: Option<kurbo::Rect> = None;
        let mut at = doc.parent_of(id);
        while let Some(anc) = at {
            if let Some(f) = iron_document::appearance::ClipFrame::read(store, anc) {
                let r = world_of(anc).transform_rect_bbox(kurbo::Rect::new(0.0, 0.0, f.w, f.h));
                clip = Some(match clip { Some(c) => c.intersect(r), None => r });
            }
            at = doc.parent_of(anc);
        }
        clip
    };
    let text_ink = |id: iron_document::NodeId| -> Option<kurbo::Rect> {
        if num(id, "appearance.opacity", 1.0) <= 0.01 || num(id, "fill.opacity", 1.0) <= 0.01 {
            return None;
        }
        let m = iron_document::text::measure(store, id);
        let local = if !m.layout.outline.elements().is_empty() {
            m.layout.outline.bounding_box() + m.offset
        } else {
            let runs = m.layout.run_placements();
            if runs.is_empty() { return None; }
            let x0 = runs.iter().map(|r| r.x).fold(f64::INFINITY, f64::min);
            let x1 = runs.iter().map(|r| r.x + r.advance).fold(f64::NEG_INFINITY, f64::max);
            kurbo::Rect::new(x0, 0.0, x1, m.layout.height) + m.offset
        };
        let r = world_of(id).transform_rect_bbox(local);
        (r.width() > 0.5 && r.height() > 0.5).then_some(r)
    };
    let content = |id: iron_document::NodeId| store.resolved(id, "text.content".parse().expect("declared")).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    let mut all = Vec::new();
    let mut texts: Vec<(iron_document::NodeId, kurbo::Rect, kurbo::Rect)> = Vec::new();
    for h in scene.candidates(roots, None, kurbo::Rect::new(-1e7, -1e7, 1e7, 1e7)) {
        let Some(b) = scene.bounds(h).map(|x| x.geometry) else { continue };
        let clip = clip_of(h);
        let is_text = doc.ty_of(h).is_some_and(|t| t.name() == "text");
        let base = if is_text {
            if content(h).trim().is_empty() { continue; }
            let Some(ink) = text_ink(h) else { continue };
            let vis = match clip { Some(c) => ink.intersect(c), None => ink };
            texts.push((h, ink, vis));
            ink
        } else {
            b
        };
        let vis = match clip { Some(c) => base.intersect(c), None => base };
        if vis.width() > 0.5 && vis.height() > 0.5 {
            all.push((h, vis));
        }
    }
    let r1 = |x: f64| (x * 10.0).round() / 10.0;
    let rect = |b: kurbo::Rect| json!([r1(b.x0), r1(b.y0), r1(b.x1), r1(b.y1)]);
    // Texts overlapping by a fifth of the smaller or more: a sweep along x.
    let mut by_x: Vec<(iron_document::NodeId, kurbo::Rect)> = texts.iter().filter(|(_, _, v)| v.width() > 0.5 && v.height() > 0.5).map(|(id, _, v)| (*id, *v)).collect();
    by_x.sort_by(|a, b| a.1.x0.total_cmp(&b.1.x0));
    let mut overlaps = Vec::new();
    let mut count = 0;
    for (i, (a, ab)) in by_x.iter().enumerate() {
        for (b, bb) in by_x[i + 1..].iter().take_while(|(_, bb)| bb.x0 < ab.x1) {
            let meet = ab.intersect(*bb);
            if meet.width() <= 0.0 || meet.height() <= 0.0 || meet.area() < 0.2 * ab.area().min(bb.area()) {
                continue;
            }
            count += 1;
            if overlaps.len() < 12 {
                overlaps.push(json!({ "texts": [content(*a), content(*b)], "ids": [a.to_string(), b.to_string()], "at": rect(meet) }));
            }
        }
    }
    // Texts running past their container: a clip frame, a placed part's box, or a fixed-size layout group.
    let mut clipped = Vec::new();
    let mut clipped_count = 0;
    for &(id, ink, _) in &texts {
        let mut at = doc.parent_of(id);
        while let Some(anc) = at {
            let ty = doc.ty_of(anc).map_or("", |t| t.name());
            if ty == "composition" { break; }
            let bounds = if let Some(f) = iron_document::appearance::ClipFrame::read(store, anc) {
                Some((world_of(anc).transform_rect_bbox(kurbo::Rect::new(0.0, 0.0, f.w, f.h)), true, true, false))
            } else if ty == "use" && doc.has(anc, FacetKind::Size) {
                let (w, h) = (num(anc, "size.w", 0.0), num(anc, "size.h", 0.0));
                (w > 0.5 || h > 0.5).then(|| (world_of(anc).transform_rect_bbox(kurbo::Rect::new(0.0, 0.0, w.max(1.0), h.max(1.0))), w > 0.5, h > 0.5, w > 0.5 && h > 0.5))
            } else if ty == "group" && doc.has(anc, FacetKind::Layout) {
                let (fw, fh) = (word(anc, "layout.sizing_w") == "fixed", word(anc, "layout.sizing_h") == "fixed");
                let (w, h) = (num(anc, "size.w", 0.0), num(anc, "size.h", 0.0));
                ((fw && w > 0.5) || (fh && h > 0.5)).then(|| (world_of(anc).transform_rect_bbox(kurbo::Rect::new(0.0, 0.0, w.max(1.0), h.max(1.0))), fw, fh, false))
            } else {
                None
            };
            if let Some((cb, chk_x, chk_y, must_meet)) = bounds {
                let meets = !must_meet || { let m = ink.intersect(cb); m.width() > 0.0 && m.height() > 0.0 };
                if meets {
                    let sides = [
                        (chk_x, "left", cb.x0 - ink.x0), (chk_x, "right", ink.x1 - cb.x1),
                        (chk_y, "top", cb.y0 - ink.y0), (chk_y, "bottom", ink.y1 - cb.y1),
                    ];
                    if let Some((_, side, by)) = sides.into_iter().filter(|(on, _, d)| *on && *d > 2.0).max_by(|a, b| a.2.total_cmp(&b.2)) {
                        clipped_count += 1;
                        if clipped.len() < 12 {
                            clipped.push(json!({ "text": content(id), "id": id.to_string(), "container": anc.to_string(), "side": side, "by": r1(by) }));
                        }
                        break;
                    }
                }
            }
            at = doc.parent_of(anc);
        }
    }
    // Past the view: by side, the furthest reach and a few of what reaches it.
    let mut past = Vec::new();
    for (side, out) in [
        ("right", Box::new(|b: &kurbo::Rect| b.x1 - view.x1) as Box<dyn Fn(&kurbo::Rect) -> f64>),
        ("bottom", Box::new(|b: &kurbo::Rect| b.y1 - view.y1)),
        ("left", Box::new(|b: &kurbo::Rect| view.x0 - b.x0)),
        ("top", Box::new(|b: &kurbo::Rect| view.y0 - b.y0)),
    ] {
        let over: Vec<_> = all.iter().filter(|(_, b)| out(b) > 1.0).collect();
        if let Some(most) = over.iter().map(|(_, b)| out(b)).reduce(f64::max) {
            let examples: Vec<String> = over.iter().take(4).map(|(id, _)| match content(*id) { t if !t.is_empty() => format!("{id} \"{t}\""), _ => id.to_string() }).collect();
            past.push(json!({ "side": side, "by": r1(most), "items": over.len(), "examples": examples }));
        }
    }
    // The largest empty rectangle of a 32 × 20 grid over the view.
    let (cols, rows) = (32usize, 20usize);
    let (cw, ch) = (view.width() / cols as f64, view.height() / rows as f64);
    let mut full = vec![false; cols * rows];
    for (_, b) in &all {
        let c0 = ((b.x0 - view.x0) / cw).floor().max(0.0) as usize;
        let c1 = (((b.x1 - view.x0) / cw).ceil() as usize).min(cols);
        let r0 = ((b.y0 - view.y0) / ch).floor().max(0.0) as usize;
        let r1 = (((b.y1 - view.y0) / ch).ceil() as usize).min(rows);
        for r in r0..r1 {
            for c in c0..c1 {
                full[r * cols + c] = true;
            }
        }
    }
    let mut best = (0usize, kurbo::Rect::ZERO);
    let mut height = vec![0usize; cols];
    for r in 0..rows {
        for c in 0..cols {
            height[c] = if full[r * cols + c] { 0 } else { height[c] + 1 };
        }
        for c in 0..cols {
            let mut h = usize::MAX;
            for c2 in c..cols {
                h = h.min(height[c2]);
                if h == 0 {
                    break;
                }
                let area = h * (c2 - c + 1);
                if area > best.0 {
                    let (x0, y0) = (view.x0 + c as f64 * cw, view.y0 + (r + 1 - h) as f64 * ch);
                    best = (area, kurbo::Rect::new(x0, y0, x0 + (c2 - c + 1) as f64 * cw, view.y0 + (r + 1) as f64 * ch));
                }
            }
        }
    }
    let share = best.0 as f64 / (cols * rows) as f64;
    json!({
        "view": rect(view),
        "overlappingTexts": overlaps, "overlapCount": count,
        "clippedTexts": clipped, "clippedCount": clipped_count,
        "pastEdge": past,
        "largestEmpty": (share >= 0.15).then(|| json!({ "rect": rect(best.1), "share": (share * 100.0).round() / 100.0 })),
    })
}

/// Planning cannot mutate. Only a commit carries a label and a version guard.
#[derive(Clone, serde::Deserialize)]
pub struct CommitRequest {
    label: String,
    intents: Vec<serde_json::Value>,
    expect_version: Option<u64>,
}

pub fn tx_apply(app: &mut WorkerApp, request: CommitRequest, instance: String) -> String {
    transaction(app, request.intents, instance, Some(request.label), request.expect_version)
}

pub fn tx_plan(app: &mut WorkerApp, intents: Vec<serde_json::Value>, instance: String) -> String {
    transaction(app, intents, instance, None, None)
}

fn transaction(app: &mut WorkerApp, intents: Vec<serde_json::Value>, instance: String, label: Option<String>, expect_version: Option<u64>) -> String {
    if let Err(reply) = check_instance(app, &instance) {
        return reply;
    }
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return err_json("document bridge not installed") };
    let version = store.0.authored().version().0;
    if expect_version.is_some_and(|expected| expected != version) {
        return serde_json::json!({"ok":false, "version":version, "error":"document changed; reread before committing"}).to_string();
    }
    let plan = match iron_document::edit::plan_intents(&store.0, &serde_json::Value::Array(intents)) {
        Ok(p) => p,
        Err(iron_document::edit::Failure::Errors(errors)) => return serde_json::json!({"ok": false, "version": version, "errors": errors}).to_string(),
        Err(f) => return serde_json::json!({"ok": false, "version": version, "errors": [{"op": null, "kind": "question", "message": f.message()}]}).to_string(),
    };
    let Some(label) = label else {
        return serde_json::json!({"ok":true, "version":version, "verbs":plan.verbs, "operations":plan.ops.len()}).to_string();
    };
    let input = iron_document::TransactionInput { label, actor: iron_document::Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: plan.exact };
    let result = match store.0.apply(input) {
        Ok(applied) => serde_json::json!({"ok": true, "version": applied.version.0, "aliases": plan.aliases, "solver": applied.solver, "models": store.0.committed_models(applied.version)}),
        Err(errors) => {
            // An op's error, as the intent that wrote it.
            let errors: Vec<serde_json::Value> = errors.iter().map(|e| {
                let mut v = serde_json::to_value(e).unwrap_or_default();
                if let Some(op) = v.get("op").and_then(|o| o.as_u64()) {
                    v["op"] = plan.op_verb.get(op as usize).map_or(serde_json::Value::Null, |i| (*i).into());
                }
                v
            }).collect();
            serde_json::json!({"ok": false, "version": version, "errors": errors})
        }
    };
    if let Some(mut active) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active.remaining_frames = 10;
    }
    result.to_string()
}

/// The component library (bitter-lesson `BL-1`): `[{name, title, about}]`,
/// the standard parts and the document's own definitions.
pub fn library_list(app: &mut WorkerApp) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else { return "[]".into() };
    serde_json::to_string(&iron_document::library::catalogue(store.0.tree())).expect("catalogue serialises")
}

/// One definition's interface as TypeScript: `{"ok", "text"}` or `{"ok": false, "error"}`.
pub fn library_describe(app: &mut WorkerApp, name: String) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else { return err_json("document bridge not installed") };
    match iron_document::library::describe(&store.0, &name) {
        Ok(text) => serde_json::json!({"ok": true, "text": text}).to_string(),
        Err(e) => err_json(e),
    }
}

/// Frames from each code model's input change to its answer's publication,
/// since the last call (bitter-lesson BL-11's latency test): `{ lags: [[node,
/// frames]], late }`, `late` the requests made after the tools in a frame.
pub fn query_lags(app: &mut WorkerApp) -> String {
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return err_json("document bridge not installed") };
    let (lags, late) = store.bypass_change_detection().0.take_query_latency();
    let lags: Vec<serde_json::Value> = lags.into_iter().map(|(n, f)| serde_json::json!([n.to_string(), f])).collect();
    serde_json::json!({ "lags": lags, "late": late }).to_string()
}

/// Whether code models have answered their newest input: `{"done", "seq", "models":
/// [{id, status, busy, published, error?, sceneItems, dataKeys, warnings?}]}`. A host waits by
/// subscribing to it, so it is asked again as the models' leaves change.
/// An empty `nodes` asks for every live runtime code model in the store (authored
/// and derived kernels across non-library roots, never definition blueprints).
/// Any other node stands for the live code models a write to it reaches. Each
/// model says whether it is `busy` and the newest request it has `published`
/// an answer to; `seq` is the newest request made.
pub fn settled(app: &mut WorkerApp, nodes: Vec<String>) -> String {
    let all_live = nodes.is_empty();
    let raw_ids: Vec<iron_document::NodeId> = nodes.into_iter().filter_map(|n| n.parse().ok()).collect();
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return err_json("document bridge not installed") };
    if !raw_ids.is_empty() {
        store.0.pull_nodes(&raw_ids);
    }
    let ids = if all_live {
        store.0.live_code_models()
    } else {
        store.0.code_models_reading(&raw_ids)
    };
    if !ids.is_empty() {
        store.0.pull_nodes(&ids);
    }
    use iron_document::Value;
    let leaf = |id, path: &str| path.parse::<iron_document::LeafPath>().ok().and_then(|p| store.0.resolved(id, p));
    let mut done = true;
    let models: Vec<serde_json::Value> = ids.iter().map(|id| {
        let n = id.to_string();
        let status = leaf(*id, "query.status").as_ref().map(iron_document::query::to_plain).unwrap_or_default();
        let value = leaf(*id, "query.value");
        let error = leaf(*id, "query.error").as_ref().map(iron_document::query::to_plain).unwrap_or_default();
        let st = status.as_str().unwrap_or("");
        let busy = store.0.query_busy(*id) || st == "pending" || st == "idle" || st.is_empty();
        done &= !busy;
        // A status subscription must stay independent of the number of samples.
        let field = |key| value.as_ref().and_then(|v| v.field(key));
        let data_keys = match field("data") {
            Some(Value::Record { shape, .. }) => shape.keys(),
            _ => &[],
        };
        let items = field("scene").and_then(Value::len).unwrap_or(0);
        let mut m = serde_json::json!({"id": n, "status": status, "busy": busy, "published": store.0.query_published(*id), "sceneItems": items, "dataKeys": data_keys});
        if error.as_str().is_some_and(|e| !e.is_empty()) { m["error"] = error; }
        if let Some(w) = field("warnings").map(iron_document::query::to_plain).filter(|w| w.as_array().is_some_and(|a| !a.is_empty())) { m["warnings"] = w; }
        m
    }).collect();
    serde_json::json!({"done": done, "seq": store.0.query_seq(), "models": models}).to_string()
}

#[cfg(test)]
mod settled_tests {
    use super::*;
    use iron_document::{Actor, NodeId, Store, TransactionInput, TypeId, edit, query};
    use serde_json::{Value as Json, json};

    fn app_with(store: Store) -> WorkerApp {
        let mut app = bevy::prelude::App::new();
        app.insert_resource(crate::document_bridge::DocumentStore(store));
        WorkerApp::new(app, bevy::prelude::Entity::PLACEHOLDER)
    }

    fn apply(store: &mut Store, intents: Json) -> std::collections::BTreeMap<String, NodeId> {
        let plan = edit::plan_intents(store, &intents).unwrap_or_else(|e| panic!("{}", e.message()));
        store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        plan.aliases
    }

    fn parse_settled(app: &mut WorkerApp, nodes: Vec<String>) -> Json {
        serde_json::from_str(&settled(app, nodes)).unwrap()
    }

    #[test]
    fn settled_empty_waits_for_real_plot_derived_kernels_and_skips_library_blueprints() {
        let mut store = Store::new();
        let aliases = apply(&mut store, json!([
            { "op": "create", "type": "composition", "id": "$c", "props": { "name": "C", "dims": "2d" } },
            { "op": "place", "def": "std:plot", "in": "$c", "id": "$p", "props": {
                "name": "bode", "x": 40, "y": 40, "w": 420, "h": 240,
                "data": { "bind": "record(x: series(0, 1, 2), y: series(0, 1, 4))" },
                "xKey": "x", "columns": { "bind": "list('y')" },
            } },
            { "op": "place", "def": "std:plot_line", "in": "$p", "id": "$line", "props": {
                "name": "y", "frame": { "bind": "$p.frame" }, "dataKey": "y",
            } },
        ]));
        // Mirror `preview.ts` (`documentLoad`) + `motion::observe` (`set_observe_all(false)`).
        let mut loaded = Store::load(&store.save()).unwrap();
        loaded.set_observe_all(false);
        let (blueprints, derived): (Vec<String>, Vec<String>) = {
            let doc = loaded.tree();
            let lib = doc.root_of_type(TypeId::lookup("library").unwrap()).unwrap();
            let bps = doc.descendants(lib).into_iter()
                .filter(|&id| doc.ty_of(id).is_some_and(|t| t.name() == "code_model"))
                .map(|id| id.to_string()).collect();
            let der = doc.descendants(aliases["$p"]).into_iter()
                .filter(|&id| id.is_expanded() && doc.ty_of(id).is_some_and(|t| t.name() == "code_model"))
                .map(|id| id.to_string()).collect();
            (bps, der)
        };
        assert!(blueprints.len() >= 2 && derived.len() == 2);

        let mut app = app_with(loaded);
        // Before kernels answer, `settled([])` reports the derived kernels as busy and excludes blueprints.
        let before = parse_settled(&mut app, vec![]);
        assert_eq!(before["done"], json!(false));
        let mut reported: Vec<String> = before["models"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap().to_owned()).collect();
        reported.sort();
        let mut expected = derived.clone();
        expected.sort();
        assert_eq!(reported, expected);
        assert!(before["models"].as_array().unwrap().iter().all(|m| m["busy"] == json!(true)));
        // Explicitly passing a library blueprint id never hangs `settled`.
        let bp_res = parse_settled(&mut app, blueprints.clone());
        assert_eq!(bp_res["done"], json!(true));
        assert_eq!(bp_res["models"], json!([]));

        // Drive the store's query loop to completion as the worker does.
        let mut now = 0.0;
        for _ in 0..4 {
            let due = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>().0.advance_queries(now);
            now += 0.1;
            if due.is_empty() { break; }
            let mut ds = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>();
            for req in due {
                assert!(!blueprints.contains(&req.node.to_string()), "blueprint must not be requested");
                let payload = query::from_plain(&json!({ "data": { "d": "M 0 0 L 10 10", "ml": 40, "mt": 20, "aw": 360, "ah": 180 }, "scene": [] }));
                assert!(ds.0.resolve_query(req.node, req.seq, Ok(payload)));
            }
        }
        let after = parse_settled(&mut app, vec![]);
        assert_eq!(after["done"], json!(true), "{after}");
        assert!(after["models"].as_array().unwrap().iter().all(|m| m["busy"] == json!(false) && m["status"] == json!("ready")));

        let read = |app: &mut WorkerApp, path: &str| -> Json {
            serde_json::from_str(&super::document_leaf_json(app, derived.clone(), path.into())).unwrap()
        };
        let full = read(&mut app, "query.value");
        let data = read(&mut app, "query.value.data");
        let field = read(&mut app, "query.value.data.ml");
        let missing = read(&mut app, "query.value.data.absent");
        for id in &derived {
            assert_eq!(data[id], full[id]["data"]);
            assert_eq!(field[id], json!(40.0));
            assert!(missing[id].is_null());
        }

        // Editing an input on the placed plot while unobserved immediately marks `settled([])` busy again.
        {
            let mut ds = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>();
            apply(&mut ds.0, json!([{ "op": "set", "id": aliases["$p"].to_string(), "props": { "title": "Updated" } }]));
        }
        let edited = parse_settled(&mut app, vec![]);
        assert_eq!(edited["done"], json!(false), "plot kernel must be busy after input change: {edited}");

        // Removing the placed plot while leaving the library definitions must not hang `settled([])`.
        let snap = {
            let mut ds = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>();
            apply(&mut ds.0, json!([{ "op": "delete", "id": aliases["$p"].to_string() }]));
            ds.0.save()
        };
        let mut blueprint_only = Store::load(&snap).unwrap();
        blueprint_only.set_observe_all(false);
        let mut bp_app = app_with(blueprint_only);
        let bp_only_res = parse_settled(&mut bp_app, vec![]);
        assert_eq!(bp_only_res["done"], json!(true));
        assert_eq!(bp_only_res["models"], json!([]));
    }

    #[test]
    fn agent_writes_are_bound_to_one_store_even_at_the_same_version() {
        use crate::document_bridge::{DocumentOrigin, PendingLoad};
        let scope = Some(iron_document::ScopeId::from_u128(7));
        let mut app = app_with(Store::new());
        let origin = DocumentOrigin::for_scope(scope);
        let original = origin.instance.clone();
        let replacement = DocumentOrigin::for_scope(scope);
        assert_eq!(origin.clipboard, replacement.clipboard);
        assert_ne!(original, replacement.instance);
        app.world_mut().insert_resource(origin);
        let request: super::CommitRequest = serde_json::from_value(json!({"label":"create","expect_version":0,"intents":[{"op":"create","type":"composition","props":{"name":"A","dims":"2d"}}]})).unwrap();
        app.world_mut().insert_resource(PendingLoad(Some(Store::new())));
        assert!(super::tx_apply(&mut app, request.clone(), original.clone()).contains("replaced"));
        app.world_mut().insert_resource(PendingLoad(None));
        app.world_mut().insert_resource(replacement);
        assert!(super::tx_apply(&mut app, request.clone(), original.clone()).contains("replaced"));
        assert!(super::agent_undo(&mut app, original.clone()).contains("replaced"));
        assert!(super::document_apply(&mut app, "{}".into(), 0, original).contains("replaced"));
        let target: Json = serde_json::from_str(&super::document_version(&mut app)).unwrap();
        assert_eq!(target["version"], 0);
        let applied: Json = serde_json::from_str(&super::tx_apply(&mut app, request, target["instance"].as_str().unwrap().into())).unwrap();
        assert_eq!(applied["ok"], true, "{applied}");
        let undone: Json = serde_json::from_str(&super::agent_undo(&mut app, target["instance"].as_str().unwrap().into())).unwrap();
        assert_eq!(undone["ok"], true, "{undone}");
    }

    #[test]
    fn scene_views_preserve_multiple_placements_beyond_find_limit() {
        let mut store = Store::new();
        let mut intents = vec![
            json!({"op":"create","type":"composition","id":"$c","props":{"name":"Main","dims":"2d"}}),
            json!({"op":"create","type":"code_model","id":"$m","in":"$c","props":{"name":"m","model":"code:js","source":"run()","debounce":0,"input":{"bind":"record()"}}}),
        ];
        for i in 0..505 {
            intents.push(json!({"op":"create","type":"group","in":"$c","props":{"name":format!("g{i}"),"repeat.each":{"bind":"get($m, 'scene', list())"}}}));
        }
        apply(&mut store, Json::Array(intents));
        let mut app = app_with(store);
        let views: Vec<Json> = serde_json::from_str(&super::scene_views(&mut app, false, None)).unwrap();
        assert_eq!(views.len(), 505);
        assert_eq!(views[0]["model"], views[504]["model"]);
        assert_ne!(views[0]["group"], views[504]["group"]);
    }

    /// A store with the spatial projection installed, as `spatial_query` reads it.
    fn scene_app(store: Store) -> WorkerApp {
        let mut app = app_with(store);
        app.world_mut().init_resource::<crate::document_bridge::SpatialScene>();
        app.world_mut().init_resource::<crate::document_bridge::ChangeInbox>();
        app
    }

    /// Resolve each model's pending run with `scenes[model]`.
    fn resolve_scenes(app: &mut WorkerApp, scenes: &[(NodeId, Json)]) {
        let mut ds = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>();
        for req in ds.0.advance_queries(0.0) {
            let scene = scenes.iter().find(|(m, _)| *m == req.node).map_or(json!([]), |(_, s)| s.clone());
            assert!(ds.0.resolve_query(req.node, req.seq, Ok(query::from_plain(&json!({"data": {}, "scene": scene})))));
        }
        ds.0.advance_queries(0.1);
    }

    fn views(app: &mut WorkerApp, items: bool, model: Option<NodeId>) -> Vec<Json> {
        serde_json::from_str(&super::scene_views(app, items, model.map(|m| m.to_string()))).unwrap()
    }

    /// 5B-1: a repeat over two models' scenes is listed with both sources and
    /// no owner; a let in between and a model filter still find it; a
    /// sibling `rasters` repeat is not a scene.
    #[test]
    fn scene_views_list_mixed_model_scenes_without_an_owner() {
        let mut store = Store::new();
        let a = apply(&mut store, json!([
            {"op":"create","type":"composition","id":"$c","props":{"name":"C","dims":"2d"}},
            {"op":"create","type":"code_model","id":"$a","in":"$c","props":{"name":"a","model":"code:js","source":"run()","debounce":0,"input":{"bind":"record()"}}},
            {"op":"create","type":"code_model","id":"$b","in":"$c","props":{"name":"b","model":"code:js","source":"run()","debounce":0,"input":{"bind":"record()"}}},
            {"op":"create","type":"group","id":"$mixed","in":"$c","props":{"name":"mixed","repeat.each":{"bind":"get($a, 'scene', get($b, 'scene', list()))"}}},
            {"op":"create","type":"group","id":"$only","in":"$c","props":{"name":"only a","repeat.each":{"bind":"get($a, 'scene', list())"}}},
            {"op":"create","type":"let","id":"$items","in":"$c","props":{"name":"items","value":{"bind":"get($b, 'scene', list())"}}},
            {"op":"create","type":"group","id":"$via","in":"$c","props":{"name":"via let","repeat.each":{"bind":"$items"}}},
            {"op":"create","type":"group","id":"$rasters","in":"$c","props":{"name":"rasters","repeat.each":{"bind":"get($a, 'rasters', list())"}}},
        ]));
        let mut app = scene_app(store);
        let all = views(&mut app, false, None);
        let of = |g: &str| all.iter().find(|v| v["group"] == a[g].to_string()).cloned();
        let (ma, mb) = (a["$a"].to_string(), a["$b"].to_string());
        let mut both = vec![ma.clone(), mb.clone()];
        both.sort_by_key(|m| m.parse::<NodeId>().unwrap());
        let mixed = of("$mixed").expect("the mixed scene is listed");
        assert_eq!((mixed["model"].clone(), mixed["models"].clone()), (Json::Null, json!(both)), "{mixed}");
        assert_eq!(mixed["composition"], a["$c"].to_string());
        let only = of("$only").unwrap();
        assert_eq!((only["model"].clone(), only["models"].clone()), (json!(ma), json!([ma])));
        assert_eq!(of("$via").unwrap()["models"], json!([mb]));
        assert!(of("$rasters").is_none(), "{all:?}");
        assert_eq!(all.len(), 3);
        let of_b: Vec<String> = views(&mut app, false, Some(a["$b"])).iter().map(|v| v["group"].as_str().unwrap().to_owned()).collect();
        let mut expected = vec![a["$mixed"].to_string(), a["$via"].to_string()];
        expected.sort_by_key(|g| g.parse::<NodeId>().unwrap());
        assert_eq!(of_b, expected);
        assert_eq!(super::scene_views(&mut app, false, Some("not an id".into())), "[]");
    }

    /// 5B-2: item bounds are placed geometry in composition space, through a
    /// scaled and translated ancestor, and equal what a spatial hit reports
    /// for the same item; the model's own `bb` (its local space) is not used.
    #[test]
    fn scene_item_bounds_match_spatial_hits_under_transforms() {
        let mut store = Store::new();
        let a = apply(&mut store, json!([
            {"op":"create","type":"composition","id":"$c","props":{"name":"C","dims":"2d"}},
            {"op":"create","type":"code_model","id":"$m","in":"$c","props":{"name":"m","model":"code:js","source":"run()","debounce":0,"input":{"bind":"record()"}}},
            {"op":"create","type":"group","id":"$outer","in":"$c","props":{"name":"outer","transform2d.x":100,"transform2d.y":50,"transform2d.sx":2,"transform2d.sy":2}},
            {"op":"create","type":"group","id":"$s","in":"$outer","props":{"name":"scene","transform2d.x":10,"repeat.each":{"bind":"get($m, 'scene', list())"}},
              "children":[{"type":"path","props":{"name":"shape","d":{"bind":"$s.repeat.item.d"},"x":{"bind":"$s.repeat.item.x"},"y":{"bind":"$s.repeat.item.y"}}}]},
        ]));
        let mut app = scene_app(store);
        resolve_scenes(&mut app, &[(a["$m"], json!([
            {"id":"p","x":5.0,"y":5.0,"d":"M 0 0 L 10 0 L 10 10 L 0 10 Z","bb":[5,5,15,15]},
            {"id":"q","x":40.0,"y":0.0,"d":"M 0 0 L 4 0 L 4 2 L 0 2 Z","bb":[40,0,44,2]},
        ]))]);
        let view = views(&mut app, true, Some(a["$m"])).remove(0);
        let items = view["items"].as_array().unwrap();
        assert_eq!(items.len(), 2, "{view}");
        let p = items.iter().find(|i| i["id"].as_str().unwrap().ends_with("~p")).unwrap();
        // ([5, 15] + 10) × 2 + 100 and [5, 15] × 2 + 50.
        assert_eq!(p["bounds"], json!([130.0, 60.0, 150.0, 80.0]), "{p}");
        let q = items.iter().find(|i| i["id"].as_str().unwrap().ends_with("~q")).unwrap();
        assert_eq!(q["bounds"], json!([200.0, 50.0, 208.0, 54.0]), "{q}");
        for item in [p, q] {
            let b: Vec<f64> = serde_json::from_value(item["bounds"].clone()).unwrap();
            let at = json!({"in": a["$c"].to_string(), "point": [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]}).to_string();
            let hits: Vec<Json> = serde_json::from_str(&super::spatial_query(&mut app, at)).unwrap();
            let hit = hits.iter().find(|h| h["sceneItem"] == item["id"]).unwrap_or_else(|| panic!("{hits:?}"));
            assert_eq!(hit["bounds"], item["bounds"]);
        }
    }

    /// The scene template as `code-tools.ts` (`scene2dChildren`) builds it:
    /// a `shape` and a `decoration` path, one of them always empty, and a
    /// `label` text, empty for every item but a text.
    fn scene_template(group: &str) -> Json {
        let f = |field: &str| json!({"bind": format!("{group}.repeat.item.{field}")});
        let path = |name: &str, d: String| json!({"type":"path","props":{"name":name,"d":{"bind":d},"x":f("x"),"y":f("y"),
            "fill.color":f("fill"),"stroke.color":f("stroke"),"stroke.width":f("sw"),"stroke.dash":f("dash"),"opacity":f("op")}});
        let item = format!("{group}.repeat.item");
        json!([
            path("shape", format!("{item}.inert ? '' : {item}.d")),
            path("decoration", format!("{item}.inert ? {item}.d : ''")),
            {"type":"text","props":{"name":"label","x":f("tx"),"y":f("ty"),"content":f("text"),"font.size":f("size"),"font.weight":f("weight"),"fill.color":f("tcolor")}},
        ])
    }

    /// One `normaliseScene` record (`src-ui/model/scene.ts`): a shape's
    /// outline at its anchor, with the label's fields at their defaults.
    fn scene_record(id: &str, kind: &str, x: f64, y: f64, d: &str, inert: bool) -> Json {
        json!({"id":id,"key":id,"kind":kind,"x":x,"y":y,"d":d,"fill":"#a5d8ffff","stroke":"#1c7ed6ff","sw":1.0,"dash":"","op":1.0,
            "text":"","tx":0.0,"ty":0.0,"size":14.0,"weight":400.0,"family":"Inter","tcolor":"#00000000","inert":inert})
    }

    /// Bench A's plan view (M2): a lens rect drawn at x 476 far from the
    /// scene's origin reported bounds from [0, 0], because its template's
    /// empty label text (at tx 0, ty 0) and empty path still counted as
    /// drawn. An item's bounds are what it draws; nothing at the origin
    /// picks it; and a label that gains words later is indexed then.
    #[test]
    fn scene_item_bounds_ignore_the_templates_empty_shape_and_label() {
        let mut store = Store::new();
        let a = apply(&mut store, json!([
            {"op":"create","type":"composition","id":"$c","props":{"name":"C","dims":"2d"}},
            {"op":"create","type":"code_model","id":"$m","in":"$c","props":{"name":"relay_trace","model":"code:js","source":"run()","debounce":0,"input":{"bind":"record()"}}},
            {"op":"create","type":"group","id":"$s","in":"$c","props":{"name":"scene","repeat.each":{"bind":"get($m, 'scene', list())"}},"children":scene_template("$s")},
        ]));
        let mut app = scene_app(store);
        let lens = scene_record("L1", "rect", 476.0, 155.0, "M 0 0 H 8 V 150 H 0 Z", false);
        let ray = scene_record("rx0", "polyline", 300.0, 212.0, "M 0 0 L 180 0 L 360 18", true);
        let mut label = scene_record("L1_lbl", "text", 480.0, 140.0, "", false);
        label["text"] = json!("L1");
        (label["tx"], label["ty"], label["tcolor"]) = (json!(474.44), json!(128.37), json!("#495057ff"));
        resolve_scenes(&mut app, &[(a["$m"], json!([lens, ray, label]))]);
        let bounds = |app: &mut WorkerApp| -> std::collections::BTreeMap<String, Json> {
            let view = views(app, true, Some(a["$m"])).remove(0);
            view["items"].as_array().unwrap().iter().map(|i| (i["key"].as_str().unwrap().to_owned(), i["bounds"].clone())).collect()
        };
        let b = bounds(&mut app);
        assert_eq!(b["L1"], json!([476.0, 155.0, 484.0, 305.0]), "{b:?}");
        assert_eq!(b["rx0"], json!([300.0, 212.0, 660.0, 230.0]), "{b:?}");
        let lbl: Vec<f64> = serde_json::from_value(b["L1_lbl"].clone()).unwrap();
        assert!((lbl[0] - 474.44).abs() < 1e-9 && (lbl[1] - 128.37).abs() < 1e-9 && lbl[2] > lbl[0] && lbl[3] > lbl[1], "{lbl:?}");
        // Picking agrees: the lens is under its own middle, nothing under the origin.
        let at = |app: &mut WorkerApp, p: [f64; 2]| -> Vec<Json> { serde_json::from_str(&super::spatial_query(app, json!({"in": a["$c"].to_string(), "point": p, "radius": 2.0}).to_string())).unwrap() };
        assert!(at(&mut app, [1.0, 1.0]).is_empty(), "{:?}", at(&mut app, [1.0, 1.0]));
        assert!(at(&mut app, [480.0, 230.0]).iter().any(|h| h["sceneItem"].as_str().is_some_and(|s| s.ends_with("~L1"))));
        // The rect becomes a text in place (one item, its label gaining
        // words): the label that drew nothing is indexed now, where it draws.
        let mut moved = scene_record("L1", "text", 600.0, 60.0, "", false);
        moved["text"] = json!("L1 moved");
        (moved["tx"], moved["ty"], moved["tcolor"]) = (json!(600.0), json!(48.0), json!("#495057ff"));
        {
            // A source edit reruns the model.
            let mut ds = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>();
            apply(&mut ds.0, json!([{"op":"set","id":a["$m"].to_string(),"props":{"source":"run() // moved"}}]));
        }
        resolve_scenes(&mut app, &[(a["$m"], json!([moved, ray]))]);
        let b = bounds(&mut app);
        let l1: Vec<f64> = serde_json::from_value(b["L1"].clone()).unwrap_or_else(|_| panic!("{b:?}"));
        assert!((l1[0] - 600.0).abs() < 1e-9 && (l1[1] - 48.0).abs() < 1e-9 && l1[2] > 600.0, "{l1:?}");
        assert!(at(&mut app, [480.0, 230.0]).iter().all(|h| !h["sceneItem"].as_str().is_some_and(|s| s.ends_with("~L1"))));
    }

    /// 5C-1: a targeted scene read costs what the target draws, not what the
    /// document holds. `cargo test … scene_views_targeted_benchmark -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn scene_views_targeted_benchmark() {
        let mut store = Store::new();
        let a = apply(&mut store, json!([
            {"op":"create","type":"composition","id":"$c","props":{"name":"C","dims":"2d"}},
            {"op":"create","type":"code_model","id":"$t","in":"$c","props":{"name":"target","model":"code:js","source":"run()","debounce":0,"input":{"bind":"record()"}}},
            {"op":"create","type":"code_model","id":"$u","in":"$c","props":{"name":"unrelated","model":"code:js","source":"run()","debounce":0,"input":{"bind":"record()"}}},
            {"op":"create","type":"group","id":"$ts","in":"$c","props":{"name":"target scene","repeat.each":{"bind":"get($t, 'scene', list())"}},
              "children":[{"type":"path","props":{"name":"shape","d":{"bind":"$ts.repeat.item.d"},"x":{"bind":"$ts.repeat.item.x"}}}]},
            {"op":"create","type":"group","id":"$us","in":"$c","props":{"name":"unrelated scene","repeat.each":{"bind":"get($u, 'scene', list())"},"repeat.max":10000},
              "children":[{"type":"path","props":{"name":"shape","d":{"bind":"$us.repeat.item.d"},"x":{"bind":"$us.repeat.item.x"}}}]},
        ]));
        let mut plain = vec![];
        for i in 0..5000 {
            plain.push(json!({"op":"create","type":"rect","in":a["$c"].to_string(),"props":{"name":format!("r{i}"),"transform2d.x":i}}));
        }
        apply(&mut store, Json::Array(plain));
        let mut app = scene_app(store);
        let unrelated: Vec<Json> = (0..5000).map(|i| json!({"id": format!("u{i}"), "x": i as f64, "d": "M 0 0 L 1 1"})).collect();
        let target: Vec<Json> = (0..3).map(|i| json!({"id": format!("t{i}"), "x": i as f64, "d": "M 0 0 L 1 1"})).collect();
        resolve_scenes(&mut app, &[(a["$t"], json!(target)), (a["$u"], json!(unrelated))]);
        let model = Some(a["$t"].to_string());
        // Warm: the first read flushes the projection and pulls every page.
        let first: Vec<Json> = serde_json::from_str(&super::scene_views(&mut app, true, model.clone())).unwrap();
        assert_eq!((first.len(), first[0]["items"].as_array().unwrap().len()), (1, 3));
        let all: Vec<Json> = serde_json::from_str(&super::scene_views(&mut app, true, None)).unwrap();
        assert_eq!(all.iter().map(|v| v["items"].as_array().unwrap().len()).sum::<usize>(), 5003, "the unrelated scene draws its 5,000 items");
        for (label, items) in [("targeted, items", true), ("targeted, groups only", false)] {
            let runs = 50;
            let mut times: Vec<f64> = (0..runs).map(|_| {
                let t = std::time::Instant::now();
                std::hint::black_box(super::scene_views(&mut app, items, model.clone()));
                t.elapsed().as_secs_f64() * 1e3
            }).collect();
            times.sort_by(f64::total_cmp);
            println!("scene_views {label} vs 5,000 unrelated items + 5,000 rects: median {:.3} ms, p90 {:.3} ms", times[runs / 2], times[runs * 9 / 10]);
        }
    }

    #[test]
    fn settled_empty_is_not_capped_by_doc_find_limit() {
        let mut store = Store::new();
        let mut intents = vec![json!({ "op": "create", "type": "composition", "id": "$c", "props": { "name": "M", "dims": "2d" } })];
        for i in 0..505 {
            intents.push(json!({ "op": "create", "type": "code_model", "in": "$c", "props": { "name": format!("m{i}"), "model": "code:js", "source": "run()", "debounce": 0, "input": { "bind": "record()" } } }));
        }
        apply(&mut store, Json::Array(intents));
        let mut app = app_with(store);
        let before = parse_settled(&mut app, vec![]);
        assert_eq!(before["done"], json!(false));
        assert_eq!(before["models"].as_array().unwrap().len(), 505);
        let due = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>().0.advance_queries(0.0);
        assert_eq!(due.len(), 505);
        {
            let mut ds = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>();
            for req in due {
                assert!(ds.0.resolve_query(req.node, req.seq, Ok(query::from_plain(&json!({ "data": {}, "scene": [] })))));
            }
            ds.0.advance_queries(0.1);
        }
        let after = parse_settled(&mut app, vec![]);
        assert_eq!(after["done"], json!(true));
        assert_eq!(after["models"].as_array().unwrap().len(), 505);
    }
}

/// The document's version: `{"version": N}` (0 before a store exists).
pub fn document_version(app: &mut WorkerApp) -> String {
    use crate::document_bridge::{DocumentOrigin, DocumentStore};
    let world = app.world();
    let store = &world.resource::<DocumentStore>().0;
    serde_json::json!({
        "version": store.authored().version().0,
        "scope": store.scope(),
        "instance": world.resource::<DocumentOrigin>().instance,
    }).to_string()
}

/// Runs on the engine thread immediately before planning or applying. A queued
/// load retires the old target before the next frame swaps stores.
fn check_instance(app: &WorkerApp, instance: &str) -> Result<(), String> {
    use crate::document_bridge::{DocumentOrigin, PendingLoad};
    let world = app.world();
    if world.get_resource::<DocumentOrigin>().is_some_and(|o| o.instance == instance)
        && !world.get_resource::<PendingLoad>().is_some_and(|p| p.0.is_some())
    {
        return Ok(());
    }
    Err(serde_json::json!({"ok":false,"error":"the document was replaced","errors":[{"kind":"replaced","op":null,
        "message":"Document replaced. Reopen the intended document before editing."}]}).to_string())
}

/// Check and undo synchronously. A queued keyboard action could cross a load.
pub fn agent_undo(app: &mut WorkerApp, instance: String) -> String {
    if let Err(reply) = check_instance(app, &instance) {
        return reply;
    }
    let mut store = app.world_mut().resource_mut::<crate::document_bridge::DocumentStore>();
    let result = match store.0.undo(0) {
        None => return err_json("Nothing to undo"),
        Some(Err(errors)) => return err_json(errors.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")),
        Some(Ok(applied)) => serde_json::json!({"ok":true, "version":applied.version.0, "models":store.0.committed_models(applied.version)}),
    };
    if let Some(mut active) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active.remaining_frames = 10;
    }
    result.to_string()
}

pub fn document_selection(app: &mut WorkerApp) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return "[]".into();
    };
    let doc = store.0.tree();
    let list: Vec<serde_json::Value> = store
        .0
        .selection()
        .into_iter()
        .map(|(id, data)| {
            let name = doc.get::<iron_document::facet::Name>(id).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
            let s = |k: &str| data.get(k).and_then(|v| v.as_str()).map(str::to_owned);
            serde_json::json!({
                "node": id.to_string(),
                "type": doc.live(id).map(|n| n.ty.name()),
                "name": name,
                "panel": s("panel"),
                "chain": s("chain"),
            })
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// Ask the node (`EN-14`, `Store::inspect`): where it is, what it derives
/// from, why each leaf has its value, what drives it and what it drives.
/// The inspector reads it only while its Connections section is open.
pub fn document_connections(app: &mut WorkerApp, node: String) -> String {
    let Ok(id) = node.parse::<iron_document::NodeId>() else { return "null".into() };
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else {
        return "null".into();
    };
    store.0.pull_nodes(&[id]);
    serde_json::to_string(&store.0.inspect(id)).unwrap_or_else(|_| "null".into())
}

/// One leaf of each of `nodes`, resolved now, as plain JSON (`query::to_plain`;
/// null where a node or leaf is missing): the agent SDK's reads of parameters
/// and code models (plans/specs/code-model-experiment.md §2.5).
pub fn document_leaf_json(app: &mut WorkerApp, nodes: Vec<String>, leaf: String) -> String {
    // A record projection (e.g. query.value.data) only crosses the host
    // boundary with the requested fields. Leave packed scene data in the Store.
    let (root, projection) = leaf.match_indices('.').nth(1)
        .map_or((leaf.as_str(), None), |(i, _)| (&leaf[..i], Some(&leaf[i + 1..])));
    let Ok(path) = root.parse::<iron_document::LeafPath>() else { return "{}".into() };
    let ids: Vec<(String, iron_document::NodeId)> = nodes.into_iter().filter_map(|n| n.parse().ok().map(|id| (n, id))).collect();
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return "{}".into() };
    store.0.pull_nodes(&ids.iter().map(|(_, id)| *id).collect::<Vec<_>>());
    let out: serde_json::Map<String, serde_json::Value> = ids.into_iter().map(|(n, id)| {
        let value = store.0.resolved(id, path);
        let selected = projection.map_or(value.as_ref(), |fields| {
            fields.split('.').try_fold(value.as_ref()?, |v, field| v.field(field))
        });
        (n, selected.map_or(serde_json::Value::Null, iron_document::query::to_plain))
    }).collect();
    serde_json::Value::Object(out).to_string()
}

pub fn document_inspect(app: &mut WorkerApp, node: String) -> String {
    use iron_document::Handle;
    let Ok(id) = node.parse::<iron_document::NodeId>() else { return "null".into() };
    // What the inspector shows of a node on a hidden page is current: only
    // that node and what it reads are brought up to date (engine spec §4.1).
    if let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() {
        store.0.pull_nodes(&[id]);
    }
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return "null".into();
    };
    let doc = store.0.tree();
    // A timeline's key diamond or clip bar (session glyphs) inspects the key
    // or clip it projects: a selected key shows its time, value and easing.
    let id = if id.is_session() {
        doc.relations_from(id)
            .find(|r| r.rel == iron_document::RelKind::Projects && doc.live(r.to).is_some_and(|t| matches!(t.ty.name(), "key" | "clip")))
            .map_or(id, |r| r.to)
    } else {
        id
    };
    let Some(n) = doc.live(id) else { return "null".into() };
    let name = doc.get::<iron_document::facet::Name>(id).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
    let components: Vec<serde_json::Value> = doc
        .facets_of(id)
        .filter(|c| c.kind().name() != "name")
        .map(|c| {
            let kind = c.kind();
            let fields: Vec<serde_json::Value> = c
                .field_names()
                .into_iter()
                .filter_map(|field| {
                    let path = iron_document::LeafPath::new(kind, field).ok()?;
                    let slot = c.get(field)?;
                    let value = store.0.resolved(id, path);
                    let (edit, via, why) = match store.0.handle(id, path) {
                        Handle::Direct => ("direct", None, None),
                        Handle::Linear { source, .. } | Handle::Alias { source } => ("via", Some(source.to_string()), None),
                        Handle::Entry(e) => ("via", Some(e.source.to_string()), None),
                        Handle::Locked(reason) => ("locked", None, Some(reason)),
                    };
                    Some(serde_json::json!({
                        "leaf": format!("{}.{field}", kind.name()),
                        "field": field,
                        "kind": value.as_ref().map(|v| format!("{:?}", v.kind()).to_lowercase()),
                        "text": value.as_ref().map(|v| v.to_string()),
                        "full": value.as_ref().map(|v| v.edit_text()),
                        "bind": slot.expr().map(|e| e.to_string()),
                        "edit": edit,
                        "via": via,
                        "why": why,
                        "options": kind.options(field),
                        "key": key_state(&store.0, iron_document::Leaf { node: id, path }),
                        // A field whose default is NaN reads "auto" (a key's span).
                        "auto": kind.default_facet().get(field).and_then(|s| s.constant()).is_some_and(|v| matches!(v, iron_document::Value::Number(x) if x.is_nan())),
                        "error": store.0.reactive().errors.get(&iron_document::Leaf { node: id, path }),
                    }))
                })
                .collect();
            serde_json::json!({"kind": kind.name(), "fields": fields})
        })
        .collect();
    // Optional components a person adds and removes from the inspector.
    let optional = |k: iron_document::FacetKind| n.ty.spec().allows(k) && !n.ty.spec().requires(k) && INSPECTOR_OPTIONAL.contains(&k.name());
    let addable: Vec<&str> = iron_document::FacetKind::ALL.iter().copied().filter(|&k| optional(k) && doc.facet(id, k).is_none()).map(|k| k.name()).collect();
    let removable: Vec<&str> = doc.facets_of(id).map(|c| c.kind()).filter(|&k| optional(k)).map(|k| k.name()).collect();
    let component = inspect_component(&store.0, id);
    let constraints = inspect_constraints(&store.0, id);
    let main = inspect_main(&store.0, id);
    let port = inspect_port(&store.0, id);
    // The table this node is, or is a cell of (layout-and-tables.md §5.1).
    let table = iron_document::table::table_of(doc, id).map(|t| t.to_string());
    // The inspector's sections, as the view holding the selection says
    // (contexts.md §2.7): that view's focus, or the node's own world.
    let focus = app
        .world()
        .get_resource::<crate::bevy_app::select::SelectTool>()
        .and_then(|t| t.reach.get(&id))
        .and_then(|r| app.world().get_resource::<crate::bevy_app::view_focus::ViewFocus>()?.views.iter().find(|(p, ..)| *p == r.panel).map(|(_, f, _)| f.clone()))
        .unwrap_or_else(|| iron_document::contexts::Focus { world: iron_document::composition::composition_of(doc, id), ..Default::default() });
    let sections = iron_document::contexts::Resolver::new(doc, store.0.contexts()).view_values(&focus).get(iron_document::contexts::Field::SECTIONS).to_owned();
    // What fails on this node or in its expansion, folded as the layers
    // row's tooltip has it (`problem_notes`): a component instance's broken
    // parts show on the instance.
    // What fails on this node or because of it, by cause (as Settings →
    // Problems lists them): a component instance's broken parts fold into
    // the argument they read. A picture of an entity shows the entity's: a
    // placed component's arguments, and so its failures, are on the entity.
    let entity = iron_document::composition::figured_by(doc, id);
    let problems: Vec<String> = store
        .0
        .problem_causes()
        .into_iter()
        .filter(|c| c.shown == id || Some(c.shown) == entity)
        .map(|c| {
            let at = c.leaf.clone().unwrap_or_else(|| c.kind.to_owned());
            match c.readers.len() {
                0 => format!("{at}: {}", c.message),
                n => format!("{at}: {} ({n} more fail because they read it)", c.message),
            }
        })
        .collect();
    serde_json::json!({"node": id.to_string(), "type": n.ty.name(), "name": name, "components": components, "addable": addable, "removable": removable, "component": component, "main": main, "port": port, "table": table, "constraints": constraints, "problems": problems, "sections": sections.split_whitespace().collect::<Vec<_>>()}).to_string()
}

/// A part of a resizable component's picture, selected on its main
/// (frame-constraints.md §4): the template part its constraints are set on,
/// and their values. Null for anything else.
fn inspect_constraints(store: &iron_document::Store, id: iron_document::NodeId) -> serde_json::Value {
    use iron_document::{expand, FacetKind};
    let doc = store.tree();
    let part = match id.expanded_parts() {
        Some((owner, local)) if expand::main_definition(doc, owner).is_some() => local,
        Some(_) => return serde_json::Value::Null,
        None => id,
    };
    let Some(parent) = doc.live(part).and_then(|n| n.parent) else { return serde_json::Value::Null };
    if !doc.live(parent).is_some_and(|n| n.ty.name() == "template") || doc.facet(parent, FacetKind::Size).is_none() || !doc.live(part).is_some_and(|n| n.ty.spec().allows(FacetKind::Constraints)) {
        return serde_json::Value::Null;
    }
    let c = doc.get::<iron_document::facet::Constraints>(part);
    let word = |s: Option<&iron_document::Slot>, d: &str| s.and_then(|s| s.constant()).and_then(|v| v.as_str()).unwrap_or(d).to_owned();
    serde_json::json!({
        "node": part.to_string(),
        "horizontal": word(c.map(|c| &c.horizontal), "left"),
        "vertical": word(c.map(|c| &c.vertical), "top"),
    })
}

/// A main (component-authoring.md §1): its definition and the definition's
/// ports, for the inspector's Main section.
fn inspect_main(store: &iron_document::Store, id: iron_document::NodeId) -> serde_json::Value {
    let doc = store.tree();
    let Some(def) = iron_document::expand::main_definition(doc, id) else { return serde_json::Value::Null };
    let name = doc.get::<iron_document::facet::Name>(def).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
    let ports: Vec<serde_json::Value> = iron_document::author::ports_of(doc, def)
        .into_iter()
        .map(|(spec, name, dir, placed)| serde_json::json!({"spec": spec.to_string(), "name": name, "dir": dir, "placed": placed, "port": port_json(store, spec)}))
        .collect();
    let instances = iron_document::author::entities_of(doc, def).len();
    let resizable = doc.children(def).iter().any(|&c| doc.live(c).is_some_and(|n| n.ty.name() == "template") && doc.facet(c, iron_document::FacetKind::Size).is_some());
    // Its state machines (machines.md §6): states, transitions, which state
    // is pinned for editing.
    // A scrubbed transition is a moment between states, not a state: the
    // inspector shows no state as previewed then (the panel says what it is).
    let pinned = store.pinned_state().filter(|p| p.def == def && p.scrub.is_none());
    let name_of = |n: iron_document::NodeId| doc.get::<iron_document::facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
    let kids = |n: iron_document::NodeId, t: &str| doc.children(n).iter().copied().filter(|c| !c.is_expanded() && doc.live(*c).is_some_and(|x| x.ty.name() == t)).collect::<Vec<_>>();
    let text = |n: iron_document::NodeId, p: &str| store.resolved(n, p.parse().expect("declared")).map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string()));
    let machines: Vec<serde_json::Value> = iron_document::machine::machines(doc, def)
        .into_iter()
        .map(|(m, port)| {
            let states: Vec<_> = kids(m, "state").into_iter().map(|s| serde_json::json!({"id": s.to_string(), "name": name_of(s)})).collect();
            let transitions: Vec<_> = kids(m, "transition").into_iter().map(|t| serde_json::json!({"id": t.to_string(), "name": name_of(t), "from": text(t, "transition.from"), "to": text(t, "transition.to"), "ms": text(t, "transition.ms"), "ease": text(t, "transition.ease")})).collect();
            serde_json::json!({"id": m.to_string(), "port": port, "states": states, "transitions": transitions, "pinned": pinned.filter(|p| p.machine == m).map(|p| p.state.clone())})
        })
        .collect();
    serde_json::json!({"def": def.to_string(), "name": name, "ports": ports, "instances": instances, "resizable": resizable, "machines": machines})
}

fn port_json(store: &iron_document::Store, spec: iron_document::NodeId) -> serde_json::Value {
    let doc = store.tree();
    let Some(p) = doc.get::<iron_document::facet::Port>(spec) else { return serde_json::Value::Null };
    let text = |s: &iron_document::Slot| s.constant().and_then(|v| v.as_str()).map(str::to_owned);
    let name = doc.get::<iron_document::facet::Name>(spec).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
    // The spec's anchor is in its definition's template.
    let def = doc.live(spec).and_then(|n| n.parent);
    let follow = def.map(|d| doc.descendants(d)).unwrap_or_default().into_iter().filter(|a| !a.is_expanded()).find(|&a| doc.get::<iron_document::facet::Anchor>(a).and_then(|x| x.port.constant()).and_then(|v| v.as_ref()) == Some(spec)).and_then(|a| doc.get::<iron_document::facet::Anchor>(a)).and_then(|x| x.follow.constant()).and_then(|v| v.as_bool());
    serde_json::json!({
        "spec": spec.to_string(),
        "name": name,
        "kind": text(&p.kind),
        "dir": text(&p.dir),
        "connector": text(&p.connector),
        "gender": text(&p.gender),
        "follow": follow,
        "signal": p.signal.constant().map(|v| v.to_string()),
        "bind": p.signal.expr().map(|e| e.to_string()),
        "kinds": iron_document::port::KINDS.iter().map(|k| k.name).collect::<Vec<_>>(),
        "datatype": p.datatype.constant().and_then(|v| v.as_str()).map(str::to_owned),
        "show": text(&p.show),
        "group": text(&p.group),
        "suggest": iron_document::author::type_suggestions(doc, spec),
    })
}

/// A port's anchor (an empty marking where a port sits), for the
/// inspector's Port section: the spec it marks, editable when the anchor is
/// in a main or a definition's own template.
fn inspect_port(store: &iron_document::Store, id: iron_document::NodeId) -> serde_json::Value {
    let doc = store.tree();
    let Some(a) = doc.get::<iron_document::facet::Anchor>(id) else { return serde_json::Value::Null };
    let Some(port) = a.port.constant().and_then(|v| v.as_ref()) else { return serde_json::Value::Null };
    let spec = if doc.live(port).is_some_and(|n| n.ty.name() == "port_spec") { port } else { port.expanded_parts().map(|(_, s)| s).unwrap_or(port) };
    let editable = id.path().first().is_some_and(|&root| iron_document::expand::main_definition(doc, root).is_some()) || !id.is_expanded();
    let mut j = port_json(store, spec);
    if let Some(o) = j.as_object_mut() {
        o.insert("editable".into(), serde_json::Value::Bool(editable));
    }
    j
}

/// The component instance a node is (an entity) or pictures (a figure), with
/// its inputs as inspector fields on the entity's `args`
/// (component-model.md §4): an unwired input edits its argument; a wired one
/// is locked and names its connection.
fn inspect_component(store: &iron_document::Store, id: iron_document::NodeId) -> serde_json::Value {
    use iron_document::{definition, Handle, LeafPath, FacetKind};
    let doc = store.tree();
    let is_entity = doc.live(id).is_some_and(|n| n.ty.name() == "entity");
    let Some(entity) = (if is_entity { Some(id) } else { iron_document::composition::figured_by(doc, id) }) else { return serde_json::Value::Null };
    let name_of = |n: iron_document::NodeId| doc.get::<iron_document::facet::Name>(n).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
    let Some(def) = doc.get::<iron_document::facet::Instance>(entity).and_then(|i| i.def.constant()).and_then(|v| v.as_ref()) else { return serde_json::Value::Null };
    let Ok(inputs) = definition::inputs_of(doc, def) else { return serde_json::Value::Null };
    let wired = |input: &str| -> Option<String> {
        let port = doc.children(entity).iter().copied().find(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port") && name_of(p).as_deref() == Some(input))?;
        let leaf = iron_document::Leaf { node: port, path: "port.signal".parse().expect("declared leaf") };
        let fed = store.reactive().expr_of(leaf).is_some_and(|e| doc.leaf(port, leaf.path).and_then(|s| s.expr()) != Some(e));
        fed.then(|| store.reactive().expr_of(leaf).map(|e| e.to_string()).unwrap_or_default())
    };
    let fields: Vec<serde_json::Value> = inputs
        .iter()
        .filter_map(|input| {
            let path = LeafPath::new(FacetKind::Args, input.name).ok()?;
            let slot = doc.leaf(entity, path)?;
            let from = wired(input.name);
            // A wired input shows what arrives (its port's signal), not the
            // argument the wire overrides.
            let value = match &from {
                Some(_) => doc
                    .children(entity)
                    .iter()
                    .copied()
                    .find(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port") && name_of(p).as_deref() == Some(input.name))
                    .and_then(|p| store.resolved(p, "port.signal".parse().expect("declared leaf"))),
                None => store.resolved(entity, path),
            };
            let (edit, via, why) = match (&from, store.handle(entity, path)) {
                (Some(src), _) => ("locked", None, Some(format!("driven by its connection ({src})"))),
                (None, Handle::Direct) => ("direct", None, None),
                (None, Handle::Linear { source, .. } | Handle::Alias { source }) => ("via", Some(source.to_string()), None),
                (None, Handle::Entry(e)) => ("via", Some(e.source.to_string()), None),
                (None, Handle::Locked(reason)) => ("locked", None, Some(reason)),
            };
            Some(serde_json::json!({
                "leaf": format!("args.{}", input.name),
                "field": input.name,
                "kind": value.as_ref().map(|v| format!("{:?}", v.kind()).to_lowercase()),
                "text": value.as_ref().map(|v| v.to_string()),
                "full": value.as_ref().map(|v| v.edit_text()),
                "bind": slot.expr().map(|e| e.to_string()),
                "edit": edit,
                "via": via,
                "why": why,
                "error": store.reactive().errors.get(&iron_document::Leaf { node: entity, path }),
                "key": key_state(store, iron_document::Leaf { node: entity, path }),
                // Its declared type (types-and-units.md §3.1): the widget.
                "datatype": input.declared.then(|| input.ty.to_string()),
                "options": input.ty.options(),
                "auto": input.ty.auto,
                "unit": input_unit(store, entity, &input.ty),
                "show": port_text(doc, input.spec, "show"),
                "group": port_text(doc, input.spec, "group"),
                // A list of records (BL-2): its fields and each item's, for a repeatable group.
                "list": input.ty.list_fields().map(|fields| serde_json::json!({
                    "fields": fields.iter().map(|f| serde_json::json!({"name": f.name, "datatype": f.ty.to_string(), "options": f.ty.options(), "optional": f.default.is_some()})).collect::<Vec<_>>(),
                    "items": value.as_ref().and_then(|v| input.ty.check(v, &|_| None).ok()).and_then(|v| v.elements()).unwrap_or_default().iter()
                        .map(|item| fields.iter().map(|f| (f.name.clone(), serde_json::Value::String(item.field(&f.name).map(|x| match x { iron_document::Value::Number(n) if n.is_nan() => "auto".to_owned(), iron_document::Value::Str(t) => t.clone(), x => x.edit_text() }).unwrap_or_default()))).collect::<serde_json::Map<_, _>>())
                        .collect::<Vec<_>>(),
                })),
            }))
        })
        .collect();
    let linked = iron_document::expand::linked_definition(doc, entity).is_some();
    // What this picture reads from where it is placed (reactivity.md §6):
    // the selected picture's, or the entity's first.
    let figure = if is_entity { iron_document::composition::figures_of(doc, entity).first().copied() } else { Some(id) };
    let context: Vec<serde_json::Value> = figure
        .map(|f| store.context_reads(f))
        .unwrap_or_default()
        .into_iter()
        .map(|(name, provider, value)| {
            let from = provider.map(|p| {
                let holder = doc.live(p).and_then(|n| n.parent);
                holder.and_then(name_of).or_else(|| holder.map(|h| h.to_string())).unwrap_or_else(|| "the document".into())
            });
            serde_json::json!({"name": name, "from": from, "provider": provider.map(|p| p.to_string()), "text": value.map(|v| v.to_string())})
        })
        .collect();
    // Its ports (`EN-21`): each with its direction, live value and what it
    // is wired to (the port at the other end, by entity and port name).
    let port_of = |p: iron_document::NodeId| doc.live(p).and_then(|n| n.parent).filter(|&e| doc.live(e).is_some_and(|n| n.ty.name() == "entity"));
    let ports: Vec<serde_json::Value> = doc
        .children(entity)
        .iter()
        .copied()
        .filter(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port"))
        .map(|p| {
            let dir = doc.get::<iron_document::facet::Port>(p).and_then(|f| f.dir.constant().and_then(|v| v.as_str().map(str::to_owned)));
            let signal = iron_document::Leaf { node: p, path: "port.signal".parse().expect("declared leaf") };
            let wires: Vec<serde_json::Value> = doc
                .relations_to(p)
                .filter(|r| r.rel == iron_document::RelKind::Connects && doc.is_live(r.from))
                .filter_map(|r| iron_document::port::ends(doc, r.from))
                .map(|(x, y)| if x == p { y } else { x })
                .map(|other| {
                    let owner = port_of(other);
                    serde_json::json!({"port": other.to_string(), "name": name_of(other), "entity": owner.map(|e| e.to_string()), "entity_name": owner.and_then(name_of)})
                })
                .collect();
            serde_json::json!({"node": p.to_string(), "name": name_of(p), "dir": dir, "text": store.resolved(p, signal.path).map(|v| iron_document::view::shown(&v)), "wires": wires})
        })
        .collect();
    // The pages that picture it, each once, with its first picture there.
    let mut pictures: Vec<(iron_document::NodeId, iron_document::NodeId)> = Vec::new();
    for f in iron_document::composition::figures_of(doc, entity) {
        if let Some(c) = iron_document::composition::composition_of(doc, f).filter(|c| !pictures.iter().any(|(p, _)| p == c)) {
            pictures.push((c, f));
        }
    }
    let pictures: Vec<serde_json::Value> = pictures.into_iter().map(|(c, f)| serde_json::json!({"page": c.to_string(), "name": name_of(c), "figure": f.to_string()})).collect();
    // Its state over time (`EN-21`): the accumulators, traces and queries in
    // it (its definition's body, expanded), each with its live value.
    let state: Vec<serde_json::Value> = store
        .state_nodes(entity)
        .into_iter()
        .map(|(n, kind)| {
            let read = |f: &str| f.parse::<iron_document::LeafPath>().ok().and_then(|path| store.resolved(n, path));
            let text = |f: &str| read(f).map(|v| iron_document::view::shown(&v));
            let (kind, value, detail) = match kind {
                FacetKind::Accumulate => ("accumulate", text("accumulate.value"), text("accumulate.initial").map(|i| format!("starts at {i}"))),
                FacetKind::Trace => {
                    // What it follows, by name when it reads one node (a port, a let).
                    let of = doc.leaf(n, "trace.of".parse().expect("declared leaf")).and_then(|s| s.expr()).and_then(|e| match e {
                        iron_document::Expr::Ref(l) => name_of(l.node),
                        _ => None,
                    });
                    ("trace", text("trace.out"), text("trace.delay").map(|d| format!("{d} s behind {}", of.unwrap_or_else(|| "its input".into()))))
                }
                _ => {
                    let status = read("query.status").and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                    let error = read("query.error").and_then(|v| v.as_str().map(str::to_owned)).filter(|e| !e.is_empty());
                    let stale = read("query.stale").and_then(|v| v.as_bool()).unwrap_or(false);
                    ("query", text("query.value"), Some(format!("{}{status}{}", text("query.model").map(|m| format!("{m}: ")).unwrap_or_default(), error.map(|e| format!(", {e}")).or(stale.then(|| ", stale".to_owned())).unwrap_or_default())))
                }
            };
            serde_json::json!({"node": n.to_string(), "name": name_of(n), "kind": kind, "text": value, "detail": detail})
        })
        .collect();
    serde_json::json!({"entity": entity.to_string(), "name": name_of(entity), "def": name_of(def), "def_id": def.to_string(), "linked": linked, "inputs": fields, "context": context, "ports": ports, "pictures": pictures, "state": state, "awake": store.entity_awake(entity)})
}

pub fn document_component(app: &mut WorkerApp, node: String, kind: String, add: bool) -> String {
    let fail = |e: String| serde_json::json!({"ok": false, "error": e}).to_string();
    let Ok(id) = node.parse::<iron_document::NodeId>() else { return fail(format!("bad id {node:?}")) };
    let Some(k) = iron_document::FacetKind::from_name(&kind).filter(|k| INSPECTOR_OPTIONAL.contains(&k.name())) else { return fail(format!("no optional component {kind:?}")) };
    let op = if add { iron_document::Op::AddFacet { id, facet: k.default_facet() } } else { iron_document::Op::RemoveFacet { id, kind: k } };
    let label = format!("{} {kind}", if add { "add" } else { "remove" });
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return fail("no store".into()) };
    // A command authors from values: current ones, not stale (§8.9).
    store.0.pull_nodes(&[id]);
    let result = store.0.apply(iron_document::TransactionInput { label, actor: iron_document::Actor::Human, ts: 0, idempotency_key: None, ops: vec![op], exact: false });
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    match result {
        Ok(_) => serde_json::json!({"ok": true}).to_string(),
        Err(errors) => fail(errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")),
    }
}

/// The unit an input is typed in: its type's display unit, or, for
/// `like(other)`, the unit the other input's data shows in.
fn input_unit(store: &iron_document::Store, entity: iron_document::NodeId, ty: &iron_document::types::Type) -> Option<String> {
    use iron_document::types::Base;
    match &ty.base {
        Base::Quantity { unit: Some(u), .. } => Some(u.clone()),
        Base::Like(other) => {
            let v = store.resolved(entity, iron_document::LeafPath::new(iron_document::FacetKind::Args, other).ok()?)?;
            let (data, dim) = v.as_series().map(|(d, dim)| (d.iter().copied().filter(|x| x.is_finite()).fold(0.0f64, |m, x| m.max(x.abs())), dim)).or_else(|| v.as_quantity())?;
            (!dim.is_none()).then(|| iron_document::units::display_unit(data, dim).0)
        }
        _ => None,
    }
}

fn port_text(doc: Tree<'_>, spec: iron_document::NodeId, field: &str) -> Option<String> {
    let p = doc.get::<iron_document::facet::Port>(spec)?;
    let slot = match field { "show" => &p.show, _ => &p.group };
    slot.constant().and_then(|v| v.as_str()).filter(|t| !t.is_empty()).map(str::to_owned)
}

/// A property's animation, for the inspector's ◇: `"none"`, `"animated"`
/// (a clip drives it) or `"on"` (a key sits at the playhead).
fn key_state(store: &iron_document::Store, leaf: iron_document::Leaf) -> &'static str {
    use iron_document::timeline_view as tv;
    match tv::clip_of(store.tree(), leaf) {
        None => "none",
        Some((clip, offset)) => {
            let u = store.clip_time(clip) - iron_document::time::start(store.tree(), clip) - offset;
            if iron_document::time::keys(store.tree(), clip).iter().any(|k| (k.t - u).abs() <= tv::AT_KEY) { "on" } else { "animated" }
        }
    }
}

fn inspector_current(store: &iron_document::Store, id: iron_document::NodeId, path: iron_document::LeafPath) -> Option<iron_document::Value> {
    store.resolved(id, path).or_else(|| {
        let node = store.tree().live(id)?;
        if !node.ty.spec().allows(path.facet) || !INSPECTOR_OPTIONAL.contains(&path.facet.name()) { return None; }
        path.facet.default_facet().get(path.field).and_then(|s| s.constant()).cloned()
    })
}

/// The formula in a field's text, if it is one: `=expr` or `{= expr}`.
fn inspector_formula(text: &str) -> Option<String> {
    let t = text.trim();
    if let Some(inner) = t.strip_prefix("{=").and_then(|r| r.strip_suffix('}')) {
        return Some(inner.trim().to_owned());
    }
    t.strip_prefix('=').filter(|r| !r.trim().is_empty()).map(|r| r.trim().to_owned())
}

fn inspector_value(current: &iron_document::Value, text: &str) -> Result<iron_document::Value, String> {
    use iron_document::Value;
    let t = text.trim();
    let nums = |n: usize| -> Option<Vec<f64>> {
        let v: Vec<f64> = t.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
        (v.len() == n && v.iter().all(|v| v.is_finite())).then_some(v)
    };
    if t == "auto" && matches!(current, Value::Number(_) | Value::Quantity { .. }) {
        return Ok(Value::Number(f64::NAN));
    }
    let value = match current {
        // A number, or a quantity where the input takes one (an `auto`
        // range takes `400 nm`; the store checks the kind).
        Value::Number(_) => t.parse::<f64>().ok().filter(|v| v.is_finite()).map(Value::Number).or_else(|| Value::parse_quantity(t).ok()),
        Value::Series { .. } => Value::parse_series(t).and_then(Result::ok),
        Value::Bool(_) => t.parse().ok().map(Value::Bool),
        Value::Str(_) => Some(Value::Str(t.to_owned())),
        Value::Enum(_) => Some(Value::Enum(t.to_owned())),
        Value::Vec2(_) => nums(2).map(|v| Value::Vec2([v[0], v[1]])),
        Value::Vec3(_) => nums(3).map(|v| Value::Vec3([v[0], v[1], v[2]])),
        Value::Color(c) => {
            if let Some(alpha) = t.strip_prefix("alpha:") {
                let alpha = alpha.parse::<f32>().map_err(|e| e.to_string())?;
                if !alpha.is_finite() { return Err("opacity must be finite".into()); }
                return Ok(Value::Color([c[0], c[1], c[2], alpha.clamp(0.0, 1.0)]));
            }
            let h = t.trim_start_matches('#');
            let ch = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|b| b as f32 / 255.0);
            match h.len() {
                6 | 8 => (|| Some(Value::Color([ch(0)?, ch(2)?, ch(4)?, if h.len() == 8 { ch(6)? } else { c[3] }])))(),
                _ => None,
            }
        }
        Value::Quantity { .. } => Value::parse_quantity(t).ok(),
        _ => None,
    };
    value.ok_or_else(|| format!("{t:?} is not a {:?}", current.kind()))
}

// Explicit targets keep an in-flight inspector edit attached to the selection
// that began it, even if the session selection changes before it arrives.
fn inspector_targets(node: &str, options: &serde_json::Value) -> Result<Vec<iron_document::NodeId>, String> {
    let names: Vec<String> = match options.get("nodes") {
        Some(nodes) => serde_json::from_value(nodes.clone()).map_err(|e| e.to_string())?,
        None => vec![node.to_owned()],
    };
    let mut ids = Vec::new();
    for name in names {
        let id = name.parse::<iron_document::NodeId>().map_err(|e| e.to_string())?;
        if !ids.contains(&id) { ids.push(id); }
    }
    if ids.is_empty() { return Err("an inspector edit needs a target".into()); }
    Ok(ids)
}

fn inspector_patch_ops(store: &iron_document::Store, id: iron_document::NodeId, patch: &serde_json::Value) -> Result<Vec<iron_document::Op>, String> {
    use iron_document::{FacetKind, Leaf, LeafPath, Op, Slot, Value};
    use std::collections::BTreeMap;
    let mut writes: BTreeMap<Leaf, Value> = BTreeMap::new();
    // Formulas (`=expr` or `{= expr}`, typed in any field) set the leaf's
    // binding itself; `$self.k` is this entity's argument `k`.
    let mut bindings: Vec<Op> = Vec::new();
    if let Some(values) = patch.get("values").and_then(|v| v.as_object()) {
        for (leaf, text) in values {
            let path = leaf.parse::<LeafPath>().map_err(|e| e.to_string())?;
            if let Some(formula) = text.as_str().and_then(inspector_formula) {
                let formula = formula.replace("$self.", &format!("#{}.args.", id.to_string().trim_start_matches('#')));
                let expr = iron_document::Expr::parse(&formula).map_err(|e| format!("formula: {e}"))?;
                bindings.push(Op::Set { id, path, slot: Slot::bound(expr) });
                continue;
            }
            let current = inspector_current(store, id, path).ok_or_else(|| format!("no property {id}.{path}"))?;
            let value = inspector_value(&current, text.as_str().ok_or("a property value must be text")?)?;
            // An animated leaf keys the playhead (After Effects' stopwatch).
            if let Some(keyed) = iron_document::timeline_view::set_animated_ops(store, iron_document::Leaf { node: id, path }, value.clone()) {
                bindings.extend(keyed);
                continue;
            }
            // `replace` (pasted data): a constant replaces the formula
            // instead of editing through it.
            if patch.get("replace").and_then(|v| v.as_bool()) == Some(true) && store.tree().leaf(id, path).is_some_and(|s| s.expr().is_some()) {
                bindings.push(Op::Set { id, path, slot: Slot::Const(value) });
                continue;
            }
            let (target, value) = iron_document::handle::resolve_target(store.tree(), store.reactive(), Leaf { node: id, path }, value)?;
            if let Some(prior) = writes.insert(target, value.clone()) && prior != value {
                return Err(format!("linked fields require conflicting values of {target}"));
            }
        }
    }
    let mut adds = BTreeMap::new();
    let mut ops = Vec::new();
    for (target, value) in writes {
        if store.tree().facet(target.node, target.path.facet).is_none() {
            let comp = adds.entry((target.node, target.path.facet)).or_insert_with(|| target.path.facet.default_facet());
            comp.set(target.path.field, Slot::Const(value)).map_err(|e| e.to_string())?;
        } else {
            ops.push(Op::Set { id: target.node, path: target.path, slot: Slot::Const(value) });
        }
    }
    // Remove a formula: the leaf keeps the value it shows now.
    if let Some(unbind) = patch.get("unbind").and_then(|v| v.as_array()) {
        for leaf in unbind {
            let path = leaf.as_str().ok_or("unbind takes leaf paths")?.parse::<LeafPath>().map_err(|e| e.to_string())?;
            let value = store.resolved(id, path).ok_or_else(|| format!("{id}.{path} has no value to keep"))?;
            if matches!(value, Value::Fn(_)) {
                return Err("a function has no constant form; edit its formula instead".into());
            }
            ops.push(Op::Set { id, path, slot: Slot::Const(value) });
        }
    }
    let mut added: Vec<_> = adds.into_iter().map(|((id, _), comp)| Op::AddFacet { id, facet: comp }).collect();
    added.append(&mut ops);
    for op in bindings {
        // A binding on an optional component not yet added adds it.
        if let Op::Set { id, path, slot } = &op
            && store.tree().facet(*id, path.facet).is_none()
        {
            let mut comp = path.facet.default_facet();
            comp.set(path.field, slot.clone()).map_err(|e| e.to_string())?;
            added.push(Op::AddFacet { id: *id, facet: comp });
        } else {
            added.push(op);
        }
    }
    if let Some(kinds) = patch.get("add").and_then(|v| v.as_array()) {
        for kind in kinds {
            let kind = kind.as_str().and_then(FacetKind::from_name).filter(|k| INSPECTOR_OPTIONAL.contains(&k.name())).ok_or("not an optional inspector component")?;
            if store.tree().facet(id, kind).is_none() { added.push(Op::AddFacet { id, facet: kind.default_facet() }); }
        }
    }
    if let Some(remove) = patch.get("remove").and_then(|v| v.as_array()) {
        for kind in remove {
            let kind = kind.as_str().and_then(FacetKind::from_name).filter(|k| INSPECTOR_OPTIONAL.contains(&k.name())).ok_or("not an optional inspector component")?;
            if store.tree().facet(id, kind).is_some() { added.push(Op::RemoveFacet { id, kind }); }
        }
    }
    Ok(added)
}

pub fn document_inspect_patch(app: &mut WorkerApp, node: String, patch: String) -> String {
    use iron_document::{Actor, Op};
    let mut run = || -> Result<serde_json::Value, String> {
        let patch: serde_json::Value = serde_json::from_str(&patch).map_err(|e| e.to_string())?;
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("no store")?;
        let ids = inspector_targets(&node, &patch)?;
        // An unbind keeps the value shown: current, not stale (§8.9).
        store.0.pull_nodes(&ids);
        let mut added = Vec::new();
        for id in ids {
            for op in inspector_patch_ops(&store.0, id, &patch)? {
                if let Op::Set { id, path, slot } = &op {
                    if let Some(Op::Set { slot: prior, .. }) = added.iter().find(|o| matches!(o, Op::Set { id: other, path: p, .. } if other == id && p == path)) {
                        if prior != slot { return Err(format!("linked fields require conflicting values of {id}.{path}")); }
                        continue;
                    }
                }
                added.push(op);
            }
        }
        added.retain(|op| match op {
            Op::Set { id, path, slot } => store.0.tree().leaf(*id, *path) != Some(slot),
            _ => true,
        });
        if added.is_empty() { return Ok(serde_json::json!({"ok": true})); }
        let label = patch.get("label").and_then(|v| v.as_str()).unwrap_or("edit appearance").to_owned();
        store.0.apply(iron_document::TransactionInput { label, actor: Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops: added, exact: false })
            .map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
        Ok(serde_json::json!({"ok": true}))
    };
    let result = run();
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// Edit one entity's `list(record(…))` argument (BL-2): add, remove, move
/// or set one field of an item (`types::ListEdit`), checked against the
/// port's type, as one undo step. A list written as a formula is edited as
/// its formula instead.
pub fn document_inspect_list(app: &mut WorkerApp, node: String, input: String, edit: String) -> String {
    let mut run = || -> Result<(), String> {
        let edit: iron_document::types::ListEdit = serde_json::from_str(&edit).map_err(|e| e.to_string())?;
        let entity: iron_document::NodeId = node.parse().map_err(|_| format!("{node:?} is not a node"))?;
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("no store")?;
        let doc = store.0.tree();
        let def = doc.get::<iron_document::facet::Instance>(entity).and_then(|i| i.def.constant()).and_then(|v| v.as_ref()).ok_or("not a component")?;
        let spec = iron_document::definition::inputs_of(doc, def)?.into_iter().find(|i| i.name == input).ok_or_else(|| format!("no input {input}"))?;
        let path: iron_document::LeafPath = format!("args.{input}").parse().map_err(|_| "bad input name")?;
        let slot = doc.leaf(entity, path).ok_or_else(|| format!("no argument {input}"))?;
        let current = slot.constant().cloned().ok_or("this list is a formula: edit the formula")?;
        let next = spec.ty.edit_list(&current, &edit)?;
        let op = iron_document::Op::Set { id: entity, path, slot: iron_document::Slot::Const(next) };
        store.0.apply(iron_document::TransactionInput { label: format!("edit {input}"), actor: iron_document::Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops: vec![op], exact: false })
            .map(|_| ()).map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))
    };
    let result = run();
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    match result { Ok(()) => serde_json::json!({"ok": true}), Err(e) => serde_json::json!({"ok": false, "error": e}) }.to_string()
}

pub fn document_inspect_scrub(app: &mut WorkerApp, node: String, leaf: String, phase: String, token: u32, value: f64, options: Option<String>) -> String {
    use iron_document::{Actor, GestureId, Handle, Value};
    let mut run = || -> Result<serde_json::Value, String> {
        let options: serde_json::Value = serde_json::from_str(options.as_deref().unwrap_or("{}")).map_err(|e| e.to_string())?;
        let ids = inspector_targets(&node, &options)?;
        let leaves: Vec<String> = if let Some(leaves) = options.get("leaves") { serde_json::from_value(leaves.clone()).map_err(|e| e.to_string())? } else { vec![leaf.clone()] };
        if leaves.is_empty() { return Err("a scrub needs a property".into()); }
        let paths = leaves.iter().map(|l| l.parse::<iron_document::LeafPath>().map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
        let channel = options.get("channel").and_then(|v| v.as_str());
        let alpha = channel == Some("alpha");
        // A colour picker's drag: `value` carries the whole colour packed as
        // 0xRRGGBBAA (exact in an f64), one preview per pointer move.
        let rgba = channel == Some("color");
        let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("no store")?;
        if phase == "begin" {
            for &id in &ids {
                for &path in &paths {
                    let current = inspector_current(&store.0, id, path);
                    if !(matches!(current, Some(Value::Number(_))) && !alpha && !rgba || matches!(current, Some(Value::Color(_))) && (alpha || rgba)) { return Err("this property cannot be scrubbed as a number".into()); }
                    if let Handle::Locked(why) = store.0.handle(id, path) { return Err(why); }
                }
            }
            let gesture = store.0.begin_gesture(&ids);
            return Ok(serde_json::json!({"ok": true, "token": gesture.0}));
        }
        if store.0.active_gesture() != Some(GestureId(token as u64)) { return Err("the gesture ended or was cancelled by another edit".into()); }
        match phase.as_str() {
            "move" => {
                if !value.is_finite() { return Err("value must be finite".into()); }
                let mut writes = std::collections::BTreeMap::new();
                for &id in &ids {
                    for &path in &paths {
                        let next = if rgba {
                            let packed = value.clamp(0.0, u32::MAX as f64) as u32;
                            Value::Color(packed.to_be_bytes().map(|c| c as f32 / 255.0))
                        } else if alpha {
                            let Some(Value::Color(mut color)) = inspector_current(&store.0, id, path) else { store.0.cancel_gesture(); return Err("no colour".into()); };
                            color[3] = value.clamp(0.0, 1.0) as f32;
                            Value::Color(color)
                        } else { Value::Number(value) };
                        // Through a binding to its source, as that is now.
                        let resolved = store.0.current(|s| iron_document::handle::resolve_target(s.tree(), s.reactive(), iron_document::Leaf { node: id, path }, next.clone()));
                        let (target, next) = match resolved { Ok(v) => v, Err(error) => { store.0.cancel_gesture(); return Err(error); } };
                        if let Some(prior) = writes.insert(target, next.clone()) && prior != next {
                            store.0.cancel_gesture();
                            return Err(format!("linked fields require conflicting values of {target}"));
                        }
                    }
                }
                for (target, next) in writes { store.0.preview(target.node, target.path, next); }
            }
            "commit" => {
                if let Some(r) = store.0.commit_gesture(format!("set {leaf}"), Actor::Human, crate::host_services::unix_millis()) {
                    r.map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
                }
            }
            "cancel" => store.0.cancel_gesture(),
            _ => return Err("unknown scrub phase".into()),
        }
        Ok(serde_json::json!({"ok": true}))
    };
    let result = run();
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() { activity.remaining_frames = 10; }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// The colours used in `node`'s composition, most used first (ties in tree
/// order): the colour picker's "On this page" swatches.
/// The colour picker's tokens (palette.rs): the document's, then the
/// built-in ones it does not have yet (`id` null: using one adds the
/// theme). Each with its light and dark value as hex, and which is shown.
pub fn document_tokens(app: &mut WorkerApp) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else { return "{}".into() };
    let doc = store.0.tree();
    let hex = |v: Option<&iron_document::Value>| match v {
        Some(iron_document::Value::Color(c)) => format!("#{}", c.iter().map(|x| format!("{:02x}", (x.clamp(0.0, 1.0) * 255.0).round() as u8)).collect::<String>()),
        _ => "#000000ff".into(),
    };
    let mut out: Vec<serde_json::Value> = Vec::new();
    let have = iron_document::palette::tokens(doc);
    for (name, &t) in &have {
        let tok = doc.get::<iron_document::facet::Token>(t);
        out.push(serde_json::json!({"id": t.to_string(), "name": name, "light": hex(tok.and_then(|x| x.light.constant())), "dark": hex(tok.and_then(|x| x.dark.constant()))}));
    }
    // In the built-in order, the document's own after.
    let order = |n: &str| iron_document::palette::BUILT_IN.iter().position(|(b, _, _)| *b == n).unwrap_or(usize::MAX);
    out.sort_by_key(|t| order(t["name"].as_str().unwrap_or("")));
    for (name, light, dark) in iron_document::palette::BUILT_IN {
        if !have.contains_key(*name) {
            out.push(serde_json::json!({"id": null, "name": name, "light": format!("{light}ff"), "dark": format!("{dark}ff")}));
        }
    }
    serde_json::json!({"dark": store.0.dark(), "tokens": out}).to_string()
}

pub fn document_colors(app: &mut WorkerApp, node: String) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else { return "[]".into() };
    let Ok(id) = node.parse::<iron_document::NodeId>() else { return "[]".into() };
    let doc = store.0.tree();
    let Some(root) = iron_document::composition::composition_of(doc, id) else { return "[]".into() };
    let mut seen: Vec<(String, usize)> = Vec::new();
    for n in doc.descendants(root) {
        for facet in doc.facets_of(n) {
            let kind = facet.kind();
            for field in facet.field_names() {
                let Ok(path) = iron_document::LeafPath::new(kind, field) else { continue };
                let Some(iron_document::Value::Color(c)) = store.0.resolved(n, path) else { continue };
                let hex = iron_document::Value::Color(c).to_string();
                match seen.iter_mut().find(|(h, _)| *h == hex) { Some(entry) => entry.1 += 1, None => seen.push((hex, 1)) }
            }
        }
    }
    seen.sort_by(|a, b| b.1.cmp(&a.1));
    serde_json::to_string(&seen.into_iter().take(40).map(|(h, _)| h).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into())
}

pub fn document_inspect_set(app: &mut WorkerApp, node: String, leaf: String, text: String) -> String {
    let fail = |e: String| serde_json::json!({"ok": false, "error": e}).to_string();
    let Ok(id) = node.parse::<iron_document::NodeId>() else { return fail(format!("bad id {node:?}")) };
    let Ok(path) = leaf.parse::<iron_document::LeafPath>() else { return fail(format!("no leaf {leaf:?}")) };
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return fail("no store".into()) };
    // A command authors from values: current ones, not stale (§8.9).
    store.0.pull_nodes(&[id]);
    let Some(current) = store.0.resolved(id, path) else { return fail(format!("{id} has no {leaf}")) };
    let value = match inspector_value(&current, &text) { Ok(v) => v, Err(e) => return fail(e) };
    // One transaction through the leaf's handle, outside the gesture
    // overlay: a drag in progress is left alone unless this conflicts with it.
    let now = crate::host_services::unix_millis();
    let result = match store.0.set_through_handle(id, path, value, format!("set {leaf}"), iron_document::Actor::Human, now) {
        Ok(None) => serde_json::json!({"ok": true, "version": store.0.authored().version().0}),
        Ok(Some(applied)) => serde_json::json!({"ok": true, "version": applied.version.0}),
        Err(error) => serde_json::json!({"ok": false, "error": error}),
    };
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    result.to_string()
}

pub fn document_compositions(app: &mut WorkerApp) -> String {
    use iron_document::composition::{self, Dims};
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return "[]".into();
    };
    let doc = store.0.tree();
    let list: Vec<serde_json::Value> = composition::compositions(doc)
        .into_iter()
        .map(|c| {
            let name = doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
            let dims = match composition::dims(doc, c) {
                Some(Dims::Three) => "3d",
                _ => "2d",
            };
            serde_json::json!({"id": c.to_string(), "name": name, "dims": dims, "session": c.is_session()})
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// The layers panel's rows (plans/specs/layers-panel.md §7.1): the visible
/// rows of the composition `source` (an id or name), descending into each
/// row whose key is in `open_json` (a JSON array of keys). `{"ok", "composition",
/// "dims", "rows", "total"}`.
pub fn document_layers(app: &mut WorkerApp, source: String, open_json: String) -> String {
    let fail = |e: String| serde_json::json!({"ok": false, "error": e}).to_string();
    // A page listed is a page asked about: its repeats and conditionals are
    // made from its values as they are now, even while it rests.
    if let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>()
        && let Some(c) = find_composition(store.0.tree(), &source)
    {
        store.0.pull_nodes(&[c]);
    }
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else { return fail("no store".into()) };
    let doc = store.0.tree();
    let Some(c) = find_composition(doc, &source) else { return fail(format!("no composition {source:?}")) };
    let open: std::collections::BTreeSet<String> = match serde_json::from_str(&open_json) {
        Ok(o) => o,
        Err(e) => return fail(format!("open: {e}")),
    };
    let mut rows = iron_document::layers::rows(doc, c, &open);
    let notes = store.0.problem_notes();
    for row in &mut rows {
        row.problem = row.id.parse().ok().and_then(|id| notes.get(&id)).map(|n| n.join("\n"));
    }
    let dims = match iron_document::composition::dims(doc, c) {
        Some(iron_document::composition::Dims::Three) => "3d",
        _ => "2d",
    };
    serde_json::json!({"ok": true, "composition": c.to_string(), "dims": dims, "total": rows.len(), "rows": rows}).to_string()
}

/// Set the selection from HTML (layers-panel.md §7.2): `items_json` is
/// `[{node, panel, chain?}]`, a chain being the select tool's (ids joined by
/// spaces, the node last); one left out is the node's lineage in its own
/// composition. `mode` is `replace`, `add` or `toggle`. One session change,
/// which the select tool reads back.
pub fn document_select(app: &mut WorkerApp, items_json: String, mode: String) -> String {
    use iron_document::{NodeId, Value};
    let fail = |e: String| serde_json::json!({"ok": false, "error": e}).to_string();
    #[derive(serde::Deserialize)]
    struct Item {
        node: String,
        #[serde(default)]
        panel: Option<String>,
        #[serde(default)]
        chain: Option<String>,
    }
    let items: Vec<Item> = match serde_json::from_str(&items_json) {
        Ok(i) => i,
        Err(e) => return fail(format!("items: {e}")),
    };
    if !matches!(mode.as_str(), "replace" | "add" | "toggle") {
        return fail(format!("unknown mode {mode:?}; use replace, add or toggle"));
    }
    if let Some(mut active) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active.remaining_frames = 10;
    }
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return fail("no store".into()) };
    let doc = store.0.tree();
    let mut picked = Vec::new();
    for item in items {
        let Some(id) = item.node.parse::<NodeId>().ok().filter(|&id| doc.is_live(id)) else { return fail(format!("no node {}", item.node)) };
        let chain = match item.chain.filter(|c| !c.is_empty()) {
            Some(c) => c,
            None => iron_document::layers::key(&iron_document::layers::lineage(doc, id)),
        };
        if chain.split(' ').next_back() != Some(item.node.as_str()) && chain.split(' ').next_back() != Some(id.to_string().as_str()) {
            return fail(format!("chain {chain:?} does not end at {}", item.node));
        }
        let mut data = std::collections::BTreeMap::new();
        if let Some(panel) = item.panel.filter(|p| !p.is_empty()) {
            data.insert("panel".to_owned(), Value::Str(panel));
        }
        data.insert("chain".to_owned(), Value::Str(chain));
        picked.push((id, data));
    }
    let mut next = if mode == "replace" { Vec::new() } else { store.0.selection() };
    for (id, data) in picked {
        match next.iter().position(|(n, _)| *n == id) {
            Some(i) if mode == "toggle" => {
                next.remove(i);
            }
            Some(i) => next[i] = (id, data),
            None => next.push((id, data)),
        }
    }
    match store.0.set_selection(&next) {
        Ok(()) => serde_json::json!({"ok": true, "selected": next.iter().map(|(n, _)| n.to_string()).collect::<Vec<_>>()}).to_string(),
        Err(e) => fail(e.to_string()),
    }
}

/// A composition named by id or name (as a view's `source` names it).
fn find_composition(doc: Tree<'_>, source: &str) -> Option<iron_document::NodeId> {
    use iron_document::composition;
    let name_of = |c: iron_document::NodeId| doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
    composition::compositions(doc).into_iter().find(|&c| c.to_string() == source || name_of(c).as_deref() == Some(source))
}

/// The composition settings menu's state (free-running.md §3): the stored
/// run mode, whether its own view would be free running now, and the live
/// sources that make it so, by name.
pub fn document_composition_info(app: &mut WorkerApp, source: String) -> String {
    use iron_document::composition;
    let fail = |e: String| serde_json::json!({"ok": false, "error": e}).to_string();
    let world = app.world();
    let (Some(store), Some(sources)) = (world.get_resource::<crate::document_bridge::DocumentStore>(), world.get_resource::<crate::document_bridge::liveness::LiveSources>()) else {
        return fail("no store".into());
    };
    let doc = store.0.tree();
    let Some(c) = find_composition(doc, &source) else { return fail(format!("no composition {source:?}")) };
    let reach = composition::reach(doc, &[c], &sources.0);
    let name_of = |c: iron_document::NodeId| doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned))).unwrap_or_else(|| c.to_string());
    serde_json::json!({
        "ok": true,
        "id": c.to_string(),
        "run": composition::run_mode(doc, c).as_str(),
        "live": reach.live,
        "running": reach.running.iter().map(|&s| name_of(s)).collect::<Vec<_>>(),
    })
    .to_string()
}

/// Set a composition's run mode: one transaction, or a session op for a
/// session composition (the Library, Stats), which history never sees.
pub fn document_set_run_mode(app: &mut WorkerApp, source: String, mode: String) -> String {
    use iron_document::{Actor, Op, Slot, TransactionInput, Value};
    let fail = |e: String| serde_json::json!({"ok": false, "error": e}).to_string();
    if !matches!(mode.as_str(), "auto" | "always" | "on_demand") {
        return fail(format!("unknown run mode {mode:?}; use auto, always or on_demand"));
    }
    if let Some(mut active) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active.remaining_frames = 10;
    }
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return fail("no store".into()) };
    let Some(c) = find_composition(store.0.tree(), &source) else { return fail(format!("no composition {source:?}")) };
    let op = Op::Set { id: c, path: "composition.run".parse().expect("declared leaf"), slot: Slot::Const(Value::Enum(mode)) };
    if c.is_session() {
        return match store.0.apply_session(vec![op]) {
            Ok(()) => serde_json::json!({"ok": true}).to_string(),
            Err(e) => fail(e.to_string()),
        };
    }
    let input = TransactionInput { label: "set run mode".into(), actor: Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops: vec![op], exact: false };
    match store.0.apply(input) {
        Ok(a) => serde_json::json!({"ok": true, "version": a.version.0}).to_string(),
        Err(es) => fail(es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")),
    }
}

pub fn document_schema() -> String {
    iron_document::registry::schema_json().to_string()
}

/// Run a command (iron_document `commands.rs`) by id. Engine commands
/// travel with the keys (`ToolKeys`), so they apply in the order they were
/// asked for: a tool's transaction from an earlier key reaches
/// `PendingTransactions` when the tool handles it, and an undo queued
/// straight into `HistoryRequests` would overtake it on a slow frame
/// (undoing the previous change instead). A shell command, or an unknown
/// id, is refused here: the shell runs its own.
pub fn command(app: &mut WorkerApp, id: String) {
    match iron_document::commands::find(&id) {
        Some(c) if c.runs == iron_document::commands::Runs::Engine => {
            if let Some(mut keys) = app.world_mut().get_resource_mut::<crate::bevy_app::select::ToolKeys>() {
                keys.0.push((c.id.to_owned(), 0));
            }
        }
        Some(_) => warn!("command {id}: the shell runs it"),
        None => warn!("unknown command {id}"),
    }
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

/// The command registry (`commands.rs`) as JSON: id, label, icon, whether
/// it needs a selection, its clipboard use and where it runs.
pub fn commands() -> String {
    iron_document::commands::registry_json().to_string()
}

pub fn set_modifiers(app: &mut WorkerApp, bits: u8) {
    if let Some(mut m) = app.world_mut().get_resource_mut::<crate::bevy_app::select::ShellModifiers>()
        && m.0 != bits
    {
        m.0 = bits;
    }
}

pub fn tool_key(app: &mut WorkerApp, key: String, bits: u8) {
    if let Some(mut keys) = app.world_mut().get_resource_mut::<crate::bevy_app::select::ToolKeys>() {
        keys.0.push((key.to_lowercase(), bits));
    }
}

/// `at` is a canvas point in CSS px (Paste here); the engine places it in
/// window px, as a pointer move is.
pub fn clipboard_paste(app: &mut WorkerApp, text: String, at: Option<(f32, f32)>) {
    let at = at.map(|(x, y)| app.to_physical_size(x, y));
    if let Some(mut clip) = app.world_mut().get_resource_mut::<crate::bevy_app::select::Clipboard>() {
        clip.pastes.push((text, at));
    }
}

pub fn key_down(app: &mut WorkerApp, key: String) {

    if let Some((bevy_key_code, logical_key)) = map_key_str_to_bevy_key(&key) {
        let event = KeyboardInput {
            key_code: bevy_key_code,
            logical_key,
            text: None,
            state: ButtonState::Pressed,
            window: app.window,
            repeat: false,
        };

        // info!("sending key event: {:?}", event);
        app.world_mut().write_message(event);
    }

    // Original ActiveInfo update (can be removed if camera controller fully relies on ButtonInput)
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

pub fn key_up(app: &mut WorkerApp, key: String) {

    if let Some((bevy_key_code, logical_key)) = map_key_str_to_bevy_key(&key) {
        let event = KeyboardInput {
            key_code: bevy_key_code,
            logical_key,
            state: ButtonState::Released,
            window: app.window,
            text: None,
            repeat: false,
        };
        app.world_mut().write_message(event);
    }

    // Original ActiveInfo update (can be removed if camera controller fully relies on ButtonInput)
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

pub fn solve_bench(iterations: u32, repeats: u32) -> String {
    use bevy::platform::time::Instant;
    let repeats = repeats.max(1);
    iron_solve::bench::run(iterations, 1);
    let t0 = Instant::now();
    let s = iron_solve::bench::run(iterations, repeats);
    let elapsed = t0.elapsed().as_secs_f64();
    serde_json::json!({
        "vars": s.vars.len(),
        "iterations": s.iterations,
        "evaluations": s.evaluations,
        "repeats": repeats,
        "us_per_solve": elapsed * 1e6 / repeats as f64,
        "max_required_residual": s.max_required_residual,
        "max_strong_residual": s.max_strong_residual,
    })
    .to_string()
}

const INSPECTOR_OPTIONAL: &[&str] = &["fill", "stroke", "corners", "arc", "shadow", "blur", "mask", "appearance", "gradient", "group_clip", "layout", "layout_item", "rules", "trim", "constraints"];

/// A host's answer to an `EngineEvent::Queries` request (iron_document
/// `query.rs`): the Model's plain JSON when `ok`, else what went wrong.
/// Answers whether it was taken (a newer request drops it).
pub fn query_result(app: &mut WorkerApp, node: String, seq: u64, ok: bool, payload: serde_json::Value) -> Result<String, String> {
    let node = node.parse::<iron_document::NodeId>().map_err(|e| e.to_string())?;
    let mut store = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>().ok_or("document bridge not installed")?;
    let taken = crate::document_bridge::motion::take_answer(&mut store.bypass_change_detection().0, node, seq, ok, payload);
    // An answer is published at the next frame: an idle engine must run one
    // (bitter-lesson BL-11), or it shows only when something else wakes it.
    if taken && let Some(mut active) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active.remaining_frames = active.remaining_frames.max(2);
    }
    Ok(serde_json::json!({"taken": taken}).to_string())
}

/// The font picker's list (plans/specs/text.md §4): the catalog, the
/// installed families on a native host, and which are loaded now.
pub fn fonts() -> String {
    let e = iron_text::engine();
    let mut v: serde_json::Value = serde_json::from_str(&iron_text::catalog::to_json()).expect("catalog JSON");
    v["system"] = serde_json::json!(e.system_families());
    v["loaded"] = serde_json::json!(iron_text::catalog::FAMILIES.iter().filter(|f| e.has_family(f.name)).map(|f| f.name).collect::<Vec<_>>());
    v.to_string()
}

/// Live previews for families the build step could not draw (installed
/// fonts), as `previews.json` holds them.
pub fn font_previews(names: Vec<String>) -> String {
    iron_text::previews_json(&names, 20.0).to_string()
}

/// The host's textarea changed (`bevy_app::text_tool::TextInput::Replace`).
pub fn text_input(app: &mut WorkerApp, text: String, anchor: u32, focus: u32) {
    if let Some(mut t) = app.world_mut().get_resource_mut::<crate::bevy_app::text_tool::TextTool>() {
        t.inputs.push(crate::bevy_app::text_tool::TextInput::Replace { text, anchor, focus });
    }
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

/// A caret motion by the canvas layout: `up`, `down`, `home`, `end`.
pub fn text_motion(app: &mut WorkerApp, motion: String, extend: bool) {
    use iron_text::Motion;
    let motion = match motion.as_str() {
        "up" => Motion::Up,
        "down" => Motion::Down,
        "home" => Motion::LineStart,
        "end" => Motion::LineEnd,
        "left" => Motion::Left,
        "right" => Motion::Right,
        _ => return,
    };
    if let Some(mut t) = app.world_mut().get_resource_mut::<crate::bevy_app::text_tool::TextTool>() {
        t.inputs.push(crate::bevy_app::text_tool::TextInput::Motion { motion, extend });
    }
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

/// Bind a leaf to an expression, or with `expr` empty, unbind it, keeping
/// its current value (plans/specs/text.md §6: a readout's content). One
/// transaction either way.
pub fn document_inspect_bind(app: &mut WorkerApp, node: String, leaf: String, expr: String) -> String {
    use iron_document::{Actor, Expr, LeafPath, NodeId, Op, Slot, TransactionInput};
    let fail = |e: String| serde_json::json!({"ok": false, "error": e}).to_string();
    let Ok(id) = node.parse::<NodeId>() else { return fail(format!("bad id {node:?}")) };
    let Ok(path) = leaf.parse::<LeafPath>() else { return fail(format!("no leaf {leaf:?}")) };
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return fail("no store".into()) };
    let slot = if expr.trim().is_empty() {
        // The value it keeps is current, not stale (§8.9).
        store.0.pull_nodes(&[id]);
        match store.0.resolved(id, path) {
            Some(v) => Slot::Const(v),
            None => return fail(format!("{id} has no {leaf}")),
        }
    } else {
        match Expr::parse(expr.trim()) {
            Ok(e) => Slot::bound(e),
            Err(e) => return fail(e.to_string()),
        }
    };
    let label = if matches!(slot, Slot::Bound(_)) { format!("bind {leaf}") } else { format!("unbind {leaf}") };
    let input = TransactionInput { label, actor: Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops: vec![Op::Set { id, path, slot }], exact: false };
    let result = match store.0.apply(input) {
        Ok(a) => serde_json::json!({"ok": true, "version": a.version.0}),
        Err(es) => serde_json::json!({"ok": false, "error": es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")}),
    };
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    result.to_string()
}

/// Style text (plans/specs/text.md §2.1): `patch` is a `RunStyle` as JSON.
/// While `node` is being edited with a range selected, the range takes it
/// (previewed with the edit, committed with it); otherwise the whole node
/// does, in one transaction, and its runs lose the properties it sets, as
/// in Figma.
pub fn document_text_style(app: &mut WorkerApp, node: String, patch: String) -> String {
    use iron_document::facet::Fill;
    use iron_document::{Actor, FacetKind, LeafStruct, Op, Slot, TransactionInput, Value};
    let fail = |e: String| serde_json::json!({"ok": false, "error": e}).to_string();
    let options: serde_json::Value = match serde_json::from_str(&patch) { Ok(v) => v, Err(e) => return fail(e.to_string()) };
    let ids = match inspector_targets(&node, &options) { Ok(ids) => ids, Err(e) => return fail(e) };
    let id = ids[0];
    let patch: iron_text::RunStyle = match serde_json::from_str(&patch) {
        Ok(p) => p,
        Err(e) => return fail(e.to_string()),
    };
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    if let Some(mut tool) = app.world_mut().get_resource_mut::<crate::bevy_app::text_tool::TextTool>()
        && ids.len() == 1
        && tool.editing() == Some(id)
        && tool.has_range()
    {
        tool.inputs.push(crate::bevy_app::text_tool::TextInput::Style(patch));
        return serde_json::json!({"ok": true, "range": true}).to_string();
    }
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return fail("no store".into()) };
    // A command authors from values: current ones, not stale (§8.9).
    store.0.pull_nodes(&ids);
    let mut ops = Vec::new();
    for id in ids {
        if store.0.tree().live(id).is_none_or(|n| n.ty.name() != "text") {
            return fail(format!("{id} is not text"));
        }
        let leaf = |p: &str| p.parse::<iron_document::LeafPath>().expect("declared leaf");
        let mut set = |path: &str, v: Value| ops.push(Op::Set { id, path: leaf(path), slot: Slot::Const(v) });
        if let Some(f) = &patch.family { set("font.family", Value::Str(f.clone())); }
        if let Some(v) = patch.size { set("font.size", Value::Number(v as f64)); }
        if let Some(v) = patch.weight { set("font.weight", Value::Number(v as f64)); }
        if let Some(v) = patch.italic { set("font.italic", Value::Bool(v)); }
        if let Some(v) = patch.underline { set("font.underline", Value::Bool(v)); }
        if let Some(v) = patch.strike { set("font.strike", Value::Bool(v)); }
        if let Some(c) = patch.color {
            if store.0.tree().facet(id, FacetKind::Fill).is_some() {
                set("fill.color", Value::Color(c));
            } else {
                let mut fill = Fill::default();
                fill.color = Slot::Const(Value::Color(c));
                ops.push(Op::AddFacet { id, facet: fill.wrap() });
            }
        }
        let text = iron_document::text::content(&store.0, id);
        let runs = iron_document::text::runs(&store.0, id);
        let cleared = iron_text::runs::clear(&text, &runs, &patch);
        if cleared != runs {
            ops.push(Op::Set { id, path: leaf("text.runs"), slot: Slot::Const(Value::Str(iron_text::runs::to_json(&cleared))) });
        }
    }
    if ops.is_empty() {
        return serde_json::json!({"ok": true}).to_string();
    }
    let input = TransactionInput { label: "style text".into(), actor: Actor::Human, ts: crate::host_services::unix_millis(), idempotency_key: None, ops, exact: false };
    match store.0.apply(input) {
        Ok(a) => serde_json::json!({"ok": true, "version": a.version.0}).to_string(),
        Err(es) => fail(es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")),
    }
}

/// A style shortcut inside a text edit: `bold`, `italic`, `underline`,
/// `strike` (`bevy_app::text_tool::TextInput::Toggle`).
pub fn text_toggle(app: &mut WorkerApp, what: String) {
    if let Some(mut t) = app.world_mut().get_resource_mut::<crate::bevy_app::text_tool::TextTool>() {
        t.inputs.push(crate::bevy_app::text_tool::TextInput::Toggle(what));
    }
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
}

/// A render inspector's legend (plans/specs/render-inspector.md §2): the
/// watched panel's chunks and how its view culls them.
pub fn document_render_inspector(app: &mut WorkerApp, panel: String) -> String {
    crate::document_bridge::inspector::info(app.world(), &panel).to_string()
}

/// Set what a render inspector draws: `{"tint", "dim", "outlines"}`, each
/// a bool, missing ones left as they are.
pub fn document_render_inspector_options(app: &mut WorkerApp, panel: String, options: String) -> String {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&options) else {
        return serde_json::json!({"ok": false, "error": "options must be JSON"}).to_string();
    };
    let Some(mut all) = app.world_mut().get_resource_mut::<crate::document_bridge::inspector::InspectorOptions>() else {
        return serde_json::json!({"ok": false, "error": "no inspector"}).to_string();
    };
    let o = all.0.entry(panel).or_default();
    let flag = |k: &str, old: bool| v.get(k).and_then(|b| b.as_bool()).unwrap_or(old);
    *o = crate::document_bridge::inspector::Options { tint: flag("tint", o.tint), dim: flag("dim", o.dim), outlines: flag("outlines", o.outlines), tiles: flag("tiles", o.tiles) };
    let o = *o;
    if let Some(mut active_info) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active_info.remaining_frames = 10;
    }
    serde_json::json!({"ok": true, "tint": o.tint, "dim": o.dim, "outlines": o.outlines, "tiles": o.tiles}).to_string()
}


// ---- narratives (plans/specs/narrative-panel.md) ----------------------------

fn narrative_run(app: &mut WorkerApp, run: impl FnOnce(&mut iron_document::Store) -> Result<serde_json::Value, String>) -> String {
    let result = match app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() {
        Some(mut store) => run(&mut store.0),
        None => Err("document bridge not installed".into()),
    };
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() {
        activity.remaining_frames = 10;
    }
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

fn edit_actor(actor: &str) -> iron_document::Actor {
    if actor == "model" { iron_document::Actor::Model } else { iron_document::Actor::Human }
}

fn apply_ops(store: &mut iron_document::Store, label: &str, actor: &str, ops: Vec<iron_document::Op>) -> Result<u64, String> {
    if ops.is_empty() {
        return Ok(store.authored().version().0);
    }
    let applied = store
        .apply(iron_document::TransactionInput { label: label.into(), actor: edit_actor(actor), ts: crate::host_services::unix_millis(), idempotency_key: None, ops, exact: false })
        .map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
    Ok(applied.version.0)
}

fn narrative_source(store: &iron_document::Store, source: &str) -> Result<iron_document::NodeId, String> {
    iron_document::narrative::find(store.tree(), source).ok_or_else(|| format!("no narrative {source:?}"))
}

/// The narratives in the document: `{"ok", "narratives": [{"id", "name", "blocks"}]}`.
pub fn narrative_list(app: &mut WorkerApp) -> String {
    narrative_run(app, |store| {
        let doc = store.tree();
        let list: Vec<_> = iron_document::narrative::narratives(doc)
            .into_iter()
            .map(|n| serde_json::json!({"id": n.to_string(), "name": iron_document::narrative::name(doc, n), "blocks": doc.children(n).len()}))
            .collect();
        Ok(serde_json::json!({"ok": true, "narratives": list}))
    })
}

/// One narrative's blocks for the panel: `{"ok", "id", "name", "version",
/// "blocks": [{"id", "kind", "level", "show", "focus", "text", "marks"}]}`.
/// Each mention and value mark also carries its target's `label` (name,
/// else type) and `stale` (the target is gone).
pub fn narrative_read(app: &mut WorkerApp, source: String) -> String {
    narrative_run(app, |store| {
        let n = narrative_source(store, &source)?;
        let doc = store.tree();
        let label = |t: iron_document::NodeId| -> String {
            match doc.live(t) {
                None => String::new(),
                Some(node) => doc
                    .get::<iron_document::facet::Name>(t)
                    .and_then(|nm| nm.text.constant().and_then(|v| v.as_str().map(str::to_owned)))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| node.ty.name().to_owned()),
            }
        };
        let blocks: Vec<serde_json::Value> = iron_document::narrative::blocks(doc, n)
            .into_iter()
            .map(|(id, c)| {
                let mut v = serde_json::to_value(&c).expect("block serialises");
                v["id"] = serde_json::json!(id.to_string());
                if let Some(marks) = v["marks"].as_array_mut() {
                    for m in marks.iter_mut() {
                        if let Some(t) = m["target"].as_str().and_then(iron_document::narrative::target_node) {
                            m["label"] = serde_json::json!(label(t));
                            m["stale"] = serde_json::json!(!doc.is_live(t));
                        }
                    }
                }
                v
            })
            .collect();
        Ok(serde_json::json!({"ok": true, "id": n.to_string(), "name": iron_document::narrative::name(doc, n), "version": doc.version().0, "blocks": blocks}))
    })
}

/// Apply block edits (`narrative::Edit`, JSON list) as one transaction:
/// `{"ok", "version", "minted": {key: id}}`.
pub fn narrative_edit(app: &mut WorkerApp, source: String, edits: String, label: String, actor: String) -> String {
    narrative_run(app, |store| {
        let n = narrative_source(store, &source)?;
        let edits: Vec<iron_document::narrative::Edit> = serde_json::from_str(&edits).map_err(|e| format!("edits: {e}"))?;
        let planned = iron_document::narrative::plan(store.tree(), n, &edits)?;
        let label = if label.is_empty() { "edit narrative".to_owned() } else { label };
        let version = apply_ops(store, &label, &actor, planned.ops)?;
        let minted: serde_json::Map<String, serde_json::Value> = planned.minted.into_iter().map(|(k, v)| (k, serde_json::json!(v.to_string()))).collect();
        Ok(serde_json::json!({"ok": true, "version": version, "minted": minted}))
    })
}

/// A new narrative named `name` holding `markdown`'s blocks: `{"ok", "id", "version"}`.
pub fn narrative_create(app: &mut WorkerApp, name: String, markdown: String, actor: String) -> String {
    narrative_run(app, |store| {
        let mut blocks = iron_document::narrative::parse_markdown(&markdown);
        if blocks.is_empty() {
            blocks.push(iron_document::narrative::BlockContent::default());
        }
        let (id, ops) = iron_document::narrative::create_ops(store.tree(), &name, &blocks);
        let version = apply_ops(store, &format!("add narrative {name}"), &actor, ops)?;
        Ok(serde_json::json!({"ok": true, "id": id.to_string(), "version": version}))
    })
}

/// A narrative as markdown (export): `{"ok", "name", "markdown"}`.
pub fn narrative_markdown(app: &mut WorkerApp, source: String) -> String {
    narrative_run(app, |store| {
        let n = narrative_source(store, &source)?;
        Ok(serde_json::json!({"ok": true, "name": iron_document::narrative::name(store.tree(), n), "markdown": iron_document::narrative::to_markdown(store.tree(), n, false)}))
    })
}

/// Every live value in a narrative, formatted, keyed by the expression it
/// shows (`narrative::value_expr`): `{"ok", "values": {expr: text}, "errors": {expr: message}}`.
pub fn narrative_values(app: &mut WorkerApp, source: String) -> String {
    narrative_run(app, |store| {
        use iron_document::narrative;
        let n = narrative_source(store, &source)?;
        let mut values = serde_json::Map::new();
        let mut errors = serde_json::Map::new();
        let keys: Vec<String> = narrative::blocks(store.tree(), n).into_iter().flat_map(|(_, c)| c.marks.into_iter().filter(|m| m.kind == "value").filter_map(|m| narrative::value_expr(&m))).collect();
        for key in keys {
            if values.contains_key(&key) || errors.contains_key(&key) {
                continue;
            }
            // What a mark shows is current, from a hidden page too: only
            // what it reads is brought up to date (engine spec §4.1).
            let result = iron_document::Expr::parse(&key)
                .map_err(|e| e.to_string())
                .and_then(|e| store.current(|s| e.eval(&|l| s.resolved(l.node, l.path))).map_err(|e| e.to_string()));
            match result {
                Ok(v) => {
                    values.insert(key, serde_json::json!(v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())));
                }
                Err(e) => {
                    errors.insert(key, serde_json::json!(e));
                }
            }
        }
        Ok(serde_json::json!({"ok": true, "values": values, "errors": errors}))
    })
}

/// Cross-probe from HTML (a narrative's mention): `action` `hover` lights
/// `node` and its counterparts in every composition, `unhover` clears it,
/// `select` selects it (ECM §7.2). `{"ok"}`.
pub fn narrative_probe(app: &mut WorkerApp, node: String, action: String) -> String {
    let id = if node.is_empty() { None } else { node.parse::<iron_document::NodeId>().ok() };
    let live = id.filter(|&id| app.world().get_resource::<crate::document_bridge::DocumentStore>().is_some_and(|s| s.0.tree().is_live(id)));
    if let Some(mut sel) = app.world_mut().get_resource_mut::<crate::SelectionState>() {
        match action.as_str() {
            "hover" => {
                sel.probe = live;
                sel.hovered = live;
            }
            "unhover" => {
                sel.probe = None;
                sel.hovered = None;
            }
            "select" => sel.selected = live.into_iter().collect(),
            // `node` is a list here, separated by spaces; empty clears it.
            "mark" => {
                let marked: Vec<iron_document::NodeId> = node.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                if sel.marked != marked {
                    sel.marked = marked;
                }
            }
            _ => return serde_json::json!({"ok": false, "error": format!("unknown probe action {action:?}")}).to_string(),
        }
    }
    if let Some(mut activity) = app.world_mut().get_resource_mut::<ActivityControl>() {
        activity.remaining_frames = 10;
    }
    serde_json::json!({"ok": live.is_some() || action == "unhover" || action == "mark"}).to_string()
}

/// The timeline page's playhead (timeline.md §4.1, `EN-20`): `{"ok",
/// "page", "id", "t", "playing", "rate", "loop_in", "loop_out", "end"}`,
/// `end` where the page's last clip ends. `id` is empty until something
/// creates the page's clock.
pub fn clock_read(app: &mut WorkerApp) -> String {
    narrative_run(app, |store| {
        use crate::document_bridge::clock;
        let n = |f: &str| clock::read(store, f).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let page = clock::page(store);
        let id = page.and_then(|p| store.clock_of(p));
        Ok(serde_json::json!({
            "ok": true,
            "page": page.map(|p| p.to_string()).unwrap_or_default(),
            "page_name": page.and_then(|p| store.tree().get::<iron_document::facet::Name>(p).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned)).unwrap_or_default(),
            "id": id.map(|c| c.to_string()).unwrap_or_default(),
            "t": page.map_or(0.0, |p| store.playhead(p)),
            "playing": clock::playing(store),
            "autokey": iron_document::timeline_view::autokey(store),
            "rate": if id.is_some() { n("rate") } else { 1.0 },
            "loop_in": n("loop_in"),
            "loop_out": n("loop_out"),
            "end": clock::end_of_clips(store),
        }))
    })
}

/// Set clock fields from JSON (`{"t": 1.5, "playing": true}`): session
/// ops, never saved or undone. The clock is created when missing.
pub fn clock_set(app: &mut WorkerApp, fields: String) -> String {
    narrative_run(app, |store| {
        let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&fields).map_err(|e| format!("clock_set: {e}"))?;
        let mut out: Vec<(&str, iron_document::Value)> = Vec::new();
        for (k, v) in &map {
            let value = match (k.as_str(), v) {
                ("playing" | "autokey", serde_json::Value::Bool(b)) => iron_document::Value::Bool(*b),
                ("t" | "rate" | "loop_in" | "loop_out", serde_json::Value::Number(x)) => iron_document::Value::Number(x.as_f64().unwrap_or(0.0)),
                _ => return Err(format!("clock_set: bad field {k} = {v}")),
            };
            out.push((k.as_str(), value));
        }
        crate::document_bridge::clock::set(store, &out)?;
        let t = crate::document_bridge::clock::page(store).map_or(0.0, |p| store.playhead(p));
        Ok(serde_json::json!({"ok": true, "t": t}))
    })
}

/// Navigate the timeline's time axis (timeline.md §6), as session ops:
/// `{"fit": width}` fits every clip into `width` document px;
/// `{"pan": dx, "zoom": z, "at": x}` pans by `dx` px and zooms by `z` (log,
/// positive out) about document x `at`; `{"scroll": dy}` scrolls the rows
/// by `dy` document px (`axis.y0`). `{"ok", "t0", "pps", "y0"}` after.
pub fn timeline_axis(app: &mut WorkerApp, fields: String) -> String {
    narrative_run(app, |store| {
        use iron_document::timeline_view as tv;
        let v: serde_json::Value = serde_json::from_str(&fields).map_err(|e| format!("timeline_axis: {e}"))?;
        let n = |k: &str| v.get(k).and_then(|x| x.as_f64());
        if let Some(part) = v.get("open").and_then(|x| x.as_str()).and_then(|x| x.parse::<iron_document::NodeId>().ok()) {
            // A part's rows inside a transition, open or closed (session).
            store.set_inside_open(part, v.get("on").and_then(|x| x.as_bool()).unwrap_or(true));
        } else if let (Some(t0), Some(pps)) = (n("t0"), n("pps")) {
            // Put the axis back where it was (the state editor, leaving a
            // transition, restores the document's view).
            let comp = tv::find(store).ok_or("no timeline composition")?;
            let set = |f: &str, v: f64| iron_document::Op::Set { id: comp, path: iron_document::facet::LeafPath::new(iron_document::facet::FacetKind::Axis, f).expect("axis field"), slot: iron_document::Slot::Const(iron_document::Value::Number(v)) };
            store.apply_session(vec![set("t0", t0.max(0.0)), set("pps", pps.clamp(tv::PPS.0, tv::PPS.1)), set("y0", n("y0").unwrap_or(0.0).max(0.0))]).map_err(|e| e.message)?;
        } else if let Some(t) = n("cursor") {
            // The playhead inside a transition (its preview), seconds.
            let comp = tv::find(store).ok_or("no timeline composition")?;
            store.apply_session(vec![iron_document::Op::Set { id: comp, path: iron_document::facet::LeafPath::new(iron_document::facet::FacetKind::Axis, "cursor").expect("axis field"), slot: iron_document::Slot::Const(iron_document::Value::Number(t.max(0.0))) }]).map_err(|e| e.message)?;
        } else if let Some(w) = n("fit") {
            tv::fit(store, w)?;
        } else if let Some(dy) = n("scroll") {
            tv::scroll(store, dy)?;
        } else {
            tv::navigate(store, n("pan").unwrap_or(0.0), n("zoom").unwrap_or(0.0), n("at").unwrap_or(0.0))?;
        }
        let comp = tv::find(store).ok_or("no timeline composition")?;
        let read = |f: &str| iron_document::facet::LeafPath::new(iron_document::facet::FacetKind::Axis, f).ok().and_then(|p| store.resolved(comp, p)).and_then(|v| v.as_f64());
        Ok(serde_json::json!({"ok": true, "t0": read("t0"), "pps": read("pps"), "y0": read("y0")}))
    })
}

/// The timeline's rows for its DOM column (timeline.md §12.3): `{"ok",
/// "rows": [{"kind", "label", "y", "target", "prop", "clip", "error",
/// "keyed"}], "y0", "zoom", "label_w", "ruler_h", "row_h"}`, `y` in
/// document px; `zoom` is CSS px per document px, so a row sits at
/// `(y − y0)·zoom` CSS px from the view's top, whatever the pixel ratio.
/// `keyed`: whether a key of the row's clip is at the playhead.
pub fn timeline_rows(app: &mut WorkerApp, panel: String) -> String {
    let camera = app.world().get_resource::<crate::document_bridge::ViewCameras>().and_then(|c| c.0.get(&panel).copied()).unwrap_or_default();
    narrative_run(app, |store| {
        use iron_document::timeline_view as tv;
        let clock = tv::page(store).and_then(|p| store.clock_of(p)).ok_or("no clock yet")?;
        let comp = tv::find(store);
        let plan = tv::plan(store, clock, comp);
        let doc = store.tree();
        let pieces = comp.map(|c| tv::pieces(store, c)).unwrap_or_default();
        let rows: Vec<serde_json::Value> = tv::rows(&plan)
            .into_iter()
            .map(|r| {
                let keyed = r.clip.is_some_and(|c| {
                    let base = iron_document::time::start(doc, c) + doc.relations_from(c).find(|x| x.rel == iron_document::RelKind::Animates).and_then(|x| x.data.get("offset").and_then(|v| v.as_f64())).unwrap_or(0.0);
                    let now = store.clip_time(c);
                    iron_document::time::keys(doc, c).iter().any(|k| (base + k.t - now).abs() <= tv::AT_KEY)
                });
                // A state lane says what state it is in at the playhead, and
                // the transition it is going through, if any.
                let mut state = serde_json::Value::Null;
                if r.lane
                    && let Some(port) = r.prop.as_deref().and_then(|p| p.strip_prefix("args."))
                    && let Ok(path) = iron_document::facet::LeafPath::new(iron_document::FacetKind::Args, port)
                {
                    let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
                    let leaf = iron_document::Leaf { node: r.target, path };
                    let now_state = read(leaf).and_then(|v| v.as_str().map(str::to_owned));
                    let run = iron_document::expand::linked_definition(doc, r.target).and_then(|def| {
                        let (m, _) = iron_document::machine::machines(doc, def).into_iter().find(|(_, p)| p == port)?;
                        let (t, p, from, to) = machine_running(store, &read, def, m, r.target, leaf)?;
                        let name = doc.get::<iron_document::facet::Name>(t).and_then(|x| x.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
                        Some(serde_json::json!({"name": name, "progress": p, "from": from, "to": to}))
                    });
                    // The state's place among the machine's states: its hue.
                    let names = iron_document::expand::linked_definition(doc, r.target).and_then(|def| iron_document::machine::machines(doc, def).into_iter().find(|(_, p)| p == port)).map(|(m, _)| iron_document::machine::state_names(doc, m)).unwrap_or_default();
                    let shown = run.as_ref().and_then(|r| r.get("to").and_then(|v| v.as_str()).map(str::to_owned)).or_else(|| now_state.clone());
                    let index = shown.and_then(|s| names.iter().position(|n| *n == s)).unwrap_or(0);
                    state = serde_json::json!({"state": now_state, "running": run, "index": index});
                }
                // Inside a transition: the channel's slice, if it has one.
                let tween = plan.objects.iter().flat_map(|o| &o.props).find(|p| Some(&p.prop) == r.prop.as_ref() && p.slice.is_some()).and_then(|p| p.slice.as_ref()).and_then(|s| s.tween).map(|w| w.to_string());
                // Its bars (an object row: all its properties'), for the
                // column to select.
                let slice_bar = |p: &tv::Prop| p.slice.as_ref().and_then(|s| s.tween).and_then(|w| pieces.get(&format!("slice {w}"))).map(|n| n.to_string());
                let bars: Vec<String> = match (&plan.inside, r.kind) {
                    (Some(i), "object") if !i.open.contains(&r.target) => pieces.get(&format!("part {}", r.target)).map(|n| vec![n.to_string()]).unwrap_or_default(),
                    (Some(_), "object") => plan.objects.iter().find(|o| o.target == r.target).into_iter().flat_map(|o| &o.props).filter_map(slice_bar).collect(),
                    (Some(_), _) => plan.objects.iter().find(|o| o.target == r.target).into_iter().flat_map(|o| &o.props).filter(|p| Some(&p.prop) == r.prop.as_ref()).filter_map(slice_bar).collect(),
                    _ => Vec::new(),
                };
                // Why its clip does not drive the property (`EN-20`): it
                // cannot (the clip's error: its target is bound), or
                // something ranked above clips drives it now (waiting).
                let why = r.clip.and_then(|c| store.time_errors().get(&c).cloned()).or_else(|| {
                    let path: iron_document::LeafPath = r.prop.as_deref()?.parse().ok()?;
                    r.clip?;
                    let s = store.reactive().signal(iron_document::Leaf { node: r.target, path })?;
                    (s.producer != iron_document::ProducerId::CLIPS).then(|| {
                        let who = match s.producer {
                            iron_document::ProducerId::MACHINES => "its component's states".to_owned(),
                            iron_document::ProducerId::LAYOUT => "auto layout".to_owned(),
                            p => store.producer_name(p),
                        };
                        format!("waiting: {who} drives {} now, so the clip does not", r.prop.as_deref().unwrap_or("it"))
                    })
                });
                // An instance's part: its clips can become a behaviour.
                let instance = (r.kind == "object").then(|| iron_document::promote::instance_of_part(doc, r.target)).flatten().map(|e| e.to_string());
                serde_json::json!({"instance": instance, "kind": r.kind, "label": r.label, "y": r.y, "target": r.target.to_string(), "prop": r.prop, "clip": r.clip.map(|c| c.to_string()), "error": r.error || why.is_some(), "why": why, "keyed": keyed, "lane": r.lane, "state": state, "tween": tween, "bars": bars, "open": plan.inside.as_ref().map(|i| i.open.contains(&r.target))})
            })
            .collect();
        let axis = |f: &str, d: f64| comp.and_then(|c| iron_document::facet::LeafPath::new(iron_document::facet::FacetKind::Axis, f).ok().and_then(|p| store.resolved(c, p))).and_then(|v| v.as_f64()).unwrap_or(d);
        let label_w = axis("label_w", 160.0);
        let inside = plan.inside.as_ref().map(|i| serde_json::json!({"from": i.from, "to": i.to, "own": i.own, "secs": i.secs, "transition": i.transition.map(|t| t.to_string()), "cursor": axis("cursor", 0.0)}));
        Ok(serde_json::json!({"ok": true, "rows": rows, "y0": axis("y0", 0.0), "zoom": camera.zoom, "label_w": label_w, "ruler_h": plan.ruler_h(), "row_h": tv::ROW_H, "top": plan.top(), "inset": plan.inset(), "inside": inside}))
    })
}

/// A timeline row's key buttons (timeline.md §12.3): `prev` and `next` move
/// the playhead to the clip's previous or next key (session ops), `toggle`
/// adds a key at the playhead holding the value shown, or removes the key
/// there (a transaction). `{"ok", "t"}` or `{"ok", "version"}`.
pub fn timeline_key(app: &mut WorkerApp, action: String, clip: String) -> String {
    narrative_run(app, |store| {
        use iron_document::timeline_view as tv;
        let clip: iron_document::NodeId = clip.parse().map_err(|_| format!("not a node id: {clip}"))?;
        match action.as_str() {
            "prev" | "next" => {
                let Some(t) = tv::step_key(store, clip, if action == "prev" { -1 } else { 1 }) else { return Ok(serde_json::json!({"ok": true, "t": store.clip_time(clip)})) };
                // The timeline's page, which carries the pages it shows:
                // the clip's among them, in step (`EN-20`).
                crate::document_bridge::clock::set(store, &[("playing", iron_document::Value::Bool(false)), ("t", iron_document::Value::Number(t))])?;
                Ok(serde_json::json!({"ok": true, "t": t}))
            }
            "toggle" => {
                let ops = tv::toggle_key_ops(store, clip)?;
                let label = if ops.iter().any(|o| matches!(o, iron_document::Op::Delete { .. })) { "remove key" } else { "add key" };
                let version = apply_ops(store, label, "human", ops)?;
                Ok(serde_json::json!({"ok": true, "version": version}))
            }
            _ => Err(format!("timeline_key: unknown action {action:?} (prev, next, toggle)")),
        }
    })
}

/// The inspector's animation actions on one property (timeline.md §12.3):
/// `key` is the ◇ beside a field (toggle a key at the playhead, or start an
/// animation there); `draw_on` keys `trim.end` 0 → 1 over a second with Easy
/// Ease (`leaf` is ignored). One transaction each.
pub fn inspect_animate(app: &mut WorkerApp, node: String, leaf: String, action: String) -> String {
    narrative_run(app, |store| {
        use iron_document::timeline_view as tv;
        let id: iron_document::NodeId = node.parse().map_err(|_| format!("not a node id: {node}"))?;
        let (ops, label) = match action.as_str() {
            "key" => {
                let path: iron_document::LeafPath = leaf.parse().map_err(|e| format!("{e}"))?;
                let ops = tv::key_leaf_ops(store, iron_document::Leaf { node: id, path })?;
                let label = if ops.iter().any(|o| matches!(o, iron_document::Op::Delete { .. })) { "remove key" } else { "add key" };
                (ops, label)
            }
            "draw_on" => (tv::draw_on_ops(store, id, 1.0)?, "draw on"),
            _ => return Err(format!("inspect_animate: unknown action {action:?} (key, draw_on)")),
        };
        let version = apply_ops(store, label, "human", ops)?;
        Ok(serde_json::json!({"ok": true, "version": version}))
    })
}

/// Nodes a mention can name (the `#` menu): live, named, not session or
/// derived, whose name contains `query` (case-insensitive), at most 20,
/// best first. `{"ok", "targets": [{"id", "name", "type", "composition"}]}`.
pub fn narrative_targets(app: &mut WorkerApp, query: String) -> String {
    narrative_run(app, |store| {
        let doc = store.tree();
        let q = query.to_lowercase();
        let skip = ["block", "narrative", "session", "selection", "port_spec", "template", "override", "constraint", "contour", "point"];
        let mut hits: Vec<(usize, String, iron_document::NodeId)> = Vec::new();
        for node in doc.nodes() {
            let id = node.id;
            if id.is_session() || id.is_expanded() || node.tombstoned.is_some() || skip.contains(&node.ty.name()) {
                continue;
            }
            let Some(name) = doc.get::<iron_document::facet::Name>(id).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned))).filter(|n| !n.is_empty()) else { continue };
            let lower = name.to_lowercase();
            let Some(at) = lower.find(&q) else { continue };
            hits.push((at * 1000 + name.len(), name, id));
        }
        hits.sort();
        let targets: Vec<_> = hits
            .into_iter()
            .take(20)
            .map(|(_, name, id)| {
                let comp = iron_document::composition::composition_of(doc, id).and_then(|c| doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned))));
                serde_json::json!({"id": id.to_string(), "name": name, "type": doc.live(id).map(|n| n.ty.name()), "composition": comp})
            })
            .collect();
        Ok(serde_json::json!({"ok": true, "targets": targets}))
    })
}

// ---- the Latency view (plans/rendering/latency-view.md) ---------------------

/// The Latency view's composition and square, for panel `panel`. Builds the
/// session composition on first use (`document_bridge::LatencyRequested`).
/// `fields` may hold `{"place": [x, y]}`: put the square's centre at that
/// panel-local CSS point (a session op, never in history). Answers
/// `{"ok", "ready", "composition", "target", "centre": [x, y]}`, the centre
/// in panel-local CSS px, or `ready: false` until the composition and the
/// panel exist.
pub fn document_latency(app: &mut WorkerApp, panel: String, fields: String) -> String {
    use iron_document::{Op, Slot, Value, facet::{Name, Transform2d}};
    let fail = |e: String| serde_json::json!({"ok": false, "error": e}).to_string();
    let v: serde_json::Value = if fields.trim().is_empty() { serde_json::json!({}) } else {
        match serde_json::from_str(&fields) { Ok(v) => v, Err(e) => return fail(format!("latency: {e}")) }
    };
    if let Some(mut active) = app.world_mut().get_resource_mut::<ActivityControl>() {
        active.remaining_frames = 10;
    }
    let Some(mut wanted) = app.world_mut().get_resource_mut::<crate::document_bridge::LatencyRequested>() else { return fail("no document bridge".into()) };
    wanted.0 = true;
    let dpr = app.world().get_resource::<crate::Dpr>().map_or(1.0, |d| d.0);
    let view = app.world().get_resource::<crate::document_bridge::PanelViews>().and_then(|v| v.get(&panel).cloned());
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else { return fail("no store".into()) };
    let doc = store.0.tree();
    let Some(comp) = find_composition(doc, iron_document::standard::LATENCY).filter(|c| c.is_session()) else {
        return serde_json::json!({"ok": true, "ready": false}).to_string();
    };
    let Some(target) = doc.children(comp).iter().copied().find(|&c| doc.get::<Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(iron_document::standard::LATENCY_TARGET)) else {
        return fail("latency composition has no target".into());
    };
    let Some(view) = view.filter(|v| v.composition == Some(comp)) else {
        return serde_json::json!({"ok": true, "ready": false, "composition": comp.to_string(), "target": target.to_string()}).to_string();
    };
    let half = iron_document::standard::LATENCY_TARGET_SIZE / 2.0;
    // Window px to the view's document px, and back (`PanelView::affine`).
    let affine = view.affine();
    if let Some(p) = v.get("place").and_then(|p| p.as_array()) {
        let (Some(x), Some(y)) = (p.first().and_then(|x| x.as_f64()), p.get(1).and_then(|y| y.as_f64())) else { return fail("place: [x, y]".into()) };
        let window = kurbo::Point::new(view.rect.x as f64 + x * dpr, view.rect.y as f64 + y * dpr);
        let d = affine.inverse() * window;
        let set = |path: &str, n: f64| Op::Set { id: target, path: path.parse().expect("declared leaf"), slot: Slot::Const(Value::Number(n)) };
        let ops = vec![set("transform2d.x", d.x - half), set("transform2d.y", d.y - half), set("transform2d.rot", 0.0)];
        if let Err(e) = store.0.apply_session(ops) {
            return fail(e.to_string());
        }
    }
    let doc = store.0.tree();
    let t = doc.get::<Transform2d>(target);
    let leaf = |s: Option<&Slot>| s.and_then(|s| s.constant()).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let (tx, ty) = (leaf(t.map(|t| &t.x)), leaf(t.map(|t| &t.y)));
    let w = affine * kurbo::Point::new(tx + half, ty + half);
    let centre = [(w.x - view.rect.x as f64) / dpr, (w.y - view.rect.y as f64) / dpr];
    serde_json::json!({"ok": true, "ready": true, "composition": comp.to_string(), "target": target.to_string(), "centre": centre}).to_string()
}

/// The machine panel's data (machines.md §6): for the main `node` is in
/// (the main or one of its parts), or the instance `node` shows, the
/// component's machines: states, transitions with their tweens, which
/// transition each pair of states runs, the channels, strip or graph
/// layout. For an instance, also the state it is in now and the transition
/// it is in, if any. And the pin, wherever it is (for the canvas chip).
/// `{"ok", "view": {"def", "name", "main", "entity", "machines"} | null,
/// "pinned": {"def", "name", "machine", "state", "scrub"} | null}`.
/// A channel's value as the state editor shows it: a number, a colour as
/// `#rrggbbaa`, or words.
fn shown_value(v: &iron_document::Value) -> serde_json::Value {
    match v {
        iron_document::Value::Number(x) => serde_json::json!(x),
        iron_document::Value::Str(t) => serde_json::json!(t),
        other => serde_json::json!(other.to_string()),
    }
}

pub fn machine_view(app: &mut WorkerApp, node: String) -> String {
    // A read polled by the shell: no frames asked for (narrative_run asks).
    let run = |store: &iron_document::Store| -> Result<serde_json::Value, String> {
        use iron_document::{expand, machine, NodeId};
        let doc = store.tree();
        let name_of = |n: NodeId| doc.get::<iron_document::facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
        let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
        let text = |n: NodeId, p: &str| read(iron_document::Leaf { node: n, path: p.parse().expect("declared") }).and_then(|v| v.as_str().map(str::to_owned));
        let num = |n: NodeId, p: &str| read(iron_document::Leaf { node: n, path: p.parse().expect("declared") }).and_then(|v| v.as_f64());
        let kids = |n: NodeId, t: &str| doc.children(n).iter().copied().filter(|c| !c.is_expanded() && doc.live(*c).is_some_and(|x| x.ty.name() == t)).collect::<Vec<_>>();
        let pin = store.pinned_state().cloned();
        let pinned = pin.as_ref().map(|p| serde_json::json!({"def": p.def.to_string(), "name": name_of(p.def), "machine": p.machine.to_string(), "state": p.state, "scrub": p.scrub.as_ref().map(|(f, t, x)| serde_json::json!({"from": f, "to": t, "progress": x}))}));
        // Which component: the main the node is in, else the instance it shows.
        let node: Option<NodeId> = node.parse().ok().filter(|&n| doc.is_live(n));
        let main = node.map(|n| n.path()[0]).filter(|&m| expand::main_definition(doc, m).is_some());
        let entity = if main.is_some() { None } else {
            node.and_then(|n| if doc.live(n).is_some_and(|x| x.ty.name() == "entity") { Some(n) } else { iron_document::composition::figured_by(doc, n) })
        };
        // A definition named directly: the editor opened on a component.
        let named_def = node.filter(|&n| doc.live(n).is_some_and(|x| x.ty.name() == "definition"));
        let entity = if named_def.is_some() { None } else { entity };
        let def = named_def.or_else(|| main.and_then(|m| expand::main_definition(doc, m))).or_else(|| entity.and_then(|e| expand::linked_definition(doc, e)));
        let Some(def) = def else { return Ok(serde_json::json!({"ok": true, "view": null, "pinned": pinned, "shared": store.shared_edits()})) };
        let machines: Vec<serde_json::Value> = machine::machines(doc, def)
            .into_iter()
            .map(|(m, port)| {
                let states: Vec<String> = machine::state_names(doc, m);
                let transitions: Vec<_> = kids(m, "transition").into_iter().map(|t| {
                    let tweens: Vec<_> = kids(t, "tween").into_iter().map(|w| serde_json::json!({
                        "id": w.to_string(), "channel": text(w, "tween.channel"), "start": num(w, "tween.start"), "end": num(w, "tween.end"), "ease": text(w, "tween.ease"),
                        "shaped": matches!(read(iron_document::Leaf { node: w, path: "tween.shape".parse().expect("declared") }), Some(iron_document::Value::Fn(_))),
                    })).collect();
                    serde_json::json!({"id": t.to_string(), "name": name_of(t), "from": text(t, "transition.from"), "to": text(t, "transition.to"), "ms": num(t, "transition.ms"), "ease": text(t, "transition.ease"), "tweens": tweens,
                        "ms_formula": doc.leaf(t, "transition.ms".parse().expect("declared")).is_some_and(|s| s.expr().is_some())})
                }).collect();
                let mc = machine::copy_of(doc, entity, m);
                let mut pairs = Vec::new();
                for a in &states {
                    for b in states.iter().filter(|b| *b != a) {
                        let p = machine::plan(doc, &read, def, mc, a, b);
                        let moves = machine::arrow(doc, &read, def, m, a, b).map(|x| x.2).unwrap_or_default();
                        pairs.push(serde_json::json!({"from": a, "to": b, "transition": p.as_ref().map(|p| machine::copy_source(p.transition).to_string()), "ms": p.as_ref().map(|p| p.ms), "moves": moves}));
                    }
                }
                // Each state's pose: a value per channel, which it sets (the
                // rest are the channel's rest value), and for each set one
                // the patch it comes from and the states that share it.
                let all = machine::patches(doc, m);
                let state_ids: Vec<_> = kids(m, "state").into_iter().map(|s| {
                    let name = name_of(s).unwrap_or_default();
                    let pose = machine::pose(doc, &read, def, m, &name).unwrap_or_default();
                    let mut own = Vec::new();
                    let mut by = serde_json::Map::new();
                    for (_, c, _) in machine::channels(doc, def) {
                        let Some(p) = iron_document::variation::winner(&all, &states, &name, &c) else { continue };
                        let ties = iron_document::variation::ties(&all, &states, &name, &c).len();
                        by.insert(c.clone(), serde_json::json!({"patch": p.id.to_string(), "states": p.region.values(&states), "ties": ties}));
                        own.push(c);
                    }
                    let values: serde_json::Map<String, serde_json::Value> = machine::channels(doc, def).into_iter().map(|(c, n, _)| (n, pose.get(&c).map_or(serde_json::Value::Null, shown_value))).collect();
                    serde_json::json!({"id": s.to_string(), "name": name_of(s), "pose": values, "own": own, "by": by})
                }).collect();
                let current = entity.map(|e| {
                    let leaf = iron_document::Leaf { node: e, path: iron_document::facet::LeafPath::new(iron_document::FacetKind::Args, &port).expect("an argument path") };
                    let state = read(leaf).and_then(|v| v.as_str().map(str::to_owned));
                    let run = machine_running(store, &read, def, m, e, leaf);
                    serde_json::json!({"state": state, "transition": run.as_ref().map(|r| r.0.to_string()), "progress": run.as_ref().map(|r| r.1), "from": run.as_ref().map(|r| r.2.clone()), "to": run.as_ref().map(|r| r.3.clone())})
                });
                serde_json::json!({
                    "id": m.to_string(), "port": port, "states": state_ids, "transitions": transitions, "pairs": pairs,
                    "layout": if machine::is_strip(doc, &read, m) { "strip" } else { "graph" },
                    "order": machine::strip_order(doc, &read, m),
                    "pinned": pin.as_ref().filter(|p| p.machine == m).map(|p| p.state.clone()),
                    "default": doc.children(def).iter().copied().find(|&c| doc.get::<iron_document::facet::Port>(c).is_some() && name_of(c).as_deref() == Some(port.as_str())).and_then(|c| doc.get::<iron_document::facet::Port>(c).and_then(|p| p.signal.constant()).and_then(|v| v.as_str()).map(str::to_owned)),
                    "current": current,
                })
            })
            .collect();
        // The component's main, for "Edit main" from an instance.
        let main_of = expand::main_of(doc, def);
        // Each channel with the parts that read it (the editor's rows are
        // parts and their properties): the part as the main shows it.
        let readers = machine::readers(doc, def);
        let channels: Vec<_> = machine::channels(doc, def).into_iter().map(|(c, n, rest)| {
            let kind = match rest { iron_document::Value::Color(_) => "color", iron_document::Value::Str(_) => "text", _ => "number" };
            let parts: Vec<_> = readers.get(&c).into_iter().flatten().map(|(p, path)| serde_json::json!({
                "node": p.to_string(), "shown": main_of.and_then(|u| NodeId::expanded(u, *p)).map(|s| s.to_string()), "name": name_of(*p).unwrap_or_else(|| doc.live(*p).map_or("part", |x| x.ty.name()).to_owned()), "path": path.to_string(),
            })).collect();
            serde_json::json!({"id": c.to_string(), "name": n, "rest": shown_value(&rest), "kind": kind, "parts": parts})
        }).collect();
        Ok(serde_json::json!({"ok": true, "pinned": pinned, "shared": store.shared_edits(), "view": {
            "def": def.to_string(), "name": name_of(def), "main": main.map(|m| m.to_string()), "entity": entity.map(|e| e.to_string()), "machines": machines, "channels": channels, "main_of": main_of.map(|u| u.to_string()),
        }}))
    };
    let result = match app.world().get_resource::<crate::document_bridge::DocumentStore>() {
        Some(store) => run(&store.0),
        None => Err("document bridge not installed".into()),
    };
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// The transition an instance's machine `m` (a definition's) is going
/// through now: the keyed one the clock drives, else one an event started
/// (the player's last advance). (the definition's transition, progress,
/// from, to).
fn machine_running(store: &iron_document::Store, read: &dyn Fn(iron_document::Leaf) -> Option<iron_document::Value>, def: iron_document::NodeId, m: iron_document::NodeId, entity: iron_document::NodeId, leaf: iron_document::Leaf) -> Option<(iron_document::NodeId, f64, String, String)> {
    use iron_document::machine;
    let doc = store.tree();
    if let Some((t, p, f, g)) = machine::progress_at(doc, read, def, machine::copy_of(doc, Some(entity), m), leaf, &|c| store.clip_time(c)) {
        return Some((machine::copy_source(t), p, f, g));
    }
    store.running_machines().iter().find_map(|r| {
        let t = machine::copy_source(r.transition);
        (r.entity == entity && doc.live(t).and_then(|n| n.parent) == Some(m)).then(|| (t, r.progress, r.from.clone(), r.to.clone()))
    })
}

/// What a key on a state lane stands for (the timeline's double-click,
/// machines.md §6): the component, machine and instance, the state it
/// keys and the one before it. `{"ok", "def", "machine", "entity", "state",
/// "from"}`, or `{"ok": false}` when it keys no machine's state.
pub fn state_key(app: &mut WorkerApp, key: String) -> String {
    let run = |store: &iron_document::Store| -> Result<serde_json::Value, String> {
        use iron_document::{machine, NodeId};
        let doc = store.tree();
        let key: NodeId = key.parse().map_err(|_| format!("not a node id: {key}"))?;
        let clip = doc.live(key).and_then(|n| n.parent).ok_or("not a key")?;
        let prop = doc.get::<iron_document::facet::Clip>(clip).and_then(|c| c.prop.constant()).and_then(|v| v.as_str()).map(str::to_owned).ok_or("not a clip's key")?;
        let port = prop.strip_prefix("args.").ok_or("not a state key")?.to_owned();
        let entity = doc.relations_from(clip).find(|r| r.rel == iron_document::RelKind::Animates).map(|r| r.to).ok_or("animates nothing")?;
        let def = iron_document::expand::linked_definition(doc, entity).ok_or("not an instance")?;
        let (m, _) = machine::machines(doc, def).into_iter().find(|(_, p)| *p == port).ok_or("no machine follows it")?;
        let keys = iron_document::time::keys(doc, clip);
        let i = keys.iter().position(|k| k.id == key).ok_or("not in its clip")?;
        let word = |v: &iron_document::Value| v.as_str().map(str::to_owned);
        let state = word(&keys[i].value);
        let from = if i > 0 { word(&keys[i - 1].value) } else { doc.leaf(entity, iron_document::facet::LeafPath::new(iron_document::FacetKind::Args, &port).map_err(|e| e.to_string())?).and_then(|s| s.constant()).and_then(word) };
        let entity_name = doc.get::<iron_document::facet::Name>(entity).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
        Ok(serde_json::json!({"ok": true, "def": def.to_string(), "machine": m.to_string(), "entity": entity.to_string(), "entity_name": entity_name, "state": state, "from": from.filter(|f| Some(f) != state.as_ref())}))
    };
    let result = match app.world().get_resource::<crate::document_bridge::DocumentStore>() {
        Some(store) => run(&store.0),
        None => Err("document bridge not installed".into()),
    };
    result.unwrap_or_else(|error| serde_json::json!({"ok": false, "error": error})).to_string()
}

/// The Entities panel's list (`EN-21`): every entity under the model root,
/// with its definition, the pages that picture it (none: pictured nowhere)
/// and whether it is awake. `{"ok", "entities": [{"id", "name",
/// "definition": {"id", "name"} | null, "pages": [{"id", "name", "figure",
/// "figures"}] (each page once, with its first figure and how many),
/// "awake"}]}`. Reads the model root and each entity's figures only.
/// Start an entity's accumulators and traces over (`EN-21`, the
/// Inspector's Reset): each accumulator back at its initial value, each
/// trace forgetting its past. Session state, so no transaction and no undo.
/// `{"ok", "reset": n}`.
pub fn document_reset_state(app: &mut WorkerApp, entity: String) -> String {
    let Ok(entity) = entity.parse::<iron_document::NodeId>() else {
        return serde_json::json!({"ok": false, "error": format!("{entity:?} is not a node id")}).to_string();
    };
    let Some(mut store) = app.world_mut().get_resource_mut::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "document bridge not installed"}).to_string();
    };
    if !store.0.tree().is_live(entity) {
        return serde_json::json!({"ok": false, "error": format!("{entity} is not in the document")}).to_string();
    }
    let n = store.0.reset_state(entity);
    serde_json::json!({"ok": true, "reset": n}).to_string()
}

/// The ports of other entities `port` could be connected to now (`EN-21`,
/// the Inspector's Connect menu), asked when it opens:
/// `{"ok", "ports": [{"port", "name", "entity", "entity_name"}]}`.
pub fn document_port_candidates(app: &mut WorkerApp, port: String) -> String {
    let Ok(port) = port.parse::<iron_document::NodeId>() else {
        return serde_json::json!({"ok": false, "error": format!("{port:?} is not a node id")}).to_string();
    };
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "document bridge not installed"}).to_string();
    };
    let doc = store.0.tree();
    let name_of = |n: iron_document::NodeId| doc.get::<iron_document::facet::Name>(n).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned)));
    let read = |l: iron_document::Leaf| store.0.resolved(l.node, l.path);
    // Entities drawn on a page this one is drawn on (all of them when it is
    // drawn nowhere): a wire to a page out of sight is the agent's or the
    // model view's to make, not a menu's of every plot in the document.
    let pages = |e: iron_document::NodeId| -> Vec<iron_document::NodeId> { iron_document::composition::figures_of(doc, e).into_iter().filter_map(|f| iron_document::composition::composition_of(doc, f)).collect() };
    let here = doc.live(port).and_then(|n| n.parent).map(pages).unwrap_or_default();
    let ports: Vec<serde_json::Value> = iron_document::author::port_candidates(doc, &read, port)
        .into_iter()
        .filter(|(_, e)| here.is_empty() || pages(*e).iter().any(|p| here.contains(p)))
        .map(|(q, e)| serde_json::json!({"port": q.to_string(), "name": name_of(q), "entity": e.to_string(), "entity_name": name_of(e)}))
        .collect();
    serde_json::json!({"ok": true, "ports": ports}).to_string()
}

pub fn document_entities(app: &mut WorkerApp) -> String {
    let Some(store) = app.world().get_resource::<crate::document_bridge::DocumentStore>() else {
        return serde_json::json!({"ok": false, "error": "document bridge not installed"}).to_string();
    };
    let doc = store.0.tree();
    let name = |id: iron_document::NodeId| doc.get::<iron_document::facet::Name>(id).and_then(|n| n.text.constant()).and_then(|v| v.as_str().map(str::to_owned));
    let Some(model) = iron_document::composition::model_root(doc) else {
        return serde_json::json!({"ok": true, "entities": []}).to_string();
    };
    let entity_ty = iron_document::TypeId::lookup("entity").expect("registered");
    let entities: Vec<serde_json::Value> = doc
        .nodes_of_type_in(model, entity_ty)
        .into_iter()
        .filter(|&e| doc.is_live(e) && !e.is_expanded())
        .map(|e| {
            let def = iron_document::expand::linked_definition(doc, e)
                .or_else(|| doc.get::<iron_document::facet::Instance>(e).and_then(|i| i.def.constant()).and_then(|v| v.as_ref()));
            // One per page, its first figure there; how many figures it has.
            let mut pages: Vec<(iron_document::NodeId, iron_document::NodeId, usize)> = Vec::new();
            for f in iron_document::composition::figures_of(doc, e) {
                let Some(c) = iron_document::composition::composition_of(doc, f) else { continue };
                match pages.iter_mut().find(|(p, _, _)| *p == c) {
                    Some((_, _, n)) => *n += 1,
                    None => pages.push((c, f, 1)),
                }
            }
            let pages: Vec<serde_json::Value> = pages.into_iter().map(|(c, f, n)| serde_json::json!({"id": c.to_string(), "name": name(c), "figure": f.to_string(), "figures": n})).collect();
            serde_json::json!({
                "id": e.to_string(),
                "name": name(e),
                "definition": def.map(|d| serde_json::json!({"id": d.to_string(), "name": name(d)})),
                "pages": pages,
                "awake": store.0.entity_awake(e),
            })
        })
        .collect();
    serde_json::json!({"ok": true, "entities": entities}).to_string()
}

/// The workspace's view selector strip (panel-primitives.md): the views
/// `std:workspace` (or a document's override of it) offers, in order.
/// `{"ok", "strip": ["layers", "model", "composition:library", …]}`.
pub fn workspace_strip(app: &mut WorkerApp) -> String {
    let result = match app.world().get_resource::<crate::document_bridge::DocumentStore>() {
        Some(store) => {
            let r = iron_document::contexts::Resolver::new(store.0.tree(), store.0.contexts());
            let strip = r.workspace_values().get(iron_document::contexts::Field::STRIP).to_owned();
            serde_json::json!({"ok": true, "strip": strip.split_whitespace().collect::<Vec<_>>()})
        }
        None => serde_json::json!({"ok": false, "error": "document bridge not installed"}),
    };
    result.to_string()
}

/// Request/poll a content-only GPU picture of a 2D or 3D composition (its
/// name or `#id`), or of a 3D one through a camera node (`#id`). A 2D one may
/// crop to a `region` (`[x0, y0, x1, y1]`, composition px) or to what `panel`
/// shows of it, at `density` picture px per composition px
/// (`capture::start`). These only mutate session resources.
pub fn document_picture(app: &mut WorkerApp, source: String, region: Option<Vec<f64>>, density: Option<f64>, panel: Option<String>) -> String {
    match crate::document_bridge::capture::start(app.world_mut(), &source, region, density, panel) {
        Ok(ticket) => serde_json::json!({"ok": true, "ticket": ticket}),
        Err(error) => serde_json::json!({"ok": false, "error": error}),
    }.to_string()
}
pub fn document_picture_poll(app: &mut WorkerApp, ticket: u64, cancel: bool) -> String {
    crate::document_bridge::capture::poll(app.world_mut(), ticket, cancel).to_string()
}
