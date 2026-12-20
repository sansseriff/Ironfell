//! What the views show, as the store's observers, and everything that runs
//! on time (reactive-engine.md §8.2, §10.2): one call to
//! `Store::advance` a frame brings layout glides, machines, traces and
//! accumulators, queries, items entering and leaving and the playhead to the
//! frame clock. The compositions it reports moving are live sources, so
//! their views render every frame until it rests (free-running.md §2).

use super::DocumentStore;
use super::liveness::LiveSources;
use bevy::prelude::*;
use iron_document::NodeId;
use std::collections::{BTreeMap, BTreeSet};

/// What the views show, as the store's observers (reactive-engine.md §8.2):
/// a region per composition each panel and open embed shows, kept in step
/// with the views. The whole composition counts until views report their
/// visible rectangles (phase 4, step 3). A loaded document is a new store:
/// its observers are registered again.
pub fn observe(mut store: ResMut<DocumentStore>, views: Res<super::PanelViews>, embeds: Res<super::EmbedViews>, captures: Query<&super::capture::CaptureView>, mut held: Local<BTreeMap<String, (iron_document::ObserverId, iron_document::Interest)>>) {
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let _timer = crate::vector::probe::Timer::new("graph observe");
    if store.0.observing_all() {
        store.0.set_observe_all(false);
        held.clear();
    }
    let everything = [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0];
    let mut want: BTreeMap<String, iron_document::Interest> = BTreeMap::new();
    {
        for view in &views.0 {
            for c in super::liveness::panel_compositions(view) {
                want.insert(format!("{}:{c}", view.panel), iron_document::Interest::Region { composition: c, rect: everything, zoom: 1.0 });
            }
        }
        for e in embeds.0.iter().filter(|e| e.open) {
            want.insert(e.key.clone(), iron_document::Interest::Region { composition: e.source, rect: everything, zoom: 1.0 });
        }
        // A picture being taken shows its page as a panel would: a page on
        // no panel wakes for it, so what changed while it rested (a theme
        // switch recolouring its tokens) reaches the drawing it reads.
        for c in &captures {
            want.insert(format!("capture/{}", c.ticket), iron_document::Interest::Region { composition: c.source, rect: everything, zoom: 1.0 });
        }
    }
    if want.len() == held.len() && want.iter().all(|(k, i)| held.get(k).is_some_and(|(_, h)| h == i)) {
        return;
    }
    let store = store.bypass_change_detection();
    held.retain(|k, (id, _)| {
        let keep = want.contains_key(k);
        if !keep {
            store.0.unobserve(*id);
        }
        keep
    });
    for (k, i) in want {
        match held.get_mut(&k) {
            Some((id, h)) if *h != i => {
                store.0.reobserve(*id, i.clone());
                *h = i;
            }
            Some(_) => {}
            None => {
                let id = store.0.observe(i.clone());
                held.insert(k, (id, i));
            }
        }
    }
}

/// The requests to the host's Model service (`model_loader.ts`).
fn send(events: &crate::host_events::HostEvents, due: Vec<iron_document::query::Request>) {
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let _timer = crate::vector::probe::Timer::new("graph send");
    if due.is_empty() {
        return;
    }
    let requests = due.into_iter().map(|r| crate::host_events::QueryRequest {
        node: r.node.to_string(), seq: r.seq, model: r.model, source: r.source, input: iron_document::query::to_plain(&r.input),
        links: r.links.iter().map(|l| serde_json::json!({"field": l.field, "node": l.node.to_string(), "path": l.path})).collect(),
        action: r.action.map(|a| serde_json::json!({"name": a.name, "args": a.args, "preview": a.preview})),
    }).collect();
    emit(events, crate::host_events::EngineEvent::Queries { requests, reset: false });
}

/// The document was replaced (`sync_document`): the host drops the old
/// store's requests in flight. Sent at once, before the new store asks
/// anything; the answers that still arrive miss the new store's sequence
/// (`Store::continue_query_seq`).
pub(super) fn reset_queries(events: &crate::host_events::HostEvents) {
    emit(events, crate::host_events::EngineEvent::Queries { requests: Vec::new(), reset: true });
}

fn emit(events: &crate::host_events::HostEvents, event: crate::host_events::EngineEvent) {
    // Send early (bitter-lesson BL-11 step 3): in the browser the requests
    // leave now, not after the frame, so the code worker computes while the
    // engine goes on with the frame; `collect` picks the answers up.
    #[cfg(target_arch = "wasm32")]
    {
        let _ = events;
        crate::web_ffi::send_event_from_worker(serde_json::to_string(&event).expect("engine event is serializable"));
    }
    #[cfg(not(target_arch = "wasm32"))]
    events.push(event);
}

// Resolve scalar data and all point batches as one immutable query answer.
// Store sequence checks therefore reject both halves of a stale publication.
fn unpack_points(payload: &serde_json::Value, xy: &[f32]) -> Result<iron_document::Value, String> {
    use iron_document::{Dim, Value};
    use std::sync::Arc;
    fn field<'a>(value: &'a mut Value, name: &str) -> Option<&'a mut Value> {
        let Value::Record { shape, vals } = value else { return None };
        Arc::make_mut(vals).get_mut(shape.index(name)?)
    }
    let invalid = || "invalid point batch".to_owned();
    if xy.len() > 200_000 || !xy.iter().all(|v| v.is_finite()) { return Err(invalid()); }
    let mut result = iron_document::query::from_plain(payload);
    let Some(Value::List(scene)) = field(&mut result, "scene") else { return Err(invalid()) };
    let mut rest = xy;
    for item in Arc::make_mut(scene) {
        if item.field("kind").and_then(Value::as_str) != Some("points") { continue; }
        let count = item.field("pointCount").and_then(Value::as_f64).ok_or_else(invalid)?;
        if count.fract() != 0. || !(0.0..=100_000.).contains(&count) { return Err(invalid()); }
        let (points, tail) = rest.split_at_checked(count as usize * 2).ok_or_else(invalid)?;
        rest = tail;
        if points.is_empty() { continue; }
        let column = |i: usize| Value::series(points.chunks_exact(2).map(|p| p[i] as f64).collect::<Vec<_>>(), Dim::NONE);
        let series = Value::record("record", [("xs", column(0)), ("ys", column(1)), ("dots", Value::Bool(true))]);
        *field(item, "d").ok_or_else(invalid)? = Value::record("record", [("series", series)]);
    }
    if !rest.is_empty() { return Err(invalid()); }
    Ok(result)
}

/// A code model's answer, resolved: its value, and what an action it ran
/// set (`writes`, bitter-lesson BL-5), applied as one undo step. Whether
/// the answer was the one waited for.
pub fn take_answer(store: &mut iron_document::Store, node: NodeId, seq: u64, ok: bool, mut payload: serde_json::Value) -> bool {
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    {
        crate::vector::probe::answer(node.to_string());
        crate::vector::probe::validity::answer(node, &payload);
    }
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let _timer = crate::vector::probe::Timer::new("graph take_answer");
    let writes = payload.as_object_mut().and_then(|p| p.remove("writes"));
    let action = payload.as_object_mut().and_then(|p| p.remove("action")).and_then(|a| a.as_str().map(str::to_owned));
    let result = if !ok {
        Err(payload.as_str().map_or_else(|| payload.to_string(), str::to_owned))
    } else if let Some(_packet) = payload.as_object_mut().and_then(|p| p.remove("__ironPointPacket")) {
        #[cfg(target_arch = "wasm32")]
        let points = crate::web_ffi::take_points(&node.to_string(), seq as f64)
            .filter(|a| a.length() <= 200_000).map(|a| a.to_vec());
        #[cfg(not(target_arch = "wasm32"))]
        let points = serde_json::from_value::<Vec<f32>>(_packet).ok();
        points.ok_or_else(|| "missing point packet".to_owned()).and_then(|xy| unpack_points(&payload, &xy))
    } else { Ok(iron_document::query::from_plain(&payload)) };
    let apply_writes = result.is_ok();
    let taken = store.resolve_query(node, seq, result);
    if taken && apply_writes && let Some(writes) = writes {
        let label = action.unwrap_or_else(|| "action".to_owned());
        if let Err(why) = store.apply_action_writes(node, &writes, &label, iron_document::Actor::Human, 0) {
            store.fail_query(node, why);
        }
    }
    taken
}

/// Collect late (bitter-lesson BL-11 step 3): the code models' answers that
/// arrived since the requests went out, waiting for the rest as long as the
/// frame's budget allows (the browser's engine worker blocks on a shared
/// buffer the code worker writes; the host decides how long). What it
/// returns is resolved here and published before the gesture's document sync,
/// so it is drawn this frame. A late answer comes the usual way
/// (`query_result`) and is drawn the next. Native: nothing to collect yet
/// (Plan 2 item 4).
fn collect(store: &mut iron_document::Store) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        if store.pending_queries().is_empty() {
            return false;
        }
        let _t = crate::perf::span(crate::perf::Phase::KernelWait);
        let answers: Vec<(String, u64, bool, serde_json::Value)> = serde_json::from_str(&crate::web_ffi::collect_queries()).unwrap_or_default();
        let mut taken = false;
        for (node, seq, ok, payload) in answers {
            let Ok(node) = node.parse::<NodeId>() else { continue };
            taken |= take_answer(store, node, seq, ok, payload);
        }
        taken
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = store;
        false
    }
}

/// The queries again, after the tools (bitter-lesson BL-11): a drag is
/// written in PostUpdate, after `advance`, so without this a code model
/// reading it is asked a frame later than the drag is drawn. Then the
/// answers are collected (`collect`). Runs before the gesture's document
/// sync, so what it publishes is drawn this frame.
pub fn ask_queries(mut store: ResMut<DocumentStore>, time: Res<Time>, events: Res<crate::host_events::HostEvents>) {
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let _timer = crate::vector::probe::Timer::new("graph ask_queries");
    if !store.0.motion_enabled() {
        return;
    }
    let now = time.elapsed_secs_f64();
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let scan = {
        crate::vector::probe::after_tools(true);
        crate::vector::probe::Timer::new("graph before collection")
    };
    let (mut due, mut published) = store.bypass_change_detection().0.ask_queries(now);
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    {
        drop(scan);
        crate::vector::probe::count("before requests", due.len());
        crate::vector::probe::count("before published", published as usize);
    }
    due.extend(store.bypass_change_detection().0.take_action_requests());
    send(&events, due);
    if collect(&mut store.bypass_change_detection().0) {
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        let scan = crate::vector::probe::Timer::new("graph after collection");
        let (due, more) = store.bypass_change_detection().0.ask_queries(now);
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        {
            drop(scan);
            crate::vector::probe::count("after requests", due.len());
            crate::vector::probe::count("after published", more as usize);
        }
        published |= more;
        if !due.is_empty() {
            // Pass 2 (`BL-17`): a kernel returned a size that changed Taffy layout,
            // waking a downstream or sibling kernel; collect it in the same frame.
            send(&events, due);
            if collect(&mut store.bypass_change_detection().0) {
                let (due2, more2) = store.bypass_change_detection().0.ask_queries(now);
                send(&events, due2);
                published |= more2;
            }
        }
    }
    if published {
        #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
        crate::vector::probe::stream::publish();
        store.set_changed();
    }
}

pub fn advance(mut store: ResMut<DocumentStore>, time: Res<Time>, events: Res<crate::host_events::HostEvents>, mut sources: ResMut<LiveSources>, mut marked: Local<BTreeSet<NodeId>>) {
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    if crate::vector::probe::lifecycle::is("frozen") || crate::vector::probe::lifecycle::is("paused") { return; }
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    let _timer = crate::vector::probe::Timer::new("graph advance");
    // A loaded document is a new store: turn its motion on too.
    if !store.0.motion_enabled() {
        store.0.set_motion(true);
    }
    let out = {
        let _t = crate::perf::span(crate::perf::Phase::Advance);
        store.bypass_change_detection().0.advance(time.elapsed_secs_f64())
    };
    #[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
    {
        crate::vector::probe::after_tools(false);
        crate::vector::probe::count("advance requests", out.queries.len());
    }
    send(&events, out.queries);
    if out.changed {
        store.set_changed();
    }
    // Re-added every frame: another producer (the gas) may have taken a
    // composition this one still keeps live out of the shared set.
    let comps = out.wake.live;
    for c in marked.difference(&comps) {
        sources.0.remove(c);
    }
    sources.0.extend(comps.iter().copied());
    *marked = comps;
}

#[cfg(test)]
mod tests {
    use crate::host_events::{EngineEvent, HostEvents};
    use bevy::prelude::*;
    use iron_document::Store;

    fn requests(events: &[EngineEvent]) -> Vec<(bool, Vec<(String, u64)>)> {
        events.iter().filter_map(|e| match e {
            EngineEvent::Queries { requests, reset } => Some((*reset, requests.iter().map(|r| (r.node.clone(), r.seq)).collect())),
            _ => None,
        }).collect()
    }

    /// A replacing document with the same node ids: the host is told to
    /// drop what is in flight before the new store asks anything, and an
    /// answer to the old store's request is not taken by the new one.
    #[test]
    fn a_replaced_document_drops_the_old_stores_answers() {
        let text = {
            let mut store = Store::new();
            let plan = iron_document::edit::plan(&store, r#"<edit><composition name="c" dims="2d"><query id="$q" name="q" model="sim" input="{= 1}"/><text name="t" content="{= fmt($q)}"/></composition></edit>"#, None).unwrap();
            store.apply(iron_document::TransactionInput { label: "q".into(), actor: iron_document::Actor::Human, ts: 1, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
            store.save()
        };
        let (mut world, mut systems) = super::super::host_reference::headless(Store::load(&text).unwrap());
        world.init_resource::<super::LiveSources>();
        let advance = world.register_system(super::advance);
        systems.push(advance);
        let frame = |world: &mut World| {
            world.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(16));
            super::super::host_reference::run_frame(world, &systems);
            requests(&world.resource::<HostEvents>().drain())
        };
        let first = frame(&mut world);
        let [(false, old)] = &first[..] else { panic!("one request batch: {first:?}") };
        let [(node, old_seq)] = &old[..] else { panic!("one request: {old:?}") };
        world.resource_mut::<super::super::PendingLoad>().0 = Some(Store::load(&text).unwrap());
        let second = frame(&mut world);
        let [(true, reset), (false, new)] = &second[..] else { panic!("the reset, then the new store's requests: {second:?}") };
        assert!(reset.is_empty());
        let [(new_node, new_seq)] = &new[..] else { panic!("one request: {new:?}") };
        assert_eq!(new_node, node, "the same node id in both documents");
        assert!(new_seq > old_seq, "the new store numbers after the old one");
        let node = node.parse().unwrap();
        let mut store = world.resource_mut::<super::DocumentStore>();
        assert!(!super::take_answer(&mut store.0, node, *old_seq, true, serde_json::json!(1)), "the old store's answer is dropped");
        assert!(super::take_answer(&mut store.0, node, *new_seq, true, serde_json::json!(2)));
    }
}

#[test]
fn point_packet_requires_exact_finite_columns_in_painter_order() {
    use iron_document::Value;
    let header = serde_json::json!({"data":{"pressure": 7}, "scene":[
        {"kind":"points","pointCount":1,"d":""},
        {"kind":"path","d":"M0 0"},
        {"kind":"points","pointCount":0,"d":""},
        {"kind":"points","pointCount":2,"d":""}
    ]});
    let xy = [1., 2., 4., 6., 8., 9.];
    let result = unpack_points(&header, &xy).unwrap();
    assert_eq!(result.field("data").unwrap().field("pressure").unwrap().as_f64(), Some(7.));
    let Value::List(scene) = result.field("scene").unwrap() else { panic!() };
    let d = |i: usize| scene[i].field("d").unwrap();
    assert_eq!(d(1).as_str(), Some("M0 0"));
    assert_eq!(d(2).as_str(), Some(""));
    let series = d(3).field("series").unwrap();
    assert_eq!(&**series.field("xs").unwrap().as_series().unwrap().0, &[4., 8.]);
    assert_eq!(&**series.field("ys").unwrap().as_series().unwrap().0, &[6., 9.]);
    assert!(unpack_points(&header, &xy[..4]).is_err());
    assert!(unpack_points(&header, &[0.; 8]).is_err());
    assert!(unpack_points(&header, &[f32::NAN; 6]).is_err());
}
