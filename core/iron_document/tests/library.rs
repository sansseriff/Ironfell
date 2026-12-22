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
    assert!(plot.contains("// --- source (plot.component.js) ---") && plot.contains("// --- kernel (plot.js) ---"), "returns source: {plot}");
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
    // Overrides a drag wrote are a record formula: the reset replaces it too.
    apply(&mut store, json!([{ "op": "set", "id": a2["$ov"].to_string(), "props": { "value": "{= record(G1: record(dy: 0.4))}" } }]));
    store.fire_at(a2["$r"], "click", Actor::Human, 0).unwrap().expect("the press writes");
    assert_eq!(num(&store, a2["$ov"], "let.value"), Value::Str("{}".into()), "a bound record is reset");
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

/// Idempotent creation (bitter-lesson `BL-5`): a script run twice updates
/// what it made the first time instead of stacking copies, and its later
/// intents read the nodes it found.
/// Creation is write-once (bitter-lesson `BL-13`): a rerun of an old
/// script is refused with the ids it would have collided with, so it can
/// neither stack copies nor undo what the person changed since.
#[test]
fn a_script_run_twice_is_refused_with_the_ids_to_patch() {
    let (mut store, c) = page();
    let script = |n: i32, label: &str| json!([
        { "op": "create", "type": "let", "in": c.to_string(), "id": "$n", "props": { "name": "n", "value": n } },
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$col", "props": { "name": "column", "layout.mode": "stack_y" } },
        { "op": "place", "def": "std:button", "in": "$col", "id": "$b", "props": { "name": "go", "label": label, "target": { "bind": "$n.node" }, "verb": "step", "by": 1 } },
        { "op": "place", "def": "std:button", "in": c.to_string(), "id": "$b2", "props": { "name": "stop", "label": label } },
    ]);
    let first = apply(&mut store, script(2, "Next"));
    let count = |s: &Store| s.tree().children(c).iter().filter(|c| !c.is_expanded()).count();
    let before = count(&store);
    let Err(edit::Failure::Errors(es)) = edit::plan_intents(&store, &script(7, "More")) else { panic!("a rerun planned") };
    assert_eq!(es.iter().map(|e| e.op).collect::<Vec<_>>(), vec![Some(0), Some(1), Some(3)], "{es:?}");
    assert!(es[0].message.contains(&first["$n"].to_string()) && es[0].message.contains("patch"), "{}", es[0].message);
    assert_eq!(count(&store), before, "no copies");
    assert_eq!(num(&store, first["$n"], "let.value"), Value::Number(2.0), "nothing reverted");
    // Another name, or another type of the same name, is another node.
    let other = apply(&mut store, json!([
        { "op": "create", "type": "let", "in": c.to_string(), "id": "$o", "props": { "name": "other", "value": 1 } },
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$g", "props": { "name": "n" } },
    ]));
    assert_ne!(other["$o"], first["$n"]);
}

/// A placed part's inputs are set by name after placing it, as at the place
/// (bitter-lesson `BL-13`).
#[test]
fn a_placed_part_s_inputs_are_set_by_name() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "place", "def": "std:slider", "in": c.to_string(), "id": "$s", "props": { "name": "R", "level": 10, "min": 1, "max": 100, "unit": 1 } },
    ]));
    apply(&mut store, json!([{ "op": "set", "id": a["$s"].to_string(), "props": { "level": 47, "y": 30 } }]));
    let entity = expand::use_entity(store.tree(), a["$s"]).unwrap();
    assert_eq!(store.tree().leaf(entity, "args.level".parse().unwrap()).and_then(|s| s.constant()).cloned(), Some(Value::Number(47.0)));
    let Err(edit::Failure::Errors(es)) = edit::plan_intents(&store, &json!([{ "op": "set", "id": a["$s"].to_string(), "props": { "inputs.level": 3 } }])) else { panic!("planned") };
    assert!(es[0].message.contains("level: 3"), "says how: {}", es[0].message);
}

/// `std:readout` takes an explicit size when given (`BL-13`) and sizes to its
/// measured content inside a layout when omitted (`BL-17`).
#[test]
fn a_readout_takes_a_size() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "place", "def": "std:readout", "in": c.to_string(), "id": "$r", "props": { "name": "f", "w": 300, "label": "f3dB", "value": 3, "fontSize": 28 } },
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$col", "props": { "name": "col", "x": 0, "y": 100, "layout.mode": "stack_y", "layout.gap": 8 } },
        { "op": "place", "def": "std:readout", "in": "$col", "id": "$small", "props": { "name": "small", "value": 42 } },
        { "op": "place", "def": "std:readout", "in": "$col", "id": "$big", "props": { "name": "big", "label": "Cascade A -3 dB frequency (Hz)", "value": 309.2, "fontSize": 28, "reference": 1592 } },
    ]));
    crate::kernels::settle(&mut store);
    let errors: Vec<String> = store.reactive().errors.iter().map(|(l, m)| format!("{l}: {m}")).collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(num(&store, a["$r"], "size.w"), Value::Number(300.0));
    assert_eq!(num(&store, a["$r"], "size.h"), Value::Number(0.0));
    let (sw, sh) = (num(&store, a["$small"], "size.w").as_f64().unwrap(), num(&store, a["$small"], "size.h").as_f64().unwrap());
    let (bw, bh) = (num(&store, a["$big"], "size.w").as_f64().unwrap(), num(&store, a["$big"], "size.h").as_f64().unwrap());
    assert!(sw > 0.0 && sh > 0.0 && sh < 30.0, "compact body readout: {sw} x {sh}");
    assert!(bw > 160.0 && bh > sh + 30.0, "wide headline readout sizes to content: {bw} x {bh}");
}

/// `std:field` (bitter-lesson `BL-5`): its entry shows the value it is bound
/// to, and typing into it writes that source, one undo step, as a drag does.
#[test]
fn typing_into_a_field_writes_the_param_it_shows() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "let", "in": c.to_string(), "id": "$n", "props": { "name": "thickness", "value": 12 } },
        { "op": "create", "type": "let", "in": c.to_string(), "id": "$w", "props": { "name": "glass", "value": "N-BK7" } },
        { "op": "place", "def": "std:field", "in": c.to_string(), "id": "$f", "props": { "name": "t", "x": 0, "y": 0, "label": "thickness", "value": { "bind": "$n.let.value" } } },
        { "op": "place", "def": "std:field", "in": c.to_string(), "id": "$g", "props": { "name": "g", "x": 0, "y": 40, "value": { "bind": "$w.let.value" } } },
    ]));
    let errors: Vec<String> = store.reactive().errors.iter().map(|(l, m)| format!("{l}: {m}")).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let entry = |s: &Store, u: NodeId| s.tree().descendants(u).into_iter()
        .find(|&n| s.tree().get::<facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some("entry")).expect("an entry");
    let content: facet::LeafPath = "text.content".parse().unwrap();
    let e = entry(&store, a["$f"]);
    assert_eq!(store.resolved(e, content), Some(Value::Str("12".into())));
    assert!(!store.handle(e, content).is_locked(), "{:?}", store.handle(e, content));
    store.set_through_handle(e, content, Value::Str("4.5".into()), "type", Actor::Human, 0).unwrap();
    assert_eq!(num(&store, a["$n"], "let.value"), Value::Number(4.5));
    store.undo(0).expect("an undo").expect("it applies");
    assert_eq!(num(&store, a["$n"], "let.value"), Value::Number(12.0), "one undo step");
    // Text goes in as text.
    let g = entry(&store, a["$g"]);
    store.set_through_handle(g, content, Value::Str("N-SF11".into()), "type", Actor::Human, 0).unwrap();
    assert_eq!(num(&store, a["$w"], "let.value"), Value::Str("N-SF11".into()));
}

/// Code-model actions (bitter-lesson `BL-5`): a button calls one, the call
/// goes out with the model's input, and what the action sets is written to
/// the inputs' sources as one undo step.
#[test]
fn a_button_calls_a_code_model_action_whose_writes_are_one_undo_step() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "let", "in": c.to_string(), "id": "$t", "props": { "name": "T", "value": 2.5 } },
        { "op": "create", "type": "code_model", "in": c.to_string(), "id": "$m", "props": { "name": "sim", "model": "code:js", "initial": { "bind": "record(scene: list())" },
          "source": "defineModel({ state: () => ({}), actions: { quench() { return { set: { T: 1.5 } } } }, run(i) { return { data: { t: i.T } } } })",
          "input": { "bind": "record(T: $t.let.value)" } } },
        { "op": "place", "def": "std:button", "in": c.to_string(), "id": "$b", "props": { "name": "q", "x": 0, "y": 0, "label": "Quench", "model": { "bind": "$m.node" }, "action": "quench" } },
    ]));
    crate::kernels::settle(&mut store);
    let errors: Vec<String> = store.reactive().errors.iter().map(|(l, m)| format!("{l}: {m}")).collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert!(store.take_action_requests().is_empty());
    store.fire_at(a["$b"], "click", Actor::Human, 0).unwrap();
    let calls = store.take_action_requests();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let call = &calls[0];
    assert_eq!((call.node, call.action.as_ref().map(|x| (x.name.as_str(), x.preview))), (a["$m"], Some(("quench", false))));
    // The host's answer: what the action set, written through the input.
    assert!(store.resolve_query(call.node, call.seq, Ok(Value::record("record", Vec::<(&str, Value)>::new()))));
    store.apply_action_writes(a["$m"], &json!({ "T": 1.5 }), "quench", Actor::Human, 0).unwrap().expect("a write");
    assert_eq!(num(&store, a["$t"], "let.value"), Value::Number(1.5));
    store.undo(0).expect("an undo").expect("it applies");
    assert_eq!(num(&store, a["$t"], "let.value"), Value::Number(2.5), "one undo step");
    // An input no write reaches is refused, by name.
    let why = store.apply_action_writes(a["$m"], &json!({ "nope": 1 }), "quench", Actor::Human, 0).unwrap_err();
    assert!(why.contains("set nope"), "{why}");
}

/// Layout in code mode (bitter-lesson `BL-9`): a stack places what is put in
/// it, in order and `gap` apart; a part placed with a box (a plot) fills the
/// room a fixed width leaves, and redraws at that size.
#[test]
fn a_stack_lays_out_placed_parts_and_a_plot_fills_the_room_left() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$g", "props": { "name": "row", "x": 20, "y": 20, "layout.mode": "stack_x", "layout.gap": 16, "layout.sizing_w": "fixed", "w": 700 } },
        { "op": "place", "def": "std:plot", "in": "$g", "id": "$p", "props": { "name": "p", "x": 0, "y": 0, "w": 300, "h": 200, "layout_item.w": "fill" } },
        { "op": "place", "def": "std:button", "in": "$g", "id": "$b", "props": { "name": "b", "x": 0, "y": 0 } },
    ]));
    let (p, b) = (a["$p"], a["$b"]);
    let f = |v: Value| v.as_f64().unwrap();
    // The button hugs its label (CSS width: auto): "Button" and 14 px either side.
    let bw = f(num(&store, b, "size.w"));
    assert!((50.0..80.0).contains(&bw), "the button hugs its label: {bw}");
    let pw = f(num(&store, p, "size.w"));
    assert!((pw - (700.0 - 16.0 - bw)).abs() < 0.01, "700 less the gap and the button: {pw}");
    assert_eq!(num(&store, p, "transform2d.y"), Value::Number(0.0), "top-aligned");
    assert!((f(num(&store, b, "transform2d.x")) - (pw + 16.0)).abs() < 0.01, "then the button");
    let doc = store.tree();
    let frame = doc.descendants(p).into_iter().find(|&n| doc.get::<facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some("frame")).unwrap();
    assert!((f(num(&store, frame, "size.w")) - pw).abs() < 0.01, "the plot redraws at its new width");
}

/// The annotation parts (bitter-lesson `BL-9`) and the readout's headline:
/// each places without errors and draws what it says.
#[test]
fn annotation_parts_place_and_draw() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$col", "props": { "name": "col", "x": 40, "y": 40, "layout.mode": "stack_y", "layout.gap": 16 } },
        { "op": "place", "def": "std:readout", "in": "$col", "id": "$r", "props": { "name": "r", "x": 0, "y": 0, "label": "Spread", "value": 12.5, "fontSize": 28, "reference": 20, "reference_label": "limit" } },
        { "op": "place", "def": "std:dimension", "in": "$col", "id": "$d", "props": { "name": "d", "x": 0, "y": 0, "w": 240, "value": { "bind": "3 mm" } } },
        { "op": "place", "def": "std:legend", "in": "$col", "id": "$l", "props": { "name": "l", "x": 0, "y": 0, "entries": { "bind": "list(record(label: 'measured', color: '#1c7ed6'), record(label: 'model', color: '#868e96', style: 'dashed'))" } } },
        { "op": "place", "def": "std:callout", "in": c.to_string(), "id": "$k", "props": { "name": "k", "x": 300, "y": 200, "text": "focus", "dx": -60 } },
    ]));
    let errs: Vec<String> = store.reactive().errors.iter().map(|(l, m)| format!("{l}: {m}")).collect();
    assert!(errs.is_empty(), "{errs:#?}");
    let doc = store.tree();
    let texts = |n: NodeId| -> Vec<String> {
        // A repeat's template stands in for its copies: not drawn.
        let template = |d: NodeId| doc.live(d).and_then(|x| x.parent).is_some_and(|p| doc.has(p, facet::FacetKind::Repeat));
        doc.descendants(n).into_iter().filter(|&d| doc.live(d).is_some_and(|x| x.ty.name() == "text") && !template(d)).filter_map(|d| store.resolved(d, "text.content".parse().unwrap()).and_then(|v| v.as_str().map(str::to_owned))).filter(|t| !t.is_empty()).collect()
    };
    assert_eq!(texts(a["$r"]), ["Spread", "12.5", "limit 20"]);
    assert_eq!(texts(a["$d"]), ["3 mm"]);
    assert_eq!(texts(a["$l"]), ["measured", "model"]);
    assert_eq!(texts(a["$k"]), ["focus"]);
}

/// Component slots (`BL-20`): authored children of a placed `use` project into
/// matching template slot groups (default and named), inheriting their transform
/// and Taffy layout, while `agent_tree` still reports them under the `use`.
#[test]
fn component_slots_project_authored_children_into_template_layout() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "library", "id": "$lib", "props": { "name": "library" } },
        { "op": "create", "type": "definition", "in": "$lib", "id": "$card", "props": { "name": "Card" }, "children": [
            { "type": "template", "id": "$t", "props": { "notation": "free" }, "children": [
                { "type": "group", "id": "$hdr", "props": { "name": "header", "x": 12, "y": 8, "slot.name": "header" } },
                { "type": "group", "id": "$body", "props": { "name": "body", "x": 12, "y": 40, "layout.mode": "stack_y", "layout.gap": 10, "slot.name": "default" } },
            ] },
        ] },
        { "op": "place", "def": "$card", "in": c.to_string(), "id": "$u", "props": { "name": "card", "x": 100, "y": 50 } },
        { "op": "create", "type": "rect", "in": "$u", "id": "$h", "props": { "name": "badge", "x": 0, "y": 0, "w": 80, "h": 20, "slot.name": "header" } },
        { "op": "create", "type": "rect", "in": "$u", "id": "$r1", "props": { "name": "first", "x": 0, "y": 0, "w": 60, "h": 30 } },
        { "op": "create", "type": "rect", "in": "$u", "id": "$r2", "props": { "name": "second", "x": 0, "y": 0, "w": 60, "h": 25 } },
    ]));
    let (u, h, r1, r2) = (a["$u"], a["$h"], a["$r1"], a["$r2"]);
    let read = |l: Leaf| store.resolved(l.node, l.path);
    // Projected into header (100+12, 50+8) and body stack (100+12, 50+40 + 0 / + 30 + 10).
    let at = |n: NodeId| geom::world_affine(store.tree(), &read, n).apply([0.0, 0.0]);
    assert_eq!(at(h), [112.0, 58.0]);
    assert_eq!(at(r1), [112.0, 90.0]);
    assert_eq!(at(r2), [112.0, 130.0]);
    // Authored agent_tree still reports children directly under the placed use.
    let tree = store.agent_tree(&agent_api::TreeQuery { scope: Some(u.to_string()), depth: Some(1), ..Default::default() }).unwrap();
    assert_eq!(tree.nodes[0].child_count, 3);
    assert_eq!(tree.nodes[1].parent.as_deref(), Some(u.to_string().as_str()));
    // Moving `r2` into the `header` slot updates its world position reactively.
    apply(&mut store, json!([{ "op": "set", "id": r2.to_string(), "props": { "slot.name": "header" } }]));
    assert_eq!(geom::world_affine(store.tree(), &|l: Leaf| store.resolved(l.node, l.path), r2).apply([0.0, 0.0]), [112.0, 58.0]);
}

/// Task 5 pattern (`BL-20`): `Stage` (with a JS kernel) and `Cascade` (composing
/// two stages) defined once, placed twice, with one stage's input port overridden
/// in the second cascade only; undo restores parity.
#[test]
fn cascade_of_stages_defined_once_and_overridden_per_instance() {
    let (mut store, c) = page();
    let stage_js = "function run({ R, C }) { return { data: { fc: 1 / (2 * Math.PI * R * C) }, scene: [] }; }";
    let sum_js = "function run({ a, b }) { return { data: { total: a + b }, scene: [] }; }";
    let a = apply(&mut store, json!([
        { "op": "create", "type": "library", "id": "$lib", "props": { "name": "library" } },
        { "op": "create", "type": "definition", "in": "$lib", "id": "$Stage", "props": { "name": "Stage" }, "children": [
            { "type": "port_spec", "id": "$R", "props": { "name": "R", "kind": "value", "dir": "in", "datatype": "number", "signal": 1000 } },
            { "type": "port_spec", "id": "$C", "props": { "name": "C", "kind": "value", "dir": "in", "datatype": "number", "signal": 1e-6 } },
            { "type": "code_model", "id": "$sk", "props": { "name": "kernel", "model": "code:js", "debounce": 0, "source": stage_js, "initial": { "bind": "record(data: record())" }, "input": { "bind": "record(R: $R, C: $C)" } } },
            { "type": "port_spec", "id": "$fc", "props": { "name": "fc", "kind": "value", "dir": "out", "datatype": "number", "signal": { "bind": "get(get($sk, 'data', record()), 'fc', 0)" } } },
            { "type": "template", "props": { "notation": "free" }, "children": [{ "type": "rect", "props": { "name": "box", "x": 0, "y": 0, "w": 80, "h": 40 } }] },
        ] },
        { "op": "create", "type": "definition", "in": "$lib", "id": "$Cascade", "props": { "name": "Cascade" }, "children": [
            { "type": "port_spec", "id": "$cR", "props": { "name": "R", "kind": "value", "dir": "in", "datatype": "number", "signal": 1000 } },
            { "type": "entity", "id": "$s1", "props": { "name": "s1", "instance.def": "$Stage", "instance.mode": "linked", "args.R": { "bind": "$cR" }, "args.C": 1e-6 } },
            { "type": "entity", "id": "$s2", "props": { "name": "s2", "instance.def": "$Stage", "instance.mode": "linked", "args.R": { "bind": "$cR" }, "args.C": 1e-6 } },
            { "type": "code_model", "id": "$ck", "props": { "name": "sum", "model": "code:js", "debounce": 0, "source": sum_js, "initial": { "bind": "record(data: record())" }, "input": { "bind": "record(a: $s1/$fc.port.signal, b: $s2/$fc.port.signal)" } } },
            { "type": "port_spec", "id": "$tot", "props": { "name": "total", "kind": "value", "dir": "out", "datatype": "number", "signal": { "bind": "get(get($ck, 'data', record()), 'total', 0)" } } },
            { "type": "template", "props": { "notation": "free" }, "children": [
                { "type": "use", "id": "$u1", "props": { "name": "s1", "notation": "free", "x": 0, "y": 0 } },
                { "type": "use", "id": "$u2", "props": { "name": "s2", "notation": "free", "x": 90, "y": 0 } },
            ] },
        ] },
        { "op": "link", "from": "$u1", "to": "$s1", "rel": "figures" },
        { "op": "link", "from": "$u2", "to": "$s2", "rel": "figures" },
        { "op": "place", "def": "Cascade", "in": c.to_string(), "id": "$casA", "props": { "name": "Cascade A", "x": 0, "y": 0, "R": 1000 } },
        { "op": "place", "def": "Cascade", "in": c.to_string(), "id": "$casB", "props": { "name": "Cascade B", "x": 0, "y": 80, "R": 1000 } },
        { "op": "override", "of": "$casB", "part": "s2", "props": { "R": 2000 } },
    ]));
    crate::kernels::settle(&mut store);
    let out_of = |store: &Store, u: NodeId| {
        let e = expand::use_entity(store.tree(), u).unwrap();
        let port = NodeId::expanded(e, a["$tot"]).unwrap();
        store.resolved(port, "port.signal".parse().unwrap()).and_then(|v| v.as_f64()).unwrap()
    };
    let fc1 = 1.0 / (2.0 * std::f64::consts::PI * 1000.0 * 1e-6);
    assert!((out_of(&store, a["$casA"]) - 2.0 * fc1).abs() < 1e-6, "Cascade A: two 1 kΩ stages");
    assert!((out_of(&store, a["$casB"]) - 1.5 * fc1).abs() < 1e-6, "Cascade B: s2 overridden to 2 kΩ");
    // Updating the override in a separate transaction and undoing it restores 1.5 * fc1.
    apply(&mut store, json!([{ "op": "override", "of": a["$casB"].to_string(), "part": "s2", "props": { "R": 4000 } }]));
    crate::kernels::settle(&mut store);
    assert!((out_of(&store, a["$casB"]) - 1.25 * fc1).abs() < 1e-6);
    let _ = store.undo(0).unwrap();
    crate::kernels::settle(&mut store);
    assert!((out_of(&store, a["$casB"]) - 1.5 * fc1).abs() < 1e-6);
}

/// `tx.fork` (`BL-21`): copies a placed part's definition into the document
/// library under a new name, rebinds the instance while preserving ports,
/// overrides, and undo, and `describe` returns the forked part's source.
#[test]
fn fork_copies_a_part_and_keeps_ports_overrides_and_undo() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "place", "def": "std:readout", "in": c.to_string(), "id": "$r", "props": { "name": "r", "x": 10, "y": 20, "label": "Gain", "value": 42, "fontSize": 24 } },
    ]));
    let u = a["$r"];
    let entity = expand::use_entity(store.tree(), u).unwrap();
    let orig_def = expand::linked_definition(store.tree(), entity).unwrap();
    // Override the label's colour on the placed instance before forking.
    apply(&mut store, json!([{ "op": "override", "of": u.to_string(), "part": "label", "props": { "fill.color": "#e8590c" } }]));
    let f = apply(&mut store, json!([{ "op": "fork", "of": u.to_string(), "name": "GainCard", "id": "$def" }]));
    let forked = f["$def"];
    assert_ne!(forked, orig_def);
    assert_eq!(expand::linked_definition(store.tree(), entity), Some(forked));
    // Ports and remapped override survive the fork.
    assert_eq!(store.resolved(entity, "args.value".parse().unwrap()), Some(Value::Number(42.0)));
    let desc = library::describe(&store, "GainCard").unwrap();
    assert!(desc.contains("GainCardInputs") && !desc.contains("<definition"), "{desc}");
    let parts: Vec<serde_json::Value> = desc.split_once("// --- authored parts ---\n").unwrap().1.lines()
        .map(|line| serde_json::from_str(line).unwrap()).collect();
    assert!(parts.iter().any(|p| p["type"] == "text" && p["props"]["text.content"]["bind"].is_string()));
    // Undo restores the original std:readout definition.
    let _ = store.undo(0).unwrap();
    assert_eq!(expand::linked_definition(store.tree(), entity), Some(orig_def));
}

#[test]
fn standard_javascript_definitions_round_trip_as_authored_data() {
    for entry in standard::ENTRIES {
        let (store, def) = standard::scratch_definition(entry.key).unwrap();
        let saved = store.save();
        let restored = Store::load(&saved).unwrap();
        assert_eq!(standard::find(restored.tree(), entry.key), Some(def));
        let description = library::describe(&restored, &format!("std:{}",entry.key)).unwrap();
        assert!(description.contains(&format!("{}.component.js",entry.key)));
        assert!(!description.contains("<definition "));
        for id in restored.tree().descendants(def) {
            if let Some(q) = restored.tree().get::<facet::Query>(id) {
                let source = q.source.constant().and_then(|s|s.as_str()).unwrap();
                assert!(!source.starts_with("kernel:"));
                assert!(description.contains(source));
            }
        }
    }
}
