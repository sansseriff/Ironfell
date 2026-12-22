//! The clock and the axis (plans/specs/timeline.md phase 1): the playhead is
//! a session node's leaf, bindings read it, drags hold a view's axis fixed.

use iron_document::facet::{Axis, Clip, Size, Timing, Transform2d};
use iron_document::*;
use std::collections::BTreeMap;

fn ty(name: &str) -> TypeId {
    TypeId::lookup(name).unwrap()
}

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

fn num(n: f64) -> Slot {
    Slot::Const(Value::Number(n))
}

fn bound(e: &str) -> Slot {
    Slot::bound(Expr::parse(e).unwrap())
}

fn path(s: &str) -> LeafPath {
    s.parse().unwrap()
}

fn x_of(store: &Store, id: NodeId) -> f64 {
    store.resolved(id, path("transform2d.x")).and_then(|v| v.as_f64()).unwrap()
}

struct Scene {
    store: Store,
    page: NodeId,
    rect: NodeId,
    clip: NodeId,
    view: NodeId,
}

/// rect (x=50) animated by a clip (start 1, dur 2, x 100 -> 300), and a
/// group with an axis (t0 0, pps 100, label_w 160) standing in for a
/// timeline view.
fn scene() -> Scene {
    let mut store = Store::new();
    let all = store.authored().next_ids(7);
    let page = all[0];
    let ids = &all[1..];
    let key_ids = [ids[3], ids[4]];
    let (rect, timeline, clip, view) = (ids[0], ids[1], ids[2], ids[5]);
    let rel = store.authored().next_relation_id();
    let mut t = Transform2d::default();
    t.x = num(50.0);
    let mut timing = Timing::default();
    timing.start = num(1.0);
    let mut c = Clip::default();
    c.prop = Slot::Const(Value::Str("transform2d.x".into()));
    let key = |t: f64, v: f64| {
        let mut k = iron_document::facet::Key::default();
        k.t = num(t);
        k.value = num(v);
        k.wrap()
    };
    let k0 = OrderKey::first();
    let k1 = OrderKey::after(&k0);
    let k2 = OrderKey::after(&k1);
    store
        .apply(tx(
            "build",
            vec![
                crate::page::page_op(page, OrderKey::before(&k0)),
                Op::Create { id: rect, ty: ty("rect"), parent: Some(page), order: k0.clone(), facets: vec![t.wrap(), Size::default().wrap()] },
                Op::Create { id: timeline, ty: ty("timeline"), parent: Some(page), order: k1, facets: vec![] },
                Op::Create { id: clip, ty: ty("clip"), parent: Some(timeline), order: OrderKey::first(), facets: vec![timing.wrap(), c.wrap()] },
                Op::Create { id: key_ids[0], ty: ty("key"), parent: Some(clip), order: OrderKey::first(), facets: vec![key(0.0, 100.0)] },
                Op::Create { id: key_ids[1], ty: ty("key"), parent: Some(clip), order: OrderKey::after(&OrderKey::first()), facets: vec![key(2.0, 300.0)] },
                Op::Link { rel: Relation { id: rel, from: clip, to: rect, rel: RelKind::Animates, data: BTreeMap::new() } },
                Op::Create { id: view, ty: ty("group"), parent: Some(page), order: k2, facets: vec![Axis::default().wrap()] },
            ],
        ))
        .unwrap();
    store.take_changes();
    Scene { store, page, rect, clip, view }
}

/// A node in `view` whose x is `expr`.
fn add_bar(store: &mut Store, view: NodeId, expr: &str) -> NodeId {
    let id = store.authored().next_ids(1)[0];
    let mut t = Transform2d::default();
    t.x = bound(expr);
    store.apply(tx("bar", vec![Op::Create { id, ty: ty("rect"), parent: Some(view), order: OrderKey::first(), facets: vec![t.wrap(), Size::default().wrap()] }])).unwrap();
    id
}

#[test]
fn a_session_op_on_the_clock_resamples() {
    let Scene { mut store, page, rect, .. } = scene();
    let clock = store.ensure_clock(page).unwrap();
    assert!(clock.is_session());
    assert_eq!(store.ensure_clock(page).unwrap(), clock, "one clock per page");
    store.apply_session(vec![Op::Set { id: clock, path: path("clock.t"), slot: num(2.0) }]).unwrap();
    assert_eq!(store.playhead(page), 2.0);
    assert_eq!(x_of(&store, rect), 200.0);
    // And set_playhead writes the clock.
    store.set_playhead(page, 3.0);
    assert_eq!(store.tree().leaf(clock, path("clock.t")).unwrap().constant(), Some(&Value::Number(3.0)));
    assert_eq!(x_of(&store, rect), 300.0);
}

#[test]
fn a_binding_reading_the_clock_follows_it() {
    let Scene { mut store, page, view, .. } = scene();
    let clock = store.ensure_clock(page).unwrap();
    let head = add_bar(&mut store, view, &format!("{view}.axis.label_w + ({clock}.clock.t - {view}.axis.t0) * {view}.axis.pps"));
    assert_eq!(x_of(&store, head), 160.0);
    store.set_playhead(page, 1.5);
    assert_eq!(x_of(&store, head), 310.0);
    // Panning the axis moves the playhead line too.
    store.apply(tx("pan", vec![Op::Set { id: view, path: path("axis.t0"), slot: num(1.0) }])).unwrap();
    assert_eq!(x_of(&store, head), 210.0);
}

#[test]
fn a_drag_on_a_bar_edits_the_clip_with_the_axis_held() {
    let Scene { mut store, clip, view, .. } = scene();
    let bar = add_bar(&mut store, view, &format!("{view}.axis.label_w + ({clip}.timing.start - {view}.axis.t0) * {view}.axis.pps"));
    assert_eq!(x_of(&store, bar), 260.0);
    match store.handle(bar, path("transform2d.x")) {
        Handle::Linear { source, a, .. } => {
            assert_eq!(source, Leaf { node: clip, path: path("timing.start") });
            assert_eq!(a, 100.0);
        }
        h => panic!("expected the clip's start as the handle, got {h:?}"),
    }
    store.preview_target(bar, path("transform2d.x"), Value::Number(410.0)).unwrap();
    assert!(store.commit_gesture("retime", Actor::Human, 0).unwrap().is_ok());
    assert_eq!(store.tree().leaf(clip, path("timing.start")).unwrap().constant(), Some(&Value::Number(2.5)));
    assert_eq!(store.tree().leaf(view, path("axis.pps")).unwrap().constant(), Some(&Value::Number(100.0)), "the axis held");
    store.undo(0).unwrap().unwrap();
    assert_eq!(store.tree().leaf(clip, path("timing.start")).unwrap().constant(), Some(&Value::Number(1.0)), "retiming is undoable");
}

#[test]
fn dragging_the_playhead_scrubs_without_history() {
    let Scene { mut store, page, rect, view, .. } = scene();
    let clock = store.ensure_clock(page).unwrap();
    let head = add_bar(&mut store, view, &format!("{view}.axis.label_w + ({clock}.clock.t - {view}.axis.t0) * {view}.axis.pps"));
    let past = store.history().past().len();
    store.preview_target(head, path("transform2d.x"), Value::Number(360.0)).unwrap();
    assert_eq!(store.playhead(page), 2.0, "a previewed playhead samples the clips");
    assert_eq!(x_of(&store, rect), 200.0);
    store.cancel_gesture();
    assert_eq!(store.playhead(page), 0.0, "Esc puts the playhead back");
    assert_eq!(x_of(&store, rect), 50.0);
    store.preview_target(head, path("transform2d.x"), Value::Number(360.0)).unwrap();
    assert!(store.commit_gesture("scrub", Actor::Human, 0).is_none(), "no transaction");
    assert_eq!(store.playhead(page), 2.0);
    assert_eq!(store.history().past().len(), past, "scrubbing is not an edit");
}

#[test]
fn the_clock_is_not_saved_or_undone() {
    let Scene { mut store, page, rect, .. } = scene();
    let past = store.history().past().len();
    store.set_playhead(page, 2.0);
    store.set_playhead(page, 2.5);
    assert_eq!(store.history().past().len(), past);
    assert!(!store.save().contains("clock"), "the clock is session state");
    store.undo(0).unwrap().unwrap(); // undoes the scene's build, not the scrub
    assert_eq!(store.playhead(page), 2.5);
    let _ = rect;
}

fn set_clock(store: &mut Store, page: NodeId, fields: &[(&str, Value)]) {
    let clock = store.ensure_clock(page).unwrap();
    let ops = fields.iter().map(|(f, v)| Op::Set { id: clock, path: path(&format!("clock.{f}")), slot: Slot::Const(v.clone()) }).collect();
    store.apply_session(ops).unwrap();
}

/// `advance` plays the playhead (reactive-engine.md §10.2): by host time
/// times `rate`, stopping at the end of the last clip, where the clock
/// stops playing.
#[test]
fn advance_plays_the_playhead_to_the_end_of_the_clips() {
    let Scene { mut store, page, rect, .. } = scene();
    store.advance(10.0);
    set_clock(&mut store, page, &[("playing", Value::Bool(true)), ("rate", Value::Number(1.0))]);
    let a = store.advance(11.5);
    assert!(a.changed);
    assert_eq!(store.playhead(page), 1.5);
    assert_eq!(x_of(&store, rect), 150.0);
    store.advance(20.0);
    assert_eq!(store.playhead(page), 3.0);
    assert_eq!(store.resolved(store.clock_of(page).unwrap(), path("clock.playing")), Some(Value::Bool(false)));
    // At rest: nothing to redraw and nothing due.
    store.advance(21.0);
    let idle = store.advance(22.0);
    assert_eq!((idle.wake.next, idle.wake.live.is_empty(), idle.changed), (None, true, false));
}

/// Between `loop_in` and `loop_out` the playhead wraps.
#[test]
fn advance_loops_the_playhead() {
    let Scene { mut store, page, .. } = scene();
    store.advance(0.0);
    set_clock(&mut store, page, &[("playing", Value::Bool(true)), ("rate", Value::Number(2.0)), ("loop_in", Value::Number(0.0)), ("loop_out", Value::Number(2.0))]);
    store.advance(1.25);
    assert_eq!(store.playhead(page), 0.5);
}

/// The playhead moves continuously while it plays, so `advance` asks to be
/// called again even with nothing animated to redraw.
#[test]
fn a_playing_clock_asks_for_the_next_frame() {
    let mut store = Store::new();
    let page = crate::page::page(&mut store);
    store.advance(0.0);
    set_clock(&mut store, page, &[("playing", Value::Bool(true)), ("rate", Value::Number(1.0)), ("loop_in", Value::Number(0.0)), ("loop_out", Value::Number(10.0))]);
    let a = store.advance(0.5);
    assert_eq!(a.wake.next, Some(0.5));
}
