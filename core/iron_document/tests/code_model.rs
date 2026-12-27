//! Code models (plans/specs/code-model-experiment.md): a query whose Model
//! is a program the host runs, its scene drawn by a repeat group reading its
//! value, and a scene item's drag written into an overrides record.

use crate::told::{answer, told};
use iron_document::*;

fn edit(store: &mut Store, xml: &str) -> Result<(), String> {
    let (tx, _) = iron_document::edit::transaction(store, xml, "test", Actor::Human)?;
    store.apply(tx).map(|_| ()).map_err(|e| e.iter().map(|x| x.message.clone()).collect::<Vec<_>>().join("; "))
}

fn named(store: &Store, name: &str) -> NodeId {
    let v = store.view(&ViewQuery { connections: Vec::new(), relation: ViewRelation::Tree, scope: None, fidelity: Fidelity::Full, depth: None, expand: vec![], omit_defaults: false }).unwrap();
    let at = v.find(&format!("name=\"{name}\"")).unwrap_or_else(|| panic!("no {name} in {v}"));
    let open = v[..at].rfind('<').unwrap();
    v[open..at][v[open..at].find("id=\"").unwrap() + 4..].split('"').next().unwrap().parse().unwrap()
}

fn path(p: &str) -> LeafPath {
    p.parse().unwrap()
}

/// The structure the agent SDK's `createCodeModel` writes (src-ui/model/code-tools.ts).
const SCENE: &str = r##"<edit>
  <composition id="$c" name="C" dims="2d"/>
  <let in="$c" id="$p" name="pitch" value="1.3"/>
  <let in="$c" id="$ov" name="overrides" value="0"/>
  <code_model in="$c" id="$m" name="solver" model="code:js" source="run()" debounce="0" input="{= record(pitch: $p, overrides: $ov)}"/>
  <group in="$c" id="$s" name="solver scene" repeat.each="{= get($m, 'scene', list())}" repeat.max="5000" affords.style="select: through">
    <path name="shape" d="{= $s.repeat.item.d}" x="{= $s.repeat.item.x}" y="{= $s.repeat.item.y}" fill.color="{= $s.repeat.item.fill}" stroke.color="{= $s.repeat.item.stroke}" stroke.width="{= $s.repeat.item.sw}"/>
  </group>
</edit>"##;

#[test]
fn a_code_model_asks_its_host_with_its_source_and_draws_its_scene() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    let s = named(&store, "solver scene");
    let ov = named(&store, "overrides");
    // Nothing reads the code model's value but the scene: it asks anyway.
    let due = told(&mut store, 0.0);
    assert_eq!(due.len(), 1, "a code model is always wanted");
    assert_eq!(due[0].source.as_deref(), Some("run()"));
    assert_eq!(due[0].input["pitch"], serde_json::json!(1.3));
    let says = serde_json::json!({ "data": { "min": 0.1 }, "scene": [
        { "id": "a", "kind": "path", "x": 10.0, "y": 20.0, "d": "M -5 0 A 5 5 0 1 0 5 0 A 5 5 0 1 0 -5 0 Z", "fill": "#ff0000", "stroke": "#00000000", "sw": 1.0,
          "drag": { "input": "overrides", "key": "a", "fy": "y", "vy": 2.0, "scale": 0.1, "snapy": [3.0] } },
        { "id": "b", "kind": "path", "x": 40.0, "y": 20.0, "d": "M 0 0 L 10 0", "fill": "#00000000", "stroke": "#0000ff", "sw": 2.0 },
    ]});
    answer(&mut store, &due, |_| says.clone());
    let kids: Vec<NodeId> = store.tree().children(s).iter().copied().filter(|k| k.is_expanded()).collect();
    assert_eq!(kids.len(), 2, "one item per scene entry: {kids:?}");
    let a = store.tree().children(kids[0])[0];
    assert_eq!(store.resolved(a, path("transform2d.y")), Some(Value::Number(20.0)));
    assert_eq!(store.resolved(a, path("fill.color")), Some(Value::Color([1.0, 0.0, 0.0, 1.0])));
    // Its drag writes the overrides record: y px 20 -> 30 is +10 px, +1 in field units.
    assert!(matches!(store.handle(a, path("transform2d.y")), Handle::Entry(_)), "{:?}", store.handle(a, path("transform2d.y")));
    assert!(store.handle(a, path("transform2d.x")).is_locked(), "dragged along y only");
    let b = store.tree().children(kids[1])[0];
    assert!(store.handle(b, path("transform2d.y")).is_locked(), "an item with no drag is bound");
    store.begin_gesture(&[a]);
    store.preview_target(a, path("transform2d.y"), Value::Number(30.0)).unwrap();
    let rec = store.resolved(ov, path("let.value")).unwrap();
    assert_eq!(rec.field("a").and_then(|e| e.field("y")), Some(&Value::Number(3.0)));
    // Near a detent it snaps: 2 + 0.8 = 2.8 is within 6 px (0.6) of 3.
    store.preview_target(a, path("transform2d.y"), Value::Number(28.0)).unwrap();
    assert_eq!(store.resolved(ov, path("let.value")).unwrap().field("a").and_then(|e| e.field("y")), Some(&Value::Number(3.0)));
    store.preview_target(a, path("transform2d.y"), Value::Number(50.0)).unwrap();
    assert_eq!(store.resolved(ov, path("let.value")).unwrap().field("a").and_then(|e| e.field("y")), Some(&Value::Number(5.0)));
    // The input changed: the code model asks again, at once (debounce 0).
    let again = told(&mut store, 0.2);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].input["overrides"], serde_json::json!({ "a": { "y": 5.0 } }));
    let before = store.history().past().len();
    store.commit_gesture("drag a", Actor::Human, 0).unwrap().unwrap();
    assert_eq!(store.history().past().len(), before + 1, "one undo step");
    store.undo(0).unwrap().unwrap();
    assert_eq!(store.resolved(ov, path("let.value")), Some(Value::Number(0.0)));
}

/// A person's Delete on a drawn item (bitter-lesson `BL-14`): its key goes
/// into the scene group's `repeat.omit`, one undo step, and the item stays
/// gone when the model answers again.
#[test]
fn deleting_a_drawn_item_omits_its_key_until_undone() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    let s = named(&store, "solver scene");
    let says = |x: f64| serde_json::json!({ "data": {}, "scene": [
        { "id": "a", "kind": "path", "x": x, "y": 20.0, "d": "M 0 0 L 10 0", "fill": "#000000", "stroke": "#000000", "sw": 1.0 },
        { "id": "b", "kind": "path", "x": 40.0, "y": 20.0, "d": "M 0 0 L 10 0", "fill": "#000000", "stroke": "#000000", "sw": 1.0 },
        { "id": "c", "kind": "path", "x": 70.0, "y": 20.0, "d": "M 0 0 L 10 0", "fill": "#000000", "stroke": "#000000", "sw": 1.0 },
    ]});
    let due = told(&mut store, 0.0);
    answer(&mut store, &due, |_| says(10.0));
    let items = |st: &Store| st.tree().children(s).iter().filter(|k| k.is_expanded()).map(|k| k.repeat_item().unwrap().1).collect::<Vec<_>>();
    assert_eq!(items(&store), ["a", "b", "c"]);
    // The person deletes b's drawn shape and c's copy, in one press.
    let b_shape = store.tree().children(store.tree().children(s).iter().copied().filter(|k| k.is_expanded()).nth(1).unwrap())[0];
    let c = NodeId::item_scope(s, "c").unwrap();
    let before = store.history().past().len();
    store.apply(TransactionInput { label: "delete".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![Op::Delete { id: b_shape }, Op::Delete { id: c }], exact: false }).unwrap();
    assert_eq!(store.history().past().len(), before + 1, "one undo step");
    assert_eq!(items(&store), ["a"]);
    assert_eq!(store.resolved(s, path("repeat.omit")), Some(Value::list(vec![Value::Str("b".into()), Value::Str("c".into())])));
    // The model answers again: b and c stay gone.
    let pitch = named(&store, "pitch");
    store.apply(TransactionInput { label: "pitch".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![Op::Set { id: pitch, path: path("let.value"), slot: Slot::Const(Value::Number(2.0)) }], exact: false }).unwrap();
    let again = told(&mut store, 0.2);
    answer(&mut store, &again, |_| says(12.0));
    assert_eq!(items(&store), ["a"]);
    store.undo(0).unwrap().unwrap();
    store.undo(0).unwrap().unwrap();
    assert_eq!(items(&store), ["a", "b", "c"]);
}

/// BL-17: a code model returns `size: { w, h }`, Taffy lays out with it and
/// resizes a `fill` sibling, while hysteresis (≤ 2 px) and the 2-pass cap per
/// edit stop oscillation.
#[test]
fn a_kernel_sizes_itself_in_a_layout_with_hysteresis_and_two_pass_cap() {
    let mut store = Store::new();
    edit(&mut store, r##"<edit>
      <composition id="$c" name="C" dims="2d"/>
      <let in="$c" id="$k" name="k" value="1"/>
      <group in="$c" id="$row" name="row" layout.mode="stack_x" layout.gap="16" layout.sizing_w="fixed" size.w="700">
        <code_model id="$m" name="panel" model="code:js" source="run()" debounce="0" input="{= record(k: $k, _ui: record(size: list($fill.size.w, 100)))}"/>
        <group id="$s" name="panel scene" repeat.each="{= get($m, 'scene', list())}" repeat.max="100">
          <path name="shape" d="{= $s.repeat.item.d}"/>
        </group>
        <rect id="$fill" name="fill" w="100" h="100" layout_item.w="fill"/>
      </group>
    </edit>"##).unwrap();
    let m = named(&store, "panel");
    let fill = named(&store, "fill");
    let k = named(&store, "k");
    let says = |w: f64, h: f64| serde_json::json!({ "data": {}, "scene": [], "size": { "w": w, "h": h } });
    // Pass 1: kernel reports 260 x 140 -> Taffy gives the fill sibling 700 - 16 - 260 = 424.
    let due = told(&mut store, 0.0);
    assert_eq!(due.len(), 1);
    answer(&mut store, &due, |_| says(260.0, 140.0));
    assert_eq!(store.resolved(fill, path("size.w")), Some(Value::Number(424.0)));
    // Because its box changed, the kernel has another turn (pass 2).
    let due2 = told(&mut store, 0.1);
    assert_eq!(due2.len(), 1);
    // Hysteresis: a 1.5 px jitter keeps 260, so layout stays at 424 and nothing asks again.
    answer(&mut store, &due2, |_| says(261.5, 140.0));
    assert!(told(&mut store, 0.2).is_empty(), "hysteresis suppressed a third pass");
    assert_eq!(store.resolved(fill, path("size.w")), Some(Value::Number(424.0)));
    // What it says of anything but its size lays nothing out.
    let set = |store: &mut Store, v: f64| store.apply(TransactionInput { label: "k".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![Op::Set { id: k, path: path("let.value"), slot: Slot::Const(Value::Number(v)) }], exact: false }).map(|_| ()).unwrap();
    // Someone reads its output, so it is sent.
    edit(&mut store, &format!(r#"<edit><let id="$n" name="n" value="{{= get(get({m}.query.value, 'data', record()), 'n', 0)}}"/></edit>"#)).unwrap();
    set(&mut store, 1.5);
    let due = told(&mut store, 0.21);
    let before = iron_document::layout::lay_out_count();
    answer(&mut store, &due, |_| serde_json::json!({ "data": { "n": 5 }, "scene": [], "size": { "w": 260.0, "h": 140.0 } }));
    assert!(told(&mut store, 0.22).is_empty());
    assert_eq!(store.resolved(named(&store, "n"), path("let.value")), Some(Value::Number(5.0)));
    assert_eq!(iron_document::layout::lay_out_count(), before);
    // A new edit: it is told its box twice, and may say another size twice.
    set(&mut store, 2.0);
    for (at, w, fills) in [(0.3, 300., 384.), (0.4, 340., 344.), (0.5, 400., 344.)] {
        let due = told(&mut store, at);
        assert_eq!(due.len(), 1);
        answer(&mut store, &due, |_| says(w, 140.0));
        assert_eq!(store.resolved(fill, path("size.w")), Some(Value::Number(fills)));
    }
    assert!(told(&mut store, 0.6).is_empty(), "2-pass cap held size at 340");
}

/// The SDK's `settled` (bitter-lesson `BL-10`): a code model is busy from the
/// commit that changes its input until its answer to that input is published,
/// though its status leaves still say `ready` until the next frame.
#[test]
fn a_code_model_is_busy_from_an_input_change_until_its_answer_is_published() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    let m = named(&store, "solver");
    let p = named(&store, "pitch");
    let due = told(&mut store, 0.0);
    assert!(store.query_busy(m), "asked, not answered");
    let nothing = |_: &crate::told::Told| serde_json::json!({ "scene": [] });
    answer(&mut store, &due, nothing);
    assert!(!store.query_busy(m));
    edit(&mut store, &format!(r#"<edit><set id="{p}" value="2"/></edit>"#)).unwrap();
    store.advance(0.1);
    assert_eq!(store.resolved(m, path("query.status")), Some(Value::Enum("ready".into())), "the leaves have not moved yet");
    assert!(store.query_busy(m), "its input changed");
    let due = told(&mut store, 0.1);
    answer(&mut store, &due, nothing);
    assert!(!store.query_busy(m));
}

/// The SDK's commit waits for the code models its writes reach (`settled`
/// given a written node): through bindings and other models' answers, not
/// models reading something else.
#[test]
fn a_write_reaches_the_code_models_that_read_it() {
    let mut store = Store::new();
    edit(&mut store, r##"<edit>
      <composition id="$c" name="C" dims="2d"/>
      <let in="$c" id="$p" name="p" value="1"/>
      <let in="$c" id="$q" name="q" value="{= $p * 2}"/>
      <let in="$c" id="$o" name="o" value="1"/>
      <code_model in="$c" id="$a" name="a" model="code:js" source="a" debounce="0" input="{= record(q: $q)}"/>
      <code_model in="$c" id="$b" name="b" model="code:js" source="b" debounce="0" input="{= record(a: get($a, 'data', 0))}"/>
      <code_model in="$c" id="$u" name="u" model="code:js" source="u" debounce="0" input="{= record(o: $o)}"/>
    </edit>"##).unwrap();
    let (p, a, b) = (named(&store, "p"), named(&store, "a"), named(&store, "b"));
    assert!(store.code_models_reading(&[p]).is_empty(), "models the host has not visited are not waited for");
    told(&mut store, 0.0);
    let mut reached = store.code_models_reading(&[p]);
    reached.sort();
    assert_eq!(reached, vec![a, b]);
    let mut from_a = store.code_models_reading(&[a]);
    from_a.sort();
    assert_eq!(from_a, vec![a, b], "a model's own writes reach it and the models reading its answer");
}

/// A model its input keeps busy (a clock) has still caught up with a commit
/// once it publishes an answer to a request made after it.
#[test]
fn a_busy_code_model_publishes_answers_to_requests_after_a_commit() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    let (m, p) = (named(&store, "solver"), named(&store, "pitch"));
    let nothing = |_: &crate::told::Told| serde_json::json!({ "scene": [] });
    let due = told(&mut store, 0.0);
    answer(&mut store, &due, nothing);
    edit(&mut store, &format!(r#"<edit><set id="{p}" value="2"/></edit>"#)).unwrap();
    let since = store.query_seq();
    let due = told(&mut store, 0.1);
    assert!(due[0].run > since);
    // The input moves again before the answer is in: still busy.
    edit(&mut store, &format!(r#"<edit><set id="{p}" value="3"/></edit>"#)).unwrap();
    answer(&mut store, &due, nothing);
    assert!(store.query_busy(m));
    assert_eq!(store.query_published(m), Some(due[0].run));
}

/// A code model in a definition's template (a component's kernel,
/// bitter-lesson BL-3) runs once per placed picture, with that instance's
/// inputs and box, and each picture draws its own answer.
#[test]
fn a_code_model_in_a_definition_runs_per_instance() {
    let mut store = Store::new();
    edit(&mut store, r##"<edit>
      <composition id="$c" name="C" dims="2d"/>
      <library name="library">
        <definition id="$d" name="kern">
          <port_spec id="$n" name="n" kind="value" dir="in" signal="1"/>
          <template id="$T" notation="free" size.w="100" size.h="50">
            <code_model id="$m" name="kernel" model="code:js" source="run()" debounce="0" input="{= record(n: $n, w: $T.size.w)}"/>
            <group id="$s" name="scene" repeat.each="{= get($m, 'scene', list())}" repeat.max="500">
              <rect name="r" x="{= $s.repeat.item.x}" w="4" h="4"/>
            </group>
          </template>
        </definition>
      </library>
      <place def="$d" in="$c" name="one" x="0" y="0" n="1"/>
      <place def="$d" in="$c" name="two" x="100" y="0" n="2" w="300"/>
    </edit>"##).unwrap();
    let due = told(&mut store, 0.0);
    // Library blueprints have no runtime. Both placed kernels run.
    assert!(due.iter().all(|r| store.is_live_code_model(r.node)));
    let mut asked: Vec<(f64, f64)> = due.iter().map(|r| (r.input["n"].as_f64().unwrap(), r.input["w"].as_f64().unwrap())).collect();
    asked.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(asked, vec![(1.0, 100.0), (2.0, 300.0)]);
    answer(&mut store, &due, |r| serde_json::json!({ "data": {}, "scene": [ { "kind": "rect", "x": r.input["n"].as_f64().unwrap() * 10.0 } ] }));
    let drawn = |u: &str| -> Vec<Value> {
        let u = named(&store, u);
        let doc = store.tree();
        doc.descendants(u).into_iter().filter(|n| n.to_string().contains("/~") && doc.get::<facet::Name>(*n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some("r")).filter_map(|r| store.resolved(r, path("transform2d.x"))).collect()
    };
    assert_eq!(drawn("one"), vec![Value::Number(10.0)]);
    assert_eq!(drawn("two"), vec![Value::Number(20.0)]);
}

/// The latency count (bitter-lesson BL-11): frames from a code model's input
/// change to its answer. One that comes in its frame is none late.
#[test]
fn a_code_model_s_latency_is_counted_in_frames() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    let (m, p) = (named(&store, "solver"), named(&store, "pitch"));
    let nothing = |_: &crate::told::Told| serde_json::json!({ "data": {}, "scene": [] });
    let due = told(&mut store, 0.0);
    answer(&mut store, &due, nothing);
    assert_eq!(store.take_query_lags(), vec![(m, 0)]);
    // A drag lands after the frame's `advance`: it is asked in that frame all the same.
    store.advance(0.033);
    assert!(told(&mut store, 0.033).is_empty());
    edit(&mut store, &format!(r#"<edit><set id="{p}" value="2"/></edit>"#)).unwrap();
    let due = told(&mut store, 0.033);
    assert_eq!(due.len(), 1);
    assert!(store.take_query_lags().is_empty(), "nothing answered yet");
    store.advance(0.05);
    answer(&mut store, &due, nothing);
    assert_eq!(store.take_query_lags(), vec![(m, 1)]);
}

/// Typed paths (bitter-lesson `BL-6`): numbers bound to `path.d` are its
/// points, x and y interleaved, a NaN (JSON's null) breaking the line.
#[test]
fn numbers_on_a_path_are_its_points() {
    use iron_document::value::ValueKind;
    let leaf = |v: serde_json::Value| iron_document::query::from_plain(&v);
    let pts = leaf(serde_json::json!([0, 0, 10, 0, 10, 10, null, null, 20, 20, 30, 20]));
    assert_eq!(pts.kind(), ValueKind::Series);
    let mut store = Store::new();
    let page = crate::page::page(&mut store);
    let id = store.authored().next_ids(1)[0];
    let mut path = facet::PathShape::default();
    path.d = Slot::bound(iron_document::expr::Expr::Lit(pts));
    store.apply(TransactionInput { label: "p".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false, ops: vec![
        Op::Create { id, ty: TypeId::lookup("path").unwrap(), parent: Some(page), order: OrderKey::first(), facets: vec![facet::Transform2d::default().wrap(), path.wrap()] },
    ] }).unwrap();
    let g = contour::geometry(&store, id);
    assert_eq!(g.anchor_count(), 5, "two runs: three points and two");
    assert_eq!(g.bounds().width(), 30.0);
}

/// A raster (bitter-lesson `BL-6`): its values coloured by its palette,
/// spread from lo to hi, one texel a cell; a NaN cell is clear.
#[test]
fn a_raster_colours_its_cells() {
    let mut store = Store::new();
    let page = crate::page::page(&mut store);
    let id = store.authored().next_ids(1)[0];
    let mut r = facet::Raster::default();
    r.cols = Slot::Const(Value::Number(2.0));
    r.rows = Slot::Const(Value::Number(2.0));
    r.values = Slot::bound(iron_document::expr::Expr::parse("series(-1, 1, 0, 0 / 0)").unwrap());
    r.palette = Slot::bound(iron_document::expr::Expr::parse("list('#000000', '#ffffff')").unwrap());
    store.apply(TransactionInput { label: "r".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false, ops: vec![
        Op::Create { id, ty: TypeId::lookup("raster").unwrap(), parent: Some(page), order: OrderKey::first(), facets: vec![facet::Transform2d::default().wrap(), facet::Size::default().wrap(), r.wrap()] },
    ] }).unwrap();
    let (cols, rows, px) = iron_document::raster::rgba(&store, id).expect("texels");
    assert_eq!((cols, rows), (2, 2));
    assert_eq!(&px[0..4], &[0, 0, 0, 255]);
    assert_eq!(&px[4..8], &[255, 255, 255, 255]);
    assert_eq!(&px[8..12], &[128, 128, 128, 255]);
    assert_eq!(&px[12..16], &[0, 0, 0, 0], "NaN is clear");
}

/// The optical workbench's carriers (run-iron/examples/optical-workbench):
/// a drawn item whose drag writes `ui.input('lens')`, an input that reads a
/// placed `std:slider`'s value, `level × unit`. The drag inverts onto the
/// level (the slider shows it, so it holds the range; the unit scales it),
/// previews and commits it as one undo step, and so does an action's `set`.
#[test]
fn a_drag_or_action_on_a_slider_s_value_moves_its_level() {
    let mut store = Store::new();
    edit(&mut store, r##"<edit>
      <composition id="$c" name="C" dims="2d"/>
      <place def="std:slider" id="$sl" in="$c" name="lens" level="300" min="20" max="980" unit="2"/>
      <let in="$c" id="$a" name="a" value="2"/>
      <let in="$c" id="$b" name="b" value="3"/>
      <let in="$c" id="$p" name="p" value="{= $a * $b}"/>
      <let in="$c" id="$ov" name="ov" value="{= record(x: record(v: $a))}"/>
      <code_model in="$c" id="$m" name="diagram" model="code:js" source="run()" debounce="0" input="{= record(lens: $sl.value, p: $p, ov: $ov)}"/>
      <group in="$c" id="$s" name="diagram scene" repeat.each="{= get($m, 'scene', list())}" repeat.max="50">
        <rect name="shape" x="{= $s.repeat.item.x}" y="{= $s.repeat.item.y}" w="10" h="10"/>
      </group>
    </edit>"##).unwrap();
    let (m, s) = (named(&store, "diagram"), named(&store, "diagram scene"));
    let level = Leaf { node: expand::use_entity(store.tree(), named(&store, "lens")).unwrap(), path: path("args.level") };
    let drag = |input: &str, key: &str| serde_json::json!({ "input": input, "key": key, "fx": "v", "fy": "", "vx": 600.0, "scale": 2.0 });
    let says = serde_json::json!({ "data": {}, "scene": [
        { "id": "carrier", "kind": "rect", "x": 300.0, "y": 0.0, "drag": drag("lens", "") },
        { "id": "product", "kind": "rect", "x": 0.0, "y": 0.0, "drag": drag("p", "") },
        { "id": "computed", "kind": "rect", "x": 0.0, "y": 0.0, "drag": drag("ov", "x") },
    ]});
    let due = told(&mut store, 0.0);
    assert_eq!(due[0].input["lens"], serde_json::json!(600.0));
    answer(&mut store, &due, |_| says.clone());
    let shapes: Vec<NodeId> = store.tree().children(s).iter().copied().filter(|k| k.is_expanded()).map(|k| store.tree().children(k)[0]).collect();
    let x = path("transform2d.x");
    // The carrier's drag writes the level, which the inspector names.
    match store.handle(shapes[0], x) {
        Handle::Entry(e) => assert_eq!(e.source, level),
        h => panic!("{h:?}"),
    }
    // A product of two free leaves neither of which is held to a range is
    // still ambiguous, and a computed record cannot take a drag: both lock
    // at the grab instead of snapping back at the commit.
    assert!(matches!(store.handle(shapes[1], x), Handle::Locked(why) if why.contains("2 free leaves")), "{:?}", store.handle(shapes[1], x));
    assert!(store.handle(shapes[2], x).is_locked(), "{:?}", store.handle(shapes[2], x));
    let level_now = |st: &Store| st.resolved(level.node, level.path);
    // +10 px is +20 in the input's units (scale 2), +10 in the level's (unit 2).
    store.begin_gesture(&[shapes[0]]);
    store.preview_target(shapes[0], x, Value::Number(310.0)).unwrap();
    assert_eq!(level_now(&store), Some(Value::Number(310.0)));
    let again = told(&mut store, 0.2);
    assert_eq!(again[0].input["lens"], serde_json::json!(620.0));
    // Past the slider's end the level stops at its max.
    store.preview_target(shapes[0], x, Value::Number(1000.0)).unwrap();
    assert_eq!(level_now(&store), Some(Value::Number(980.0)));
    let before = store.history().past().len();
    store.commit_gesture("drag lens", Actor::Human, 0).unwrap().unwrap();
    assert_eq!(store.history().past().len(), before + 1, "one undo step");
    assert_eq!(store.tree().leaf(level.node, level.path).and_then(|s| s.constant()).cloned(), Some(Value::Number(980.0)), "committed, not snapped back");
    store.undo(0).unwrap().unwrap();
    assert_eq!(level_now(&store), Some(Value::Number(300.0)));
    // A focus action's `set { lens: 500 }` writes the level too: 250.
    store.apply_action_writes(m, &serde_json::json!({ "lens": 500.0 }), "focus", Actor::Human, 0).unwrap().unwrap();
    assert_eq!(level_now(&store), Some(Value::Number(250.0)));
    assert_eq!(store.history().past().len(), before + 1, "one undo step");
    // And the inspector's typed value for the carrier's x.
    store.set_through_handle(shapes[0], x, Value::Number(305.0), "x", Actor::Human, 0).unwrap().unwrap();
    assert_eq!(level_now(&store), Some(Value::Number(305.0)));
}

#[test]
fn a_placed_slider_commit_reaches_both_external_models() {
    let mut store = Store::new();
    edit(&mut store, r##"<edit>
      <composition id="$c" name="C" dims="2d"/>
      <place def="std:slider" id="$sl" in="$c" name="lens" level="300" min="20" max="980" unit="2"/>
      <code_model in="$c" id="$a" name="first" model="code:js" source="a" debounce="0" input="{= record(q: $sl.value)}"/>
      <code_model in="$c" id="$b" name="second" model="code:js" source="b" debounce="0" input="{= record(a: get($a, 'data', 0))}"/>
    </edit>"##).unwrap();
    let slider = named(&store, "lens");
    told(&mut store, 0.0);
    edit(&mut store, &format!(r#"<edit><set id="{slider}" level="400"/></edit>"#)).unwrap();
    let targets = store.committed_models(store.authored().version());
    assert!(targets.contains(&named(&store, "first")), "{targets:?}");
    assert!(targets.contains(&named(&store, "second")), "{targets:?}");
}

#[test]
fn frame_trace_reports_observed_reads_and_query_publication() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    assert!(store.take_frame_trace().is_empty());
    let p = named(&store, "pitch");
    store.set_frame_trace(true);
    for i in 0..2 {
        let due = told(&mut store, i as f64);
        answer(&mut store, &due, |_| serde_json::json!({"scene": [], "data": {"x": 1}}));
        store.set_frame_trace(true);
        let rows = store.take_frame_trace();
        assert!(rows.iter().any(|r| r.starts_with("query solver ")), "{rows:?}");
        assert!(rows.iter().any(|r| r.starts_with("answer solver ") && r.ends_with("changed")), "{rows:?}");
        assert!(store.take_frame_trace().is_empty());
        edit(&mut store, &format!(r#"<edit><set id="{p}" value="{}"/></edit>"#, i + 2)).unwrap();
        let rows = store.take_frame_trace();
        assert!(rows.iter().any(|r| r.contains("query.input") && r.contains("read pitch") && r.ends_with("changed")), "{rows:?}");
    }
    store.set_frame_trace(false);
    assert!(store.take_frame_trace().is_empty());
}

#[test]
fn frame_trace_limits_rows_and_keeps_late_model_requests() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    let p = named(&store, "pitch");
    let c = named(&store, "C");
    let bindings: String = (0..60).map(|i| format!(r#"<rect in="{c}" name="v{i}" x="{{= {p}.let.value * 0}}"/>"#)).collect();
    edit(&mut store, &format!("<edit>{bindings}</edit>")).unwrap();
    store.set_frame_trace(true);
    edit(&mut store, &format!(r#"<edit><set id="{p}" value="2"/></edit>"#)).unwrap();
    told(&mut store, 0.0);
    let rows = store.take_frame_trace();
    assert_eq!(rows.len(), 48, "{rows:?}");
    assert!(rows.iter().any(|r| r.contains("read pitch") && r.ends_with("equal")), "{rows:?}");
    assert!(rows.last().unwrap().starts_with("query solver "), "{rows:?}");
}

/// A solid that a code model draws in a 3D scene slides along the axis its
/// drag names, `scale` input units to one of the scene's.
#[test]
fn a_drawn_solid_s_drag_writes_its_input_by_how_far_it_moves() {
    let mut store = Store::new();
    edit(&mut store, r##"<edit>
      <composition id="$c" name="C" dims="3d"/>
      <let in="$c" id="$a" name="a" value="1.5"/>
      <code_model in="$c" id="$m" name="beam" model="code:js" source="run()" debounce="0" input="{= record(a: $a)}"/>
      <group in="$c" id="$s" name="beam scene" repeat.each="{= get($m, 'scene', list())}" repeat.max="50">
        <mesh name="shape" asset="cube"/>
      </group>
    </edit>"##).unwrap();
    let (s, a) = (named(&store, "beam scene"), named(&store, "a"));
    let due = told(&mut store, 0.0);
    let says = serde_json::json!({ "scene": [
        { "id": "arrow", "kind": "mesh", "x": 0.0, "drag": { "input": "a", "key": "", "fx": "v", "fy": "", "vx": 1.5, "scale": 2.0, "minx": 0.2, "maxx": 2.0, "snapx": [1.0] } },
        { "id": "wall", "kind": "mesh", "x": 0.0 },
    ]});
    answer(&mut store, &due, |_| says.clone());
    let shapes: Vec<NodeId> = store.tree().children(s).iter().copied().filter(|k| k.is_expanded()).map(|k| store.tree().children(k)[0]).collect();
    assert!(store.solid_drag(shapes[0], "y").is_none(), "one axis only");
    assert!(store.solid_drag(shapes[1], "x").is_none(), "no drag");
    let mut e = store.solid_drag(shapes[0], "x").unwrap();
    e.near = 0.01;
    let now = |st: &Store| st.resolved(a, path("let.value")).and_then(|v| v.as_f64()).unwrap();
    store.begin_gesture(&[e.source.node]);
    for (by, value) in [(0.1, 1.7), (-0.2, 1.1), (-0.246, 1.0), (-5.0, 0.2), (5.0, 2.0)] {
        store.preview_entry(&e, by).unwrap();
        assert!((now(&store) - value).abs() < 1e-9, "{by}: {} is not {value}", now(&store));
    }
    store.commit_gesture("set a", Actor::Human, 0).unwrap().unwrap();
    store.undo(0).unwrap().unwrap();
    assert_eq!(now(&store), 1.5, "one undo step");
}

#[test]
fn a_url_answer_asks_the_model_that_reads_it_again() {
    let mut store = Store::new();
    edit(&mut store, r##"<edit>
      <composition id="$c" name="C" dims="2d"/>
      <query in="$c" id="$q" name="remote" model="https://example.org" input="1" initial="{= record(data: 0)}"/>
      <code_model in="$c" name="consumer" model="code:js" source="b" debounce="0" input="{= record(x: get($q, 'data', 0))}"/>
    </edit>"##).unwrap();
    let due = store.advance_queries(0.);
    assert_eq!(due.len(), 1);
    let first = told(&mut store, 0.);
    assert_eq!(first[0].input["x"], 0.);
    answer(&mut store, &first, |_| serde_json::json!({}));
    assert!(store.resolve_query(due[0].node, due[0].seq, Ok(query::from_plain(&serde_json::json!({"data": 7})))));
    assert!(store.advance_queries(0.1).is_empty());
    let again = told(&mut store, 0.1);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].input["x"], 7.);
}

#[test]
fn a_new_host_is_told_everything_and_what_the_old_one_answers_is_nothing() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    let first = told(&mut store, 0.);
    store.disconnect_models();
    assert!(store.query_tick_due());
    let retry = told(&mut store, 0.1);
    assert_eq!(retry[0].node, first[0].node);
    assert!(retry[0].run > first[0].run && retry[0].source.is_some());
    let late = query::live::Answer::whole(first[0].node, &serde_json::json!({}));
    assert!(!store.take_turns(first[0].run, vec![late]).unwrap());
    answer(&mut store, &retry, |_| serde_json::json!({}));
    assert!(told(&mut store, 0.2).is_empty());
    // It has nothing now, though nothing changed.
    store.disconnect_models();
    assert!(told(&mut store, 0.3)[0].source.is_some());
}

#[test]
fn a_hidden_model_waits_for_first_demand() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    let c = named(&store, "C");
    store.set_observe_all(false);
    assert!(told(&mut store, 0.).is_empty(), "hidden before its first turn");
    let shown = store.observe(Interest::Nodes(vec![c]));
    let due = told(&mut store, 1.);
    assert_eq!(due.len(), 1);
    store.unobserve(shown);
    answer(&mut store, &due, |_| serde_json::json!({}));
    assert!(told(&mut store, 2.).is_empty());
    assert!(store.pending_queries().is_empty());
}

#[test]
fn a_hidden_pending_model_defers_new_input_until_asked() {
    let mut store = Store::new();
    edit(&mut store, SCENE).unwrap();
    let (m, p) = (named(&store, "solver"), named(&store, "pitch"));
    let ask = told(&mut store, 0.);
    store.set_observe_all(false);
    edit(&mut store, &format!(r#"<edit><set id="{p}" value="3"/></edit>"#)).unwrap();
    assert!(told(&mut store, 1.).is_empty());
    answer(&mut store, &ask, |_| serde_json::json!({}));
    assert!(told(&mut store, 2.).is_empty());
    store.advance(2.);
    assert!(!store.query_tick_due());
    store.request_models(&[m]);
    let next = told(&mut store, 3.);
    assert_eq!(next[0].input["pitch"], 3.);
    answer(&mut store, &next, |_| serde_json::json!({}));
    assert!(told(&mut store, 4.).is_empty());
    store.request_models(&[m]);
    store.advance(5.);
    assert!(!store.query_tick_due());
}

#[test]
fn a_mark_reading_a_sleeping_model_requests_only_that_model() {
    let mut store = Store::new();
    edit(&mut store, &SCENE.replace("</edit>", r#"<let id="$display" in="$c" name="display" value="{= get(get($m, 'data', record()), 'n', 0)}"/>
        <code_model in="$c" name="other" model="code:js" source="other()" debounce="0" input="1"/></edit>"#)).unwrap();
    let display = named(&store, "display");
    store.set_observe_all(false);
    assert!(told(&mut store, 0.).is_empty());
    let leaf = Leaf { node: display, path: path("let.value") };
    store.pull_reads(&[leaf]);
    let batch = told(&mut store, 1.);
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].source.as_deref(), Some("run()"));
    answer(&mut store, &batch, |_| serde_json::json!({"data": {"n": 7}}));
    assert!(told(&mut store, 2.).is_empty());
    store.pull_reads(&[leaf]);
    assert_eq!(store.resolved(leaf.node, leaf.path), Some(Value::Number(7.)));
    store.advance(3.);
    assert!(!store.query_tick_due());
}

#[test]
fn shared_or_visible_readers_keep_a_hidden_model_in_demand() {
    for holder in ["", r#" in="$shown""#] {
        let mut store = Store::new();
        edit(&mut store, &SCENE.replace("</edit>", &format!(r#"<composition id="$shown" name="shown"/>
          <let{holder} name="reader" value="{{= get($m, 'data', 0)}}"/></edit>"#))).unwrap();
        let shown = named(&store, "shown");
        store.set_observe_all(false);
        store.observe(Interest::Nodes(vec![shown]));
        assert_eq!(told(&mut store, 0.).len(), 1);
    }
}

#[test]
fn an_explicit_read_does_not_subscribe_to_a_moving_input() {
    let mut store = Store::new();
    edit(&mut store, &SCENE.replace(r#"<let in="$c" id="$p""#, r#"<let id="$p""#)).unwrap();
    let (m, p) = (named(&store, "solver"), named(&store, "pitch"));
    store.set_observe_all(false);
    store.request_models(&[m]);
    let ask = told(&mut store, 0.);
    answer(&mut store, &ask, |_| serde_json::json!({}));
    for i in 2..6 {
        edit(&mut store, &format!(r#"<edit><set id="{p}" value="{i}"/></edit>"#)).unwrap();
        assert!(told(&mut store, i as f64).is_empty());
        store.advance(i as f64 + 0.5);
        assert!(!store.query_tick_due());
    }
    store.request_models(&[m]);
    assert_eq!(told(&mut store, 6.)[0].input["pitch"], 5.);
}
