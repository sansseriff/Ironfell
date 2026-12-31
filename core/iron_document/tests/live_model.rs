//! Programs (plans/specs/crossing.md) as the store sees them: what each is
//! told and when, what stands when an answer is late, wrong or for one that
//! has gone, and what a hidden page costs. The worker is played by the test.

use crate::told::{Told, told};
use crate::page::Count;
use iron_document::*;
use std::collections::BTreeMap;

const PAGE: &str = r##"<edit>
  <composition id="$c" name="C" dims="2d"/>
  <composition id="$other" name="other" dims="2d"/>
  <let id="$p" name="pitch" value="1"/><let id="$q" name="gap" value="5"/>
  <code_model in="$c" id="$a" name="up" model="code:js" source="up" debounce="0" initial="{= record(scene: list())}" input="{= record(pitch: $p, gap: $q)}"/>
  <code_model in="$c" id="$b" name="down" model="code:js" source="down" debounce="0" initial="{= record(scene: list())}" input="{= record(of: get(get($a, 'data', 0), 'v', 0), gap: $q)}"/>
  <group in="$c" id="$s" name="scene" repeat.each="{= get($b, 'scene', list())}"><rect id="$r" name="r" x="0" y="0" w="5" h="5"/><ellipse name="e" x="0" y="0" rx="5" ry="5"/></group>
</edit>"##;

struct World {
    store: Store,
    names: BTreeMap<String, NodeId>,
    now: f64,
}

impl World {
    fn new(xml: &str) -> World {
        let mut store = Store::new();
        let plan = iron_document::edit::plan(&store, xml, None).unwrap_or_else(|f| panic!("{}", f.message()));
        let names = plan.aliases.clone();
        store.apply(TransactionInput { label: "t".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap();
        World { store, names, now: 0. }
    }
    fn edit(&mut self, xml: &str) {
        let (tx, _) = iron_document::edit::transaction(&self.store, &format!("<edit>{xml}</edit>"), "test", Actor::Human).unwrap();
        self.store.apply(tx).unwrap();
    }
    fn set(&mut self, name: &str, v: f64) {
        self.edit(&format!(r#"<set id="{}" value="{v}"/>"#, self.names[name]));
    }
    /// A frame, up to where the host would wait: who has a turn first.
    fn frame(&mut self) -> Vec<Told> {
        self.now += 0.016;
        assert!(self.store.advance(self.now).queries.is_empty(), "programs are no queries");
        self.more()
    }
    /// And who has one after the last answer.
    fn more(&mut self) -> Vec<Told> {
        told(&mut self.store, self.now)
    }
    fn answer(&mut self, asks: &[Told], says: &dyn Fn(&Told) -> Says) {
        let bytes = packet(asks[0].run, &asks.iter().map(|a| (a.node, says(a))).collect::<Vec<_>>());
        assert!(self.store.take_in(&bytes).unwrap());
    }
    /// Everyone who has a turn answers, until nobody has: who had one.
    fn settle(&mut self, says: &dyn Fn(&Told) -> Says) -> Vec<Told> {
        let (mut all, mut asks) = (vec![], self.frame());
        while !asks.is_empty() {
            assert!(all.len() < 100, "it goes round for ever");
            self.answer(&asks, says);
            all.extend(asks);
            asks = self.more();
        }
        all
    }
    /// Something changes, and program `n` then says this, the others nothing.
    fn says(&mut self, n: &str, says: Says) {
        let (n, q) = (self.names[n], self.get("$q", "let.value").as_f64().unwrap());
        self.set("$q", q + 1.);
        let had = self.settle(&|t| if t.node == n { says.clone() } else { Says::default() });
        assert_eq!(had.iter().filter(|t| t.node == n).count(), 1);
    }
    fn get(&self, name: &str, leaf: &str) -> Value {
        self.store.resolved(self.names[name], leaf.parse().unwrap()).unwrap()
    }
    fn stands(&self, name: &str) -> (String, bool, String) {
        let text = |l| match self.get(name, l) { Value::Str(s) | Value::Enum(s) => s, v => panic!("{v:?}") };
        (text("query.status"), self.get(name, "query.stale") == Value::Bool(true), text("query.error"))
    }
    fn drawn(&self) -> Vec<(f64, f64)> {
        let at = |n, l: &str| self.store.resolved(n, l.parse().unwrap()).and_then(|v| v.as_f64()).unwrap();
        rects(self).into_iter().map(|r| (at(r, "transform2d.x"), at(r, "transform2d.y"))).collect()
    }
}
fn rects(w: &World) -> Vec<NodeId> {
    w.store.tree().children(w.names["$s"]).iter().filter(|k| k.is_expanded()).map(|k| w.store.tree().children(*k)[0]).collect()
}
fn is(status: &str, stale: bool, error: &str) -> (String, bool, String) {
    (status.into(), stale, error.into())
}

/// What an answer says of shape `n`: that it went, came (its kind, its id, x
/// and y), or that its x or y is another. NaN: the program no longer says.
#[derive(Clone)]
enum Shape {
    Gone(u32),
    Made(u32, u8, String, f64, f64),
    Said(u32, [Option<f64>; 2]),
}
use Shape::*;
const ELLIPSE: u8 = 0;
const RECT: u8 = 5;
#[derive(Clone, Copy)]
enum Out {
    Is(f64),
    There,
    Gone,
    Fails(&'static str),
}

/// One program's answer, and a packet of them as the worker writes it
/// (`pack.ts`), every text spelled out.
#[derive(Clone, Default)]
struct Says {
    fresh: bool,
    acted: u32,
    refused: &'static str,
    failed: Option<&'static str>,
    sets: Option<&'static str>,
    shapes: Vec<Shape>,
    order: Option<(u32, u32, Vec<u32>)>,
    outputs: Vec<(&'static str, Out)>,
    size: Option<[f64; 2]>,
    runs: bool,
}
fn text(p: &mut Vec<u8>, s: &str) {
    p.extend(0u32.to_le_bytes());
    p.extend((s.len() as u32).to_le_bytes());
    p.extend(s.bytes());
}
fn number(p: &mut Vec<u8>, v: f64) {
    p.push(3);
    p.extend(v.to_le_bytes());
}
fn packet(run: u64, turns: &[(NodeId, Says)]) -> Vec<u8> {
    let mut p = vec![0];
    p.extend((run as u32).to_le_bytes());
    for (node, s) in turns {
        p.push(1);
        text(&mut p, &node.to_string());
        p.extend(s.acted.to_le_bytes());
        text(&mut p, s.refused);
        let flags = [s.fresh, s.failed.is_some(), s.sets.is_some(), !s.shapes.is_empty(), s.order.is_some(), !s.outputs.is_empty(), s.size.is_some(), s.runs];
        p.push(flags.iter().enumerate().map(|(i, on)| (*on as u8) << i).sum());
        s.failed.iter().for_each(|why| text(&mut p, why));
        if let Some(sets) = s.sets {
            text(&mut p, "act");
            text(&mut p, sets);
        }
        if !s.shapes.is_empty() {
            p.extend((s.shapes.len() as u32).to_le_bytes());
        }
        for shape in &s.shapes {
            let (Shape::Gone(n) | Made(n, ..) | Said(n, _)) = shape;
            p.extend(n.to_le_bytes());
            let leaves = match shape {
                Shape::Gone(_) => { p.push(0); continue }
                Made(_, kind, id, x, y) => { p.extend([1, *kind]); text(&mut p, id); [Some(*x), Some(*y)] }
                Said(_, leaves) => { p.push(2); *leaves }
            };
            p.extend(leaves.iter().enumerate().map(|(i, v)| (v.is_some() as u32) << i).sum::<u32>().to_le_bytes());
            leaves.iter().flatten().for_each(|v| if v.is_nan() { p.push(0) } else { number(&mut p, *v) });
        }
        if let Some((at, gone, came)) = &s.order {
            [*at, *gone, came.len() as u32].iter().chain(came).for_each(|n| p.extend(n.to_le_bytes()));
        }
        if !s.outputs.is_empty() {
            p.push(6);
            p.extend(0u32.to_le_bytes());
            p.extend((s.outputs.len() as u32).to_le_bytes());
            s.outputs.iter().for_each(|(k, _)| text(&mut p, k));
            for (_, v) in &s.outputs {
                match v {
                    Out::Is(v) => number(&mut p, *v),
                    Out::Gone => p.push(10),
                    Out::There => p.push(11),
                    Out::Fails(why) => { p.push(12); text(&mut p, why); }
                }
            }
        }
        s.size.iter().flatten().for_each(|v| p.extend(v.to_le_bytes()));
    }
    p
}
fn two() -> Says {
    Says { fresh: true, shapes: vec![Made(0, RECT, "i".into(), 1., 2.), Made(1, RECT, "j".into(), 3., 4.)], order: Some((0, 0, vec![0, 1])), ..Default::default() }
}
fn new() -> Says {
    Says { fresh: true, ..Default::default() }
}
fn data(outputs: &[(&'static str, Out)]) -> Says {
    Says { outputs: outputs.to_vec(), ..Default::default() }
}

/// Both programs answered: two rects, and what `a` gives stays where it runs.
fn answered() -> World {
    let mut w = World::new(PAGE);
    let a = w.names["$a"];
    let had = w.settle(&|t| if t.node == a { Says { outputs: vec![("v", Out::There)], ..new() } } else { two() });
    assert_eq!(had.len(), 2);
    assert_eq!(w.drawn(), [(1., 2.), (3., 4.)]);
    w
}
fn who(asks: &[Told]) -> Vec<NodeId> {
    asks.iter().map(|a| a.node).collect()
}

#[test]
fn a_program_is_told_all_of_it_once_and_then_what_changed() {
    let mut w = World::new(PAGE);
    let (a, b) = (w.names["$a"], w.names["$b"]);
    let first = w.frame();
    assert_eq!((who(&first), first[0].source.as_deref()), (vec![a], Some("up")), "the one it reads goes first");
    assert_eq!(serde_json::json!(first[0].input), serde_json::json!({"pitch": 1.0, "gap": 5.0}));
    assert_eq!(first[0].wants, Some([("v", 1)].into()), "to say when it has changed, and not what it is");
    w.answer(&first, &|_| Says { outputs: vec![("v", Out::There)], ..new() });
    let second = w.more();
    assert_eq!((who(&second), second[0].source.as_deref()), (vec![b], Some("down")));
    assert_eq!((serde_json::json!(second[0].input), &second[0].links), (serde_json::json!({"gap": 5.0}), &[("of".to_owned(), (a, "v"))].into()));
    w.answer(&second, &|_| two());
    // Only what changed, to who reads it. `b` is not told what gave the same.
    w.set("$p", 2.);
    let ask = w.frame();
    assert_eq!((who(&ask), serde_json::json!(ask[0].input)), (vec![a], serde_json::json!({"pitch": 2.0})));
    assert!(ask[0].source.is_none() && ask[0].wants.is_none());
    w.answer(&ask, &|_| data(&[]));
    assert!(w.more().is_empty());
    w.set("$p", 3.);
    let ask = w.frame();
    w.answer(&ask, &|_| data(&[("v", Out::There)]));
    let then = w.more();
    assert_eq!((who(&then), then[0].input.len(), then[0].links.len()), (vec![b], 0, 1));
    w.answer(&then, &|_| Says { shapes: vec![Said(1, [None, Some(9.)])], ..Default::default() });
    assert_eq!(w.drawn(), [(1., 2.), (3., 9.)]);
    assert_eq!(w.stands("$a"), is("ready", false, ""));
    // Another source, or other fields, is another program, and is told everything.
    w.edit(&format!(r#"<set id="{a}" source="new"/>"#));
    let ask = w.frame();
    assert_eq!((ask[0].source.as_deref(), ask[0].input.len()), (Some("new"), 2));
    w.answer(&ask, &|_| new());
    w.settle(&|_| Says::default());
    w.edit(&format!(r#"<set id="{a}" query.input="{{= record(gap: {}.let.value)}}"/>"#, w.names["$q"]));
    let ask = w.frame();
    assert_eq!((ask[0].source.as_deref(), ask[0].input.len()), (Some("new"), 1), "though no field that is left changed");
}

#[test]
fn a_late_answer_is_shown_and_never_dropped() {
    let mut w = answered();
    let b = w.names["$b"];
    w.edit(&format!(r#"<set id="{}" query.input="{{= record(pitch: {}.let.value)}}"/>"#, w.names["$a"], w.names["$p"]));
    w.settle(&|t| if t.source.is_some() { new() } else { Says::default() });
    w.set("$q", 6.);
    let first = w.frame();
    assert_eq!((who(&first), w.stands("$b")), (vec![b], is("ready", false, "")), "the frame may yet have it");
    w.set("$q", 7.);
    assert!(w.frame().is_empty(), "one is out at a time");
    assert_eq!(w.stands("$b"), is("pending", true, ""));
    w.answer(&first, &|_| Says { shapes: vec![Said(0, [Some(6.), None])], ..Default::default() });
    assert_eq!(w.drawn(), [(6., 2.), (3., 4.)]);
    let second = w.more();
    assert_eq!(second[0].input["gap"], 7.);
    w.answer(&second, &|_| Says { shapes: vec![Said(0, [None, Some(7.)])], ..Default::default() });
    assert_eq!((w.drawn(), w.stands("$b")), (vec![(6., 7.), (3., 4.)], is("ready", false, "")));
}

#[test]
fn a_failure_keeps_the_picture_and_one_that_cannot_be_made_waits_for_a_change() {
    let mut w = answered();
    let b = w.names["$b"];
    let fails = |fresh| move |t: &Told| if t.node == b { Says { fresh, failed: Some("bad"), ..Default::default() } } else { Says::default() };
    for fresh in [false, true] {
        w.set("$q", 6. + fresh as u8 as f64);
        w.settle(&fails(fresh));
        assert_eq!((w.drawn(), w.stands("$b")), (vec![(1., 2.), (3., 4.)], is("error", true, "bad")));
        assert!(w.frame().is_empty(), "it has no turn until something changes");
    }
    w.set("$q", 8.);
    let had = w.settle(&|t| if t.node == b { two() } else { Says::default() });
    assert_eq!(had.iter().map(|t| t.source.is_some()).collect::<Vec<_>>(), [false, true], "it is made again, and the other goes on");
    assert_eq!(w.stands("$b"), is("ready", false, ""));
}

/// It says so, is named if that is known, and the others go on.
#[test]
fn what_takes_the_worker_down_is_not_made_again_until_something_changes() {
    let mut w = answered();
    let (a, b) = (w.names["$a"], w.names["$b"]);
    w.set("$q", 6.);
    let ask = w.frame();
    w.answer(&ask, &|_| Says::default());
    assert_eq!(who(&w.more()), [b]);
    assert!(w.store.take_in(&query::live::lost(0, "never ends")).unwrap());
    // Nobody but `b` was out, so it was `b`. `a` is made again, and gives what it gave.
    let had = w.settle(&|_| Says { outputs: vec![("v", Out::There)], ..new() });
    assert_eq!((who(&had), had[0].source.is_some()), (vec![a], true));
    assert_eq!((w.stands("$b"), w.drawn()), (is("error", true, "never ends"), vec![(1., 2.), (3., 4.)]));
    assert!(w.frame().is_empty());
    w.set("$q", 7.);
    let had = w.settle(&|t| if t.node == b { two() } else { Says::default() });
    assert_eq!((who(&had), had[1].source.is_some()), (vec![a, b], true));
    // It was lost, and meanwhile someone dragged on: that may have been what it needs.
    w.set("$q", 9.);
    let ask = w.frame();
    w.answer(&ask, &|_| Says::default());
    assert_eq!(who(&w.more()), [b]);
    w.set("$q", 10.);
    w.store.take_in(&query::live::lost(0, "never ends")).unwrap();
    let had = w.settle(&|t| if t.node == b { two() } else { Says { outputs: vec![("v", Out::There)], ..new() } });
    assert_eq!((who(&had), w.stands("$b")), (vec![a, b], is("ready", false, "")));
}

/// Two were out, and one of them did it: they go one at a time to find which.
#[test]
fn programs_lost_together_go_alone() {
    let xml = [HEAD, &program("a", "s: $s"), &program("b", "s: $s"), &program("d", "s: $s")].concat();
    let mut w = World::new(&format!("<edit>{xml}</edit>"));
    let b = w.names["$b"];
    assert_eq!(w.frame().len(), 3);
    w.store.take_in(&query::live::lost(0, "gone")).unwrap();
    let mut had = vec![];
    loop {
        let ask = w.more();
        if ask.is_empty() { break; }
        had.push(who(&ask));
        if ask.iter().any(|t| t.node == b) { w.store.take_in(&query::live::lost(0, "gone")).unwrap(); } else { w.answer(&ask, &|_| new()); }
    }
    assert!(had.iter().filter(|h| h.contains(&b)).count() == 1 && had.contains(&vec![b]), "{had:?}");
    assert_eq!((w.stands("$a"), w.stands("$b"), w.stands("$d")), (is("ready", false, ""), is("error", false, "gone"), is("ready", false, "")));
}

#[test]
fn a_program_that_goes_is_let_go_and_its_answer_is_nothing() {
    let mut w = answered();
    let (a, b) = (w.names["$a"], w.names["$b"]);
    w.set("$q", 6.);
    let ask = w.frame();
    w.answer(&ask, &|_| Says::default());
    let ask = w.more();
    assert_eq!(who(&ask), [b]);
    w.edit(&format!(r#"<delete id="{b}"/>"#));
    w.answer(&ask, &|_| Says { shapes: vec![Said(0, [Some(6.), None])], ..Default::default() });
    let batch = w.store.hand_out(w.now).unwrap();
    assert_eq!((batch.gone, batch.turns.len()), (vec![b], 0));
    w.store.take_in(&packet(batch.run, &[])).unwrap();
    w.store.undo(1).unwrap().unwrap();
    let had = w.settle(&|t| if t.node == b { two() } else { Says::default() });
    assert!(had.iter().any(|t| t.node == b && t.source.is_some()) && !had.iter().any(|t| t.node == a && t.source.is_some()), "back, it is made anew");
}

#[test]
fn an_output_is_sent_to_who_needs_it_here_and_fails_for_who_reads_it() {
    let mut w = answered();
    let a = w.names["$a"];
    w.edit(&format!(r#"<let id="$n" name="n" value="{{= 2 * get(get({a}.query.value, 'data', record()), 'n', 0)}}"/><let id="$m" name="m" value="{{= get(get({a}.query.value, 'data', record()), 'm', 7)}}"/>"#));
    let named = |w: &World, name: &str| w.store.tree().live_nodes().find(|n| w.store.resolved(n.id, "name.text".parse().unwrap()) == Some(Value::Str(name.into()))).unwrap().id;
    let (n, m) = (named(&w, "n"), named(&w, "m"));
    let ask = w.frame();
    assert_eq!((who(&ask), &ask[0].wants), (vec![a], &Some([("v", 1), ("n", 2), ("m", 2)].into())), "though none of its fields changed");
    w.answer(&ask, &|_| data(&[("n", Out::Is(4.)), ("m", Out::Gone)]));
    let read = |w: &World, n: NodeId| w.store.resolved(n, "let.value".parse().unwrap());
    assert_eq!((read(&w, n), read(&w, m)), (Some(Value::Number(8.)), Some(Value::Number(7.))));
    assert!(w.frame().is_empty(), "nobody else has to know");
    w.set("$p", 2.);
    w.settle(&|_| data(&[("n", Out::Fails("no n")), ("m", Out::Is(1.))]));
    assert_eq!((read(&w, m), w.stands("$a")), (Some(Value::Number(1.)), is("ready", false, "")), "the program is good, and its other output");
    assert!(w.store.problems().iter().any(|p| p.node == n && p.message.contains("no n")));
    assert!(!w.store.query_tick_due() && w.store.pending_queries().is_empty(), "and it rests");
}

/// An agent asks how a program stands, and then reads its outputs: they are sent for it, once.
#[test]
fn who_waits_for_a_program_waits_for_its_outputs_too() {
    let mut w = answered();
    let (a, b) = (w.names["$a"], w.names["$b"]);
    w.set("$q", 7.);
    assert_eq!(w.store.request_models(&[b]), [a, b], "and what it reads");
    let had = w.settle(&|t| data(&[(if t.node == b { "m" } else { "n" }, Out::Is(7.))]));
    assert_eq!(had.iter().map(|t| (t.node, t.wants.as_ref().unwrap().get("*"))).collect::<Vec<_>>(), [(a, Some(&2)), (b, Some(&2))]);
    w.frame();
    assert_eq!(w.stands("$b"), is("ready", false, ""));
    w.store.request_models(&[b]);
    assert!(!w.store.query_busy(b), "and asking again asks nothing");
    assert_eq!(w.get("$b", "query.value").field("data").and_then(|d| d.field("m")), Some(&Value::Number(7.)));
}

#[test]
fn a_hidden_page_s_programs_rest_and_have_their_turn_when_shown() {
    let mut w = answered();
    let (a, b, other, here) = (w.names["$a"], w.names["$b"], w.names["$other"], w.names["$c"]);
    w.store.set_observe_all(false);
    let shown = w.store.observe(Interest::Nodes(vec![other]));
    assert!(w.frame().is_empty());
    w.set("$q", 3.);
    assert!(w.frame().is_empty() && w.store.pending_queries().is_empty());
    // A look at one: it has its turn, and what it reads, and it rests again.
    w.store.request_models(&[b]);
    let had = w.settle(&|_| data(&[("m", Out::Is(2.))]));
    assert_eq!(who(&had), [a, b]);
    assert!(had.iter().all(|t| t.source.is_none()), "they kept what they had");
    w.set("$q", 4.);
    assert!(w.frame().is_empty());
    w.store.unobserve(shown);
    w.store.observe(Interest::Nodes(vec![here]));
    let had = w.settle(&|_| Says::default());
    assert_eq!((who(&had), had[0].input["gap"].as_f64()), (vec![a, b], Some(4.)));
}

/// Its page is hidden, but something shown reads what a program there gives, through another.
#[test]
fn what_is_shown_has_what_it_reads_wherever_that_is() {
    let xml = [HEAD, r#"<composition id="$d" name="D" dims="2d"/>"#, &program("a", "s: $s"), &program("b", "x: 2 * get(get($a, 'data', record()), 'y', 0)"), r#"<rect in="$d" id="$r" w="{= get(get($b, 'data', record()), 'y', 0)}" h="5"/>"#].concat();
    let mut w = World::new(&format!("<edit>{xml}</edit>"));
    w.store.set_observe_all(false);
    w.store.observe(Interest::Nodes(vec![w.names["$d"]]));
    let of = |t: &Told| t.input.get("s").or(t.input.get("x")).map_or(0., |v| v.as_f64().unwrap());
    for s in [1., 5.] {
        w.set("$s", s);
        w.settle(&|t| Says { fresh: t.source.is_some(), ..data(&[("y", Out::Is(3. * of(t)))]) });
        assert_eq!(w.get("$r", "size.w"), Value::Number(18. * s));
    }
}

#[test]
fn a_clock_that_runs_gives_time_once_a_frame_and_a_slow_program_one_longer_step() {
    let mut w = answered();
    let a = w.names["$a"];
    let runs = |runs| move |t: &Told| Says { runs: runs && t.node == a, ..Default::default() };
    let ms = |t: &Told| t.dt.map(|d| (d * 1000.).round());
    w.set("$p", 2.);
    let had = w.settle(&runs(true));
    assert_eq!(had.iter().map(ms).collect::<Vec<_>>(), [None], "its time begins now");
    assert!(w.store.advance(w.now).wake.continuous, "frames keep coming");
    let ask = w.frame();
    assert_eq!((who(&ask), ms(&ask[0])), (vec![a], Some(16.)));
    // It is slow: no step waits behind another.
    assert!(w.frame().is_empty() && w.frame().is_empty());
    w.answer(&ask, &runs(true));
    let ask = w.more();
    assert_eq!(ms(&ask[0]), Some(32.));
    w.answer(&ask, &runs(true));
    assert!(w.more().is_empty());
    // An input that moves goes with the time, in one turn.
    w.set("$q", 9.);
    let ask = w.frame();
    assert_eq!((ms(&ask[0]), ask[0].input["gap"].as_f64()), (Some(16.), Some(9.)));
    w.answer(&ask, &runs(false));
    w.settle(&runs(false));
    assert!(!w.store.query_tick_due() && !w.store.advance(w.now).wake.continuous, "it stopped by itself, and it rests");
}

#[test]
fn a_hidden_program_is_given_no_time() {
    let mut w = answered();
    let (a, here) = (w.names["$a"], w.names["$c"]);
    w.set("$p", 2.);
    w.settle(&|t| Says { runs: t.node == a, ..Default::default() });
    w.store.set_observe_all(false);
    let shown = w.store.observe(Interest::Nodes(vec![w.names["$other"]]));
    assert!(w.frame().is_empty());
    w.store.unobserve(shown);
    w.store.observe(Interest::Nodes(vec![here]));
    let ask = w.frame();
    assert!(who(&ask) == [a] && ask[0].dt.is_some() && ask[0].source.is_none(), "it goes on where it was");
}

/// Items come, go and change in one answer, some of them some fields at a
/// time, some of them set up anew: what is drawn is what was answered.
#[test]
fn any_history_of_answers_draws_what_the_last_one_says() {
    let mut w = answered();
    // Each shape's number, kind, id, x and y.
    let mut held: Vec<(u32, u8, String, f64, f64)> = vec![(0, RECT, "i".into(), 1., 2.), (1, RECT, "j".into(), 3., 4.)];
    let mut next = 2;
    let mut s = 7u64;
    let mut random = move |n: u64| {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) % n
    };
    // What a view knows, which looks again only at what it is told changed.
    let mut seen = std::collections::BTreeMap::new();
    w.store.take_changes();
    let look = |w: &World, r: NodeId| ["transform2d.x", "transform2d.y"].map(|l| w.store.resolved(r, l.parse().unwrap()).and_then(|v| v.as_f64()));
    for r in rects(&w) {
        seen.insert(r, look(&w, r));
    }
    for step in 0..300 {
        let fresh = random(5) == 0;
        let was = held.clone();
        held.retain(|_| random(6) != 0);
        for _ in 0..random(4) {
            // A key may come back at once, as another shape and of another kind.
            let id = format!("k{}", random(12));
            if !held.iter().any(|h| h.2 == id) {
                let at = random(held.len() as u64 + 1) as usize;
                held.insert(at, (next, if random(3) == 0 { ELLIPSE } else { RECT }, id, random(9) as f64, random(9) as f64));
                next += 1;
            }
        }
        if held.len() > 1 && random(3) == 0 {
            let one = held.remove(random(held.len() as u64) as usize);
            held.insert(random(held.len() as u64 + 1) as usize, one);
        }
        for h in &mut held {
            if random(3) == 0 {
                // Now and then a program stops saying where one is.
                h.3 = if random(8) == 0 { f64::NAN } else { random(9) as f64 };
            }
            if random(3) == 0 {
                h.4 = random(9) as f64;
            }
        }
        if fresh {
            // Set up anew, the numbers start again.
            held.iter_mut().zip(0..).for_each(|(h, n)| h.0 = n);
            next = held.len() as u32;
        }
        let differ = |a: f64, b: f64| (a != b && !(a.is_nan() && b.is_nan())).then_some(b);
        let mut items: Vec<Shape> = if fresh { Vec::new() } else { was.iter().filter(|w| !held.iter().any(|h| h.0 == w.0)).map(|w| Shape::Gone(w.0)).collect() };
        for h in &held {
            match was.iter().find(|w| w.0 == h.0).filter(|_| !fresh) {
                None => items.push(Made(h.0, h.1, h.2.clone(), h.3, h.4)),
                Some(w) => items.push(Said(h.0, [differ(w.3, h.3), differ(w.4, h.4)])),
            }
        }
        let order: Vec<u32> = held.iter().map(|h| h.0).collect();
        // What the worker says of the order: only where it differs.
        let stood: Vec<u32> = if fresh { vec![] } else { was.iter().map(|h| h.0).collect() };
        let at = stood.iter().zip(&order).take_while(|(a, b)| a == b).count();
        let end = stood[at..].iter().rev().zip(order[at..].iter().rev()).take_while(|(a, b)| a == b).count();
        let moved = (at as u32, (stood.len() - at - end) as u32, order[at..order.len() - end].to_vec());
        w.says("$b", Says { fresh, shapes: items, order: Some(moved), ..Default::default() });
        let right = |h: &(u32, u8, String, f64, f64)| (if h.3.is_nan() { 0. } else { h.3 }, h.4);
        assert_eq!(w.drawn(), held.iter().map(right).collect::<Vec<_>>(), "after step {step}");
        let kinds: Vec<_> = rects(&w).iter().map(|r| w.store.tree().ty_of(*r).unwrap().name()).collect();
        assert_eq!(kinds, held.iter().map(|h| if h.1 == RECT { "rect" } else { "ellipse" }).collect::<Vec<_>>());
        let changes = w.store.take_changes();
        let told = changes.nodes();
        for r in rects(&w) {
            if told.contains(&r) || !seen.contains_key(&r) {
                seen.insert(r, look(&w, r));
            }
            assert_eq!(seen[&r], look(&w, r), "{r} changed and nothing said so, step {step}");
        }
        seen.retain(|r, _| w.store.tree().is_live(*r));
    }
}

/// A person's value stands over the program's, which goes on beneath it.
#[test]
fn an_override_wins_and_the_program_goes_on_beneath_it() {
    let mut w = answered();
    let (scene, rect) = (w.names["$s"], w.names["$r"]);
    let over = |w: &mut World, x: f64| w.edit(&format!(r##"<override in="{scene}" id="$o" override.target="{{= #x}}" override.leaf="transform2d.x" override.value="{x}"/>"##).replace("{= #x}", &format!("#~i/{}", rect.to_string().trim_start_matches('#'))));
    over(&mut w, 40.);
    assert_eq!(w.drawn(), [(40., 2.), (3., 4.)]);
    w.says("$b", Says { shapes: vec![Said(0, [Some(8.), Some(9.)])], ..Default::default() });
    assert_eq!(w.drawn(), [(40., 9.), (3., 4.)]);
    // Undone (after the move that had it told), the newest is there.
    w.store.undo(0).unwrap().unwrap();
    w.store.undo(0).unwrap().unwrap();
    assert_eq!(w.drawn(), [(8., 9.), (3., 4.)]);
    w.store.redo(0).unwrap().unwrap();
    assert_eq!(w.drawn(), [(40., 9.), (3., 4.)]);
}

/// Another group that shows the same shapes, or a group whose deletion is
/// undone, has them as they are, and the program is not asked.
#[test]
fn a_shape_shown_twice_or_brought_back_is_as_the_program_last_said() {
    let mut w = answered();
    let s = w.names["$s"];
    let say = |x, y| Says { shapes: vec![Said(0, [Some(x), Some(y)])], ..Default::default() };
    w.edit(&format!(r#"<set id="{s}" repeat.omit="{{= list('i')}}"/>"#));
    assert_eq!(w.drawn(), [(3., 4.)]);
    w.says("$b", say(8., 2.));
    w.edit(&format!(r#"<set id="{s}" repeat.omit="{{= list()}}"/>"#));
    assert_eq!(w.drawn(), [(8., 2.), (3., 4.)]);
    w.edit(&format!(r#"<delete id="{s}"/>"#));
    w.store.undo(0).unwrap().unwrap();
    assert_eq!(w.drawn(), [(8., 2.), (3., 4.)]);
    assert!(w.settle(&|_| Says::default()).iter().all(|a| a.source.is_none()), "nothing is made again");
}

/// What a program changes costs one write for each leaf, however many shapes there are.
#[test]
fn a_change_writes_its_leaves_and_runs_nothing_else() {
    let mut w = answered();
    let b = w.names["$b"];
    w.set("$q", 6.);
    let ask = w.frame();
    w.answer(&ask, &|_| Says::default());
    let ask = w.more();
    assert_eq!(who(&ask), [b]);
    w.store.take_changes();
    let before = w.store.reactive().evaluations;
    w.answer(&ask, &|_| Says { shapes: vec![Said(0, [Some(8.), None])], ..Default::default() });
    assert_eq!(w.store.reactive().evaluations - before, 0, "no formula");
    let changes = w.store.take_changes();
    assert!(changes.nodes().contains(&rects(&w)[0]) && !changes.nodes().contains(&rects(&w)[1]));
}

const HEAD: &str = r##"<composition id="$c" name="C" dims="2d"/><let id="$s" name="s" value="1"/>"##;
fn program(id: &str, input: &str) -> String {
    format!(r##"<code_model in="$c" id="${id}" name="{id}" model="code:js" source="{id}" debounce="0" initial="{{= record(scene: list(), data: record(y: 0))}}" input="{{= record({input})}}"/>"##)
}
fn formula(id: &str, e: &str) -> String {
    format!(r##"<let id="${id}" name="{id}" value="{{= {e}}}"/>"##)
}
const Y: &str = "get(get($m, 'data', record(y: 0)), 'y', 0)";

/// Programs that answer at once, each with `y` worked out from its fields: who had a turn, and what it was told.
type Known = BTreeMap<NodeId, serde_json::Map<String, serde_json::Value>>;
fn run_frame(w: &mut World, known: &mut Known, of: &dyn Fn(NodeId, &serde_json::Map<String, serde_json::Value>) -> f64) -> Vec<(NodeId, serde_json::Value)> {
    let known = std::cell::RefCell::new(known);
    let had = w.settle(&|t| {
        let mut known = known.borrow_mut();
        let all = known.entry(t.node).or_default();
        all.extend(t.input.clone());
        Says { fresh: t.source.is_some(), ..data(&[("y", Out::Is(of(t.node, all)))]) }
    });
    had.into_iter().map(|t| (t.node, t.input.into())).collect()
}
fn field(all: &serde_json::Map<String, serde_json::Value>, k: &str) -> f64 {
    all[k].as_f64().unwrap()
}

#[test]
fn a_chain_of_programs_settles_in_the_frame_of_the_move() {
    for n in 1..=8 {
        let mut xml = HEAD.to_owned();
        let mut from = "$s".to_owned();
        for i in 1..=n {
            xml += &formula(&format!("f{i}"), &format!("2 * {from} + 1"));
            xml += &program(&format!("m{i}"), &format!("x: $f{i}"));
            from = Y.replace("$m", &format!("$m{i}"));
        }
        xml += &formula("last", &format!("2 * {from} + 1"));
        let mut w = World::new(&format!("<edit>{xml}</edit>"));
        let (mut known, of) = (Default::default(), |_, all: &serde_json::Map<_, _>| field(all, "x") + 0.5);
        run_frame(&mut w, &mut known, &of);
        for s in [3., 4.] {
            w.set("$s", s);
            assert_eq!(run_frame(&mut w, &mut known, &of).len(), n, "each once, in a chain of {n}");
            let want = (0..n).fold(2. * s + 1., |v, _| 2. * (v + 0.5) + 1.);
            assert_eq!(w.get("$last", "let.value").as_f64(), Some(want), "a chain of {n}");
        }
    }
}

#[test]
fn a_program_runs_once_on_what_belongs_together() {
    let xml = [HEAD, &program("a", "s: $s"), &formula("f", &format!("2 * {}", Y.replace("$m", "$a"))), &program("b", "s: $s, x: $f")].concat();
    let mut w = World::new(&format!("<edit>{xml}</edit>"));
    let (a, b) = (w.names["$a"], w.names["$b"]);
    let of = move |n, all: &serde_json::Map<_, _>| {
        if n == b {
            assert_eq!(field(all, "x"), 6. * field(all, "s"), "a mix of new and old");
        }
        3. * field(all, "s")
    };
    let mut known = Default::default();
    run_frame(&mut w, &mut known, &of);
    w.set("$s", 5.);
    assert_eq!(run_frame(&mut w, &mut known, &of), [(a, serde_json::json!({"s": 5.})), (b, serde_json::json!({"s": 5., "x": 30.}))]);
}

/// As two formulas that do. It ends when one of them no longer reads the other.
#[test]
fn programs_that_read_each_other_say_so() {
    let xml = [HEAD, &program("a", "x: $f, s: $s"), &program("b", "x: $g"), &formula("f", &format!("{} + 1", Y.replace("$m", "$b"))), &formula("g", &format!("{} + 1", Y.replace("$m", "$a")))].concat();
    let mut w = World::new(&format!("<edit>{xml}</edit>"));
    let mut known = Default::default();
    // One cannot run, and the other may on what that last gave.
    assert!(run_frame(&mut w, &mut known, &|_, all| field(all, "x")).len() <= 1);
    assert!(w.store.problems().iter().any(|p| p.message.contains("cycle")));
    assert!(w.store.pending_queries().is_empty());
    w.edit(&format!(r#"<set id="{}" value="4"/>"#, w.names["$g"]));
    assert_eq!(run_frame(&mut w, &mut known, &|_, all| field(all, "x")).len(), 2);
    assert_eq!((w.stands("$a"), w.get("$f", "let.value")), (is("ready", false, ""), Value::Number(5.)));
}

/// What a slow one gives reaches its reader, however often it is asked anew.
#[test]
fn one_that_is_always_late_does_not_starve_its_reader() {
    let xml = [HEAD, &program("a", "s: $s"), &program("b", &format!("s: $s, x: {}", Y.replace("$m", "$a")))].concat();
    let mut w = World::new(&format!("<edit>{xml}</edit>"));
    let (a, b) = (w.names["$a"], w.names["$b"]);
    run_frame(&mut w, &mut Default::default(), &|_, all| field(all, "s"));
    w.set("$s", 2.);
    for s in 3..6 {
        let first = w.frame();
        assert_eq!(who(&first), [a]);
        w.set("$s", s as f64);
        assert!(w.frame().is_empty());
        w.answer(&first, &|_| data(&[("y", Out::Is(s as f64))]));
        let next = w.more();
        assert_eq!((who(&next), next[0].links.contains_key("x")), (vec![b], true), "before `a` has another turn");
        w.answer(&next, &|_| data(&[]));
    }
}

/// An answer to one that was replaced meanwhile still counts, and then the new one is made.
#[test]
fn an_answer_from_before_a_new_program_is_its_last() {
    let mut w = answered();
    let b = w.names["$b"];
    w.set("$q", 6.);
    let ask = w.frame();
    w.answer(&ask, &|_| Says::default());
    let old = w.more();
    w.edit(&format!(r#"<set id="{b}" query.source="other"/>"#));
    w.answer(&old, &|_| Says { shapes: vec![Said(0, [Some(9.), None])], ..Default::default() });
    assert_eq!(w.drawn(), [(9., 2.), (3., 4.)]);
    let new = w.more();
    assert_eq!((who(&new), new[0].source.as_deref()), (vec![b], Some("other")));
    w.answer(&new, &|_| Says { fresh: true, shapes: vec![Made(0, RECT, "i".into(), 7., 2.)], order: Some((0, 0, vec![0])), ..Default::default() });
    assert_eq!(w.drawn(), [(7., 2.)]);
}

/// `n`'s actions are called; the turns that follow, answered as `says` has it.
fn act(w: &mut World, n: &str, says: &dyn Fn(&Told) -> Says) -> Vec<Told> {
    w.store.call_action(w.names[n], "act", serde_json::json!({})).unwrap();
    w.settle(says)
}
/// It does what it is called for, which sets `sets`.
fn sets(sets: &'static str) -> impl Fn(&Told) -> Says {
    move |t| if t.actions.is_empty() { Says::default() } else { Says { acted: 1, sets: Some(sets), ..Default::default() } }
}

#[test]
fn an_action_has_two_halves_and_they_go_one_at_a_time() {
    let mut w = answered();
    let a = w.names["$a"];
    // Called right after an edit: it is of what the edit made.
    w.set("$p", 5.);
    let had = act(&mut w, "$a", &sets(r#"{"pitch":7}"#));
    let told: Vec<_> = had.iter().map(|t| (t.input.get("pitch").and_then(|p| p.as_f64()), t.actions.len(), t.undo)).collect();
    assert_eq!(told, [(Some(5.), 0, 0), (None, 1, 0), (Some(7.), 0, 0)], "what came before it, the action, and then what it wrote");
    assert_eq!((w.get("$p", "let.value"), w.stands("$a").2), (Value::Number(7.), String::new()));
    // Two in a row: the second goes when what the first wrote is there.
    w.store.call_action(a, "act", serde_json::json!({})).unwrap();
    let had = act(&mut w, "$a", &sets(r#"{"pitch":8}"#));
    assert_eq!(had.iter().map(|t| t.actions.len()).collect::<Vec<_>>(), [2, 0, 1, 0], "the worker stops at the first that writes, and the next goes when that is drawn");
    assert_eq!(w.store.history().past().last().unwrap().label, "act");
}

#[test]
fn what_is_edited_after_an_action_was_called_stands() {
    for how in ["edited", "undone", "bound elsewhere", "another program"] {
        let mut w = answered();
        let (a, p, q) = (w.names["$a"], w.names["$p"], w.names["$q"]);
        w.set("$p", 2.);
        w.settle(&|_| Says::default());
        w.store.call_action(a, "act", serde_json::json!({})).unwrap();
        let ask = w.frame();
        assert_eq!(ask[0].actions.len(), 1);
        match how {
            "edited" => w.set("$p", 13.),
            "undone" => { w.set("$p", 13.); w.store.undo(0).unwrap().unwrap(); }
            "bound elsewhere" => w.edit(&format!(r#"<set id="{a}" query.input="{{= record(pitch: {q}.let.value, gap: {q}.let.value)}}"/>"#)),
            _ => w.edit(&format!(r#"<set id="{a}" query.source="another"/>"#)),
        }
        let was = [p, q].map(|n| w.store.resolved(n, "let.value".parse().unwrap()));
        w.answer(&ask, &sets(r#"{"pitch":7}"#));
        assert_eq!([p, q].map(|n| w.store.resolved(n, "let.value".parse().unwrap())), was, "{how}");
        w.store.advance(w.now);
        assert!(w.stands("$a").2.contains("changed after this was called"), "{how}: {:?}", w.stands("$a"));
        let next = w.more();
        assert!(next[0].undo == 2 || next[0].source.is_some(), "{how}: its state is as it was before");
        w.answer(&next, &|t| Says { fresh: t.source.is_some(), ..Default::default() });
        w.set("$q", 14.);
        w.settle(&|t| Says { fresh: t.source.is_some(), ..Default::default() });
        assert_eq!(w.stands("$a").2, "", "it is said until something else happens");
    }
}

/// One that throws set nothing: the picture is good, and it is said all the same.
#[test]
fn an_action_that_fails_says_why_and_the_picture_is_good() {
    let mut w = answered();
    act(&mut w, "$b", &|_| Says { acted: 1, refused: "oops", ..Default::default() });
    assert_eq!((w.stands("$b"), w.drawn()), (is("error", false, "oops"), vec![(1., 2.), (3., 4.)]));
    // On one whose input fails it comes to nothing, and is not done later.
    let mut w = answered();
    w.edit(&format!(r#"<set id="{}" value="{{= get(record(), 'nothing')}}"/>"#, w.names["$p"]));
    assert!(act(&mut w, "$a", &sets(r#"{"pitch":7}"#)).is_empty());
    assert!(w.stands("$a").2.contains("nothing") && w.store.pending_queries().is_empty());
    w.store.undo(0).unwrap().unwrap();
    assert!(w.settle(&|_| Says::default()).iter().all(|t| t.actions.is_empty()));
}

#[test]
fn a_stroke_s_moves_share_a_turn() {
    let mut w = answered();
    let b = w.names["$b"];
    for k in 0..3 {
        w.store.call_action(b, "drag", serde_json::json!({"at": k})).unwrap();
    }
    let ask = w.frame();
    assert_eq!((who(&ask), ask[0].actions.len(), ask[0].input.len()), (vec![b], 3, 0));
    w.answer(&ask, &|_| Says { acted: 3, shapes: vec![Said(0, [Some(2.), None])], ..Default::default() });
    assert_eq!(w.drawn()[0], (2., 2.));
    assert!(w.more().is_empty());
}

#[test]
fn a_size_a_program_no_longer_says_is_gone() {
    let mut w = answered();
    let a = w.names["$a"];
    let size = |w: &World| [w.store.resolved(a, "query.size".parse().unwrap()), w.get("$a", "query.value").field("size").cloned()].map(|v| v.and_then(|v| Some([v.field("w")?.as_f64()?, v.field("h")?.as_f64()?])));
    let none = size(&w);
    let sized = |size| Says { size, ..Default::default() };
    w.says("$a", sized(Some([100., 40.])));
    assert_eq!(size(&w), [Some([100., 40.]); 2]);
    // What says nothing of it leaves it.
    w.says("$a", sized(None));
    assert_eq!(size(&w), [Some([100., 40.]); 2]);
    w.says("$a", sized(Some([0., 0.])));
    assert_eq!(size(&w), none);
    // Another program in its place starts without one.
    w.says("$a", sized(Some([100., 40.])));
    w.edit(&format!(r#"<set id="{a}" source="new"/>"#));
    w.settle(&|_| new());
    assert_eq!(size(&w), none);
}

/// What cannot be read is a fault of the worker, which is lost with all it had.
#[test]
fn a_packet_that_cannot_be_is_refused() {
    let deep = |run: u64, of: NodeId| {
        let mut p = packet(run, &[(of, Says::default())]);
        *p.last_mut().unwrap() = 32;
        p.push(6);
        p.extend([0u32, 1].iter().flat_map(|n| n.to_le_bytes()));
        text(&mut p, "x");
        for _ in 0..200_000 {
            p.push(5);
            p.extend(1u32.to_le_bytes());
        }
        p
    };
    let bad = |run, of| packet(run, &[(of, Says { shapes: vec![Shape::Gone(0), Said(0, [Some(1.), None])], order: Some((0, 1, vec![])), ..Default::default() })]);
    for (bytes, why) in [(&deep as &dyn Fn(u64, NodeId) -> Vec<u8>, "malformed"), (&bad, "had gone"), (&|_, _| vec![1, 2, 3], "malformed")] {
        let mut w = answered();
        let b = w.names["$b"];
        w.set("$q", 6.);
        let ask = w.frame();
        w.answer(&ask, &|_| Says::default());
        let ask = w.more();
        assert!(w.store.take_in(&bytes(ask[0].run, b)).unwrap_err().contains(why));
        w.settle(&|_| new());
        assert!(w.stands("$b").2.contains(why));
        assert_eq!(w.drawn(), [(1., 2.), (3., 4.)], "and the picture is as it was");
    }
}

/// A `get` in a `get` has another default at each: the path ends elsewhere.
#[test]
fn a_formula_hears_that_a_record_ends_elsewhere() {
    let mut w = World::new(r#"<edit><composition id="$page" name="page" dims="2d"/><let id="$a" name="a" value="0"/><rect in="$page" id="$r" w="{= get(get(get($a.let.value,'x',record()),'y',record(z:7)), 'z', 9)}" h="5"/></edit>"#);
    let host = w.store.register_producer("host");
    let one = |k: &'static str, v: Value| Value::record("record", [(k, v)]);
    let says = [(one("u", Value::Number(1.)), 7.), (one("y", one("other", Value::Number(2.))), 9.), (one("y", one("z", Value::Number(5.))), 5.), (one("u", Value::Number(3.)), 7.)];
    for (x, want) in says {
        w.store.publish(host, [(Leaf { node: w.names["$a"], path: "let.value".parse().unwrap() }, one("x", x))].into());
        assert_eq!(w.get("$r", "size.w"), Value::Number(want));
    }
}

/// Whom a program reads is told also when it reads the same as before.
#[test]
fn a_link_that_changes_and_not_its_value_is_told() {
    let mut w = answered();
    let (b, q) = (w.names["$b"], w.names["$q"]);
    let mut links = |w: &mut World| {
        let had = w.settle(&|_| Says::default());
        let of = had.iter().find(|x| x.node == b).expect("it is told");
        (of.links.len(), of.source.is_some())
    };
    w.edit(&format!(r#"<set id="{b}" query.input="{{= record(of: record(), gap: {q}.let.value)}}"/>"#));
    assert_eq!(links(&mut w), (0, false));
    w.store.undo(0).unwrap();
    assert_eq!(links(&mut w), (1, false));
}

/// What an action answers is what it would have been when it was called: tried, or nothing if the text was left, and never over what was tried since.
#[test]
fn an_action_called_while_a_text_is_read_writes_nothing_after_it() {
    for leave in [false, true] {
        let mut w = answered();
        w.edit(r#"<narrative id="$n" name="story"/><write narrative="$n">:go[One.]{pitch=3}</write>"#);
        let n = narrative::find(w.store.tree(), "story").unwrap();
        w.store.go_to(n, 0, reading::How::At(1.)).unwrap();
        w.settle(&|_| Says::default());
        assert_eq!(w.get("$p", "let.value"), Value::Number(3.));
        w.store.call_action(w.names["$a"], "act", serde_json::json!({})).unwrap();
        let (ask, was) = (w.frame(), w.store.save());
        if leave { w.store.stop_reading() } else { w.store.set_through_handle(w.names["$p"], "let.value".parse().unwrap(), Value::Number(13.), "typed", Actor::Human, 0).unwrap(); }
        w.answer(&ask, &sets(r#"{"pitch":7}"#));
        assert_eq!((w.get("$p", "let.value"), w.store.save()), (Value::Number(if leave { 1. } else { 13. }), was));
    }
}

/// What one tries goes through a program, a stack and a constraint, and nothing of that is written, whoever else edits.
#[test]
fn what_a_program_makes_of_a_try_is_not_saved() {
    let mut store = Store::new();
    let plan = iron_document::edit::plan(&store, r#"<edit><composition name="scene" dims="2d"><let id="$p" name="pitch" value="100"/>
        <code_model id="$m" name="sim" model="code:js" source="defineModel(({pitch}) => ({outputs: {width: () => pitch()}}))" debounce="0" initial="{= record(scene: list(), data: record(width: 100))}" input="{= record(pitch: $p)}"/>
        <group id="$g" name="g" x="0" y="0" size.w="100" size.h="100" layout.mode="stack_x" layout.gap="10"><rect id="$a" name="a" w="{= get(get($m, 'data', record()), 'width', 100)}" h="20"/><rect id="$b" name="b" w="20" h="20"/></group>
        <rect id="$f" name="follower" x="110" y="50" w="10" h="10"/><constraint id="$c" kind="distance" value="50"/></composition>
        <narrative id="$n" name="story"/><write narrative="$n">::view{show=scene}

:go[One.]{pitch=100}</write></edit>"#, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let names = plan.aliases.clone();
    let rels = store.authored().next_relation_ids(2);
    let mut ops = plan.ops;
    for (id, to, role) in [(rels[0], "$b", "a"), (rels[1], "$f", "b")] {
        let data = [("role".to_owned(), Value::Str(role.into())), ("anchor".to_owned(), Value::Vec2([0., 0.]))].into();
        ops.push(Op::Link { rel: Relation { id, from: names["$c"], to: names[to], rel: RelKind::Constrains, data } });
    }
    store.apply(TransactionInput { label: "made".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops, exact: false }).unwrap();
    let mut w = World { store, names, now: 0. };
    let says = |t: &Told| Says { fresh: t.source.is_some(), ..data(&[("width", Out::Is(t.input["pitch"].as_f64().unwrap()))]) };
    w.settle(&says);
    let (n, f, p) = (w.names["$n"], w.names["$f"], w.names["$p"]);
    let x = |w: &World| (w.store.resolved(f, "transform2d.x".parse().unwrap()), w.store.tree().leaf(f, "transform2d.x".parse().unwrap()).unwrap().constant().cloned());
    let (was, stood) = (w.store.save(), x(&w));
    w.store.go_to(n, 0, reading::How::At(1.)).unwrap();
    w.store.set_through_handle(p, "let.value".parse().unwrap(), Value::Number(190.), "typed", Actor::Human, 0).unwrap();
    w.settle(&says);
    assert_ne!(x(&w).0, stood.0, "it is seen");
    assert_eq!((x(&w).1, w.store.save()), (stood.1.clone(), was));
    w.edit(r#"<let name="other" value="1"/>"#);
    assert!(w.frame().is_empty(), "the program is not asked again");
    assert_eq!(x(&w).1, stood.1, "nor by who edits something else");
    // Who edits the constraint itself has it solved.
    w.edit(&format!(r#"<set id="{}" value="60"/>"#, w.names["$c"]));
    assert_eq!((x(&w).1, w.store.tree().leaf(f, "transform2d.y".parse().unwrap()).unwrap().constant().cloned()), (stood.1, Some(Value::Number(60.))), "as it is without the try");
}

/// A press that writes and calls a program is one action.
#[test]
fn a_press_that_is_tried_has_what_it_calls_tried() {
    let mut w = World::new(&PAGE.replace("</edit>", r#"<group id="$button" in="$c"><on event="click" target="$p" to="8" model="{= $a.node}" action="act"/></group><narrative name="story" id="$n"/><write narrative="$n">:go[One.]{pitch=3}</write></edit>"#));
    let n = w.names["$n"];
    for leave in [false, true] {
        w.store.go_to(n, 0, reading::How::At(1.)).unwrap();
        w.settle(&|_| Says::default());
        let (was, gap) = (w.store.save(), w.get("$q", "let.value"));
        w.store.fire(w.names["$button"], "click", Actor::Human, 0).unwrap();
        let mut ask = w.frame();
        while ask[0].actions.is_empty() { w.answer(&ask, &|_| Says::default()); ask = w.more(); }
        if leave { w.store.stop_reading() }
        w.answer(&ask, &sets(r#"{"gap":7}"#));
        assert_eq!((w.get("$q", "let.value"), w.store.save() == was), (if leave { gap } else { Value::Number(7.) }, true));
        w.store.stop_reading();
    }
}
