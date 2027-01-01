//! What the councils found at the edge between the document and its programs
//! (plans/specs/crossing.md §9), each as the shortest document and steps that
//! show it: the real store, engine tick, worker thread and JavaScript. The
//! same in any order, and more, is `programs_test.rs`.
use crate::models::{Models, tests::models};
use iron_document::*;
use iron_engine::{Editor, Request};
use std::{cell::{Cell, RefCell}, collections::BTreeMap, rc::Rc, time::Duration};

struct Case { e: Editor, m: Rc<Models>, asks: Rc<Cell<usize>>, told: Rc<Cell<usize>>, ids: BTreeMap<String, NodeId>, fed: Rc<RefCell<Vec<Value>>>, sent: Rc<RefCell<Vec<Vec<u8>>>> }
impl Case {
    /// A page `$c` and what `xml` puts in the document. Every `$name` in it is one for the steps.
    fn new(xml: &str) -> Self { let mut c = Self::made(xml); c.rest(); c }
    fn made(xml: &str) -> Self {
        let (m, asks, told) = (Rc::new(models()), Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        m.reset();
        let (asked, answering, count, bytes, loud) = (m.clone(), m.clone(), asks.clone(), told.clone(), std::env::var("SAY").is_ok());
        let fed = Rc::new(RefCell::new(Vec::new()));
        let feeds = fed.clone();
        let sent = Rc::new(RefCell::new(Vec::new()));
        let kept = sent.clone();
        let mut e = Editor::unseen(
            move |batch| {
                count.set(count.get() + 1);
                bytes.set(bytes.get() + batch.len());
                if loud { println!("  asks {}", batch.escape_ascii()); }
                kept.borrow_mut().push(batch.clone());
                asked.ask(batch);
            },
            move || answering.take(),
            move |_, ask| { feeds.borrow_mut().extend(ask.map(|(_, _, inputs)| query::live::read_value(&inputs).unwrap())); true },
        );
        let plan = edit::plan(e.document(), &format!(r#"<edit><composition id="$c" name="A" dims="2d"/>{xml}</edit>"#), None).unwrap_or_else(|f| panic!("{}", f.message()));
        let ids = plan.aliases.iter().map(|(k, v)| (k.trim_start_matches('$').to_owned(), *v)).collect();
        e.document().apply(TransactionInput { label: "t".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: plan.ops, exact: plan.exact }).unwrap();
        let saved = e.document().save();
        e.dispatch("load", &[serde_json::json!(saved)]).unwrap();
        e.message(Request::SetPanelViewport { id: "main".into(), kind: "composition".into(), composition: "A".into(), x: 0., y: 0., w: 800., h: 600. });
        Case { e, m, asks, told, ids, fed, sent }
    }
    fn tick(&mut self) { self.m.begin(); self.e.tick(); }
    fn ticks(&mut self, n: usize) { for _ in 0..n { self.tick(); std::thread::sleep(Duration::from_millis(4)); } }
    fn moves(&mut self) -> bool { !self.e.document().pending_queries().is_empty() }
    /// Until nothing moves, or for four seconds.
    #[track_caller]
    fn rest(&mut self) {
        let (start, mut quiet) = (std::time::Instant::now(), 0);
        while quiet < 3 {
            assert!(start.elapsed().as_secs() < 4, "it never rests; {:?} wait", self.e.document().pending_queries());
            let before = self.asks.get();
            self.ticks(1);
            quiet = if self.asks.get() == before && !self.moves() { quiet + 1 } else { 0 };
        }
    }
    /// `$name` stands for its node here too.
    fn edit(&mut self, xml: &str) {
        let xml = self.ids.iter().rev().fold(xml.to_owned(), |x, (k, id)| x.replace(&format!("${k}"), &id.to_string()));
        let (tx, _) = edit::transaction(self.e.document(), &format!("<edit>{xml}</edit>"), "t", Actor::Human).unwrap_or_else(|e| panic!("{e}: {xml}"));
        self.e.document().apply(tx).unwrap();
    }
    fn call(&mut self, name: &str, action: &str) { let id = self.ids[name]; self.e.document().call_action(id, action, serde_json::json!({})).unwrap(); }
    fn get(&mut self, name: &str, leaf: &str) -> Value { let id = self.ids[name]; self.e.document().resolved(id, leaf.parse().unwrap()).unwrap_or(Value::Number(f64::NAN)) }
    fn num(&mut self, name: &str, leaf: &str) -> f64 { self.get(name, leaf).as_f64().unwrap_or(f64::NAN) }
    fn text(&mut self, name: &str, leaf: &str) -> String { self.get(name, leaf).as_str().unwrap_or_default().to_owned() }
}
fn param(name: &str, v: f64) -> String { format!(r#"<let id="${name}" name="{name}" value="{v}"/>"#) }
fn program(name: &str, inputs: &str, source: &str) -> String {
    format!(r##"<code_model in="$c" id="${name}" name="{name}" model="code:js" debounce="0" source="defineModel({source})" input="{{= record({inputs})}}"/>"##)
}
/// A text that stands where `of`'s output `out` says.
fn shows(name: &str, of: &str, out: &str) -> String { format!(r#"<text in="$c" id="${name}" name="{name}" y="0" content="x" x="{{= get(get(${of}, 'data', record()), '{out}', 0)}}"/>"#) }
const ADDS: &str = "({ a }) => ({ outputs: { a: () => a() }, actions: { add: () => ({ set: { a: a() + 1 } }) } })";
const COUNTS: &str = "({}, ui) => { const n = ui.state(0); return { outputs: { n: () => n() }, actions: { add: () => { n.set(n() + 1); } } }; }";

#[test]
fn an_edit_after_an_action_stands_though_the_value_was_the_same() {
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", ADDS)));
    c.call("p", "add");
    c.edit(r#"<set id="$x" value="1"/>"#);
    c.rest();
    assert_eq!(c.num("x", "let.value"), 1.);
}

#[test]
fn two_programs_add_to_one_param() {
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", ADDS) + &program("q", "a: $x", ADDS)));
    for name in ["p", "q", "p"] { c.call(name, "add"); }
    c.rest();
    assert_eq!(c.num("x", "let.value"), 4.);
}

#[test]
fn an_action_of_a_program_that_was_replaced_does_nothing() {
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", ADDS)));
    c.call("p", "add");
    c.edit(r#"<set id="$p" source="defineModel(({ a }) => ({ outputs: { a } }))"/>"#);
    c.rest();
    assert_eq!(c.num("x", "let.value"), 1.);
    assert!(c.text("p", "query.error").contains("changed"), "{}", c.text("p", "query.error"));
}

#[test]
fn an_action_writes_where_it_led_when_it_was_called() {
    let mut c = Case::new(&(param("x", 1.) + &param("z", 1.) + r#"<let id="$via" name="via" value="{= $x}"/>"# + &program("p", "a: $via", ADDS)));
    c.call("p", "add");
    c.edit(r#"<set id="$via" value="{= $z}"/>"#);
    c.rest();
    assert_eq!([c.num("x", "let.value"), c.num("z", "let.value")], [1., 1.]);
}

#[test]
fn a_write_that_is_limited_is_what_the_program_shows() {
    let mut c = Case::new(&(String::from(r#"<slider in="$c" id="$s" name="s" value="4" min="0" max="4"/>"#) + &program("p", "a: $s.slider.value", ADDS) + &shows("t", "p", "a")));
    c.call("p", "add");
    c.rest();
    assert_eq!([c.num("s", "slider.value"), c.num("t", "transform2d.x")], [4., 4.]);
}

#[test]
fn an_action_of_a_program_whose_input_fails_is_refused_at_once() {
    let mut c = Case::new(&(param("x", 1.) + r#"<let id="$bad" name="bad" value="1"/>"# + &program("p", "a: $x, u: $bad", ADDS)));
    c.edit(r#"<set id="$bad" value="{= get(record(), 'none')}"/>"#);
    c.rest();
    c.call("p", "add");
    c.rest();
    c.edit(r#"<set id="$bad" value="2"/>"#);
    c.rest();
    assert_eq!(c.num("x", "let.value"), 1.);
}

#[test]
fn a_program_that_hangs_on_what_another_gives_takes_the_worker_down_once() {
    let mut c = Case::new(&(param("x", 1.) + &program("a", "a: $x", "({ a }) => ({ outputs: { v: () => a() } })")
        + &program("b", "u: get(get($a, 'data', record()), 'v', 0)", "({ u }, ui) => ({ scene: [ui.text({ key: 't', x: 0, y: 0, content: () => { while (u() === 90) ; return 'u' + u(); } })] })")
        + &program("n", "z: 1", COUNTS) + &shows("t", "n", "n")));
    c.edit(r#"<set id="$x" value="90"/>"#);
    c.rest();
    assert!(c.text("b", "query.error").contains("ran longer"), "{}", c.text("b", "query.error"));
    for _ in 0..3 { c.call("n", "add"); c.rest(); }
    assert_eq!(c.num("t", "transform2d.x"), 3.);
    c.edit(r#"<set id="$x" value="2"/>"#);
    c.rest();
    assert_eq!(c.text("b", "query.error"), "");
}

#[test]
fn a_text_with_a_programs_output_stands_in_the_programs_row() {
    let mut c = Case::new(&(param("x", 3.) + r#"<group in="$c" id="$row" name="row" layout.mode="stack_x" layout.gap="8" layout.sizing_w="fixed" w="600"/>"#
        + &program("p", "a: $x, _ui: record(size: list($s.size.w, $s.size.h))", "({ a }, ui) => ({ outputs: { t: () => 'x'.repeat(a()), w: () => ui.size().width }, scene: [ui.text({ key: 't', x: 0, y: 0, content: () => 'box ' + ui.size().width })] })").replace(r#"in="$c""#, r#"in="$row""#)
        + r#"<text in="$row" id="$t" name="t" content="{= get(get($p, 'data', record()), 't', '')}"/><group in="$row" id="$s" name="s" layout.sizing_w="fill" size.h="50" repeat.each="{= get($p, 'scene', list())}"/>"# + &shows("w", "p", "w")));
    for v in [30, 12] {
        c.edit(&format!(r#"<set id="$x" value="{v}"/>"#));
        c.rest();
        assert_eq!(c.text("p", "query.error"), "");
        assert_eq!((c.text("t", "text.content").len(), c.num("w", "transform2d.x")), (v, c.num("s", "size.w")));
    }
}

#[test]
fn a_formula_does_not_wait_for_a_slow_program_that_is_not_its_own() {
    let mut c = Case::new(&(param("x", 1.) + &param("p", 0.) + &param("q", 0.) + &program("a", "a: $x", "({ a }) => ({ outputs: { v: () => 10 * a() } })")
        + &program("slow", "q: $q", "({ q }, ui) => ({ scene: [ui.text({ key: 't', x: 0, y: 0, content: () => { const t = Date.now(); while (Date.now() - t < 100) ; return 'q' + q(); } })] })")
        + r#"<text in="$c" id="$y" name="y" y="0" content="y" x="{= get(get($a, 'data', record()), 'v', 0) + $p}"/>"#));
    c.edit(r#"<set id="$q" value="1"/>"#);
    c.tick();
    assert!(c.moves());
    for v in [1., 2., 3.] {
        c.edit(&format!(r#"<set id="$p" value="{v}"/>"#));
        assert_eq!(c.num("y", "transform2d.x"), 10. + v);
    }
    c.rest();
}

#[test]
fn a_stroke_faster_than_its_program_stays_with_the_hand() {
    let mut c = Case::new(&(program("p", "z: 1", "({}, ui) => { const n = ui.state(0); return { outputs: { n: () => n() }, actions: { go: () => { n.set(n() + 1); } }, scene: [ui.text({ key: 't', x: 0, y: 0, content: () => { const t = Date.now(); while (Date.now() - t < 20) ; return 'n' + n(); } })] }; }") + &shows("t", "p", "n")));
    let (id, start) = (c.ids["p"], std::time::Instant::now());
    for _ in 0..60 {
        c.e.document().call_action(id, "go", serde_json::json!({"phase": "move"})).unwrap();
        c.tick();
        std::thread::sleep(Duration::from_millis(1));
    }
    let hand = start.elapsed();
    c.rest();
    // One picture for each move would take 1.2 s.
    assert!(start.elapsed() < hand + Duration::from_millis(250), "the hand took {hand:?}, all {:?}", start.elapsed());
    assert_eq!(c.num("t", "transform2d.x"), 60.);
}

#[test]
fn what_a_step_that_throws_had_done_is_not_seen() {
    let mut c = Case::new(&(param("on", 0.) + &program("p", "on: $on", "({ on }, ui) => { const n = ui.state(0); ui.tick(() => { n.set(n() + 1); throw new Error('no'); }, { while: () => on() === 1 }); return { outputs: { n: () => n() } }; }") + &shows("t", "p", "n")));
    c.edit(r#"<set id="$on" value="1"/>"#);
    c.ticks(6);
    assert!(c.text("p", "query.error").contains("no"), "{}", c.text("p", "query.error"));
    c.edit(r#"<set id="$on" value="0"/>"#);
    c.rest();
    assert_eq!(c.num("t", "transform2d.x"), 0.);
}

#[test]
fn a_broken_output_that_is_looked_at_leaves_the_picture_alone() {
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", "({ a }) => ({ outputs: { v: () => a(), w: () => { throw new Error('w'); } } })") + &shows("t", "p", "v")));
    c.edit(r#"<set id="$x" value="2"/>"#);
    c.rest();
    assert_eq!((c.num("t", "transform2d.x"), c.text("p", "query.error").as_str()), (2., ""));
}

#[test]
fn a_click_sees_what_the_one_before_it_wrote_through_a_slow_program() {
    let slow = "({ x }, ui) => ({ outputs: { v: () => x() }, scene: [ui.text({ key: 't', x: 0, y: 0, content: () => { const t = Date.now(); while (Date.now() - t < 30) ; return 'x' + x(); } })] })";
    let mut c = Case::new(&(param("x", 0.) + &program("one", "a: $x", ADDS) + &program("slow", "x: $x", slow)
        + &program("copy", "x: get(get($slow, 'data', record()), 'v', 0)", "({ x }) => ({ outputs: { v: () => x() } })")
        + &program("two", "a: $x, d: get(get($copy, 'data', record()), 'v', 0)", "({ a, d }) => ({ actions: { add: () => ({ set: { a: d() + 1 } }) } })")));
    c.call("one", "add");
    c.call("two", "add");
    c.rest();
    assert_eq!(c.num("x", "let.value"), 2.);
}

#[test]
fn an_input_that_fails_for_a_moment_costs_no_click() {
    let mut c = Case::new(&(param("y", 0.) + r#"<let id="$name" name="name" value="{= 'a'}"/>"# + &program("of", "name: $name", "({ name }) => ({ outputs: { all: () => ({ [name()]: 5 }) } })")
        + &program("p", "y: $y, u: get(get(get($of, 'data', record()), 'all', record(a: 0, b: 0)), $name)", "({ y, u }) => ({ actions: { take: () => ({ set: { y: u() } }) } })")));
    c.edit(r#"<set id="$name" value="{= 'b'}"/>"#);
    c.call("p", "take");
    c.rest();
    assert_eq!(c.num("y", "let.value"), 5.);
}

/// A text that says `of`'s output `out`.
fn says(name: &str, of: &str, out: &str) -> String { format!(r#"<text in="$c" id="${name}" name="{name}" x="0" y="0" content="{{= get(get(${of}, 'data', record()), '{out}', 'none')}}"/>"#) }

#[test]
fn a_hand_that_drags_on_from_a_value_that_hangs_brings_the_program_back() {
    for input in ["$x", "get(get($a, 'data', record()), 'v', 0)"] {
        let mut c = Case::new(&(param("x", 1.) + &program("a", "a: $x", "({ a }) => ({ outputs: { v: () => a() } })")
            + &program("b", &format!("u: {input}"), "({ u }) => ({ outputs: { w: () => { while (u() === 90) ; return 'u' + u(); } } })") + &says("t", "b", "w")));
        for v in [90, 60, 3] {
            c.edit(&format!(r#"<set id="$x" value="{v}"/>"#));
            c.ticks(5);
        }
        c.rest();
        assert_eq!((c.text("t", "text.content").as_str(), c.text("b", "query.error").as_str()), ("u3", ""), "{input}");
    }
}

#[test]
fn what_reads_a_program_that_hangs_keeps_its_picture_and_says_why() {
    let mut c = Case::new(&(param("x", 5.) + &param("z", 0.) + &program("a", "a: $x", "({ a }) => ({ outputs: { v: () => { while (a() === 90) ; return a(); } } })")
        + &program("b", "u: get(get($a, 'data', record()), 'v', -1), z: $z", "({ u, z }) => ({ outputs: { w: () => 'u' + u() + ' z' + z() } })") + &says("t", "b", "w")));
    c.edit(r#"<set id="$x" value="90"/>"#);
    c.rest();
    assert!(c.text("a", "query.error").contains("ran longer"), "{}", c.text("a", "query.error"));
    assert_eq!(c.text("t", "text.content"), "u5 z0");
    c.edit(r#"<set id="$z" value="7"/>"#);
    c.rest();
    // It has the last value of what it reads, or can no longer have it and says so.
    assert!(c.text("t", "text.content") == "u5 z7" || c.text("t", "text.content") == "u5 z0" && !c.text("b", "query.error").is_empty());
    c.edit(r#"<set id="$x" value="6"/>"#);
    c.rest();
    assert_eq!((c.text("t", "text.content").as_str(), c.text("b", "query.error").as_str()), ("u6 z7", ""));
}

#[test]
fn a_hidden_programs_box_is_told_when_something_shown_needs_it() {
    let mut c = Case::new(&(String::from(r#"<composition id="$d" name="B" dims="2d"/><group in="$d" id="$col" name="col" x="0" y="0" layout.mode="stack_x" layout.gap="8" layout.sizing_w="fixed" layout.sizing_h="fixed" size.w="600" size.h="60"/>
          <group in="$col" id="$s" name="s" size.w="40" size.h="40" layout.mode="stack_x" layout.sizing_w="fixed" layout.contain="both" layout_item.w="fill"><rect w="10" h="10"/></group>"#)
        + &program("p", "z: 1, _ui: record(size: list($s.size.w, $s.size.h))", "({}, ui) => ({ outputs: { w: () => 'box ' + ui.size().width } })").replace(r#"in="$c""#, r#"in="$col""#) + &says("t", "p", "w")));
    for w in [600, 400, 300] {
        c.edit(&format!(r#"<set id="$col" size.w="{w}"/>"#));
        c.rest();
        assert_eq!(c.text("t", "text.content"), format!("box {w}"));
    }
}

#[test]
fn a_program_that_is_gone_for_a_moment_keeps_its_state() {
    let mut c = Case::new(&(param("k", 1.) + &program("a", "k: $k", "({ k }) => ({ outputs: { n: () => 3 - k() } })")
        + &format!(r##"<group in="$c" id="$g" name="g" repeat.each="{{= range(0, 1, get(get($a, 'data', record()), 'n', 0) + $k)}}"><code_model name="p" model="code:js" debounce="0" source="defineModel({COUNTS})" input="{{= record(i: 1)}}"/></group>"##)));
    let g = c.ids["g"];
    let all = |c: &mut Case| -> Vec<NodeId> {
        let t = c.e.document().tree();
        let model = |n: &NodeId| t.live(*n).is_some_and(|x| x.ty.name() == "code_model");
        t.children(g).iter().filter(|n| n.is_expanded()).flat_map(|n| if model(n) { vec![*n] } else { t.children(*n).to_vec() }).collect()
    };
    let counts = |c: &mut Case, ps: &[NodeId]| ps.iter().map(|p| c.e.document().resolved(*p, "query.value".parse().unwrap()).and_then(|v| v.field("data")?.field("n")?.as_f64())).collect::<Vec<_>>();
    let ps = all(&mut c);
    assert_eq!(ps.len(), 3);
    for p in &ps { c.e.document().call_action(*p, "add", serde_json::json!({})).unwrap(); }
    c.rest();
    c.edit(r#"<set id="$k" value="0"/>"#);
    c.rest();
    for p in &ps { c.e.document().call_action(*p, "add", serde_json::json!({})).unwrap(); }
    c.rest();
    let shows = c.e.document().request_models(&ps);
    assert!(!shows.is_empty() && all(&mut c) == ps);
    c.rest();
    assert_eq!(counts(&mut c, &ps), [Some(2.); 3]);
}

#[test]
fn a_program_put_right_while_the_old_one_hangs_runs() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({ a }) => ({ outputs: { v: () => { while (a() === 90) ; return a(); } } })")+&shows("t","p","v")));
    c.edit(r#"<set id="$x" value="90"/>"#);
    c.tick();
    assert!(c.moves());
    c.edit(r#"<set id="$p" source="defineModel(({ a }) => ({ outputs: { v: () => a() + 1 } }))"/>"#);
    c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.text("p","query.error")),(91.,String::new()));
}

#[test]
fn a_look_sees_what_only_a_program_reads() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({ a }) => ({ outputs: { v: () => a(), w: () => 55 } })")+ &program("b","u: get(get($p, 'data', record()), 'v', 0)","({ u }) => ({ outputs: { w: () => u() } })")+&shows("t","b","w")));
    let id = c.ids["p"]; c.e.document().request_models(&[id]); c.rest();
    let v = c.get("p","query.value");
    assert_eq!(v.field("data").unwrap().field("v").unwrap().as_f64(),Some(1.));
}

#[test]
fn all_of_a_program_fails_with_one_of_its_outputs() {
    let mut c = Case::new(&(param("x",1.)+&param("z",0.)+ &program("p","a: $x","({ a }) => ({ outputs: { v: () => { if (a() === 2) throw new Error('bad'); return a(); } } })")+ &program("b","u: get($p, 'data', record()), z: $z","({ u, z }) => ({ outputs: { w: () => u().v ?? 42 }, actions: { copy: () => ({set:{z: u().v ?? 42}}) } })")+&shows("t","b","w")));
    assert_eq!(c.num("t","transform2d.x"),1.);
    c.edit(r#"<set id="$x" value="2"/>"#);
    c.rest();
    c.call("b","copy"); c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.num("z","let.value")),(1.,0.));
}

#[test]
fn an_edit_of_another_input_refuses_no_action() {
    let mut c = Case::new(&(param("x",1.)+&param("z",1.)+r#"<let id="$via" name="via" value="{= $z+1}"/>"#+ &program("p","a: $x, u: $via",ADDS)));
    c.call("p","add");
    c.edit(r#"<set id="$via" value="{= $z.let.value+2}"/>"#);
    c.rest();
    assert_eq!(c.num("x","let.value"),2.);
}

#[test]
fn the_order_of_inputs_is_no_other_program() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x, z: 1",COUNTS)+ &shows("t","p","n")));
    c.call("p","add"); c.rest();
    assert_eq!(c.num("t","transform2d.x"),1.);
    c.edit(r#"<set id="$p" input="{= record(z: 1, a: $x.let.value)}"/>"#);
    c.rest();
    assert_eq!(c.num("t","transform2d.x"),1.);
}

#[test]
fn an_action_that_fails_leaves_state_that_follows_state() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({ a }, ui) => {const n=ui.state(1), t=ui.state(()=>n());return {outputs:{t},actions:{save(){t.set(55)}, bad(){n.set(3); throw Error('bad') }}}}")+ &shows("t","p","t")));
    c.call("p","save"); c.rest();
    assert_eq!(c.num("t","transform2d.x"),55.);
    c.call("p","bad"); c.rest();
    assert_eq!(c.num("t","transform2d.x"),55.);
}

#[test]
fn what_a_program_reads_a_formula_reads_too() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({ a }) => ({ outputs: { v: () => a() } })")+ &program("b","u: get(get($p, 'data', record()), 'v', 0)","({ u }) => ({ outputs: { w: () => u() } })")+&shows("t","b","w")));
    c.edit(r#"<let id="$all" name="all" value="{= get($p.query.value,'data',record())}"/>"#);
    c.rest();
    let v = c.get("p","query.value");
    assert_eq!(v.field("data").unwrap().field("v").unwrap().as_f64(),Some(1.));
}

#[test]
fn what_could_not_be_sent_was_not_given() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({ a }, ui) => ({ outputs: { v: () => a() }, scene: [ui.path({key:'l',xy:()=> a() === 1 ? new Float32Array([0,0,1,1]) : new BigInt64Array(4)})] })")+&shows("t","p","v")+&program("b","u: get(get($p,'data',record()),'v',0)","({u})=>({outputs:{w:u}})")+&shows("s","b","w")));
    c.edit(r#"<set id="$x" value="2"/>"#);
    c.rest();
    c.edit(r#"<set id="$b" source="defineModel(({ u }) => ({ outputs: { w: () => u()+10 } }))"/>"#); c.rest();
    assert_eq!(c.num("t","transform2d.x")+10.,c.num("s","transform2d.x"));
}

#[test]
fn a_program_put_right_while_the_old_one_is_made_runs() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({ a }) => ({ outputs: { v: () => a() } })")+&shows("t","p","v")));
    c.edit(r#"<set id="$p" source="defineModel(()=>{const t=Date.now();while(Date.now()-t &lt; 120);throw Error('bad setup')})"/>"#);
    c.tick(); assert!(c.moves());
    c.edit(r#"<set id="$p" source="defineModel(({ a }) => ({ outputs: { v: () => a() + 1 } }))"/>"#);
    c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.text("p","query.error")),(2.,String::new()));
}

#[test]
fn an_answer_without_its_turns_is_refused() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({ a }) => ({ outputs: { v: () => a() } })")+&shows("t","p","v")));
    c.edit(r#"<set id="$x" value="2"/>"#);
    let batch = c.e.document().hand_out(20.).unwrap();
    let mut bytes = vec![0]; bytes.extend((batch.run as u32).to_le_bytes());
    assert!(c.e.document().take_in(&bytes).is_err());
    c.rest();
    assert!(c.num("t","transform2d.x")==2. || !c.text("p","query.error").is_empty(), "silently stale {:?}",c.text("p","query.status"));
}

#[test]
fn a_hidden_clock_lets_the_page_rest() {
    let mut c = Case::new(&(param("x",0.)+r#"<composition id="$d" name="B" dims="2d"/>"#+ &program("p","a: $x","({a},ui)=>{ui.tick(()=>{}, {while:()=>a()===1});return {outputs:{v:a}}}")+ &shows("t","p","v")));
    c.edit(r#"<set id="$x" value="1"/>"#);
    c.ticks(5);
    c.e.message(Request::SetPanelViewport {id:"main".into(),kind:"composition".into(),composition:"B".into(),x:0.,y:0.,w:800.,h:600.});
    c.rest();
    let wake = c.e.document().advance(100.).wake;
    assert!(!wake.continuous);
}

#[test]
fn all_of_a_program_that_cannot_run_is_not_a_part_of_it() {
    let mut c = Case::new(&(param("x", 1.) + &param("z", 0.) + &program("p", "a: $x", "({ a }) => ({ outputs: { v: () => a(), w: () => 5 } })") + &shows("s", "p", "v")
        + &program("b", "u: $z", "({ u }) => ({ outputs: { w: () => u().v ?? 42 } })") + &shows("t", "b", "w")));
    // It hangs on nothing, and has no input any more.
    c.edit(r#"<set id="$p" input="{= record(a: fail($x))}"/>"#);
    c.edit(r#"<set id="$b" input="{= record(u: get($p.query.value, 'data', record()))}"/>"#);
    c.rest();
    assert!(c.text("b", "query.error").contains("come yet"), "{} {}", c.num("t", "transform2d.x"), c.text("b", "query.error"));
}

/// Programs in a chain; `p`'s box is what they leave, by a formula.
fn formula_box(n: usize) -> (f64, f64) {
    let mut xml = param("x", 1.);
    let mut left = "900".to_owned();
    for i in 0..n {
        let from = if i == 0 { "$x".to_owned() } else { format!("get(get($a{}, 'data', record()), 'v', 0)", i - 1) };
        xml += &program(&format!("a{i}"), &format!("a: {from}"), "({ a }) => ({ outputs: { v: () => a() } })");
        left += &format!(" - get(get($a{i}, 'data', record()), 'v', 0)");
    }
    xml += &format!(r#"<let id="$w" name="w" value="{{= {left}}}"/>"#);
    xml += &program("p", "_ui: record(size: list($w, 20))", "({}, ui) => ({ outputs: { w: () => ui.size().width } })");
    xml += &shows("t", "p", "w");
    let mut c = Case::new(&xml);
    c.edit(r#"<set id="$x" value="12"/>"#);
    c.rest();
    (c.num("t", "transform2d.x"), c.num("w", "let.value"))
}
#[test]
fn a_box_that_a_formula_makes_of_a_chain_is_right_at_rest() { for n in 1..6 { let (thinks, is) = formula_box(n); assert_eq!(thinks, is, "{n} programs"); } }
/// The same in a row, whose texts do not glide.
fn row_box(n: usize) -> (f64, f64) {
    let mut xml = param("x", 1.) + r#"<group in="$c" id="$row" name="row" layout.mode="stack_x" layout.gap="8" layout.sizing_w="fixed" w="900"/>"#;
    for i in 0..n {
        let from = if i == 0 { "$x".to_owned() } else { format!("get(get($a{}, 'data', record()), 'v', 0)", i - 1) };
        xml += &program(&format!("a{i}"), &format!("a: {from}"), "({ a }) => ({ outputs: { v: () => a(), t: () => 'x'.repeat(a()) } })");
        xml += &format!(r#"<text in="$row" id="$t{i}" name="t{i}" content="{{= get(get($a{i}, 'data', record()), 't', '')}}"/>"#);
    }
    xml += r#"<rect in="$row" id="$s" name="s" h="20" w="10" layout_item.w="fill"/>"#;
    xml += &program("p", "_ui: record(size: list($s.size.w, $s.size.h))", "({}, ui) => ({ outputs: { w: () => ui.size().width } })");
    xml += &shows("w", "p", "w");
    let mut c = Case::new(&xml);
    c.e.document().set_motion(false);
    c.edit(r#"<set id="$x" value="12"/>"#);
    c.e.document().set_motion(false);
    c.rest();
    (c.num("w", "transform2d.x"), c.num("s", "size.w"))
}
#[test]
fn a_box_beside_a_chain_is_right_at_rest() { for n in 1..6 { let (thinks, is) = row_box(n); assert_eq!(thinks, is, "{n} programs"); } }

#[test]
fn a_reader_of_all_fails_with_one_output() {
    for (input, reads) in [("get($a, 'data', record())", "({ v, w }) => ({ outputs: { s: () => 10 * v() + w() } })"), ("record(d: get($a, 'data', record()))", "({ d }) => ({ outputs: { s: () => 10 * d().v + d().w } })")] {
        let mut c = Case::new(&(param("x", 1.) + &program("a", "a: $x", "({ a }) => ({ outputs: { v: () => a(), w: () => { if (a() === 2) throw new Error('two'); return 5; } } })")
            + &format!(r##"<code_model in="$c" id="$b" name="b" model="code:js" debounce="0" source="defineModel({reads})" input="{{= {input}}}"/>"##) + &shows("t", "b", "s")));
        assert_eq!(c.num("t", "transform2d.x"), 15.);
        c.edit(r#"<set id="$x" value="2"/>"#);
        c.rest();
        assert_eq!(c.num("t", "transform2d.x"), 15.);
        assert!(c.text("b", "query.error").contains("two"), "{input}: {}", c.text("b", "query.error"));
        c.edit(r#"<set id="$x" value="3"/>"#);
        c.rest();
        assert_eq!((c.num("t", "transform2d.x"), c.text("b", "query.error")), (35., String::new()));
    }
}

#[test]
fn an_edit_in_the_turn_of_a_step_that_fails_is_drawn() {
    let src = "({ x }, ui) => { const n = ui.state(0); ui.tick(() => { if (x() === 2) throw new Error('no'); n.set(n() + 1); }, { while: () => true }); return { outputs: { x: () => x() } }; }";
    let mut c = Case::made(&(param("x", 1.) + &program("p", "x: $x", src) + &shows("t", "p", "x")));
    c.ticks(8);
    c.edit(r#"<set id="$x" value="2"/>"#);
    c.rest();
    assert_eq!(c.num("t", "transform2d.x"), 2.);
    assert!(c.text("p", "query.error").contains("no"), "{}", c.text("p", "query.error"));
    c.edit(r#"<set id="$x" value="3"/>"#);
    c.ticks(8);
    assert_eq!((c.num("t", "transform2d.x"), c.text("p", "query.error")), (3., String::new()));
}

#[test]
fn an_action_that_hangs_is_dropped_and_the_program_goes_on() {
    let mut c = Case::new(&(program("p", "kind: 'counter'", "({}, ui) => { const n = ui.state(0); return { outputs: { n: () => n() }, actions: { add: () => { n.set(n() + 1); }, slow: () => { while (true) ; } } }; }") + &shows("t", "p", "n")));
    c.call("p", "slow");
    c.rest();
    assert!(c.text("p", "query.error").contains("ran longer"), "{}", c.text("p", "query.error"));
    for _ in 0..3 { c.call("p", "add"); }
    c.rest();
    assert_eq!((c.num("t", "transform2d.x"), c.text("p", "query.error")), (3., String::new()));
}

#[test]
fn a_stroke_whose_end_is_refused_is_over() {
    let mut c = Case::new(&(param("x", 1.) + r#"<let id="$bad" name="bad" value="1"/>"# + &program("p", "a: $x, u: $bad", "({ a, u }) => ({ outputs: { a: () => a() }, actions: { drag: ({ to }) => ({ set: { a: to } }) } })") + &shows("t", "p", "a")));
    let drag = |c: &mut Case, phase: &str, to: f64| { let id = c.ids["p"]; c.e.document().call_action(id, "drag", serde_json::json!({"phase": phase, "to": to})).unwrap(); };
    drag(&mut c, "move", 50.);
    c.rest();
    assert_eq!(c.num("t", "transform2d.x"), 50.);
    c.edit(r#"<set id="$bad" value="{= get(record(), 'none')}"/>"#);
    drag(&mut c, "end", 60.);
    c.rest();
    c.edit(r#"<set id="$bad" value="2"/>"#);
    c.rest();
    assert_eq!((c.num("t", "transform2d.x"), c.num("x", "let.value")), (1., 1.));
}

#[test]
fn a_refused_click_takes_nothing_back_of_the_one_before() {
    let mut c = Case::new(&(param("x", 1.) + &param("bad", 1.) + &program("p", "a: $x, u: $bad", "({a},ui)=>{const n=ui.state(0);return {outputs:{n},actions:{bump(){n.set(n()+1);return {set:{a:a()+1}}}}}}") + &shows("t","p","n")));
    c.call("p","bump"); c.rest();
    assert_eq!((c.num("x","let.value"),c.num("t","transform2d.x")),(2.,1.));
    c.edit(r#"<set id="$bad" value="{= get(record(), 'none')}"/>"#);
    c.rest(); c.call("p","bump"); c.rest();
    c.edit(r#"<set id="$bad" value="2"/>"#); c.rest();
    assert_eq!((c.num("x","let.value"),c.num("t","transform2d.x")),(2.,1.));
}

#[test]
fn who_reads_all_of_a_program_keeps_it_when_that_hangs() {
    let mut c = Case::new(&(param("x",1.)+&param("z",0.)+ &program("p","a: $x","({ a }) => ({ outputs: { v: () => { while (a() === 2); return a(); } } })")+ &program("b","u: get($p, 'data', record()), z: $z","({ u, z }) => ({ outputs: { w: () => u().v ?? 42 }, actions: { copy: () => ({set:{z: u().v ?? 42}}) } })")+&shows("t","b","w")));
    assert_eq!(c.num("t","transform2d.x"),1.);
    c.edit(r#"<set id="$x" value="2"/>"#); c.rest();
    c.call("b","copy"); c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.num("z","let.value")),(1.,1.));
}

#[test]
fn a_blocked_clock_lets_the_page_rest() {
    let mut c = Case::made(&(param("x",1.)+ &program("p","a: $x","({a},ui)=>{ui.tick(()=>{});return {outputs:{v:a}}}")+ &shows("t","p","v")));
    c.ticks(5);
    c.edit(r#"<set id="$x" value="{= get(record(), 'none')}"/>"#); c.rest();
    assert!(!c.text("p","query.error").is_empty());
    assert!(!c.e.document().advance(100.).wake.continuous);
}

#[test]
fn an_answer_of_another_program_is_refused() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({ a }) => ({ outputs: { v: () => a() } })")+&shows("t","p","v")));
    c.edit(r#"<set id="$x" value="2"/>"#);
    let batch = c.e.document().hand_out(20.).unwrap();
    let mut bytes = vec![0]; bytes.extend((batch.run as u32).to_le_bytes());
    let other=c.ids["t"].to_string();
    bytes.push(1);bytes.extend([0;4]);bytes.extend((other.len() as u32).to_le_bytes());bytes.extend(other.as_bytes());bytes.extend([0;13]);
    let r=c.e.document().take_in(&bytes);
    c.rest();
    assert!(r.is_err() || c.num("t","transform2d.x")==2. || !c.text("p","query.error").is_empty(), "{r:?} silently stale {:?} {:?}",c.text("p","query.status"),c.num("t","transform2d.x"));
}

#[test]
fn actions_of_two_sources_do_not_go_together() {
    let mut c = Case::new(&(program("p","z: 1",COUNTS)+ &shows("t","p","n")));
    c.call("p","add");
    c.edit(r#"<set id="$p" source="defineModel(()=>({ actions:{add(){}} }))"/>"#);
    c.call("p","add");
    c.edit(&format!(r#"<set id="$p" source="defineModel({COUNTS})"/>"#));
    c.rest();
    assert_eq!(c.num("t","transform2d.x"),1.);
}

#[test]
fn an_array_of_another_kind_is_another() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({a})=>({outputs:{v:()=>a()===1?[1,2]:new Float32Array([1,2])}})")+ &program("b","u: get(get($p,'data',record()),'v',0)","({u})=>({outputs:{w:()=>ArrayBuffer.isView(u())?2:1}})")+&shows("t","b","w")));
    assert_eq!(c.num("t","transform2d.x"),1.);
    c.edit(r#"<set id="$x" value="2"/>"#); c.rest();
    assert_eq!(c.num("t","transform2d.x"),2.);
}

#[test]
fn an_edit_by_facet_stands() {
    let mut c = Case::new(&(String::from(r#"<rect id="$r" name="r" in="$c" w="100" h="100" corners.tl="1"/>"#)+ &program("p","a: $r.corners.tl",ADDS)));
    c.call("p","add");
    let id=c.ids["r"];
    let ops=vec![Op::RemoveFacet{id,kind:facet::FacetKind::Corners},Op::AddFacet{id,facet:facet::Facet::Corners(Box::new(facet::Corners{tl:Slot::Const(Value::Number(10.)),..Default::default()}))}];
    c.e.document().apply(TransactionInput { label:"t".into(),actor:Actor::Human,ts:0,idempotency_key:None,ops,exact:false }).unwrap();
    assert_eq!(c.num("r","corners.tl"),10.);
    c.rest();
    assert_eq!(c.num("r","corners.tl"),10.);
}

#[test]
fn a_failure_in_a_list_is_seen() {
    let mut c = Case::new(&(param("x",1.)+&param("z",0.)+ &program("p","a: $x","({ a }) => ({ outputs: { v: () => { if (a() === 2) throw Error('bad'); return a(); } } })")+ &program("b","u: list(get($p, 'data', record())), z: $z","({ u, z }) => ({ outputs: { w: () => u()[0].v ?? 42 }, actions: { copy: () => ({set:{z: u()[0].v ?? 42}}) } })")+&shows("t","b","w")));
    assert_eq!(c.num("t","transform2d.x"),1.);
    c.edit(r#"<set id="$x" value="2"/>"#); c.rest();
    c.call("b","copy"); c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.num("z","let.value")),(1.,0.));
}

#[test]
fn who_reads_all_of_a_program_again_has_it_as_it_is() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x","({a})=>({outputs:{v:a}})")+r#"<let id="$all" name="all" value="{= get($p, 'data', record())}"/>"#+ &program("b","u: get($p,'data',record())","({u})=>({outputs:{w:()=>u().v??42}})")+&shows("t","b","w")));
    assert_eq!(c.num("t","transform2d.x"),1.);
    c.edit(r#"<set id="$b" input="{= record(u: record(v: 7))}"/>"#); c.rest();
    c.edit(r#"<set id="$x" value="2"/>"#); c.rest();
    c.edit(r#"<set id="$b" input="{= record(u: get($p.query.value, 'data', record()))}"/>"#); c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.text("b","query.error")),(2.,String::new()));
}

const BOTH: &str = "({ a, u }, ui) => { const n = ui.state(0); return { outputs: { n: () => n() }, actions: { add: () => { n.set(n() + 1); return { set: { a: a() + 1 } }; } } }; }";
#[test]
fn a_write_that_breaks_its_own_input_stands_when_the_next_click_is_refused() {
    let mut c = Case::new(&(param("x", 1.) + r#"<let id="$u" name="u" value="{= get(record(k: 1), $x == 2 ? 'zz' : 'k')}"/>"# + &program("p", "a: $x, u: $u", BOTH) + &shows("t", "p", "n")));
    c.call("p", "add");
    c.rest();
    c.call("p", "add");
    c.rest();
    c.edit(r#"<set id="$x" value="3"/>"#);
    c.rest();
    assert_eq!(c.num("t", "transform2d.x"), 1.);
}

#[test]
fn a_loss_drops_the_actions_that_went_and_no_other() {
    // One was called while the program hung on its input.
    let mut c = Case::new(&(param("x", 1.) + &param("y", 0.) + &program("p", "a: $x, y: $y", "({ a, y }) => ({ outputs: { v: () => { while (a() === 90) ; return a(); } }, actions: { add: () => ({ set: { y: y() + 1 } }) } })") + &shows("t", "p", "v")));
    c.edit(r#"<set id="$x" value="90"/>"#);
    c.tick();
    c.call("p", "add");
    c.edit(r#"<set id="$x" value="3"/>"#);
    c.rest();
    assert_eq!((c.num("y", "let.value"), c.num("t", "transform2d.x"), c.text("p", "query.error")), (1., 3., String::new()));
}

#[test]
fn a_stroke_into_what_hangs_costs_a_loss_and_not_one_for_each_move() {
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", "({ a }) => ({ outputs: { a: () => a() }, actions: { drag: ({ to }) => { while (to >= 90) ; return { set: { a: to } }; } } })") + &shows("t", "p", "a")));
    let drag = |c: &mut Case, phase: &str, to: f64| { let id = c.ids["p"]; c.e.document().call_action(id, "drag", serde_json::json!({"phase": phase, "to": to})).unwrap(); };
    let asks = c.asks.get();
    for i in 0..30 { drag(&mut c, "move", 80. + i as f64); c.ticks(1); }
    drag(&mut c, "end", 5.);
    let start = std::time::Instant::now();
    while c.moves() && start.elapsed().as_secs() < 20 { c.ticks(1); }
    // The end may have gone with a move that hangs, and is lost with it. That is said.
    let x = c.num("x", "let.value");
    assert_eq!(c.num("t", "transform2d.x"), x);
    assert!(x == 5. || x == 1. && c.text("p", "query.error").contains("ran longer"), "{x} {:?}", c.text("p", "query.error"));
    assert!(c.asks.get() - asks < 40, "{} batches", c.asks.get() - asks);
}

#[test]
fn an_action_that_hangs_says_so_though_its_program_reads_another() {
    let mut c = Case::new(&(param("x", 1.) + &program("a", "a: $x", "({ a }) => ({ outputs: { v: () => a() } })")
        + &program("p", "u: get(get($a, 'data', record()), 'v', 0)", "({ u }) => ({ outputs: { v: () => u() }, actions: { slow: () => { while (true) ; } } })") + &shows("t", "p", "v")));
    c.call("p", "slow");
    c.rest();
    assert!(c.text("p", "query.error").contains("ran longer"), "{:?}", c.text("p", "query.error"));
}

#[test]
fn who_reads_all_of_a_program_reads_no_part_of_it_after_a_loss() {
    let mut c = Case::new(&(param("x", 1.) + &param("z", 0.) + &program("p", "a: $x", "({ a }) => ({ outputs: { v: () => { while (a() === 90) ; return a(); }, w: () => 5 } })") + &shows("s", "p", "v")
        + &program("b", "u: get($p, 'data', record()), z: $z", "({ u, z }) => ({ outputs: { w: () => u().w ?? 42 }, actions: { copy: () => ({ set: { z: u().w ?? 42 } }) } })") + &shows("t", "b", "w")));
    c.edit(r#"<set id="$x" value="90"/>"#);
    c.rest();
    c.call("b", "copy");
    c.rest();
    assert_eq!((c.num("t", "transform2d.x"), c.num("z", "let.value")), (5., 5.));
}

#[test]
fn a_step_that_failed_and_goes_on_is_not_said_any_more() {
    // By what a clock gives, and by a box that comes after the edit.
    let clock = "({}, ui) => { const n = ui.state(0); ui.tick(() => n.set(n() + 1), { while: () => n() < 20 }); return { outputs: { n: () => n() } }; }";
    let mut c = Case::made(&(program("a", "z: 1", clock)
        + &program("b", "u: get(get($a, 'data', record()), 'n', 0)", "({ u }, ui) => { const m = ui.state(0); ui.tick(() => { if (u() === 3) throw new Error('three'); m.set(m() + 1); }, { while: () => m() < 40 }); return { outputs: { m: () => m() } }; }") + &shows("t", "b", "m")));
    c.ticks(70);
    c.rest();
    assert_eq!((c.num("t", "transform2d.x"), c.text("b", "query.error")), (40., String::new()));
    let mut c = Case::made(&(param("x", 10.)
        + &program("b", "x: $x, _ui: record(size: list(10 + get(get($b, 'data', record()), 'w', 0), 10))", "({ x }, ui) => { const m = ui.state(0); ui.tick(() => { if (ui.size().width < x()) throw new Error('narrow'); m.set(m() + 1); }, { while: () => m() < 40 }); return { outputs: { m: () => m(), w: () => x() } }; }").replace("debounce=", "initial=\"{= record(data: record(w: 10))}\" debounce=") + &shows("t", "b", "m")));
    c.ticks(8);
    c.edit(r#"<set id="$x" value="200"/>"#);
    c.ticks(50);
    c.rest();
    assert_eq!((c.num("t", "transform2d.x"), c.text("b", "query.error")), (40., String::new()));
}

#[test]
fn an_answer_that_is_refused_after_its_actions_are_done_drops_no_other() {
    let mut c = Case::new(&(program("p", "z: 1", COUNTS) + &shows("t", "p", "n")));
    c.call("p", "add");
    c.call("p", "add");
    let batch = c.e.document().hand_out(20.).unwrap();
    c.call("p", "add");
    let id = c.ids["p"].to_string();
    // Two actions are done, and the shapes stand where there are none.
    let mut bytes = vec![0];
    bytes.extend((batch.run as u32).to_le_bytes());
    bytes.extend([1, 0, 0, 0, 0]);
    bytes.extend((id.len() as u32).to_le_bytes());
    bytes.extend(id.as_bytes());
    for n in [2u32, 0, 0] { bytes.extend(n.to_le_bytes()); }
    bytes.push(16);
    for n in [99u32, 1, 0] { bytes.extend(n.to_le_bytes()); }
    assert!(c.e.document().take_in(&bytes).is_err());
    c.rest();
}

#[test]
fn a_typed_array_after_a_list_is_told_though_a_formula_reads_it_too() {
    let mut c = Case::new(&(param("x",1.)+&param("z",0.)+&program("p","a: $x","({a})=>({outputs:{v:()=>a()===1?[1,2]:new Float32Array([1,2])}})")+r#"<let id="$all" name="all" value="{= get($p, 'data', record())}"/>"#+ &program("b","u: get(get($p,'data',record()),'v',0), z: $z","({u})=>({outputs:{w:()=>ArrayBuffer.isView(u())?2:1},actions:{copy:()=>({set:{z:ArrayBuffer.isView(u())?2:1}})}})")+&shows("t","b","w")));
    assert_eq!(c.num("t","transform2d.x"),1.);
    c.edit(r#"<set id="$x" value="2"/>"#); c.rest(); c.call("b","copy"); c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.num("z","let.value")),(2.,2.));
}

#[test]
fn a_box_that_another_program_gives_is_told() {
    let mut c = Case::new(&(param("x",100.)+&program("p","a: $x","({a})=>({outputs:{v:()=>[a(),10]}})")+&program("b","_ui: record(size: get(get($p,'data',record()),'v',0))","({},ui)=>({outputs:{w:()=>ui.size().width}})")+&shows("t","b","w")));
    assert_eq!((c.num("t","transform2d.x"),c.text("b","query.error")),(100.,String::new()));
}

#[test]
fn an_answer_with_more_actions_than_were_asked_is_refused() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x",ADDS)));
    c.call("p","add");
    let b=c.e.document().hand_out(20.).unwrap();
    assert_eq!(b.turns[0].actions.len(),1);
    c.call("p","add");
    let mut a=query::live::Answer::of(b.turns[0].node); a.acted=2;
    a.action=Some(("add".to_string(),serde_json::json!({"a":2})));
    let result=c.e.document().take_turns(b.run,vec![a]);
    c.rest();
    assert!(result.is_err(),"{result:?} x={}",c.num("x","let.value"));
}

#[test]
fn nothing_of_an_answer_is_taken_when_a_part_of_it_is_wrong() {
    let mut c = Case::new(&(param("x",1.)+&param("y",3.)+ &program("p","a: $x,y: $y",ADDS)+&program("q","a: $y",ADDS)));
    c.call("p","add"); c.edit(r#"<set id="$y" value="4"/>"#);
    let b=c.e.document().hand_out(20.).unwrap();
    assert_eq!(b.turns[0].actions.len(),1); assert_eq!(b.turns.len(),2);
    let mut a=query::live::Answer::of(b.turns[0].node); a.acted=1;
    a.action=Some(("add".to_string(),serde_json::json!({"a":2})));
    let wrong=query::live::Answer::of(b.turns[0].node);
    let result=c.e.document().take_turns(b.run,vec![a,wrong]);
    assert!(result.is_err());
    assert_eq!(c.num("x","let.value"),1.);
}

#[test]
fn an_output_with_too_many_fields_fails_alone() {
    let mut c = Case::new(&(param("x",1.)+&program("p","a: $x","({a},ui)=>{const n=ui.state(0);return {actions:{add(){n.set(n()+1)}},outputs:{v:()=>a()+n(),huge:()=>Object.fromEntries(Array.from({length:65536},(_,i)=>[i,i]))}}}")+ &shows("t","p","v")));
    c.call("p","add"); c.rest(); assert_eq!(c.num("t","transform2d.x"),2.);
    let id = c.ids["p"]; c.e.document().request_models(&[id]); c.rest();
    let e=c.text("p","query.error");
    c.edit(r#"<set id="$x" value="2"/>"#); c.rest();
    assert_eq!((e,c.num("t","transform2d.x")),(String::new(),3.));
}

#[test]
fn what_comes_back_after_an_action_was_called_stands() {
    let mut c = Case::new(&(param("x",1.)+&program("p","a: $x",ADDS)));
    c.call("p","add");
    c.edit(r#"<delete id="$x"/>"#);
    c.e.document().undo(0).unwrap().unwrap();
    c.rest();
    assert_eq!(c.num("x","let.value"),1.);
}

#[test]
fn session_state_that_changes_lets_a_stopped_program_run_again() {
    let mut c = Case::new(&(String::from(r#"<let id="$x" name="x" keep="session" value="1"/>"#)+ &program("p","a: $x","({a})=>({outputs:{v:()=>{while(a()===90);return a()}}})")+ &shows("t","p","v")));
    let leaf=expr::Leaf{node:c.ids["x"],path:"let.value".parse().unwrap()};
    c.e.document().set_state(leaf, Value::Number(90.)).unwrap(); c.rest();
    assert!(c.text("p","query.error").contains("ran longer"));
    c.e.document().set_state(leaf, Value::Number(3.)).unwrap(); c.rest();
    assert_eq!((c.num("x","let.value"),c.num("t","transform2d.x"),c.text("p","query.error")),(3.,3.,String::new()));
}

#[test]
fn an_edit_that_was_refused_refuses_no_action() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x",ADDS)));
    c.call("p","add");
    let id=c.ids["x"];
    let ops=vec![Op::Set{id,path:"let.value".parse().unwrap(),slot:Slot::Const(Value::Number(5.))},Op::RemoveFacet{id,kind:facet::FacetKind::Corners}];
    assert!(c.e.document().apply(TransactionInput { label:"t".into(),actor:Actor::Human,ts:0,idempotency_key:None,ops,exact:false }).is_err());
    assert_eq!(c.num("x","let.value"),1.);
    c.rest();
    assert_eq!((c.num("x","let.value"),c.text("p","query.error")),(2.,String::new()));
}

#[test]
fn what_was_made_again_after_an_action_was_called_stands() {
    let mut c = Case::new(&(param("x",1.)+ &program("p","a: $x",ADDS)));
    c.call("p","add");
    let id=c.ids["x"];
    let mut v=facet::Let::default(); v.value=Slot::Const(Value::Number(17.));
    let ops=vec![Op::Delete{id},Op::Create{id,ty:TypeId::lookup("let").unwrap(),parent:None,order:OrderKey::first(),facets:vec![facet::Facet::Let(Box::new(v))]}];
    c.e.document().apply(TransactionInput { label:"t".into(),actor:Actor::Human,ts:0,idempotency_key:None,ops,exact:false }).unwrap();
    assert_eq!(c.num("x","let.value"),17.);
    c.rest();
    assert_eq!(c.num("x","let.value"),17.);
}

#[test]
fn an_output_that_never_came_is_forgotten() {
    let mut c = Case::new(&(param("x",1.)+&param("z",0.)+&program("p","a: $x","({a})=>({outputs:{v:a}})")+ &shows("s","p","v")+&program("b","u: get(get($p,'data',record()),'v',0),z: $z","({u,z})=>({outputs:{w:()=>u()?.v??u()},actions:{copy:()=>({set:{z:u().v}})}})")+&shows("t","b","w")));
    assert_eq!(c.num("t","transform2d.x"),1.);
    c.edit(r#"<set id="$x" value="{= get(record(), 'none')}"/>"#); c.rest();
    c.edit(r#"<set id="$b" input="{= record(u:get(get($p.query.value,'data',record()),'missing',77),z:$z.let.value)}"/>"#); c.rest();
    c.edit(r#"<set id="$b" input="{= record(u:get($p.query.value,'data',record()),z:$z.let.value)}"/>"#);
    c.edit(r#"<set id="$x" value="2"/>"#); c.rest(); c.call("b","copy"); c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.num("z","let.value"),c.text("b","query.error")),(2.,2.,String::new()));
}

#[test]
fn a_typed_array_is_one_after_a_loss() {
    let mut c = Case::new(&(param("x",1.)+&param("z",0.)+&program("p","a: $x","({a})=>({outputs:{v:()=>{while(a()===90);return new Float32Array([1,2])}}})")+r#"<let id="$all" name="all" value="{= get($p, 'data', record())}"/>"#+ &program("b","u: get(get($p,'data',record()),'v',0), z: $z","({u})=>({outputs:{w:()=>ArrayBuffer.isView(u())?2:1},actions:{copy:()=>({set:{z:ArrayBuffer.isView(u())?2:1}})}})")+&shows("t","b","w")));
    assert_eq!(c.num("t","transform2d.x"),2.);
    c.edit(r#"<set id="$x" value="90"/>"#); c.rest(); c.call("b","copy"); c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.num("z","let.value")),(2.,2.));
}

#[test]
fn an_output_that_nobody_waits_for_any_more_is_forgotten() {
    let mut c = Case::new(&(param("x",1.)+&param("z",0.)+&program("p","a: $x","({a})=>({outputs:{v:a}})")+ &shows("s","p","v")+&program("b","u: get(get($p,'data',record()),'v',0),z: $z","({u,z})=>({outputs:{w:()=>u()?.v??u()},actions:{copy:()=>({set:{z:u().v}})}})")+&shows("t","b","w")));
    c.edit(r#"<set id="$b" input="{= record(u:get(get($p.query.value,'data',record()),'missing',77),z:$z.let.value)}"/>"#); c.rest();
    assert_eq!(c.num("t","transform2d.x"),77.);
    c.edit(r#"<set id="$b" input="{= record(u:get($p.query.value,'data',record()),z:$z.let.value)}"/>"#);
    c.edit(r#"<set id="$x" value="2"/>"#); c.rest(); c.call("b","copy"); c.rest();
    assert_eq!((c.num("t","transform2d.x"),c.num("z","let.value"),c.text("b","query.error")),(2.,2.,String::new()));
}

#[test]
fn session_state_that_changes_lifts_what_was_refused() {
    let mut c = Case::new(&(String::from(r#"<let id="$x" name="x" keep="session" value="1"/>"#)+ &program("p","a: $x","({a})=>({outputs:{v:a},actions:{bad(){throw Error('fail')}}})")+ &shows("t","p","v")));
    let leaf=expr::Leaf{node:c.ids["x"],path:"let.value".parse().unwrap()};
    c.call("p","bad"); c.rest();
    c.e.document().set_state(leaf, Value::Number(3.)).unwrap(); c.rest();
    assert_eq!((c.num("x","let.value"),c.num("t","transform2d.x"),c.text("p","query.error")),(3.,3.,String::new()));
}

#[test]
fn an_action_that_sets_a_typed_array_is_refused_and_a_stroke_of_it_shows_nothing() {
    let mut c = Case::new(&(r#"<let id="$l" name="l" value="1 2 3"/>"#.to_owned() + &program("p", "a: $l", "({ a }, ui) => { const s = ui.state(() => a().length * 0); return { outputs: { n: () => a().length ?? -1, s: () => s() }, actions: { up: () => { s.set(s() + 1); }, drag: () => ({ set: { a: new Float32Array(a()) } }), put: () => ({ set: { a: [4, 5] } }) } }; }") + &shows("t", "p", "n") + &shows("s", "p", "s")));
    c.call("p", "up");
    c.rest();
    let id = c.ids["p"];
    c.e.document().call_action(id, "drag", serde_json::json!({"phase": "move"})).unwrap();
    c.rest();
    assert_eq!(c.num("s", "transform2d.x"), 1.);
    assert!(c.text("p", "query.error").contains("Float32Array"));
    c.call("p", "put");
    c.rest();
    assert_eq!((c.num("t", "transform2d.x"), c.text("p", "query.error")), (2., String::new()));
}

/// Plots of parts that each read the one before, by a formula: what a change costs is the longest way through them, not how many there are.
#[test]
fn a_change_makes_a_trip_for_each_step_and_not_for_each_program() {
    for plots in [1, 6] {
        let out = |p: usize, of: &str| format!("get(get(${of}{p}, 'data', record()), 'v', 0)");
        let xml: String = (0..plots).map(|p| {
            let part = |name: &str, reads: String| program(&format!("{name}{p}"), &reads, "({ a, b }) => ({ outputs: { v: () => 1 + Math.max(a(), b()) } })");
            part("data", "a: $x, b: 0".into())
                + &part("box", format!("a: {} * 2, b: 0", out(p, "data")))
                + &["r", "z", "t"].map(|k| part(k, format!("a: {} + 1, b: 0", out(p, "box")))).concat()
                + &part("legend", format!("a: max({}, {}), b: {}", out(p, "r"), out(p, "z"), out(p, "t")))
                + &shows(&format!("s{p}"), &format!("legend{p}"), "v")
        }).collect();
        let mut c = Case::new(&(param("x", 1.) + &xml));
        let before = c.asks.get();
        c.edit(r#"<set id="$x" value="5"/>"#);
        c.rest();
        assert_eq!((c.asks.get() - before, c.num("s0", "transform2d.x")), (4, 16.), "{plots} plots");
    }
}

/// What `b` finds its input to be, by the way it comes.
fn kind_by(way: &str, gives: &str) -> String {
    let whole = way == "whole";
    let u = match way {
        "named" => "get(get($p, 'data', record()), 'v', 0)",
        "chosen" => "$x > 0 ? get(get($p, 'data', record()), 'v', 0) : 0",
        "kept" => "$l",
        "in" => "record(v: get(get($p, 'data', record()), 'v', 0), more: list($x))",
        _ => "get($p, 'data', record())",
    };
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", &format!("({{ a }}) => ({{ outputs: {{ v: () => {gives} }} }})"))
        + r#"<let id="$l" name="l" value="{= get(get($p, 'data', record()), 'v', 0)}"/>"#
        + &program("b", &format!("u: {u}"), &format!("({{ u }}) => ({{ outputs: {{ k: () => {{ const v = u(){}; return v.constructor.name + ' ' + Array.from(v).join(); }} }} }})", if whole || way == "in" { ".v" } else { "" }))
        + r#"<text in="$c" id="$t" name="t" y="0" content="{= get(get($b, 'data', record()), 'k', '')}"/>"#));
    let first = c.text("t", "text.content");
    c.edit(r#"<set id="$x" value="2"/>"#);
    c.rest();
    first + " | " + &c.text("t", "text.content")
}
#[test]
fn a_list_is_a_list_and_a_typed_array_the_same_kind_by_every_way() {
    for way in ["named", "chosen", "kept", "in", "whole"] {
        assert_eq!(kind_by(way, "Float32Array.of(a(), 0.5)"), "Float32Array 1,0.5 | Float32Array 2,0.5", "{way}");
        assert_eq!(kind_by(way, "Uint8Array.of(a(), 7)"), "Uint8Array 1,7 | Uint8Array 2,7", "{way}");
        assert_eq!(kind_by(way, "[a(), null, NaN, Infinity]"), "Array 1,NaN,NaN,Infinity | Array 2,NaN,NaN,Infinity", "{way}");
        assert_eq!(kind_by(way, "a() === 1 ? [1, 2] : Float64Array.of(1, 2)"), "Array 1,2 | Float64Array 1,2", "{way}");
        assert_eq!(kind_by(way, "[a(), , 2]"), "Array 1,NaN,2 | Array 2,NaN,2", "{way}");
        assert_eq!(kind_by(way, "['x', null, a()]"), "Array x,,1 | Array x,,2", "{way}");
    }
}
#[test]
fn a_formula_passes_a_typed_array_on_and_reads_little_of_it() {
    let get = "get(get($p, 'data', record()), 'v', 0)";
    let shows = |name: &str, of: &str| format!(r#"<let id="${name}" name="{name}" value="{{= {of}}}"/>"#);
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", "({ a }) => ({ outputs: { v: () => Float32Array.of(a(), 5, NaN, -3) } })")
        + &["len", "min", "max", "first"].map(|f| shows(f, &format!("{f}({get})"))).concat()
        + &shows("at", &format!("at({get}, 1)")) + &shows("sum", &format!("sum(series({get}))")) + &shows("twice", &format!("2 * {get}")) + &shows("map", &format!("map({get}, v => v)"))
        + r#"<path in="$c" id="$line" name="line" d="{= get(get($p, 'data', record()), 'v', 0)}"/>"#));
    assert_eq!(["len", "min", "max", "first", "at"].map(|n| c.num(n, "let.value")), [4., -3., 5., 1., 5.]);
    assert!(c.num("sum", "let.value").is_nan());
    let page = c.e.document().problem_notes().iter().map(|n| format!("{n:?}")).collect::<String>();
    assert!(page.matches("does not work on a typed array").count() >= 2, "{page}");
    assert!(matches!(c.get("line", "path.d"), Value::Geometry(_)));
}
/// A typed array that goes on through formulas is named, and its numbers are not sent back.
#[test]
fn a_typed_array_that_only_passes_through_the_document_is_not_sent_to_the_worker() {
    let many = "Float64Array.from({ length: 5000 }, (_, i) => i + a())";
    for list in [false, true] {
        let gives = if list { format!("Array.from({many})") } else { many.to_owned() };
        let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", &format!("({{ a }}) => ({{ outputs: {{ v: () => {gives} }} }})"))
            + &program("b", "u: $x > 0 ? get(get($p, 'data', record()), 'v', 0) : 0", "({ u }) => ({ outputs: { n: () => u()[4999] } })") + &shows("t", "b", "n")));
        let before = c.told.get();
        c.edit(r#"<set id="$x" value="2"/>"#);
        c.rest();
        assert_eq!(c.num("t", "transform2d.x"), 5001.);
        assert_eq!(c.told.get() - before > 40_000, list, "{} bytes", c.told.get() - before);
    }
}

#[test]
fn a_typed_array_is_written_nowhere_in_a_document() {
    let v = "get(get($p, 'data', record()), 'v', 0)";
    let mut c = Case::new(&(param("z", 0.) + &program("p", "a: 1", "({}) => ({ outputs: { v: () => Float32Array.of(1, 2) } })") 
        + &format!(r##"<group in="$c" id="$one" name="one"><rect w="9" h="9"/><on event="click" target="$z" to="{{= {v}}}"/></group><group in="$c" id="$two" name="two"><rect w="9" h="9"/><on event="click" target="$z" to="{{= record(of: list({v}))}}"/></group><group in="$c" id="$three" name="three"><rect w="9" h="9"/><on event="click" target="$z" to="{{= series({v})}}"/></group><let id="$l" name="l" value="{{= {v}}}"/>"##)));
    c.rest();
    for name in ["one", "two"] {
        let id = c.ids[name];
        assert!(c.e.document().fire(id, "click", Actor::Human, 0).unwrap_err().contains("typed array"), "{name}");
    }
    assert_eq!(c.num("z", "let.value"), 0.);
    let id = c.ids["three"];
    c.e.document().fire(id, "click", Actor::Human, 0).unwrap();
    assert_eq!(c.get("z", "let.value").len(), Some(2));
    let saved = c.e.document().save();
    c.e.dispatch("load", &[serde_json::json!(saved)]).unwrap();
}

#[test]
fn the_arrays_of_an_output_are_found_though_its_fields_changed_places() {
    // At first it is held where the programs run, and Rust has none of it.
    let v = "get(get($p, 'data', record()), 'v', 0)";
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", "({ a }) => { const s = Float32Array.of(11), t = Uint8Array.of(22); return { outputs: { v: () => (a() === 1 ? { s, t } : { t, s }) } }; }")
        + &program("b", &format!("u: {v}"), "({ u }) => ({ outputs: { n: () => (u().s ?? u())[0] } })") + &shows("t", "b", "n")));
    assert_eq!(c.num("t", "transform2d.x"), 11.);
    let (b, p) = (c.ids["b"], c.ids["p"]);
    c.edit(&format!(r#"<set id="$x" value="2"/><set id="{b}" input="{{= record(u: get(get({p}.query.value, 'data', record()), 'v', 0).s)}}"/>"#));
    c.rest();
    assert_eq!(c.num("t", "transform2d.x"), 11.);
}

/// A program that says what is no data loses that output, and nothing else.
#[test]
fn an_output_that_cannot_be_sent_fails_alone() {
    let odd = "new (globalThis.Float16Array ?? BigInt64Array)(1)";
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", &format!("({{ a }}, ui) => {{ const n = ui.state(0); return {{ actions: {{ add() {{ n.set(n() + 1); }} }}, outputs: {{ v: () => a() + n(), odd: () => {odd} }} }}; }}")) + &shows("t", "p", "v")));
    c.call("p", "add");
    c.rest();
    let id = c.ids["p"];
    c.e.document().request_models(&[id]);
    c.rest();
    c.edit(r#"<set id="$x" value="2"/>"#);
    c.rest();
    assert_eq!(c.num("t", "transform2d.x"), 3.);
}

#[test]
fn a_program_with_too_many_outputs_takes_no_other_down() {
    let mut c = Case::new(&(program("q", "z: 1", COUNTS) + &shows("t", "q", "n") + &program("p", "z: 1", "() => ({ outputs: Object.fromEntries(Array.from({ length: 65536 }, (_, i) => ['k' + i, 1])) })")));
    c.call("q", "add");
    c.rest();
    let id = c.ids["p"];
    c.e.document().request_models(&[id]);
    c.rest();
    assert_eq!(c.num("t", "transform2d.x"), 1.);
    assert!(c.text("p", "query.error").contains("outputs"));
}

// What Opus found in the seventh round.
#[test]
fn what_asks_for_a_list_is_given_one_of_a_typed_array() {
    let v = "get(get($p, 'data', record()), 'v', 0)";
    for gives in ["Float32Array.of(a(), 5, 6)", "[a(), 5, 6]"] {
        let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", &format!("({{ a }}) => ({{ outputs: {{ v: () => {gives} }} }})"))
            + r#"<library name="library">"# + &["list(number)", "list(any)", "series"].iter().enumerate().map(|(i, ty)| format!(r#"<definition id="$d{i}" name="d{i}"><port_spec id="$ys{i}" name="ys" kind="value" dir="in" signal="1 2 3 4" datatype="{ty}"/><template notation="free"><rect name="a" w="{{= len($ys{i}.port.signal) + sum(series($ys{i}.port.signal))}}" h="4"/></template></definition>"#)).collect::<String>() + "</library>"
            + &(0..3).map(|i| format!(r#"<place id="$u{i}" def="$d{i}" in="$c" x="0" y="0" ys="{{= {v}}}"/>"#)).collect::<String>()
            + &format!(r#"<group in="$c" id="$g" name="dots" repeat.each="{{= {v}}}"><ellipse name="dot" x="{{= $g.repeat.item * 2}}" rx="2" ry="2"/></group>"#)));
        c.rest();
        for i in 0..3 {
            let u = c.ids[&format!("u{i}")];
            let d = c.e.document();
            let wide: Vec<_> = d.tree().children(u).iter().filter_map(|k| d.resolved(*k, "size.w".parse().unwrap())?.as_f64()).collect();
            assert_eq!(wide, [15.], "{gives} {i} {:?}", d.problem_notes().iter().map(|n| format!("{n:?}")).collect::<Vec<_>>());
        }
        let g = c.ids["g"];
        assert_eq!(c.e.document().tree().children(g).iter().filter(|k| k.item_of(g).is_some()).count(), 3, "{gives}");
    }
}
#[test]
fn a_plot_draws_typed_arrays_as_it_draws_lists() {
    let out = |k: &str| format!("get(get($p, 'data', record()), '{k}', list())");
    for inputs in [format!(r#"xs="{{= {}}}" ys="{{= {}}}""#, out("xs"), out("ys")), r#"data="{= get($p, 'data', record())}" xKey="xs" columns="{= list('ys')}""#.into(),
        format!(r#"xs="{{= {}}}" ys="{{= {}}}" series="{{= list(record(ys: {}))}}""#, out("xs"), out("ys"), out("ys"))] {
        let page = |gives: &str| {
            let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", &format!("({{ a }}) => ({{ outputs: {{ xs: () => {gives}.from([0, 1, 2, 3]), ys: () => {gives}.from([a(), 5, 6, 2]) }} }})"))
                + &format!(r#"<place id="$u" def="std:plot" in="$c" name="pl" x="40" y="110" w="360" h="240" {inputs}/>"#)
                + r#"<place def="std:plot_line" in="$c" name="line" w="360" h="240" frame="{= $u.frame}" dataKey="ys" xKey="xs"/><place def="std:plot_area" in="$c" name="area" w="360" h="240" frame="{= $u.frame}" high="ys" xKey="xs"/>"#));
            c.rest();
            let d = c.e.document();
            (d.problem_notes().iter().map(|n| format!("{n:?}\n")).collect::<String>(), all_drawn(d))
        };
        let (typed, list) = (page("Float32Array"), page("Array"));
        assert_eq!(typed.0, list.0, "{inputs}");
        assert!(typed.1.len() > 3 && typed.1 == list.1, "{inputs}\n{:?}\n{:?}", typed.1, list.1);
    }
}
/// What every path on the page is, copies too.
fn all_drawn(d: &iron_document::Store) -> Vec<String> {
    let mut out = Vec::new();
    let mut left: Vec<_> = d.tree().roots().to_vec();
    while let Some(n) = left.pop() {
        left.extend(d.tree().children(n).iter().copied());
        if let Some(v) = d.resolved(n, "path.d".parse().unwrap()) { out.push(format!("{v:?}")); }
    }
    out
}
#[test]
fn why_a_click_came_to_nothing_is_said_until_something_changes() {
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", ADDS) + &shows("t", "p", "a")));
    c.call("p", "add");
    // This comes after the click and before its answer, which writes to the same.
    let b = c.e.document().hand_out(20.).unwrap();
    c.edit(r#"<set id="$x" value="9"/>"#);
    wrote(&mut c, &b, 1, "");
    c.rest();
    assert_eq!(c.num("x", "let.value"), 9.);
    assert_ne!(c.text("p", "query.error"), "");
    c.edit(r#"<set id="$x" value="10"/>"#);
    c.rest();
    assert_eq!(c.text("p", "query.error"), "");
}

// What Astra found in the eighth round.
#[test]
fn a_series_made_a_series_is_that_one_and_costs_nothing() {
    let many = "Float64Array.from({ length: 100000 }, (_, i) => i + a())";
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", &format!("({{ a }}) => ({{ outputs: {{ v: () => {many} }} }})"))
        + r#"<let id="$s" name="s" value="{= series(get(get($p, 'data', record()), 'v', 0))}"/><let id="$n" name="n" value="{= sum(map(range(1, 60, 60), i => len(series($s))))}"/>"#
        + r#"<let id="$m" name="m" value="{= unit_of(series(filter(series(2 mm), x => false)))}"/>"#));
    c.rest();
    assert_eq!(c.num("n", "let.value"), 6_000_000.);
    assert_eq!(c.text("m", "let.value"), "m");
    assert_eq!(c.e.document().problem_notes().len(), 0, "{:?}", c.e.document().problem_notes());
}
/// `acted` as the worker sends it for one action that writes `a: 2`, and why something was refused.
fn wrote(c: &mut Case, b: &programs::Batch, acted: u32, why: &str) {
    let mut raw = vec![0u8];
    raw.extend((b.run as u32).to_le_bytes());
    raw.push(1);
    let text = |raw: &mut Vec<u8>, t: &str| { raw.extend(0u32.to_le_bytes()); raw.extend((t.len() as u32).to_le_bytes()); raw.extend(t.as_bytes()); };
    text(&mut raw, &b.turns[0].node.to_string());
    raw.extend(acted.to_le_bytes());
    text(&mut raw, why);
    raw.push(4);
    text(&mut raw, "add");
    text(&mut raw, "{\"a\":2}");
    c.e.document().take_in(&raw).unwrap();
}
#[test]
fn what_failed_before_a_click_that_works_is_said_no_more() {
    // Its clock's step failed in the turn in which the click was done (`live-runner.test.ts` has the worker's side).
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", ADDS) + &shows("t", "p", "a")));
    c.call("p", "add");
    let b = c.e.document().hand_out(20.).unwrap();
    wrote(&mut c, &b, 1 | 1 << 31, "bad step");
    c.rest();
    assert_eq!((c.num("t", "transform2d.x"), c.text("p", "query.error")), (2., String::new()));
    // Or a click failed in the turn before, whose answer comes after the one that works was called.
    let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", ADDS) + &shows("t", "p", "a")));
    c.call("p", "add");
    let b = c.e.document().hand_out(20.).unwrap();
    c.call("p", "add");
    let mut a = query::live::Answer::of(b.turns[0].node);
    (a.acted, a.refused) = (1, Some("oops".into()));
    c.e.document().take_turns(b.run, vec![a]).unwrap();
    c.rest();
    assert_eq!((c.num("t", "transform2d.x"), c.text("p", "query.error")), (2., String::new()));
    // Or in the same turn; what works writes to the document or not.
    let src = "({ a }, ui) => { const n = ui.state(0); return { outputs: { n: () => a() + n() }, actions: { bad() { throw new Error('oops'); }, up() { n.set(n() + 1); }, add: () => ({ set: { a: a() + 1 } }) } }; }";
    for clicks in [&["bad", "up"][..], &["bad", "add"], &["add", "bad", "up"], &["add", "bad", "add"]] {
        let mut c = Case::new(&(param("x", 1.) + &program("p", "a: $x", src) + &shows("t", "p", "n")));
        clicks.iter().for_each(|k| c.call("p", k));
        c.rest();
        assert_eq!((c.num("t", "transform2d.x"), c.text("p", "query.error")), (clicks.len() as f64, String::new()), "{clicks:?}");
        c.call("p", "bad");
        c.rest();
        assert!(c.text("p", "query.error").contains("oops"));
    }
}
#[test]
fn a_typed_array_gets_into_a_document_by_no_op() {
    let mut c = Case::new(&(program("p", "a: 1", "({}) => ({ outputs: { v: () => Float32Array.of(1, 2) } })") + r#"<let id="$l" name="l" value="{= get(get($p, 'data', record()), 'v', 0)}"/>"#));
    let (v, l, p) = (c.get("l", "let.value"), c.ids["l"], c.ids["p"]);
    assert!(matches!(v, Value::Array(_)));
    let d = c.e.document();
    let rel = Relation { id: "r990001".parse().unwrap(), from: l, to: p, rel: RelKind::References, data: [("v".to_owned(), v.clone())].into() };
    let leaf = expr::Leaf { node: l, path: "let.value".parse().unwrap() };
    for op in [Op::Link { rel }, Op::Solve { leaf, slot: Some(Slot::Const(v.clone())) }, Op::Set { id: l, path: leaf.path, slot: Slot::Const(v.clone()) }] {
        let e = d.apply(TransactionInput { label: "t".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![op], exact: true }).unwrap_err();
        assert!(format!("{e:?}").contains("typed array"), "{e:?}");
    }
}
#[test]
fn as_many_outputs_as_are_read_fit_an_answer() {
    let src = "({}, ui) => ({ outputs: Object.fromEntries(Array.from({ length: 65535 }, (_, i) => ['k' + i, i])), scene: [ui.rect({ key: 'r', x: 0, y: 0, width: 5, height: 5 })] })";
    let mut c = Case::new(&(program("q", "z: 1", COUNTS) + &shows("t", "q", "n") + &param("z", 1.) + &program("p", "z: $z", src)
        + r#"<let id="$all" name="all" value="{= get(get($p, 'data', record()), 'k7', 0)}"/>"# + &program("b", "u: get(get($p, 'data', record()), 'none', 0), v: get($p, 'data', record())", "({ u, v }) => ({ outputs: { n: () => v().k7 } })") + &shows("s", "b", "n")));
    // It is said of the one that has too many, and the others go on.
    assert!(c.text("p", "query.error").contains("65535"), "{:?}", c.text("p", "query.error"));
    c.call("q", "add");
    c.rest();
    assert_eq!(c.num("t", "transform2d.x"), 1.);
    // Once fewer are read, and it runs again, all of it is there, what it draws too.
    c.edit(r#"<set id="$b" input="{= record(u: get(get($p.query.value, 'data', record()), 'k7', 0), v: 0)}" source="defineModel(({ u }) => ({ outputs: { n: () => u() } }))"/><delete id="$all"/>"#.replace("=>", "=&gt;").as_str());
    c.edit(r#"<set id="$z" value="2"/>"#);
    c.rest();
    assert_eq!((c.num("s", "transform2d.x"), c.text("p", "query.error")), (7., String::new()));
    assert_eq!(c.get("p", "query.value").field("scene").and_then(|s| s.len()), Some(1));
}
#[test]
fn a_typed_array_is_the_same_for_both_sides() {
    let mut c = Case::new(&(program("p", "a: 1", "({}) => ({ outputs: { a: () => Float32Array.of(0, NaN, 2), b: () => Float32Array.of(-0, NaN, 2), c: () => Float32Array.of(0, NaN, 3) } })")
        + r#"<let id="$d" name="d" value="{= get($p, 'data', record())}"/><let id="$e" name="e" value="{= get($d, 'a', 0) == get($d, 'b', 1) ? 1 : 0}"/><let id="$f" name="f" value="{= get($d, 'a', 0) == get($d, 'c', 1) ? 1 : 0}"/>"#));
    assert_eq!((c.num("e", "let.value"), c.num("f", "let.value")), (1., 0.));
}

/// Its setup would see the placeholder, and may never look again (council review of the feed).
#[test]
fn a_feed_begins_with_what_a_program_said_and_not_before() {
    let feed = r#"<query in="$c" id="$f" name="f" model="feed:js" source="s" debounce="0" input="{= record(n: get(get($p, 'data', record()), 'n', 0))}" initial="{= 0}"/><text in="$c" id="$t" name="t" x="0" y="0" content="{= fmt($f)}"/>"#;
    // As the API writes it.
    let program = |source: &str| program("p", "", source).replace("debounce=", r#"initial="{= record(data: record())}" debounce="#);
    let clock = "({}, ui) => { const n = ui.state(42); ui.tick(() => n.set(n() + 1)); return { outputs: { n: () => n() } }; }";
    let still = "({}) => ({ outputs: { n: () => 42 } })";
    let constant = program(still).replace(r#"input="{= record()}""#, r#"input="1""#);
    assert!(constant.contains(r#"input="1""#));
    for (source, program) in [(still, program(still)), (still, constant), (clock, program(clock))] {
        let mut c = Case::made(&(program + feed));
        c.ticks(40);
        let fed = c.fed.borrow();
        assert!(fed[0].field("n").unwrap().as_f64().unwrap() >= 42., "{source}: {fed:?}");
        assert!(source != clock || fed.len() > 3, "it is told as the program goes on: {fed:?}");
    }
    // One that never will is not waited for.
    let mut c = Case::made(&(program("({}) => { throw new Error('no'); }") + feed));
    c.ticks(20);
    assert_eq!(c.fed.borrow().len(), 1);
}

/// The library's code: an edit of it reaches who imports it, by way of another too, and nobody else (plans/specs/library-code.md).
#[test]
fn a_program_imports_what_the_library_has() {
    let module = |id: &str, name: &str, source: &str| format!(r#"<code_model id="${id}" name="{name}" model="code:js" source="{}"/>"#, source.replace('"', "&quot;"));
    let library = format!(r#"<library id="$lib" name="library">{}{}<definition id="$d" name="Lens">{}<template notation="free"><text name="n" content="x"/></template></definition></library>"#,
        module("a", "base", "export const base = 1;"), module("b", "sum", "import { base } from 'base'; export const sum = (x) => x + base;"),
        module("k", "kernel", "export const focal = (r) => r / 2; defineModel(() => ({ outputs: { f: 7 } }));"));
    // Each says how often it was made, by a param that it is not told of again.
    let uses = |name: &str, import: &str, value: &str| program(name, "x: $x", &format!("({{ x }}) => ({{ outputs: {{ v: () => {value} }} }})")).replace("source=\"", &format!("source=\"{import} "));
    let mut c = Case::new(&(param("x", 10.) + &library
        + &uses("p", "import { sum } from 'sum';", "sum(x())") + &uses("q", "import { focal } from 'Lens'; import { trace } from 'std:motion';", "focal(x()) + typeof trace")
        + &uses("r", "import { late } from 'later';", "late") + &uses("s", "", "x()")
        + &["p", "q", "r", "s"].map(|n| shows(&format!("t{n}"), n, "v")).concat()));
    let v = |c: &mut Case, name: &str| match c.get(name, "query.value") { Value::Record { .. } => c.get(name, "query.value").field("data").and_then(|d| d.field("v")).cloned().map_or("nothing".into(), |v| v.to_string()), _ => "nothing".into() };
    let all = |c: &mut Case| ["p", "q", "r", "s"].map(|n| v(c, n));
    assert_eq!(all(&mut c), ["11", "5function", "nothing", "10"]);
    assert!(c.text("r", "query.error").contains("there is no 'later' in the library to import"), "{}", c.text("r", "query.error"));
    // By way of another; and what has nothing to do with it is not asked.
    let told = c.told.get();
    c.edit(r#"<set id="$a" source="export const base = 5;"/>"#);
    let waits = { let d = c.e.document(); d.committed_models(d.authored().version()) };
    assert!(waits.contains(&c.ids["p"]) && !waits.contains(&c.ids["s"]), "{waits:?}");
    c.rest();
    assert_eq!((v(&mut c, "p"), c.text("p", "query.error")), ("15".into(), "".into()));
    assert!(c.told.get() - told < 700, "only p is told: {}", c.told.get() - told);
    // One that comes, that goes by another name, and undone.
    c.edit(&module("l", "later", "export const late = 3;").replace("<code_model ", r#"<code_model in="$lib" "#));
    c.rest();
    assert_eq!((v(&mut c, "r"), c.text("r", "query.error")), ("3".into(), "".into()));
    c.edit(r#"<set id="$b" name="other"/>"#);
    c.rest();
    assert!(c.text("p", "query.error").contains("no 'sum'"));
    c.e.document().undo(0).unwrap().unwrap();
    c.rest();
    assert_eq!((v(&mut c, "p"), c.text("p", "query.error")), ("15".into(), "".into()));
    c.edit(r#"<set id="$k" source="export const focal = (r) =&gt; r * 3;"/>"#);
    c.rest();
    assert_eq!(v(&mut c, "q"), "30function");
    // Saved and opened again it is the same.
    let saved = c.e.document().save();
    c.e.dispatch("load", &[serde_json::json!(saved)]).unwrap();
    c.rest();
    assert_eq!(v(&mut c, "p"), "15");
}

/// A host draws a frame when the engine asks for one or an answer has come, and not else.
#[test]
fn a_clock_that_starts_with_an_answer_asks_for_frames_until_it_stops() {
    let clock = "({ to }, ui) => { const n = ui.state(0); ui.tick(() => n.set(n() + 1), { while: () => n() < to() }); return { outputs: { n: () => n() } }; }";
    let mut c = Case::new(&(param("to", 0.) + &program("p", "to: $to", clock) + &shows("t", "p", "n")));
    let mut frames = 0;
    let mut wait = |c: &mut Case| for _ in 0..150 {
        if c.e.restless() || c.m.answered() { frames += 1; c.tick(); }
        std::thread::sleep(Duration::from_millis(2));
    };
    wait(&mut c);
    c.edit(r#"<set id="$to" value="12"/>"#);
    wait(&mut c);
    let n = c.num("t", "transform2d.x");
    assert_eq!((n, c.e.restless()), (12., false), "after {frames} frames");
}

/// Its shapes and formulas are worked out as on any page, but no time goes by on it, as for a trace.
#[test]
fn a_clock_holds_on_a_page_that_is_drawn_on_demand() {
    let clock = "({ x }, ui) => { const n = ui.state(0); ui.tick(() => n.set(n() + 1)); return { outputs: { n: () => n(), x: () => x() } }; }";
    let mut c = Case::made(&(param("x", 1.) + &program("p", "x: $x", clock) + &shows("t", "p", "n") + &shows("u", "p", "x")));
    c.edit(r#"<set id="$c" composition.run="on_demand"/>"#);
    c.ticks(20);
    c.edit(r#"<set id="$x" value="2"/>"#);
    c.ticks(20);
    assert_eq!((c.num("t", "transform2d.x"), c.num("u", "transform2d.x"), c.e.restless()), (0., 2., false));
    c.edit(r#"<set id="$c" composition.run="auto"/>"#);
    c.ticks(20);
    assert!(c.num("t", "transform2d.x") > 5. && c.e.restless());
}

/// Three short stories, moment by moment, for the picture of Iron itself (`map/`): what the graph and its programs hold, and every
/// byte that goes over to the worker and back. `map/recorded.json` is what they said last; `RECORD=1` writes it anew.
struct Told { c: Case, now: f64, clock: u64, said: Vec<serde_json::Value>, held: serde_json::Map<String, serde_json::Value> }
const SHOWN: [&str; 11] = ["pitch.let.value", "gap.let.value", "ruler.size.w", "A.query.input", "A.query.value", "B.query.input", "B.query.value", "total.let.value", "dot.transform2d.x", "bar.size.w", "label.text.content"];
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
impl Told {
    fn new() -> Told {
        let xml = param("pitch", 2.) + &param("gap", 5.) + r#"<rect in="$c" id="$ruler" name="ruler" x="0" y="0" w="{= 40 * $pitch}" h="10"/>"#
            + &program("A", "pitch: $pitch, gap: $gap", "({ pitch, gap }, ui) => { const clicks = ui.state(0), v = ui.derived(() => pitch() * gap() + clicks()); return { outputs: { v }, actions: { add: () => { clicks.set(clicks() + 1); return { set: { pitch: pitch() + 1 } }; } }, scene: ui.rect({ key: 'bar', x: 0, y: 0, width: v, height: 10 }) }; }")
            + &program("B", "u: get(get($A, 'data', record()), 'v', 0)", "({ u }, ui) => { const w = ui.derived(() => u() + 1); return { outputs: { w }, scene: ui.text({ key: 'label', x: 0, y: 20, content: () => 'A gives ' + u() }) }; }")
            + r#"<let id="$total" name="total" value="{= 2 * get(get($B, 'data', record()), 'w', 0)}"/><ellipse in="$c" id="$dot" name="dot" x="{= $total}" y="40" rx="4" ry="4"/>
                 <group in="$c" id="$sa" name="shapes of A" repeat.each="{= get($A, 'scene', list())}"><rect name="bar"/></group><group in="$c" id="$sb" name="shapes of B" repeat.each="{= get($B, 'scene', list())}"><text name="label" content=""/></group>"#;
        let c = Case::new(&xml);
        let said = c.sent.borrow().iter().map(|b| serde_json::json!({ "at": "before", "bytes": hex(b) })).collect();
        Told { c, now: 1000., clock: 0, said, held: Default::default() }
    }
    /// What is another since the last moment, and which cells ran for it, in order.
    fn say(&mut self, at: &str) {
        use serde_json::{Value, json};
        let s = self.c.e.document().shown();
        let all = s["cells"].as_array().unwrap();
        let name = |c: &Value| c["leaf"].as_str().filter(|n| SHOWN.contains(n)).map(str::to_owned);
        let of = |n: &Value| all.iter().find(|c| c["n"] == *n).and_then(name);
        let mut ran: Vec<_> = all.iter().filter(|c| c["ran"].as_u64().unwrap() > self.clock).filter_map(|c| Some((c["ran"].as_u64()?, name(c)?))).collect();
        ran.sort();
        let mut m = json!({ "at": at });
        if self.held.is_empty() {
            m["cells"] = all.iter().filter_map(|c| Some(json!({ "name": name(c)?, "height": c["height"], "stage": c["stage"], "formula": c["formula"], "readers": c["readers"].as_array()?.iter().filter_map(of).collect::<Vec<_>>() }))).collect();
        } else {
            m["ran"] = ran.into_iter().map(|(_, n)| n).collect();
        }
        self.clock = s["clock"].as_u64().unwrap();
        let mut now: serde_json::Map<String, Value> = all.iter().filter_map(|c| Some((name(c)?, c["value"].clone()))).collect();
        for k in ["due", "given", "gesture_preview"] { now.insert(k.into(), s[k].clone()); }
        for k in ["work", "out", "above", "acts"] { now.insert(k.into(), s["programs"][k].clone()); }
        let (d, pitch) = (self.c.e.document(), self.c.ids["pitch"]);
        now.insert("docs.pitch".into(), json!(d.tree().leaf(pitch, "let.value".parse().unwrap()).and_then(|s| s.constant().and_then(iron_document::Value::as_f64))));
        now.insert("history.past".into(), json!(d.history().past().len()));
        for p in ["A", "B"] { for k in ["handed", "answered"] { now.insert(format!("{p}.{k}"), s["programs"]["all"][p][k].clone()); } }
        m["now"] = now.iter().filter(|(k, v)| self.held.get(*k) != Some(v)).map(|(k, v)| (k.clone(), v.clone())).collect::<serde_json::Map<_, _>>().into();
        self.held = now;
        self.said.push(m);
    }
    fn bytes(&mut self, at: &str, b: &[u8]) { self.said.push(serde_json::json!({ "at": at, "bytes": hex(b) })); }
    fn frame(&mut self) { self.now += 0.016; let n = self.now; self.c.m.begin(); self.c.e.document().advance(n); self.say("advance"); }
    fn out(&mut self) -> bool {
        let n = self.now;
        let Some(b) = self.c.e.document().hand_out(n) else { self.say("rests"); return false };
        self.say("hand_out");
        let told = self.c.e.document().tell(&b);
        self.bytes("told", &told);
        self.c.m.ask(told);
        true
    }
    fn answers(&mut self) -> Vec<Vec<u8>> { loop { self.c.m.begin(); let a = self.c.m.take(); if !a.is_empty() { return a; } } }
    fn take(&mut self, all: Vec<Vec<u8>>) { for b in all { self.bytes("answer", &b); let _ = self.c.e.document().take_in(&b); self.say("take_in"); } }
    fn round(&mut self) { while self.out() { let a = self.answers(); self.take(a); } }
    fn drag(&mut self, v: f64) { let id = self.c.ids["pitch"]; self.c.e.document().preview(id, "let.value".parse().unwrap(), Value::Number(v)); self.say("preview"); }
}
#[test]
fn the_picture_of_iron_shows_what_iron_does() {
    let mut all = serde_json::Map::new();
    for name in ["drag", "late", "click"] {
        let mut t = Told::new();
        t.say("rest");
        match name {
            "drag" => {
                t.drag(3.); t.frame(); t.round();
                t.c.e.document().commit_gesture("set pitch", Actor::Human, 0).unwrap().unwrap(); t.say("commit_gesture"); t.frame(); t.round();
            }
            "late" => { t.drag(3.); t.frame(); t.out(); let a = t.answers(); t.frame(); t.drag(4.); t.out(); t.take(a); t.round(); }
            _ => { t.c.call("A", "add"); t.say("call_action"); t.frame(); t.round(); }
        }
        assert_eq!(t.held["total.let.value"], serde_json::json!(match name { "drag" => 32., "late" => 42., _ => 34. }), "{name}");
        all.insert(name.into(), t.said.into());
    }
    let (file, now) = (concat!(env!("CARGO_MANIFEST_DIR"), "/../map/recorded.json"), serde_json::to_string_pretty(&all).unwrap() + "\n");
    if std::env::var("RECORD").is_ok() { std::fs::write(file, now).unwrap(); } else { assert!(std::fs::read_to_string(file).is_ok_and(|was| was == now), "Iron does something else now than its picture shows. RECORD=1 writes it down; then look at the picture and what is said of it"); }
}
