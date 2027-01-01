//! Local undo and redo after another client's writes (scopes.md §10.6 step 4):
//! a remote transaction is never undone here, the local entries before it
//! lose only what it overwrote, and an entry whose undo would tombstone or
//! resurrect remote work is dropped whole. Two clients open one snapshot; the
//! "server" order is spelled out by which `replay_remote` runs when.

use iron_document::facet::{Composition, Name, Size, Transform2d};
use iron_document::*;

fn ty(n: &str) -> TypeId {
    TypeId::lookup(n).unwrap()
}

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

fn path(s: &str) -> LeafPath {
    s.parse().unwrap()
}

fn set(id: NodeId, leaf: &str, n: f64) -> Op {
    Op::Set { id, path: path(leaf), slot: Slot::Const(Value::Number(n)) }
}

fn get(store: &Store, id: NodeId, leaf: &str) -> f64 {
    store.resolved(id, path(leaf)).and_then(|v| v.as_f64()).unwrap()
}

fn rect(id: NodeId, parent: NodeId) -> Op {
    Op::Create { id, ty: ty("rect"), parent: Some(parent), order: OrderKey::first(), facets: vec![Transform2d::default().wrap(), Size::default().wrap()] }
}

/// What each client applies and the other replays: its last logged write.
fn last(store: &Store) -> Transaction {
    store.history().log().last().unwrap().clone()
}

struct Room {
    a: Store,
    b: Store,
    comp: NodeId,
    group: NodeId,
    r: NodeId,
}

/// A composition holding a group that holds rect `r` at x = y = 0, opened
/// by clients 1 (`a`, whose undo is under test) and 2 (`b`, the remote one).
fn room() -> Room {
    let mut s = Store::new();
    let ids = s.authored().next_ids(3);
    let (comp, group, r) = (ids[0], ids[1], ids[2]);
    let mut c = Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    let mut name = Name::default();
    name.text = Slot::Const(Value::Str("sheet".into()));
    s.apply(tx(
        "sheet",
        vec![
            Op::Create { id: comp, ty: ty("composition"), parent: None, order: OrderKey::first(), facets: vec![name.wrap(), c.wrap()] },
            Op::Create { id: group, ty: ty("group"), parent: Some(comp), order: OrderKey::first(), facets: vec![Transform2d::default().wrap()] },
            rect(r, group),
        ],
    ))
    .unwrap();
    let snapshot = s.save();
    let open = |client| {
        let mut s = Store::load(&snapshot).unwrap();
        s.set_client(client);
        s
    };
    Room { a: open(1), b: open(2), comp, group, r }
}

impl Room {
    /// `b` writes `ops`, and `a` hears of it.
    fn remote(&mut self, label: &str, ops: Vec<Op>) {
        self.b.apply(tx(label, ops)).unwrap();
        let t = last(&self.b);
        let before = self.a.history().past().len();
        let applied = self.a.replay_remote(&t, &[]).unwrap();
        assert_eq!(applied.version, self.a.authored().version());
        assert!(self.a.history().past().len() <= before, "a remote write joined local undo");
    }

    fn local(&mut self, label: &str, ops: Vec<Op>) {
        self.a.apply(tx(label, ops)).unwrap();
    }
}

#[test]
fn a_remote_write_is_not_undoable_here() {
    let mut room = room();
    let r = room.r;
    room.remote("move", vec![set(r, "transform2d.x", 30.0)]);
    assert!(!room.a.history().can_undo());
    assert!(room.a.undo(0).is_none());
    assert_eq!(get(&room.a, r, "transform2d.x"), 30.0);
}

#[test]
fn undo_and_redo_after_a_remote_write_to_another_property() {
    let mut room = room();
    let r = room.r;
    room.local("x", vec![set(r, "transform2d.x", 10.0)]);
    room.remote("y", vec![set(r, "transform2d.y", 20.0)]);
    room.a.undo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "transform2d.y")), (0.0, 20.0));
    room.a.redo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "transform2d.y")), (10.0, 20.0));
}

#[test]
fn undo_after_a_remote_write_to_the_same_property_keeps_it() {
    let mut room = room();
    let r = room.r;
    let w = get(&room.a, r, "size.w");
    room.local("y", vec![set(r, "transform2d.y", 1.0)]);
    room.local("x and w", vec![set(r, "transform2d.x", 10.0), set(r, "size.w", 50.0)]);
    room.remote("x", vec![set(r, "transform2d.x", 30.0)]);
    // The rest of the entry still undoes; x keeps the remote value.
    room.a.undo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "size.w")), (30.0, w));
    room.a.redo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "size.w")), (30.0, 50.0));
    room.a.undo(0).unwrap().unwrap();
    // The unrelated edit before it is still there to undo.
    room.a.undo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "transform2d.y")), (30.0, 0.0));
    assert!(!room.a.history().can_undo());
}

#[test]
fn an_entry_the_remote_write_wholly_replaced_is_dropped() {
    let mut room = room();
    let r = room.r;
    room.local("y", vec![set(r, "transform2d.y", 1.0)]);
    room.local("x", vec![set(r, "transform2d.x", 10.0)]);
    room.remote("x", vec![set(r, "transform2d.x", 30.0)]);
    assert_eq!(room.a.history().past().len(), 1);
    room.a.undo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "transform2d.y")), (30.0, 0.0));
}

#[test]
fn redo_after_a_remote_write() {
    let mut room = room();
    let r = room.r;
    room.local("x", vec![set(r, "transform2d.x", 10.0)]);
    room.local("w", vec![set(r, "size.w", 50.0)]);
    room.a.undo(0).unwrap().unwrap();
    room.a.undo(0).unwrap().unwrap();
    // Remote writes keep redo, minus what they overwrote.
    room.remote("x", vec![set(r, "transform2d.x", 30.0)]);
    assert_eq!(room.a.history().future().len(), 1);
    room.a.redo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "size.w")), (30.0, 50.0));
    assert!(room.a.redo(0).is_none());
}

#[test]
fn a_local_create_the_remote_built_on_is_not_undone() {
    let mut room = room();
    let (comp, r) = (room.comp, room.r);
    let g = room.a.authored().next_id();
    room.local("y", vec![set(r, "transform2d.y", 1.0)]);
    room.local("group", vec![Op::Create { id: g, ty: ty("group"), parent: Some(comp), order: OrderKey::first(), facets: vec![Transform2d::default().wrap()] }]);
    // `b` hears of the group and draws inside it.
    room.b.replay_remote(&last(&room.a), &[]).unwrap();
    let child = room.b.authored().next_id();
    room.remote("draw inside", vec![rect(child, g)]);
    // Undoing the group would tombstone b's rect with it.
    assert_eq!(room.a.history().past().len(), 1);
    room.a.undo(0).unwrap().unwrap();
    assert!(room.a.tree().is_live(g) && room.a.tree().is_live(child));
    assert_eq!(get(&room.a, r, "transform2d.y"), 0.0);
}

#[test]
fn local_edits_under_a_remote_delete_are_dropped() {
    let mut room = room();
    let (group, r) = (room.group, room.r);
    room.local("group x", vec![set(group, "transform2d.x", 5.0)]);
    room.local("rect x", vec![set(r, "transform2d.x", 10.0)]);
    room.a.undo(0).unwrap().unwrap();
    room.local("rect w", vec![set(r, "size.w", 50.0)]);
    room.a.undo(0).unwrap().unwrap();
    room.remote("delete", vec![Op::Delete { id: group }]);
    // Both entries on the rect, under the deleted group, are gone, past and
    // future alike: undo never restores it, redo never fails on it.
    assert!(!room.a.history().can_undo() && !room.a.history().can_redo());
    assert!(!room.a.tree().is_live(r));
}

#[test]
fn a_local_entry_beside_a_remote_delete_survives() {
    let mut room = room();
    let (group, r, comp) = (room.group, room.r, room.comp);
    let other = room.b.authored().next_id();
    room.remote("other", vec![rect(other, comp)]);
    room.local("group x", vec![set(group, "transform2d.x", 5.0)]);
    room.local("rect x", vec![set(r, "transform2d.x", 10.0)]);
    room.remote("delete other", vec![Op::Delete { id: other }]);
    assert_eq!(room.a.history().past().len(), 2);
    room.a.undo(0).unwrap().unwrap();
    room.a.undo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, group, "transform2d.x"), get(&room.a, r, "transform2d.x")), (0.0, 0.0));
}

#[test]
fn a_remote_facet_removal_drops_local_writes_to_its_leaves() {
    let mut room = room();
    let r = room.r;
    let named = |text: &str| {
        let mut n = Name::default();
        n.text = Slot::Const(Value::Str(text.into()));
        n.wrap()
    };
    room.remote("name", vec![Op::AddFacet { id: r, facet: named("theirs") }]);
    room.local("rename and x", vec![Op::Set { id: r, path: path("name.text"), slot: Slot::Const(Value::Str("mine".into())) }, set(r, "transform2d.x", 10.0)]);
    room.remote("unname", vec![Op::RemoveFacet { id: r, kind: iron_document::facet::FacetKind::Name }]);
    // Undo restores x but never the name the remote removed.
    room.a.undo(0).unwrap().unwrap();
    assert_eq!(get(&room.a, r, "transform2d.x"), 0.0);
    assert!(room.a.resolved(r, path("name.text")).is_none());
}

#[test]
fn a_remote_reparent_drops_the_local_reparent_of_the_same_node() {
    let mut room = room();
    let (comp, r) = (room.comp, room.r);
    room.local("out", vec![Op::Reparent { id: r, parent: Some(comp), order: OrderKey::first() }, set(r, "transform2d.x", 10.0)]);
    room.b.replay_remote(&last(&room.a), &[]).unwrap();
    // `b` moves the rect into a group of its own; undoing "out" must not
    // pull it back into the first group.
    let g2 = room.b.authored().next_id();
    room.remote(
        "into a new group",
        vec![
            Op::Create { id: g2, ty: ty("group"), parent: Some(comp), order: OrderKey::first(), facets: vec![Transform2d::default().wrap()] },
            Op::Reparent { id: r, parent: Some(g2), order: OrderKey::first() },
        ],
    );
    room.a.undo(0).unwrap().unwrap();
    assert_eq!(room.a.tree().parent_of(r), Some(g2));
    assert_eq!(get(&room.a, r, "transform2d.x"), 0.0);
}

/// A sync client's pending write, rewound and reapplied around a remote
/// one the server ordered first: undo then restores the remote value.
#[test]
fn a_pending_write_reapplied_after_a_remote_one_undoes_to_it() {
    let mut room = room();
    let r = room.r;
    room.local("x", vec![set(r, "transform2d.x", 10.0)]);
    let pending = last(&room.a);
    let rewind = Transaction { ops: pending.undo_ops(), derived_ops: Vec::new(), inverse: Vec::new(), ..pending.clone() };
    room.a.replay_silent(&rewind).unwrap();
    room.b.apply(tx("x", vec![set(r, "transform2d.x", 30.0)])).unwrap();
    room.a.replay_remote(&last(&room.b), &[pending.version]).unwrap();
    room.a.replay_silent(&pending).unwrap();
    let fresh = last(&room.a);
    assert!(room.a.refresh_undo(pending.version, Some(&fresh)));
    assert_eq!(get(&room.a, r, "transform2d.x"), 10.0);
    assert_eq!(room.a.history().past().len(), 1);
    room.a.undo(0).unwrap().unwrap();
    assert_eq!(get(&room.a, r, "transform2d.x"), 30.0);
    room.a.redo(0).unwrap().unwrap();
    assert_eq!(get(&room.a, r, "transform2d.x"), 10.0);
}

/// A pending write the server refused is forgotten, and the remote value
/// stands.
#[test]
fn a_refused_pending_write_is_forgotten() {
    let mut room = room();
    let r = room.r;
    room.local("y", vec![set(r, "transform2d.y", 1.0)]);
    room.local("x", vec![set(r, "transform2d.x", 10.0)]);
    let pending = last(&room.a);
    let rewind = Transaction { ops: pending.undo_ops(), derived_ops: Vec::new(), inverse: Vec::new(), ..pending.clone() };
    room.a.replay_silent(&rewind).unwrap();
    assert!(room.a.refresh_undo(pending.version, None));
    assert!(!room.a.refresh_undo(pending.version, None));
    room.a.undo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "transform2d.y")), (0.0, 0.0));
    assert!(!room.a.history().can_undo());
}

fn bind(id: NodeId, leaf: &str, expr: &str) -> Op {
    Op::Set { id, path: path(leaf), slot: Slot::bound(Expr::parse(expr).unwrap()) }
}

/// A peer deletes the input of a formula a local entry wrote or replaced:
/// undo and redo never restore a binding to it, and the unrelated edit
/// before stays undoable instead of sitting behind an entry that fails.
#[test]
fn a_remote_delete_of_a_formula_input_leaves_earlier_undo_usable() {
    let mut room = room();
    let (comp, r) = (room.comp, room.r);
    let input = room.b.authored().next_id();
    room.remote("input", vec![rect(input, comp)]);
    room.local("y", vec![set(r, "transform2d.y", 1.0)]);
    room.local("bind x", vec![bind(r, "transform2d.x", &format!("{input}.transform2d.x"))]);
    room.local("unbind x", vec![set(r, "transform2d.x", 10.0)]);
    room.remote("delete input", vec![Op::Delete { id: input }]);
    assert_eq!(room.a.history().past().len(), 1);
    room.a.undo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "transform2d.y")), (10.0, 0.0));
    assert!(!room.a.history().can_undo());
}

/// The same for redo: an undone binding to the deleted input is dropped,
/// and the redo behind it still applies.
#[test]
fn a_remote_delete_of_a_formula_input_leaves_later_redo_usable() {
    let mut room = room();
    let (comp, r) = (room.comp, room.r);
    let input = room.b.authored().next_id();
    room.remote("input", vec![rect(input, comp)]);
    room.local("y", vec![set(r, "transform2d.y", 1.0)]);
    room.local("bind x", vec![bind(r, "transform2d.x", &format!("{input}.transform2d.x"))]);
    room.a.undo(0).unwrap().unwrap();
    room.a.undo(0).unwrap().unwrap();
    room.remote("delete input", vec![Op::Delete { id: input }]);
    assert_eq!(room.a.history().future().len(), 1);
    room.a.redo(0).unwrap().unwrap();
    assert_eq!((get(&room.a, r, "transform2d.x"), get(&room.a, r, "transform2d.y")), (0.0, 1.0));
    assert!(!room.a.history().can_redo());
}

#[test]
fn concurrent_crop_edges_validate_together_and_rebase_as_one_rectangle() {
    let mut a = Store::new();
    let plan = edit::plan_intents(&a, &serde_json::json!([
        {"op":"create","type":"composition","id":"$c","props":{"name":"photo","dims":"3d"}},
        {"op":"create","type":"mesh","in":"$c","id":"$m","props":{"name":"plane","mesh.asset":"image"}}
    ])).unwrap();
    let id = plan.aliases["$m"];
    a.apply(tx("setup", plan.ops)).unwrap();
    let mut b = Store::load(&a.save()).unwrap();
    b.set_client(2);
    let left = |x| set(id, "mesh.crop_left", x);
    let right = |x| set(id, "mesh.crop_right", x);
    a.apply(tx("narrow", vec![right(0.3)])).unwrap();
    b.apply(tx("other edge", vec![left(0.6)])).unwrap();
    let before = a.save();
    assert!(a.apply(tx("crossed", vec![left(0.6)])).is_err());
    assert_eq!(a.save(), before);
    // The first op crosses the old right edge but the final crop is valid.
    a.apply(tx("translate", vec![left(0.4), right(0.9)])).unwrap();
    // The peer wrote its left edge only; the combined rectangle is valid,
    // and the rectangle is one conflict identity for undo.
    a.replay_remote(&last(&b), &[]).unwrap();
    assert_eq!(get(&a, id, "mesh.crop_left"), 0.6);
    assert_eq!(get(&a, id, "mesh.crop_right"), 0.9);
    assert!(a.undo(0).is_none(), "undo must not restore a crossed rectangle");

    a.begin_gesture(&[id]);
    a.preview_target(id, path("mesh.crop_left"), Value::Number(0.7)).unwrap();
    a.apply(tx("concurrent edit", vec![right(0.65)])).unwrap();
    assert!(a.active_gesture().is_none());
    assert_eq!(get(&a, id, "mesh.crop_left"), 0.6);
    assert_eq!(get(&a, id, "mesh.crop_right"), 0.65);
}

#[test]
fn undo_cannot_delete_an_input_a_peer_now_uses() {
    let mut room = room();
    let input = room.a.authored().next_id();
    room.local("move", vec![set(room.r, "transform2d.y", 5.0)]);
    room.local("input", vec![rect(input, room.comp)]);
    room.b.replay_remote(&last(&room.a), &[]).unwrap();
    room.remote("use input", vec![bind(room.r, "transform2d.x", &format!("{input}.transform2d.x"))]);
    room.a.undo(0).unwrap().unwrap();
    assert!(room.a.tree().is_live(input));
    assert_eq!(get(&room.a, room.r, "transform2d.y"), 0.0);
}

/// A lift out of a group that a peer has since put in what was lifted: to undo it would put each in the other. It says so once, and what was done before
/// it can be undone.
#[test]
fn an_undo_that_a_peer_s_nesting_forbids_is_let_go_of() {
    let Room { mut a, mut b, comp, group, .. } = room();
    let [inner] = a.authored().next_ids(1)[..] else { panic!() };
    a.apply(tx("a group in it", vec![Op::Create { id: inner, ty: ty("group"), parent: Some(group), order: OrderKey::first(), facets: vec![Transform2d::default().wrap()] }])).unwrap();
    b.replay_remote(&last(&a), &[]).unwrap();
    a.apply(tx("moved", vec![set(group, "transform2d.x", 5.0)])).unwrap();
    b.replay_remote(&last(&a), &[]).unwrap();
    a.apply(tx("lifted", vec![Op::Reparent { id: inner, parent: Some(comp), order: OrderKey::first() }])).unwrap();
    b.replay_remote(&last(&a), &[]).unwrap();
    b.apply(tx("nested", vec![Op::Reparent { id: group, parent: Some(inner), order: OrderKey::first() }])).unwrap();
    a.replay_remote(&last(&b), &[]).unwrap();
    assert!(a.undo(0).unwrap().is_err());
    a.undo(0).unwrap().unwrap();
    assert_eq!(get(&a, group, "transform2d.x"), 0.0);
}
