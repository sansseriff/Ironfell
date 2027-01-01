//! Component state machines, first slice: driven by events
//! (plans/specs/machines.md phase 1).
//!
//! A definition may hold `channel`s (numbers its template binds to, copied
//! onto each instance like ports) and `machine`s, each named for the `in`
//! port whose value is its state. A machine's `state`s are names; its
//! `patch`es set channel values (args) in some of them, so two states can
//! share a property and a third not (variation.rs, `EN-15`): a state's pose
//! is a value per channel, from the narrowest patch covering it. Its
//! `transition`s say how to go from one state to another: a length in ms
//! and an easing, and `tween`s that give one channel its own slice and
//! curve.
//!
//! The player watches every linked instance's state arguments. When one
//! changes it runs the transition: progress goes 0 → 1 over `ms` on the
//! host's clock, and each channel is `from + (to − from) · ease(curve,
//! window(progress, at/ms, (at+ms)/ms))`. An interrupted transition starts
//! from where the channels are. A change with no transition, an instance
//! seen for the first time, and an undo all snap to the pose. Channel values
//! are published (`ProducerId::MACHINES`) only where they differ from the
//! channel's rest value, so a resting instance is static to the renderer.
//! Nothing here is saved or undone: it is presentation state.

use crate::Tree;
use crate::expr::Leaf;
use crate::facet::{Args, Channel, LeafPath, Name};
use crate::id::NodeId;
use crate::time::{curve, Curve};
use crate::value::Value;
use crate::variation::{self, Patch, Region};
use std::collections::BTreeMap;

fn ty_of(doc: Tree<'_>, n: NodeId) -> Option<&'static str> {
    doc.live(n).map(|x| x.ty.name())
}

pub(crate) fn name_of(doc: Tree<'_>, n: NodeId) -> Option<String> {
    doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()).map(str::to_owned)
}

fn number(slot: &crate::value::Slot) -> Option<f64> {
    slot.constant().and_then(Value::as_f64)
}

/// A node's children of a type: authored ones under an authored node, the
/// instance's copies under a copy.
pub(crate) fn children(doc: Tree<'_>, n: NodeId, ty: &str) -> Vec<NodeId> {
    doc.children(n).iter().copied().filter(|&c| c.is_expanded() == n.is_expanded() && ty_of(doc, c) == Some(ty)).collect()
}

/// What the player reads: resolved leaves (constants, bindings and an
/// instance's overrides alike).
type Read<'a> = &'a dyn Fn(Leaf) -> Option<Value>;

fn leaf(node: NodeId, path: &str) -> Leaf {
    Leaf { node, path: path.parse().expect("declared leaf") }
}

fn read_text(read: Read, node: NodeId, path: &str) -> Option<String> {
    read(leaf(node, path)).and_then(|v| v.as_str().map(str::to_owned))
}

fn read_num(read: Read, node: NodeId, path: &str) -> Option<f64> {
    read(leaf(node, path)).and_then(|v| v.as_f64())
}

/// A channel's rest value: a number, a colour, or words (machines.md
/// "Values other than numbers").
fn rest_of(doc: Tree<'_>, c: NodeId) -> Value {
    doc.get::<Channel>(c).and_then(|x| x.value.constant().cloned()).unwrap_or(Value::Number(0.0))
}

/// A definition's channels: (node, name, rest value).
pub fn channels(doc: Tree<'_>, def: NodeId) -> Vec<(NodeId, String, Value)> {
    children(doc, def, "channel").into_iter().filter_map(|c| Some((c, name_of(doc, c)?, rest_of(doc, c)))).collect()
}

/// Which parts read each channel (machines.md §6: the editor's rows are
/// the parts, not the channels): per channel, each template part and leaf
/// bound to its `channel.value`.
pub fn readers(doc: Tree<'_>, def: NodeId) -> BTreeMap<NodeId, Vec<(NodeId, LeafPath)>> {
    let chans = children(doc, def, "channel");
    let mut out: BTreeMap<NodeId, Vec<(NodeId, LeafPath)>> = BTreeMap::new();
    let Some(template) = children(doc, def, "template").first().copied() else { return out };
    for n in doc.descendants(template).into_iter().filter(|n| !n.is_expanded()) {
        for f in doc.facets_of(n) {
            for field in f.field_names() {
                if let Some(crate::expr::Expr::Ref(l)) = f.get(field).and_then(|s| s.expr())
                    && chans.contains(&l.node)
                {
                    out.entry(l.node).or_default().push((n, LeafPath::new(f.kind(), field).expect("declared")));
                }
            }
        }
    }
    out
}

/// A channel `k` of the way from `a` to `b`: numbers and colours blend;
/// anything else (words) switches half way, so a slice places the switch.
pub fn mix(a: &Value, b: &Value, k: f64) -> Value {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => Value::Number(x + (y - x) * k),
        (Value::Color(x), Value::Color(y)) => Value::Color(std::array::from_fn(|i| x[i] + (y[i] - x[i]) * k as f32)),
        _ => if k >= 0.5 { b.clone() } else { a.clone() },
    }
}

/// Whether two channel values differ enough to publish or show.
pub(crate) fn differs(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x - y).abs() > 1e-12,
        (Value::Color(x), Value::Color(y)) => x.iter().zip(y).any(|(p, q)| (p - q).abs() > 1e-6),
        _ => a != b,
    }
}

/// What a state may hold for a part's leaf: numbers, colours, and a text's
/// words.
pub(crate) fn recordable(path: LeafPath, v: &Value) -> bool {
    match v {
        Value::Number(_) | Value::Color(_) => true,
        Value::Str(_) => path.facet == crate::facet::FacetKind::Text && path.field == "content",
        _ => false,
    }
}

/// A definition's machines: (node, the port name they follow).
pub fn machines(doc: Tree<'_>, def: NodeId) -> Vec<(NodeId, String)> {
    children(doc, def, "machine").into_iter().filter_map(|m| Some((m, name_of(doc, m)?))).collect()
}

/// The machine an instance runs: its copy of `m` (machines.md §9 Q12), or
/// `m` itself (a main, or before expansion).
pub fn copy_of(doc: Tree<'_>, entity: Option<NodeId>, m: NodeId) -> NodeId {
    entity.and_then(|e| NodeId::expanded(e, m)).filter(|&c| doc.is_live(c)).unwrap_or(m)
}

/// The definition's node an instance's copy stands for (itself when
/// authored).
pub fn copy_source(n: NodeId) -> NodeId {
    n.expanded_parts().map_or(n, |(_, local)| local)
}

/// A machine's patches (variation.rs), in order: the states each covers
/// and the channels it sets.
pub fn patches(doc: Tree<'_>, machine: NodeId) -> Vec<Patch> {
    children(doc, machine, "patch")
        .into_iter()
        .map(|p| Patch {
            id: p,
            region: Region::parse(doc.get::<crate::facet::Patch>(p).and_then(|x| x.states.constant()).and_then(|v| v.as_str()).unwrap_or("")),
            fields: doc.get::<Args>(p).map(|a| a.slots.keys().map(|k| k.to_string()).collect()).unwrap_or_default(),
        })
        .collect()
}

/// The patch that gives `channel` its value in `state`, if one does (else
/// the channel rests).
pub fn setter(doc: Tree<'_>, machine: NodeId, state: &str, channel: &str) -> Option<Patch> {
    variation::winner(&patches(doc, machine), &state_names(doc, machine), state, channel).cloned()
}

/// The pose machine `machine` (a definition's or an instance's copy) gives
/// `state`: a value per channel of `def`, from the patch that wins there,
/// else the channel's rest value.
pub fn pose(doc: Tree<'_>, read: Read, def: NodeId, machine: NodeId, state: &str) -> Option<BTreeMap<NodeId, Value>> {
    let names = state_names(doc, machine);
    if !names.iter().any(|n| n == state) {
        return None;
    }
    let ps = patches(doc, machine);
    Some(
        channels(doc, def)
            .into_iter()
            .map(|(c, name, rest)| {
                let set = variation::winner(&ps, &names, state, &name).and_then(|p| read(leaf(p.id, &format!("args.{name}"))));
                (c, set.filter(|v| std::mem::discriminant(v) == std::mem::discriminant(&rest)).unwrap_or(rest))
            })
            .collect(),
    )
}

/// An arrow between two states (patches.md §3.3): the patches that start
/// applying, those that stop, and the channels whose values differ (the
/// only ones the transition moves).
pub fn arrow(doc: Tree<'_>, read: Read, def: NodeId, machine: NodeId, from: &str, to: &str) -> Option<(Vec<NodeId>, Vec<NodeId>, Vec<String>)> {
    let (a, b) = (pose(doc, read, def, machine, from)?, pose(doc, read, def, machine, to)?);
    let (entering, leaving) = variation::arrow(&patches(doc, machine), from, to);
    let moved = channels(doc, def).into_iter().filter(|(c, ..)| a.get(c).zip(b.get(c)).is_some_and(|(x, y)| differs(x, y))).map(|(_, n, _)| n).collect();
    Some((entering, leaving, moved))
}

/// How one channel moves through a transition: a window of its progress
/// with an easing, or a function of progress (`tween.shape`).
#[derive(Clone, Debug)]
pub enum Shape {
    Window(f64, f64, Curve),
    Fn(std::sync::Arc<crate::expr::Closure>),
}

impl PartialEq for Shape {
    fn eq(&self, o: &Shape) -> bool {
        match (self, o) {
            (Shape::Window(a, b, c), Shape::Window(x, y, z)) => a == x && b == y && c == z,
            (Shape::Fn(a), Shape::Fn(b)) => std::sync::Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// A transition's plan: its length, curve, and each tweened channel's
/// shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub transition: NodeId,
    pub ms: f64,
    pub curve: Curve,
    pub tweens: BTreeMap<NodeId, Shape>,
}

/// The transition `machine` runs from `from` to `to`: an exact match first,
/// then `*` on either side. `None` snaps.
pub fn plan(doc: Tree<'_>, read: Read, def: NodeId, machine: NodeId, from: &str, to: &str) -> Option<Plan> {
    let ts: Vec<(NodeId, String, String)> = children(doc, machine, "transition")
        .into_iter()
        .map(|t| (t, read_text(read, t, "transition.from").unwrap_or_else(|| "*".into()), read_text(read, t, "transition.to").unwrap_or_else(|| "*".into())))
        .collect();
    let fits = |f: &str, g: &str, exact_from: bool, exact_to: bool| (if exact_from { f == from } else { f == "*" || f == from }) && (if exact_to { g == to } else { g == "*" || g == to });
    let &(id, _, _) = [(true, true), (true, false), (false, true), (false, false)].iter().find_map(|&(a, b)| ts.iter().find(|(_, f, g)| fits(f, g, a, b)))?;
    let ms = read_num(read, id, "transition.ms").unwrap_or(300.0).max(0.0);
    // One default with the facets' (Easy Ease), for an unknown name too.
    let easy = curve("easy_ease").expect("a named curve");
    let ease = |n: NodeId, p: &str| read_text(read, n, p).and_then(|e| curve(&e).ok()).unwrap_or(easy);
    // A slice with no easing of its own takes the transition's.
    let whole = ease(id, "transition.ease");
    let slice_ease = |w: NodeId| read_text(read, w, "tween.ease").filter(|e| !e.trim().is_empty()).map_or(whole, |_| ease(w, "tween.ease"));
    let by_name: BTreeMap<String, NodeId> = channels(doc, def).into_iter().map(|(c, n, _)| (n, c)).collect();
    let mut tweens = BTreeMap::new();
    for w in children(doc, id, "tween") {
        let Some(&c) = read_text(read, w, "tween.channel").and_then(|n| by_name.get(&n)) else { continue };
        let shape = match read(leaf(w, "tween.shape")) {
            Some(Value::Fn(f)) => Shape::Fn(f),
            _ => {
                let (a, b) = (read_num(read, w, "tween.start").unwrap_or(0.0).clamp(0.0, 1.0), read_num(read, w, "tween.end").unwrap_or(1.0).clamp(0.0, 1.0));
                Shape::Window(a, b, slice_ease(w))
            }
        };
        tweens.insert(c, shape);
    }
    Some(Plan { transition: id, ms, curve: ease(id, "transition.ease"), tweens })
}

impl Plan {
    /// How far channel `c` has gone, 0 → 1, at transition progress `p`.
    pub fn shaped(&self, c: NodeId, p: f64) -> f64 {
        match self.tweens.get(&c) {
            Some(Shape::Window(a, b, e)) => e.at(if b > a { (p - a) / (b - a) } else if p >= *b { 1.0 } else { 0.0 }),
            Some(Shape::Fn(f)) => f.apply(&[Value::Number(p)]).ok().and_then(|v| v.as_f64()).unwrap_or(if p >= 1.0 { 1.0 } else { 0.0 }),
            None => self.curve.at(p),
        }
    }
}

/// One machine on one instance.
#[derive(Clone, Debug)]
struct Known {
    state: String,
    values: BTreeMap<NodeId, Value>,
    run: Option<Run>,
    /// Where it was last driven to (`machine.at`), and whether it was
    /// going down the states then.
    at: Option<f64>,
    down: bool,
}

#[derive(Clone, Debug)]
struct Run {
    plan: Plan,
    start: f64,
    from: BTreeMap<NodeId, Value>,
    to: BTreeMap<NodeId, Value>,
    /// The states it goes between.
    states: (String, String),
}

/// The player: what each instance's machines were last seen in, and what
/// is running.
#[derive(Clone, Default)]
pub struct Player {
    known: crate::work::Counted<BTreeMap<(NodeId, NodeId), Known>, { crate::work::MACHINES }>,
    /// Instances whose next state change snaps instead of playing: those
    /// an undo or redo set the state of.
    pub snap: std::collections::BTreeSet<NodeId>,
    /// A state pinned for editing on its main (session only).
    pub pinned: Option<Pinned>,
    /// How many edits made while a state was pinned changed the drawing
    /// itself (every state), not the state: the editor says so each time.
    pub shared: u64,
    /// What was running at the last advance, for views.
    pub running: Vec<Running>,
    /// The parts the state editor shows open inside a transition (their
    /// properties' rows); the others show one row each (session only).
    pub open: std::collections::BTreeSet<NodeId>,
    /// The instances visited every frame: a transition under way, or one
    /// reported running at their last visit (DS-2: an instance at rest is
    /// visited only when something it reads changes).
    moving: std::collections::BTreeSet<NodeId>,
    /// The instances whose state is keyed on the timeline: visited when the
    /// playhead moves.
    clocked: std::collections::BTreeSet<NodeId>,
    /// The playheads' epoch at the last advance (`Store::playhead_epoch`).
    last_clock: Option<u64>,
    /// What each instance (and a pinned state, under its main) last
    /// published: an advance publishes what changed.
    shown: BTreeMap<NodeId, BTreeMap<Leaf, Value>>,
}

/// What a running transition reports, for a probe or a view.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub entity: NodeId,
    pub transition: NodeId,
    pub progress: f64,
    /// The states it goes between.
    pub from: String,
    pub to: String,
}

impl Player {
    /// Visit the clocked instances at the next advance, whether or not the
    /// playhead moved: what they read of the timeline (a key's `t` or
    /// `span`, a clip's start) changed (council review of DS-2).
    pub(crate) fn reclock(&mut self) {
        self.last_clock = None;
    }

    /// Forget one deleted entity in O(1), returning any leaves it published
    /// so the caller withdraws them without forcing a full `machines` scan (`EN-8b`).
    pub(crate) fn forget(&mut self, entity: NodeId) -> Vec<Leaf> {
        self.moving.remove(&entity);
        self.clocked.remove(&entity);
        self.snap.remove(&entity);
        self.running.retain(|r| r.entity != entity);
        let keys: Vec<(NodeId, NodeId)> = self.known.range((entity, NodeId::from_raw(0))..).map(|(&k, _)| k).take_while(|(e, _)| *e == entity).collect();
        for k in keys {
            self.known.remove(&k);
        }
        self.shown.remove(&entity).into_iter().flat_map(|m| m.into_keys()).collect()
    }

    /// Advance to `now` (seconds on the host's clock). Answers the channel
    /// values to publish (only those away from rest), and what is running.
    /// `time` is each entity's time at `now` and whether its clock is
    /// paused (clocks.rs): a transition starts and plays on its entity's
    /// clock, so one on a paused clock holds part-way, and is not reported
    /// running, until its clock runs again.
    /// `epoch` changes whenever a playhead moves, and `clock` is the time a
    /// clip plays at (its page's playhead, `EN-20`). `told`: a text that is
    /// read says this state, over its clip.
    pub fn advance(&mut self, doc: Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, now: f64, epoch: u64, clock: &dyn Fn(NodeId) -> f64, told: &dyn Fn(Leaf) -> bool, time: &dyn Fn(NodeId, f64) -> (f64, bool), visit: Option<&std::collections::BTreeSet<NodeId>>) -> (BTreeMap<Leaf, Value>, Vec<Leaf>, Vec<Running>) {
        let snap = std::mem::take(&mut self.snap);
        let mut seen = std::collections::BTreeSet::new();
        let mut running = Vec::new();
        let entity_ty = crate::registry::TypeId::lookup("entity").expect("registered");
        // The instances to visit: every one (`visit` is `None`: the
        // structure changed), else those named, those moving, and the
        // clocked ones when the playhead moved.
        let clock_moved = self.last_clock != Some(epoch);
        self.last_clock = Some(epoch);
        let entities: Vec<NodeId> = match visit {
            None => doc.nodes_of_type(entity_ty).filter(|&e| doc.is_live(e)).collect(),
            Some(v) => {
                let mut set: std::collections::BTreeSet<NodeId> = v.iter().chain(&self.moving).copied().collect();
                if clock_moved {
                    set.extend(self.clocked.iter().copied());
                }
                set.into_iter().filter(|&e| doc.is_live(e) && doc.node(e).is_some_and(|n| n.ty == entity_ty)).collect()
            }
        };
        let full = visit.is_none();
        if full {
            self.clocked.clear();
        }
        for &e in &entities {
            self.clocked.remove(&e);
            let Some(def) = crate::expand::linked_definition(doc, e) else { continue };
            for (m, port) in machines(doc, def) {
                let Ok(path) = LeafPath::new(crate::facet::FacetKind::Args, &port) else { continue };
                let Some(state) = read(Leaf { node: e, path }).and_then(|v| v.as_str().map(str::to_owned)) else { continue };
                let mc = copy_of(doc, Some(e), m);
                // State keyed on the timeline (machines.md §4.2): the clock
                // drives the transition, so scrubbing shows it mid-way,
                // forwards and backwards.
                if !told(Leaf { node: e, path }) && let Some((values, run)) = clocked(doc, read, def, mc, Leaf { node: e, path }, clock) {
                    seen.insert((e, m));
                    self.clocked.insert(e);
                    if let Some(r) = run {
                        running.push(Running { entity: e, transition: r.0, progress: r.1, from: r.2.clone(), to: r.3.clone() });
                    }
                    self.known.insert((e, m), Known { state, values, run: None, at: None, down: false });
                    continue;
                }
                // Driven from outside (`machine.at`): a parent's transition
                // moves this machine through its own.
                if let Some(at) = read_num(read, mc, "machine.at").filter(|a| *a >= 0.0 && doc.facet(mc, crate::facet::FacetKind::Machine).is_some()) {
                    let before = self.known.get(&(e, m));
                    let down = match before.and_then(|k| k.at) {
                        Some(was) if at < was => true,
                        Some(was) if at > was => false,
                        _ => before.is_some_and(|k| k.down),
                    };
                    if let Some((values, nearest, moving)) = driven(doc, read, def, mc, at, down) {
                        seen.insert((e, m));
                        if let Some((t, p, from, to)) = moving {
                            running.push(Running { entity: e, transition: t, progress: p, from, to });
                        }
                        self.known.insert((e, m), Known { state: nearest, values, run: None, at: Some(at), down });
                        continue;
                    }
                }
                let Some(to) = pose(doc, read, def, mc, &state) else { continue };
                seen.insert((e, m));
                match self.known.get_mut(&(e, m)) {
                    None => {
                        self.known.insert((e, m), Known { state, values: to, run: None, at: None, down: false });
                    }
                    Some(k) if k.state != state => {
                        let from_state = std::mem::replace(&mut k.state, state.clone());
                        match plan(doc, read, def, mc, &from_state, &state).filter(|p| p.ms > 0.0 && !snap.contains(&e)) {
                            Some(plan) => k.run = Some(Run { plan, start: time(e, now).0, from: k.values.clone(), to, states: (from_state.clone(), state.clone()) }),
                            None => {
                                k.values = to;
                                k.run = None;
                            }
                        }
                    }
                    // The same state: a pose edited in the definition shows at
                    // once when nothing is running.
                    Some(k) if k.run.is_none() => k.values = to,
                    Some(_) => {}
                }
            }
        }
        // A machine no longer there: on a full visit, every one not seen;
        // otherwise those of the visited instances not seen.
        let gone: Vec<(NodeId, NodeId)> = if full {
            self.known.keys().copied().filter(|k| !seen.contains(k)).collect()
        } else {
            entities.iter().flat_map(|&e| self.known.range((e, NodeId::from_raw(0))..).map(|(k, _)| *k).take_while(move |k| k.0 == e).collect::<Vec<_>>()).filter(|k| !seen.contains(k)).collect()
        };
        for k in gone {
            self.known.remove(&k);
        }
        let value_path: LeafPath = "channel.value".parse().expect("declared leaf");
        let running_path: LeafPath = "machine.running".parse().expect("declared leaf");
        // What each visited instance publishes now: its channels away from
        // rest, and its machines with a transition under way.
        let mut outputs: BTreeMap<NodeId, BTreeMap<Leaf, Value>> = BTreeMap::new();
        self.moving.clear();
        for &e in &entities {
            let mut out = BTreeMap::new();
            let mut busy = std::collections::BTreeSet::new();
            let keys: Vec<(NodeId, NodeId)> = self.known.range((e, NodeId::from_raw(0))..).map(|(k, _)| *k).take_while(|k| k.0 == e).collect();
            for (e, m) in keys {
                let k = self.known.get_mut(&(e, m)).expect("listed");
                if k.run.is_some() {
                    busy.insert(copy_of(doc, Some(e), m));
                }
                if let Some(run) = &k.run {
                    let (t, held) = time(e, now);
                    let p = ((t - run.start) * 1000.0 / run.plan.ms).clamp(0.0, 1.0);
                    for (&c, to) in &run.to {
                        let from = run.from.get(&c).unwrap_or(to);
                        k.values.insert(c, mix(from, to, run.plan.shaped(c, p)));
                    }
                    if p >= 1.0 {
                        k.values = run.to.clone();
                        k.run = None;
                    } else if !held {
                        running.push(Running { entity: e, transition: run.plan.transition, progress: p, from: run.states.0.clone(), to: run.states.1.clone() });
                    }
                }
                if k.run.is_some() {
                    self.moving.insert(e);
                }
                for (&c, v) in &k.values {
                    if differs(v, &rest_of(doc, c))
                        && let Some(copy) = NodeId::expanded(e, c)
                    {
                        out.insert(Leaf { node: copy, path: value_path }, v.clone());
                    }
                }
            }
            // Only while moving, so a resting instance publishes nothing.
            for mc in busy {
                if doc.facet(mc, crate::facet::FacetKind::Machine).is_some() {
                    out.insert(Leaf { node: mc, path: running_path }, Value::Bool(true));
                }
            }
            outputs.insert(e, out);
        }
        // One reported running (a clocked or driven machine part way) is
        // visited again next frame, as one with a transition is.
        self.moving.extend(running.iter().map(|r| r.entity));
        // A pinned state shows on its main, which reads the definition's own
        // channels: under the main's key, every frame while pinned.
        if let Some(pin) = &self.pinned {
            let mut out = BTreeMap::new();
            if let Some(p) = pinned_pose(doc, read, pin) {
                for (c, v) in p {
                    if differs(&v, &rest_of(doc, c)) {
                        out.insert(Leaf { node: c, path: value_path }, v);
                    }
                }
            }
            outputs.insert(pin.machine, out);
        }
        let pinned_key = self.pinned.as_ref().map(|p| p.machine);
        // What changed against what was shown: set the new, withdraw the
        // gone. On a full visit, an instance gone withdraws all it showed.
        let mut set = BTreeMap::new();
        let mut unset = Vec::new();
        if full {
            let stale: Vec<NodeId> = self.shown.keys().copied().filter(|k| !outputs.contains_key(k) && Some(*k) != pinned_key).collect();
            for k in stale {
                unset.extend(self.shown.remove(&k).into_iter().flat_map(|m| m.into_keys()));
            }
        }
        // A pin let go withdraws what it showed.
        let unpinned: Vec<NodeId> = self.shown.keys().copied().filter(|k| !outputs.contains_key(k) && Some(*k) != pinned_key && doc.node(*k).is_some_and(|n| n.ty != entity_ty)).collect();
        for k in unpinned {
            unset.extend(self.shown.remove(&k).into_iter().flat_map(|m| m.into_keys()));
        }
        for (k, now_out) in outputs {
            let was = self.shown.remove(&k).unwrap_or_default();
            for l in was.keys() {
                if !now_out.contains_key(l) {
                    unset.push(*l);
                }
            }
            for (l, v) in &now_out {
                if was.get(l) != Some(v) {
                    set.insert(*l, v.clone());
                }
            }
            if !now_out.is_empty() {
                self.shown.insert(k, now_out);
            }
        }
        // A leaf set by one key and withdrawn by another (a pin and its
        // instance) is set.
        unset.retain(|l| !set.contains_key(l));
        self.running = running.clone();
        (set, unset, running)
    }
}

/// A machine driven to position `at` along its states in order: the
/// channels' values, the nearest state, and the transition it is part way
/// through. Between states `i` and `i + 1` it shows their transition at the
/// fraction, the one going down when `down` (so a child disappears by its
/// own disappear), and eases plainly where there is none. A pure function
/// of `at`: a parent keyed on the clock scrubs its children with it.
#[allow(clippy::type_complexity)]
fn driven(doc: Tree<'_>, read: Read, def: NodeId, machine: NodeId, at: f64, down: bool) -> Option<(BTreeMap<NodeId, Value>, String, Option<(NodeId, f64, String, String)>)> {
    let states = state_names(doc, machine);
    let last = states.len().checked_sub(1)?;
    let at = at.min(last as f64);
    let nearest = states[at.round() as usize].clone();
    let i = (at.floor() as usize).min(last.saturating_sub(1));
    let f = at - i as f64;
    if last == 0 || f <= 0.0 {
        return Some((pose(doc, read, def, machine, &states[i])?, nearest, None));
    }
    let (lo, hi) = (pose(doc, read, def, machine, &states[i])?, pose(doc, read, def, machine, &states[i + 1])?);
    if f >= 1.0 {
        return Some((hi, nearest, None));
    }
    // Going down, from the upper state to the lower at 1 - f.
    let (from, to, from_name, to_name, p) = if down { (&hi, &lo, &states[i + 1], &states[i], 1.0 - f) } else { (&lo, &hi, &states[i], &states[i + 1], f) };
    let plan = plan(doc, read, def, machine, from_name, to_name);
    let values = to
        .iter()
        .map(|(&c, b)| {
            let a = from.get(&c).unwrap_or(b);
            (c, mix(a, b, plan.as_ref().map_or(p, |pl| pl.shaped(c, p))))
        })
        .collect();
    Some((values, nearest, plan.map(|pl| (pl.transition, p, from_name.clone(), to_name.clone()))))
}

/// A machine whose state is keyed on the timeline, at its clip's time
/// (`clock`, by clip: its page's playhead):
/// the channels' values, and the transition running and its progress. The
/// transition a key selects runs from the key's time for its length (or
/// the key's `span`, one occurrence retimed), from the previous state's
/// pose, so any time gives the same picture. `None` when no clip drives
/// the state, or the playhead is before its first key.
fn clocked(doc: Tree<'_>, read: Read, def: NodeId, machine: NodeId, state: Leaf, clock: &dyn Fn(NodeId) -> f64) -> Option<(BTreeMap<NodeId, Value>, Option<(NodeId, f64, String, String)>)> {
    let (clip, offset) = crate::timeline_view::clip_of(doc, state)?;
    let keys = crate::time::keys(doc, clip);
    let u = clock(clip) - crate::time::start(doc, clip) - offset;
    let i = keys.iter().rposition(|k| k.t <= u + 1e-9)?;
    let word = |v: &Value| v.as_str().map(str::to_owned);
    let to_state = word(&keys[i].value)?;
    let from_state = if i > 0 { word(&keys[i - 1].value) } else { doc.leaf(state.node, state.path).and_then(|s| s.constant()).and_then(word) };
    let to = pose(doc, read, def, machine, &to_state)?;
    let Some(from_state) = from_state.filter(|f| *f != to_state) else { return Some((to, None)) };
    let Some(plan) = plan(doc, read, def, machine, &from_state, &to_state).filter(|p| p.ms > 0.0) else { return Some((to, None)) };
    let span = doc.get::<crate::facet::Key>(keys[i].id).and_then(|k| number(&k.span)).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(plan.ms / 1000.0);
    let p = ((u - keys[i].t) / span).clamp(0.0, 1.0);
    if p >= 1.0 {
        return Some((to, None));
    }
    let from = pose(doc, read, def, machine, &from_state)?;
    let values = to.iter().map(|(&c, b)| {
        let a = from.get(&c).unwrap_or(b);
        (c, mix(a, b, plan.shaped(c, p)))
    }).collect();
    Some((values, Some((plan.transition, p, from_state, to_state))))
}

// ── Authoring by hand (machines.md §9 Q8) ──────────────────────────────

pub(crate) fn order_after_last(doc: Tree<'_>, parent: NodeId) -> crate::order::OrderKey {
    doc.children(parent).iter().filter(|c| !c.is_expanded()).filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max().map_or_else(crate::order::OrderKey::first, |o| crate::order::OrderKey::after(&o))
}

pub(crate) fn named(t: &str) -> crate::facet::Facet {
    use crate::facet::LeafStruct;
    let mut n = Name::default();
    n.text = crate::value::Slot::Const(Value::Str(t.into()));
    n.wrap()
}

pub(crate) fn ty(n: &str) -> crate::registry::TypeId {
    crate::registry::TypeId::lookup(n).expect("registered")
}

/// Ids after the document's and any the ops create.
fn fresh(doc: Tree<'_>, ops: &[crate::op::Op]) -> NodeId {
    let mut next = doc.next_id();
    for op in ops {
        if let crate::op::Op::Create { id, .. } = op
            && !id.is_session()
            && !id.is_expanded()
            && *id >= next
        {
            next = id.offset(1);
        }
    }
    next
}

/// A machine's states' names, in order.
pub fn state_names(doc: Tree<'_>, machine: NodeId) -> Vec<String> {
    children(doc, machine, "state").into_iter().filter_map(|s| name_of(doc, s)).collect()
}

/// The `in` port a machine follows, on its definition.
fn state_port(doc: Tree<'_>, def: NodeId, machine: NodeId) -> Option<NodeId> {
    let port = name_of(doc, machine)?;
    children(doc, def, "port_spec").into_iter().find(|&p| name_of(doc, p).as_deref() == Some(port.as_str()))
}

/// The state port's type, the machine's states as a choice.
fn choice_of(names: &[String]) -> String {
    format!("choice({})", names.join("|"))
}

/// "Add state" on a main: the first makes the machine, following a new
/// input `state` whose type is the choice of its states, with "default"
/// and "state_2" and one transition between any two (300 ms, Easy Ease);
/// each later one adds a state. Answers the ops and the new state's name.
pub fn add_state_ops(doc: Tree<'_>, def: NodeId) -> Result<(Vec<crate::op::Op>, String), String> {
    add_named_state_ops(doc, def, None, None)
}

/// A state's name as typed: spaces become `_`; letters, digits, - and _.
pub(crate) fn state_name(name: &str) -> Result<String, String> {
    let name = name.trim().replace(' ', "_");
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return Err("a state's name is letters, digits, - and _".into());
    }
    Ok(name)
}

/// "Add state", named: `name` for the new state, and for the first,
/// `first` for the state the component's look becomes.
pub fn add_named_state_ops(doc: Tree<'_>, def: NodeId, first: Option<&str>, name: Option<&str>) -> Result<(Vec<crate::op::Op>, String), String> {
    use crate::facet::{LeafStruct, Transition};
    use crate::op::Op;
    use crate::value::Slot;
    if doc.live(def).map(|n| n.ty.name()) != Some("definition") {
        return Err(format!("{def} is not a definition"));
    }
    let mut ops = Vec::new();
    let mut next = fresh(doc, &[]);
    let mut take = || {
        let id = next;
        next = next.offset(1);
        id
    };
    let text = |t: &str| Slot::Const(Value::Str(t.into()));
    match machines(doc, def).first() {
        None => {
            let names = vec![first.map(state_name).transpose()?.unwrap_or_else(|| "default".into()), name.map(state_name).transpose()?.unwrap_or_else(|| "state_2".into())];
            if names[0] == names[1] {
                return Err("two states need two names".into());
            }
            let port_name = if children(doc, def, "port_spec").iter().any(|&s| name_of(doc, s).as_deref() == Some("state")) { "state_".to_owned() + &machines(doc, def).len().to_string() } else { "state".to_owned() };
            let (made, machine) = new_machine_ops(doc, def, &port_name, &names, &mut take);
            ops.extend(made);
            let k = (0..names.len()).fold(crate::order::OrderKey::first(), |k, _| crate::order::OrderKey::after(&k));
            let mut t = Transition::default();
            t.ms = Slot::Const(Value::Number(300.0));
            ops.push(Op::Create { id: take(), ty: ty("transition"), parent: Some(machine), order: k, facets: vec![named("change"), t.wrap()] });
            // Existing instances get the argument (op.rs's catch-up).
            Ok((ops, names[1].clone()))
        }
        Some(&(machine, _)) => {
            let mut names = state_names(doc, machine);
            let name = match name.map(state_name).transpose()? {
                Some(n) if names.contains(&n) => return Err(format!("there is already a state {n:?}")),
                Some(n) => n,
                None => {
                    let mut i = names.len() + 1;
                    while names.contains(&format!("state_{i}")) {
                        i += 1;
                    }
                    format!("state_{i}")
                }
            };
            let order = children(doc, machine, "state").into_iter().filter_map(|s| doc.live(s)).map(|n| n.order.clone()).max().map_or_else(crate::order::OrderKey::first, |o| crate::order::OrderKey::after(&o));
            ops.push(Op::Create { id: take(), ty: ty("state"), parent: Some(machine), order, facets: vec![named(&name)] });
            names.push(name.clone());
            if let Some(spec) = state_port(doc, def, machine) {
                ops.push(Op::Set { id: spec, path: "port.datatype".parse().expect("declared"), slot: text(&choice_of(&names)) });
            }
            Ok((ops, name))
        }
    }
}

/// A new machine on `def`, following a new input `port` whose type is the
/// choice of `names` and whose default is the first, with those states
/// (no transitions): the ops and the machine. Ids come from `take`, in
/// order.
pub fn new_machine_ops(doc: Tree<'_>, def: NodeId, port: &str, names: &[String], take: &mut dyn FnMut() -> NodeId) -> (Vec<crate::op::Op>, NodeId) {
    use crate::facet::{LeafStruct, Port};
    use crate::op::Op;
    use crate::value::Slot;
    let text = |t: &str| Slot::Const(Value::Str(t.into()));
    let (spec, machine) = (take(), take());
    let mut p = Port::default();
    p.kind = text("value");
    p.dir = Slot::Const(Value::Enum("in".into()));
    p.signal = Slot::Const(Value::Enum(names[0].clone()));
    p.datatype = text(&choice_of(names));
    p.show = Slot::Const(Value::Enum("settings".into()));
    p.group = text("States");
    let order = order_after_last(doc, def);
    let mut ops = vec![Op::Create { id: spec, ty: ty("port_spec"), parent: Some(def), order: order.clone(), facets: vec![named(port), p.wrap()] }];
    ops.push(Op::Create { id: machine, ty: ty("machine"), parent: Some(def), order: crate::order::OrderKey::after(&order), facets: vec![named(port)] });
    let mut k = crate::order::OrderKey::first();
    for n in names {
        ops.push(Op::Create { id: take(), ty: ty("state"), parent: Some(machine), order: k.clone(), facets: vec![named(n)] });
        k = crate::order::OrderKey::after(&k);
    }
    (ops, machine)
}

/// Rename a state, and what names it: the port's choice, its default,
/// transitions' `from`/`to`.
pub fn rename_state_ops(doc: Tree<'_>, state: NodeId, name: &str) -> Result<Vec<crate::op::Op>, String> {
    use crate::op::Op;
    use crate::value::Slot;
    let name = state_name(name)?;
    let old = name_of(doc, state).ok_or("not a state")?;
    let machine = doc.live(state).and_then(|n| n.parent).ok_or("a state belongs to a machine")?;
    let def = doc.live(machine).and_then(|n| n.parent).ok_or("a machine belongs to a definition")?;
    let mut names = state_names(doc, machine);
    if names.contains(&name) {
        return Err(format!("there is already a state {name:?}"));
    }
    for n in names.iter_mut().filter(|n| **n == old) {
        *n = name.clone();
    }
    let text = |t: &str| Slot::Const(Value::Str(t.into()));
    let mut ops = vec![Op::Set { id: state, path: "name.text".parse().expect("declared"), slot: text(&name) }];
    if let Some(spec) = state_port(doc, def, machine) {
        ops.push(Op::Set { id: spec, path: "port.datatype".parse().expect("declared"), slot: text(&choice_of(&names)) });
        if doc.get::<crate::facet::Port>(spec).and_then(|p| p.signal.constant()).and_then(|v| v.as_str()) == Some(old.as_str()) {
            ops.push(Op::Set { id: spec, path: "port.signal".parse().expect("declared"), slot: Slot::Const(Value::Enum(name.clone())) });
        }
    }
    for t in children(doc, machine, "transition") {
        for end in ["from", "to"] {
            let p: LeafPath = format!("transition.{end}").parse().expect("declared");
            if doc.leaf(t, p).and_then(|s| s.constant()).and_then(|v| v.as_str()) == Some(old.as_str()) {
                ops.push(Op::Set { id: t, path: p, slot: text(&name) });
            }
        }
    }
    for p in patches(doc, machine).into_iter().filter(|p| p.region != Region::All && p.region.contains(&old)) {
        ops.push(region_op(p.id, &p.region.renamed(&old, &name)));
    }
    Ok(ops)
}

/// Set a patch's states.
fn region_op(patch: NodeId, region: &Region) -> crate::op::Op {
    crate::op::Op::Set { id: patch, path: "patch.states".parse().expect("declared"), slot: crate::value::Slot::Const(Value::Str(region.print())) }
}

/// Delete a state, and what names it: transitions from or to it go, the
/// port's choice loses it, and a default that was it becomes the first
/// state left. A machine keeps at least one state.
pub fn delete_state_ops(doc: Tree<'_>, state: NodeId) -> Result<Vec<crate::op::Op>, String> {
    use crate::op::Op;
    use crate::value::Slot;
    let name = name_of(doc, state).ok_or("not a state")?;
    let machine = doc.live(state).and_then(|n| n.parent).ok_or("a state belongs to a machine")?;
    let def = doc.live(machine).and_then(|n| n.parent).ok_or("a machine belongs to a definition")?;
    let names: Vec<String> = state_names(doc, machine).into_iter().filter(|n| *n != name).collect();
    let Some(first) = names.first().cloned() else { return Err("a machine keeps at least one state".into()) };
    let mut ops = vec![Op::Delete { id: state }];
    // Patches stop naming it; one that named only it goes.
    for p in patches(doc, machine).into_iter().filter(|p| p.region != Region::All && p.region.contains(&name)) {
        let rest = p.region.without(&name, &names);
        ops.push(if rest.is_empty() { Op::Delete { id: p.id } } else { region_op(p.id, &rest) });
    }
    for t in children(doc, machine, "transition") {
        let ends = ["from", "to"].map(|e| doc.leaf(t, format!("transition.{e}").parse().expect("declared")).and_then(|s| s.constant()).and_then(|v| v.as_str()).map(str::to_owned));
        if ends.iter().any(|e| e.as_deref() == Some(name.as_str())) {
            ops.push(Op::Delete { id: t });
        }
    }
    if let Some(spec) = state_port(doc, def, machine) {
        ops.push(Op::Set { id: spec, path: "port.datatype".parse().expect("declared"), slot: Slot::Const(Value::Str(choice_of(&names))) });
        if doc.get::<crate::facet::Port>(spec).and_then(|p| p.signal.constant()).and_then(|v| v.as_str()) == Some(name.as_str()) {
            ops.push(Op::Set { id: spec, path: "port.signal".parse().expect("declared"), slot: Slot::Const(Value::Enum(first)) });
        }
    }
    Ok(ops)
}

/// Make a state the machine's default: the state port's value where
/// nothing sets it (new instances start in it).
pub fn set_default_state_ops(doc: Tree<'_>, state: NodeId) -> Result<Vec<crate::op::Op>, String> {
    let name = name_of(doc, state).ok_or("not a state")?;
    let machine = doc.live(state).and_then(|n| n.parent).ok_or("a state belongs to a machine")?;
    let def = doc.live(machine).and_then(|n| n.parent).ok_or("a machine belongs to a definition")?;
    let spec = state_port(doc, def, machine).ok_or("the machine follows no port")?;
    Ok(vec![crate::op::Op::Set { id: spec, path: "port.signal".parse().expect("declared"), slot: crate::value::Slot::Const(Value::Enum(name)) }])
}

/// A state pinned for editing on a main (session only): the main shows its
/// pose, and number edits to the component's parts record into it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pinned {
    pub def: NodeId,
    pub machine: NodeId,
    pub state: String,
    /// A transition scrubbed by hand in the machine panel (machines.md §6,
    /// "Clicking a transition"): from, to, and its progress 0..1. The main
    /// shows that moment instead of the state's pose.
    pub scrub: Option<(String, String, f64)>,
}

impl Pinned {
    pub fn state(def: NodeId, machine: NodeId, state: impl Into<String>) -> Pinned {
        Pinned { def, machine, state: state.into(), scrub: None }
    }
}

/// What a pin shows on its main: the state's pose, or a scrubbed
/// transition's moment.
fn pinned_pose(doc: Tree<'_>, read: Read, pin: &Pinned) -> Option<BTreeMap<NodeId, Value>> {
    let Some((from, to, p)) = &pin.scrub else { return pose(doc, read, pin.def, pin.machine, &pin.state) };
    let (a, b) = (pose(doc, read, pin.def, pin.machine, from)?, pose(doc, read, pin.def, pin.machine, to)?);
    let plan = plan(doc, read, pin.def, pin.machine, from, to);
    let p = p.clamp(0.0, 1.0);
    Some(b.iter().map(|(&c, y)| {
        let x = a.get(&c).unwrap_or(y);
        let k = plan.as_ref().map_or(if p >= 1.0 { 1.0 } else { 0.0 }, |pl| pl.shaped(c, p));
        (c, mix(x, y, k))
    }).collect())
}

/// The transition a keyed state is in at its clip's time (`clock`, by
/// clip), and its progress (for the timeline's state lanes); `None` at rest.
pub fn progress_at(doc: Tree<'_>, read: Read, def: NodeId, machine: NodeId, state: Leaf, clock: &dyn Fn(NodeId) -> f64) -> Option<(NodeId, f64, String, String)> {
    clocked(doc, read, def, machine, state, clock)?.1
}

/// Is the machine a chain or a loop (each state has at most one explicit
/// way in and one way out)? Then the panel draws it as a strip; otherwise
/// as a graph (machines.md §6).
pub fn is_strip(doc: Tree<'_>, read: Read, machine: NodeId) -> bool {
    let mut ins: BTreeMap<String, usize> = BTreeMap::new();
    let mut outs: BTreeMap<String, usize> = BTreeMap::new();
    for t in children(doc, machine, "transition") {
        let (f, g) = (read_text(read, t, "transition.from").unwrap_or_else(|| "*".into()), read_text(read, t, "transition.to").unwrap_or_else(|| "*".into()));
        if f != "*" && g != "*" {
            *outs.entry(f).or_default() += 1;
            *ins.entry(g).or_default() += 1;
        }
    }
    ins.values().chain(outs.values()).all(|&n| n <= 1)
}

/// The states in strip order (machines.md §6): along the explicit
/// transitions when they make a chain or a loop (from the chain's start, or
/// the first state for a loop), the rest after in the machine's order; and
/// whether the last runs back to the first (a loop).
pub fn strip_order(doc: Tree<'_>, read: Read, machine: NodeId) -> (Vec<String>, bool) {
    let names = state_names(doc, machine);
    let mut next: BTreeMap<String, String> = BTreeMap::new();
    for t in children(doc, machine, "transition") {
        let (f, g) = (read_text(read, t, "transition.from").unwrap_or_else(|| "*".into()), read_text(read, t, "transition.to").unwrap_or_else(|| "*".into()));
        if f != "*" && g != "*" && names.contains(&f) && names.contains(&g) {
            next.entry(f).or_insert(g);
        }
    }
    let mut out: Vec<String> = Vec::new();
    let mut looped = false;
    // Chains first, each from a state nothing explicit leads into.
    let starts: Vec<String> = names.iter().filter(|n| next.contains_key(*n) && !next.values().any(|v| v == *n)).cloned().collect();
    let firsts = if starts.is_empty() { names.iter().filter(|n| next.contains_key(*n)).take(1).cloned().collect() } else { starts };
    for s in firsts {
        let mut at = s;
        while !out.contains(&at) {
            out.push(at.clone());
            match next.get(&at) {
                Some(n) => {
                    if out.first() == Some(n) {
                        looped = true;
                    }
                    at = n.clone();
                }
                None => break,
            }
        }
    }
    for n in names {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    (out, looped)
}

/// Give one pair of states its own transition (machines.md §6): a
/// `from → to` transition after the machine's others, with the length and
/// easing of the one the pair used, and copies of its tweens. Answers the
/// ops and the new transition.
pub fn add_transition_ops(doc: Tree<'_>, read: Read, def: NodeId, machine: NodeId, from: &str, to: &str) -> Result<(Vec<crate::op::Op>, NodeId), String> {
    use crate::facet::{LeafStruct, Transition, Tween};
    use crate::op::Op;
    use crate::value::Slot;
    let names = state_names(doc, machine);
    for s in [from, to] {
        if !names.iter().any(|n| n == s) {
            return Err(format!("{s:?} is not a state of this machine"));
        }
    }
    if from == to {
        return Err("a transition goes between two different states".into());
    }
    let was = plan(doc, read, def, machine, from, to);
    if let Some(p) = &was
        && read_text(read, p.transition, "transition.from").as_deref() == Some(from)
        && read_text(read, p.transition, "transition.to").as_deref() == Some(to)
    {
        return Err(format!("{from} → {to} has its own transition already"));
    }
    let mut next = fresh(doc, &[]);
    let id = next;
    next = next.offset(1);
    let text = |t: &str| Slot::Const(Value::Str(t.into()));
    let mut t = Transition::default();
    t.from = text(from);
    t.to = text(to);
    if let Some(p) = &was {
        t.ms = Slot::Const(Value::Number(p.ms));
        if let Some(e) = doc.leaf(p.transition, "transition.ease".parse().expect("declared")) {
            t.ease = e.clone();
        }
    }
    let mut ops = vec![Op::Create { id, ty: ty("transition"), parent: Some(machine), order: order_after_last(doc, machine), facets: vec![named(&format!("{from} to {to}")), t.wrap()] }];
    if let Some(p) = &was {
        let mut order = crate::order::OrderKey::first();
        for w in children(doc, p.transition, "tween") {
            let Some(f) = doc.get::<Tween>(w) else { continue };
            ops.push(Op::Create { id: next, ty: ty("tween"), parent: Some(id), order: order.clone(), facets: vec![f.clone().wrap()] });
            next = next.offset(1);
            order = crate::order::OrderKey::after(&order);
        }
    }
    Ok((ops, id))
}

/// Give a channel its own slice of a transition: a tween over all of it,
/// with the transition's easing, which the panel's bar then narrows.
pub fn add_tween_ops(doc: Tree<'_>, transition: NodeId, channel: &str) -> Result<(Vec<crate::op::Op>, NodeId), String> {
    use crate::facet::{LeafStruct, Tween};
    use crate::op::Op;
    use crate::value::Slot;
    if ty_of(doc, transition) != Some("transition") {
        return Err(format!("{transition} is not a transition"));
    }
    if children(doc, transition, "tween").iter().any(|&w| doc.get::<Tween>(w).and_then(|t| t.channel.constant()).and_then(|v| v.as_str()) == Some(channel)) {
        return Err(format!("{channel} has a tween here already"));
    }
    let id = fresh(doc, &[]);
    let mut w = Tween::default();
    w.channel = Slot::Const(Value::Str(channel.into()));
    Ok((vec![Op::Create { id, ty: ty("tween"), parent: Some(transition), order: order_after_last(doc, transition), facets: vec![w.wrap()] }], id))
}

/// Record edits while a state is pinned (machines.md §6, "Editing a part
/// while pinned"): a number set on a part of the component's picture
/// becomes that state's pose. A leaf already bound to a channel sets the
/// channel's value in the state; any other gets a new channel, resting at
/// the leaf's value now (what every other state keeps), the leaf bound to
/// it. Other ops pass through.
pub fn record(doc: Tree<'_>, pin: &Pinned, ops: Vec<crate::op::Op>) -> Result<Vec<crate::op::Op>, String> {
    use crate::expr::Expr;
    use crate::facet::{Channel, FacetKind, LeafStruct};
    use crate::op::Op;
    use crate::value::Slot;
    let Some(template) = children(doc, pin.def, "template").first().copied() else { return Ok(ops) };
    // A previewed transition shows a moment between two states, not one:
    // an edit to the component's parts then belongs to neither, so it is
    // refused (the editor says to pick a state).
    if let Some((from, to, _)) = &pin.scrub {
        let touches = |id: &NodeId| !id.is_expanded() && doc.is_ancestor(template, *id);
        if ops.iter().any(|op| match op {
            Op::Set { id, .. } | Op::AddFacet { id, .. } | Op::RemoveFacet { id, .. } | Op::Delete { id } | Op::Reparent { id, .. } | Op::Reorder { id, .. } => touches(id),
            Op::Create { parent: Some(p), .. } => touches(p) || *p == template,
            _ => false,
        }) {
            return Err(format!("Previewing {from} → {to}: pick {from} or {to} to edit it"));
        }
        return Ok(ops);
    }
    if !state_names(doc, pin.machine).contains(&pin.state) {
        return Ok(ops);
    }
    let channels: Vec<(NodeId, String, Value)> = channels(doc, pin.def);
    // The pinned state's values recorded: (channel, value).
    let mut pose: Vec<(String, Value)> = Vec::new();
    let mut next = fresh(doc, &ops);
    let mut order = order_after_last(doc, pin.def);
    let mut made: Vec<String> = Vec::new();
    let mut out = Vec::new();
    let part_of = |id: NodeId| !id.is_expanded() && doc.is_ancestor(template, id);
    // A leaf's channel, if its binding is one: `#ch.channel.value`.
    let bound_channel = |slot: Option<&Slot>| match slot.and_then(|s| s.expr()) {
        Some(Expr::Ref(l)) => channels.iter().find(|(c, ..)| *c == l.node).map(|(_, n, _)| n.clone()),
        _ => None,
    };
    let mut record_one = |id: NodeId, path: LeafPath, v: Value, current: Option<Value>, out: &mut Vec<Op>, pose: &mut Vec<(String, Value)>| -> Slot {
        if let Some(name) = bound_channel(doc.leaf(id, path)) {
            pose.push((name, v));
            return doc.leaf(id, path).cloned().expect("bound");
        }
        let base = format!("{}_{}", name_of(doc, id).unwrap_or_else(|| doc.live(id).map_or("part", |n| n.ty.name()).to_owned()), path.field).replace(' ', "_");
        let mut name = base.clone();
        let mut k = 2;
        while channels.iter().any(|(_, n, _)| *n == name) || made.contains(&name) {
            name = format!("{base}_{k}");
            k += 1;
        }
        made.push(name.clone());
        let ch = next;
        next = next.offset(1);
        let mut c = Channel::default();
        c.value = Slot::Const(current.unwrap_or_else(|| v.clone()));
        out.push(Op::Create { id: ch, ty: ty("channel"), parent: Some(pin.def), order: order.clone(), facets: vec![named(&name), c.wrap()] });
        order = crate::order::OrderKey::after(&order);
        pose.push((name, v));
        Slot::bound(Expr::Ref(Leaf { node: ch, path: "channel.value".parse().expect("declared") }))
    };
    let rest: LeafPath = "channel.value".parse().expect("declared");
    for op in ops {
        match op {
            // A part already bound to a channel: an edit to it inverts the
            // binding and lands on the channel's rest value, which every state
            // that does not set the channel shows. It is the pinned state's.
            Op::Set { id, path, slot: Slot::Const(v) } if path == rest && channels.iter().any(|(c, ..)| *c == id) => {
                let name = channels.iter().find(|(c, ..)| *c == id).map(|(_, n, _)| n.clone()).expect("found");
                pose.push((name, v));
            }
            Op::Set { id, path, slot: Slot::Const(v) } if part_of(id) && path.facet != FacetKind::Name && recordable(path, &v) => {
                let current = doc.leaf(id, path).and_then(|s| s.constant()).cloned().or_else(|| path.facet.default_facet().get(path.field).and_then(|s| s.constant()).cloned());
                let slot = record_one(id, path, v, current, &mut out, &mut pose);
                out.push(Op::Set { id, path, slot });
            }
            Op::AddFacet { id, mut facet } if part_of(id) => {
                let default = facet.kind().default_facet();
                for field in facet.field_names() {
                    let path = LeafPath::new(facet.kind(), field).expect("declared");
                    let (Some(v), d) = (facet.get(field).and_then(|s| s.constant()).cloned(), default.get(field).and_then(|s| s.constant()).cloned()) else { continue };
                    if !recordable(path, &v) || Some(&v) == d.as_ref() {
                        continue;
                    }
                    let slot = record_one(id, path, v, d, &mut out, &mut pose);
                    let _ = facet.set(field, slot);
                }
                out.push(Op::AddFacet { id, facet });
            }
            op => out.push(op),
        }
    }
    // Each value goes to the patch that gives the channel its value here
    // (an edit to a shared value changes every state sharing it, patches.md
    // §3.4), else to the state's own patch.
    let next = fresh(doc, &out);
    out.extend(write_ops(doc, pin.machine, &pin.state, pose, true, next));
    Ok(out)
}

/// Write channel values for `state`: each into the patch that gives it its
/// value there when `shared`, else (and for one no patch sets) into the
/// state's own patch, made as `fresh` if it has none.
fn write_ops(doc: Tree<'_>, machine: NodeId, state: &str, values: Vec<(String, Value)>, shared: bool, fresh: NodeId) -> Vec<crate::op::Op> {
    use crate::facet::LeafStruct;
    use crate::op::Op;
    use crate::value::Slot;
    let names = state_names(doc, machine);
    let ps = patches(doc, machine);
    let only = Region::only(state);
    let own = ps.iter().find(|p| p.region.same(&only, &names)).map(|p| p.id);
    let mut by: BTreeMap<NodeId, Args> = BTreeMap::new();
    for (name, v) in values {
        let to = shared.then(|| variation::winner(&ps, &names, state, &name).map(|p| p.id)).flatten().or(own).unwrap_or(fresh);
        by.entry(to).or_insert_with(|| doc.get::<Args>(to).cloned().unwrap_or_default()).insert(&name, Slot::Const(v));
    }
    by.into_iter()
        .map(|(p, args)| {
            if doc.is_live(p) {
                return Op::AddFacet { id: p, facet: args.wrap() };
            }
            let mut f = crate::facet::Patch::default();
            f.states = Slot::Const(Value::Str(only.print()));
            Op::Create { id: p, ty: ty("patch"), parent: Some(machine), order: order_after_last(doc, machine), facets: vec![f.wrap(), args.wrap()] }
        })
        .collect()
}

/// Whether `ops`, made while `pin` is pinned, change the component's
/// drawing for every state: a part made, deleted or moved in the tree, or
/// a value no state can hold (a path's points, a font). Names are not
/// looks, and a previewed transition refuses such edits.
pub fn shared_edit(doc: Tree<'_>, pin: &Pinned, ops: &[crate::op::Op]) -> bool {
    use crate::facet::FacetKind;
    use crate::op::Op;
    use crate::value::Slot;
    if pin.scrub.is_some() {
        return false;
    }
    let Some(template) = children(doc, pin.def, "template").first().copied() else { return false };
    let part = |id: &NodeId| !id.is_expanded() && doc.is_ancestor(template, *id);
    ops.iter().any(|op| match op {
        Op::Set { id, path, slot } => part(id) && path.facet != FacetKind::Name && !matches!(slot, Slot::Const(v) if recordable(*path, v)),
        Op::RemoveFacet { id, .. } | Op::Delete { id } | Op::Reparent { id, .. } => part(id),
        Op::Create { parent: Some(p), .. } => part(p) || *p == template,
        _ => false,
    })
}

// ── The state editor's edits (machines.md §6, "Timing") ───────────────

/// One channel's slice in a pair edit: what to set; `None` keeps it (or,
/// for a new slice, starts it at the whole transition with its easing).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slice {
    pub channel: String,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub ease: Option<String>,
}

/// An edit to one pair's timing: its length, easing and name, slices to
/// set, and channels to give back to the transition's own curve.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairEdit {
    pub ms: Option<f64>,
    pub ease: Option<String>,
    pub name: Option<String>,
    pub slices: Vec<Slice>,
    pub follow: Vec<String>,
    /// Drop every slice not in `slices` (a timing copied whole).
    pub only: bool,
}

/// The transition a pair has of its own, if it has one.
pub fn own_transition(doc: Tree<'_>, read: Read, def: NodeId, machine: NodeId, from: &str, to: &str) -> Option<NodeId> {
    let p = plan(doc, read, def, machine, from, to)?;
    (read_text(read, p.transition, "transition.from").as_deref() == Some(from) && read_text(read, p.transition, "transition.to").as_deref() == Some(to)).then_some(p.transition)
}

/// Edit one pair's timing. A pair that uses the default timing gets its
/// own first, a copy of the default with the edit applied, in the same
/// transaction (copy on write: editing one transition never changes
/// another). Answers the ops and the pair's transition.
pub fn edit_pair_ops(doc: Tree<'_>, read: Read, def: NodeId, machine: NodeId, from: &str, to: &str, edit: &PairEdit) -> Result<(Vec<crate::op::Op>, NodeId), String> {
    use crate::facet::{LeafStruct, Transition, Tween};
    use crate::op::Op;
    use crate::value::Slot;
    let num = |v: f64| Slot::Const(Value::Number(v));
    let text = |t: &str| Slot::Const(Value::Str(t.into()));
    if let Some(e) = &edit.ease {
        curve(e).map_err(|_| format!("{e:?} is not an easing"))?;
    }
    for s in &edit.slices {
        if let Some(e) = s.ease.as_deref().filter(|e| !e.is_empty()) {
            curve(e).map_err(|_| format!("{e:?} is not an easing"))?;
        }
    }
    let clamp = |v: f64| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let apply = |w: &mut Tween, s: &Slice| {
        if let Some(a) = s.start {
            w.start = num(clamp(a));
        }
        if let Some(b) = s.end {
            w.end = num(clamp(b));
        }
        if let Some(e) = &s.ease {
            w.ease = text(e);
        }
    };
    let tween_channel = |w: &Tween| w.channel.constant().and_then(|v| v.as_str()).map(str::to_owned);
    if let Some(t) = own_transition(doc, read, def, machine, from, to) {
        let mut ops = Vec::new();
        if let Some(ms) = edit.ms {
            ops.push(Op::Set { id: t, path: "transition.ms".parse().expect("declared"), slot: num(ms.max(0.0)) });
        }
        if let Some(e) = &edit.ease {
            ops.push(Op::Set { id: t, path: "transition.ease".parse().expect("declared"), slot: text(e) });
        }
        if let Some(n) = edit.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            ops.push(Op::Set { id: t, path: "name.text".parse().expect("declared"), slot: text(n) });
        }
        let existing: Vec<(NodeId, Tween)> = children(doc, t, "tween").into_iter().filter_map(|w| Some((w, doc.get::<Tween>(w)?.clone()))).collect();
        let mut order = order_after_last(doc, t);
        let mut next = fresh(doc, &[]);
        for s in &edit.slices {
            match existing.iter().find(|(_, w)| tween_channel(w).as_deref() == Some(s.channel.as_str())) {
                Some((id, w)) => {
                    let mut w2 = w.clone();
                    apply(&mut w2, s);
                    for (f, a, b) in [("start", &w.start, &w2.start), ("end", &w.end, &w2.end), ("ease", &w.ease, &w2.ease)] {
                        if a != b {
                            ops.push(Op::Set { id: *id, path: format!("tween.{f}").parse().expect("declared"), slot: b.clone() });
                        }
                    }
                }
                None => {
                    let mut w = Tween::default();
                    w.channel = text(&s.channel);
                    apply(&mut w, s);
                    ops.push(Op::Create { id: next, ty: ty("tween"), parent: Some(t), order: order.clone(), facets: vec![w.wrap()] });
                    next = next.offset(1);
                    order = crate::order::OrderKey::after(&order);
                }
            }
        }
        for (id, w) in &existing {
            let c = tween_channel(w).unwrap_or_default();
            if edit.follow.contains(&c) || (edit.only && !edit.slices.iter().any(|s| s.channel == c)) {
                ops.push(Op::Delete { id: *id });
            }
        }
        return Ok((ops, t));
    }
    // Its own, from the default it used, with the edit applied.
    let names = state_names(doc, machine);
    for s in [from, to] {
        if !names.iter().any(|n| n == s) {
            return Err(format!("{s:?} is not a state of this machine"));
        }
    }
    if from == to {
        return Err("a transition goes between two different states".into());
    }
    let was = plan(doc, read, def, machine, from, to);
    let mut t = Transition::default();
    t.from = text(from);
    t.to = text(to);
    let mut tweens: Vec<Tween> = Vec::new();
    if let Some(p) = &was {
        t.ms = num(p.ms);
        if let Some(e) = doc.leaf(p.transition, "transition.ease".parse().expect("declared")) {
            t.ease = e.clone();
        }
        tweens = children(doc, p.transition, "tween").into_iter().filter_map(|w| doc.get::<Tween>(w).cloned()).collect();
    }
    if let Some(ms) = edit.ms {
        t.ms = num(ms.max(0.0));
    }
    if let Some(e) = &edit.ease {
        t.ease = text(e);
    }
    for s in &edit.slices {
        match tweens.iter_mut().find(|w| tween_channel(w).as_deref() == Some(s.channel.as_str())) {
            Some(w) => apply(w, s),
            None => {
                let mut w = Tween::default();
                w.channel = text(&s.channel);
                apply(&mut w, s);
                tweens.push(w);
            }
        }
    }
    // Its own timing has a slice for every channel, the whole of it with
    // the transition's easing where nothing says otherwise, so every bar
    // can be moved.
    if !edit.only {
        for (_, name, _) in channels(doc, def) {
            if !tweens.iter().any(|w| tween_channel(w).as_deref() == Some(name.as_str())) && !edit.follow.contains(&name) {
                let mut w = Tween::default();
                w.channel = text(&name);
                tweens.push(w);
            }
        }
    }
    tweens.retain(|w| {
        let c = tween_channel(w).unwrap_or_default();
        !edit.follow.contains(&c) && (!edit.only || edit.slices.iter().any(|s| s.channel == c))
    });
    let mut next = fresh(doc, &[]);
    let id = next;
    next = next.offset(1);
    let name = edit.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).map_or_else(|| format!("{from} to {to}"), str::to_owned);
    let mut ops = vec![Op::Create { id, ty: ty("transition"), parent: Some(machine), order: order_after_last(doc, machine), facets: vec![named(&name), t.wrap()] }];
    let mut order = crate::order::OrderKey::first();
    for w in tweens {
        ops.push(Op::Create { id: next, ty: ty("tween"), parent: Some(id), order: order.clone(), facets: vec![w.wrap()] });
        next = next.offset(1);
        order = crate::order::OrderKey::after(&order);
    }
    Ok((ops, id))
}

/// An easing run backwards in time: ease in becomes ease out, and a
/// cubic-bezier is turned about its centre.
pub fn mirror_ease(e: &str) -> String {
    match e {
        "ease_in" => "ease_out".into(),
        "ease_out" => "ease_in".into(),
        _ => match e.strip_prefix("cubic-bezier(").and_then(|r| r.strip_suffix(')')).map(|r| r.split(',').map(|x| x.trim().parse::<f64>()).collect::<Result<Vec<_>, _>>()) {
            Some(Ok(v)) if v.len() == 4 => {
                let f = |x: f64| (x * 1000.0).round() / 1000.0;
                format!("cubic-bezier({}, {}, {}, {})", f(1.0 - v[2]), f(1.0 - v[3]), f(1.0 - v[0]), f(1.0 - v[1]))
            }
            _ => e.into(),
        },
    }
}

/// The pair edit that copies transition `source`'s timing onto a pair, as
/// it is or `mirrored` (played backwards: what ended last starts first,
/// easings turned about), for a reverse leg.
pub fn copied_timing(doc: Tree<'_>, read: Read, source: NodeId, mirrored: bool) -> Result<PairEdit, String> {
    use crate::facet::Tween;
    if ty_of(doc, source) != Some("transition") {
        return Err(format!("{source} is not a transition"));
    }
    let ease = read_text(read, source, "transition.ease").unwrap_or_else(|| "easy_ease".into());
    let slices = children(doc, source, "tween")
        .into_iter()
        .filter_map(|w| {
            let t = doc.get::<Tween>(w)?;
            let channel = t.channel.constant()?.as_str()?.to_owned();
            let (a, b) = (read_num(read, w, "tween.start").unwrap_or(0.0), read_num(read, w, "tween.end").unwrap_or(1.0));
            let e = read_text(read, w, "tween.ease").unwrap_or_default();
            Some(if mirrored { Slice { channel, start: Some(1.0 - b), end: Some(1.0 - a), ease: Some(mirror_ease(&e)) } } else { Slice { channel, start: Some(a), end: Some(b), ease: Some(e) } })
        })
        .collect();
    Ok(PairEdit { ms: read_num(read, source, "transition.ms"), ease: Some(if mirrored { mirror_ease(&ease) } else { ease }), name: None, slices, follow: Vec::new(), only: true })
}

/// A state's machine and definition.
fn state_home(doc: Tree<'_>, state: NodeId) -> Result<(NodeId, NodeId, String), String> {
    if ty_of(doc, state) != Some("state") {
        return Err(format!("{state} is not a state"));
    }
    let machine = doc.live(state).and_then(|n| n.parent).ok_or("a state belongs to a machine")?;
    let def = doc.live(machine).and_then(|n| n.parent).ok_or("a machine belongs to a definition")?;
    Ok((machine, def, name_of(doc, state).ok_or("a state has a name")?))
}

/// Make a state look like another (the state menu's "Copy look from"):
/// each channel whose values differ, set in the state's own patch.
pub fn copy_pose_ops(doc: Tree<'_>, read: Read, state: NodeId, from: NodeId) -> Result<Vec<crate::op::Op>, String> {
    let (machine, def, name) = state_home(doc, state)?;
    let (_, _, source) = state_home(doc, from)?;
    let (a, b) = (pose(doc, read, def, machine, &name).unwrap_or_default(), pose(doc, read, def, machine, &source).unwrap_or_default());
    let values = channels(doc, def).into_iter().filter_map(|(c, n, _)| b.get(&c).filter(|v| a.get(&c).is_none_or(|x| differs(x, v))).map(|v| (n, v.clone()))).collect();
    Ok(write_ops(doc, machine, &name, values, false, fresh(doc, &[])))
}

/// Set a channel's value in a state, as typed in the state editor: into
/// the patch that gives it its value there (so the states sharing it
/// change too, patches.md §3.4), else the state's own.
pub fn set_value_ops(doc: Tree<'_>, state: NodeId, channel: &str, text: &str) -> Result<Vec<crate::op::Op>, String> {
    let (machine, def, name) = state_home(doc, state)?;
    let rest = channels(doc, def).into_iter().find(|(_, n, _)| n == channel).ok_or_else(|| format!("no channel {channel}"))?.2;
    let t = text.trim();
    let v = match rest {
        Value::Color(_) => crate::compose::hex_color(&if t.starts_with('#') { t.to_owned() } else { format!("#{t}") }).ok_or("expected #rrggbb")?,
        Value::Str(_) => Value::Str(text.to_owned()),
        _ => Value::Number(t.parse().map_err(|_| "expected a number")?),
    };
    Ok(write_ops(doc, machine, &name, vec![(channel.to_owned(), v)], true, fresh(doc, &[])))
}

/// "Only in this state" (patches.md §3.4, push down for one value): the
/// value a state shows for `channel`, set in its own patch, so editing it
/// there no longer changes the states it shared it with.
pub fn own_value_ops(doc: Tree<'_>, read: Read, state: NodeId, channel: &str) -> Result<Vec<crate::op::Op>, String> {
    let (machine, def, name) = state_home(doc, state)?;
    let names = state_names(doc, machine);
    if setter(doc, machine, &name, channel).is_some_and(|p| p.region.same(&Region::only(&name), &names)) {
        return Err(format!("{name} already sets {channel} on its own"));
    }
    let c = channels(doc, def).into_iter().find(|(_, n, _)| n == channel).ok_or_else(|| format!("no channel {channel}"))?.0;
    let v = pose(doc, read, def, machine, &name).and_then(|p| p.get(&c).cloned()).ok_or("no value")?;
    Ok(write_ops(doc, machine, &name, vec![(channel.to_owned(), v)], false, fresh(doc, &[])))
}

/// Reset (patches.md §3.4): the patch giving `channel` its value in a
/// state stops setting it, showing what is underneath (a wider patch, or
/// the channel's rest value). A patch left setting nothing goes.
pub fn reset_value_ops(doc: Tree<'_>, state: NodeId, channel: &str) -> Result<Vec<crate::op::Op>, String> {
    let (machine, _, name) = state_home(doc, state)?;
    let p = setter(doc, machine, &name, channel).ok_or_else(|| format!("nothing sets {channel} in {name}"))?;
    Ok(vec![take_op(doc, p.id, &[channel.to_owned()]).1])
}

/// A patch without `fields`: those fields' slots, and the op (the patch
/// deleted when nothing is left).
fn take_op(doc: Tree<'_>, patch: NodeId, fields: &[String]) -> (Vec<(String, crate::value::Slot)>, crate::op::Op) {
    use crate::facet::LeafStruct;
    let mut args = doc.get::<Args>(patch).cloned().unwrap_or_default();
    let taken = fields.iter().filter_map(|f| Some((f.clone(), args.slots.remove(f.as_str())?))).collect();
    (taken, if args.slots.is_empty() { crate::op::Op::Delete { id: patch } } else { crate::op::Op::AddFacet { id: patch, facet: args.wrap() } })
}

/// Bubble up or push down a whole patch (patches.md §3.4): it applies in
/// `state` too (`widen`), or no longer does (`narrow`; a patch left
/// covering nothing goes).
pub fn widen_ops(doc: Tree<'_>, patch: NodeId, state: &str, widen: bool) -> Result<Vec<crate::op::Op>, String> {
    let machine = doc.live(patch).filter(|n| n.ty.name() == "patch").and_then(|n| n.parent).ok_or_else(|| format!("{patch} is not a patch"))?;
    let names = state_names(doc, machine);
    if !names.iter().any(|n| n == state) {
        return Err(format!("there is no state {state:?}"));
    }
    let p = patches(doc, machine).into_iter().find(|p| p.id == patch).expect("listed");
    let region = if widen { p.region.with(state) } else { p.region.without(state, &names) };
    Ok(vec![if region.is_empty() { crate::op::Op::Delete { id: patch } } else { region_op(patch, &region) }])
}

/// Split (patches.md §3.4): move some of a patch's values to `region`,
/// into the patch that already covers exactly it, else a new one; the
/// rest stay. Moving every value just changes the patch's region.
pub fn split_ops(doc: Tree<'_>, patch: NodeId, fields: &[String], region: &Region) -> Result<Vec<crate::op::Op>, String> {
    use crate::facet::LeafStruct;
    use crate::op::Op;
    let machine = doc.live(patch).filter(|n| n.ty.name() == "patch").and_then(|n| n.parent).ok_or_else(|| format!("{patch} is not a patch"))?;
    let names = state_names(doc, machine);
    let ps = patches(doc, machine);
    let p = ps.iter().find(|p| p.id == patch).expect("listed");
    if region.values(&names).is_empty() {
        return Err("a patch applies in at least one state".into());
    }
    if let Some(f) = fields.iter().find(|f| !p.fields.contains(*f)) {
        return Err(format!("the patch does not set {f}"));
    }
    let into = ps.iter().find(|q| q.id != patch && q.region.same(region, &names)).map(|q| q.id);
    if into.is_none() && fields.len() == p.fields.len() {
        return Ok(vec![region_op(patch, region)]);
    }
    let (taken, op) = take_op(doc, patch, fields);
    let mut ops = vec![op];
    match into {
        Some(q) => {
            let mut args = doc.get::<Args>(q).cloned().unwrap_or_default();
            for (f, slot) in taken {
                args.insert(&f, slot);
            }
            ops.push(Op::AddFacet { id: q, facet: args.wrap() });
        }
        None => {
            let mut args = Args::default();
            for (f, slot) in taken {
                args.insert(&f, slot);
            }
            let mut f = crate::facet::Patch::default();
            f.states = crate::value::Slot::Const(Value::Str(region.print()));
            ops.push(Op::Create { id: fresh(doc, &[]), ty: ty("patch"), parent: Some(machine), order: order_after_last(doc, machine), facets: vec![f.wrap(), args.wrap()] });
        }
    }
    Ok(ops)
}
