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
    fn new(node: NodeId, seq: u64, fresh: bool, items: &[Says], order: Option<(u32, u32, &[u32])>, data: Option<&[(&str, f64)]>) -> Vec<u8> {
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
        if let Some((at, gone, order)) = order {
            p.0.extend(at.to_le_bytes());
            p.0.extend(gone.to_le_bytes());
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
    bytes.extend(Packet::new(w.names["$b"], seq("$b"), true, &[Made(0, RECT, "i".into(), 1., 2.), Made(1, RECT, "j".into(), 3., 4.)], Some((0, 0, &[0, 1])), None));
    w.answer(bytes);
    assert_eq!(w.drawn(), [(1., 2.), (3., 4.)]);
    w
}
fn told(asks: &[Told]) -> Vec<(String, bool, serde_json::Value, Data)> {
    asks.iter().map(|a| (a.source.as_deref().unwrap_or_default().to_owned(), a.source.is_some(), query::to_plain(&a.input), a.data)).collect()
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
    w.answer(Packet::new(w.names["$b"], asks[1].seq, true, &[Said(9, [Some(1.), None])], None, None));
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
    w.answer(Packet::new(w.names["$b"], asks[0].seq, true, &[Made(0, RECT, "i".into(), 7., 2.)], Some((0, 0, &[0])), None));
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
            w.answer(Packet::new(x.node, x.seq, x.source.is_some(), &[], x.source.is_some().then_some((0, 0, &[])), Some(&[("m", 2.)])));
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
    w.answer(runs(a, Packet::new(a, seq, true, &[], Some((0, 0, &[])), None)));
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
        let mut items: Vec<Says> = if fresh { Vec::new() } else { was.iter().filter(|w| !held.iter().any(|h| h.0 == w.0)).map(|w| Gone(w.0)).collect() };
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
        let moved = (at as u32, (stood.len() - at - end) as u32, &order[at..order.len() - end]);
        w.set("$q", step as f64);
        let (asks, _) = w.frame();
        let seq = |n: &str| asks.iter().find(|a| a.node == w.names[n]).unwrap().seq;
        let mut bytes = Packet::new(w.names["$a"], seq("$a"), false, &[], None, None);
        bytes.extend(Packet::new(w.names["$b"], seq("$b"), fresh, &items, Some(moved), None));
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

/// Programs that answer in the frame that asks, each with `y` worked out from
/// what it was told by `of`. How often each ran, on what, and who was kept back.
struct Ran {
    asks: Vec<(NodeId, serde_json::Value)>,
    back: Vec<Vec<NodeId>>,
}
fn run_frame(w: &mut World, known: &mut std::collections::BTreeMap<NodeId, serde_json::Map<String, serde_json::Value>>, of: &dyn Fn(NodeId, &serde_json::Map<String, serde_json::Value>) -> f64) -> Ran {
    let mut ran = Ran { asks: vec![], back: vec![] };
    let mut asks = w.frame().0;
    let mut rounds = 0;
    while !asks.is_empty() {
        rounds += 1;
        assert!(rounds < 40, "it goes round for ever");
        ran.back.push(w.store.programs_back());
        let mut bytes = vec![];
        for a in &asks {
            let input = query::to_plain(&a.input);
            let all = known.entry(a.node).or_default();
            if a.source.is_some() {
                all.clear();
            }
            all.extend(input.as_object().unwrap().clone());
            ran.asks.push((a.node, input));
            bytes.extend(Packet::new(a.node, a.seq, a.source.is_some(), &[], None, Some(&[("y", of(a.node, all))])));
        }
        asks = w.answer_and_ask(bytes);
    }
    ran
}
fn field(all: &serde_json::Map<String, serde_json::Value>, k: &str) -> f64 {
    all[k].as_f64().unwrap()
}
const HEAD: &str = r##"<composition id="$c" name="C" dims="2d"/><let id="$s" name="s" value="1"/>"##;
fn program(id: &str, input: &str) -> String {
    format!(r##"<code_model in="$c" id="${id}" name="{id}" model="code:js" source="{id}" debounce="0" initial="{{= record(scene: list(), data: record(y: 0))}}" input="{{= record({input})}}"/>"##)
}
fn formula(id: &str, e: &str) -> String {
    format!(r##"<let id="${id}" name="{id}" value="{{= {e}}}"/>"##)
}
const Y: &str = "get(get($m, 'data', record(y: 0)), 'y', 0)";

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
            let ran = run_frame(&mut w, &mut known, &of);
            assert_eq!(ran.asks.len(), n, "each once, in a chain of {n}");
            let want = (0..n).fold(2. * s + 1., |v, _| 2. * (v + 0.5) + 1.);
            assert_eq!(w.get("$last", "let.value").as_f64(), Some(want), "a chain of {n}");
        }
    }
}

#[test]
fn a_program_that_reads_another_through_a_formula_runs_once_on_what_belongs_together() {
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
    let ran = run_frame(&mut w, &mut known, &of);
    assert_eq!(ran.asks, [(a, serde_json::json!({"s": 5.})), (b, serde_json::json!({"s": 5., "x": 30.}))]);
}

#[test]
fn a_program_that_follows_another_waits_for_what_it_also_reads_through_rust() {
    // `f` stops at 20: then only what is followed in the worker has changed.
    let xml = [HEAD, &program("a", "s: $s"), &formula("f", &format!("min(20, 2 * {})", Y.replace("$m", "$a"))), &program("b", "a: get($a, 'data', 0), x: $f"), &program("after", "b: get($b, 'data', 0)")].concat();
    let mut w = World::new(&format!("<edit>{xml}</edit>"));
    let (a, b, after) = (w.names["$a"], w.names["$b"], w.names["$after"]);
    let of = |_, all: &serde_json::Map<String, serde_json::Value>| all.get("s").map_or(0., |s| 3. * s.as_f64().unwrap());
    let mut known = Default::default();
    run_frame(&mut w, &mut known, &of);
    for (s, x) in [(2., serde_json::json!({"x": 12.})), (4., serde_json::json!({"x": 20.})), (5., serde_json::json!({}))] {
        w.set("$s", s);
        let ran = run_frame(&mut w, &mut known, &of);
        assert_eq!(ran.asks, [(a, serde_json::json!({"s": s})), (b, x), (after, serde_json::json!({}))]);
        assert_eq!(ran.back, [vec![b, after], vec![]], "kept back while `a` runs, then not");
    }
}

#[test]
fn programs_that_read_each_other_are_named_and_end() {
    let xml = [HEAD, &program("a", "x: $f, s: $s"), &program("b", "x: $g"), &formula("f", &format!("{} + 1", Y.replace("$m", "$b"))), &formula("g", &format!("{} + 1", Y.replace("$m", "$a")))].concat();
    let mut w = World::new(&format!("<edit>{xml}</edit>"));
    let mut known = Default::default();
    // One that comes to rest is no trouble.
    run_frame(&mut w, &mut known, &|_, all| (field(all, "x") * 0.).min(1.));
    run_frame(&mut w, &mut known, &|_, all| (field(all, "x") * 0.).min(1.));
    assert!(w.store.problems().iter().all(|p| p.kind != "program"));
    w.set("$s", 2.);
    run_frame(&mut w, &mut known, &|_, all| field(all, "x") + 1.);
    let said: Vec<_> = w.store.problems().into_iter().filter(|p| p.kind == "program").collect();
    assert_eq!(said.len(), 1, "{said:?}");
}

#[test]
fn nothing_waits_for_a_program_that_is_slow() {
    let xml = [HEAD, &program("a", "s: $s"), &formula("f", &format!("2 * {}", Y.replace("$m", "$a"))), &program("b", "s: $s, x: $f")].concat();
    let mut w = World::new(&format!("<edit>{xml}</edit>"));
    let (a, b) = (w.names["$a"], w.names["$b"]);
    let mut known = Default::default();
    run_frame(&mut w, &mut known, &|_, all| field(all, "s"));
    let who = |asks: &[Told]| asks.iter().map(|a| a.node).collect::<Vec<_>>();
    w.set("$s", 2.);
    let first = w.frame().0;
    assert_eq!(who(&first), [a]);
    w.set("$s", 3.);
    assert_eq!(who(&w.frame().0), [a, b], "it did not answer in its frame");
    w.set("$s", 4.);
    let asks = w.frame().0;
    assert_eq!(who(&asks), [a, b], "nor in the next");
    assert!(w.answer_and_ask(Packet::new(a, asks[0].seq, false, &[], None, Some(&[("y", 4.)]))).iter().all(|t| t.node == b));
    w.set("$s", 5.);
    assert_eq!(who(&w.frame().0), [a], "it kept up again");
}

#[test]
fn an_answer_from_before_a_new_program_is_dropped() {
    let mut w = answered();
    let b = w.names["$b"];
    w.set("$q", 6.);
    let old = w.frame().0.iter().find(|a| a.node == b).unwrap().seq;
    w.edit(&format!(r#"<set id="{b}" query.source="other"/>"#));
    let new = w.frame().0.iter().find(|a| a.node == b).unwrap().seq;
    assert!(!w.store.take_live(&Packet::new(b, old, false, &[Said(0, [Some(9.), None])], None, None)).unwrap());
    w.store.ask_queries(w.now);
    assert_eq!(w.drawn()[0], (1., 2.));
    w.answer(Packet::new(b, new, true, &[Made(0, RECT, "i".into(), 7., 2.)], Some((0, 0, &[0])), None));
    assert_eq!(w.drawn(), [(7., 2.)]);
}

/// A program can be set up, and one thing it draws fail at first.
#[test]
fn a_program_that_fails_at_first_says_why_and_draws_once_it_can() {
    let mut w = World::new(PAGE);
    let b = w.names["$b"];
    let seq = w.frame().0.iter().find(|x| x.node == b).unwrap().seq;
    w.answer(Packet::failed(b, seq, false, "x is too small"));
    w.frame();
    assert_eq!([w.get("$b", "query.status"), w.get("$b", "query.error")], [Value::Enum("error".into()), Value::Str("x is too small".into())]);
    // It holds the program still, and its first picture is all of it.
    w.set("$q", 6.);
    let ask = w.frame().0.into_iter().find(|x| x.node == b).unwrap();
    assert!(ask.source.is_none());
    w.answer(Packet::new(b, ask.seq, true, &[Made(0, RECT, "i".into(), 2., 3.)], Some((0, 0, &[0])), None));
    assert_eq!((w.drawn(), w.get("$b", "query.error")), (vec![(2., 3.)], Value::Str(String::new())));
    // Also when nobody asked: what it follows moved.
    let mut w = World::new(PAGE);
    let seq = w.frame().0.iter().find(|x| x.node == b).unwrap().seq;
    w.answer(Packet::failed(b, seq, false, "nothing to read"));
    w.answer(Packet::new(b, 0, true, &[Made(0, RECT, "i".into(), 4., 5.)], Some((0, 0, &[0])), None));
    assert_eq!(w.drawn(), [(4., 5.)]);
}

/// An action's part of an answer: what it set.
fn acted(node: NodeId, seq: u64, set: &str) -> Vec<u8> {
    let mut p = Packet(vec![1]);
    p.text(&node.to_string());
    p.0.extend((seq as u32).to_le_bytes());
    p.0.push(4);
    p.text("setPitch");
    p.text(set);
    p.0
}

#[test]
fn what_an_action_sets_does_not_undo_a_later_edit() {
    let mut w = answered();
    let a = w.names["$a"];
    let call = |w: &mut World| {
        w.store.call_action(a, "setPitch", Default::default(), false).unwrap();
        let mut due = w.store.take_action_requests();
        w.store.live_asks(&mut due, w.now)[0].seq
    };
    // Two in a row: the second counts on the first, and both are written.
    let (one, two) = (call(&mut w), call(&mut w));
    for (seq, set) in [(one, r#"{"pitch":2}"#), (two, r#"{"pitch":3}"#)] {
        for x in w.answer_and_ask(acted(a, seq, set)) {
            w.answer(Packet::new(x.node, x.seq, false, &[], None, None));
        }
    }
    assert_eq!(w.get("$p", "let.value"), Value::Number(3.));
    let late = call(&mut w);
    w.set("$p", 13.);
    w.frame();
    w.store.take_live(&acted(a, late, r#"{"pitch":7}"#)).unwrap();
    let mut due = w.store.ask_queries(w.now).0;
    let told = w.store.live_asks(&mut due, w.now);
    assert_eq!(w.get("$p", "let.value"), Value::Number(13.));
    assert!(w.get("$a", "query.error").as_str().unwrap().contains("pitch was changed"));
    // Its program has 7, and is told all again.
    let told = told.iter().find(|t| t.node == a).unwrap();
    assert!(told.source.is_some() && told.input.field("pitch") == Some(&Value::Number(13.)));
    w.answer(Packet::new(a, told.seq, true, &[], Some((0, 0, &[])), None));
    assert!(w.get("$a", "query.error").as_str().unwrap().contains("pitch was changed"), "it is said until something else happens");
    w.set("$p", 14.);
    w.frame();
    assert_eq!(w.get("$a", "query.error"), Value::Str(String::new()));
    // One that threw set nothing: its picture is good, and it is said too.
    let bad = call(&mut w);
    w.answer([Packet::new(a, bad, false, &[Made(9, RECT, "k".into(), 0., 0.)], Some((0, 0, &[9])), None), Packet::failed(a, bad, false, "oops")].concat());
    assert_eq!(w.get("$a", "query.error"), Value::Str("oops".into()));
    assert!(w.store.pending_queries().is_empty() || w.get("$a", "query.status") != Value::Enum("pending".into()));
}

/// Called right after an edit, before any frame: it is of what the edit made.
#[test]
fn an_action_called_right_after_an_edit_goes_with_it() {
    let mut w = answered();
    let a = w.names["$a"];
    w.set("$p", 5.);
    w.store.call_action(a, "setPitch", Default::default(), false).unwrap();
    let mut due = w.store.take_action_requests();
    let told = w.store.live_asks(&mut due, w.now).remove(0);
    assert_eq!(told.input.field("pitch"), Some(&Value::Number(5.)));
    w.answer_and_ask(acted(a, told.seq, r#"{"pitch":7}"#));
    assert_eq!(w.get("$p", "let.value"), Value::Number(7.));
    assert_eq!(w.get("$a", "query.error"), Value::Str(String::new()));
}

/// Its input reads another's output through a formula, which the worker does not run.
#[test]
fn a_formula_between_two_programs_stays_live() {
    let mut w = World::new(&PAGE.replace("of: get($a, 'data', 0)", "of: 2 * get(get($a, 'data', record(y: 0)), 'y', 0)"));
    let (a, b) = (w.names["$a"], w.names["$b"]);
    for y in [5., 6., 7.] {
        let mut told = None;
        let mut asks = w.frame().0;
        while !asks.is_empty() {
            let mut all = Vec::new();
            for x in asks {
                // Only what is asked for is sent.
                let data = (x.node == a && x.data != Data::Never).then_some([("y", y)]);
                all.extend(Packet::new(x.node, x.seq, x.source.is_some(), &[], None, data.as_ref().map(|d| &d[..])));
                if x.node == b {
                    told = x.input.field("of").cloned().or(told);
                }
            }
            asks = w.answer_and_ask(all);
        }
        assert_eq!(told, Some(Value::Number(2. * y)));
        w.set("$p", y + 1.);
    }
}

/// Both rested with nothing left to say, and only the second one's input
/// changes: the first is set up again too, since the second reads it there.
#[test]
fn a_program_wakes_with_those_it_follows() {
    let mut w = World::new(&PAGE.replace("pitch: $p, gap: $q", "pitch: $p"));
    let (a, b) = (w.names["$a"], w.names["$b"]);
    for _ in 0..16 {
        let mut asks = w.frame().0;
        while !asks.is_empty() {
            let part = |x: &Told| Packet::new(x.node, x.seq, x.source.is_some(), &[], None, (x.data != Data::Never).then_some(&[("x", 1.)][..]));
            asks = w.answer_and_ask(asks.iter().flat_map(part).collect());
        }
    }
    w.store.set_observe_all(false);
    w.store.observe(Interest::Nodes(vec![w.names["$other"]]));
    let mut rest = w.frame().1;
    rest.sort();
    assert_eq!(rest, [a, b]);
    w.set("$q", 11.);
    w.store.observe(Interest::Nodes(vec![w.names["$c"]]));
    let mut asks: Vec<_> = w.frame().0.iter().map(|x| (x.node, x.source.is_some())).collect();
    asks.sort();
    assert_eq!(asks, [(a, true), (b, true)]);
}

/// `bytes`, one model's part with nothing after its flags, and its size.
fn sized(node: NodeId, mut bytes: Vec<u8>, w: f64, h: f64) -> Vec<u8> {
    bytes[1 + 8 + node.to_string().len() + 4] |= 64;
    bytes.extend(w.to_le_bytes());
    bytes.extend(h.to_le_bytes());
    bytes
}

#[test]
fn a_size_a_program_no_longer_says_is_gone() {
    let mut w = answered();
    let a = w.names["$a"];
    let size = |w: &World| [w.store.resolved(a, "query.size".parse().unwrap()), w.get("$a", "query.value").field("size").cloned()].map(|v| v.and_then(|v| Some([v.field("w")?.as_f64()?, v.field("h")?.as_f64()?])));
    let none = size(&w);
    let ask = |w: &mut World, p: f64| {
        w.set("$p", p);
        w.frame().0[0].seq
    };
    let seq = ask(&mut w, 2.);
    w.answer(sized(a, Packet::new(a, seq, false, &[], None, None), 100., 40.));
    assert_eq!(size(&w), [Some([100., 40.]); 2]);
    // What says nothing of it leaves it.
    let seq = ask(&mut w, 3.);
    w.answer(Packet::new(a, seq, false, &[], None, None));
    assert_eq!(size(&w), [Some([100., 40.]); 2]);
    let seq = ask(&mut w, 4.);
    w.answer(sized(a, Packet::new(a, seq, false, &[], None, None), 0., 0.));
    assert_eq!(size(&w), none);
    // Another program in its place starts without one.
    let seq = ask(&mut w, 5.);
    w.answer(sized(a, Packet::new(a, seq, false, &[], None, None), 100., 40.));
    w.edit(&format!(r#"<set id="{a}" source="new"/>"#));
    let seq = w.frame().0[0].seq;
    w.answer(Packet::new(a, seq, true, &[], None, None));
    assert_eq!(size(&w), none);
}

#[test]
fn a_packet_that_cannot_be_is_refused() {
    let mut w = answered();
    let b = w.names["$b"];
    w.set("$q", 6.);
    let seq = w.frame().0.iter().find(|a| a.node == b).unwrap().seq;
    w.answer(Packet::new(b, seq, false, &[Gone(0), Said(0, [Some(1.), None])], Some((0, 1, &[])), None));
    assert!(w.get("$b", "query.error").as_str().unwrap().contains("had gone"));
    // A list in a list, deeper than the program's side lets through.
    let mut p = Packet(vec![1]);
    p.text(&b.to_string());
    p.0.extend(0u32.to_le_bytes());
    p.0.push(32);
    for _ in 0..200_000 {
        p.0.push(5);
        p.0.extend(1u32.to_le_bytes());
    }
    assert!(w.store.take_live(&p.0).is_err());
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

/// An action goes to what it was called on: not to what its input is bound to
/// since, though that holds the same, nor for another program.
#[test]
fn an_action_does_not_follow_its_program_elsewhere() {
    let start = || {
        let mut w = answered();
        w.set("$q", 1.);
        for x in w.frame().0 {
            w.answer(Packet::new(x.node, x.seq, false, &[], None, None));
        }
        let a = w.names["$a"];
        w.store.call_action(a, "setPitch", Default::default(), false).unwrap();
        let mut due = w.store.take_action_requests();
        let seq = w.store.live_asks(&mut due, w.now)[0].seq;
        (w, a, seq)
    };
    let (mut w, a, seq) = start();
    let q = w.names["$q"];
    w.edit(&format!(r#"<set id="{a}" query.input="{{= record(pitch: {q}.let.value, gap: {q}.let.value)}}"/>"#));
    w.frame();
    w.store.take_live(&acted(a, seq, r#"{"pitch":7}"#)).unwrap();
    assert_eq!([w.get("$q", "let.value"), w.get("$p", "let.value")], [Value::Number(1.), Value::Number(1.)]);
    w.store.ask_queries(w.now);
    assert!(w.get("$a", "query.error").as_str().unwrap().contains("was changed"));
    for told in [false, true] {
        let (mut w, a, seq) = start();
        w.edit(&format!(r#"<set id="{a}" query.source="another"/>"#));
        if told {
            w.frame();
        }
        w.store.take_live(&acted(a, seq, r#"{"pitch":7}"#)).unwrap();
        w.store.ask_queries(w.now);
        assert_eq!(w.get("$p", "let.value"), Value::Number(1.));
    }
}

/// Whom a program follows is told also when it reads the same as before.
#[test]
fn a_link_that_changes_and_not_its_value_is_told() {
    let mut w = answered();
    let (b, q) = (w.names["$b"], w.names["$q"]);
    let input = |of: &str| format!(r#"<set id="{b}" query.input="{{= record(of: {of}, gap: {q}.let.value)}}"/>"#);
    let links = |w: &mut World| {
        let asks = w.frame().0;
        let ask = asks.iter().find(|x| x.node == b).expect("it is told");
        assert!(ask.source.is_some());
        let bytes = Packet::new(b, ask.seq, true, &[], Some((0, 0, &[])), None);
        let n = ask.links.len();
        w.answer(bytes);
        n
    };
    // `a` has given nothing yet: what is read of it is an empty record.
    w.edit(&input("record()"));
    assert_eq!(links(&mut w), 0);
    w.store.undo(0).unwrap();
    assert_eq!(links(&mut w), 1);
    w.store.redo(0).unwrap();
    assert_eq!(links(&mut w), 0);
}
