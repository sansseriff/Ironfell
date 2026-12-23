//! One image source rectangle through every authoring path
//! (plans/integration-recovery.md 3A). The four crop edges stay separate
//! leaves; the edit boundary treats them as one rectangle: an edit writes
//! only the edges it moves (on the mesh, as an instance override or through
//! an argument), every rectangle it reaches is validated after expansion,
//! and two peers' crossing edits end in one valid rectangle or a refusal.

use iron_document::edit;
use iron_document::facet::Override;
use iron_document::*;
use std::collections::BTreeMap;

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

fn apply(store: &mut Store, xml: &str) -> BTreeMap<String, NodeId> {
    let plan = edit::plan(store, &format!("<edit>{xml}</edit>"), None).unwrap_or_else(|f| panic!("{}", f.message()));
    store.apply(tx("edit", plan.ops)).unwrap_or_else(|e| panic!("{e:?}"));
    plan.aliases
}

fn set(id: NodeId, edge: &str, n: f64) -> Op {
    Op::Set { id, path: format!("mesh.crop_{edge}").parse().unwrap(), slot: Slot::Const(Value::Number(n)) }
}

fn crop(store: &Store, id: NodeId) -> [f64; 4] {
    crop::CROP.map(|p| store.resolved(id, p).and_then(|v| v.as_f64()).unwrap_or_else(|| panic!("{id}.{p}")))
}

/// Overrides under `owner` and the crop leaf each names.
fn overrides(store: &Store, owner: NodeId) -> Vec<(NodeId, String)> {
    let doc = store.tree();
    doc.children(owner)
        .iter()
        .copied()
        .filter(|&c| doc.is_live(c) && doc.ty_of(c).is_some_and(|t| t.name() == "override"))
        .map(|c| (c, doc.get::<Override>(c).unwrap().leaf.constant().unwrap().as_str().unwrap().to_owned()))
        .collect()
}

fn peer(store: &Store, client: u32) -> Store {
    let mut s = Store::load(&store.save()).unwrap();
    s.set_client(client);
    s
}

fn last(store: &Store) -> Transaction {
    store.history().log().last().unwrap().clone()
}

const HASH: &str = "abababababababababababababababababababababababababababababababab";

/// A `photo` definition whose template is an image mesh, placed twice in a
/// scene: the placed pictures, the template mesh and each picture's copy.
struct Photos {
    store: Store,
    def: NodeId,
    mesh: NodeId,
    port: NodeId,
    uses: Vec<NodeId>,
}

impl Photos {
    fn copy(&self, i: usize) -> NodeId {
        NodeId::expanded(self.uses[i], self.mesh).unwrap()
    }
}

fn photos() -> Photos {
    let mut store = Store::new();
    let names = apply(&mut store, &format!(r#"
        <model name="model"/>
        <composition id="$c" name="world" dims="3d"/>
        <library name="library"><definition id="$d" name="photo">
          <port_spec id="$left" name="left" kind="value" dir="in" signal="0" datatype="number"/>
          <template dims="3d" notation="free"><mesh id="$m" name="image" mesh.asset="image" mesh.image="{HASH}" mesh.image_width="40" mesh.image_height="20"/></template>
        </definition></library>"#));
    let (def, comp, mesh, port) = (names["$d"], names["$c"], names["$m"], names["$left"]);
    apply(&mut store, &format!(r#"<place def="{def}" in="{comp}" position="0 0 0"/><place def="{def}" in="{comp}" position="5 0 0"/>"#));
    let doc = store.tree();
    let uses = doc.children(comp).iter().copied().filter(|&id| !id.is_expanded() && doc.live(id).is_some_and(|n| n.ty.name() == "use")).collect();
    Photos { store, def, mesh, port, uses }
}

#[test]
fn crossed_peer_edges_on_an_image_end_in_one_valid_rectangle_or_a_refusal() {
    let mut a = Store::new();
    let plan = edit::plan_intents(&a, &serde_json::json!([
        {"op":"create","type":"composition","id":"$c","props":{"name":"photo","dims":"3d"}},
        {"op":"create","type":"mesh","in":"$c","id":"$m","props":{"name":"plane","mesh.asset":"image"}}
    ])).unwrap();
    let id = plan.aliases["$m"];
    a.apply(tx("setup", plan.ops)).unwrap();
    let mut b = peer(&a, 2);
    a.apply(tx("right", vec![set(id, "right", 0.3)])).unwrap();
    b.apply(tx("left", vec![set(id, "left", 0.6)])).unwrap();
    // Whichever the server orders second is refused on every replica.
    let (saved_a, saved_b) = (a.save(), b.save());
    assert!(a.replay_remote(&last(&b), &[]).is_err());
    assert!(b.replay_remote(&last(&a), &[]).is_err());
    assert_eq!((a.save(), b.save()), (saved_a, saved_b));
    assert_eq!(crop(&a, id), [0.0, 0.0, 0.3, 1.0]);
    // An edit writes only the edges it moves: no frozen copies of the others.
    a.apply(tx("left", vec![set(id, "left", 0.1)])).unwrap();
    assert_eq!(last(&a).ops.len(), 1);
    // A tiny crop is a positive area; a zero or crossed one is not.
    a.apply(tx("tiny", vec![set(id, "left", 0.299_999)])).unwrap();
    assert!(a.apply(tx("zero", vec![set(id, "left", 0.3)])).is_err());
    assert!(a.apply(tx("nan", vec![set(id, "top", f64::NAN)])).is_err());
    // Undo, redo, save and reload agree.
    a.undo(0).unwrap().unwrap();
    assert_eq!(crop(&a, id), [0.1, 0.0, 0.3, 1.0]);
    a.redo(0).unwrap().unwrap();
    assert_eq!(crop(&Store::load(&a.save()).unwrap(), id), crop(&a, id));
    // A peer's edit of another edge takes the whole rectangle out of local
    // undo: undo never pairs this left edge with their bottom edge.
    let mut c = peer(&a, 3);
    c.apply(tx("bottom", vec![set(id, "bottom", 0.5)])).unwrap();
    a.replay_remote(&last(&c), &[]).unwrap();
    assert!(a.undo(0).is_none(), "every local crop entry met the peer's rectangle");
    assert_eq!(crop(&a, id), [0.299_999, 0.0, 0.3, 0.5]);
}

#[test]
fn an_instance_crop_overrides_only_the_moved_edge_and_validates_its_copy() {
    let mut p = photos();
    let copy = p.copy(0);
    p.store.apply(tx("crop", vec![set(copy, "left", 0.6)])).unwrap();
    assert_eq!(overrides(&p.store, p.uses[0]).iter().map(|o| o.1.as_str()).collect::<Vec<_>>(), ["mesh.crop_left"]);
    assert_eq!(crop(&p.store, copy), [0.6, 0.0, 1.0, 1.0]);
    assert_eq!(crop(&p.store, p.mesh), [0.0, 0.0, 1.0, 1.0], "template unchanged");
    assert_eq!(crop(&p.store, p.copy(1)), [0.0, 0.0, 1.0, 1.0], "sibling unchanged");
    // Crossing the overridden edge is refused through the copy, and through
    // the template the copy inherits from.
    let before = p.store.save();
    assert!(p.store.apply(tx("cross", vec![set(copy, "right", 0.3)])).is_err());
    assert!(p.store.apply(tx("template", vec![set(p.mesh, "right", 0.5)])).is_err());
    assert_eq!(p.store.save(), before);
    // A template edit the copies can take reaches both.
    p.store.apply(tx("template", vec![set(p.mesh, "right", 0.8)])).unwrap();
    assert_eq!((crop(&p.store, copy), crop(&p.store, p.copy(1))), ([0.6, 0.0, 0.8, 1.0], [0.0, 0.0, 0.8, 1.0]));
}

#[test]
fn crossed_peer_overrides_on_an_instance_end_in_a_refusal() {
    let mut a = photos();
    let mut b = peer(&a.store, 2);
    let copy = a.copy(0);
    a.store.apply(tx("left", vec![set(copy, "left", 0.6)])).unwrap();
    b.apply(tx("right", vec![set(copy, "right", 0.3)])).unwrap();
    let saved = a.store.save();
    assert!(a.store.replay_remote(&last(&b), &[]).is_err());
    assert_eq!(a.store.save(), saved);
    assert!(b.replay_remote(&last(&a.store), &[]).is_err());
    // Compatible edges of one copy from two peers both apply; each
    // replica's undo then leaves the other's edge alone.
    let mut a = photos();
    let mut b = peer(&a.store, 2);
    a.store.apply(tx("left", vec![set(copy, "left", 0.2)])).unwrap();
    b.apply(tx("right", vec![set(copy, "right", 0.7)])).unwrap();
    let (from_a, from_b) = (last(&a.store), last(&b));
    a.store.replay_remote(&from_b, &[]).unwrap();
    b.replay_remote(&from_a, &[]).unwrap();
    assert_eq!(crop(&a.store, copy), crop(&b, copy));
    assert_eq!(crop(&a.store, copy), [0.2, 0.0, 0.7, 1.0]);
    assert_eq!(crop(&a.store, a.mesh), [0.0, 0.0, 1.0, 1.0]);
    assert!(a.store.undo(0).is_none(), "the peer's edge took the rectangle out of undo");
}

#[test]
fn a_nested_instance_crop_is_one_outer_override_and_validates_after_expansion() {
    let mut p = photos();
    let library = p.store.tree().live(p.def).unwrap().parent.unwrap();
    let comp = p.store.tree().live(p.uses[0]).unwrap().parent.unwrap();
    let names = apply(&mut p.store, &format!(r#"<definition in="{library}" id="$frame" name="frame">
          <entity id="$ie" name="inner" instance.def="{}" instance.mode="linked" args.left="0"/>
          <template dims="3d" notation="free"><use id="$iu" name="iu" notation="free"/></template>
        </definition>"#, p.def));
    let (frame, ie, iu) = (names["$frame"], names["$ie"], names["$iu"]);
    let rel = p.store.authored().next_relation_id();
    p.store.apply(tx("figure", vec![Op::Link { rel: Relation { id: rel, from: iu, to: ie, rel: RelKind::Figures, data: BTreeMap::new() } }])).unwrap();
    apply(&mut p.store, &format!(r#"<place def="{frame}" in="{comp}" position="0 9 0"/>"#));
    let doc = p.store.tree();
    let outer = *doc.children(comp).iter().filter(|&&id| !id.is_expanded() && doc.live(id).is_some_and(|n| n.ty.name() == "use")).last().unwrap();
    let nested = NodeId::from_path(&[outer, iu, p.mesh]).unwrap();
    assert!(p.store.tree().is_live(nested));
    // The definition's own opinion, an override on its inner picture.
    let inner = NodeId::expanded(iu, p.mesh).unwrap();
    p.store.apply(tx("frame's", vec![set(inner, "bottom", 0.5)])).unwrap();
    assert_eq!(crop(&p.store, nested), [0.0, 0.0, 1.0, 0.5]);
    p.store.apply(tx("nested", vec![set(nested, "top", 0.25)])).unwrap();
    assert_eq!(overrides(&p.store, outer).iter().map(|o| o.1.as_str()).collect::<Vec<_>>(), ["mesh.crop_top"]);
    assert_eq!(crop(&p.store, nested), [0.0, 0.25, 1.0, 0.5]);
    // The definition's override would cross the outer one: refused.
    assert!(p.store.apply(tx("frame's", vec![set(inner, "bottom", 0.2)])).is_err());
    assert!(p.store.apply(tx("nested", vec![set(nested, "top", 0.5)])).is_err());
    assert_eq!(crop(&p.store, nested), [0.0, 0.25, 1.0, 0.5]);
    assert_eq!(crop(&p.store, p.copy(0)), [0.0, 0.0, 1.0, 1.0]);
    // Reset returns the nested copy to the frame's rectangle.
    let ops = crop::reset_crop(&p.store, nested).unwrap();
    p.store.apply(tx("reset", ops)).unwrap();
    assert_eq!(crop(&p.store, nested), [0.0, 0.0, 1.0, 0.5]);
    assert!(overrides(&p.store, outer).is_empty());
}

#[test]
fn reset_removes_overrides_keeps_bindings_and_undoes() {
    let mut p = photos();
    let copy = p.copy(0);
    let signal = Slot::bound(expr::Expr::parse(&format!("{}.port.signal", p.port)).unwrap());
    p.store.apply(tx("bind", vec![
        Op::Set { id: p.mesh, path: "mesh.crop_left".parse().unwrap(), slot: signal.clone() },
        set(p.mesh, "bottom", 0.9),
    ])).unwrap();
    p.store.apply(tx("crop", vec![set(copy, "top", 0.2), set(copy, "right", 0.7)])).unwrap();
    assert_eq!(overrides(&p.store, p.uses[0]).len(), 2);
    // Drag and Reset share one decision: the bound edge resolves to the
    // instance's argument, so it is free to drag.
    assert_eq!(crop::crop_free(&p.store, copy), [true; 4]);
    p.store.apply(tx("drag left", vec![set(copy, "left", 0.3)])).unwrap();
    assert_eq!(crop(&p.store, copy), [0.3, 0.2, 0.7, 0.9]);
    assert_eq!(overrides(&p.store, p.uses[0]).len(), 2, "an argument, not an override");
    let ops = crop::reset_crop(&p.store, copy).unwrap();
    assert!(ops.iter().all(|op| matches!(op, Op::Delete { .. })), "{ops:?}");
    p.store.apply(tx("reset", ops)).unwrap();
    // Back to the template: its constant bottom, and the left binding
    // still reading this instance's argument.
    assert_eq!(crop(&p.store, copy), [0.3, 0.0, 1.0, 0.9]);
    assert!(p.store.tree().leaf(copy, "mesh.crop_left".parse().unwrap()).unwrap().expr().is_some());
    assert!(overrides(&p.store, p.uses[0]).is_empty());
    p.store.undo(0).unwrap().unwrap();
    assert_eq!(crop(&p.store, copy), [0.3, 0.2, 0.7, 0.9]);
    p.store.redo(0).unwrap().unwrap();
    assert_eq!(crop(&p.store, copy), [0.3, 0.0, 1.0, 0.9]);
    assert_eq!(crop::reset_crop(&p.store, copy).unwrap(), vec![], "nothing left to reset");
    // On the template, Reset writes constants and keeps the binding.
    let ops = crop::reset_crop(&p.store, p.mesh).unwrap();
    assert_eq!(ops, vec![Op::Set { id: p.mesh, path: "mesh.crop_bottom".parse().unwrap(), slot: Slot::Const(Value::Number(1.0)) }]);
    p.store.apply(tx("reset template", ops)).unwrap();
    assert_eq!(p.store.tree().leaf(p.mesh, "mesh.crop_left".parse().unwrap()), Some(&signal));
}

#[test]
fn an_argument_driven_edge_is_checked_where_it_evaluates() {
    let mut p = photos();
    let copy = p.copy(0);
    let signal = Slot::bound(expr::Expr::parse(&format!("{}.port.signal", p.port)).unwrap());
    p.store.apply(tx("bind", vec![Op::Set { id: p.mesh, path: "mesh.crop_left".parse().unwrap(), slot: signal }])).unwrap();
    p.store.apply(tx("right", vec![set(copy, "right", 0.3)])).unwrap();
    p.store.apply(tx("drag left", vec![set(copy, "left", 0.2)])).unwrap();
    assert_eq!(crop::crop_of(&p.store, copy), Ok([0.2, 0.0, 0.3, 1.0]));
    // An argument past the other edge is a runtime value: the image
    // reports it, the sibling and its queries are unaffected.
    let mut b = peer(&p.store, 2);
    b.apply(tx("drag left", vec![set(copy, "left", 0.6)])).unwrap();
    p.store.replay_remote(&last(&b), &[]).unwrap();
    assert!(crop::crop_of(&p.store, copy).unwrap_err().contains("not a positive area"));
    assert_eq!(crop::crop_of(&p.store, p.copy(1)), Ok([0.0, 0.0, 1.0, 1.0]));
}
