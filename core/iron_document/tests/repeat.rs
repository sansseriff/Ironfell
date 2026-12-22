//! Repeats (plans/specs/repeat.md): a group drawing one copy of its
//! children per element, the copies derived and never saved.

use iron_document::facet::{Composition, Name};
use iron_document::*;

fn ty(n: &str) -> TypeId {
    TypeId::lookup(n).unwrap()
}

fn path(s: &str) -> LeafPath {
    s.parse().unwrap()
}

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

/// A 2D composition holding `markup`; answers the store and the markup's named nodes.
fn sheet(markup: &str) -> (Store, std::collections::BTreeMap<String, NodeId>) {
    let mut store = Store::new();
    let comp = store.authored().next_id();
    let mut c = Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    let mut name = Name::default();
    name.text = Slot::Const(Value::Str("sheet".into()));
    store.apply(tx("sheet", vec![Op::Create { id: comp, ty: ty("composition"), parent: None, order: OrderKey::first(), facets: vec![name.wrap(), c.wrap()] }])).unwrap();
    let built = markup::ops(markup, Some(comp), OrderKey::first(), store.authored().next_id()).unwrap();
    store.apply(tx("draw", built.ops)).unwrap_or_else(|e| panic!("{e:?}"));
    (store, built.named)
}

/// A repeat's items, in order.
fn items(store: &Store, g: NodeId) -> Vec<NodeId> {
    let doc = store.tree();
    doc.children(g).iter().copied().filter(|c| c.is_item_scope() && doc.is_live(*c)).collect()
}

/// The copies a repeat has, in order, and each one's resolved `x`.
fn copies(store: &Store, g: NodeId) -> Vec<f64> {
    let doc = store.tree();
    let items = items(store, g);
    // Each item is a group holding its copy of the template's one shape.
    items.iter().map(|&i| store.resolved(doc.children(i)[0], path("transform2d.x")).unwrap().as_f64().unwrap()).collect()
}

#[test]
fn a_repeat_draws_one_copy_per_count_and_settles_with_undo() {
    let (mut store, named) = sheet(r#"<group id="$g" name="row" repeat.count="3"><rect name="cell" x="{= $g.repeat.index * 20}" w="10" h="10"/></group>"#);
    let g = named["g"];
    assert_eq!(copies(&store, g), vec![0.0, 20.0, 40.0]);
    // The template is a child too, but no copy; it is never drawn.
    let template = store.tree().children(g).iter().copied().find(|c| !c.is_expanded()).unwrap();
    assert!(expand::in_repeat_template(store.tree(), template));
    assert!(store.tree().children(g).iter().filter(|c| c.item_of(g).is_some()).all(|&c| !expand::in_repeat_template(store.tree(), c)));
    store.apply(tx("more", vec![Op::Set { id: g, path: path("repeat.count"), slot: Slot::Const(Value::Number(5.0)) }])).unwrap();
    assert_eq!(copies(&store, g), vec![0.0, 20.0, 40.0, 60.0, 80.0]);
    // A copy's value can differ: it is the repeat's override of that item,
    // one undo step. Deleting it omits its key (`repeat.omit`, BL-14).
    let item = items(&store, g)[0];
    let copy = store.tree().children(item)[0];
    store.apply(tx("nudge", vec![Op::Set { id: copy, path: path("transform2d.y"), slot: Slot::Const(Value::Number(5.0)) }])).unwrap();
    assert_eq!(store.resolved(copy, path("transform2d.y")), Some(Value::Number(5.0)));
    let other = store.tree().children(items(&store, g)[1])[0];
    assert_eq!(store.resolved(other, path("transform2d.y")), Some(Value::Number(0.0)));
    store.undo(0).unwrap().unwrap();
    assert_eq!(store.resolved(copy, path("transform2d.y")), Some(Value::Number(0.0)));
    store.apply(tx("remove", vec![Op::Delete { id: copy }])).unwrap();
    assert_eq!(copies(&store, g).len(), 4, "the copies after it close up");
    assert!(!items(&store, g).contains(&item));
    store.undo(0).unwrap().unwrap();
    assert_eq!(copies(&store, g).len(), 5);
    // Its structure is the template's: adding to a copy is refused.
    let refused = store.apply(tx("add", vec![Op::Reparent { id: template, parent: Some(item), order: OrderKey::first() }])).unwrap_err();
    assert!(refused[0].message.contains(&format!("edit its template, {template}")) || refused[0].message.contains("a copy"), "{}", refused[0].message);
    store.undo(0).unwrap().unwrap();
    assert_eq!(copies(&store, g), vec![0.0, 20.0, 40.0]);
    store.redo(0).unwrap().unwrap();
    assert_eq!(copies(&store, g).len(), 5);
}

#[test]
fn each_copy_reads_its_own_element_and_nothing_derived_is_saved() {
    let (mut store, named) = sheet(r#"<group id="$g" name="dots" repeat.each="{= range(0, 30, 4)}"><ellipse name="dot" x="{= $g.repeat.item * 2}" rx="2" ry="2"/></group>"#);
    let g = named["g"];
    assert_eq!(copies(&store, g), vec![0.0, 20.0, 40.0, 60.0]);
    let text = store.save();
    assert!(!text.contains("~"), "copies are derived, never saved");
    let again = Store::load(&text).unwrap();
    assert_eq!(copies(&again, g), vec![0.0, 20.0, 40.0, 60.0]);
    // A count bound to another leaf follows it when that changes.
    store.apply(tx("each", vec![Op::Set { id: g, path: path("repeat.each"), slot: Slot::bound(Expr::parse("range(0, 10, 2)").unwrap()) }])).unwrap();
    assert_eq!(copies(&store, g), vec![0.0, 20.0]);
    assert!(store.reactive().errors.is_empty(), "{:?}", store.reactive().errors);
}

/// A plot's tick labels are repeats in its definition's template: resizing
/// the picture adds labels in the same transaction, and undo takes them away.
#[test]
fn a_wider_plot_gets_more_tick_labels() {
    let (mut store, named) = sheet(r#"<group name="holder"/>"#);
    let _ = named;
    let model = store.authored().next_id();
    store.apply(tx("model", vec![Op::Create { id: model, ty: ty("model"), parent: None, order: OrderKey::after(&OrderKey::first()), facets: vec![] }])).unwrap();
    let (ops, summary) = place_ops(&store, r#"<place def="std:plot" in="sheet" x="0" y="0"/>"#).unwrap();
    store.apply(tx("place", ops)).unwrap();
    crate::kernels::settle(&mut store);
    let start = summary.find("use=\"").unwrap() + 5;
    let u: NodeId = summary[start..start + summary[start..].find('"').unwrap()].parse().unwrap();
    let count = |s: &Store| s.tree().descendants(u).into_iter().filter(|n| n.to_string().contains("/~") && s.tree().get::<Name>(*n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some("x tick")).count();
    let narrow = count(&store);
    store.apply(tx("wider", vec![Op::Set { id: u, path: path("size.w"), slot: Slot::Const(Value::Number(900.0)) }])).unwrap();
    crate::kernels::settle(&mut store);
    let wide = count(&store);
    assert!(wide > narrow, "{narrow} → {wide}");
    store.undo(0).unwrap().unwrap();
    crate::kernels::settle(&mut store);
    assert_eq!(count(&store), narrow);
}

/// Component verbs as an edit (edit.rs): its ops and its summary lines.
fn place_ops(store: &iron_document::Store, markup: &str) -> Result<(Vec<iron_document::Op>, String), String> {
    let plan = iron_document::edit::plan(store, &format!("<edit>{markup}</edit>"), None).map_err(|f| f.message())?;
    Ok((plan.ops, plan.summary.join("\n")))
}

/// A repeat that reads a chain of others changes once per link as they
/// settle in turn, and settles: only one that reads its own items is held
/// as feedback (handoff §4.10, RE-5.6; the council's chain of eight).
#[test]
fn a_repeat_reading_a_chain_of_eight_settles() {
    let mut links = String::from(r#"<let id="$src" name="src" value="0"/><group id="$r1" name="r1" repeat.each="{= range($src, $src + 1, 1)}"><rect w="1" h="1"/></group>"#);
    for k in 2..=8 {
        links += &format!(r#"<group id="$r{k}" name="r{k}" repeat.each="{{= range($r{p}.repeat.item + 1, $r{p}.repeat.item + 2, 1)}}"><rect w="1" h="1"/></group>"#, p = k - 1);
    }
    let sum: Vec<String> = (1..=8).map(|k| format!("$r{k}.repeat.item")).collect();
    links += &format!(r#"<group id="$sink" name="sink" repeat.count="{{= {}}}"><rect w="1" h="1"/></group>"#, sum.join(" + "));
    let (mut store, n) = sheet(&links);
    let sink = n["sink"];
    assert_eq!(items(&store, sink).len(), 28, "0 + 1 + … + 7");
    store.preview(n["src"], "let.value".parse().unwrap(), Value::Number(1.0));
    assert_eq!(items(&store, sink).len(), 36, "1 + 2 + … + 8");
    assert!(store.problems().iter().all(|p| p.kind != "feedback"), "{:?}", store.problems());
}

/// A value computed once per item: a let in the template, read by its
/// siblings, is each copy's own (the prompt's repeats topic shows this).
#[test]
fn a_let_in_the_template_is_each_items_own() {
    let (store, named) = sheet(r#"<group id="$g" name="rings" repeat.count="3"><let id="$r" name="r" value="{= 10 + $g.repeat.index * 20}"/><ellipse name="crest" x="{= $r}" rx="{= $r}" ry="2"/><ellipse name="trough" x="{= -$r}" rx="{= $r}" ry="2"/></group>"#);
    let g = named["g"];
    let doc = store.tree();
    let xs: Vec<(f64, f64)> = items(&store, g).iter().map(|&i| {
        let kids = doc.children(i);
        let x = |n: NodeId| store.resolved(n, path("transform2d.x")).unwrap().as_f64().unwrap();
        (x(kids[1]), x(kids[2]))
    }).collect();
    assert_eq!(xs, vec![(10.0, -10.0), (30.0, -30.0), (50.0, -50.0)]);
}

#[test]
fn collection_readers_see_settled_order_and_reject_mixed_structure() {
    let (mut store, names) = sheet(r#"<group id="$r" repeat.count="2"><rect w="2" h="3"/></group><group id="$other"/>"#);
    let r = names["r"];
    let set = |n| Op::Set { id: r, path: path("repeat.count"), slot: Slot::Const(Value::Number(n)) };
    let _ = store.take_changes();
    let old = items(&store, r);
    for n in [4., 1., 0., 3.] {
        store.apply(tx("resize", vec![set(n)])).unwrap();
        let delta = store.take_changes();
        let a = delta.collection_orders(store.tree()).unwrap_or_else(|| panic!("{delta:?}"));
        assert_eq!(a[&r], items(&store, r));
        assert_eq!(delta.collection_orders(store.tree()), Some(a));
        if n > 0. { assert_eq!(items(&store, r)[0], old[0]); }
    }
    store.apply(tx("mixed", vec![set(4.), Op::Delete { id: names["other"] }])).unwrap();
    assert!(store.take_changes().collection_orders(store.tree()).is_none());
}

#[test]
fn row_drag_requires_both_a_declared_target_and_a_read_of_that_let() {
    for (target, read, allowed) in [
        ("$state.node", "$state", true),
        ("$state.node", "0", false),
        ("$indirect", "$state", false),
    ] {
        let mut store = Store::new();
        let plan = edit::plan_intents(&store, &serde_json::json!([
            {"op":"create","type":"composition","id":"$c","props":{"name":"sheet","dims":"2d"}},
            {"op":"create","type":"let","id":"$state","in":"$c","props":{"value":5}},
            {"op":"create","type":"let","id":"$indirect","in":"$c","props":{"value":{"bind":"$state.node"}}},
            {"op":"create","type":"group","id":"$g","in":"$c","props":{
                "repeat.each":{"bind":format!("list(record(drag: record(target: {target}, fx: 'x', vx: {read})))")}
            },"children":[{"type":"rect","props":{"x":5,"y":0,"w":10,"h":10}}]}
        ])).unwrap_or_else(|e| panic!("{}", e.message()));
        store.apply(tx("rows", plan.ops)).unwrap();
        let row = items(&store, plan.aliases["$g"])[0];
        let shape = store.tree().children(row)[0];
        let handle = store.handle(shape, path("transform2d.x"));
        assert_eq!(matches!(handle, Handle::Entry(_)), allowed, "{target}, {read}: {handle:?}");
        if !allowed {
            assert!(matches!(handle, Handle::Locked(_)));
        }
    }
}
