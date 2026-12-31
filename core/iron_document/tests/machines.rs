//! Component state machines driven by events (plans/specs/machines.md
//! phase 1): a state argument changes, the transition plays over its length,
//! tweens give channels their own slices, an interruption starts from where
//! things are, undo snaps, and nothing reaches the file.

use crate::page::Count;
use iron_document::facet::{Appearance, Args, Channel, Composition, Name, Port, Template, Transition, Tween};
use iron_document::*;

fn ty(n: &str) -> TypeId {
    TypeId::lookup(n).unwrap()
}

fn named(t: &str) -> facet::Facet {
    let mut n = Name::default();
    n.text = Slot::Const(Value::Str(t.into()));
    n.wrap()
}

fn path(s: &str) -> LeafPath {
    s.parse().unwrap()
}

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

fn str_(s: &str) -> Slot {
    Slot::Const(Value::Str(s.into()))
}

fn n(x: f64) -> Slot {
    Slot::Const(Value::Number(x))
}

/// A machine patch's facet: the states it applies in.
fn patch(states: &str) -> facet::Facet {
    let mut p = facet::Patch::default();
    p.states = Slot::Const(Value::Str(states.into()));
    p.wrap()
}

struct Card {
    store: Store,
    entity: NodeId,
    fade: NodeId,
    reveal: NodeId,
    panel: NodeId,
    u: NodeId,
}

/// A card with channels fade and reveal (both resting at 1, "shown"), a
/// `vis` input, and a machine: hidden (both 0) and shown; appear (hidden →
/// shown, 1000 ms linear, reveal tweened over its second half) and
/// disappear (shown → hidden, 400 ms linear). Its panel's opacity is fade.
fn card() -> Card {
    let mut store = Store::new();
    let ids = store.authored().next_ids(16);
    let [bench, model, library, def, vis, fade, reveal, machine, hidden, shown, appear, tween, disappear, template, p_hidden, p_shown] = ids[..] else { unreachable!() };
    let k = |i: u32| (0..i).fold(OrderKey::first(), |k, _| OrderKey::after(&k));
    let mut c = Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    let mut vis_port = Port::default();
    vis_port.kind = str_("value");
    vis_port.dir = Slot::Const(Value::Enum("in".into()));
    vis_port.signal = Slot::Const(Value::Enum("shown".into()));
    let channel = |rest: f64| {
        let mut ch = Channel::default();
        ch.value = n(rest);
        ch.wrap()
    };
    let pose = |fade_v: f64, reveal_v: f64| {
        let mut a = Args::default();
        a.insert("fade", n(fade_v));
        a.insert("reveal", n(reveal_v));
        a.wrap()
    };
    let transition = |from: &str, to: &str, ms: f64| {
        let mut t = Transition::default();
        t.from = str_(from);
        t.to = str_(to);
        t.ms = n(ms);
        t.ease = str_("linear");
        t.wrap()
    };
    let mut tw = Tween::default();
    tw.channel = str_("reveal");
    tw.start = n(0.5);
    tw.end = n(1.0);
    tw.ease = str_("linear");
    let mut t = Template::default();
    t.notation = str_("free");
    store
        .apply(tx(
            "card",
            vec![
                Op::Create { id: bench, ty: ty("composition"), parent: None, order: k(0), facets: vec![named("bench"), c.wrap()] },
                Op::Create { id: model, ty: ty("model"), parent: None, order: k(1), facets: vec![] },
                Op::Create { id: library, ty: ty("library"), parent: None, order: k(2), facets: vec![] },
                Op::Create { id: def, ty: ty("definition"), parent: Some(library), order: k(0), facets: vec![named("card")] },
                Op::Create { id: vis, ty: ty("port_spec"), parent: Some(def), order: k(0), facets: vec![named("vis"), vis_port.wrap()] },
                Op::Create { id: fade, ty: ty("channel"), parent: Some(def), order: k(1), facets: vec![named("fade"), channel(1.0)] },
                Op::Create { id: reveal, ty: ty("channel"), parent: Some(def), order: k(2), facets: vec![named("reveal"), channel(1.0)] },
                Op::Create { id: machine, ty: ty("machine"), parent: Some(def), order: k(3), facets: vec![named("vis")] },
                Op::Create { id: hidden, ty: ty("state"), parent: Some(machine), order: k(0), facets: vec![named("hidden")] },
                Op::Create { id: shown, ty: ty("state"), parent: Some(machine), order: k(1), facets: vec![named("shown")] },
                Op::Create { id: appear, ty: ty("transition"), parent: Some(machine), order: k(2), facets: vec![transition("hidden", "shown", 1000.0), named("appear")] },
                Op::Create { id: tween, ty: ty("tween"), parent: Some(appear), order: k(0), facets: vec![tw.wrap()] },
                Op::Create { id: disappear, ty: ty("transition"), parent: Some(machine), order: k(3), facets: vec![transition("shown", "hidden", 400.0), named("disappear")] },
                Op::Create { id: template, ty: ty("template"), parent: Some(def), order: k(4), facets: vec![t.wrap()] },
                Op::Create { id: p_hidden, ty: ty("patch"), parent: Some(machine), order: k(4), facets: vec![patch("hidden"), pose(0.0, 0.0)] },
                Op::Create { id: p_shown, ty: ty("patch"), parent: Some(machine), order: k(5), facets: vec![patch("shown"), pose(1.0, 1.0)] },
            ],
        ))
        .unwrap();
    // The template: one panel whose opacity is the fade channel.
    let panel = store.authored().next_id();
    let mut op = Appearance::default();
    op.opacity = Slot::bound(Expr::parse(&format!("{fade}.channel.value")).unwrap());
    store
        .apply(tx("panel", vec![Op::Create { id: panel, ty: ty("rect"), parent: Some(template), order: OrderKey::first(), facets: vec![facet::Transform2d::default().wrap(), facet::Size::default().wrap(), op.wrap(), named("panel")] }]))
        .unwrap();
    let (ops, summary) = place_ops(&store, &format!(r#"<place def="{def}" in="bench" x="0" y="0"/>"#)).unwrap();
    store.apply(tx("place", ops)).unwrap();
    let get = |a: &str| -> NodeId {
        let line = summary.lines().find(|l| l.contains("<placed")).unwrap();
        let start = line.find(&format!("{a}=\"")).unwrap() + a.len() + 2;
        line[start..start + line[start..].find('"').unwrap()].parse().unwrap()
    };
    Card { store, entity: get("entity"), fade, reveal, panel, u: get("use") }
}

fn set_vis(store: &mut Store, entity: NodeId, state: &str) {
    store.apply(tx("vis", vec![Op::Set { id: entity, path: path("args.vis"), slot: Slot::Const(Value::Enum(state.into())) }])).unwrap();
}

fn channel(store: &Store, entity: NodeId, c: NodeId) -> f64 {
    store.resolved(NodeId::expanded(entity, c).unwrap(), path("channel.value")).unwrap().as_f64().unwrap()
}

#[test]
fn a_state_change_plays_its_transition_and_interruptions_start_where_things_are() {
    let Card { mut store, entity, fade, reveal, panel, u } = card();
    let opacity = |s: &Store| s.resolved(NodeId::expanded(u, panel).unwrap(), path("appearance.opacity")).unwrap().as_f64().unwrap();
    // First sight snaps; resting at the channels' rest values publishes nothing.
    assert!(store.advance_machines(0.0).is_empty());
    assert_eq!(opacity(&store), 1.0);
    assert!(store.signals().keys().all(|l| l.path != path("channel.value")));
    // Disappear: 400 ms, linear.
    set_vis(&mut store, entity, "hidden");
    assert_eq!(store.advance_machines(1.0).len(), 1);
    store.advance_machines(1.2);
    assert!((channel(&store, entity, fade) - 0.5).abs() < 1e-9);
    assert!((opacity(&store) - 0.5).abs() < 1e-9, "the template follows its channel");
    assert!(store.advance_machines(1.5).is_empty());
    assert_eq!(channel(&store, entity, fade), 0.0);
    // Appear: 1000 ms; reveal only in the second half (its tween).
    set_vis(&mut store, entity, "shown");
    store.advance_machines(2.0);
    store.advance_machines(2.25);
    assert!((channel(&store, entity, fade) - 0.25).abs() < 1e-9);
    assert_eq!(channel(&store, entity, reveal), 0.0);
    store.advance_machines(2.75);
    assert!((channel(&store, entity, fade) - 0.75).abs() < 1e-9);
    assert!((channel(&store, entity, reveal) - 0.5).abs() < 1e-9);
    // Interrupted: disappear starts from 0.75 and 0.5, not from shown's pose.
    set_vis(&mut store, entity, "hidden");
    store.advance_machines(2.75);
    store.advance_machines(2.95);
    assert!((channel(&store, entity, fade) - 0.375).abs() < 1e-9, "{}", channel(&store, entity, fade));
    assert!((channel(&store, entity, reveal) - 0.25).abs() < 1e-9);
    // Undo snaps to the state it restores (shown), with nothing published.
    store.undo(0).unwrap().unwrap();
    assert!(store.advance_machines(3.0).is_empty());
    assert_eq!((channel(&store, entity, fade), channel(&store, entity, reveal)), (1.0, 1.0));
    assert!(store.signals().keys().all(|l| l.path != path("channel.value")));
    // Nothing of it is saved: the file holds the channels' rest values.
    set_vis(&mut store, entity, "hidden");
    store.advance_machines(4.0);
    store.advance_machines(4.2);
    assert!((channel(&store, entity, fade) - 0.5).abs() < 1e-9, "mid-way now");
    let saved = Store::load(&store.save()).unwrap();
    assert_eq!(saved.tree().get::<Channel>(fade).unwrap().value.constant(), Some(&Value::Number(1.0)), "channel values are presentation state");
}

/// Ask the node (`EN-14`): a channel a machine is playing names the
/// instance whose machine drives it.
#[test]
fn a_played_channel_names_its_instance() {
    let Card { mut store, entity, fade, .. } = card();
    store.advance_machines(0.0);
    set_vis(&mut store, entity, "hidden");
    store.advance_machines(1.0);
    store.advance_machines(1.2);
    let i = store.inspect(NodeId::expanded(entity, fade).unwrap()).unwrap();
    assert!(i.driven_by.iter().any(|l| l.kind == "producer" && l.node == entity.to_string() && l.detail.as_deref() == Some("state machine")), "{:?}", i.driven_by);
}

#[test]
fn a_change_without_a_transition_snaps() {
    let Card { mut store, entity, fade, .. } = card();
    store.advance_machines(0.0);
    // Remove disappear: shown → hidden has no transition now.
    let doc = store.tree();
    let disappear = doc.nodes_of_type(ty("transition")).find(|&t| doc.get::<Name>(t).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some("disappear")).unwrap();
    store.apply(tx("drop", vec![Op::Delete { id: disappear }])).unwrap();
    set_vis(&mut store, entity, "hidden");
    assert!(store.advance_machines(1.0).is_empty());
    assert_eq!(channel(&store, entity, fade), 0.0);
}

/// A state moved to another definition's machine leaves this one's idle
/// instances (council review of `EN-9`, Opus, rounds 1 and 2): nothing about
/// the instance changes, but it lets go of the state's pose. Three things
/// revisit it (its derived copy of the state going, a touched part of it,
/// and the machine's recorded reads of the definition), so this guards the
/// outcome, not one of them.
#[test]
fn a_state_moved_to_another_definition_leaves_the_old_ones_instances() {
    let Card { mut store, entity, fade, .. } = card();
    store.advance_machines(0.0);
    set_vis(&mut store, entity, "hidden");
    store.advance_machines(1.0);
    store.advance_machines(2.0);
    assert_eq!(channel(&store, entity, fade), 0.0, "resting in hidden");
    let doc = store.tree();
    let hidden = doc.nodes_of_type(ty("state")).find(|&t| doc.get::<Name>(t).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some("hidden")).unwrap();
    let library = doc.nodes_of_type(ty("library")).next().unwrap();
    let [other, machine] = store.authored().next_ids(2)[..] else { unreachable!() };
    store
        .apply(tx(
            "move",
            vec![
                Op::Create { id: other, ty: ty("definition"), parent: Some(library), order: OrderKey::after(&OrderKey::first()), facets: vec![named("other")] },
                Op::Create { id: machine, ty: ty("machine"), parent: Some(other), order: OrderKey::first(), facets: vec![named("vis")] },
                Op::Reparent { id: hidden, parent: Some(machine), order: OrderKey::first() },
            ],
        ))
        .unwrap();
    store.advance_machines(3.0);
    store.advance_machines(4.0);
    assert_eq!(channel(&store, entity, fade), 1.0, "its state gone, the channel rests");
}

/// An undo snaps only the instances whose state it changes: undoing an
/// unrelated edit, then changing state, still plays the transition.
#[test]
fn an_unrelated_undo_does_not_snap_the_next_transition() {
    let Card { mut store, entity, fade, .. } = card();
    store.advance_machines(0.0);
    store.apply(tx("rename", vec![Op::Set { id: entity, path: path("name.text"), slot: str_("renamed") }])).unwrap();
    store.undo(0).unwrap().unwrap();
    set_vis(&mut store, entity, "hidden");
    store.advance_machines(1.0);
    store.advance_machines(1.2);
    assert!((channel(&store, entity, fade) - 0.5).abs() < 1e-9, "played, not snapped: {}", channel(&store, entity, fade));
}

fn named_child(store: &Store, parent: NodeId, ty_name: &str, name: &str) -> NodeId {
    let doc = store.tree();
    doc.nodes_of_type(ty(ty_name)).find(|&n| !n.is_expanded() && doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name) && doc.is_ancestor(parent, n)).unwrap()
}

/// Timing customised from outside (machines.md §9 Q12): (b) the author
/// binds a transition's length to an input, so each instance sets its own;
/// (c) an instance overrides a transition without the author planning it.
#[test]
fn an_instance_times_its_transitions_by_an_input_or_an_override() {
    let Card { mut store, entity, fade, .. } = card();
    let doc = store.tree();
    let def = doc.get::<facet::Instance>(entity).unwrap().def.constant().unwrap().as_ref().unwrap();
    let disappear = named_child(&store, def, "transition", "disappear");
    // (b) An input `out_ms` (default 400) the transition's length reads.
    let spec = store.authored().next_id();
    let mut p = Port::default();
    p.kind = str_("value");
    p.dir = Slot::Const(Value::Enum("in".into()));
    p.signal = n(400.0);
    let after = store.tree().children(def).iter().filter_map(|&c| store.tree().live(c)).map(|x| x.order.clone()).max().unwrap();
    store
        .apply(tx(
            "input",
            vec![
                Op::Create { id: spec, ty: ty("port_spec"), parent: Some(def), order: OrderKey::after(&after), facets: vec![named("out_ms"), p.wrap()] },
                Op::Set { id: disappear, path: path("transition.ms"), slot: Slot::bound(Expr::parse(&format!("{spec}.port.signal")).unwrap()) },
            ],
        ))
        .unwrap();
    store.apply(tx("slow", vec![Op::Set { id: entity, path: path("args.out_ms"), slot: n(1000.0) }])).unwrap();
    store.advance_machines(0.0);
    set_vis(&mut store, entity, "hidden");
    store.advance_machines(1.0);
    store.advance_machines(1.2);
    assert!((channel(&store, entity, fade) - 0.8).abs() < 1e-9, "1000 ms from the argument: {}", channel(&store, entity, fade));
    store.advance_machines(2.5);
    // (c) The instance overrides its copy of appear (1000 ms in the
    // definition): 100 ms, here only.
    let appear = named_child(&store, def, "transition", "appear");
    let copy = NodeId::expanded(entity, appear).unwrap();
    store.apply(tx("override", vec![Op::Set { id: copy, path: path("transition.ms"), slot: n(100.0) }])).unwrap();
    assert!(store.tree().nodes_of_type(ty("override")).any(|o| store.tree().is_live(o)), "an override on the instance");
    assert_eq!(store.resolved(appear, path("transition.ms")), Some(Value::Number(1000.0)), "the definition keeps its own");
    set_vis(&mut store, entity, "shown");
    store.advance_machines(6.0);
    store.advance_machines(6.05);
    assert!((channel(&store, entity, fade) - 0.5).abs() < 1e-9, "100 ms on this instance: {}", channel(&store, entity, fade));
}

/// State keyed on the timeline (machines.md §4.2): the clock drives the
/// transition, so any playhead time shows the same picture, forwards or
/// backwards; a key's span retimes that one occurrence; undo restores it.
#[test]
fn keyed_state_scrubs_and_one_occurrence_retimes() {
    let Card { mut store, entity, fade, u, .. } = card();
    let ids = store.authored().next_ids(4);
    let (timeline, clip, k0, k1) = (ids[0], ids[1], ids[2], ids[3]);
    let key = |t: f64, v: &str| {
        let mut k = facet::Key::default();
        k.t = n(t);
        k.value = Slot::Const(Value::Enum(v.into()));
        k.easing = Slot::Const(Value::Enum("hold".into()));
        k.wrap()
    };
    let mut c = facet::Clip::default();
    c.prop = str_("args.vis");
    let first = OrderKey::first();
    // The clip goes on the page the instance is placed on (`EN-20`).
    let bench = store.tree().roots_named("bench")[0];
    store
        .apply(tx(
            "key the state",
            vec![
                Op::Create { id: timeline, ty: ty("timeline"), parent: Some(bench), order: first.clone(), facets: vec![] },
                Op::Create { id: clip, ty: ty("clip"), parent: Some(timeline), order: first.clone(), facets: vec![facet::Timing::default().wrap(), c.wrap()] },
                Op::Create { id: k0, ty: ty("key"), parent: Some(clip), order: first.clone(), facets: vec![key(0.0, "shown")] },
                Op::Create { id: k1, ty: ty("key"), parent: Some(clip), order: OrderKey::after(&first), facets: vec![key(2.0, "hidden")] },
                Op::Link { rel: Relation { id: store.authored().next_relation_id(), from: clip, to: entity, rel: RelKind::Animates, data: Default::default() } },
            ],
        ))
        .unwrap();
    let at = |s: &mut Store, t: f64| {
        s.set_playhead(bench, t);
        s.advance_machines(100.0 + t);
        channel(s, entity, fade)
    };
    // disappear is 400 ms, linear: half-way at 2.2 s.
    assert_eq!(at(&mut store, 1.0), 1.0);
    assert!((at(&mut store, 2.2) - 0.5).abs() < 1e-9);
    assert_eq!(at(&mut store, 3.0), 0.0);
    // Backwards: the same picture at the same time.
    assert!((at(&mut store, 2.1) - 0.75).abs() < 1e-9, "scrubbing back");
    assert_eq!(at(&mut store, 0.5), 1.0);
    // Retime this occurrence: 2 s instead of 0.4.
    store.apply(tx("retime", vec![Op::Set { id: k1, path: path("key.span"), slot: n(2.0) }])).unwrap();
    assert!((at(&mut store, 3.0) - 0.5).abs() < 1e-9, "half-way through the slow occurrence");
    store.undo(0).unwrap().unwrap();
    assert_eq!(at(&mut store, 3.0), 0.0, "undo restores the transition's own length");
    // A text that is read has the time, and then the state itself, over the clip.
    let (edits, _) = iron_document::edit::transaction(&store, &format!(r#"<edit><narrative id="$n" name="a story"/><write narrative="$n">::view{{show={bench}}}

:go[Going.]{{time=2.2}}

:go[There.]{{{entity}.args.vis=shown}}</write></edit>"#), "t", Actor::Model).unwrap();
    store.apply(edits).unwrap();
    let text = narrative::find(store.tree(), "a story").unwrap();
    store.go_to(text, 0, reading::How::Play).unwrap();
    store.advance(109.0);
    store.advance(111.2);
    assert!((channel(&store, entity, fade) - 0.5).abs() < 1e-9, "at the time the text says, in the same frame");
    store.go_to(text, 1, reading::How::At(1.0)).unwrap();
    store.advance_machines(111.0);
    store.advance_machines(120.0);
    assert_eq!(channel(&store, entity, fade), 1.0, "in the state the text says");
    store.stop_reading();
    assert_eq!(at(&mut store, 3.0), 0.0);
    // Retimed again with the playhead parked, the gate deciding (one view
    // on the bench): the instance at rest is visited all the same (council
    // review of DS-2, Opus).
    let bench = store.tree().live(u).unwrap().parent.unwrap();
    store.set_observe_all(false);
    store.observe(Interest::Region { composition: bench, rect: [-1000.0, -1000.0, 2000.0, 2000.0], zoom: 1.0 });
    store.advance(104.0);
    assert_eq!(channel(&store, entity, fade), 0.0);
    store.apply(tx("retime", vec![Op::Set { id: k1, path: path("key.span"), slot: n(2.0) }])).unwrap();
    store.advance(105.0);
    assert!((channel(&store, entity, fade) - 0.5).abs() < 1e-9, "retimed with the playhead parked");
}

/// A parent over its children (machines.md §10): two cards nested in a
/// `pair`. The pair's own machine has a channel per card, and its `appear`
/// gives each a slice; each card's machine is driven along its own states
/// by that channel (`machine.at`) while the pair moves, and follows its own
/// state when the pair rests. So the pair composes when, each card owns
/// what its appearing looks like, and one card can still be hidden alone.
#[test]
fn a_parents_transition_sequences_its_childrens_own() {
    let Card { mut store, entity: a, fade, reveal, u: ua, .. } = card();
    let doc = store.tree();
    let def = expand::linked_definition(doc, a).unwrap();
    let machine = doc.children(def).iter().copied().find(|&c| doc.live(c).is_some_and(|n| n.ty.name() == "machine")).unwrap();
    let bench = doc.roots()[0];
    // The card takes a position from outside: a `vis_at` input its machine follows.
    let at_port = doc.next_id();
    let mut p = Port::default();
    p.kind = str_("value");
    p.dir = Slot::Const(Value::Enum("in".into()));
    p.signal = n(-1.0);
    let mut mf = facet::Machine::default();
    mf.at = Slot::bound(Expr::parse(&format!("{at_port}.port.signal")).unwrap());
    store
        .apply(tx("driven", vec![
            Op::Create { id: at_port, ty: ty("port_spec"), parent: Some(def), order: OrderKey::after(&OrderKey::after(&OrderKey::after(&OrderKey::after(&OrderKey::after(&OrderKey::first()))))), facets: vec![named("vis_at"), p.wrap()] },
            Op::AddFacet { id: machine, facet: mf.wrap() },
        ]))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let (ops, _) = place_ops(&store, &format!(r#"<place def="{def}" in="bench" x="40" y="0"/>"#)).unwrap();
    store.apply(tx("second", ops)).unwrap();
    let ub = *store.tree().children(bench).last().unwrap();
    let (made, input) = store.make_component(&[ua, ub], "pair", Actor::Human).unwrap();
    store.apply(input).unwrap_or_else(|e| panic!("{e:?}"));
    // The pair: a `vis` input, a channel per card, and a machine whose
    // appear brings the first card in over its first half, the second after.
    let pair = made.definition;
    let doc = store.tree();
    let inner: Vec<NodeId> = doc.children(pair).iter().copied().filter(|&c| !c.is_expanded() && doc.live(c).is_some_and(|n| n.ty.name() == "entity")).collect();
    assert_eq!(inner.len(), 2);
    let ids = doc.next_ids(12);
    let [vis, pa, pb, pm, hidden, shown, appear, ta, tb, on_b, p_hidden, p_shown] = ids[..] else { unreachable!() };
    let k = |i: u32| (0..i + 20).fold(OrderKey::first(), |k, _| OrderKey::after(&k));
    let mut vis_port = Port::default();
    vis_port.kind = str_("value");
    vis_port.dir = Slot::Const(Value::Enum("in".into()));
    vis_port.signal = Slot::Const(Value::Enum("shown".into()));
    let mut b_port = Port::default();
    b_port.kind = str_("value");
    b_port.dir = Slot::Const(Value::Enum("in".into()));
    b_port.signal = Slot::Const(Value::Bool(true));
    let channel_at = |rest: f64| {
        let mut ch = Channel::default();
        ch.value = n(rest);
        ch.wrap()
    };
    let pose = |x: f64, y: f64| {
        let mut args = Args::default();
        args.insert("pa", n(x));
        args.insert("pb", n(y));
        args.wrap()
    };
    let mut t = Transition::default();
    t.from = str_("hidden");
    t.to = str_("shown");
    t.ms = n(2000.0);
    t.ease = str_("linear");
    let tween = |c: &str, a: f64, b: f64| {
        let mut tw = Tween::default();
        tw.channel = str_(c);
        tw.start = n(a);
        tw.end = n(b);
        tw.ease = str_("linear");
        tw.wrap()
    };
    let bind = |e: String| Slot::bound(Expr::parse(&e).unwrap());
    store
        .apply(tx("pair machine", vec![
            Op::Create { id: vis, ty: ty("port_spec"), parent: Some(pair), order: k(0), facets: vec![named("vis"), vis_port.wrap()] },
            Op::Create { id: pa, ty: ty("channel"), parent: Some(pair), order: k(2), facets: vec![named("pa"), channel_at(1.0)] },
            Op::Create { id: pb, ty: ty("channel"), parent: Some(pair), order: k(3), facets: vec![named("pb"), channel_at(1.0)] },
            Op::Create { id: pm, ty: ty("machine"), parent: Some(pair), order: k(4), facets: vec![named("vis"), facet::Machine::default().wrap()] },
            Op::Create { id: hidden, ty: ty("state"), parent: Some(pm), order: k(0), facets: vec![named("hidden")] },
            Op::Create { id: shown, ty: ty("state"), parent: Some(pm), order: k(1), facets: vec![named("shown")] },
            Op::Create { id: appear, ty: ty("transition"), parent: Some(pm), order: k(2), facets: vec![named("appear"), t.wrap()] },
            Op::Create { id: ta, ty: ty("tween"), parent: Some(appear), order: k(0), facets: vec![tween("pa", 0.0, 0.5)] },
            Op::Create { id: tb, ty: ty("tween"), parent: Some(appear), order: k(1), facets: vec![tween("pb", 0.5, 1.0)] },
            Op::Create { id: on_b, ty: ty("port_spec"), parent: Some(pair), order: k(1), facets: vec![named("second"), b_port.wrap()] },
            Op::Create { id: p_hidden, ty: ty("patch"), parent: Some(pm), order: k(5), facets: vec![patch("hidden"), pose(0.0, 0.0)] },
            Op::Create { id: p_shown, ty: ty("patch"), parent: Some(pm), order: k(6), facets: vec![patch("shown"), pose(1.0, 1.0)] },
            // Each card is shown when the pair is, the second only if asked for;
            // while the pair moves, its channel is the card's position.
            Op::Set { id: inner[0], path: path("args.vis"), slot: bind(format!("{vis}.port.signal")) },
            Op::Set { id: inner[1], path: path("args.vis"), slot: bind(format!("{on_b}.port.signal ? {vis}.port.signal : 'hidden'")) },
            Op::Set { id: inner[0], path: path("args.vis_at"), slot: bind(format!("{pm}.machine.running ? {pa}.channel.value : -1")) },
            Op::Set { id: inner[1], path: path("args.vis_at"), slot: bind(format!("{pm}.machine.running && {on_b}.port.signal ? {pb}.channel.value : -1")) },
        ]))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let e = made.entity;
    let card_of = |s: &Store, i: usize| NodeId::expanded(e, inner[i]).filter(|c| s.tree().is_live(*c)).unwrap();
    let fades = |s: &Store| [0, 1].map(|i| (channel(s, card_of(s, i), fade) * 1000.0).round() / 1000.0);
    let reveals = |s: &Store| [0, 1].map(|i| (channel(s, card_of(s, i), reveal) * 1000.0).round() / 1000.0);
    store.advance_machines(0.0);
    assert_eq!(fades(&store), [1.0, 1.0]);
    // Hidden: no transition back in the pair, so everything snaps.
    set_vis(&mut store, e, "hidden");
    store.advance_machines(0.1);
    store.advance_machines(0.2);
    // The cards play their own disappear (400 ms), on their own.
    store.advance_machines(1.0);
    assert_eq!(fades(&store), [0.0, 0.0]);
    // Shown: the pair's appear runs 2 s; the first card goes through its own
    // appear over the first second, the second over the next.
    set_vis(&mut store, e, "shown");
    store.advance_machines(2.0);
    store.advance_machines(2.01);
    store.advance_machines(2.5);
    assert_eq!(fades(&store), [0.5, 0.0], "the first card is half way through its own appear");
    assert_eq!(reveals(&store), [0.0, 0.0], "whose reveal waits for its second half");
    store.advance_machines(2.75);
    assert_eq!((fades(&store), reveals(&store)), ([0.75, 0.0], [0.5, 0.0]));
    store.advance_machines(3.5);
    assert_eq!(fades(&store), [1.0, 0.5]);
    store.advance_machines(4.1);
    store.advance_machines(4.2);
    assert_eq!(fades(&store), [1.0, 1.0]);
    assert!(store.advance_machines(4.3).is_empty(), "handed back at rest: nothing replays");
    // One part alone: the second card hides by its own disappear.
    store.apply(tx("alone", vec![Op::Set { id: e, path: path("args.second"), slot: Slot::Const(Value::Bool(false)) }])).unwrap_or_else(|e| panic!("{e:?}"));
    store.advance_machines(5.0);
    store.advance_machines(5.2);
    assert_eq!(fades(&store), [1.0, 0.5]);
    store.advance_machines(5.5);
    assert_eq!(fades(&store), [1.0, 0.0]);
}

/// Component verbs as an edit (edit.rs): its ops and its summary lines.
fn place_ops(store: &iron_document::Store, markup: &str) -> Result<(Vec<iron_document::Op>, String), String> {
    let plan = iron_document::edit::plan(store, &format!("<edit>{markup}</edit>"), None).map_err(|f| f.message())?;
    Ok((plan.ops, plan.summary.join("\n")))
}

/// A channel whose value publishing refuses (bound here) is not a machine
/// still moving: no problem at rest or mid-transition, and the rounds stop.
#[test]
fn a_refused_channel_is_not_an_unsettled_machine() {
    let Card { mut store, entity, fade, .. } = card();
    store.apply(tx("bind", vec![Op::Set { id: fade, path: path("channel.value"), slot: Slot::bound(Expr::parse("1").unwrap()) }])).unwrap();
    store.advance(0.0);
    store.advance(0.1);
    assert!(!store.problems().iter().any(|p| p.kind == "machine"), "{:?}", store.problems());
    set_vis(&mut store, entity, "hidden");
    store.advance(0.2);
    store.advance(0.3);
    assert!(!store.problems().iter().any(|p| p.kind == "machine"), "{:?}", store.problems());
}

/// Lengthening the transition a keyed state runs on past its last key moves
/// where playback stops: the clips' end is read again after any edit, not
/// only one to a clip.
#[test]
fn playback_stops_after_a_lengthened_transition() {
    let Card { mut store, entity, .. } = card();
    let ids = store.authored().next_ids(4);
    let (timeline, clip, k0, k1) = (ids[0], ids[1], ids[2], ids[3]);
    let key = |t: f64, v: &str| {
        let mut k = facet::Key::default();
        k.t = n(t);
        k.value = Slot::Const(Value::Enum(v.into()));
        k.easing = Slot::Const(Value::Enum("hold".into()));
        k.wrap()
    };
    let mut c = facet::Clip::default();
    c.prop = str_("args.vis");
    let first = OrderKey::first();
    // The clip goes on the page the instance is placed on (`EN-20`).
    let bench = store.tree().roots_named("bench")[0];
    store
        .apply(tx(
            "key the state",
            vec![
                Op::Create { id: timeline, ty: ty("timeline"), parent: Some(bench), order: first.clone(), facets: vec![] },
                Op::Create { id: clip, ty: ty("clip"), parent: Some(timeline), order: first.clone(), facets: vec![facet::Timing::default().wrap(), c.wrap()] },
                Op::Create { id: k0, ty: ty("key"), parent: Some(clip), order: first.clone(), facets: vec![key(0.0, "shown")] },
                Op::Create { id: k1, ty: ty("key"), parent: Some(clip), order: OrderKey::after(&first), facets: vec![key(2.0, "hidden")] },
                Op::Link { rel: Relation { id: store.authored().next_relation_id(), from: clip, to: entity, rel: RelKind::Animates, data: Default::default() } },
            ],
        ))
        .unwrap();

    let def = expand::linked_definition(store.tree(), entity).unwrap();
    let disappear = named_child(&store, def, "transition", "disappear");
    let clock = store.ensure_clock(bench).unwrap();
    store.advance(10.);
    store.apply_session(vec![Op::Set { id: clock, path: path("clock.playing"), slot: Slot::Const(Value::Bool(true)) }]).unwrap();
    store.advance(11.);
    assert!((store.playhead(bench) - 1.).abs() < 1e-9, "{}", store.playhead(bench));
    store.apply(tx("lengthen", vec![Op::Set { id: disappear, path: path("transition.ms"), slot: n(2000.) }])).unwrap();
    store.advance(13.);
    assert!((store.playhead(bench) - 3.).abs() < 1e-9, "playhead stopped at {}", store.playhead(bench));
}
