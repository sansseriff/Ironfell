//! Programs, the document and all that is between them, together and at
//! random: the real store, engine tick, worker thread and JavaScript.
//!
//! Whatever happened on the way, once nothing moves any more **a program
//! shows what it works out from its inputs as they are now, or says why not
//! and shows what it last did**, and those that read it, in the worker or
//! through a formula, have what it shows. `run` checks no more than that, what
//! actions wrote, and that a program keeps its state until it has a reason not to.
//!
//! `SEEDS=1-500 cargo test … programs_test` for more; a failure is cut down to
//! the fewest steps that still fail, and says them.
use crate::models::{Models, tests::models};
use iron_document::*;
use iron_engine::{Editor, Request};
use std::{cell::{Cell, RefCell}, rc::Rc, time::Duration};

const PROGRAMS: usize = 4;
const PARAMS: usize = 3;

/// A program that is wrong at `a` 3, nowhere, in its picture, an output or its beginning, and never ends at 9. With a clock, it counts to three.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Kind { wrong: usize, begins: usize, clock: bool }
const BEGINS: [&str; 3] = ["0", "() => a()", "() => U()"];
impl Kind {
    fn all() -> impl Iterator<Item = Kind> { (0..24).map(|i| Kind { wrong: i % 4, begins: i / 4 % 3, clock: i >= 12 }) }
    fn source(self) -> String {
        let at = |n: usize| if self.wrong == n { "if (a() === 3) throw new Error('three'); " } else { "" };
        let begins = if self.wrong == 3 { format!("() => {{ {}return {}; }}", at(3), ["0", "a()", "U()"][self.begins]) } else { BEGINS[self.begins].into() };
        format!("defineModel(({{ a, u }}, ui) => {{ const U = () => {{ const q = u(); return typeof q !== 'object' ? q : 'length' in q ? q[0] + (ArrayBuffer.isView(q) ? 0.25 : 0) : 'v' in q ? q.v : -1000; }}, s = ui.state({begins}), n = ui.state({}), v = () => 10 * a() + U() + s(); ui.tick(() => n.set(n() + 1), {{ while: () => n() < 3 }}); return {{ outputs: {{ v: () => {{ {}return v(); }}, w: () => a() % 2 ? undefined : s(), l: () => {{ {}return a() % 2 ? [v(), 1] : Float32Array.of(v(), 1); }} }},
          actions: {{ put: ({{ to }}) => {{ s.set(to); }}, write: ({{ to }}) => ({{ set: {{ a: to }} }}), both: ({{ to }}) => {{ if (to === 9) while (true) ; s.set(100 + to); return {{ set: {{ a: to }} }}; }}, bad: () => {{ s.set(-1); throw new Error('bad'); }}, hang: () => {{ while (true) ; }} }},
          scene: [ui.text({{ key: 't', x: 0, y: 0, content: () => {{ {}while (a() === 9) ; return [a(), U(), s(), v(), n(), ui.size().width].join(' '); }} }})] }}; }})", if self.clock { 0 } else { 3 }, at(2), at(2), at(1))
    }
}
/// Where a program's `u` comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum From { Param(usize), Direct(usize), Missing(usize), Formula(usize), Whole(usize), Numbers(usize, bool), Feed(bool) }
impl From {
    fn text(self, of: &[NodeId], params: &[NodeId], feed: NodeId) -> String {
        let out = |j: usize, k: &str, or: f64| format!("get(get({}.query.value, 'data', record()), '{k}', {or})", of[j]);
        match self {
            From::Param(p) => format!("{}.let.value", params[p]),
            From::Direct(j) => out(j, "v", 0.),
            From::Missing(j) => out(j, "w", 77.),
            From::Whole(j) => format!("get({}.query.value, 'data', record())", of[j]),
            From::Formula(j) => format!("1 + {}", out(j, "v", 0.)),
            // A list or a typed array, as it is or through a formula.
            From::Numbers(j, true) => out(j, "l", 0.),
            From::Numbers(j, false) => format!("1 == 1 ? {} : 0", out(j, "l", 0.)),
            From::Feed(numbers) => format!("get(get({feed}.query.value, 'data', record()), '{}', 0)", if numbers { "l" } else { "v" }),
        }
    }
    fn program(self) -> Option<usize> { match self { From::Param(_) | From::Feed(_) => None, From::Direct(j) | From::Missing(j) | From::Formula(j) | From::Whole(j) | From::Numbers(j, _) => Some(j) } }
}
#[derive(Clone, Debug, PartialEq)]
enum Step { Param(usize, f64), Kind(usize, Kind), From(usize, From), Show(usize), Put(usize, f64), Write(usize, f64), Both(usize, f64), Choke(usize), Bad(usize), Undo, Redo, Tick(usize), Late(bool), Reader(usize, bool), Source(usize), Behind(bool), Drop, Lose, Delete(usize), Move(usize, f64), Hang(usize), Motion(bool), Settle }
use Step::*;

/// What a program's picture says: a, u, s, v, how far its clock is, and how wide its box.
type Said = [f64; 6];

/// The feed: 100 times what it is told, and its source, or nothing at all at 5. What it is asked, and all it was asked of
/// that source; whether it lags. Here it runs in the test, for the app has none; `tests/feeds.test.ts` has the other half.
#[derive(Default)]
struct Feed { asked: Option<(u64, String, f64)>, before: Vec<(u64, f64)>, behind: bool }
fn told(x: f64, source: &str) -> f64 { 100. * x + source.parse::<f64>().unwrap() }

struct World {
    e: Editor, m: Rc<Models>, late: Rc<Cell<bool>>, dead: Rc<Cell<bool>>, asks: Rc<Cell<usize>>, params: Vec<NodeId>, programs: Vec<NodeId>, scenes: Vec<NodeId>, readers: Vec<NodeId>, boxes: Vec<NodeId>,
    feed: Rc<RefCell<Feed>>, stream: NodeId,
    /// Whose stroke has not ended.
    strokes: std::collections::BTreeSet<usize>,
    shown: usize, kinds: Vec<(String, Kind)>, froms: Vec<(String, From)>,
}
impl World {
    fn new(m: Rc<Models>) -> Self {
        let (late, asks) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(0)));
        let (asked, answering, kept, holds, counts) = (m.clone(), m.clone(), RefCell::new(Vec::new()), late.clone(), asks.clone());
        // Whether the worker went and nobody has heard: what it is sent is lost with it.
        let dead = Rc::new(Cell::new(false));
        let (is_dead, heard) = (dead.clone(), dead.clone());
        let loud = std::env::var("SAY").is_ok();
        let feed = Rc::new(RefCell::new(Feed::default()));
        let hears = feed.clone();
        let e = Editor::unseen(
            move |batch| {
                if loud { println!("  asks {}", batch.escape_ascii()); }
                counts.set(counts.get() + 1);
                if !is_dead.get() { asked.ask(batch); }
            },
            move || {
                let mut kept = kept.borrow_mut();
                kept.extend(answering.take());
                if holds.get() { return vec![]; }
                heard.set(false);
                std::mem::take(&mut *kept)
            },
            move |_, ask| {
                let mut f = hears.borrow_mut();
                let Some((seq, source, inputs)) = ask else { *f = Feed { behind: f.behind, ..Default::default() }; return true };
                let x = query::live::read_value(&inputs).unwrap().field("x").unwrap().as_f64().unwrap();
                if f.asked.as_ref().is_none_or(|a| a.1 != source) { f.before.clear(); }
                f.before.push((seq, x));
                f.asked = Some((seq, source.into(), x));
                true
            },
        );
        let first = Kind { wrong: 0, begins: 0, clock: false };
        let mut xml = String::from(r#"<composition id="$c0" name="A" dims="2d"/><composition id="$c1" name="B" dims="2d"/>"#);
        for p in 0..PARAMS { xml += &format!(r#"<let id="$x{p}" name="x{p}" value="{p}"/>"#); }
        xml += r#"<query in="$c0" id="$f0" name="f" model="feed:js" source="1" debounce="0" input="{= record(x: $x1)}" initial="{= record(data: record())}"/>"#;
        // On each page texts that show the `v` of its programs, on the first of all, and beside them what is left: every program's box.
        for page in 0..2 {
            xml += &format!(r##"<group in="$c{page}" id="$row{page}" name="row{page}" layout.mode="stack_x" layout.sizing_w="fixed" size.w="700"><rect id="$b{page}" name="b{page}" w="100" h="10" layout_item.w="fill"/><text name="v" content="{{= fmt(get(get($m{page}, 'data', record()), 'v', 0))}}"/>{}</group>"##, (0..PROGRAMS).filter(|k| *k != page && (page == 0 || k % 2 == page)).map(|k| format!(r#"<text name="v{k}" content="{{= fmt(get(get($m{k}, 'data', record()), 'v', 0))}}"/>"#)).collect::<String>());
        }
        for k in 0..PROGRAMS {
            let page = k % 2;
            xml += &format!(r##"<code_model in="$c{page}" id="$m{k}" name="m{k}" model="code:js" debounce="0" source="{}" input="{{= record(a: $x{}, u: $x0, _ui: record(size: list($b{page}.size.w, 10)))}}"/>
              <group in="$c{page}" id="$s{k}" name="s{k}" repeat.each="{{= get($m{k}, 'scene', list())}}"><text name="t" x="0" y="0" content=""/></group><let id="$r{k}" name="r{k}" value="0"/>"##, first.source(), k % PARAMS);
        }
        let mut w = World { e, m, late, dead, asks, feed, stream: "#1".parse().unwrap(), params: vec![], programs: vec![], scenes: vec![], readers: vec![], boxes: vec![], strokes: Default::default(), shown: 0, kinds: vec![], froms: vec![] };
        let plan = edit::plan(w.e.document(), &format!("<edit>{xml}</edit>"), None).unwrap_or_else(|f| panic!("{}", f.message()));
        let ids = |c: &str, n: usize| (0..n).map(|i| plan.aliases[&format!("${c}{i}")]).collect::<Vec<_>>();
        (w.params, w.programs, w.scenes, w.readers, w.boxes) = (ids("x", PARAMS), ids("m", PROGRAMS), ids("s", PROGRAMS), ids("r", PROGRAMS), ids("b", 2));
        w.stream = ids("f", 1)[0];
        w.e.document().apply(TransactionInput { label: "t".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: plan.ops, exact: plan.exact }).unwrap();
        w.kinds = Kind::all().map(|k| (k.source(), k)).collect();
        let saved = w.e.document().save();
        w.e.dispatch("load", &[serde_json::json!(saved)]).unwrap();
        for k in 0..PROGRAMS { w.remember(k, From::Param(0)); }
        w.show(0);
        w
    }
    fn show(&mut self, page: usize) {
        self.shown = page;
        self.e.message(Request::SetPanelViewport { id: "main".into(), kind: "composition".into(), composition: ["A", "B"][page].into(), x: 0., y: 0., w: 800., h: 600. });
    }
    fn tick(&mut self) {
        // What the host has of the feed comes first.
        let frame = { let f = self.feed.borrow(); f.asked.clone().map(|(seq, source, x)| if f.behind { let (seq, x) = f.before[0]; (seq, source, x) } else { (seq, source, x) }) };
        if let Some((seq, source, x)) = frame {
            let id = self.stream;
            if x == 5. { self.e.document().resolve_query(id, seq, Err("five".into())); } else {
                let v = told(x, &source);
                self.e.document().take_frame(id, seq, &tell::tell_value(&Value::record("record", [("l", Value::series(vec![v, 1.], units::Dim::NONE)), ("v", Value::Number(v))])));
            }
        }
        self.m.begin();
        self.e.tick();
    }
    fn edit(&mut self, xml: String) {
        let (tx, _) = edit::transaction(self.e.document(), &format!("<edit>{xml}</edit>"), "t", Actor::Human).unwrap_or_else(|e| panic!("{e}: {xml}"));
        self.e.document().apply(tx).unwrap();
    }
    fn input(&mut self, k: usize) -> String {
        let id = self.programs[k];
        format!("{:?}", self.e.document().tree().leaf(id, "query.input".parse().unwrap()).unwrap().expr())
    }
    fn remember(&mut self, k: usize, from: From) {
        let text = self.input(k);
        self.froms.push((text, from));
    }
    fn get(&mut self, id: NodeId, leaf: &str) -> Value { self.e.document().resolved(id, leaf.parse().unwrap()).unwrap_or(Value::Number(f64::NAN)) }
    fn param(&mut self, p: usize) -> f64 { self.get(self.params[p], "let.value").as_f64().unwrap() }
    fn kind(&mut self, k: usize) -> Kind {
        let now = self.get(self.programs[k], "query.source");
        self.kinds.iter().find(|(s, _)| Some(s.as_str()) == now.as_str()).expect("a source").1
    }
    fn from(&mut self, k: usize) -> From { let now = self.input(k); self.froms.iter().find(|(s, _)| *s == now).expect("a binding").1 }
    fn said(&mut self, k: usize) -> Option<Said> {
        let tree = self.e.document().tree();
        let text = tree.children(self.scenes[k]).iter().filter(|n| n.is_expanded()).flat_map(|n| tree.children(*n).to_vec()).next()?;
        let all: Vec<f64> = self.get(text, "text.content").as_str()?.split(' ').filter_map(|n| n.parse().ok()).collect();
        all.try_into().ok()
    }
    /// No program stays deleted: what was done since is undone with it.
    fn all_there(&mut self) {
        while !self.programs.iter().chain([&self.stream]).all(|&id| self.e.document().tree().is_live(id)) { self.e.document().undo(0).unwrap().unwrap(); }
    }
    fn step(&mut self, s: &Step) {
        match *s {
            Param(p, v) => { let id = self.params[p]; self.edit(format!(r#"<set id="{id}" value="{v}"/>"#)) }
            Kind(k, kind) => { let id = self.programs[k]; self.edit(format!(r#"<set id="{id}" source="{}"/>"#, kind.source())) }
            From(k, from) => {
                let (id, a, u, b) = (self.programs[k], self.params[k % PARAMS], from.text(&self.programs, &self.params, self.stream), self.boxes[k % 2]);
                self.edit(format!(r#"<set id="{id}" input="{{= record(a: {a}.let.value, u: {u}, _ui: record(size: list({b}.size.w, 10)))}}"/>"#));
                self.remember(k, from);
            }
            Show(page) => self.show(page),
            Put(k, to) | Write(k, to) => { if matches!(s, Write(..)) { self.strokes.remove(&k); } let _ = self.e.document().call_action(self.programs[k], if matches!(s, Put(..)) { "put" } else { "write" }, serde_json::json!({"to": to})); }
            Both(k, to) => { self.strokes.remove(&k); let _ = self.e.document().call_action(self.programs[k], "both", serde_json::json!({"to": to})); }
            // A stroke through a place where the action never ends.
            Choke(k) => { self.strokes.insert(k); for to in [4, 9, 5] { let _ = self.e.document().call_action(self.programs[k], "both", serde_json::json!({"phase": "move", "to": to})); } }
            Move(k, to) => { self.strokes.insert(k); let _ = self.e.document().call_action(self.programs[k], "write", serde_json::json!({"phase": "move", "to": to})); }
            Hang(k) => { let _ = self.e.document().call_action(self.programs[k], "hang", serde_json::json!({})); }
            Bad(k) => { let _ = self.e.document().call_action(self.programs[k], "bad", serde_json::json!({})); }
            Undo => { let _ = self.e.document().undo(0); self.all_there(); }
            Redo => { let _ = self.e.document().redo(0); self.all_there(); }
            Tick(n) => (0..n).for_each(|_| self.tick()),
            Late(on) => self.late.set(on),
            Reader(k, on) => { let id = self.readers[k]; let v = if on { format!("{{= {}}}", From::Direct(k).text(&self.programs, &self.params, self.stream)) } else { "0".into() }; self.edit(format!(r#"<set id="{id}" value="{v}"/>"#)) }
            Lose => { self.m.lose(); self.dead.set(true); }
            // Gone for a frame or none, and back.
            Delete(k) => {
                let id = self.programs[k];
                self.edit(format!(r#"<delete id="{id}"/>"#));
                if self.shown == 0 { self.tick(); }
                self.all_there();
            }
            Source(n) => { let id = self.stream; self.edit(format!(r#"<set id="{id}" source="{n}"/>"#)) }
            Behind(on) => self.feed.borrow_mut().behind = on,
            Drop => {
                let id = self.stream;
                self.edit(format!(r#"<delete id="{id}"/>"#));
                if self.shown == 0 { self.tick(); }
                self.all_there();
            }
            Motion(on) => { self.e.document().set_motion(on); }
            Settle => {}
        }
    }
    /// Until nothing moves: two ticks that ask nothing, with nothing awaited.
    fn settle(&mut self) -> Result<(), String> {
        self.late.set(false);
        self.feed.borrow_mut().behind = false;
        // A stroke that is still on comes to nothing.
        for k in std::mem::take(&mut self.strokes) { let _ = self.e.document().call_action(self.programs[k], "write", serde_json::json!({"phase": "cancel", "to": 0})); }
        let (mut quiet, start) = (0, std::time::Instant::now());
        for n in 0.. {
            // One that never ends is stopped after a quarter of a second or two.
            if start.elapsed().as_secs() > 6 { break; }
            let before = self.asks.get();
            self.tick();
            quiet = if self.asks.get() == before && self.e.document().pending_queries().is_empty() { quiet + 1 } else { 0 };
            if quiet == 2 { return Ok(()); }
            if n > 40 { std::thread::sleep(Duration::from_millis(5)); }
        }
        Err(format!("it never rests; {:?} wait", self.e.document().pending_queries()))
    }
}

/// What a program's state may be. While it is not known in which order things
/// reached it, there is more than one.
#[derive(Clone)]
struct Expect {
    /// What it is, or was last set to since; and all it may have been set to.
    is: f64, set: Vec<f64>,
    /// What it began with, whether that may have been another since, and since it was last set.
    began: f64, moved: bool, after: bool,
    /// Its picture when it last went well, and whether it may since have gone well with another.
    said: Option<Said>, shifted: bool,
    /// It was told to go wrong, or to write, or to do what it could not.
    noted: bool,
}
/// What a param may be: exactly this, once it was edited; more, while an action or an undo raced.
type May = Vec<f64>;

impl World {
    fn begins(&mut self, k: usize) -> Option<f64> {
        let a = self.param(k % PARAMS);
        match self.kind(k).begins { 0 => Some(0.), 1 => Some(a), _ => self.u(k).ok() }
    }
    /// Whether the output `v` of `k` fails, and nothing else of it.
    fn broken(&mut self, k: usize) -> bool { self.param(k % PARAMS) == 3. && self.kind(k).wrong == 2 }
    /// What `k` reads as `u`: what the one it reads shows, or what is said of it.
    fn u(&mut self, k: usize) -> Result<f64, &'static str> {
        let from = self.from(k);
        let Some(j) = from.program() else {
            return Ok(match from { From::Param(p) => self.param(p), _ => { let id = self.stream; self.get(id, "query.value").field("data").and_then(|d| d.field("v")).and_then(Value::as_f64).unwrap_or(0.) } });
        };
        let Some(s) = self.said(j) else { return Err("has not answered yet") };
        match from {
            From::Missing(_) => Ok(if s[0] % 2. != 0. { 77. } else { s[2] }),
            // One that cannot run has what it last gave.
            _ if self.broken(j) && !self.stuck(j) => Err("three"),
            From::Formula(_) => Ok(1. + s[3]),
            From::Numbers(..) => Ok(s[3] + if s[0] % 2. == 0. { 0.25 } else { 0. }),
            _ => Ok(s[3]),
        }
    }
    /// Those whose inputs may be others when these params, or these programs, are.
    fn reached(&mut self, params: &[usize], from: &[usize]) -> Vec<usize> {
        let mut all = from.to_vec();
        // As often as there may be programs between.
        for k in (0..PROGRAMS).cycle().take(PROGRAMS * PROGRAMS) {
            let by = self.from(k);
            let own = params.contains(&(k % PARAMS)) || matches!(by, From::Param(p) if params.contains(&p)) || matches!(by, From::Feed(_)) && params.contains(&1);
            if !all.contains(&k) && (own || by.program().is_some_and(|j| all.contains(&j))) { all.push(k); }
        }
        all
    }
    /// Whether `k` reads itself, or one that does.
    fn circles(&mut self, k: usize) -> bool {
        let mut at = k;
        (0..=PROGRAMS).all(|_| self.from(at).program().inspect(|j| at = *j).is_some())
    }
    /// Whether it was thought to have taken the worker down: that it went was no program's doing.
    fn blamed(&mut self, k: usize) -> bool { self.get(self.programs[k], "query.error").as_str().unwrap_or_default().contains("it went") }
    /// Whether something is wrong with a program that `k` reads, however far.
    fn stuck(&mut self, k: usize) -> bool {
        if self.circles(k) { return true; }
        self.from(k).program().is_some_and(|j| { let a = self.param(j % PARAMS); a == 9. || a == 3. && self.kind(j).wrong != 0 || self.said(j).is_none() || self.blamed(j) || self.stuck(j) })
    }
    /// Whether an action of `k` must do something: not when it cannot begin, never ends, or may have no input.
    /// Nor while a stroke of one that it reads may make that fail.
    fn able(&mut self, k: usize) -> bool { let mut at = Some(k); for _ in 0..PROGRAMS { let Some(j) = at else { break }; if self.strokes.contains(&j) { return false; } at = self.from(j).program(); } let a = self.param(k % PARAMS); a != 9. && !(a == 3. && self.kind(k).wrong == 3) && !self.stuck(k) && !self.blamed(k) }
}

fn run(m: &Rc<Models>, steps: &[Step]) -> Result<(), String> {
    m.reset();
    let mut w = World::new(m.clone());
    let mut expect = vec![Expect { is: 0., set: vec![], began: 0., moved: false, after: false, said: None, shifted: true, noted: false }; PROGRAMS];
    w.settle()?;
    let mut params: Vec<May> = (0..PARAMS).map(|p| vec![w.param(p)]).collect();
    let mut was: Vec<f64> = params.iter().map(|p| p[0]).collect();
    // Whether an action that writes may still be on its way; and all that were called, with the state there was.
    let mut writing = false;
    let mut called: Vec<(usize, f64)> = vec![];
    // Whether something went, for a moment, that they may have needed.
    let mut shaken = false;
    let loud = std::env::var("SAY").is_ok();
    for (i, s) in steps.iter().enumerate() {
        if loud { println!("{i} {s:?}"); }
        w.step(s);
        let moved = |w: &mut World, expect: &mut [Expect], params: &[usize], from: &[usize]| for k in w.reached(params, from) { expect[k].moved = true; expect[k].after = true; expect[k].shifted = true; };
        match *s {
            Param(p, v) => { params[p] = vec![v]; was[p] = v; moved(&mut w, &mut expect, &[p], &[]); }
            // It undid what there was then: with an action on its way, one thing or the other.
            Undo | Redo => for p in 0..PARAMS {
                let v = w.param(p);
                if writing { params[p].push(v); } else { (params[p], was[p]) = (vec![v], v); }
                moved(&mut w, &mut expect, &[0, 1, 2], &(0..PROGRAMS).collect::<Vec<_>>());
            },
            Write(k, to) => {
                let p = k % PARAMS;
                if w.able(k) && !writing { params[p] = vec![to]; } else { params[p].push(to); }
                (writing, expect[k].noted) = (true, true);
                called.push((k, expect[k].is));
                moved(&mut w, &mut expect, &[p], &[]);
            }
            Put(k, to) => {
                let able = w.able(k);
                called.push((k, expect[k].is));
                let e = &mut expect[k];
                e.set.push(to);
                // What it was before may also stay, if it could not do it.
                if able { e.is = to; e.after = false; } else { e.moved = true; e.after = true; }
                // The program may be another before it is done.
                e.noted = true;
                moved(&mut w, &mut expect, &[], &[k]);
                if able { expect[k].after = false; }
            }
            // It sets its state, and writes: both, or neither.
            Both(k, to) => {
                let (p, able) = (k % PARAMS, w.able(k) && !writing);
                if able { params[p] = vec![to]; } else { params[p].push(to); }
                (writing, expect[k].noted) = (true, true);
                called.push((k, expect[k].is));
                moved(&mut w, &mut expect, &[p], &[]);
                let e = &mut expect[k];
                // An edit that comes before it is done refuses it.
                e.set.extend([e.is, 100. + to]);
                (e.moved, e.after) = (true, true);
            }
            Choke(k) => { shaken = true; expect[k].noted = true; expect[k].set.extend([104., 105.]); moved(&mut w, &mut expect, &[], &(0..PROGRAMS).collect::<Vec<_>>()); }
            Bad(k) => expect[k].noted = true,
            // It undid what came last, which may be what an action wrote.
            // The feed was gone for a moment, and who reads it could do nothing then.
            Drop => { shaken = true; if writing { for p in 0..PARAMS { let v = w.param(p); params[p].extend([v, was[p]]); } moved(&mut w, &mut expect, &[0, 1, 2], &[]); } }
            // What it shows of itself is another for a while, and nothing in the document.
            Move(k, _) => { expect[k].noted = true; moved(&mut w, &mut expect, &[], &[k]); }
            Hang(k) => { shaken = true; expect[k].noted = true; moved(&mut w, &mut expect, &[], &(0..PROGRAMS).collect::<Vec<_>>()); }
            Lose => { shaken = true; moved(&mut w, &mut expect, &[], &(0..PROGRAMS).collect::<Vec<_>>()); }
            Delete(k) => {
                if writing { for p in 0..PARAMS { let v = w.param(p); params[p].push(v); } moved(&mut w, &mut expect, &[0, 1, 2], &[]); }
                shaken = true; let is = expect[k].is; expect[k].set.push(is); moved(&mut w, &mut expect, &[], &[k]); }
            self::Kind(k, _) | self::From(k, _) => {
                // What was called of the one before may not be done.
                if writing { let p = k % PARAMS; params[p].push(was[p]); }
                // Changed back before it ran, it is the one it was.
                let is = expect[k].is;
                expect[k].set.push(is);
                moved(&mut w, &mut expect, &[], &[k]);
            }
            _ => {}
        }
        // A feed's frames come when they come, also after an action.
        if *s != Settle {
            let by: Vec<_> = (0..PROGRAMS).filter(|k| matches!(w.from(*k), From::Feed(_))).collect();
            moved(&mut w, &mut expect, &[], &by);
        }
        // An action that is not done yet finds an input that fails now.
        for &(k, is) in &called {
            if shaken || !w.able(k) {
                (expect[k].after, expect[k].moved) = (true, true);
                expect[k].set.push(is);
                if writing { params[k % PARAMS].push(was[k % PARAMS]); }
            }
        }
        // One that never ends takes the worker with it, and what all others had there.
        if (0..PROGRAMS).any(|k| w.param(k % PARAMS) == 9.) { moved(&mut w, &mut expect, &[], &(0..PROGRAMS).collect::<Vec<_>>()); }
        if *s != Settle && i + 1 != steps.len() { continue; }
        let strokes: Vec<_> = w.strokes.iter().copied().collect();
        moved(&mut w, &mut expect, &[], &strokes);
        let at = |what: String| format!("after step {i}, {s:?}: {what}");
        w.settle().map_err(&at)?;
        writing = false;
        called.clear();
        shaken = false;
        for p in 0..PARAMS {
            let v = w.param(p);
            if !params[p].contains(&v) { return Err(at(format!("x{p} is {v}, and should be {:?}", params[p]))); }
            params[p] = vec![v];
            was[p] = v;
        }
        check(&mut w, &mut expect).map_err(&at)?;
    }
    Ok(())
}

fn check(w: &mut World, expect: &mut [Expect]) -> Result<(), String> {
    // Those on the page that is shown, and those they read.
    let mut awake: Vec<usize> = (0..PROGRAMS).filter(|k| w.shown == 0 || k % 2 == w.shown).collect();
    let mut i = 0;
    while i < awake.len() { if let Some(j) = w.from(awake[i]).program() && !awake.contains(&j) { awake.push(j); } i += 1; }
    // One that is read has what it was told last, or says why not and has what it last gave.
    if awake.iter().any(|k| matches!(w.from(*k), From::Feed(_))) {
        let id = w.stream;
        let (x, source) = (w.param(1), w.get(id, "query.source").as_str().unwrap().to_owned());
        let (is, error, stale, status) = (w.get(id, "query.value").field("data").and_then(|d| d.field("v")).and_then(Value::as_f64), w.get(id, "query.error"), w.get(id, "query.stale"), format!("{:?}", w.get(id, "query.status")));
        let good = if x == 5. { error.as_str() == Some("five") && (stale == Value::Bool(true) || is.is_none()) && status.contains("error") } else { is == Some(told(x, &source)) && error.as_str() == Some("") && stale == Value::Bool(false) && status.contains("ready") };
        if !good { return Err(format!("the feed, told {x} with source {source}: {is:?}, {status}, {error:?}, stale {stale:?}")); }
    }
    for k in awake {
        let (id, kind, from, a) = (w.programs[k], w.kind(k), w.from(k), w.param(k % PARAMS));
        let (said, error, status) = (w.said(k), w.get(id, "query.error").as_str().unwrap_or_default().to_owned(), format!("{:?}", w.get(id, "query.status")));
        let e = expect[k].clone();
        let name = format!("m{k} ({kind:?}, u from {from:?}, a {a}): shows {said:?}, {status}, {error:?}");
        // One that is wrong says why, and shows what it last did.
        let stands = || match (said, e.said) {
            (Some(s), _) if s[3] != 10. * s[0] + s[1] + s[2] => Err(format!("{name}: its picture is of two times")),
            (now, was) if !e.shifted && now.map(|s| s[..4].to_vec()) != was.map(|s| s[..4].to_vec()) => Err(format!("{name}: it showed {was:?}, and nothing it reads has changed")),
            (None, Some(was)) => Err(format!("{name}: it showed {was:?}, and that is gone")),
            _ => Ok(()),
        };
        if w.circles(k) {
            // It may have had a turn on what the others last gave.
            let e = &mut expect[k];
            e.set.push(e.is);
            (e.moved, e.after, e.shifted, e.noted) = (true, true, true, true);
            continue;
        }
        if error.contains("it went") { stands()?; continue; }
        // One that is stuck was perhaps never asked for what is read of it now, or lost it.
        if w.stuck(k) && ["has not come yet", "has not answered yet", "went with the worker", "three"].iter().any(|w| error.starts_with("u: ") && error.contains(w)) { stands()?; continue; }
        if a == 9. {
            if !error.contains("ran longer") { return Err(format!("{name}: it never ends, and should say so")); }
            stands()?;
            continue;
        }
        // An output that goes wrong is wrong for who reads it.
        if a == 3. && ![0, 2].contains(&kind.wrong) {
            if !error.contains("three") { return Err(format!("{name}: it should say what is wrong")); }
            stands()?;
            continue;
        }
        let u = w.u(k).map_err(|why| format!("{name}: {why:?} is wrong with what it reads"))?;
        if !error.is_empty() && !(e.noted && (["bad", "changed", "three", "ran longer"].iter().any(|w| error.contains(w)) || ["put: ", "write: ", "both: "].iter().any(|w| error.starts_with(w)))) { return Err(format!("{name}: nothing is wrong with it")); }
        let Some([sa, su, ss, sv, sn, sb]) = said else { return Err(format!("{name}: it should show something")) };
        if sa != a || su != u || sv != 10. * sa + su + ss { return Err(format!("{name}: it should have a {a}, u {u}")); }
        // Seen, it has had all its time, and knows its box.
        if k % 2 == w.shown {
            let b = w.get(w.boxes[w.shown], "size.w").as_f64().unwrap();
            if sn != 3. || sb != b { return Err(format!("{name}: it should have counted to 3, in a box {b} wide")); }
        }
        // Its state is what it was last set to, unless it had a reason to begin again since.
        let began = w.begins(k).expect("it has its inputs");
        let fits = ss == began && e.after || if ss == e.is { !e.after || began == e.began || e.set.contains(&ss) } else { e.moved && e.after && e.set.contains(&ss) };
        if !fits { return Err(format!("{name}: its state should be {}{}", e.is, if e.after { format!(", or {began}, or one of {:?}", e.set) } else { String::new() })); }
        // From here on it is this.
        expect[k] = Expect { is: ss, set: vec![], began, moved: false, after: false, said, shifted: false, noted: !error.is_empty() };
        let reader = w.readers[k];
        if w.e.document().tree().leaf(reader, "let.value".parse().unwrap()).unwrap().expr().is_some() {
            let read = w.get(reader, "let.value").as_f64();
            if !w.broken(k) && read != Some(sv) { return Err(format!("{name}: a formula has its v as {read:?}")); }
        }
    }
    Ok(())
}

fn steps(seed: u64, n: usize) -> Vec<Step> {
    let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
    let mut dice = move |n: usize| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 33) as usize % n };
    let mut out = Vec::new();
    while out.len() < n {
        let k = dice(PROGRAMS);
        out.push(match dice(42) {
            0..=6 => Param(dice(PARAMS), if dice(150) == 0 { 9. } else { dice(6) as f64 }),
            7..=8 => Kind(k, self::Kind { wrong: dice(4), begins: dice(3), clock: dice(3) == 0 }),
            // Now and then one that reads itself, through another or none.
            9..=11 if dice(8) == 0 => From(k, self::From::Direct(dice(PROGRAMS))),
            9..=11 => From(k, match (dice(6), k) { (5, _) => self::From::Feed(dice(2) == 0), (0, _) | (_, 0) => self::From::Param(dice(PARAMS)), (1, _) => if dice(3) == 0 { self::From::Whole(dice(k)) } else { self::From::Direct(dice(k)) }, (2, _) => self::From::Missing(dice(k)), (3, _) => self::From::Numbers(dice(k), dice(2) == 0), _ => self::From::Formula(dice(k)) }),
            12..=13 => Show(dice(2)),
            14..=15 => Put(k, 100. + dice(9) as f64),
            16..=17 => Write(k, dice(6) as f64),
            18 => Bad(k),
            19 => Undo,
            20 => Redo,
            21..=23 => Tick(1 + dice(2)),
            24 => Late(dice(2) == 0),
            25 => Reader(k, dice(2) == 0),
            26 => if dice(3) == 0 { Lose } else { Delete(k) },
            27..=29 => Move(k, dice(6) as f64),
            30 if dice(5) == 0 => if dice(2) == 0 { Hang(k) } else { Choke(k) },
            31..=32 => Both(k, dice(6) as f64),
            30 => Motion(dice(2) == 0),
            38 => Source(1 + dice(3)),
            39 => Behind(dice(2) == 0),
            40 if dice(3) == 0 => Drop,
            _ => Settle,
        });
    }
    out
}

#[test]
fn programs_and_the_document_agree_whatever_happens() {
    let (from, to) = std::env::var("SEEDS").ok().and_then(|s| s.split_once('-').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((1u64, 40));
    let m = Rc::new(models());
    let mut wrong = 0;
    for seed in from..=to {
        let mut all = steps(seed, 40);
        all.push(Settle);
        let Err(mut why) = run(&m, &all) else { continue };
        wrong += 1;
        // Fewer steps, while it still fails.
        let mut size = all.len() / 2;
        while size > 0 {
            let mut at = 0;
            while at < all.len() {
                let mut less = all.clone();
                less.drain(at..(at + size).min(all.len()));
                match run(&m, &less) { Err(w) => { all = less; why = w; } Ok(()) => at += size }
            }
            size /= 2;
        }
        println!("seed {seed}: {why}\n    {all:?}");
    }
    println!("{wrong} of {} went wrong", to - from + 1);
    assert_eq!(wrong, 0);
}

/// What the steps above once found, each cut down to what it needs.
#[test]
fn what_was_found_stays_found() {
    use self::{From, Kind};
    let m = Rc::new(models());
    let found: [&[Step]; 7] = [
        // One on a hidden page that came back was not known to be read from the page that is shown.
        &[From(0, From::Direct(1)), From(1, From::Direct(0)), Delete(0), Show(1), From(0, From::Param(1))],
        // What a program had yet to do after its action was done in the next one's turn, who was to blame when it hung.
        &[Write(2, 1.), Param(2, 9.), Show(1), Write(1, 4.)],
        // Deleted for good, and never made again: who read it was sent to what the worker had put away.
        &[From(1, From::Direct(0)), Param(0, 3.), Kind(0, Kind { wrong: 3, begins: 1, clock: false }), Delete(0), Show(1)],
        // Deleted for good and back: its new shapes were taken for the old ones.
        &[Delete(2), Param(2, 4.)],
        // Asked for something it does not have, then not, then again: it was not told.
        &[From(2, From::Missing(1)), Settle, Write(1, 4.), Delete(2)],
        // One worker was lost before a batch went, and that batch had the blame: so for each after it, for ever.
        &[Param(1, 9.), Settle, Write(2, 3.), Settle, Undo, Param(2, 5.), Tick(2), Delete(3), Kind(3, Kind { wrong: 2, begins: 2, clock: true }), Lose, Param(2, 2.), From(2, From::Missing(1)), Reader(0, true), Settle],
        // One that failed was thought to have given what it was asked for, and a reader had nothing for it, and not why.
        &[Param(0, 3.), Kind(0, Kind { wrong: 1, begins: 1, clock: false }), From(1, From::Whole(0)), Settle, From(2, From::Numbers(0, false))],
    ];
    for steps in found { run(&m, steps).unwrap_or_else(|why| panic!("{why}\n{steps:?}")); }
}
