//! Live models (plans/specs/one-graph.md §3.3) as the store sees them: what
//! each is told, what stands when an answer is late, wrong or for a model
//! that has gone, and what a hidden page costs.

use iron_document::query::{Data, Told};
use iron_document::*;

const PAGE: &str = r##"<edit>
  <composition id="$c" name="C" dims="2d"/>
  <composition id="$other" name="other" dims="2d"/>
  <let id="$p" name="pitch" value="1"/><let id="$q" name="gap" value="5"/>
  <code_model in="$c" id="$a" name="up" model="code:js" source="up" debounce="0" initial="{= record(scene: list())}" input="{= record(pitch: $p, gap: $q)}"/>
  <code_model in="$c" id="$b" name="down" model="code:js" source="down" debounce="0" initial="{= record(scene: list())}" input="{= record(of: get($a, 'data', 0), gap: $q)}"/>
  <group in="$c" id="$s" name="scene" repeat.each="{= get($b, 'scene', list())}"><rect id="$r" name="r" x="0" y="0" w="5" h="5"/><ellipse name="e" x="0" y="0" rx="5" ry="5"/></group>
</edit>"##;

struct World {
    store: Store,
    names: std::collections::BTreeMap<String, NodeId>,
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
    /// A frame, up to where the host would wait: what is told, and who is let go.
    fn frame(&mut self) -> (Vec<Told>, Vec<NodeId>) {
        self.now += 0.016;
        let mut due = self.store.advance_queries(self.now);
        let mut asks = self.store.live_asks(&mut due, self.now);
        assert!(due.is_empty(), "every model is live");
        let (more, rest) = self.store.live_data(self.now);
        asks.extend(more);
        (asks, rest)
    }
    /// An answer comes within the frame.
    fn answer(&mut self, bytes: Vec<u8>) {
        assert!(self.answer_and_ask(bytes).is_empty());
    }
    fn answer_and_ask(&mut self, bytes: Vec<u8>) -> Vec<Told> {
        assert!(self.store.take_live(&bytes).unwrap());
        let mut due = self.store.ask_queries(self.now).0;
        self.store.live_asks(&mut due, self.now)
    }
    fn get(&self, name: &str, leaf: &str) -> Value {
        self.store.resolved(self.names[name], leaf.parse().unwrap()).unwrap()
    }
    fn drawn(&self) -> Vec<(f64, f64)> {
        let at = |n, l: &str| self.store.resolved(n, l.parse().unwrap()).and_then(|v| v.as_f64()).unwrap();
        self.store.tree().children(self.names["$s"]).iter().filter(|k| k.is_expanded()).map(|k| self.store.tree().children(*k)[0]).map(|r| (at(r, "transform2d.x"), at(r, "transform2d.y"))).collect()
    }
}

/// What an answer says of shape `n`: that it went, came (its kind, its id, x
/// and y), or that its x or y is another. NaN: the program no longer says.
#[derive(Clone)]
enum Says {
    Gone(u32),
    Made(u32, u8, String, f64, f64),
    Said(u32, [Option<f64>; 2]),
}
use Says::*;
const ELLIPSE: u8 = 0;
const RECT: u8 = 5;

/// An answer as the worker writes one (`pack.ts`), every text spelled out.
struct Packet(Vec<u8>);
impl Packet {
    fn text(&mut self, s: &str) {
        self.0.extend(0u32.to_le_bytes());
        self.0.extend((s.len() as u32).to_le_bytes());
        self.0.extend(s.bytes());
    }
    fn number(&mut self, v: f64) {
        self.0.push(3);
        self.0.extend(v.to_le_bytes());
    }
    fn fields(&mut self, of: &[(&str, f64)]) {
        self.0.push(6);
        self.0.extend(0u32.to_le_bytes());
        self.0.extend((of.len() as u32).to_le_bytes());
        for (k, _) in of {
            self.text(k);
        }
        for (_, v) in of {
            self.number(*v);
        }
    }
    fn new(node: NodeId, seq: u64, fresh: bool, items: &[Says], order: Option<&[u32]>, data: Option<&[(&str, f64)]>) -> Vec<u8> {
        let mut p = Packet(vec![1]);
        p.text(&node.to_string());
        p.0.extend((seq as u32).to_le_bytes());
        p.0.push(fresh as u8 | (!items.is_empty() as u8) << 3 | (order.is_some() as u8) << 4 | (data.is_some() as u8) << 5);
        if !items.is_empty() {
            p.0.extend((items.len() as u32).to_le_bytes());
            for item in items {
                let (n, leaves) = match item {
                    Gone(n) => {
                        p.0.extend(n.to_le_bytes());
                        p.0.push(0);
                        continue;
                    }
                    Made(n, kind, id, x, y) => {
                        p.0.extend(n.to_le_bytes());
                        p.0.extend([1, *kind]);
                        p.text(id);
                        (n, [Some(*x), Some(*y)])
                    }
                    Said(n, leaves) => {
                        p.0.extend(n.to_le_bytes());
                        p.0.push(2);
                        (n, *leaves)
                    }
                };
                let _ = n;
                p.0.extend(leaves.iter().enumerate().map(|(i, v)| (v.is_some() as u32) << i).sum::<u32>().to_le_bytes());
                leaves.iter().flatten().for_each(|v| if v.is_nan() { p.0.push(0) } else { p.number(*v) });
            }
        }
        if let Some(order) = order {
            p.0.extend((order.len() as u32).to_le_bytes());
            order.iter().for_each(|n| p.0.extend(n.to_le_bytes()));
        }
        if let Some(data) = data {
            p.fields(data);
        }
        p.0
    }
    fn failed(node: NodeId, seq: u64, fresh: bool, why: &str) -> Vec<u8> {
        let mut p = Packet(vec![1]);
        p.text(&node.to_string());
        p.0.extend((seq as u32).to_le_bytes());
        p.0.push(fresh as u8 | 2);
        p.text(why);
        p.0
    }
}

/// Both models asked and answered: two rects.
fn answered() -> World {
    let mut w = World::new(PAGE);
    let (asks, _) = w.frame();
    let seq = |n: &str| asks.iter().find(|a| a.node == w.names[n]).unwrap().seq;
    let mut bytes = Packet::new(w.names["$a"], seq("$a"), true, &[], None, None);
    bytes.extend(Packet::new(w.names["$b"], seq("$b"), true, &[Made(0, RECT, "i".into(), 1., 2.), Made(1, RECT, "j".into(), 3., 4.)], Some(&[0, 1]), None));
    w.answer(bytes);
    assert_eq!(w.drawn(), [(1., 2.), (3., 4.)]);
    w
}
fn told(asks: &[Told]) -> Vec<(String, bool, serde_json::Value, Data)> {
    asks.iter().map(|a| (a.source.clone().unwrap_or_default(), a.source.is_some(), query::to_plain(&a.input), a.data)).collect()
}

#[test]
fn a_live_model_is_told_all_of_it_once_and_then_what_changed() {
    let mut w = World::new(PAGE);
    let (asks, _) = w.frame();
    let json = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
    assert_eq!(told(&asks), [("up".into(), true, json(r#"{"pitch":1.0,"gap":5.0}"#), Data::Never), ("down".into(), true, json(r#"{"gap":5.0}"#), Data::Never)]);
    assert_eq!(asks[1].links.iter().map(|l| (l.field.as_str(), l.node)).collect::<Vec<_>>(), [("of", w.names["$a"])], "it follows the other in the worker");
    let mut w = answered();
    w.set("$p", 2.);
    let (asks, _) = w.frame();
    assert_eq!(told(&asks), [(String::new(), false, json(r#"{"pitch":2.0}"#), Data::Never)]);
    // The one that follows it answers unasked, with the field that moved.
    w.answer([Packet::new(w.names["$a"], asks[0].seq, false, &[], None, None), Packet::new(w.names["$b"], 0, false, &[Said(1, [None, Some(9.)])], None, None)].concat());
    assert_eq!(w.drawn(), [(1., 2.), (3., 9.)]);
    assert_eq!((w.get("$a", "query.status"), w.get("$a", "query.stale")), (Value::Enum("ready".into()), Value::Bool(false)));
    // Another program is told everything again.
    w.edit(&format!(r#"<set id="{}" source="new"/>"#, w.names["$a"]));
    assert_eq!(told(&w.frame().0), [("new".into(), true, json(r#"{"pitch":2.0,"gap":5.0}"#), Data::Never)]);
}

#[test]
fn a_late_answer_is_shown_and_never_dropped() {
    let mut w = answered();
    w.set("$q", 6.);
    let first = w.frame().0;
    assert_eq!(w.get("$b", "query.status"), Value::Enum("ready".into()), "the frame may yet have it");
    w.set("$q", 7.);
    let second = w.frame().0;
    assert_eq!((w.get("$b", "query.status"), w.get("$b", "query.stale")), (Value::Enum("ready".into()), Value::Bool(false)));
    w.frame();
    assert_eq!((w.get("$b", "query.status"), w.get("$b", "query.stale")), (Value::Enum("pending".into()), Value::Bool(true)));
    let of = |a: &[Told], w: &World| a.iter().find(|a| a.node == w.names["$b"]).unwrap().seq;
    // The answer to the ask that was passed: the next one builds on it.
    w.answer(Packet::new(w.names["$b"], of(&first, &w), false, &[Said(0, [Some(6.), None])], None, None));
    assert_eq!((w.drawn(), w.get("$b", "query.status")), (vec![(6., 2.), (3., 4.)], Value::Enum("pending".into())));
    w.answer(Packet::new(w.names["$b"], of(&second, &w), false, &[Said(0, [None, Some(7.)])], None, None));
    assert_eq!((w.drawn(), w.get("$b", "query.status")), (vec![(6., 7.), (3., 4.)], Value::Enum("ready".into())));
}

#[test]
fn a_failure_keeps_the_picture_and_a_lost_model_is_told_everything() {
    let mut w = answered();
    w.set("$q", 6.);
    let seq = w.frame().0.iter().find(|a| a.node == w.names["$b"]).unwrap().seq;
    w.answer(Packet::failed(w.names["$b"], seq, false, "bad"));
    assert_eq!((w.drawn(), w.get("$b", "query.error")), (vec![(1., 2.), (3., 4.)], Value::Str("bad".into())));
    w.set("$q", 7.);
    let asks = w.frame().0;
    assert!(asks.iter().all(|a| a.source.is_none()), "it is still set up");
    w.answer(Packet::failed(w.names["$b"], asks.iter().find(|a| a.node == w.names["$b"]).unwrap().seq, false, "bad"));
    w.answer(Packet::failed(w.names["$b"], 0, true, "stopped"));
    assert!(w.frame().0.is_empty(), "not asked again until something changes");
    w.set("$q", 8.);
    let asks = w.frame().0;
    assert_eq!(asks.iter().map(|a| (a.node == w.names["$b"], a.source.is_some())).collect::<Vec<_>>(), [(false, false), (true, true)]);
    // A packet that does not fit what is held is an error, not a crash.
    w.answer(Packet::new(w.names["$b"], 0, false, &[Said(9, [Some(1.), None])], None, None));
    assert_eq!(w.get("$b", "query.error"), Value::Str("shape 9 changed before it was there".into()));
    assert!(w.store.take_live(&[1, 2, 3]).is_err());
}

/// It is stopped, and forgotten, while a change to it is on the way.
#[test]
fn a_model_lost_behind_its_newest_ask_is_asked_anew() {
    let mut w = answered();
    let ask = |w: &mut World, q: f64| {
        w.set("$q", q);
        w.frame().0.into_iter().find(|a| a.node == w.names["$b"]).unwrap()
    };
    let (first, second) = (ask(&mut w, 6.), ask(&mut w, 7.));
    assert!(second.source.is_none());
    let asks = w.answer_and_ask(Packet::failed(w.names["$b"], first.seq, true, "never ends"));
    assert_eq!(told(&asks), [("down".into(), true, serde_json::json!({"gap": 7.0}), Data::Never)]);
    w.answer(Packet::new(w.names["$b"], asks[0].seq, true, &[Made(0, RECT, "i".into(), 7., 2.)], Some(&[0]), None));
    assert_eq!((w.drawn(), w.get("$b", "query.status")), (vec![(7., 2.)], Value::Enum("ready".into())));
    // Lost at its newest ask, it waits for its inputs to change.
    let third = ask(&mut w, 8.);
    w.answer(Packet::failed(w.names["$b"], third.seq, true, "never ends"));
    assert!(w.frame().0.is_empty());
}

#[test]
fn a_model_that_goes_is_let_go_and_its_answer_is_nothing() {
    let mut w = answered();
    w.set("$q", 6.);
    let seq = w.frame().0[0].seq;
    let b = w.names["$b"];
    w.edit(&format!(r#"<delete id="{b}"/>"#));
    assert!(!w.store.take_live(&Packet::new(b, seq, false, &[Said(0, [Some(6.), None])], None, None)).unwrap());
    assert_eq!(w.frame().1, [b]);
    w.store.undo(1).unwrap().unwrap();
    assert!(w.frame().0.iter().any(|a| a.node == b && a.source.is_some()), "back, it is set up anew");
}

#[test]
fn outputs_are_sent_to_whoever_reads_them_and_once_nothing_moves() {
    let mut w = answered();
    let a = w.names["$a"];
    // Read here: they come with every answer.
    w.edit(&format!(r#"<let id="$r" name="reader" value="{{= get(get({a}.query.value, 'data', 0), 'n', 0)}}"/>"#));
    let asks = w.frame().0;
    assert_eq!(asks.iter().map(|x| (x.node, x.data)).collect::<Vec<_>>(), [(a, Data::Always)]);
    w.answer(Packet::new(a, asks[0].seq, false, &[], None, Some(&[("n", 4.)])));
    assert_eq!(w.store.tree().live_nodes().find_map(|n| w.store.resolved(n.id, "let.value".parse().unwrap()).filter(|v| *v == Value::Number(4.))), Some(Value::Number(4.)));
    // The input of the model that follows it now holds them. That is no news to it.
    assert!(w.frame().0.is_empty());
    // Nobody reads the other's: they come a moment after the last change.
    let mut told = Vec::new();
    for _ in 0..12 {
        for x in w.frame().0 {
            told.push((x.node, x.data));
            w.answer(Packet::new(x.node, x.seq, false, &[], None, Some(&[("m", 1.)])));
        }
    }
    assert_eq!(told, [(w.names["$b"], Data::Once)]);
    assert!(!w.store.query_tick_due() && w.store.pending_queries().is_empty(), "and then it rests");
    assert_eq!(w.get("$b", "query.value").field("data").and_then(|d| d.field("m")), Some(&Value::Number(1.)));
}

/// An agent asks how a model stands, and then reads its outputs: they are not left for later.
#[test]
fn who_waits_for_a_model_waits_for_its_outputs_too() {
    let mut w = answered();
    let (a, b) = (w.names["$a"], w.names["$b"]);
    w.set("$q", 7.);
    assert_eq!(w.store.request_models(&[b]), [a, b], "and what it reads");
    let asks = w.frame().0;
    assert_eq!(asks.iter().map(|x| (x.node, x.data)).collect::<Vec<_>>(), [(a, Data::Once), (b, Data::Once)]);
    // Whoever waits hears a change, also when the outputs turn out the same.
    let status = |w: &World| w.get("$b", "query.status").as_str().map(str::to_owned);
    assert_eq!(status(&w).as_deref(), Some("pending"));
    for x in asks { w.answer(Packet::new(x.node, x.seq, false, &[], None, Some(&[(if x.node == b { "m" } else { "n" }, 7.)]))); }
    w.frame();
    assert_eq!(status(&w).as_deref(), Some("ready"));
    w.store.request_models(&[b]);
    assert!(!w.store.query_busy(b), "and asking again asks nothing");
    assert_eq!(w.get("$b", "query.value").field("data").and_then(|d| d.field("m")), Some(&Value::Number(7.)));
}

#[test]
fn a_hidden_page_s_models_rest_and_wake_to_what_changed() {
    let mut w = answered();
    let other = w.names["$other"];
    let here = w.names["$c"];
    w.store.set_observe_all(false);
    w.store.observe(Interest::Nodes(vec![other]));
    let (asks, mut rest) = w.frame();
    rest.sort();
    assert_eq!((asks.len(), rest), (0, vec![w.names["$a"], w.names["$b"]]));
    w.set("$p", 3.);
    assert!(w.frame().0.is_empty() && w.frame().1.is_empty());
    let shown = w.store.observe(Interest::Nodes(vec![here]));
    let asks = w.frame().0;
    assert!(asks.iter().all(|a| a.source.is_some()) && asks.len() == 2, "both are set up again: {asks:?}");
    assert_eq!(w.drawn(), [(1., 2.), (3., 4.)], "meanwhile the last picture stands");
    w.store.unobserve(shown);
    // A look at one that is hidden: its outputs, once, and it rests again.
    let mut w = answered();
    w.store.set_observe_all(false);
    w.store.observe(Interest::Nodes(vec![other]));
    w.frame();
    let b = w.names["$b"];
    let mut looked = Vec::new();
    for _ in 0..6 {
        w.store.request_models(&[b]);
        for x in w.frame().0 {
            looked.push((x.node == b, x.data));
            w.answer(Packet::new(x.node, x.seq, x.source.is_some(), &[], x.source.is_some().then_some(&[]), Some(&[("m", 2.)])));
        }
    }
    assert_eq!(w.get("$b", "query.value").field("data").and_then(|d| d.field("m")), Some(&Value::Number(2.)));
    assert!(looked.len() <= 4 && looked.iter().all(|l| l.1 == Data::Once), "{looked:?}");
    assert!(w.store.pending_queries().is_empty());
}

/// `bytes`, one model's part, saying that its clock runs.
fn runs(node: NodeId, mut bytes: Vec<u8>) -> Vec<u8> {
    bytes[1 + 8 + node.to_string().len() + 4] |= 128;
    bytes
}

#[test]
fn a_clock_that_runs_gives_time_once_a_frame_and_a_slow_model_one_longer_step() {
    let mut w = answered();
    let (a, b, still) = (w.names["$a"], w.names["$b"], 0.016);
    let step = |asks: &[Told]| asks.iter().map(|x| (x.node, x.dt.map(|d| (d * 1000.).round()))).collect::<Vec<_>>();
    w.set("$p", 2.);
    let seq = w.frame().0[0].seq;
    w.answer(runs(a, Packet::new(a, seq, false, &[], None, None)));
    assert!(w.store.advance(w.now).wake.continuous, "frames keep coming");
    let asks = w.frame().0;
    assert_eq!(step(&asks), [(a, Some(17.))], "a frame's, at first");
    // It is slow: no step waits behind another.
    assert!(w.frame().0.is_empty() && w.frame().0.is_empty());
    w.answer(runs(a, Packet::new(a, asks[0].seq, false, &[], None, None)));
    let asks = w.frame().0;
    assert_eq!(step(&asks), [(a, Some(3. * still * 1000.))]);
    w.answer(runs(a, Packet::new(a, asks[0].seq, false, &[], None, None)));
    // An input that moves goes with the time, in one ask.
    w.set("$q", 9.);
    let asks = w.frame().0;
    assert_eq!(step(&asks), [(a, Some(16.)), (b, None)]);
    // It stops by itself, and time with it.
    w.answer([Packet::new(a, asks[0].seq, false, &[], None, None), Packet::new(b, asks[1].seq, false, &[], None, None)].concat());
    for _ in 0..12 {
        for x in w.frame().0 {
            assert_eq!((x.dt, x.data), (None, Data::Once));
            w.answer(Packet::new(x.node, x.seq, false, &[], None, Some(&[("m", 1.)])));
        }
    }
    assert!(!w.store.query_tick_due() && !w.store.advance(w.now).wake.continuous, "and it rests");
}

#[test]
fn a_hidden_model_is_given_no_time() {
    let mut w = answered();
    let (a, here) = (w.names["$a"], w.names["$c"]);
    w.answer(runs(a, Packet::new(a, 0, false, &[], None, None)));
    w.store.set_observe_all(false);
    w.store.observe(Interest::Nodes(vec![w.names["$other"]]));
    assert!(w.frame().1.contains(&a));
    assert!(w.frame().0.is_empty() && !w.store.advance(w.now).wake.continuous);
    w.now += 60.;
    w.store.observe(Interest::Nodes(vec![here]));
    let seq = w.frame().0.iter().find(|x| x.node == a && x.source.is_some() && x.dt.is_none()).unwrap().seq;
    w.answer(runs(a, Packet::new(a, seq, true, &[], Some(&[]), None)));
    let dt = w.frame().0.iter().find(|x| x.node == a).unwrap().dt.unwrap();
    assert!(dt < 0.02, "the minute it was hidden has not passed for it: {dt}");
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
        let mut items: Vec<Says> = if fresh { Vec::new() } else { was.iter().filter(|w| !held.iter().any(|h| h.0 == w.0)).map(|w| Gone(w.0)).collect() };
        for h in &held {
            match was.iter().find(|w| w.0 == h.0).filter(|_| !fresh) {
                None => items.push(Made(h.0, h.1, h.2.clone(), h.3, h.4)),
                Some(w) => items.push(Said(h.0, [differ(w.3, h.3), differ(w.4, h.4)])),
            }
        }
        let order: Vec<u32> = held.iter().map(|h| h.0).collect();
        w.set("$q", step as f64);
        let (asks, _) = w.frame();
        let seq = |n: &str| asks.iter().find(|a| a.node == w.names[n]).unwrap().seq;
        let mut bytes = Packet::new(w.names["$a"], seq("$a"), false, &[], None, None);
        bytes.extend(Packet::new(w.names["$b"], seq("$b"), fresh, &items, Some(&order), None));
        w.answer(bytes);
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

fn rects(w: &World) -> Vec<NodeId> {
    w.store.tree().children(w.names["$s"]).iter().filter(|k| k.is_expanded()).map(|k| w.store.tree().children(*k)[0]).collect()
}

#[test]
fn a_move_and_a_release_are_told_to_the_model_as_it_stands() {
    let mut w = answered();
    for (k, preview) in [true, true, false].into_iter().enumerate() {
        w.store.call_action(w.names["$b"], "drag", serde_json::json!({"at": k}), preview).unwrap();
        let mut due = w.store.take_action_requests();
        let mut asks = w.store.live_asks(&mut due, w.now);
        asks.extend(w.frame().0);
        assert_eq!(told(&asks), [("".into(), false, serde_json::json!({}), Data::Never)], "nothing but the action, call {k}");
        assert!(asks[0].action.is_some());
        w.answer(Packet::new(w.names["$b"], asks[0].seq, false, &[Said(0, [Some(k as f64), None])], None, None));
        assert_eq!(w.drawn()[0], (k as f64, 2.));
    }
}

/// A person's value stands over the program's, which goes on beneath it.
#[test]
fn an_override_wins_and_the_program_goes_on_beneath_it() {
    let mut w = answered();
    let (scene, rect, b) = (w.names["$s"], w.names["$r"], w.names["$b"]);
    let over = |w: &mut World, x: f64| w.edit(&format!(r##"<override in="{scene}" id="$o" override.target="{{= #x}}" override.leaf="transform2d.x" override.value="{x}"/>"##).replace("{= #x}", &format!("#~i/{}", rect.to_string().trim_start_matches('#'))));
    over(&mut w, 40.);
    assert_eq!(w.drawn(), [(40., 2.), (3., 4.)]);
    let say = |w: &mut World, says: Says| w.answer(Packet::new(b, 0, false, &[says], None, None));
    say(&mut w, Said(0, [Some(8.), Some(9.)]));
    assert_eq!(w.drawn(), [(40., 9.), (3., 4.)]);
    // One undo takes it away, and the newest is there.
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
    let b = w.names["$b"];
    w.edit(&format!(r#"<set id="{}" repeat.omit="{{= list('i')}}"/>"#, w.names["$s"]));
    assert_eq!(w.drawn(), [(3., 4.)]);
    w.answer(Packet::new(b, 0, false, &[Said(0, [Some(8.), None])], None, None));
    w.store.undo(0).unwrap().unwrap();
    assert_eq!(w.drawn(), [(8., 2.), (3., 4.)]);
    w.edit(&format!(r#"<delete id="{}"/>"#, w.names["$s"]));
    w.answer(Packet::new(b, 0, false, &[Said(1, [None, Some(7.)])], None, None));
    w.store.undo(0).unwrap().unwrap();
    assert_eq!(w.drawn(), [(8., 2.), (3., 7.)]);
    assert!(w.frame().0.iter().all(|a| a.source.is_none()), "nothing is set up again");
}

/// What a program changes costs one write for each leaf, however many shapes there are.
#[test]
fn a_change_writes_its_leaves_and_runs_nothing_else() {
    let mut w = answered();
    let b = w.names["$b"];
    w.store.take_changes();
    let before = w.store.reactive().evaluations;
    w.answer(Packet::new(b, 0, false, &[Said(0, [Some(8.), None])], None, None));
    assert_eq!(w.store.reactive().evaluations - before, 0, "no formula");
    let changes = w.store.take_changes();
    assert!(changes.nodes().contains(&rects(&w)[0]) && !changes.nodes().contains(&rects(&w)[1]));
}
