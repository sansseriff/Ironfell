//! Reading a narrative (plans/notes/steps-and-time.md, plans/specs/narrative-panel.md §10):
//! `:go[words]{pitch=3}` is a step, and says what it changes, and to what. The text is the order; it
//! knows of no seconds.
//!
//! The innermost steps are what a reader goes through one after another, and count the text off:
//! 0, 1, 2, … A change lies across them, from the step that begins it to its own end, or to the end
//! of the step `until` names; a step with others in it lies across those. So changes can overlap.
//!
//! What stands at a place in the text is worked out and never stored: the document, and over it each
//! change as far as it has come there. So the text can be put in another order, and going back is
//! exact. It is published as a producer's signals (`ProducerId::READING`): session state, above what
//! the document says and beneath a hand. What a hand or a program writes meanwhile stands until a
//! later change takes it from there.

use crate::composition;
use crate::expr::Leaf;
use crate::facet::{FacetKind, LeafPath};
use crate::graph::ProducerId;
use crate::id::NodeId;
use crate::markup::{self, Names};
use crate::narrative::{self, BlockContent, Sets};
use crate::value::{Slot, Value};
use crate::{StoreCore, Tree, time};
use std::collections::{BTreeMap, BTreeSet};

/// What a step says of itself, and not of a thing on the page.
pub const WORDS: [&str; 2] = ["until", "as"];
/// How long a step is shown to happen, where nothing in it says how fast it can go.
const STEP: f64 = 0.9;

/// What a text can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Leaf(Leaf),
    /// A page's own time, along its timeline.
    Time(NodeId),
}

/// One step, as the reader comes to it: with no other inside.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub block: NodeId,
    pub words: String,
    pub page: Option<NodeId>,
    pub focus: Option<String>,
    /// What it begins to change, as `pitch 3, bar.fill red`.
    pub says: String,
    pub errors: Vec<String>,
}

/// One change, across the steps from `start` up to `end`; of a view block, at once (`start == end`).
#[derive(Clone, Debug)]
pub struct Change {
    pub start: usize,
    pub end: usize,
    /// What it is called: `bar.fill`.
    pub what: String,
    /// To what, as it is written.
    pub to: String,
    key: Key,
    value: Value,
    /// It has nothing between, and says how long it is so: a thing goes on for that long, by a clock of its own, and is then as it was.
    pub held: bool,
    /// So many of its units a second, at an even pace; 0: whatever it takes.
    pace: f64,
}

/// A narrative as steps, and what they change, by where that begins.
#[derive(Clone, Debug, Default)]
pub struct Story {
    pub steps: Vec<Step>,
    pub changes: Vec<Change>,
}

/// A place in a text: so far through step `n`. The end of one step comes before the beginning of the
/// next, for a view block between them changes what is seen.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
struct Place {
    n: usize,
    far: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Reading {
    narrative: NodeId,
    story: Story,
    at: Place,
    /// From where to where it is being read, in how many seconds, and since when by the host's clock: the first frame after it was asked for.
    going: Option<(f64, f64, f64, Option<f64>)>,
    /// Written by someone else: theirs, until a change that begins at this step or later.
    theirs: BTreeMap<Leaf, usize>,
}

/// Whether there is something between one value of this kind and another.
fn graded(v: &Value) -> bool {
    matches!(v, Value::Number(_) | Value::Vec2(_) | Value::Vec3(_) | Value::Quantity { .. } | Value::Color(_))
}

/// How to come to a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// From its beginning.
    Play,
    /// From where the reader stands: they were quicker.
    On,
    /// At once, this far through it: a hand goes along the words, or the reader comes back.
    At(f64),
}

/// CSS's name of a property, and the document's.
const CSS: [(&str, &str); 10] = [
    ("width", "size.w"),
    ("height", "size.h"),
    ("fill", "fill.color"),
    ("fillOpacity", "fill.opacity"),
    ("stroke", "stroke.color"),
    ("strokeWidth", "stroke.width"),
    ("strokeOpacity", "stroke.opacity"),
    ("opacity", "appearance.opacity"),
    ("fontSize", "font.size"),
    ("content", "text.content"),
];

/// The one thing called `name` on `page`, or beside all pages. A param goes before a shape of the same name.
pub(crate) fn named(doc: Tree<'_>, page: Option<NodeId>, name: &str) -> Result<NodeId, String> {
    let is = |n: NodeId| doc.live(n).is_some() && doc.get::<crate::facet::Name>(n).and_then(|x| x.text.constant()).and_then(Value::as_str) == Some(name);
    let mut found = Vec::new();
    let mut todo: Vec<NodeId> = match page {
        Some(p) => doc.children(p).to_vec(),
        None => doc.roots().iter().copied().filter(|r| doc.live(*r).is_some_and(|n| n.ty.name() == "let")).collect(),
    };
    while let Some(n) = todo.pop() {
        if is(n) {
            found.push(n);
        }
        if !n.is_expanded() {
            todo.extend(doc.children(n).iter().copied().filter(|c| !c.is_expanded()));
        }
    }
    let lets: Vec<NodeId> = found.iter().copied().filter(|&n| doc.live(n).is_some_and(|x| x.ty.name() == "let")).collect();
    match (lets.as_slice(), found.as_slice()) {
        ([one], _) | ([], [one]) => Ok(*one),
        ([], []) if page.is_some() => named(doc, None, name).map_err(|_| format!("nothing on the page is called {name:?}")),
        ([], []) => Err(format!("nothing is called {name:?}")),
        _ => Err(format!("{} things on the page are called {name:?}: give one another name, or write its id", found.len().max(lets.len()))),
    }
}

/// The leaf that `key` names: `pitch`, `bar.fill`, `#7`, `#7.size.w`, `slider.level`.
pub(crate) fn leaf(doc: Tree<'_>, page: Option<NodeId>, key: &str) -> Result<Leaf, String> {
    let (node, attr) = if key.starts_with('#') {
        let (id, attr) = key.split_once('.').map_or((key, None), |(a, b)| (a, Some(b)));
        let id: NodeId = id.parse().map_err(|_| format!("{id:?} is no id"))?;
        doc.live(id).ok_or_else(|| format!("{id} is gone"))?;
        (id, attr)
    } else {
        // The longest name goes first: a name may have dots in it.
        let cuts = std::iter::once(key.len()).chain(key.rmatch_indices('.').map(|(i, _)| i));
        let mut why = String::new();
        let hit = cuts.into_iter().find_map(|i| named(doc, page, &key[..i]).map(|n| (n, key.get(i + 1..))).map_err(|e| why = e).ok());
        hit.ok_or(why)?
    };
    let ty = doc.live(node).ok_or_else(|| format!("{node} is gone"))?.ty;
    let Some(attr) = attr else {
        return match ty.name() {
            "let" => Ok(Leaf { node, path: "let.value".parse().expect("declared") }),
            t => Err(format!("{key} is a {t}: say which of its properties, as {key}.x")),
        };
    };
    let attr = CSS.iter().find(|(c, _)| *c == attr).map_or(attr, |(_, ours)| ours);
    // A placed part's inputs are its entity's.
    if ty.name() == "use"
        && let Some(entity) = crate::expand::use_entity(doc, node)
        && let Some(def) = crate::expand::linked_definition(doc, entity)
        && let Ok(inputs) = crate::definition::inputs_of(doc, def)
        && let Some(i) = inputs.iter().find(|i| i.name == attr.strip_prefix("args.").unwrap_or(attr))
    {
        return Ok(Leaf { node: entity, path: LeafPath::new(FacetKind::Args, &i.name).map_err(|e| e.to_string())? });
    }
    let dims = page.or_else(|| composition::composition_of(doc, node)).and_then(|p| composition::dims(doc, p)).unwrap_or(composition::Dims::Two);
    let (kind, field) = markup::leaf(ty, attr, dims)?;
    Ok(Leaf { node, path: LeafPath::new(kind, &field).map_err(|e| e.to_string())? })
}

/// The values of a leaf that have a name, and its pace.
fn knob(doc: Tree<'_>, leaf: Leaf) -> (Sets, f64) {
    let (text, pace) = match leaf.path.facet {
        FacetKind::Let => doc.get::<crate::facet::Let>(leaf.node).map(|l| (l.names.clone(), l.pace.clone())),
        FacetKind::Args => crate::expand::linked_definition(doc, leaf.node)
            .and_then(|d| crate::definition::inputs_of(doc, d).ok()?.into_iter().find(|i| i.name == leaf.path.field))
            .and_then(|i| doc.get::<crate::facet::Port>(i.spec))
            .map(|p| (p.names.clone(), p.pace.clone())),
        _ => None,
    }
    .unzip();
    let all: BTreeMap<String, serde_json::Value> = text.and_then(|t: Slot| serde_json::from_str(t.constant()?.as_str()?).ok()).unwrap_or_default();
    (all.into_iter().map(|(k, v)| (k, v.as_str().map_or_else(|| v.to_string(), str::to_owned))).collect(), pace.and_then(|p: Slot| p.constant()?.as_f64()).unwrap_or(0.))
}

/// `raw` as a value of `leaf`'s, if a text can set it.
fn value(doc: Tree<'_>, leaf: Leaf, raw: &str) -> Result<Value, String> {
    let names = knob(doc, leaf).0;
    let kind = match doc.leaf(leaf.node, leaf.path) {
        Some(s) if s.expr().is_some() => return Err("a formula works it out: set what the formula reads".into()),
        Some(s) if markup::kind_of(leaf.path.facet, leaf.path.field) == crate::value::ValueKind::Any => s.constant().map_or(crate::value::ValueKind::Any, Value::kind),
        _ => markup::kind_of(leaf.path.facet, leaf.path.field),
    };
    let known = || if names.is_empty() { String::new() } else { format!("; its values with a name: {}", names.keys().map(String::as_str).collect::<Vec<_>>().join(", ")) };
    match markup::slot(kind, names.get(raw).map_or(raw, String::as_str), &Names::default()).map_err(|e| e + &known())? {
        Slot::Const(v) => Ok(v),
        _ => Err(format!("{raw:?} is a formula: a text sets values")),
    }
}

/// One thing a text says that it changes: what, to what, what it is called, and its pace.
fn change(doc: Tree<'_>, page: Option<NodeId>, key: &str, raw: &str) -> Result<(Key, Value, String, f64), String> {
    if key == "time" {
        let p = page.ok_or("no page is shown whose time it could be")?;
        let t = raw.parse::<f64>().ok().filter(|t| *t >= 0.).or_else(|| clip(doc, p, raw)).ok_or("no time in seconds, and no clip of the page")?;
        return Ok((Key::Time(p), Value::Number(t), key.into(), 1.));
    }
    let l = leaf(doc, page, key)?;
    Ok((Key::Leaf(l), value(doc, l, raw)?, called(doc, page, l), knob(doc, l).1))
}

/// When the clip called `name` ends on `page`'s timeline.
fn clip(doc: Tree<'_>, page: NodeId, name: &str) -> Option<f64> {
    let line = crate::timeline_view::timeline_of(doc, page)?;
    let it = doc.children(line).iter().copied().find(|&c| doc.get::<crate::facet::Name>(c).and_then(|n| n.text.constant()).and_then(Value::as_str) == Some(name))?;
    Some(time::start(doc, it) + time::length(&time::keys(doc, it)))
}

/// The page that `show` names, by id or name.
pub(crate) fn page(doc: Tree<'_>, show: &str) -> Option<NodeId> {
    let comp = |&n: &NodeId| doc.live(n).is_some_and(|x| x.ty.name() == "composition");
    show.parse().ok().filter(comp).or_else(|| doc.roots_named(show).into_iter().find(comp))
}

/// A narrative as steps.
pub fn story(doc: Tree<'_>, narrative: NodeId) -> Story {
    let (mut out, mut shown, mut wrong) = (Story::default(), None, Vec::new());
    // Where the steps with a name end, and which changes go on until one of them.
    let (mut names, mut until) = (BTreeMap::new(), Vec::new());
    for (block, c) in narrative::blocks(doc, narrative) {
        let say = |shown, key: &str, raw: &str, span: (usize, usize), out: &mut Story, wrong: &mut Vec<String>| match change(doc, shown, key, raw) {
            Ok((key, value, what, pace)) => out.changes.push(Change { start: span.0, end: span.1, what, to: raw.to_owned(), key, value, held: false, pace }),
            Err(e) => wrong.push(format!("{key}={raw}: {e}")),
        };
        if c.kind == "view" {
            shown = page(doc, &c.show);
            if shown.is_none() {
                wrong.push(format!("no page is called {:?}", c.show));
            }
            let n = out.steps.len();
            for (k, v) in &c.set {
                say(shown, k, v, (n, n), &mut out, &mut wrong);
            }
        }
        let units: Vec<u16> = c.text.encode_utf16().collect();
        let mut gos: Vec<&narrative::Mark> = c.marks.iter().filter(|m| m.kind == "go").collect();
        gos.sort_by_key(|m| (m.start, std::cmp::Reverse(m.end)));
        for (i, m) in gos.iter().enumerate() {
            let inner = |of: &narrative::Mark, j: usize| gos[j + 1..].iter().any(|x| x.start >= of.start && x.end <= of.end);
            let n = out.steps.len();
            let long = if inner(m, i) { gos[i + 1..].iter().enumerate().filter(|(j, x)| x.end <= m.end && !inner(x, i + 1 + j)).count() } else { 1 };
            let (first, mut errors) = (out.changes.len(), std::mem::take(&mut wrong));
            for (k, v) in m.set.iter().filter(|(k, _)| !WORDS.contains(&k.as_str())) {
                say(shown, k, v, (n, n + long), &mut out, &mut errors);
            }
            if let Some(name) = m.set.get("as") && names.insert(name.clone(), n + long).is_some() {
                errors.push(format!("as={name}: two steps are called that"));
            }
            if let Some(to) = m.set.get("until") {
                until.push((first..out.changes.len(), to.clone(), n));
            }
            if long == 1 && !inner(m, i) {
                out.steps.push(Step { block, words: String::from_utf16_lossy(units.get(m.start..m.end).unwrap_or_default()), page: shown, focus: m.focus.clone(), says: String::new(), errors });
            } else {
                wrong = errors;
            }
        }
    }
    for (changes, to, n) in until {
        match names.get(&to) {
            Some(&end) if end > n => out.changes[changes].iter_mut().for_each(|c| {
                c.end = end;
                c.held = !graded(&c.value);
            }),
            at => {
                let why = if at.is_some() { "is before it" } else { "is nowhere: a step gets a name by as=" };
                if let Some(s) = out.steps.get_mut(n) {
                    s.errors.push(format!("until={to}: that step {why}"));
                }
            }
        }
    }
    for c in out.changes.iter().filter(|c| c.end > c.start) {
        let says = &mut out.steps[c.start].says;
        *says += &format!("{}{} {}", if says.is_empty() { "" } else { ", " }, c.what, c.to);
    }
    if let Some(last) = out.steps.last_mut() {
        last.errors.append(&mut wrong);
    }
    out
}

/// The names in `blocks` as ids, so that they still say the same when a thing is called something else, and what cannot be found or set.
pub fn resolve(doc: Tree<'_>, blocks: &mut [BlockContent], mut shown: Option<NodeId>, within: Option<NodeId>) -> Vec<String> {
    let mut wrong = Vec::new();
    let there: Vec<BlockContent> = within.map(|n| narrative::blocks(doc, n).into_iter().map(|(_, c)| c).collect()).unwrap_or_default();
    let known: BTreeSet<String> = there.iter().chain(blocks.iter()).flat_map(|c| &c.marks).filter_map(|m| m.set.get("as").cloned()).collect();
    for c in blocks {
        let node = |shown, name: &str| -> Result<String, String> { if name.starts_with('#') { Ok(name.to_owned()) } else { named(doc, shown, name).map(|n| n.to_string()) } };
        let sets = |shown, sets: &mut Sets, wrong: &mut Vec<String>| {
            for (k, v) in sets.iter() {
                let why = match k.as_str() {
                    "as" => Ok(()),
                    "until" if known.contains(v) => Ok(()),
                    "until" => Err("no step has that name: give one as=".to_owned()),
                    _ => change(doc, shown, k, v).map(drop),
                };
                if let Err(e) = why {
                    wrong.push(format!("{k}={v}: {e}"));
                }
            }
            *sets = std::mem::take(sets).into_iter().map(|(k, v)| (if k == "time" || WORDS.contains(&k.as_str()) { k } else { leaf(doc, shown, &k).map_or(k, |l| l.to_string()) }, v)).collect();
        };
        if c.kind == "view" {
            shown = page(doc, &c.show);
            match shown {
                Some(p) => c.show = p.to_string(),
                None => wrong.push(format!("::view: no page is called {:?}", c.show)),
            }
            sets(shown, &mut c.set, &mut wrong);
        }
        let mut all = |shown, names: &str| names.split_whitespace().map(|n| node(shown, n).unwrap_or_else(|e| { wrong.push(e); n.to_owned() })).collect::<Vec<_>>().join(" ");
        c.focus = all(shown, &c.focus);
        for m in &mut c.marks {
            m.focus = m.focus.take().map(|f| all(shown, &f));
            if m.kind == "mention" {
                m.target = m.target.take().map(|t| all(shown, &t));
            }
        }
        for m in &mut c.marks {
            if m.kind == "go" {
                sets(shown, &mut m.set, &mut wrong);
            }
            if let Some(t) = m.target.as_mut().filter(|t| m.kind == "value" && !t.starts_with('#')) {
                match leaf(doc, shown, t) {
                    Ok(l) => *t = l.to_string(),
                    Err(e) => wrong.push(e),
                }
            }
        }
    }
    wrong
}

fn name(doc: Tree<'_>, page: Option<NodeId>, n: NodeId) -> String {
    let name = doc.get::<crate::facet::Name>(n).and_then(|x| x.text.constant()).and_then(Value::as_str);
    name.filter(|s| !s.is_empty() && !s.contains(char::is_whitespace) && named(doc, page, s) == Ok(n)).map_or(n.to_string(), str::to_owned)
}

/// What a leaf is called where people read it, the shortest that finds it again: `pitch`, `bar.fill`.
fn called(doc: Tree<'_>, page: Option<NodeId>, l: Leaf) -> String {
    let (path, node) = (l.path.to_string(), if l.path.facet == FacetKind::Args { composition::figures_of(doc, l.node).into_iter().find(|u| composition::composition_of(doc, *u) == page).unwrap_or(l.node) } else { l.node });
    let node = name(doc, page, node);
    let short = CSS.iter().find(|(_, ours)| *ours == path).map(|(c, _)| *c).or(path.rsplit('.').next());
    let words = [Some(node.clone()), short.map(|s| format!("{node}.{s}")), Some(format!("{node}.{path}"))];
    words.into_iter().flatten().find(|w| leaf(doc, page, w) == Ok(l)).unwrap_or(l.to_string())
}

/// The other way than `resolve`: ids as names, where a name finds the same.
pub(crate) fn speak(doc: Tree<'_>, blocks: &mut [BlockContent]) {
    let mut shown = None;
    for c in blocks {
        let node = |shown, id: &str| id.parse().map_or(id.to_owned(), |n| name(doc, shown, n));
        let sets = |shown, sets: &mut Sets| *sets = std::mem::take(sets).into_iter().map(|(k, v)| (if k.starts_with('#') { leaf(doc, shown, &k).map_or(k, |l| called(doc, shown, l)) } else { k }, v)).collect();
        if c.kind == "view" {
            shown = page(doc, &c.show);
            if let Some(p) = shown {
                let name = narrative::name(doc, p);
                c.show = if page(doc, &name) == Some(p) { name } else { p.to_string() };
            }
            sets(shown, &mut c.set);
        }
        let all = |shown, ids: &str| ids.split_whitespace().map(|n| node(shown, n)).collect::<Vec<_>>().join(" ");
        c.focus = all(shown, &c.focus);
        for m in &mut c.marks {
            m.focus = m.focus.take().map(|f| all(shown, &f));
            m.target = m.target.take().map(|t| if m.kind == "value" { leaf(doc, shown, &t).map_or(t, |l| called(doc, shown, l)) } else { all(shown, &t) });
            sets(shown, &mut m.set);
        }
    }
}

impl Story {
    /// How far a change has come at `at`, from 0 to 1, as it is seen.
    fn come(c: &Change, at: Place) -> f64 {
        if c.start == c.end {
            return 1.;
        }
        let u = ((at.n as f64 + at.far - c.start as f64) / (c.end - c.start) as f64).clamp(0., 1.);
        if c.pace > 0. { u } else { time::ease("ease_in_out", u) }
    }

    /// What `key` is at `at`, of the first `within` changes, those that begin at `since` or later: the last that has begun
    /// takes it from what it was there to its own. `None`: nothing has changed it.
    fn worth(&self, key: Key, at: Place, since: usize, within: usize, was: &dyn Fn() -> Option<Value>) -> Option<Value> {
        let (i, c) = self.changes[..within].iter().enumerate().rfind(|(_, c)| c.key == key && c.start <= at.n && c.start >= since)?;
        let u = Self::come(c, at);
        if u >= 1. && !c.held {
            return Some(c.value.clone());
        }
        let from = self.worth(key, Place { n: c.start, far: 0. }, since, i, was).or_else(was);
        // What has nothing between is the new one as soon as it has begun.
        from.and_then(|a| if u <= 0. || (c.held && u >= 1.) { Some(a) } else { time::lerp(&a, &c.value, u).filter(|_| graded(&c.value)) }).or_else(|| Some(c.value.clone()))
    }

    /// How long step `n` is shown to happen: as long as what is slowest in it.
    fn seconds(&self, n: usize, was: &dyn Fn(Key) -> Option<Value>) -> f64 {
        let slow = self.changes.iter().filter(|c| c.pace > 0. && c.start <= n && c.end > n).filter_map(|c| {
            let at = |far| self.worth(c.key, Place { n, far }, 0, self.changes.len(), &|| was(c.key))?.as_f64();
            Some((at(1.)? - at(0.)?).abs() / c.pace)
        });
        slow.fold(0., f64::max).max(if self.changes.iter().any(|c| c.pace <= 0. && c.end > c.start && c.start <= n && c.end > n) { STEP } else { 0. })
    }
}

impl StoreCore {
    /// What stands without the text.
    fn unread(&self, key: Key) -> Option<Value> {
        match key {
            Key::Leaf(l) => Tree::of(&self.docs).leaf(l.node, l.path).and_then(|s| s.constant().cloned()),
            Key::Time(_) => Some(Value::Number(0.)),
        }
    }

    /// Come to step `n` of a narrative: −1 is before the first, one past the last is the end. The step, if it is one, and how many seconds it takes.
    pub fn read_to(&mut self, narrative: NodeId, n: i64, how: How) -> Result<(Option<Step>, f64), String> {
        let story = story(Tree::of(&self.docs), narrative);
        let all = story.steps.len();
        if n > all as i64 {
            return Err(format!("{narrative} has {all} steps"));
        }
        let to = usize::try_from(n).unwrap_or(0);
        let step = usize::try_from(n).ok().and_then(|n| story.steps.get(n).cloned());
        let before = self.reading.take().filter(|r| r.narrative == narrative);
        let secs = if step.is_some() { story.seconds(to, &|k| self.unread(k)) } else { 0. };
        let (at, going) = match how {
            How::At(far) => (Place { n: to, far: if n < 0 { 0. } else { far.clamp(0., 1.) } }, None),
            _ if step.is_none() => (Place { n: to, far: 0. }, None),
            _ => {
                let here = before.as_ref().map(|r| r.at).filter(|at| how == How::On && *at < Place { n: to, far: 1. }).unwrap_or(Place { n: to, far: 0. });
                if secs > 0. { (here, Some((here.n as f64 + here.far, n as f64 + 1., secs, None))) } else { (Place { n: to, far: 1. }, None) }
            }
        };
        let mut theirs = before.map(|r| r.theirs).unwrap_or_default();
        theirs.retain(|_, since| *since <= at.n + 1);
        self.reading = Some(Reading { narrative, story, at, going, theirs });
        self.show_reading();
        Ok((step, secs))
    }

    /// Nothing is read any more: the pages are as the document has them.
    pub fn stop_reading(&mut self) {
        if self.reading.take().is_some() {
            self.unpublish(ProducerId::READING);
        }
    }

    pub fn is_reading(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| r.going.is_some())
    }

    fn show_reading(&mut self) {
        let Some(r) = &self.reading else { return };
        let doc = Tree::of(&self.docs);
        let keys: BTreeSet<Key> = r.story.changes.iter().filter(|c| c.start <= r.at.n).map(|c| c.key).collect();
        let (mut leaves, mut times) = (BTreeMap::new(), Vec::new());
        for key in keys {
            let since = if let Key::Leaf(l) = key { r.theirs.get(&l).copied().unwrap_or(0) } else { 0 };
            let Some(v) = r.story.worth(key, r.at, since, r.story.changes.len(), &|| self.unread(key)) else { continue };
            match key {
                Key::Leaf(l) if doc.is_live(l.node) => drop(leaves.insert(l, v)),
                Key::Time(p) if doc.is_live(p) => times.extend(v.as_f64().filter(|t| self.playhead(p) != *t).map(|t| (p, t))),
                _ => {}
            }
        }
        self.publish(ProducerId::READING, leaves);
        for (p, t) in times {
            self.set_playhead(p, t);
        }
    }

    /// What is being read, a frame on: the pages on which something moves.
    pub(crate) fn advance_reading(&mut self, now: f64) -> Vec<NodeId> {
        let Some(r) = self.reading.as_mut() else { return Vec::new() };
        let Some((from, to, secs, began)) = r.going.as_mut() else { return Vec::new() };
        let u = ((now - *began.get_or_insert(now)) / *secs).clamp(0., 1.);
        let (from, x) = (*from as usize, *from + (*to - *from) * u);
        r.at = if u >= 1. { Place { n: *to as usize - 1, far: 1. } } else { Place { n: x as usize, far: x.fract() } };
        if u >= 1. {
            r.going = None;
        }
        let keys: BTreeSet<Key> = r.story.changes.iter().filter(|c| c.start <= r.at.n && c.end >= from).map(|c| c.key).collect();
        self.show_reading();
        let doc = Tree::of(&self.docs);
        keys.into_iter().filter_map(|k| match k { Key::Leaf(l) => composition::composition_of(doc, l.node), Key::Time(p) => Some(p) }).collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// Someone wrote these: they are theirs now, and what the text set there is taken off.
    pub(crate) fn written_while_reading(&mut self, leaves: impl Iterator<Item = Leaf>) {
        let Some(r) = self.reading.as_mut() else { return };
        let since = r.at.n + usize::from(r.at.far > 0.);
        let mine: Vec<Leaf> = leaves.filter(|l| r.story.changes.iter().any(|c| c.key == Key::Leaf(*l) && c.start < since && c.start >= r.theirs.get(l).copied().unwrap_or(0))).collect();
        if !mine.is_empty() {
            r.theirs.extend(mine.iter().map(|l| (*l, since)));
            self.reactive.publish_delta(Tree::of(&self.docs), ProducerId::READING, BTreeMap::new(), &mine);
        }
    }
}
