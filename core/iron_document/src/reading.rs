//! Reading a narrative (plans/notes/steps-and-time.md, plans/specs/narrative-panel.md §10):
//! `:go[words]{pitch=3}` is a step, and says what it changes, and to what. The text is the order; it
//! knows of no seconds.
//!
//! The innermost steps are what a reader goes through one after another, and count the text off:
//! 0, 1, 2, … A change lies across them, from the step that begins it to its own end, or to the end
//! of the step `until` names; a step with others in it lies across those. So changes can overlap.
//!
//! What stands at a place in the text is worked out and never stored: the changes are layers over what
//! is seen without the text, each as far as it has come there. So the text can be put in another
//! order, and going back is exact. It is published as a producer's signals (`ProducerId::READING`):
//! session state, above what the document says and beneath a hand. What a person changes meanwhile,
//! where the text has set any of it, is *tried*: it lies over the text's, in the run and not in the
//! document, until a later change takes it from there or the reader goes back (`Tried`). The time of a
//! page is the same: what is tried, or what the text says, or that of the page it is shown in, or its
//! own (`StoreCore::playhead`). Its own is not touched, and is what it has again afterwards.
//!
//! A story is made once and kept, with the nodes it was made of (`Story::reads`). A transaction that
//! touches one of them has it made again, with the reader where they were in it.

use crate::composition;
use crate::expr::Leaf;
use crate::facet::{FacetKind, LeafPath};
use crate::graph::ProducerId;
use crate::id::NodeId;
use crate::markup::{self, Names};
use crate::narrative::{self, BlockContent, Sets};
use crate::op::Op;
use crate::value::{Slot, Value};
use crate::{SolverSummary, StoreCore, TransactionInput, Tree, time};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// What a step says of itself, and not of a thing on the page.
pub const WORDS: [&str; 2] = ["until", "as"];
/// What has a meaning of its own between a step's braces: a thing with such a name is written by its id.
const RESERVED: [&str; 5] = ["until", "as", "time", "focus", "show"];
/// How long a step is shown to happen, where nothing in it says how fast it can go.
const STEP: f64 = 0.9;

/// The names on a page, looked up as often as one likes: a page is gone through once.
struct Book<'a> {
    doc: Tree<'a>,
    pages: RefCell<BTreeMap<Option<NodeId>, BTreeMap<String, Vec<NodeId>>>>,
}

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
    /// Its own in the narrative, wherever it is moved.
    pub id: String,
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
    /// The id of the step that says it, which may have others in it; of a view block, none.
    pub go: Option<String>,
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
    /// Which of them are of one thing, in their order.
    of: BTreeMap<Key, Vec<usize>>,
    /// What it was made of: when one of these is another, so may the story be.
    pub reads: BTreeSet<NodeId>,
}

/// A place in a text: so far through step `n`. The end of one step comes before the beginning of the
/// next, for a view block between them changes what is seen.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
struct Place {
    n: usize,
    far: f64,
}

impl Place {
    /// As one number, along the whole text.
    fn along(self) -> f64 {
        self.n as f64 + self.far
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Reading {
    narrative: NodeId,
    /// Another each time a text is taken up.
    run: u64,
    /// What the programs had said before.
    said: Arc<BTreeMap<Leaf, Value>>,
    story: Arc<Story>,
    at: Place,
    /// From where to where it is being read, in how many seconds, and since when by the host's clock: the first frame after it was asked for.
    going: Option<(f64, f64, f64, Option<f64>)>,
    /// What someone tried, the latest last.
    tried: Vec<Tried>,
    /// The pages someone let play from where the text has them.
    plays: BTreeSet<NodeId>,
    /// The story may be another by now, or what lies beneath it: it is looked at when the transaction has closed.
    stale: bool,
}

/// All that was read when an action began. Whether it is tried or saved is decided by this alone, whenever it ends.
#[derive(Clone, Debug)]
pub(crate) struct Began {
    read: Reading,
    /// The pages whose time the text said.
    pages: Vec<NodeId>,
    /// What the rest of this action was tried over, if that was done before.
    over: BTreeSet<Key>,
}

/// What one action of a person changed where the text had set any of it: all of it, and nothing in the document.
#[derive(Clone, Debug)]
struct Tried {
    /// Where the reader was.
    at: Place,
    values: BTreeMap<Key, Value>,
    /// What the text had set of it there, or of what was tried and this was done to: it ends when the text sets none of that there any more.
    over: BTreeSet<Key>,
    /// By a page that plays, and not by a hand: nothing to take back.
    motor: bool,
    /// Since the last thing this person saved, so undo takes it back first.
    fresh: bool,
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

fn called_so(doc: Tree<'_>, n: NodeId) -> Option<&str> {
    doc.get::<crate::facet::Name>(n).and_then(|x| x.text.constant()).and_then(Value::as_str)
}

/// The node of `#7` or `#7.size.w`.
fn id_in(s: &str) -> Option<NodeId> {
    s.split('.').next().filter(|s| s.starts_with('#'))?.parse().ok()
}

impl<'a> Book<'a> {
    fn of(doc: Tree<'a>) -> Self {
        Book { doc, pages: RefCell::default() }
    }

    /// The one thing called `name` on `page`, or beside all pages. A param goes before a shape of the same name.
    fn named(&self, page: Option<NodeId>, name: &str) -> Result<NodeId, String> {
        let doc = self.doc;
        let found = self.pages.borrow_mut().entry(page).or_insert_with(|| {
            let mut all: BTreeMap<String, Vec<NodeId>> = BTreeMap::new();
            let mut todo: Vec<NodeId> = match page {
                Some(p) => doc.children(p).to_vec(),
                None => doc.roots().iter().copied().filter(|r| doc.live(*r).is_some_and(|n| n.ty.name() == "let")).collect(),
            };
            while let Some(n) = todo.pop() {
                if let Some(name) = called_so(doc, n).filter(|_| doc.is_live(n)) {
                    all.entry(name.to_owned()).or_default().push(n);
                }
                if !n.is_expanded() {
                    todo.extend(doc.children(n).iter().copied().filter(|c| !c.is_expanded()));
                }
            }
            all
        }).get(name).cloned().unwrap_or_default();
        let lets: Vec<NodeId> = found.iter().copied().filter(|&n| doc.live(n).is_some_and(|x| x.ty.name() == "let")).collect();
        match (lets.as_slice(), found.as_slice()) {
            ([one], _) | ([], [one]) => Ok(*one),
            ([], []) if page.is_some() => self.named(None, name).map_err(|_| format!("nothing on the page is called {name:?}")),
            ([], []) => Err(format!("nothing is called {name:?}")),
            _ => Err(format!("{} things on the page are called {name:?}: give one another name, or write its id", found.len().max(lets.len()))),
        }
    }
}

/// The leaf that `key` names: `pitch`, `bar.fill`, `#7`, `#7.size.w`, `slider.level`.
fn leaf(book: &Book<'_>, page: Option<NodeId>, key: &str) -> Result<Leaf, String> {
    let doc = book.doc;
    let (node, attr) = if key.starts_with('#') {
        let (id, attr) = key.split_once('.').map_or((key, None), |(a, b)| (a, Some(b)));
        let id: NodeId = id.parse().map_err(|_| format!("{id:?} is no id"))?;
        doc.live(id).ok_or_else(|| format!("{id} is gone"))?;
        (id, attr)
    } else {
        // The longest name goes first: a name may have dots in it.
        let cuts = std::iter::once(key.len()).chain(key.rmatch_indices('.').map(|(i, _)| i));
        let mut why = String::new();
        let hit = cuts.into_iter().find_map(|i| book.named(page, &key[..i]).map(|n| (n, key.get(i + 1..))).map_err(|e| why = e).ok());
        hit.ok_or(why)?
    };
    let ty = doc.live(node).ok_or_else(|| format!("{node} is gone"))?.ty;
    let Some(attr) = attr else {
        return match ty.name() {
            "let" => Ok(Leaf { node, path: "let.value".parse().expect("declared") }),
            t => Err(format!("{key} is a {t}: say which of its properties, as {key}.x")),
        };
    };
    // A placed part's inputs are its entity's, whatever they are called.
    if ty.name() == "use"
        && let Some(entity) = crate::expand::use_entity(doc, node)
        && let Some(def) = crate::expand::linked_definition(doc, entity)
        && let Ok(inputs) = crate::definition::inputs_of(doc, def)
        && let Some(i) = inputs.iter().find(|i| i.name == attr.strip_prefix("args.").unwrap_or(attr))
    {
        return Ok(Leaf { node: entity, path: LeafPath::new(FacetKind::Args, &i.name).map_err(|e| e.to_string())? });
    }
    let attr = CSS.iter().find(|(c, _)| *c == attr).map_or(attr, |(_, ours)| ours);
    let dims = page.or_else(|| composition::composition_of(doc, node)).and_then(|p| composition::dims(doc, p)).unwrap_or(composition::Dims::Two);
    let (kind, field) = markup::leaf(ty, attr, dims)?;
    Ok(Leaf { node, path: LeafPath::new(kind, &field).map_err(|e| e.to_string())? })
}

fn finite(v: &Value) -> bool {
    match v {
        Value::Vec2(all) => all.iter().all(|x| x.is_finite()),
        Value::Vec3(all) => all.iter().all(|x| x.is_finite()),
        v => v.as_f64().is_none_or(f64::is_finite),
    }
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
        Some(s) if s.expr().is_some() => return Err(if s.expr().is_some_and(|e| e.to_string().starts_with('@')) { "it has a colour of the theme (@name), which a step cannot take it from: give it a param, and set that" } else { "a formula works it out: set what the formula reads" }.into()),
        Some(s) if markup::kind_of(leaf.path.facet, leaf.path.field) == crate::value::ValueKind::Any => s.constant().map_or(crate::value::ValueKind::Any, Value::kind),
        _ => markup::kind_of(leaf.path.facet, leaf.path.field),
    };
    let known = || if names.is_empty() { String::new() } else { format!("; its values with a name: {}", names.keys().map(String::as_str).collect::<Vec<_>>().join(", ")) };
    let slot = markup::slot(kind, names.get(raw).map_or(raw, String::as_str), &Names::default());
    if kind == crate::value::ValueKind::Color && !matches!(slot, Ok(Slot::Const(_))) {
        return Err(format!("{raw:?}: a step sets a colour as #rrggbb or #rrggbbaa, not by a name or one of the theme{}", known()));
    }
    match slot.map_err(|e| e + &known())? {
        Slot::Const(v) if !finite(&v) => Err(format!("{raw:?} is no number to go to")),
        Slot::Const(v) => Ok(v),
        _ => Err(format!("{raw:?} is a formula: a text sets values")),
    }
}

/// One thing a text says that it changes: what, to what, what it is called, and its pace. `reads`: the nodes that say so.
fn change(book: &Book<'_>, page: Option<NodeId>, key: &str, raw: &str, reads: &mut BTreeSet<NodeId>) -> Result<(Key, Value, String, f64), String> {
    let doc = book.doc;
    // Also of what is gone: it can come back.
    reads.extend([key, raw].into_iter().filter_map(id_in));
    if key == "time" {
        let p = page.ok_or("no page is shown whose time it could be")?;
        if let Some(t) = raw.parse::<f64>().ok().filter(|t| *t >= 0. && t.is_finite()) {
            return Ok((Key::Time(p), Value::Number(t), key.into(), 1.));
        }
        let it = clip(doc, p, raw)?;
        reads.insert(it);
        reads.extend(doc.children(it).iter().copied());
        return Ok((Key::Time(p), Value::Number(time::start(doc, it) + time::length(&time::keys(doc, it))), key.into(), 1.));
    }
    let l = leaf(book, page, key)?;
    reads.insert(l.node);
    if l.path.facet == FacetKind::Args && let Some(def) = crate::expand::linked_definition(doc, l.node) {
        reads.insert(def);
        reads.extend(crate::definition::inputs_of(doc, def).ok().into_iter().flatten().filter(|i| i.name == l.path.field).map(|i| i.spec));
    }
    Ok((Key::Leaf(l), value(doc, l, raw)?, called(book, page, l), knob(doc, l).1))
}

/// The clip of `page`'s timeline that `name` says, by id or name.
fn clip(doc: Tree<'_>, page: NodeId, name: &str) -> Result<NodeId, String> {
    let all = crate::timeline_view::timeline_of(doc, page).map(|line| doc.children(line).to_vec()).unwrap_or_default();
    let id = id_in(name);
    match all.into_iter().filter(|&c| id.map_or_else(|| called_so(doc, c) == Some(name), |id| id == c)).collect::<Vec<_>>()[..] {
        [one] => Ok(one),
        [] => Err("no time in seconds, and no clip of the page".into()),
        _ => Err(format!("several clips of the page are called {name:?}: give one another name, or write its id")),
    }
}

/// The page that `show` names, by id or name.
pub(crate) fn page(doc: Tree<'_>, show: &str) -> Option<NodeId> {
    let comp = |&n: &NodeId| doc.live(n).is_some_and(|x| x.ty.name() == "composition");
    show.parse().ok().filter(comp).or_else(|| doc.roots_named(show).into_iter().find(comp))
}

/// A narrative as steps.
pub fn story(doc: Tree<'_>, narrative: NodeId) -> Story {
    let (mut out, mut shown, mut wrong) = (Story::default(), None, Vec::new());
    let book = Book::of(doc);
    out.reads.insert(narrative);
    // Where the steps with a name end, and which changes go on until one of them.
    let (mut names, mut until) = (BTreeMap::new(), Vec::new());
    for (block, c) in narrative::blocks(doc, narrative) {
        out.reads.insert(block);
        let say = |shown, key: &str, raw: &str, span: (usize, usize), go: Option<&String>, out: &mut Story, wrong: &mut Vec<String>| match change(&book, shown, key, raw, &mut out.reads) {
            Ok((key, value, what, pace)) => out.changes.push(Change { start: span.0, end: span.1, what, to: if matches!(key, Key::Time(_)) { spoken(doc, shown, raw) } else { raw.to_owned() }, go: go.cloned(), key, value, held: false, pace }),
            Err(e) => wrong.push(format!("{key}={raw}: {e}")),
        };
        if c.kind == "view" {
            shown = page(doc, &c.show);
            out.reads.extend(shown.or_else(|| c.show.parse().ok()));
            if shown.is_none() {
                wrong.push(format!("no page is called {:?}", c.show));
            }
            let n = out.steps.len();
            for (k, v) in &c.set {
                say(shown, k, v, (n, n), None, &mut out, &mut wrong);
            }
        }
        let units: Vec<u16> = c.text.encode_utf16().collect();
        let mut gos: Vec<&narrative::Mark> = c.marks.iter().filter(|m| m.kind == "go" && m.start < m.end).collect();
        gos.sort_by_key(|m| (m.start, std::cmp::Reverse(m.end)));
        for (i, m) in gos.iter().enumerate() {
            let inner = |of: &narrative::Mark, j: usize| gos[j + 1..].iter().any(|x| x.start >= of.start && x.end <= of.end);
            let n = out.steps.len();
            let long = if inner(m, i) { gos[i + 1..].iter().enumerate().filter(|(j, x)| x.end <= m.end && !inner(x, i + 1 + j)).count() } else { 1 };
            let (first, mut errors) = (out.changes.len(), std::mem::take(&mut wrong));
            for (k, v) in m.set.iter().filter(|(k, _)| !WORDS.contains(&k.as_str())) {
                say(shown, k, v, (n, n + long), m.id.as_ref(), &mut out, &mut errors);
            }
            for id in m.focus.iter().flat_map(|f| f.split_whitespace()).filter_map(id_in) {
                out.reads.insert(id);
                if !doc.is_live(id) {
                    errors.push(format!("focus={id}: that is gone"));
                }
            }
            if let Some(name) = m.set.get("as") && names.insert(name.clone(), n + long).is_some() {
                errors.push(format!("as={name}: two steps are called that"));
            }
            if let Some(to) = m.set.get("until").filter(|to| m.set.get("as") == Some(to)) {
                errors.push(format!("until={to}: that is this step"));
            } else if let Some(to) = m.set.get("until") {
                until.push((first..out.changes.len(), to.clone(), n));
            }
            // What a step brings into sight, those in it do too, but for what they say themselves.
            let around: Vec<_> = gos[..=i].iter().filter(|x| x.start <= m.start && m.end <= x.end && x.focus.is_some()).collect();
            if long == 1 && !inner(m, i) {
                out.steps.push(Step { id: m.id.clone().unwrap_or_default(), block, words: String::from_utf16_lossy(units.get(m.start..m.end).unwrap_or_default()), page: shown, focus: around.last().and_then(|m| m.focus.clone()), says: String::new(), errors });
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
    for (i, c) in out.changes.iter().enumerate() {
        out.of.entry(c.key).or_default().push(i);
    }
    if let Some(last) = out.steps.last_mut() {
        last.errors.append(&mut wrong);
    }
    out
}

/// The names in `blocks` as ids, so that they still say the same when a thing is called something else, and what cannot be found or set.
pub fn resolve(doc: Tree<'_>, blocks: &mut [BlockContent], mut shown: Option<NodeId>, within: Option<NodeId>) -> Vec<String> {
    let (book, mut wrong) = (Book::of(doc), Vec::new());
    let there_is = |id: &str| id.parse().ok().filter(|&n| doc.is_live(n)).map(drop).ok_or_else(|| format!("{id} is gone, or no id"));
    // Also what no text can set: `#7.query.value`.
    let shows = |id: &str| id.split_once('.').and_then(|(n, path)| Some((n.parse::<NodeId>().ok()?, path.parse::<LeafPath>().ok()?))).is_some_and(|(n, path)| doc.live(n).is_some_and(|n| n.ty.spec().allows(path.facet)));
    let there: Vec<BlockContent> = within.map(|n| narrative::blocks(doc, n).into_iter().map(|(_, c)| c).collect()).unwrap_or_default();
    let known: BTreeSet<String> = there.iter().chain(blocks.iter()).flat_map(|c| &c.marks).filter_map(|m| m.set.get("as").cloned()).collect();
    for c in blocks {
        let node = |shown, name: &str| -> Result<String, String> { if name.starts_with('#') { there_is(name).map(|()| name.to_owned()) } else { book.named(shown, name).map(|n| n.to_string()) } };
        let sets = |shown, sets: &mut Sets, wrong: &mut Vec<String>| {
            for (k, v) in sets.iter() {
                let why = match k.as_str() {
                    "as" => Ok(()),
                    "until" if known.contains(v) => Ok(()),
                    "until" => Err("no step has that name: give one as=".to_owned()),
                    _ => change(&book, shown, k, v, &mut BTreeSet::new()).map(drop),
                };
                if let Err(e) = why {
                    wrong.push(format!("{k}={v}: {e}"));
                }
            }
            *sets = std::mem::take(sets).into_iter().map(|(k, v)| match k.as_str() {
                "time" if v.parse::<f64>().is_err() => (k, shown.and_then(|p| clip(doc, p, &v).ok()).map_or(v, |c| c.to_string())),
                "time" | "until" | "as" => (k, v),
                _ => (leaf(&book, shown, &k).map_or(k, |l| l.to_string()), v),
            }).collect();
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
            if let Some(t) = m.target.as_mut().filter(|_| m.kind == "value") {
                match if shows(t) { Ok(t.clone()) } else { leaf(&book, shown, t).map(|l| l.to_string()) } {
                    Ok(l) => *t = l,
                    Err(e) => wrong.push(e),
                }
            }
        }
    }
    wrong
}

fn name(book: &Book<'_>, page: Option<NodeId>, n: NodeId) -> String {
    called_so(book.doc, n).filter(|s| !s.is_empty() && !s.contains(char::is_whitespace) && !RESERVED.contains(s) && book.named(page, s) == Ok(n)).map_or(n.to_string(), str::to_owned)
}

/// What `time` is set to, as people read it: a clip by its name, where that finds it.
fn spoken(doc: Tree<'_>, page: Option<NodeId>, raw: &str) -> String {
    let name = id_in(raw).and_then(|c| called_so(doc, c));
    name.filter(|n| page.is_some_and(|p| n.parse::<f64>().is_err() && clip(doc, p, n).is_ok_and(|c| c.to_string() == raw))).unwrap_or(raw).to_owned()
}

/// What a leaf is called where people read it, the shortest that finds it again: `pitch`, `bar.fill`.
fn called(book: &Book<'_>, page: Option<NodeId>, l: Leaf) -> String {
    let doc = book.doc;
    let (path, node) = (l.path.to_string(), if l.path.facet == FacetKind::Args { composition::figures_of(doc, l.node).into_iter().find(|u| composition::composition_of(doc, *u) == page).unwrap_or(l.node) } else { l.node });
    let node = name(book, page, node);
    let short = CSS.iter().find(|(_, ours)| *ours == path).map(|(c, _)| *c).or(path.rsplit('.').next());
    let words = [Some(node.clone()), short.map(|s| format!("{node}.{s}")), Some(format!("{node}.{path}"))];
    words.into_iter().flatten().find(|w| leaf(book, page, w) == Ok(l)).unwrap_or(l.to_string())
}

/// The other way than `resolve`: ids as names, where a name finds the same.
pub(crate) fn speak(doc: Tree<'_>, blocks: &mut [BlockContent]) {
    let (book, mut shown) = (Book::of(doc), None);
    for c in blocks {
        let node = |shown, id: &str| id.parse().map_or(id.to_owned(), |n| name(&book, shown, n));
        let sets = |shown, sets: &mut Sets| *sets = std::mem::take(sets).into_iter().map(|(k, v)| match k.as_str() {
            "time" => (k, spoken(doc, shown, &v)),
            id if id.starts_with('#') => (leaf(&book, shown, id).map_or(k, |l| called(&book, shown, l)), v),
            _ => (k, v),
        }).collect();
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
            m.target = m.target.take().map(|t| if m.kind == "value" { leaf(&book, shown, &t).map_or(t, |l| called(&book, shown, l)) } else { all(shown, &t) });
            sets(shown, &mut m.set);
        }
    }
}

impl Change {
    /// Whether it has begun at `at`: of a step, once the reader is in it.
    fn begun(&self, at: Place) -> bool {
        self.start < at.n || self.start == at.n && (at.far > 0. || self.start == self.end)
    }
}

/// The nodes an op touches.
pub(crate) fn touched(op: &Op) -> [Option<NodeId>; 2] {
    match op {
        Op::Create { id, parent, .. } | Op::Reparent { id, parent, .. } => [Some(*id), *parent],
        Op::Delete { id } | Op::Reorder { id, .. } | Op::Set { id, .. } | Op::AddFacet { id, .. } | Op::RemoveFacet { id, .. } => [Some(*id), None],
        Op::Solve { leaf, .. } => [Some(leaf.node), None],
        Op::Link { .. } | Op::Unlink { .. } => [None, None],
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

    /// What `key` is at `at`: each change that has begun lies over what is beneath it, as far as it has come, and what was tried over those that had begun
    /// by then. `None`: nothing says anything of it.
    fn worth(&self, key: Key, at: Place, tried: Option<(Place, &Value)>, beneath: &dyn Fn() -> Option<Value>) -> Option<Value> {
        let (mut v, mut tried) = (None, tried);
        for c in self.of.get(&key).into_iter().flatten().map(|&i| &self.changes[i]).filter(|c| c.begun(at)) {
            if let Some((_, t)) = tried.take_if(|(p, _)| !c.begun(*p)) {
                v = Some(t.clone());
            }
            let u = Self::come(c, at);
            // What has nothing between is the new one as soon as it has begun; what goes on until here is let go of.
            if c.held && u >= 1. {
                continue;
            }
            v = match v.or_else(beneath).filter(|_| u < 1. && graded(&c.value)) {
                Some(under) => time::lerp(&under, &c.value, u).or(Some(under)),
                None => Some(c.value.clone()),
            };
        }
        tried.map(|(_, t)| t.clone()).or(v)
    }

    /// Whether the text says at `at` what `key` is. Of a page's time it always does, if it does anywhere: it is 0 until then.
    fn sets(&self, key: Key, at: Place) -> bool {
        self.of.get(&key).is_some_and(|of| matches!(key, Key::Time(_)) || of.iter().map(|&i| &self.changes[i]).any(|c| c.begun(at) && !(c.held && Self::come(c, at) >= 1.)))
    }

    /// Whether what was tried is still what is seen at `at`: not before it was, nor where a later change has taken it, or one it lies over has let go.
    fn holds(&self, t: &Tried, at: Place) -> bool {
        let gone = |c: &Change| Self::come(c, at) >= 1. && if c.begun(t.at) { c.held && Self::come(c, t.at) < 1. } else { c.begun(at) };
        t.at <= at && !t.values.keys().filter_map(|k| self.of.get(k)).flatten().any(|&i| gone(&self.changes[i]))
    }

    /// The same place once the text is `new`: in the step the reader is in, wherever that is now, or else at the end of the last one before it that is still there.
    fn moved(&self, new: &Story, at: Place) -> Place {
        let now = |n: usize| self.steps.get(n).and_then(|s| new.steps.iter().position(|x| x.id == s.id));
        match now(at.n).filter(|_| at.far > 0.) {
            Some(n) => Place { n, ..at },
            None => Place { n: (0..at.n).rev().find_map(now).map_or(0, |n| n + 1), far: 0. },
        }
    }

    /// How long step `n` is shown to happen: as long as what is slowest in it.
    fn seconds(&self, n: usize, seen: &dyn Fn(Key, Place) -> Option<Value>) -> f64 {
        let slow = self.changes.iter().filter(|c| c.pace > 0. && c.start <= n && c.end > n).filter_map(|c| {
            let at = |far| seen(c.key, Place { n, far })?.as_f64();
            Some((at(1.)? - at(0.)?).abs() / c.pace)
        });
        slow.fold(0., f64::max).max(if self.changes.iter().any(|c| c.pace <= 0. && c.end > c.start && c.start <= n && c.end > n) { STEP } else { 0. })
    }
}

impl StoreCore {
    /// What stands without the text: what a clip gives, or the document. A page's time is 0 there: where its playhead happens to be is not the text's.
    fn unread(&self, key: Key) -> Option<Value> {
        match key {
            Key::Leaf(l) => self.reactive.beneath(l, ProducerId::READING).or_else(|| match Tree::of(&self.docs).leaf(l.node, l.path) {
                Some(s) => s.constant().cloned(),
                // A facet it has not got: as it would be with it.
                None => l.path.facet.default_facet().get(l.path.field).and_then(|s| s.constant().cloned()),
            }),
            Key::Time(_) => Some(Value::Number(0.)),
        }
    }

    /// What is seen of `key` at a place, by the text and what was tried.
    fn seen(&self, r: &Reading, key: Key, at: Place) -> Option<Value> {
        r.story.worth(key, at, r.last(key), &|| self.unread(key)).or_else(|| self.unread(key))
    }

    /// Come to step `n` of a narrative: −1 is before the first, one past the last is the end. The step, if it is one, and how many seconds it takes.
    pub fn read_to(&mut self, narrative: NodeId, n: i64, how: How) -> Result<(Option<Step>, f64), String> {
        let new = match &self.reading {
            Some(r) if r.narrative == narrative => None,
            _ => Some(story(Tree::of(&self.docs), narrative)),
        };
        let story = new.as_ref().or(self.reading.as_ref().map(|r| &*r.story)).expect("one of them");
        let all = story.steps.len();
        if n > all as i64 {
            return Err(format!("{narrative} has {all} steps"));
        }
        let to = usize::try_from(n).unwrap_or(0);
        let step = usize::try_from(n).ok().and_then(|n| story.steps.get(n).cloned());
        if let Some(story) = new {
            self.stop_reading();
            self.reads += 1;
            let said = Arc::new(self.reactive.published_by(ProducerId::QUERIES));
            self.reading = Some(Reading { narrative, run: self.reads, said, story: Arc::new(story), at: Place { n: 0, far: 0. }, going: None, tried: Vec::new(), plays: BTreeSet::new(), stale: false });
        }
        let r = self.reading.as_mut().expect("just set");
        let end = Place { n: to, far: 1. };
        r.at = match how {
            How::At(far) => Place { n: to, far: if n < 0 { 0. } else { far.clamp(0., 1.) } },
            How::On if step.is_some() && r.at < end => r.at,
            _ => Place { n: to, far: 0. },
        };
        r.going = None;
        r.settle();
        let r = self.reading.as_ref().expect("just set");
        let secs = if step.is_some() { r.story.seconds(to, &|k, at| self.seen(r, k, at)) } else { 0. };
        if step.is_some() && !matches!(how, How::At(_)) {
            let r = self.reading.as_mut().expect("just set");
            if secs > 0. { r.going = Some((r.at.along(), end.along(), secs, None)) } else { r.at = end }
        }
        self.show_reading();
        Ok((step, secs))
    }

    /// Nothing is read any more: the pages are as the document has them, and stand at their own time.
    pub fn stop_reading(&mut self) {
        if self.reading.take().is_some() {
            self.lay_times(BTreeMap::new());
            self.lay(BTreeMap::new());
        }
    }

    /// What a leaf that the text holds is without it. `None`: the text does not hold it. For what is to be saved.
    pub fn beneath_text(&self, l: Leaf) -> Option<Option<Value>> {
        self.reactive.driven_by(l, ProducerId::READING).then(|| self.unread(Key::Leaf(l)))
    }

    /// The text's values, and what the constraints make of them from where the document has things: not from what was shown before.
    fn lay(&mut self, leaves: BTreeMap<Leaf, Value>) {
        if self.gesture.is_none() && self.reactive.published_by(ProducerId::READING) != leaves {
            self.reactive.clear_live_solve(Tree::of(&self.docs));
        }
        self.program_event();
        self.reactive.publish(Tree::of(&self.docs), ProducerId::READING, leaves);
        self.settle(crate::SettleMode::Live { clusters: true });
    }

    /// What the constraints come to by this transaction, if a text is read: worked out on a store that is as if no one read. There the programs have not yet
    /// said anything else of what they are given now; those that the text had given something else are as they were before it.
    /// `None`: nothing is read, and it is worked out as ever.
    pub(crate) fn unread_solve(&self, input: &TransactionInput) -> Option<(Vec<Op>, Option<SolverSummary>)> {
        let said = self.reading.as_ref()?.said.clone();
        let mut s = self.scratch();
        s.reactive.due.clear();
        s.stop_reading();
        while let due = std::mem::take(&mut s.reactive.due) && !due.is_empty() {
            let before = said.iter().filter(|(l, _)| due.contains_key(&l.node) && Tree::of(&s.docs).is_live(l.node));
            let before: BTreeMap<Leaf, Value> = before.filter(|(l, v)| s.reactive.read(Tree::of(&s.docs), **l).as_ref() != Some(v)).map(|(l, v)| (*l, v.clone())).collect();
            if before.is_empty() {
                break;
            }
            s.publish_delta(ProducerId::QUERIES, before, &[]);
        }
        // What a hand holds is solved from where it was held.
        let doc = Tree::of(&self.docs);
        s.fingers = self.fingers.clone();
        for (l, v) in self.reactive.live_solve_preview() {
            if self.clusters.by_node.get(&l.node).is_some_and(|c| s.fingers.iter().any(|f| self.clusters.by_node.get(&f.node) == Some(c))) {
                s.reactive.preview_live_solve(doc, *l, v.clone());
            }
        }
        // As it stands there it has been solved: only what this transaction moves is solved again.
        for c in s.clusters.list.to_vec() {
            s.pose(&c);
        }
        let input = TransactionInput { idempotency_key: None, exact: false, ..input.clone() };
        // What only the text brings in is not there: then nothing is solved.
        let Ok(done) = s.apply_now(input) else { return Some(Default::default()) };
        Some((s.history.past.pop().map(|tx| tx.derived_ops).unwrap_or_default(), done.solver))
    }

    /// Which narrative is read.
    pub fn read_now(&self) -> Option<NodeId> {
        self.reading.as_ref().map(|r| r.narrative)
    }

    /// Where its reader is, or is on the way to: a step, and how far through it.
    pub fn read_place(&self, narrative: NodeId) -> Option<(usize, f64)> {
        let r = self.reading.as_ref().filter(|r| r.narrative == narrative)?;
        Some(r.going.map_or((r.at.n, r.at.far), |(_, to, ..)| (to as usize - 1, 1.)))
    }

    pub fn is_reading(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| r.going.is_some())
    }

    /// The whole of what the text lays over the pages where the reader is: first their times, for the clips are what some of it lies over, then the values.
    pub(crate) fn show_reading(&mut self) {
        let Some(laid) = self.times_read() else { return };
        self.lay_times(laid);
        self.lay(self.leaves_read());
    }

    /// What the text says and what was tried over it, from what lies beneath now, and the clocks of the pages it drives.
    fn leaves_read(&self) -> BTreeMap<Leaf, Value> {
        let r = self.reading.as_ref().expect("it is read");
        let doc = Tree::of(&self.docs);
        let mut leaves = BTreeMap::new();
        for key in r.story.of.keys().chain(r.tried.iter().flat_map(|t| t.values.keys())) {
            if let Key::Leaf(l) = *key && doc.is_live(l.node) && !leaves.contains_key(&l) {
                leaves.extend(r.story.worth(*key, r.at, r.last(*key), &|| self.unread(*key)).map(|v| (l, v)));
            }
        }
        for (&p, &t) in &self.laid {
            if let Some(c) = self.clock_of(p) {
                leaves.insert(Leaf { node: c, path: clock("t") }, Value::Number(t));
                leaves.insert(Leaf { node: c, path: clock("playing") }, Value::Bool(r.plays.contains(&p)));
            }
        }
        leaves
    }

    /// Whoever changes what a text lies over shows the text again: after each call, what is shown is what it comes to now.
    #[cfg(feature = "differential")]
    pub(crate) fn check_reading(&self, after: &str) {
        if self.reading.is_some() && !self.batch {
            assert_eq!(Some(&self.laid), self.times_read().as_ref(), "the times are as before `{after}`");
            assert_eq!(self.reactive.published_by(ProducerId::READING), self.leaves_read(), "the text is laid as before `{after}`");
        }
    }

    /// The time of each page the text drives, where the reader is.
    fn times_read(&self) -> Option<BTreeMap<NodeId, f64>> {
        let r = self.reading.as_ref()?;
        let doc = Tree::of(&self.docs);
        // A ruler that is dragged now says it itself.
        let hand = |p: NodeId| self.clock_of(p).and_then(|c| self.reactive.gesture_preview().get(&Leaf { node: c, path: clock("t") })?.as_f64());
        let (mut laid, mut todo) = (BTreeMap::new(), Vec::new());
        // The pages in the order the text drives them.
        for key in r.story.changes.iter().map(|c| c.key).chain(r.tried.iter().flat_map(|t| t.values.keys().copied())) {
            if let Key::Time(p) = key && doc.is_live(p) && !laid.contains_key(&p) && let Some(t) = hand(p).or_else(|| self.seen(r, key, r.at)?.as_f64()) {
                laid.insert(p, t);
                todo.push(p);
            }
        }
        // What a page shows goes with it, but for what has a time of its own here.
        todo.reverse();
        while let Some(p) = todo.pop() {
            for q in self.embed_topology.shows(p) {
                if !laid.contains_key(&q) {
                    laid.insert(q, hand(q).unwrap_or(laid[&p]));
                    todo.push(q);
                }
            }
        }
        Some(laid)
    }

    /// The pages stand at these times and not at their own.
    fn lay_times(&mut self, laid: BTreeMap<NodeId, f64>) {
        let was = std::mem::replace(&mut self.laid, laid);
        let own = |p: &NodeId| self.times.get(p).copied().unwrap_or(0.);
        let moved: Vec<NodeId> = was.keys().chain(self.laid.keys()).copied().collect::<BTreeSet<_>>().into_iter().filter(|p| was.get(p).copied().unwrap_or_else(|| own(p)) != self.playhead(*p)).collect();
        if !moved.is_empty() {
            self.program_event();
            self.playhead_epoch += 1;
            self.resample_running(Some(&moved));
            self.settle(crate::SettleMode::Live { clusters: true });
        }
    }

    /// Whether the text says what time it is on `page`.
    pub fn time_is_read(&self, page: NodeId) -> bool {
        self.laid.contains_key(&page)
    }

    /// Someone put `page` at `t` while the text says its time, or it plays (`motor`).
    pub(crate) fn try_time(&mut self, page: NodeId, t: f64, motor: bool) {
        let Some(r) = self.reading.as_mut() else { return };
        let key = Key::Time(page);
        match r.tried.iter_mut().rfind(|l| l.values.contains_key(&key)).filter(|l| motor && l.motor) {
            Some(last) => *last.values.get_mut(&key).expect("it has it") = Value::Number(t),
            None => self.tried_now([(key, Value::Number(t))].into(), motor),
        }
        self.show_reading();
    }

    fn tried_now(&mut self, values: BTreeMap<Key, Value>, motor: bool) {
        let Some(r) = &self.reading else { return };
        let over = self.over(&r.story, r.at, &r.tried, &values);
        let at = r.at;
        self.reading.as_mut().expect("read").tried.push(Tried { at, values, over, motor, fresh: !motor });
    }

    /// What `story` has set at `at` of these, or of what was `tried` and any of them were part of.
    fn over(&self, story: &Story, at: Place, tried: &[Tried], values: &BTreeMap<Key, Value>) -> BTreeSet<Key> {
        let mut over: BTreeSet<Key> = tried.iter().filter(|t| values.keys().any(|k| t.values.contains_key(k))).flat_map(|t| t.over.iter().copied()).collect();
        for k in values.keys() {
            match k {
                Key::Leaf(_) => over.extend(story.sets(*k, at).then_some(*k)),
                // Its own, or that of a page it is shown from.
                Key::Time(p) => over.extend(story.of.keys().filter(|k| matches!(k, Key::Time(q) if q == p || self.embed_topology.shown_from(*q).contains(p)))),
            }
        }
        over
    }

    /// Let `page` play from where the text has it or from `t`, or hold it there.
    pub(crate) fn play_read(&mut self, page: NodeId, on: bool, from: Option<f64>) {
        let t = from.unwrap_or_else(|| self.playhead(page));
        let Some(r) = self.reading.as_mut() else { return };
        if (if on { r.plays.insert(page) } else { r.plays.remove(&page) }) || from.is_some() {
            self.try_time(page, t, true);
        }
    }

    /// For an action that begins now and ends later.
    pub(crate) fn began(&self) -> Option<Began> {
        self.reading.as_ref().map(|r| Began { read: r.clone(), pages: self.laid.keys().copied().collect(), over: BTreeSet::new() })
    }

    /// For what is still to come of an action that was tried just now: it is tried too.
    pub(crate) fn began_tried(&self) -> Option<Began> {
        self.began().map(|b| Began { over: b.read.tried.last().map(|t| t.over.clone()).unwrap_or_default(), ..b })
    }

    /// Whether an action that began then is tried, if it changes these.
    pub(crate) fn is_said(&self, b: &Began, leaves: impl Iterator<Item = Leaf>) -> bool {
        !self.over(&b.read.story, b.read.at, &b.read.tried, &leaves.map(|l| (Key::Leaf(l), Value::Bool(true))).collect()).is_empty()
    }

    /// What a person changes in one action, before any of it is written. Where the text has set any of these, all of it is tried and nothing is
    /// written: whether that is so.
    pub fn try_values(&mut self, values: impl IntoIterator<Item = (Leaf, Value)>) -> bool {
        self.try_since(self.began(), values)
    }

    /// `try_values`, of an action that began then. If that text is no longer read, or the reader is where it would not be seen, nothing comes of it.
    pub(crate) fn try_since(&mut self, began: Option<Began>, values: impl IntoIterator<Item = (Leaf, Value)>) -> bool {
        let Some(b) = began else { return false };
        let clocks: BTreeMap<NodeId, NodeId> = b.pages.iter().filter_map(|&p| Some((self.clock_of(p)?, p))).collect();
        let key = |l: Leaf| match clocks.get(&l.node) {
            Some(&p) if l.path == clock("t") => Some(Key::Time(p)),
            _ => (!l.node.is_session()).then_some(Key::Leaf(l)),
        };
        let values: BTreeMap<Key, Value> = values.into_iter().filter_map(|(l, v)| Some((key(l)?, v))).collect();
        let mut over = self.over(&b.read.story, b.read.at, &b.read.tried, &values);
        over.extend(b.over);
        if over.is_empty() {
            return false;
        }
        self.program_event();
        self.edited(values.keys().filter_map(|k| match k { Key::Leaf(l) => Some(*l), _ => None }).collect::<Vec<_>>().into_iter());
        if let Some(r) = self.reading.as_mut().filter(|r| r.run == b.read.run) {
            r.tried.push(Tried { at: b.read.story.moved(&r.story, b.read.at), values, over, motor: false, fresh: true });
            r.settle();
        }
        self.show_reading();
        true
    }

    /// `try_values`, of ops that would do nothing but write values, and could. To take a formula away is more than that.
    pub(crate) fn tries(&mut self, ops: &[Op]) -> bool {
        if self.reading.is_none() {
            return false;
        }
        let doc = Tree::of(&self.docs);
        let value = |op: &Op| match op {
            Op::Set { id, path, slot: Slot::Const(v) } if doc.leaf(*id, *path).is_some_and(|s| s.expr().is_none()) => Some((Leaf { node: *id, path: *path }, v.clone())),
            _ => None,
        };
        let Some(values) = ops.iter().map(value).collect::<Option<Vec<_>>>() else { return false };
        let version = self.docs.authored.version();
        self.docs.begin();
        let good = ops.iter().enumerate().all(|(i, op)| crate::op::apply_op(&mut self.docs, i, op, version).is_ok());
        self.docs.rollback();
        good && self.try_values(values)
    }

    pub fn can_untry(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| r.tried.iter().any(|t| t.fresh))
    }

    /// Take back what was tried last, if nothing was saved since, with what a page that played went on to from there. Undo asks this first.
    pub fn untry(&mut self) -> bool {
        let Some((r, i)) = self.reading.as_mut().and_then(|r| { let i = r.tried.iter().rposition(|t| t.fresh)?; Some((r, i)) }) else { return false };
        let last = r.tried.remove(i);
        let mut n = 0..;
        r.tried.retain(|t| n.next() < Some(i) || !(t.motor && t.values.keys().any(|k| last.values.contains_key(k))));
        r.settle();
        self.show_reading();
        true
    }

    /// What is being read, a frame on.
    pub(crate) fn advance_reading(&mut self, now: f64) {
        let Some(r) = self.reading.as_mut() else { return };
        let Some((from, to, secs, began)) = r.going.as_mut() else { return };
        let u = ((now - *began.get_or_insert(now)) / *secs).clamp(0., 1.);
        let x = *from + (*to - *from) * u;
        r.at = if u >= 1. { Place { n: *to as usize - 1, far: 1. } } else { Place { n: x as usize, far: x.fract() } };
        if u >= 1. {
            r.going = None;
        }
        r.settle();
        self.show_reading();
    }

    /// A person here saved something, or did it again: that is what they did last.
    pub(crate) fn saved_reading(&mut self) {
        self.reading.iter_mut().flat_map(|r| &mut r.tried).for_each(|t| t.fresh = false);
    }

    /// A transaction did this, within it.
    pub(crate) fn note_reading<'a>(&mut self, mut ops: impl Iterator<Item = &'a Op>) {
        let Some(r) = self.reading.as_mut() else { return };
        r.stale |= ops.any(|op| touched(op).into_iter().flatten().any(|n| r.story.reads.contains(&n)));
    }

    /// The transaction has closed, or the last of a batch. If the text that is read was made of any of it, it is made again, and the reader stays where they
    /// were in it; and what lies beneath it may be another.
    pub(crate) fn read_again(&mut self) {
        let Some(r) = self.reading.as_mut().filter(|_| !self.batch) else { return };
        if std::mem::take(&mut r.stale) {
            let doc = Tree::of(&self.docs);
            if !doc.is_live(r.narrative) {
                return self.stop_reading();
            }
            let new = story(doc, r.narrative);
            let to = |at| r.story.moved(&new, at);
            let at = to(r.at);
            // On its way to a step that is still there, it goes on from where it is, in the time that is left.
            r.going = r.going.and_then(|(from, end, secs, _)| {
                let goal = Some(to(Place { n: end as usize - 1, far: 1. })).filter(|p| p.far == 1.)?;
                (at < goal).then_some((at.along(), goal.along(), secs * (end - r.at.along()) / (end - from), None))
            });
            r.at = at;
            r.tried.iter_mut().for_each(|t| t.at = to(t.at));
            r.story = Arc::new(new);
            r.settle();
        }
        self.show_reading();
    }
}

impl Reading {
    /// What was tried last of `key`, and where.
    fn last(&self, key: Key) -> Option<(Place, &Value)> {
        self.tried.iter().rev().find_map(|t| Some((t.at, t.values.get(&key)?)))
    }

    /// What was tried and is not seen here any more, or lies over nothing that the text sets, is let go of, whole.
    fn settle(&mut self) {
        let (story, at) = (&self.story, self.at);
        self.tried.retain(|t| story.holds(t, at) && t.over.iter().any(|k| story.sets(*k, t.at)));
        let tried = &self.tried;
        self.plays.retain(|p| tried.iter().any(|t| t.values.contains_key(&Key::Time(*p))));
    }
}

fn clock(field: &'static str) -> LeafPath {
    LeafPath { facet: FacetKind::Clock, field: field }
}
