//! The agent SDK's typed RPCs (bitter-lesson plan 1, `BL-10`): intents
//! planned by the edit planner with no markup, and scoped reads.

use iron_document::agent_api::{FindQuery, TreeQuery};
use iron_document::edit::{self, Failure};
use iron_document::*;
use serde_json::json;

fn tx(actor: Actor, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: "t".into(), actor, ts: 0, idempotency_key: None, ops, exact: false }
}

fn apply(store: &mut Store, actor: Actor, intents: serde_json::Value) -> std::collections::BTreeMap<String, NodeId> {
    let plan = edit::plan_intents(store, &intents).unwrap_or_else(|f| panic!("{}", f.message()));
    store.apply(tx(actor, plan.ops)).unwrap_or_else(|e| panic!("{e:?}"));
    plan.aliases
}

#[test]
fn guarded_model_edits_compose_and_undo_together() {
    let (mut store, aliases) = desk();
    let model = apply(&mut store, Actor::Model, json!([{
        "op":"create", "type":"code_model", "id":"$model", "in":aliases["$c"].to_string(),
        "props":{"name":"solver", "model":"code:js", "source":"aaa π"}
    }]))["$model"];
    let change = |old: &str, new: &str| json!({"op":"editModel", "id":model.to_string(), "old":old, "new":new});
    let source = |store: &Store| store.tree().get::<facet::Query>(model).unwrap().source.constant().unwrap().as_str().unwrap().to_owned();
    for old in ["", "missing", "aa", "a"] {
        assert!(edit::plan_intents(&store, &json!([change("π", "β"), change(old, "X")])).is_err());
        assert_eq!(source(&store), "aaa π");
    }
    apply(&mut store, Actor::Model, json!([change("π", "β"), change("a β", "b")]));
    assert_eq!(source(&store), "aab");
    store.undo(0).unwrap().unwrap();
    assert_eq!(source(&store), "aaa π");
}

#[test]
fn a_stale_source_revision_rejects_the_whole_batch() {
    let (mut store, aliases) = desk();
    let made = apply(&mut store, Actor::Model, json!([
        { "op":"create", "type":"code_model", "id":"$a", "in":aliases["$c"].to_string(), "props":{"name":"a", "model":"code:js", "source":"const scale = 1;"} },
        { "op":"create", "type":"code_model", "id":"$b", "in":aliases["$c"].to_string(), "props":{"name":"b", "model":"code:js", "source":"const scale = 2; // é"} },
    ]));
    let (a, b, k) = (made["$a"].to_string(), made["$b"].to_string(), aliases["$k"].to_string());
    let source = |store: &Store, id: &str| store.tree().get::<facet::Query>(id.parse().unwrap()).unwrap().source.constant().unwrap().as_str().unwrap().to_owned();
    // The revision is what the SDK computes: UTF-8 length in base 36, then FNV-1a 32.
    assert_eq!(edit::source_rev(""), "0-811c9dc5");
    assert_eq!(edit::source_rev("a"), "1-e40c292c");
    let (rev_a, rev_b) = (edit::source_rev(&source(&store, &a)), edit::source_rev(&source(&store, &b)));
    assert!(rev_b.starts_with("m-"), "{rev_b}");
    // A guard consumes an intent index but no verb. Record literals use verb indices.
    let value = |st: &Store| query::to_plain(&st.resolved(aliases["$k"], "let.value".parse().unwrap()).unwrap());
    let before = value(&store);
    apply(&mut store, Actor::Model, json!([
        { "op":"sourceRev", "id":a, "rev":rev_a },
        { "op":"set", "id":k, "props":{"let.value":{"record":{"via":{"x":7}}}} },
    ]));
    assert_eq!(value(&store), json!({"via":{"x":7.0}}));
    store.undo(0).unwrap().unwrap();
    assert_eq!(value(&store), before);
    // A peer edits b after the agent read it.
    apply(&mut store, Actor::Human, json!([{ "op":"editModel", "id":b, "old":"// é", "new":"// peer" }]));
    let batch = |rev_b: &str| json!([
        { "op":"sourceRev", "id":a, "rev":rev_a }, { "op":"editModel", "id":a, "old":"scale = 1", "new":"scale = 3" },
        { "op":"set", "id":k, "props":{ "value": 7 } },
        { "op":"sourceRev", "id":b, "rev":rev_b }, { "op":"editModel", "id":b, "old":"scale = 2", "new":"scale = 4" },
    ]);
    let Err(Failure::Errors(es)) = edit::plan_intents(&store, &batch(&rev_b)) else { panic!("a stale revision must refuse the batch") };
    assert_eq!((es[0].op, es[0].kind.as_str()), (Some(3), "stale"), "{es:?}");
    assert_eq!((source(&store, &a), source(&store, &b)), ("const scale = 1;".to_owned(), "const scale = 2; // peer".to_owned()));
    // Rebuilt from a fresh read, the batch lands as one step; errors name intents past the dropped guards.
    let fresh = edit::source_rev(&source(&store, &b));
    let plan = edit::plan_intents(&store, &batch(&fresh)).unwrap();
    assert!(plan.op_verb.iter().all(|v| [1, 2, 4].contains(v)), "{:?}", plan.op_verb);
    store.apply(tx(Actor::Model, plan.ops)).unwrap();
    assert_eq!((source(&store, &a), source(&store, &b)), ("const scale = 3;".to_owned(), "const scale = 4; // peer".to_owned()));
    let Err(Failure::Errors(es)) = edit::plan_intents(&store, &json!([
        { "op":"sourceRev", "id":a, "rev":edit::source_rev("const scale = 3;") }, { "op":"editModel", "id":a, "old":"missing", "new":"x" },
    ])) else { panic!() };
    assert_eq!(es[0].op, Some(1));
    store.undo(0).unwrap().unwrap();
    assert_eq!((source(&store, &a), source(&store, &b)), ("const scale = 1;".to_owned(), "const scale = 2; // peer".to_owned()));
}

#[test]
fn mesh_roughness_and_metallic_round_trip_and_default_to_the_look() {
    let mut store = Store::new();
    let a = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "world", "dims": "3d" } },
        { "op": "create", "type": "mesh", "in": "$c", "id": "$m", "props": { "name": "m", "mesh.asset": "sphere", "mesh.roughness": 0.25, "mesh.metallic": 1 } },
        { "op": "create", "type": "mesh", "in": "$c", "id": "$d", "props": { "name": "d", "mesh.asset": "sphere" } },
    ]));
    let number = |store: &Store, id: &str, leaf: &str| store.resolved(a[id], leaf.parse().unwrap()).and_then(|v| v.as_f64());
    let loaded = Store::load(&store.save()).unwrap();
    assert_eq!((number(&loaded, "$m", "mesh.roughness"), number(&loaded, "$m", "mesh.metallic")), (Some(0.25), Some(1.0)));
    assert!(number(&loaded, "$d", "mesh.geometry").unwrap().is_nan());
    assert!(number(&loaded, "$d", "mesh.roughness").unwrap().is_nan() && number(&loaded, "$d", "mesh.metallic").unwrap().is_nan());
}

/// A composition with a param, a slider and a group holding a rect.
fn desk() -> (Store, std::collections::BTreeMap<String, NodeId>) {
    let mut store = Store::new();
    let a = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "model", "props": { "name": "model" } },
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "scene", "dims": "2d" } },
        { "op": "create", "type": "let", "in": "$c", "id": "$k", "props": { "name": "k", "value": 2 } },
        { "op": "create", "type": "slider", "in": "$c", "id": "$s", "props": { "name": "level", "x": 10, "y": 10, "size.w": 200, "size.h": 20, "min": 0, "max": 1, "value": 0.4 } },
        { "op": "create", "type": "group", "in": "$c", "id": "$g", "props": { "name": "box", "x": 40, "y": 40 },
          "children": [{ "type": "rect", "id": "$r", "props": { "name": "r", "w": 30, "h": { "bind": "$k.let.value * 10" }, "fill.color": "#ff0000" } }] },
    ]));
    (store, a)
}

#[test]
fn intents_plan_through_the_edit_planner_with_aliases_children_and_bindings() {
    let (store, a) = desk();
    let r = a["$r"];
    assert_eq!(store.tree().parent_of(r), Some(a["$g"]));
    assert_eq!(store.resolved(r, "size.h".parse().unwrap()).and_then(|v| v.as_f64()), Some(20.0));
}

#[test]
fn a_bad_intent_names_its_index() {
    let (store, a) = desk();
    let Err(Failure::Errors(es)) = edit::plan_intents(&store, &json!([
        { "op": "set", "id": a["$k"].to_string(), "props": { "value": 3 } },
        { "op": "frobnicate" },
    ])) else { panic!("planned") };
    assert_eq!(es[0].op, Some(1), "{es:?}");
    let Err(Failure::Errors(es)) = edit::plan_intents(&store, &json!([
        { "op": "set", "id": a["$k"].to_string(), "props": { "nope": 3 } },
    ])) else { panic!("planned") };
    assert_eq!(es[0].op, Some(0), "{es:?}");
}

#[test]
fn set_delete_and_reparent_are_intents_too() {
    let (mut store, a) = desk();
    apply(&mut store, Actor::Model, json!([
        { "op": "set", "id": a["$k"].to_string(), "props": { "value": 5 } },
        { "op": "reparent", "id": a["$s"].to_string(), "in": a["$g"].to_string() },
        { "op": "delete", "id": a["$r"].to_string() },
    ]));
    let doc = store.tree();
    assert_eq!(doc.parent_of(a["$s"]), Some(a["$g"]));
    assert!(!doc.is_live(a["$r"]));
    assert_eq!(store.resolved(a["$k"], "let.value".parse().unwrap()).and_then(|v| v.as_f64()), Some(5.0));
}

#[test]
fn a_tree_read_is_scoped_limited_and_reports_written_leaves() {
    let (store, a) = desk();
    let t = store.agent_tree(&TreeQuery { scope: Some(a["$c"].to_string()), leaves: iron_document::agent_api::Leaves::All(true), ..Default::default() }).unwrap();
    assert_eq!(t.nodes[0].id, a["$c"].to_string());
    assert_eq!(t.total, 5, "composition, let, slider, group, rect");
    let rect = t.nodes.iter().find(|n| n.id == a["$r"].to_string()).unwrap();
    assert_eq!(rect.leaves["size.h"].authored, json!({ "bind": format!("{}.let.value * 10", a["$k"]) }));
    assert_eq!(rect.leaves["size.h"].resolved, json!(20.0));
    assert_eq!(rect.page, Some(a["$c"].to_string()));
    let only = store.agent_tree(&TreeQuery { scope: Some(a["$r"].to_string()), leaves: serde_json::from_value(json!(["size", "-size.w"])).unwrap(), ..Default::default() }).unwrap();
    assert_eq!(only.nodes[0].leaves.keys().collect::<Vec<_>>(), vec!["size.h"]);
    // Named exactly, a leaf at its default is reported too.
    let named = store.agent_tree(&TreeQuery { scope: Some(a["$r"].to_string()), leaves: serde_json::from_value(json!(["transform2d.x"])).unwrap(), ..Default::default() }).unwrap();
    assert_eq!(named.nodes[0].leaves["transform2d.x"].resolved, json!(0.0));
    let shallow = store.agent_tree(&TreeQuery { scope: Some(a["$c"].to_string()), depth: Some(1), ..Default::default() }).unwrap();
    assert_eq!(shallow.total, 4, "the rect is below depth 1");
    let group = shallow.nodes.iter().find(|n| n.id == a["$g"].to_string()).unwrap();
    assert_eq!((group.children.is_none(), group.child_count), (true, 1));
    let capped = store.agent_tree(&TreeQuery { scope: Some(a["$c"].to_string()), limit: Some(2), ..Default::default() }).unwrap();
    assert!(capped.truncated && capped.nodes.len() == 2 && capped.total == 5);
}

#[test]
fn find_filters_by_scope_type_and_name() {
    let (store, a) = desk();
    let f = store.agent_find(&FindQuery { within: Some(a["$c"].to_string()), ty: Some("rect".into()), ..Default::default() }).unwrap();
    assert_eq!(f.nodes.iter().map(|n| n.id.clone()).collect::<Vec<_>>(), vec![a["$r"].to_string()]);
    let f = store.agent_find(&FindQuery { name: Some("lev".into()), ..Default::default() }).unwrap();
    assert_eq!(f.nodes[0].id, a["$s"].to_string());
    let none = store.agent_find(&FindQuery { def: Some("std:plot".into()), ..Default::default() }).unwrap();
    assert_eq!(none.total, 0);
}

#[test]
fn changes_since_a_version_come_from_the_log() {
    let (mut store, a) = desk();
    let since = store.authored().version().0;
    apply(&mut store, Actor::Human, json!([
        { "op": "set", "id": a["$s"].to_string(), "props": { "value": 0.9 } },
        { "op": "create", "type": "ellipse", "in": a["$c"].to_string(), "id": "$e", "props": { "rx": 5, "ry": 5 } },
        { "op": "delete", "id": a["$r"].to_string() },
    ]));
    // Set twice: one change, from what it was at `since`.
    apply(&mut store, Actor::Human, json!([{ "op": "set", "id": a["$s"].to_string(), "props": { "value": 0.7 } }]));
    let c = store.agent_changes(since);
    assert!(!c.gap);
    let slider = c.leaves.iter().find(|l| l.leaf == "slider.value").unwrap();
    assert_eq!((slider.before.clone(), slider.after.clone(), slider.actor), (json!(0.4), json!(0.7), "human"));
    assert_eq!(c.created.iter().map(|m| m.ty.as_str()).collect::<Vec<_>>(), vec!["ellipse"]);
    assert_eq!(c.deleted.iter().map(|d| (d.id.clone(), d.ty.clone())).collect::<Vec<_>>(), vec![(a["$r"].to_string(), "rect".into())]);
    // A value set back to where it was is no change.
    apply(&mut store, Actor::Human, json!([{ "op": "set", "id": a["$s"].to_string(), "props": { "value": 0.4 } }]));
    assert!(store.agent_changes(since).leaves.iter().all(|l| l.leaf != "slider.value"));
}

#[test]
fn session_compositions_are_hidden_from_agent_reads() {
    let (mut store, a) = desk();
    let sess = store.authored().next_session_ids(1)[0];
    let mut c = facet::Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    let mut nm = facet::Name::default();
    nm.text = Slot::Const(Value::Str("library".into()));
    store.apply_session(vec![Op::Create { id: sess, ty: TypeId::lookup("composition").unwrap(), parent: None, order: OrderKey::first(), facets: vec![nm.wrap(), c.wrap()] }]).unwrap();
    let found = store.agent_find(&FindQuery { ty: Some("composition".into()), ..Default::default() }).unwrap();
    assert_eq!(found.nodes.iter().map(|n| n.id.clone()).collect::<Vec<_>>(), vec![a["$c"].to_string()]);
    let tree = store.agent_tree(&TreeQuery { depth: Some(0), ..Default::default() }).unwrap();
    assert!(tree.nodes.iter().all(|n| n.id != sess.to_string()));
}

#[test]
fn constant_record_overrides_survive_drag_save_reload_and_undo() {
    let (mut store, p) = (Store::new(), "let.value".parse::<LeafPath>().unwrap());
    let a = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "C", "dims": "2d" } },
        { "op": "create", "type": "let", "in": "$c", "id": "$ov", "props": { "name": "overrides", "value": "{}" } },
        { "op": "set", "id": "$ov", "props": { "let.value": { "record": { "via-1": { "x": 100, "y": 200 }, "bind": { "x": 50 }, "α 1": { "z": -2.5 } } } } },
        { "op": "create", "type": "code_model", "in": "$c", "id": "$m", "props": { "name": "solver", "model": "code:js", "source": "run()", "debounce": 0, "input": { "bind": "record(ov: $ov)" } } },
        { "op": "create", "type": "group", "in": "$c", "id": "$s", "props": { "name": "solver scene", "repeat.each": { "bind": "get($m, 'scene', list())" }, "repeat.max": 50 },
          "children": [{ "type": "path", "props": { "name": "shape", "d": { "bind": "$s.repeat.item.d" }, "x": { "bind": "$s.repeat.item.x" }, "y": { "bind": "$s.repeat.item.y" } } }] },
    ]));
    let (ov, m, s) = (a["$ov"], a["$m"], a["$s"]);
    let plain = |st: &Store| query::to_plain(&st.resolved(ov, p).unwrap());
    let initial = json!({ "via-1": { "x": 100.0, "y": 200.0 }, "bind": { "x": 50.0 }, "α 1": { "z": -2.5 } });
    assert!(store.tree().leaf(ov, p).unwrap().expr().is_none() && plain(&store) == initial);
    let due = store.advance_queries(0.0);
    let scene = json!({ "data": {}, "scene": [
        { "id": "via-1", "x": 100.0, "y": 200.0, "d": "M 0 0 L 1 0", "drag": { "input": "ov", "key": "via-1", "fx": "x", "vx": 100.0, "scale": 1.0 } },
        { "id": "r1_pad", "x": 10.0, "y": 20.0, "d": "M 0 0 L 1 0", "drag": { "input": "ov", "key": "r1/pad", "fx": "x", "vx": 10.0, "scale": 1.0 } },
    ]});
    assert!(store.resolve_query(m, due[0].seq, Ok(query::from_plain(&scene))));
    store.advance_queries(0.1);
    let shapes: Vec<NodeId> = store.tree().children(s).iter().copied().filter(|k| k.is_expanded()).map(|k| store.tree().children(k)[0]).collect();
    for (shape, x, label) in [(shapes[1], 75.0, "drag r1/pad"), (shapes[0], 120.0, "drag via-1")] {
        store.begin_gesture(&[shape]);
        store.preview_target(shape, "transform2d.x".parse().unwrap(), Value::Number(x)).unwrap();
        store.commit_gesture(label, Actor::Human, 1).expect("constant record commits drag").unwrap();
    }
    let after = json!({ "via-1": { "x": 120.0, "y": 200.0 }, "bind": { "x": 50.0 }, "α 1": { "z": -2.5 }, "r1/pad": { "x": 75.0 } });
    let reloaded = Store::load(&store.save()).unwrap();
    assert!(reloaded.tree().leaf(ov, p).unwrap().expr().is_none() && plain(&store) == after && plain(&reloaded) == after);
    for ts in [2, 3] { store.undo(ts).unwrap().unwrap(); }
    assert_eq!(plain(&store), initial);
    apply(&mut store, Actor::Model, json!([{ "op": "set", "id": ov.to_string(), "props": { "let.value": { "record": {} } } }]));
    assert!(store.tree().leaf(ov, p).unwrap().expr().is_none() && plain(&store) == json!({}));
    store.undo(4).unwrap().unwrap();
    assert_eq!(plain(&store), initial);
}

#[test]
fn constant_record_rejects_bind_ambiguity_and_invalid_values() {
    let (store, a) = desk();
    let (k, s, c) = (a["$k"].to_string(), a["$s"].to_string(), a["$c"].to_string());
    let set = |id: &str, props: serde_json::Value| json!([{ "op": "set", "id": id, "props": props }]);
    for case in [
        set(&k, json!({ "value": { "bind": { "x": 1 } } })), set(&k, json!({ "value": { "bind": "1", "record": {} } })),
        set(&k, json!({ "value": { "c4": { "x": 1 } } })), set(&k, json!({ "value": { "record": 123 } })),
        set(&k, json!({ "value": { "record": { "via-1": { "x": null } } } })), set(&k, json!({ "value": { "record": { "": { "x": 1 } } } })),
        set(&k, json!({ "value": { "record": { "__proto__": { "x": 1 } } } })), set(&k, json!({ "value": { "record": { "a\nb": { "x": 1 } } } })),
        set(&k, json!({ "value": { "record": {} }, "value.bind": "1" })), set(&s, json!({ "value": { "record": {} } })),
        json!([{ "op": "create", "type": "let", "in": c, "props": { "name": "ov", "value": { "record": {} } } }]),
    ] { assert!(edit::plan_intents(&store, &case).is_err(), "expected error for {case}"); }
    assert!(edit::plan_intents(&store, &set(&k, json!({ "value": { "bind": "record(a: 1)" } }))).is_ok());
}

#[test]
fn live_code_models_tracks_runtime_kernels_not_definition_blueprints_or_find_limit() {
    let (mut store, a) = desk();
    let comp = a["$c"];
    let placed = apply(&mut store, Actor::Model, json!([
        { "op": "place", "def": "std:plot", "in": comp.to_string(), "id": "$p", "props": {
            "name": "bode", "x": 40, "y": 40, "w": 420, "h": 240,
            "data": { "bind": "record(x: series(0, 1, 2), y: series(0, 1, 4))" },
            "xKey": "x", "columns": { "bind": "list('y')" },
        } },
        { "op": "place", "def": "std:plot_line", "in": "$p", "id": "$line", "props": {
            "name": "y", "frame": { "bind": "$p.frame" }, "dataKey": "y",
        } },
    ]));
    // Save and reload as preview does (`documentLoad`).
    let mut loaded = Store::load(&store.save()).unwrap();
    let doc = loaded.tree();
    let library = doc.root_of_type(TypeId::lookup("library").unwrap()).expect("library root");
    let blueprints: Vec<NodeId> = doc.descendants(library).into_iter()
        .filter(|&id| doc.ty_of(id).is_some_and(|t| t.name() == "code_model"))
        .collect();
    assert!(blueprints.len() >= 3, "std:plot and std:plot_line definitions carry blueprint code models: {blueprints:?}");
    let derived: Vec<NodeId> = doc.descendants(placed["$p"]).into_iter()
        .filter(|&id| id.is_expanded() && doc.ty_of(id).is_some_and(|t| t.name() == "code_model"))
        .collect();
    assert_eq!(derived.len(), 3, "plot axes, series and placed plot_line derive separate kernels: {derived:?}");
    // Default `agent_find` only saw the authored blueprints and missed derived kernels.
    let found = loaded.agent_find(&FindQuery { ty: Some("code_model".into()), ..Default::default() }).unwrap();
    assert!(found.nodes.iter().all(|n| !n.id.contains('/')), "default doc_find excludes derived kernels");
    // Runtime query membership returns only the placed derived kernels, never library blueprints.
    let mut live = loaded.live_code_models();
    live.sort();
    let mut want = derived.clone();
    want.sort();
    assert_eq!(live, want);
    for bp in &blueprints {
        assert!(!loaded.is_live_code_model(*bp), "blueprint {bp} is not a runtime code model");
    }
    for k in &derived {
        assert!(loaded.is_live_code_model(*k), "derived kernel {k} is a runtime code model");
    }

    // Deleting the placed plot leaves only the library definitions: no runtime code models remain.
    apply(&mut loaded, Actor::Model, json!([{ "op": "delete", "id": placed["$p"].to_string() }]));
    let blueprints_only = Store::load(&loaded.save()).unwrap();
    assert!(blueprints_only.live_code_models().is_empty(), "definition blueprints alone have no runtime code models");

    // Repeat templates are excluded while expanded repeat items are included.
    let mut repeated = Store::new();
    let r = apply(&mut repeated, Actor::Model, json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "R", "dims": "2d" } },
        { "op": "create", "type": "group", "in": "$c", "id": "$g", "props": { "name": "g", "repeat.each": { "bind": "list(1, 2)" }, "repeat.max": 10 },
          "children": [{ "type": "code_model", "id": "$m", "props": { "name": "item_model", "model": "code:js", "source": "run()", "debounce": 0, "input": { "bind": "record(v: $g.repeat.item)" } } }] },
    ]));
    assert!(!repeated.is_live_code_model(r["$m"]), "repeat template code_model is not waited on");
    assert_eq!(repeated.live_code_models().len(), 2, "each expanded repeat item's code_model is live");

    // Exceeding `agent_find`'s 500-node limit still returns every runtime code model.
    let mut many = Store::new();
    let mut intents = vec![json!({ "op": "create", "type": "composition", "id": "$c", "props": { "name": "M", "dims": "2d" } })];
    for i in 0..505 {
        intents.push(json!({ "op": "create", "type": "code_model", "in": "$c", "props": { "name": format!("m{i}"), "model": "code:js", "source": "run()", "debounce": 0, "input": { "bind": "record()" } } }));
    }
    apply(&mut many, Actor::Model, serde_json::Value::Array(intents));
    let truncated = many.agent_find(&FindQuery { ty: Some("code_model".into()), ..Default::default() }).unwrap();
    assert!(truncated.truncated && truncated.nodes.len() == 500);
    let complete = many.agent_find(&FindQuery { all: true, types: vec!["code_model".into(), "group".into()], ..Default::default() }).unwrap();
    assert!(!complete.truncated);
    assert_eq!(complete.nodes.iter().filter(|n| n.ty == "code_model").count(), 505);
    assert_eq!(many.live_code_models().len(), 505);
}

/// Integration recovery Phase 5: a code model's inputs say which leaf an edit
/// writes (a param, the param a linear binding reads, a placed slider's
/// level) and what a computed input reads instead, never a first-reference guess.
#[test]
fn model_inputs_separate_editable_sources_from_computed_dependencies() {
    let mut store = Store::new();
    let a = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "C", "dims": "2d" } },
        { "op": "create", "type": "let", "in": "$c", "id": "$p", "props": { "name": "pitch", "value": 1.3 } },
        { "op": "create", "type": "let", "in": "$c", "id": "$q", "props": { "name": "twice", "value": { "bind": "2 * $p" } } },
        { "op": "create", "type": "accumulate", "in": "$c", "id": "$t", "props": { "name": "time", "next": { "bind": "$t + $t.accumulate.dt" } } },
        { "op": "create", "type": "code_model", "in": "$c", "id": "$m2", "props": { "name": "other", "model": "code:js", "source": "run()", "debounce": 0 } },
        { "op": "place", "def": "std:slider", "in": "$c", "id": "$sl", "props": { "name": "gap", "level": 3, "min": 0, "max": 10, "unit": 1 } },
        { "op": "create", "type": "code_model", "in": "$c", "id": "$m", "props": { "name": "solver", "model": "code:js", "source": "run()", "debounce": 0,
          "input": { "bind": "record(pitch: $p, twice: $q, sum: $p + $q, other: get($m2.query.value, 'data', 0), time: $t.accumulate.value, gap: $sl.value)" } } },
    ]));
    // The clock runs: the store publishes its value.
    store.advance_steps(0.0);
    store.advance_steps(0.05);
    let (p, q, t, m2, sl) = (a["$p"].to_string(), a["$q"].to_string(), a["$t"].to_string(), a["$m2"].to_string(), a["$sl"].to_string());
    let entity = store.agent_tree(&TreeQuery { scope: Some(sl.clone()), depth: Some(0), ..Default::default() }).unwrap().nodes[0].entity.clone().unwrap();
    let t_ans = store.agent_tree(&TreeQuery { scope: Some(a["$m"].to_string()), depth: Some(0), ..Default::default() }).unwrap();
    let inputs = serde_json::to_value(&t_ans.nodes[0].inputs).unwrap();
    let leaf = |id: &str, leaf: &str| json!({ "id": id, "leaf": leaf });
    assert_eq!(inputs[0], json!({ "name": "pitch", "kind": "source", "source": { "id": p, "type": "let", "leaf": "let.value" }, "reads": [leaf(&p, "let.value")] }));
    assert_eq!(inputs[1], json!({ "name": "twice", "kind": "source", "source": { "id": p, "type": "let", "leaf": "let.value", "scale": 2.0 }, "reads": [leaf(&q, "let.value")], "depends": [leaf(&p, "let.value")] }), "a linear binding edits what it reads with scale");
    assert_eq!(inputs[2]["name"], "sum");
    assert_eq!(inputs[2]["kind"], "computed");
    assert!(inputs[2].get("source").is_none(), "a formula of two params is computed: {}", inputs[2]);
    let mut sum_reads: Vec<String> = inputs[2]["reads"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_owned()).collect();
    sum_reads.sort();
    let mut pq = vec![p.clone(), q.clone()];
    pq.sort();
    assert_eq!(sum_reads, pq);
    assert_eq!(inputs[3], json!({ "name": "other", "kind": "computed", "reads": [leaf(&m2, "query.value")] }), "another model's data is a dependency, not a source");
    assert_eq!(inputs[4], json!({ "name": "time", "kind": "time", "reads": [leaf(&t, "accumulate.value")] }), "a clock is driven by time");
    assert_eq!(inputs[5]["kind"], "source");
    assert_eq!(inputs[5]["source"], json!({ "id": entity, "type": "entity", "leaf": "args.level", "use": sl }), "a placed slider's value edits its level: {}", inputs[5]);
    assert_eq!(inputs[5]["reads"].as_array().unwrap().len(), 1);
}

/// Integration recovery Phase 5: a node's owners come from the document, not
/// its id's text. A copy a code model's scene draws names the item, its key
/// and the model; a part of a placed component's own repeat names the item
/// and then the placed instance; an id no longer drawn says why.
#[test]
fn owners_name_scene_items_and_nested_parts_of_placed_components() {
    let mut store = Store::new();
    let a = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "C", "dims": "2d" } },
        { "op": "create", "type": "code_model", "in": "$c", "id": "$m", "props": { "name": "solver", "model": "code:js", "source": "run()", "debounce": 0 } },
        { "op": "create", "type": "group", "in": "$c", "id": "$s", "props": { "name": "solver scene", "repeat.each": { "bind": "get($m, 'scene', list())" }, "repeat.max": 50 },
          "children": [{ "type": "path", "id": "$shape", "props": { "name": "shape", "d": { "bind": "$s.repeat.item.d" }, "x": { "bind": "$s.repeat.item.x" } } }] },
    ]));
    let (m, s, shape) = (a["$m"], a["$s"], a["$shape"]);
    let due = store.advance_queries(0.0);
    let scene = json!({ "data": {}, "scene": [{ "id": "wheel-2", "x": 10.0, "d": "M 0 0 L 1 0" }] });
    assert!(store.resolve_query(m, due[0].seq, Ok(query::from_plain(&scene))));
    store.advance_queries(0.1);
    let copy = NodeId::item(s, "wheel-2", shape).unwrap();
    let read = |store: &Store, id: NodeId| store.agent_tree(&TreeQuery { scope: Some(id.to_string()), depth: Some(0), include_derived: true, ..Default::default() });
    let owners = serde_json::to_value(&read(&store, copy).unwrap().nodes[0].owners).unwrap();
    assert_eq!(owners, json!([{ "kind": "item", "of": s.to_string(), "derived": false, "item": NodeId::item_scope(s, "wheel-2").unwrap().to_string(), "key": "wheel-2", "model": m.to_string(), "models": [m.to_string()] }]));
    assert!(read(&store, s).unwrap().nodes[0].owners.is_empty(), "an authored node has no owner");
    let gone = read(&store, NodeId::item(s, "wheel-9", shape).unwrap()).unwrap_err();
    assert!(gone.contains(&format!("code model {m} does not draw item key 'wheel-9' in its scene {s}")), "{gone}");

    // A placed plot's legend label: an item of the plot's own derived
    // repeat, inside the placed instance a person edits.
    let p = apply(&mut store, Actor::Model, json!([
        { "op": "place", "def": "std:plot", "in": a["$c"].to_string(), "id": "$p", "props": { "name": "bode", "x": 40, "y": 40, "w": 420, "h": 240,
          "data": { "bind": "record(x: series(0, 1, 2), y: series(0, 1, 4))" }, "xKey": "x", "columns": { "bind": "list('y')" } } },
    ]))["$p"];
    crate::kernels::settle(&mut store);
    let doc = store.tree();
    let label = doc.descendants(p).into_iter().find(|&n| n.is_expanded() && n.repeat_item().is_some() && !n.is_item_scope()).expect("a drawn copy inside the plot");
    let owners = serde_json::to_value(&read(&store, label).unwrap().nodes[0].owners).unwrap();
    let chain = owners.as_array().unwrap();
    assert!(chain.len() >= 2, "{owners}");
    assert_eq!(chain[0]["kind"], "item");
    assert_eq!(chain[0]["derived"], true, "the plot's own repeat is derived: {owners}");
    let last = chain.last().unwrap();
    assert_eq!((last["kind"].as_str(), last["of"].as_str(), last["derived"].as_bool(), last["def"].as_str()), (Some("part"), Some(p.to_string().as_str()), Some(false), Some("std:plot")), "{owners}");
}

#[test]
fn a_scene_with_two_model_dependencies_has_no_single_edit_owner() {
    let mut store = Store::new();
    let a = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "C", "dims": "2d" } },
        { "op": "create", "type": "code_model", "in": "$c", "id": "$a", "props": { "name": "a", "model": "code:js", "source": "run()" } },
        { "op": "create", "type": "code_model", "in": "$c", "id": "$b", "props": { "name": "b", "model": "code:js", "source": "run()" } },
        { "op": "create", "type": "group", "in": "$c", "id": "$g", "props": { "name": "mixed", "repeat.each": { "bind": "get($a, 'scene', get($b, 'scene', list()))" } } }
    ]));
    assert_eq!(iron_document::handle::scene_model_of(store.tree(), store.reactive(), a["$g"]), None);
    let group_dto = &store.agent_tree(&TreeQuery { scope: Some(a["$g"].to_string()), depth: Some(0), ..Default::default() }).unwrap().nodes[0];
    assert_eq!(group_dto.scene_of, None);
    let mut expected_models = vec![a["$a"].to_string(), a["$b"].to_string()];
    expected_models.sort();
    let mut got_models = group_dto.scene_models.clone();
    got_models.sort();
    assert_eq!(got_models, expected_models);
}

/// 5B-3 & 5C-6: Unicode and punctuation keys survive explain (owners), deletion
/// (repeat.omit + missing reason), and undo.
#[test]
fn unicode_and_punctuation_keys_survive_owners_delete_missing_and_undo() {
    let mut store = Store::new();
    let a = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "C", "dims": "2d" } },
        { "op": "create", "type": "code_model", "in": "$c", "id": "$m", "props": { "name": "uni", "model": "code:js", "source": "run()", "debounce": 0 } },
        { "op": "create", "type": "group", "in": "$c", "id": "$s", "props": { "name": "uni scene", "repeat.each": { "bind": "get($m, 'scene', list())" }, "repeat.max": 50 },
          "children": [{ "type": "path", "id": "$shape", "props": { "name": "shape", "d": { "bind": "$s.repeat.item.d" } } }] },
        { "op": "create", "type": "group", "in": "$c", "id": "$rep", "props": { "name": "labels", "repeat.each": { "bind": "list('café:a/b', 'π/2')" }, "repeat.max": 10 },
          "children": [{ "type": "rect", "id": "$cell", "props": { "name": "cell", "w": 10, "h": 10 } }] },
    ]));
    let (m, s, shape, rep, cell) = (a["$m"], a["$s"], a["$shape"], a["$rep"], a["$cell"]);
    let due = store.advance_queries(0.0);
    // Simulate scene.ts emitting a sanitized ASCII `id` alongside the original Unicode/punctuation `key`.
    let scene = json!({ "data": {}, "scene": [
        { "id": "1_abc", "key": "α/1", "d": "M 0 0 L 1 0" },
        { "id": "ob_2", "key": "o'brien:2", "d": "M 0 0 L 1 0" },
    ]});
    assert!(store.resolve_query(m, due[0].seq, Ok(query::from_plain(&scene))));
    store.advance_queries(0.1);

    let read = |st: &Store, id: NodeId| st.agent_tree(&TreeQuery { scope: Some(id.to_string()), depth: Some(0), include_derived: true, ..Default::default() });
    let alpha_copy = NodeId::item(s, "1_abc", shape).unwrap();
    let quote_copy = NodeId::item(s, "ob_2", shape).unwrap();
    assert_eq!(serde_json::to_value(&read(&store, alpha_copy).unwrap().nodes[0].owners).unwrap()[0]["key"], "α/1");
    assert_eq!(serde_json::to_value(&read(&store, quote_copy).unwrap().nodes[0].owners).unwrap()[0]["key"], "o'brien:2");

    // Ordinary repeat over Unicode/punctuation strings preserves the original key and template.
    let cafe_step = id::item_key("café:a/b");
    let cafe_copy = NodeId::item(rep, &cafe_step, cell).unwrap();
    let cafe_owners = serde_json::to_value(&read(&store, cafe_copy).unwrap().nodes[0].owners).unwrap();
    assert_eq!(cafe_owners[0]["key"], "café:a/b");
    assert_eq!(cafe_owners[0]["template"], cell.to_string());

    // Delete both copies: both are omitted and missing() preserves the original Unicode keys.
    apply(&mut store, Actor::Human, json!([
        { "op": "delete", "id": alpha_copy.to_string() },
        { "op": "delete", "id": cafe_copy.to_string() },
    ]));
    assert!(!store.tree().is_live(alpha_copy));
    assert!(!store.tree().is_live(cafe_copy));
    let alpha_gone = read(&store, alpha_copy).unwrap_err();
    assert!(alpha_gone.contains("item key 'α/1'") && alpha_gone.contains("omitted"), "{alpha_gone}");
    let cafe_gone = read(&store, cafe_copy).unwrap_err();
    assert!(cafe_gone.contains("item key 'café:a/b'") && cafe_gone.contains("omitted"), "{cafe_gone}");

    // Undo restores both copies with their original keys intact.
    store.undo(1).unwrap().unwrap();
    assert!(store.tree().is_live(alpha_copy));
    assert!(store.tree().is_live(cafe_copy));
    assert_eq!(serde_json::to_value(&read(&store, alpha_copy).unwrap().nodes[0].owners).unwrap()[0]["key"], "α/1");
    assert_eq!(serde_json::to_value(&read(&store, cafe_copy).unwrap().nodes[0].owners).unwrap()[0]["key"], "café:a/b");
}

/// 5B-4, 5B-5, 5B-6, 5B-9: provenance (source/computed/instance/time), slider
/// unit 10 and quantity units, multi-figure shared entities, and transitive
/// multi-model dependencies.
#[test]
fn model_inputs_cover_provenance_slider_units_multiple_figures_and_all_dependencies() {
    let mut store = Store::new();
    let a = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "C", "dims": "2d" } },
        { "op": "create", "type": "let", "in": "$c", "id": "$p", "props": { "name": "p", "value": 2 } },
        { "op": "create", "type": "let", "in": "$c", "id": "$aff", "props": { "name": "aff", "value": { "bind": "2 * $p + 5" } } },
        // Unstepped accumulate and placed std:clock must both classify as time-driven.
        { "op": "create", "type": "accumulate", "in": "$c", "id": "$t", "props": { "name": "raw_clock", "next": { "bind": "$t + $t.accumulate.dt" } } },
        { "op": "place", "def": "std:clock", "in": "$c", "id": "$clk", "props": { "name": "clk", "playing": true } },
        // Slider with unit = 10 (5B-5) and slider with physical unit = 10 mW.
        { "op": "place", "def": "std:slider", "in": "$c", "id": "$s10", "props": { "name": "gap10", "level": 3, "min": 0, "max": 10, "unit": 10 } },
        { "op": "place", "def": "std:slider", "in": "$c", "id": "$smw", "props": { "name": "beam", "level": 3, "min": 0, "max": 10, "unit": "10 mW" } },
        // Shared slider with TWO figures (5B-6): create two sliders, then link them to one entity.
        { "op": "place", "def": "std:slider", "in": "$c", "id": "$f1", "props": { "name": "shared1", "level": 4, "min": 0, "max": 10, "unit": 10 } },
        { "op": "place", "def": "std:slider", "in": "$c", "id": "$f2", "props": { "name": "shared2", "level": 4, "min": 0, "max": 10, "unit": 10 } },
        // Two upstream models read directly and through lets (5B-9).
        { "op": "create", "type": "code_model", "in": "$c", "id": "$m1", "props": { "name": "m1", "model": "code:js", "source": "run()", "debounce": 0 } },
        { "op": "create", "type": "code_model", "in": "$c", "id": "$m2", "props": { "name": "m2", "model": "code:js", "source": "run()", "debounce": 0 } },
        { "op": "create", "type": "let", "in": "$c", "id": "$l1", "props": { "name": "l1", "value": { "bind": "get($m1.query.value, 'data', 0)" } } },
        { "op": "create", "type": "let", "in": "$c", "id": "$l2", "props": { "name": "l2", "value": { "bind": "get($m2.query.value, 'data', 0)" } } },
    ]));
    let f1_ent = expand::use_entity(store.tree(), a["$f1"]).unwrap();
    let f2_ent = expand::use_entity(store.tree(), a["$f2"]).unwrap();
    // Point $f2's Figures relation to $f1's entity so one entity has two live figures.
    let old_rel = store.tree().relations_from(a["$f2"]).find(|r| r.rel == RelKind::Figures).unwrap().id;
    let new_rel = store.authored().next_relation_id();
    store.apply(tx(Actor::Model, vec![
        Op::Unlink { id: old_rel },
        Op::Link { rel: Relation { id: new_rel, from: a["$f2"], to: f1_ent, rel: RelKind::Figures, data: Default::default() } },
        Op::Delete { id: f2_ent },
    ])).unwrap();
    // Check instance provenance independently of any standard component's internals.
    let local = apply(&mut store, Actor::Model, json!([
        {"op":"create","type":"library","id":"$lib","props":{"name":"test"}},
        {"op":"create","type":"definition","in":"$lib","id":"$def","props":{"name":"Local"},"children":[
            {"type":"let","id":"$state","props":{"name":"state","value":2}},
            {"type":"template","props":{"notation":"free"},"children":[
                {"type":"code_model","props":{"name":"kernel","model":"code:js","source":"run()","input":{"bind":"record(local: $state)"}}}
            ]}
        ]},
        {"op":"place","def":"$def","in":a["$c"].to_string(),"id":"$placed","props":{"name":"local"}}
    ]));
    let placed = local["$placed"];
    let kernel = store.tree().descendants(placed).into_iter()
        .find(|n| store.tree().get::<facet::Query>(*n).is_some()).unwrap();
    let m = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "code_model", "in": a["$c"].to_string(), "id": "$m", "props": { "name": "consumer", "model": "code:js", "source": "run()", "debounce": 0,
          "input": { "bind": format!(
            "record(aff: {}.let.value, raw_t: {}.accumulate.value, clk_t: {}.seconds, gap10: {}.value, beam: {}.value, shared: {}.value, both: get({}.query.value, 'data', 0) + get({}.query.value, 'data', 0) + {}.let.value, indirect: {}.let.value + {}.let.value)",
            a["$aff"], a["$t"], a["$clk"], a["$s10"], a["$smw"], a["$f1"], a["$m1"], a["$m2"], a["$p"], a["$l1"], a["$l2"]
          ) } } },
    ]))["$m"];

    // Note: advance_steps NOT called yet — raw_t and clk_t must STILL be time-driven!
    let t_ans = store.agent_tree(&TreeQuery { scope: Some(m.to_string()), depth: Some(0), ..Default::default() }).unwrap();
    let inputs = serde_json::to_value(&t_ans.nodes[0].inputs).unwrap();
    let by_name = |name: &str| inputs.as_array().unwrap().iter().find(|i| i["name"] == name).unwrap().clone();

    // Affine linear let: scale 2, offset 5
    let aff = by_name("aff");
    assert_eq!(aff["kind"], "source");
    assert_eq!(aff["source"]["scale"], json!(2.0));
    assert_eq!(aff["source"]["offset"], json!(5.0));

    // Time-driven: both raw accumulate and std:clock port (even before advance_steps)
    assert_eq!(by_name("raw_t")["kind"], "time");
    assert!(by_name("raw_t").get("source").is_none());
    let clk_t = by_name("clk_t");
    assert_eq!(clk_t["kind"], "time");
    assert!(clk_t.get("source").is_none());
    assert!(clk_t["depends"].as_array().unwrap().iter().any(|d| d["leaf"] == "accumulate.value"), "{clk_t}");

    // 5B-5: slider with unit 10 -> scale 10.0 on args.level
    let gap10 = by_name("gap10");
    assert_eq!(gap10["kind"], "source");
    assert_eq!(gap10["source"]["leaf"], "args.level");
    assert_eq!(gap10["source"]["use"], a["$s10"].to_string());
    assert_eq!(gap10["source"]["scale"], json!(10.0));
    assert!(gap10["source"].get("offset").is_none());

    // 5B-5: slider with physical unit 10 mW -> scale 0.01, unit "10 mW", inputUnit "W"
    let beam = by_name("beam");
    assert_eq!(beam["kind"], "source");
    assert_eq!(beam["source"]["scale"], json!(0.01));
    assert_eq!(beam["source"]["unit"], "10 mW");
    assert_eq!(beam["source"]["inputUnit"], "W");

    // 5B-6: shared slider with two figures -> NO `use`, BOTH figures in `uses`
    let shared = by_name("shared");
    assert_eq!(shared["kind"], "source");
    assert!(shared["source"].get("use").is_none(), "must not pick arbitrary first figure: {shared}");
    let mut expected_uses = vec![a["$f1"].to_string(), a["$f2"].to_string()];
    expected_uses.sort();
    assert_eq!(shared["source"]["uses"], json!(expected_uses));
    assert_eq!(shared["source"]["scale"], json!(10.0));

    // 5B-4: distinguish instance-owned inputs from computed.
    let k_ans = store.agent_tree(&TreeQuery { scope: Some(kernel.to_string()), depth: Some(0), include_derived: true, ..Default::default() }).unwrap();
    let k_inputs = serde_json::to_value(&k_ans.nodes[0].inputs).unwrap();
    let state = k_inputs.as_array().unwrap().iter().find(|i| i["name"] == "local").unwrap();
    assert_eq!(state["kind"], "instance", "{state}");
    assert!(state.get("source").is_none());
    assert_eq!(state["owner"]["def"], local["$def"].to_string(), "{state}");
    assert_eq!(state["owner"]["use"], placed.to_string(), "{state}");

    // 5B-9: all dependencies preserved directly and through intermediate lets
    let both = by_name("both");
    assert_eq!(both["kind"], "computed");
    let both_ids: Vec<&str> = both["reads"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert!(both_ids.contains(&a["$m1"].to_string().as_str()) && both_ids.contains(&a["$m2"].to_string().as_str()) && both_ids.contains(&a["$p"].to_string().as_str()), "{both}");

    let indirect = by_name("indirect");
    assert_eq!(indirect["kind"], "computed");
    let dep_ids: Vec<&str> = indirect["depends"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert!(dep_ids.contains(&a["$m1"].to_string().as_str()) && dep_ids.contains(&a["$m2"].to_string().as_str()), "{indirect}");
}

/// 5B-7, 5B-8 & 5C-6: derived kernels identify placed instances, ordinary
/// repeats identify their template, and missing nodes explain deletion/omission.
#[test]
fn derived_kernels_ordinary_repeats_and_missing_node_reasons() {
    let mut store = Store::new();
    let a = apply(&mut store, Actor::Model, json!([
        { "op": "create", "type": "composition", "id": "$c", "props": { "name": "C", "dims": "2d" } },
        { "op": "place", "def": "std:plot", "in": "$c", "id": "$p", "props": {
            "name": "bode", "x": 40, "y": 40, "w": 420, "h": 240,
            "data": { "bind": "record(x: series(0, 1, 2), y: series(0, 1, 4))" },
            "xKey": "x", "columns": { "bind": "list('y')" },
        } },
        { "op": "create", "type": "group", "in": "$c", "id": "$g", "props": { "name": "row", "repeat.count": 3 },
          "children": [{ "type": "rect", "id": "$cell", "props": { "name": "cell", "w": 10, "h": 10, "x": { "bind": "$g.repeat.index * 20" } } }] },
        { "op": "create", "type": "rect", "in": "$c", "id": "$victim", "props": { "name": "victim", "w": 10, "h": 10 } },
    ]));
    // 5B-7: placed plot's derived kernel identifies placed std:plot $p.
    let kernel = store.tree().descendants(a["$p"]).into_iter()
        .find(|n| n.is_expanded() && store.tree().ty_of(*n).is_some_and(|t| t.name() == "code_model"))
        .expect("plot kernel");
    let k_dto = &store.agent_tree(&TreeQuery { scope: Some(kernel.to_string()), depth: Some(0), include_derived: true, ..Default::default() }).unwrap().nodes[0];
    let k_owners = serde_json::to_value(&k_dto.owners).unwrap();
    assert_eq!(k_owners[0]["kind"], "part");
    assert_eq!(k_owners[0]["of"], a["$p"].to_string());
    assert_eq!(k_owners[0]["derived"], false);
    assert_eq!(k_owners[0]["def"], "std:plot");

    // 5B-8: ordinary repeat copy carries its editable template id; item scope does not.
    let item0 = NodeId::item_scope(a["$g"], "0").unwrap();
    let copy0 = NodeId::item(a["$g"], "0", a["$cell"]).unwrap();
    let copy_dto = &store.agent_tree(&TreeQuery { scope: Some(copy0.to_string()), depth: Some(0), include_derived: true, ..Default::default() }).unwrap().nodes[0];
    let copy_owners = serde_json::to_value(&copy_dto.owners).unwrap();
    assert_eq!(copy_owners[0]["kind"], "item");
    assert_eq!(copy_owners[0]["of"], a["$g"].to_string());
    assert_eq!(copy_owners[0]["template"], a["$cell"].to_string());
    assert!(copy_owners[0].get("model").is_none());
    let scope_dto = &store.agent_tree(&TreeQuery { scope: Some(item0.to_string()), depth: Some(0), include_derived: true, ..Default::default() }).unwrap().nodes[0];
    assert!(serde_json::to_value(&scope_dto.owners).unwrap()[0].get("template").is_none());

    // Editing the template updates all copies; setting a constant on one copy overrides only that copy.
    apply(&mut store, Actor::Model, json!([{ "op": "set", "id": copy0.to_string(), "props": { "y": 15 } }]));
    let copy1 = NodeId::item(a["$g"], "1", a["$cell"]).unwrap();
    assert_eq!(store.resolved(copy0, "transform2d.y".parse().unwrap()).and_then(|v| v.as_f64()), Some(15.0));
    assert_eq!(store.resolved(copy1, "transform2d.y".parse().unwrap()).and_then(|v| v.as_f64()), Some(0.0));

    // 5C-6: deleting an authored node produces a tombstone deletion reason; deleting a repeat owner explains owner deletion.
    apply(&mut store, Actor::Model, json!([
        { "op": "delete", "id": a["$victim"].to_string() },
        { "op": "delete", "id": a["$g"].to_string() },
    ]));
    let victim_err = store.agent_tree(&TreeQuery { scope: Some(a["$victim"].to_string()), depth: Some(0), ..Default::default() }).unwrap_err();
    assert!(victim_err.contains("was deleted at version"), "{victim_err}");
    let orphan_err = store.agent_tree(&TreeQuery { scope: Some(copy0.to_string()), depth: Some(0), ..Default::default() }).unwrap_err();
    assert!(orphan_err.contains("was deleted at version"), "{orphan_err}");
}

#[test]
fn shared_model_bindings_do_not_expand_exponentially() {
    let mut store = Store::new();
    let mut intents = vec![
        json!({"op":"create","type":"composition","id":"$c","props":{"name":"Main","dims":"2d"}}),
        json!({"op":"create","type":"let","id":"$v0","in":"$c","props":{"name":"base","value":1}}),
    ];
    for i in 1..=30 {
        let prev = format!("$v{}", i - 1);
        intents.push(json!({"op":"create","type":"let","id":format!("$v{i}"),"in":"$c",
            "props":{"name":format!("v{i}"),"value":{"bind":format!("{prev} + {prev}")}}}));
    }
    intents.push(json!({"op":"create","type":"code_model","id":"$m","in":"$c",
        "props":{"name":"consumer","model":"code:js","source":"run()","input":{"bind":"record(direct: $v30, computed: $v30 + 1)"}}}));
    let ids = apply(&mut store, Actor::Model, json!(intents));
    let answer = store.agent_find(&FindQuery { ty: Some("code_model".into()), ..Default::default() }).unwrap();
    let inputs = answer.nodes[0].inputs.as_ref().unwrap();
    let source = inputs[0].source.as_ref().unwrap();
    assert_eq!(source.id, ids["$v0"].to_string());
    assert_eq!(source.scale, Some(1073741824.0));
    assert!(inputs[1].source.is_none());
    assert_eq!(inputs[1].depends.len(), 1);
    assert_eq!(inputs[1].depends[0].id, source.id);
}

#[test]
fn missing_repeat_records_use_their_actual_index() {
    let mut store = Store::new();
    let ids = apply(&mut store, Actor::Model, json!([
        {"op":"create","type":"composition","id":"$c","props":{"name":"Main","dims":"2d"}},
        {"op":"create","type":"group","id":"$g","in":"$c","props":{"name":"rows",
            "repeat.each":{"bind":"list(record(key: 'alpha'), record(key: 'beta'))"},
            "repeat.omit":{"bind":"list('1')"}}}
    ]));
    for (step, key) in [("1", "beta"), ("99", "99")] {
        let id = NodeId::item_scope(ids["$g"], step).unwrap();
        let reason = store.agent_tree(&TreeQuery { scope: Some(id.to_string()), ..Default::default() }).unwrap_err();
        assert!(reason.contains(&format!("item key '{key}'")), "{reason}");
    }
}

#[test]
fn mixed_inventory_reads_a_binding_without_resolving_its_payload() {
    let (store, a) = desk();
    let request: FindQuery = serde_json::from_value(json!({
        "type": "rect", "leaves": ["size.w", "size.h"], "authoredFields": ["size.h"]
    })).unwrap();
    let result = store.agent_find(&request).unwrap();
    let row = &result.nodes[0].leaves;
    assert_eq!(row["size.h"].authored, json!({"bind": format!("{}.let.value * 10", a["$k"])}));
    assert_eq!(row["size.h"].resolved, json!(null));
    assert_eq!(row["size.w"].resolved, json!(30.0));
}
