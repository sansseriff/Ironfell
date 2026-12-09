//! The component library for the agent (bitter-lesson plan 1, `BL-1`): a
//! catalogue, interfaces generated from port specs, and the standard
//! button and clock placed through typed intents.

use iron_document::*;
use serde_json::json;

fn apply(store: &mut Store, intents: serde_json::Value) -> std::collections::BTreeMap<String, NodeId> {
    let plan = edit::plan_intents(store, &intents).unwrap_or_else(|f| panic!("{}", f.message()));
    store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap_or_else(|e| panic!("{e:?}"));
    plan.aliases
}

fn page() -> (Store, NodeId) {
    let mut store = Store::new();
    let a = apply(&mut store, json!([{ "op": "create", "type": "composition", "id": "$c", "props": { "name": "main", "dims": "2d" } }]));
    (store, a["$c"])
}

fn num(store: &Store, id: NodeId, leaf: &str) -> Value {
    store.resolved(id, leaf.parse().unwrap()).unwrap_or_else(|| panic!("{id}.{leaf}"))
}

#[test]
fn the_catalogue_lists_the_standard_parts_and_the_document_s_own() {
    let (store, _) = page();
    let names: Vec<String> = library::catalogue(store.tree()).into_iter().map(|i| i.name).collect();
    for n in ["std:plot", "std:slider", "std:button", "std:clock"] {
        assert!(names.contains(&n.to_owned()), "{n} in {names:?}");
    }
}

#[test]
fn describe_writes_typescript_from_the_port_specs() {
    let (store, _) = page();
    let plot = library::describe(&store, "std:plot").unwrap();
    assert!(plot.contains("interface PlotInputs"), "{plot}");
    assert!(plot.contains("series?: { ys: number[]; color?: string | 'auto';"), "{plot}");
    assert!(plot.contains("// advanced"), "settings ports fold: {plot}");
    let (common, advanced) = plot.split_once("// advanced").unwrap();
    assert!(common.contains("  xs?:") && advanced.contains("  title?:"), "{plot}");
    assert!(plot.contains("interface PlotOutputs"), "{plot}");
    assert!(plot.contains("tx.place('std:plot'"), "an example: {plot}");
    let button = library::describe(&store, "std:button").unwrap();
    assert!(button.contains("target?: NodeRef | 'auto';") && button.contains("verb?: 'set' | 'toggle' | 'step';"), "{button}");
    assert!(library::describe(&store, "std:nope").is_err());
}

#[test]
fn a_button_writes_its_target_and_a_clock_runs_and_pauses() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "let", "in": c.to_string(), "id": "$n", "props": { "name": "n", "value": 2 } },
        { "op": "place", "def": "std:button", "in": c.to_string(), "id": "$b", "props": { "x": 0, "y": 0, "label": "Next", "target": { "bind": "$n.node" }, "verb": "step", "by": 3 } },
        { "op": "place", "def": "std:clock", "in": c.to_string(), "id": "$k", "props": { "x": 0, "y": 60 } },
    ]));
    let (n, b, k) = (a["$n"], a["$b"], a["$k"]);
    let placed = store.agent_find(&agent_api::FindQuery { ty: Some("use".into()), ..Default::default() }).unwrap();
    assert_eq!(placed.nodes.iter().map(|p| p.def.clone().unwrap()).collect::<Vec<_>>(), vec!["std:button", "std:clock"]);
    assert!(placed.nodes.iter().all(|p| p.entity.is_some()));
    let errors: Vec<String> = store.reactive().errors.iter().map(|(l, m)| format!("{l}: {m}")).collect();
    assert!(errors.is_empty(), "{errors:?}");
    store.fire_at(b, "click", Actor::Human, 0).unwrap().expect("the press writes");
    assert_eq!(num(&store, n, "let.value"), Value::Number(5.0));
    store.undo(0).unwrap();
    assert_eq!(num(&store, n, "let.value"), Value::Number(2.0), "one undo step");
    // A button that resets a record: `to` is any value, '{}' among them.
    let a2 = apply(&mut store, json!([
        { "op": "create", "type": "let", "in": c.to_string(), "id": "$ov", "props": { "name": "ov", "value": "dragged" } },
        { "op": "place", "def": "std:button", "in": c.to_string(), "id": "$r", "props": { "x": 0, "y": 100, "label": "Reset", "target": { "bind": "$ov.node" }, "to": "{}" } },
    ]));
    store.fire_at(a2["$r"], "click", Actor::Human, 0).unwrap().expect("the press writes");
    assert_eq!(num(&store, a2["$ov"], "let.value"), Value::Str("{}".into()));
    // An id as text is a node too.
    apply(&mut store, json!([{ "op": "set", "id": b.to_string(), "props": { "target": n.to_string() } }]));
    store.fire_at(b, "click", Actor::Human, 0).unwrap().expect("the press writes");
    assert_eq!(num(&store, n, "let.value"), Value::Number(5.0));
    // The clock runs, and a press toggles its playing input, written on the entity.
    for t in 1..=3 {
        store.advance(t as f64 * 0.5);
    }
    let seconds = |s: &Store| s.tree().children(expand::use_entity(s.tree(), k).unwrap()).iter().copied()
        .find(|&p| s.tree().get::<facet::Name>(p).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some("seconds"))
        .and_then(|p| s.resolved(p, "port.signal".parse().unwrap())).and_then(|v| v.as_f64()).unwrap();
    assert!(seconds(&store) > 0.0, "the clock advanced: {}", seconds(&store));
    store.fire_at(k, "click", Actor::Human, 0).unwrap().expect("the press writes");
    let playing = expand::use_entity(store.tree(), k).expect("the clock's entity");
    assert_eq!(store.tree().leaf(playing, "args.playing".parse().unwrap()).and_then(|s| s.constant()).cloned(), Some(Value::Bool(false)));
}
