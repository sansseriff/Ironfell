//! Programs (`code:js`, plans/specs/crossing.md): each is a cell of the
//! graph (`graph::Input`) whose working out takes a crossing to the worker
//! that runs it. The graph says when: once it is at rest, those with work go
//! out by their stage as one batch, and what they answer is worked out here
//! before the next. The worker keeps their state, values and shapes, and
//! decides nothing but whether a turn went well.
//!
//! Session state, as a query's: never saved, never undone.

use crate::imports::Linked;
use crate::expr::Leaf;
use crate::facet::{FacetKind, LeafPath};
use crate::graph::ProducerId;
use crate::id::NodeId;
use crate::query::{Action, live, live::Output};
use crate::value::{Away, Value};
use crate::{Actor, Op, SettleMode, StoreCore, Tree, handle};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

/// What the worker is told, one at a time (crossing.md §6).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Batch {
    pub run: u64,
    /// Programs that are no more.
    pub gone: Vec<NodeId>,
    pub turns: Vec<Turn>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub node: NodeId,
    /// It is made anew, of this program, with all its fields. The number its functions are timed under.
    pub source: Option<(Arc<str>, u32)>,
    pub fields: Vec<(&'static str, Value)>,
    /// What is wanted of its outputs, if that is new (`Reactive::wanted_of`).
    pub wants: Option<BTreeMap<&'static str, u8>>,
    /// A stroke of its is over (1), or what its last action wrote was refused (2).
    pub undo: u8,
    pub dt: Option<f64>,
    pub actions: Vec<Action>,
}
/// How often what programs said is settled before the next are looked for.
const ROUNDS: u32 = 8;

/// A frame, in seconds.
const FRAME: f64 = 1. / 60.;

/// Work: the oldest event that is not answered (`u64::MAX`: a step of a
/// clock, which nobody waits for), and the newest it follows from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Since {
    oldest: u64,
    newest: u64,
}
impl Since {
    fn and(self, o: Option<Since>) -> Since {
        o.map_or(self, |o| Since { oldest: self.oldest.min(o.oldest), newest: self.newest.max(o.newest) })
    }
}

/// Why a program is not made again yet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stopped {
    /// It could not be made: until anything it reads is another.
    Unmade,
    /// It took the worker down: until something later than this event is.
    Blamed(u64),
}

#[derive(Clone, Default)]
pub(crate) struct Program {
    pub(crate) picture: live::Picture,
    source: Linked,
    /// What the worker has was made of this, with fields of these names.
    made: Option<(Arc<str>, BTreeSet<&'static str>)>,
    /// The number of its making.
    owner: u32,
    /// The batch it was last handed, and the one it last answered.
    handed: u64,
    answered: u64,
    wants: BTreeMap<&'static str, u8>,
    /// Which outputs its last good answer was asked for: what it says of others is not known.
    known: BTreeSet<&'static str>,
    since: Option<Since>,
    /// The newest event that a field of its changed for.
    changed: u64,
    /// An input that no formula works out, and the batch it belongs to.
    plain: (u64, Option<Value>),
    /// When what it reads last changed, for `debounce`.
    changed_at: f64,
    stopped: Option<Stopped>,
    undo: u8,
    /// The batch in which it last gave all its outputs, to who asked.
    seen: u64,
    /// Its clock runs; when it was last given time.
    runs: bool,
    ticked: Option<f64>,
    error: Option<String>,
    /// Why its last action came to nothing, until another is called or an
    /// input changes for this event or a later one: its picture is good all the same.
    refused: Option<(u64, String)>,
}

/// An action as it was called: when, and of which program.
#[derive(Clone, Debug)]
struct Called {
    node: NodeId,
    source: Arc<str>,
    number: u64,
    action: Action,
    /// The text that was read when it was called, if one was.
    began: Option<crate::reading::Began>,
}

/// The batch that is out.
#[derive(Clone, Debug)]
struct Out {
    run: u64,
    turns: Vec<NodeId>,
    /// The program whose actions went with it, and how many.
    acts: Option<(NodeId, usize)>,
    since: Since,
    /// The newest event when it went.
    at: u64,
    stage: u32,
}

#[derive(Clone, Default)]
pub(crate) struct Programs {
    pub(crate) all: BTreeMap<NodeId, Program>,
    /// Where their shapes stand (`drawn.rs`).
    pub(crate) places: crate::drawn::Places,
    /// Deleted, perhaps for a moment: their scope goes when all is done.
    leaving: BTreeMap<NodeId, Program>,
    /// The shapes of those that went had numbers below this. One that comes
    /// back begins here, so that none of its shapes is taken for an old one.
    numbered: u32,
    work: BTreeSet<NodeId>,
    ticking: BTreeSet<NodeId>,
    /// To be looked at: a leaf of theirs is another, or they are new.
    touched: BTreeSet<NodeId>,
    /// Someone asked to see all their outputs, once.
    looks: BTreeSet<NodeId>,
    /// Nobody may see them, but someone asked: for a look, or an action. With
    /// all that they read.
    asked: BTreeSet<NodeId>,
    /// Whose status is to be said again.
    say: BTreeSet<NodeId>,
    out: Option<Out>,
    /// What answered late: those above it go first.
    above: Option<u32>,
    acts: VecDeque<Called>,
    /// What was edited since the oldest of them was called, and when.
    edited: Vec<(u64, Leaf)>,
    /// After a loss nobody is known to have caused: these go alone.
    alone: BTreeSet<NodeId>,
    event: u64,
    /// The newest event when it was last looked what is another.
    synced: u64,
    /// The event as whose consequence the document is written now.
    writing: Option<u64>,
    /// Something the document plays moved in the last frame.
    pub(crate) playing: bool,
    frame: u64,
    now: Option<f64>,
    owners: u32,
    /// Some have work that waits for their input to rest.
    debounced: bool,
    shown: BTreeMap<Leaf, Value>,
}

fn leaf(node: NodeId, field: &'static str) -> Leaf {
    Leaf { node, path: LeafPath { facet: FacetKind::Query, field } }
}

impl Programs {
    pub(crate) fn picture_mut(&mut self, n: NodeId) -> Option<&mut live::Picture> {
        self.all.get_mut(&n).map(|p| &mut p.picture)
    }
    pub(crate) fn ticking(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.ticking.iter().copied()
    }
    pub(crate) fn sources(&self) -> impl Iterator<Item = (NodeId, &Linked)> {
        self.all.iter().map(|(n, p)| (*n, &p.source))
    }
    pub(crate) fn answered(&self, n: NodeId) -> Option<u64> {
        self.all.get(&n).map(|p| p.answered)
    }
    /// Whether a look is due though nothing will come in.
    pub(crate) fn tick_due(&self) -> bool {
        !self.touched.is_empty() || !self.say.is_empty() || self.debounced || self.out.is_none() && !self.acts.is_empty()
    }
    /// As it stands, by the names of its fields (`graph/shown.rs`).
    pub(crate) fn shown(&self, name: &dyn Fn(NodeId) -> String) -> serde_json::Value {
        use serde_json::json;
        let names = |s: &BTreeSet<NodeId>| s.iter().map(|n| name(*n)).collect::<Vec<_>>();
        json!({ "event": self.event, "work": names(&self.work), "above": self.above, "acts": self.acts.iter().map(|a| json!([name(a.node), a.action.name, a.number])).collect::<Vec<_>>(),
            "out": self.out.as_ref().map(|o| json!({ "run": o.run, "turns": o.turns.iter().map(|n| name(*n)).collect::<Vec<_>>(), "stage": o.stage })),
            "all": self.all.iter().map(|(n, p)| (name(*n), json!({ "handed": p.handed, "answered": p.answered, "since": p.since.map(|s| [s.oldest, s.newest]), "stopped": p.stopped.map(|s| format!("{s:?}")), "error": p.error }))).collect::<serde_json::Map<_, _>>() })
    }
    fn is_out(&self, n: NodeId) -> bool {
        self.out.as_ref().is_some_and(|o| o.turns.contains(&n))
    }
    fn give_work(&mut self, n: NodeId, since: Since) {
        if let Some(p) = self.all.get_mut(&n) {
            p.since = Some(since.and(p.since));
            self.work.insert(n);
        }
    }
    /// Those that were deleted do not come back: they that are.
    fn leave(&mut self) -> impl Iterator<Item = NodeId> + use<> {
        let went = std::mem::take(&mut self.leaving);
        self.numbered = went.values().map(|p| p.picture.next()).fold(self.numbered, u32::max);
        went.into_keys()
    }
    /// Program `n` was deleted: the leaves it said.
    pub(crate) fn forget(&mut self, n: NodeId) -> Vec<Leaf> {
        let Some(p) = self.all.remove(&n) else { return Vec::new() };
        self.leaving.insert(n, p);
        for set in [&mut self.work, &mut self.ticking, &mut self.touched, &mut self.looks, &mut self.asked, &mut self.say, &mut self.alone] {
            set.remove(&n);
        }
        crate::query::OUTPUTS.map(|f| leaf(n, f)).into_iter().filter(|l| self.shown.remove(l).is_some()).collect()
    }
}

impl StoreCore {
    /// Something happens: what follows from it has the next number.
    pub(crate) fn program_event(&mut self) {
        let p = &mut self.programs;
        p.event += p.writing.is_none() as u64;
        self.follow_now();
    }
    /// These were edited by the event that is on.
    pub(crate) fn edited(&mut self, leaves: impl Iterator<Item = Leaf>) {
        let p = &mut self.programs;
        if p.writing.is_none() && !p.acts.is_empty() {
            let event = p.event;
            p.edited.extend(leaves.map(|l| (event, l)));
        }
    }
    /// And by these ops, which were good.
    pub(crate) fn edited_by(&mut self, ops: &[Op]) {
        let all = |id: NodeId, f: &crate::facet::Facet| f.field_names().into_iter().filter_map(|n| LeafPath::new(f.kind(), n).ok()).map(|path| Leaf { node: id, path }).collect::<Vec<_>>();
        self.edited(ops.iter().flat_map(|op| match op {
            Op::Set { id, path, .. } => vec![Leaf { node: *id, path: *path }],
            Op::AddFacet { id, facet } => all(*id, facet),
            Op::Create { id, facets, .. } => facets.iter().flat_map(|f| all(*id, f)).collect(),
            _ => vec![],
        }));
    }
    fn follow_now(&mut self) {
        let event = self.programs.writing.unwrap_or(self.programs.event);
        self.reactive.follow(event, event, self.programs.frame);
    }

    /// A new frame begins.
    pub(crate) fn programs_frame(&mut self, now: f64) {
        let p = &mut self.programs;
        if p.now != Some(now) {
            p.now = Some(now);
            p.frame += 1;
            if std::mem::take(&mut p.playing) {
                p.event += 1;
            }
            self.follow_now();
        }
    }

    pub(crate) fn is_program(&self, n: NodeId) -> bool {
        crate::query::is_code(Tree::of(&self.docs), n)
    }

    pub fn is_feed(&self, n: NodeId) -> bool {
        !self.is_program(n) && self.read_query(n, "model").is_some_and(|m| m.as_str() == Some(crate::query::FEED))
    }

    fn program_shown(&self, n: NodeId) -> bool {
        self.owner_index.query_owner.get(&n).is_some_and(|u| self.demand.as_ref().is_none_or(|d| d.contains(u)))
    }
    /// Whether anybody needs program `n` to have its turn.
    fn program_needed(&self, n: NodeId) -> bool {
        self.programs.asked.contains(&n) || self.program_shown(n)
    }
    /// Why program `n` can have no turn: an input of it fails, or it stands in a circle.
    fn program_blocked(&self, n: NodeId) -> Option<&String> {
        self.reactive.errors.get(&leaf(n, "input"))
    }
    /// Whether time goes on where it is, as for a trace there (`sync_gate`):
    /// a page that is drawn on demand is worked out, and its clocks hold.
    fn program_timed(&self, n: NodeId) -> bool {
        self.program_shown(n) && (self.observe_all || self.owner_index.query_owner.get(&n).is_some_and(|u| self.active_owners.contains(u)))
    }
    /// Whether it is given time, if its clock runs.
    pub(crate) fn program_ticks(&self, n: NodeId) -> bool {
        self.program_timed(n) && self.program_blocked(n).is_none() && self.programs.all.get(&n).is_some_and(|p| p.stopped.is_none())
    }
    /// Whether time goes on for any of them.
    pub fn programs_tick(&self) -> bool {
        self.programs.ticking().any(|n| self.program_ticks(n))
    }
    /// Whether it has work that will be done.
    fn program_waits(&self, n: NodeId) -> bool {
        self.programs.is_out(n)
            || self.programs.all.get(&n).is_some_and(|p| p.since.is_some() && p.stopped.is_none()) && self.program_blocked(n).is_none() && self.program_needed(n)
            || self.programs.acts.iter().any(|a| a.node == n)
    }
    /// Whether query `n` reads a program whose first answer is still to come.
    pub(crate) fn reads_a_placeholder(&self, n: NodeId) -> bool {
        self.reactive.programs_beneath([n].into()).into_iter().any(|p| p != n && self.program_busy(p) && self.programs.all.get(&p).is_none_or(|p| p.picture.value().is_none()))
    }
    pub(crate) fn waiting_programs(&self) -> impl Iterator<Item = NodeId> + '_ {
        let out = self.programs.out.iter().flat_map(|o| o.turns.iter().copied());
        let all: BTreeSet<_> = out.chain(self.programs.work.iter().copied()).chain(self.programs.acts.iter().map(|a| a.node)).collect();
        all.into_iter().filter(|&n| self.programs.all.contains_key(&n) && self.program_waits(n))
    }
    pub(crate) fn program_busy(&self, n: NodeId) -> bool {
        self.programs.touched.contains(&n) || self.program_waits(n)
    }

    fn read_query(&self, n: NodeId, field: &'static str) -> Option<Value> {
        self.reactive.read(Tree::of(&self.docs), leaf(n, field))
    }
    /// With what it imports. The same text as before is the same one, not another copy.
    fn program_source(&self, n: NodeId) -> Linked {
        let v = self.read_query(n, "source");
        self.with_imports(v.as_ref().and_then(Value::as_str).unwrap_or_default(), self.programs.all.get(&n).map(|p| &p.source))
    }

    /// Take in which programs there are and what of theirs is another.
    fn sync_programs(&mut self, now: f64) {
        let woken = self.reactive.take_woken(FacetKind::Query);
        self.touch_queries(woken);
        let event = self.programs.event;
        // Any that came since the last look may have touched them.
        let since = Since { oldest: event.min(std::mem::replace(&mut self.programs.synced, event) + 1), newest: event };
        for n in std::mem::take(&mut self.programs.touched) {
            // One in the library is a blueprint: it never runs, and shows its placeholder.
            if !Tree::of(&self.docs).is_live(n) {
                continue;
            }
            if !self.programs.all.contains_key(&n) {
                let begins = self.programs.numbered;
                let p = self.programs.leaving.remove(&n).unwrap_or_else(|| Program { picture: live::Picture::beginning(begins), ..Default::default() });
                if p.runs {
                    self.programs.ticking.insert(n);
                }
                self.programs.all.insert(n, p);
                self.programs.give_work(n, since);
            }
            let source = self.program_source(n);
            let plain = if self.reactive.input_of(n).is_none() { self.read_query(n, "input") } else { None };
            let wants = self.reactive.wanted_of(n);
            let batch = self.reactive.batch;
            let p = self.programs.all.get_mut(&n).expect("there");
            let mut work = p.source.text != source.text;
            if !work {
                p.source = source;
            } else {
                // One that could not be made, or took the worker down, is another program now.
                (p.source, p.stopped, p.refused, p.changed) = (source, None, None, event);
            }
            if p.plain.1 != plain {
                (p.plain, p.changed, p.stopped, work) = ((batch, plain), event, None, true);
            }
            // What nobody has asked for yet is worked out now, and is not known until then.
            let new: Vec<&'static str> = wants.iter().filter(|(k, how)| [**k, "*"].iter().all(|k| p.wants.get(k).is_none_or(|had| had < how))).map(|(k, _)| *k).collect();
            work |= !new.is_empty();
            let coming = |k: &&str| p.picture.data().any(|(had, v)| had == *k && matches!(v, Value::Away(a) if matches!(**a, Away::Coming { .. })));
            let unknown: Vec<_> = wants.keys().copied().filter(|k| !p.known.contains(k) && !p.known.contains("*") && !coming(k)).collect();
            p.picture.fail(unknown.into_iter().map(|output| (output, Away::Coming { node: n, output })).collect());
            self.programs.say.insert(n);
            if work {
                self.programs.give_work(n, since);
            }
        }
        for (n, (oldest, newest)) in std::mem::take(&mut self.reactive.due) {
            let Some(p) = self.programs.all.get_mut(&n) else { continue };
            if matches!(p.stopped, Some(Stopped::Unmade)) || matches!(p.stopped, Some(Stopped::Blamed(at)) if newest > at) {
                p.stopped = None;
            }
            (p.changed_at, p.changed) = (now, p.changed.max(newest));
            p.refused.take_if(|r| newest >= r.0);
            self.programs.say.insert(n);
            self.programs.give_work(n, Since { oldest, newest });
        }
        self.sync_asked();
    }

    fn sync_asked(&mut self) {
        let p = &self.programs;
        let roots: BTreeSet<NodeId> = p.looks.iter().copied().chain(p.acts.iter().map(|a| a.node)).collect();
        if !roots.is_empty() || !p.asked.is_empty() {
            self.programs.asked = self.reactive.programs_beneath(roots);
        }
    }

    /// Look at queries and programs again.
    pub(crate) fn touch_queries(&mut self, nodes: impl IntoIterator<Item = NodeId>) {
        let (programs, queries): (Vec<_>, Vec<_>) = nodes.into_iter().partition(|&n| self.is_program(n));
        self.programs.touched.extend(programs);
        self.queries.touch(queries);
    }

    /// The next batch, if none is out and any program has work. Everything
    /// that needs no program is worked out.
    pub fn hand_out(&mut self, now: f64) -> Option<Batch> {
        self.programs_frame(now);
        self.sync_gate(now);
        for _ in 0..ROUNDS {
            self.sync_programs(now);
            let said = self.say_programs(false);
            // What was worked out before a hidden page's formulas had their turn.
            let inputs: BTreeSet<Leaf> = self.programs.work.iter().filter(|&&n| self.program_shown(n)).chain(&self.programs.asked).flat_map(|&n| crate::query::Queries::input_leaves(n)).collect();
            let behind = self.reactive.need(Tree::of(&self.docs), &inputs);
            if !self.write_shapes() && !said && !behind {
                break;
            }
            self.settle(SettleMode::Live { clusters: true });
        }
        if self.programs.out.is_some() {
            return None;
        }
        self.next_batch(now)
    }

    fn next_batch(&mut self, now: f64) -> Option<Batch> {
        self.programs.debounced = false;
        let mut ready: Vec<(NodeId, Since)> = Vec::new();
        for &n in &self.programs.work {
            let p = &self.programs.all[&n];
            let Some(since) = p.since else { continue };
            if p.stopped.is_some() || self.program_blocked(n).is_some() || !self.program_needed(n) {
                continue;
            }
            let debounce = self.read_query(n, "debounce").and_then(|v| v.as_f64()).filter(|d| d.is_finite()).unwrap_or(0.);
            if debounce > 0. && p.answered > 0 && !self.programs.looks.contains(&n) && now - p.changed_at < debounce {
                self.programs.debounced = true;
                continue;
            }
            ready.push((n, since));
        }
        let acting = self.act_next(&ready);
        // What the actions that go may not be later than.
        let before = ready.iter().filter(|r| acting.is_some_and(|a| a.0 != r.0)).map(|r| r.1.oldest).min().unwrap_or(u64::MAX);
        for &n in &self.programs.ticking {
            let p = &self.programs.all[&n];
            if p.ticked != Some(now) && p.since.is_none() && self.program_ticks(n) {
                ready.push((n, Since { oldest: u64::MAX, newest: 0 }));
            }
        }
        if let Some((n, number)) = acting {
            let since = Since { oldest: number, newest: number };
            match ready.iter_mut().find(|r| r.0 == n) {
                Some(r) => r.1 = since.and(Some(r.1)),
                None => ready.push((n, since)),
            }
        }
        let mut gone = Vec::new();
        if ready.is_empty() {
            // Nothing follows from anything any more: who is still away has gone.
            self.programs.above = None;
            gone.extend(self.programs.leave());
            if gone.is_empty() {
                return None;
            }
            self.reactive.given.retain(|(n, _), _| !gone.contains(n));
        }
        let stages: Vec<u32> = ready.iter().map(|r| self.reactive.stage(r.0)).collect();
        let above = self.programs.above.and_then(|a| stages.iter().copied().filter(|s| *s > a).min());
        if above.is_none() {
            self.programs.above = None;
        }
        let stage = above.or(stages.iter().copied().min()).unwrap_or_default();
        self.queries.number();
        let run = self.queries.seq();
        let mut out = Out { run, turns: Vec::new(), acts: None, since: Since { oldest: u64::MAX, newest: 0 }, at: self.programs.event, stage };
        let mut batch = Batch { run, gone, turns: Vec::new() };
        let mut go: Vec<_> = ready.into_iter().zip(stages).filter(|(_, s)| *s == stage).map(|(r, _)| r).collect();
        if let Some(i) = go.iter().position(|r| self.programs.alone.contains(&r.0)) {
            go = vec![go[i]];
        }
        for (n, since) in go {
            out.since = since.and(Some(out.since));
            let actions = if acting.is_some_and(|a| a.0 == n) { self.act_with(n, before) } else { Vec::new() };
            if !actions.is_empty() {
                out.acts = Some((n, actions.len()));
            }
            batch.turns.push(self.turn_of(n, run, now, actions));
            out.turns.push(n);
        }
        self.reactive.batch = run + 1;
        self.programs.out = Some(out);
        if let Some(t) = &mut self.reactive.frame_trace {
            let doc = Tree::of(&self.docs);
            batch.turns.iter().for_each(|x| t.model(doc, x.node, "query", run, "code"));
        }
        Some(batch)
    }

    /// What program `n` is told in batch `run`.
    fn turn_of(&mut self, n: NodeId, run: u64, now: f64, actions: Vec<Action>) -> Turn {
        let source = self.program_source(n).text;
        let mut wants = self.reactive.wanted_of(n);
        let input = self.reactive.input_of(n);
        let timed = self.program_timed(n);
        let p = self.programs.all.get_mut(&n).expect("it has work");
        let handed = p.handed;
        let mut fields: Vec<(&'static str, &Value, bool)> = match input {
            Some(i) => i.fields.iter().filter_map(|f| Some((f.name, f.value.as_ref()?, f.batch > handed))).collect(),
            None => p.plain.1.iter().map(|v| ("", v, p.plain.0 > handed)).collect(),
        };
        // An input that is one formula, or none, has its record's fields.
        if let [("", Value::Record { shape, vals }, new)] = fields[..] {
            fields = shape.keys().iter().zip(vals.iter()).map(|(k, v)| (*k, v, new)).collect();
        }
        // In whatever order they are written.
        let names: BTreeSet<_> = fields.iter().map(|f| f.0).collect();
        let anew = p.made.as_ref().is_none_or(|m| m.0 != source || m.1 != names);
        let fields: Vec<_> = fields.into_iter().filter(|f| anew || f.2).map(|(k, v, _)| (k, v.clone())).collect();
        if self.programs.looks.contains(&n) {
            wants.insert("*", 2);
        }
        self.reactive.tell_box(n, handed);
        let told = (anew || wants != p.wants).then(|| wants.clone());
        p.wants = wants;
        if anew {
            self.programs.owners += 1;
            p.owner = self.programs.owners;
            p.made = Some((source.clone(), names));
            (p.stopped, p.undo) = (None, 0);
        }
        p.handed = run;
        p.since = None;
        let undo = std::mem::take(&mut p.undo);
        // Time slept through is capped where it is given (`ui.tick`).
        let dt = (p.runs && timed && !anew && p.ticked != Some(now)).then(|| p.ticked.map_or(FRAME, |t| now - t)).filter(|dt| *dt > 0.);
        if dt.is_some() {
            p.ticked = Some(now);
        }
        self.programs.work.remove(&n);
        self.programs.say.insert(n);
        Turn { node: n, source: anew.then_some((source, self.programs.owners)), fields, wants: told, undo, dt, actions }
    }

    /// The program whose action is next, and may be now: all that follows
    /// from what came before its call is done. One that can come to nothing is
    /// refused.
    fn act_next(&mut self, ready: &[(NodeId, Since)]) -> Option<(NodeId, u64)> {
        let oldest = ready.iter().map(|r| r.1.oldest).min().unwrap_or(u64::MAX);
        while let Some(a) = self.programs.acts.front() {
            let (n, number) = (a.node, a.number);
            if oldest < number {
                return None;
            }
            let why = match self.programs.all.get(&n) {
                None => Some("it is gone".to_owned()),
                Some(_) if self.program_source(n).text != a.source => Some("the program was changed after this was called".into()),
                Some(_) if self.program_blocked(n).is_some() => {
                    // It may fail only until one that it reads has had its turn.
                    let beneath = self.reactive.programs_beneath([n].into());
                    if ready.iter().any(|r| beneath.contains(&r.0)) {
                        return None;
                    }
                    self.program_blocked(n).cloned()
                }
                Some(p) if p.stopped.is_some() => Some(p.error.clone().unwrap_or_default()),
                Some(_) => return Some((n, number)),
            };
            let a = self.programs.acts.pop_front().expect("the first");
            self.refuse(n, true, format!("{}: {}", a.action.name, why.unwrap_or_default()));
            // It never heard of it: what a stroke shows ends all the same.
            if let Some(p) = self.programs.all.get_mut(&n) {
                p.undo = p.undo.max(1);
                self.programs.give_work(n, Since { oldest: number, newest: number });
            }
            self.acts_done();
        }
        None
    }
    /// The actions of `n` that go with this turn, called no later than
    /// `before`: the worker does them until one writes.
    fn act_with(&self, n: NodeId, before: u64) -> Vec<Action> {
        self.programs.acts.iter().take_while(|a| a.node == n && a.number <= before && a.source == self.programs.acts[0].source).map(|a| a.action.clone()).collect()
    }
    fn acts_done(&mut self) {
        if self.programs.acts.is_empty() {
            self.programs.edited.clear();
        }
    }
    /// Say why until something changes that `n` reads: after now for an
    /// `action`, or in what is on its way already for a clock's step.
    fn refuse(&mut self, n: NodeId, action: bool, why: String) {
        let from = if action { self.programs.event + 1 } else { 0 };
        if let Some(p) = self.programs.all.get_mut(&n) {
            p.refused = Some((from, why));
            self.programs.say.insert(n);
        }
    }

    /// Call code model `model`'s action `name` with `args` (bitter-lesson
    /// `BL-5`). It is done once all that came before is; what it sets is
    /// written then as one undo step.
    pub fn call_action(&mut self, model: NodeId, name: &str, args: serde_json::Value) -> Result<(), String> {
        self.sync_owner_makers();
        if !self.is_live_code_model(model) || !self.is_program(model) {
            return Err(format!("{model} is not a code model"));
        }
        if !self.programs.all.contains_key(&model) {
            self.programs.touched.insert(model);
            self.sync_programs(self.programs.now.unwrap_or_default());
        }
        self.program_event();
        let (number, source) = (self.programs.event, self.program_source(model).text);
        if let Some(p) = self.programs.all.get_mut(&model) {
            p.refused = None;
        }
        let began = self.began();
        self.programs.acts.push_back(Called { node: model, source, number, action: Action { name: name.to_owned(), args }, began });
        self.programs.say.insert(model);
        self.sync_asked();
        Ok(())
    }

    pub(crate) fn calls_waiting(&self) -> usize {
        self.programs.acts.len()
    }

    /// The calls from the `n`th on are of an action that was tried just now.
    pub(crate) fn calls_tried(&mut self, n: usize) {
        let began = self.began_tried();
        self.programs.acts.iter_mut().skip(n).for_each(|c| c.began = began.clone());
    }

    /// What the worker answered. Whether anything is another.
    pub fn take_in(&mut self, bytes: &[u8]) -> Result<bool, String> {
        match live::read(bytes) {
            Ok(live::Packet::Answered { run, turns }) => self.take_turns(run, turns),
            Ok(live::Packet::Lost { owner, why }) => {
                self.worker_lost(owner, &why);
                Ok(true)
            }
            Err(why) => {
                self.worker_lost(0, &why);
                Err(why)
            }
        }
    }

    pub fn take_turns(&mut self, run: u64, turns: Vec<live::Answer>) -> Result<bool, String> {
        // The numbers are as wide as they are sent.
        let Some(out) = self.programs.out.take_if(|o| o.run as u32 == run as u32) else { return Ok(false) };
        self.programs.above = Some(out.stage);
        let (since, frame) = (out.since, self.programs.frame);
        self.reactive.follow(since.oldest, since.newest, frame);
        // All of it is good before any of it is taken in.
        if let Err(why) = self.good(&out, &turns) {
            self.programs.out = Some(out);
            self.worker_lost(0, &why);
            return Err(why);
        }
        for t in turns {
            let node = t.node;
            // It is not told again what it missed: should it come back, it is as new.
            if let Some(p) = self.programs.leaving.get_mut(&node) {
                p.made = None;
            }
            if !self.programs.all.contains_key(&node) {
                continue;
            }
            let news = if t.failed.is_some() { "error" } else if t.says_nothing() { "equal" } else { "changed" };
            if let Some(trace) = &mut self.reactive.frame_trace {
                trace.model(Tree::of(&self.docs), node, "answer", out.run, news);
            }
            self.take_turn(t, out.run, out.at);
        }
        self.say_programs(false);
        self.write_shapes();
        self.settle(SettleMode::Live { clusters: true });
        self.follow_now();
        Ok(true)
    }

    /// Whether that is an answer to what went `out`.
    fn good(&self, out: &Out, turns: &[live::Answer]) -> Result<(), String> {
        if !turns.iter().map(|t| t.node).eq(out.turns.iter().copied()) {
            return Err("an answer of other programs".into());
        }
        for t in turns {
            let asked = out.acts.filter(|a| a.0 == t.node).map_or(0, |a| a.1);
            if t.acted as usize > asked || t.acted == 0 && t.action.is_some() {
                return Err(format!("{} did an action that it was not asked", t.node));
            }
            if let Some(p) = self.programs.all.get(&t.node) && t.failed.is_none() && t.action.is_none() {
                p.picture.fits(t)?;
            }
        }
        Ok(())
    }

    fn take_turn(&mut self, mut t: live::Answer, run: u64, at: u64) {
        let node = t.node;
        let now = self.programs.now;
        let p = self.programs.all.get_mut(&node).expect("checked");
        p.answered = run;
        // Time begins now for one that was not running.
        p.ticked = if t.runs && p.runs { p.ticked } else { now.filter(|_| t.runs) };
        p.runs = t.runs;
        self.programs.alone.remove(&node);
        self.programs.say.insert(node);
        if t.runs { self.programs.ticking.insert(node); } else { self.programs.ticking.remove(&node); }
        let mut wrote = None;
        for _ in 0..t.acted {
            wrote = self.programs.acts.front().is_some_and(|a| a.node == node).then(|| self.programs.acts.pop_front()).flatten();
        }
        if let Some(why) = t.refused.take() {
            self.refuse(node, !t.step, why);
        } else if t.acted > 0 {
            // The last of them worked: what came to nothing before is over.
            self.programs.all.get_mut(&node).expect("checked").refused = None;
        }
        if let Some((_, set)) = t.action.take() && let Some(called) = wrote {
            let number = called.number;
            if let Err(why) = self.write_answered(&called, &set) {
                self.programs.all.get_mut(&node).expect("checked").undo = 2;
                self.refuse(node, true, why);
            }
            self.acts_done();
            // The second half: its picture, with what the document made of it.
            self.programs.give_work(node, Since { oldest: number, newest: number });
            return;
        }
        self.acts_done();
        let p = self.programs.all.get_mut(&node).expect("checked");
        if let Some(why) = t.failed.take() {
            p.error = Some(why);
            p.seen = run;
            self.programs.looks.remove(&node);
            if t.fresh {
                // What came while it was made may have been what it needs.
                (p.made, p.stopped) = (None, (p.changed <= at).then_some(Stopped::Unmade));
                p.runs = false;
                self.programs.ticking.remove(&node);
            }
            return;
        }
        p.known = p.wants.keys().copied().collect();
        let fresh = t.fresh;
        let mut said = std::mem::take(&mut t.outputs);
        // One that is new says all of it, and one nobody wants may be another by now.
        let wanted = |k: &str| !fresh && (p.wants.contains_key("*") || p.wants.contains_key(k));
        // One that was asked for since is still to come, if it is wanted yet.
        let now = self.reactive.wanted_of(node);
        let stays = |k: &str, v: &Value| match v {
            Value::Away(a) if matches!(**a, Away::Coming { .. }) => now.contains_key(k) && !p.wants.contains_key("*") && !p.wants.contains_key(k),
            _ => wanted(k),
        };
        let (stay, went): (Vec<_>, Vec<_>) = p.picture.data().map(|(k, v)| (k, v.clone())).partition(|(k, v)| stays(k, v));
        let mut data: BTreeMap<&'static str, Value> = stay.into_iter().collect();
        for (k, _) in went {
            self.reactive.given.remove(&(node, k));
        }
        for (k, o) in said.drain(..) {
            match &o {
                Output::Value(_) | Output::There => drop(self.reactive.given.insert((node, k), run)),
                Output::Gone | Output::Failed(_) => drop(self.reactive.given.remove(&(node, k))),
            }
            match o {
                Output::Value(v) => drop(data.insert(k, v)),
                Output::There => drop(data.insert(k, Value::Away(Arc::new(Away::There { node, output: k, nth: run })))),
                Output::Failed(why) => drop(data.insert(k, Value::Away(Arc::new(Away::Failed(format!("output {k:?} of {node}: {why}")))))),
                Output::Gone => drop(data.remove(k)),
            }
        }
        // A size it reports settles (`BL-17`).
        if let (Some(next), Some(prev)) = (t.size, p.picture.value().and_then(crate::query::size_of)) && next != [0., 0.] {
            if (next[0] - prev[0]).abs() <= 2. && (next[1] - prev[1]).abs() <= 2. {
                t.size = Some(prev);
            }
        }
        p.picture.apply(&mut t, Value::record("record", data));
        p.error = p.picture.wrong().cloned();
        if p.wants.contains_key("*") && self.programs.looks.remove(&node) {
            p.seen = run;
        }
        if p.picture.has_said() {
            self.programs.places.said(node);
        }
        if fresh {
            // What a handle stands for is another, though all that is shown of it is the same.
            let value = p.picture.value().cloned().expect("applied");
            self.put_leaves([(leaf(node, "value"), value)].into(), &[]);
            self.reactive.look_again(leaf(node, "value"));
        }
    }

    /// The worker is gone, and all it had: `owner`'s function ran, if that is
    /// known. Programs that are needed are made again, after those they read.
    fn worker_lost(&mut self, owner: u32, why: &str) {
        self.sync_programs(self.programs.now.unwrap_or_default());
        let out = self.programs.out.take();
        self.programs.above = None;
        let lost = out.as_ref().map(|o| o.since).filter(|s| s.oldest != u64::MAX).unwrap_or(Since { oldest: self.programs.event, newest: 0 });
        self.reactive.follow(lost.oldest, lost.newest, self.programs.frame);
        let to_blame = out.as_ref().and_then(|o| {
            let named = o.turns.iter().copied().find(|n| owner != 0 && self.programs.all.get(n).is_some_and(|p| p.owner == owner));
            named.or(if let [n] = o.turns[..] { Some(n) } else { None })
        });
        if let Some(o) = &out && to_blame.is_none() {
            self.programs.alone.extend(&o.turns);
        }
        let mut say = BTreeMap::new();
        let all: Vec<NodeId> = self.programs.all.keys().copied().collect();
        for &n in &all {
            let p = self.programs.all.get_mut(&n).expect("there");
            // What was only there has no value any more.
            if let Some(v) = p.picture.lose(n) {
                say.insert(leaf(n, "value"), v);
            }
            p.made = None;
            if p.stopped.is_some() {
                continue;
            }
            (p.runs, p.ticked, p.undo) = (false, None, 0);
            if Some(n) == to_blame {
                p.error = Some(why.to_owned());
                self.programs.looks.remove(&n);
                self.programs.alone.remove(&n);
                let at = out.as_ref().map_or(0, |o| o.at);
                // What came while it hung may have been what it needs.
                p.stopped = (p.changed <= at).then_some(Stopped::Blamed(at));
                if let Some((_, acts)) = out.as_ref().and_then(|o| o.acts).filter(|a| a.0 == n) {
                    // That was its action, and the program may be good without
                    // it. If not, it is to blame the next time.
                    (p.stopped, p.error, p.refused) = (None, None, Some((self.programs.event + 1, why.to_owned())));
                    self.programs.acts.drain(..acts);
                    self.acts_done();
                }
            }
            self.programs.say.insert(n);
            self.programs.give_work(n, lost);
        }
        drop(self.programs.leave());
        self.programs.ticking.clear();
        self.reactive.given.clear();
        self.put_leaves(say, &[]);
        for n in all {
            self.reactive.look_again(leaf(n, "value"));
        }
        self.say_programs(false);
        self.settle(SettleMode::Live { clusters: true });
        self.follow_now();
    }

    /// The host that ran them is gone. A new one is told everything.
    pub(crate) fn disconnect_programs(&mut self) {
        self.programs.acts.clear();
        self.programs.edited.clear();
        self.programs.out = None;
        self.worker_lost(0, "");
    }

    fn put_leaves(&mut self, set: BTreeMap<Leaf, Value>, unset: &[Leaf]) {
        for (l, v) in &set {
            self.programs.shown.insert(*l, v.clone());
        }
        self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::QUERIES, set, unset);
    }

    /// Publish how the programs stand. One whose answer may still come in
    /// this frame says nothing of it until it is `late`.
    pub(crate) fn say_programs(&mut self, late: bool) -> bool {
        let (mut set, mut unset) = (BTreeMap::new(), Vec::new());
        for n in std::mem::take(&mut self.programs.say) {
            let Some(p) = self.programs.all.get(&n) else { continue };
            let pending = self.program_waits(n);
            let blocked = self.program_blocked(n);
            let error = blocked.or(p.error.as_ref()).or(p.refused.as_ref().map(|r| &r.1)).cloned();
            let value = p.picture.value().cloned();
            let mut put = |field, v: Value| if self.programs.shown.get(&leaf(n, field)) != Some(&v) { set.insert(leaf(n, field), v); };
            put("error", Value::Str(error.clone().unwrap_or_default()));
            if pending && !late {
                self.programs.say.insert(n);
            } else {
                let status = if pending { "pending" } else if error.is_some() { "error" } else if value.is_some() { "ready" } else { "idle" };
                put("status", Value::Enum(status.into()));
                put("stale", Value::Bool(value.is_some() && (pending || error.is_some() && p.refused.is_none() || p.since.is_some())));
            }
            // Before the first answer, the placeholder: readers always have a
            // value of the answer's shape.
            let none = || Value::Away(Arc::new(Away::Failed(format!("{n}, which it reads, has not answered yet"))));
            let initial = || self.read_query(n, "initial").filter(|v| !matches!(v, Value::Number(x) if x.is_nan())).unwrap_or_else(none);
            {
                let v = value.unwrap_or_else(initial);
                match v.field("size") {
                    // Its size apart: a layout reads that, and not the rest.
                    Some(size) => put("size", size.clone()),
                    None if self.programs.shown.contains_key(&leaf(n, "size")) => unset.push(leaf(n, "size")),
                    None => {}
                }
                put("value", v);
            }
        }
        for l in &unset {
            self.programs.shown.remove(l);
        }
        let any = !set.is_empty() || !unset.is_empty();
        if any {
            self.put_leaves(set, &unset);
        }
        any
    }

    /// Someone asks for all of `n`'s outputs as they are.
    pub(crate) fn look_at_program(&mut self, n: NodeId) {
        let (event, out) = (self.programs.event, self.programs.is_out(n));
        let Some(p) = self.programs.all.get(&n) else {
            self.programs.touched.insert(n);
            self.programs.looks.insert(n);
            return;
        };
        let stale = self.reactive.is_stale(leaf(n, "input")) || self.reactive.due.contains_key(&n);
        let known = !stale && p.since.is_none() && p.answered > 0 && !out && (p.seen == p.answered || p.error.is_some());
        if p.stopped.is_some() || known || !self.programs.looks.insert(n) {
            return;
        }
        self.programs.say.insert(n);
        self.programs.give_work(n, Since { oldest: event, newest: event });
        self.sync_asked();
    }

    /// Write what an action set. An input that was edited after it was
    /// called, or that comes from elsewhere since, stands.
    fn write_answered(&mut self, called: &Called, set: &serde_json::Value) -> Result<(), String> {
        let (n, label) = (called.node, &called.action.name);
        if self.program_source(n).text != called.source {
            return Err(format!("{label}: the program was changed after this was called"));
        }
        let Some(fields) = set.as_object().filter(|f| !f.is_empty()) else { return Ok(()) };
        let later: BTreeSet<Leaf> = self.programs.edited.iter().filter(|e| e.0 > called.number).map(|e| e.1).collect();
        if !later.is_empty() {
            for k in fields.keys() {
                if self.way_of(n, k).iter().any(|l| later.contains(l)) {
                    return Err(format!("{label}: {k} was changed after this was called, so it is left as it is"));
                }
            }
        }
        self.programs.writing = Some(called.number);
        let wrote = self.write_action(n, set, label, Actor::Human, 0, called.began.clone());
        self.programs.writing = None;
        self.reactive.follow(called.number, called.number, self.programs.frame);
        wrote.map(|_| ())
    }

    /// The leaves on the way from input `name` of program `n` to where a write
    /// to it goes.
    fn way_of(&self, n: NodeId, name: &str) -> Vec<Leaf> {
        let doc = Tree::of(&self.docs);
        let mut way = vec![leaf(n, "input")];
        let mut next = handle::input_source(doc, &self.reactive, n, name);
        while let Some(l) = next.filter(|l| !way.contains(l) && way.len() < 32) {
            way.push(l);
            next = match handle::handle(doc, &self.reactive, l) {
                handle::Handle::Linear { source, .. } | handle::Handle::Alias { source } => Some(source),
                _ => None,
            };
        }
        // A binding between that only passes a value on.
        for l in way[1..].to_vec() {
            way.extend(self.reactive.transitive_deps(l).into_iter().filter(|d| self.reactive.is_bound(*d)));
        }
        way
    }
}
