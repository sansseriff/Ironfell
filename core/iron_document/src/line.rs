//! Lines of steps (plans/specs/steps-in-the-document.md §1, §2): what happens, one step after another, as nodes of the document. The words of a
//! narrative link to the steps, and change nothing of them.
//!
//! `story` works out what a line comes to: the innermost steps, which a reader goes through one after another, and the changes that lie across them.
//! `lower` is the way in, from what is written (`Said`) to ops; `spell` is the way out.

use crate::composition;
use crate::expr::Leaf;
use crate::facet::{self, Facet, FacetKind, LeafPath, LeafStruct};
use crate::id::NodeId;
use crate::markup::{self, Names};
use crate::narrative::{self, BlockContent, Text};
use crate::op::Op;
use crate::order::OrderKey;
use crate::registry::TypeId;
use crate::value::{Slot, Value, ValueKind};
use crate::{Tree, time};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// What has a meaning of its own between a step's braces: a thing with such a name is written by its id.
const RESERVED: [&str; 6] = ["over", "until", "as", "time", "focus", "show"];

/// The names on a page, looked up as often as one likes: a page is gone through once.
struct Book<'a> {
    doc: Tree<'a>,
    pages: RefCell<BTreeMap<Option<NodeId>, BTreeMap<String, Vec<NodeId>>>>,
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
fn knob(doc: Tree<'_>, leaf: Leaf) -> (BTreeMap<String, String>, f64) {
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

/// Which kind of value a step gives `leaf`, if it can.
fn kind_of(doc: Tree<'_>, leaf: Leaf) -> Result<ValueKind, String> {
    let any = markup::kind_of(leaf.path.facet, leaf.path.field);
    match doc.leaf(leaf.node, leaf.path) {
        Some(s) if s.expr().is_some() => Err(if s.expr().is_some_and(|e| e.to_string().starts_with('@')) { "it has a colour of the theme (@name), which a step cannot take it from: give it a param, and set that" } else { "a formula works it out: set what the formula reads" }.into()),
        Some(s) if any == ValueKind::Any => Ok(s.constant().map_or(ValueKind::Any, Value::kind)),
        _ => Ok(any),
    }
}

/// `raw` as a value of `leaf`'s, if a step can set it.
fn value(doc: Tree<'_>, leaf: Leaf, raw: &str) -> Result<Value, String> {
    let (names, kind) = (knob(doc, leaf).0, kind_of(doc, leaf)?);
    let known = || if names.is_empty() { String::new() } else { format!("; its values with a name: {}", names.keys().map(String::as_str).collect::<Vec<_>>().join(", ")) };
    let slot = markup::slot(kind, names.get(raw).map_or(raw, String::as_str), &Names::default());
    if kind == ValueKind::Color && !matches!(slot, Ok(Slot::Const(_))) {
        return Err(format!("{raw:?}: a step sets a colour as #rrggbb or #rrggbbaa, not by a name or one of the theme{}", known()));
    }
    match slot.map_err(|e| e + &known())? {
        Slot::Const(v) if !finite(&v) => Err(format!("{raw:?} is no number to go to")),
        Slot::Const(v) => Ok(v),
        _ => Err(format!("{raw:?} is a formula: a text sets values")),
    }
}

/// What `v`, as a change keeps it, is for `leaf` now: itself, or what `leaf` has by that name.
fn kept(doc: Tree<'_>, leaf: Leaf, v: &Value) -> Result<Value, String> {
    if !doc.live(leaf.node).is_some_and(|n| n.ty.spec().allows(leaf.path.facet)) {
        return Err("it has no such property".into());
    }
    let kind = kind_of(doc, leaf)?;
    match v {
        Value::Str(s) if kind != ValueKind::Str || knob(doc, leaf).0.contains_key(s) => value(doc, leaf, s),
        v if (kind == ValueKind::Any || kind == v.kind()) && finite(v) => Ok(v.clone()),
        _ => Err("it has values of another kind".into()),
    }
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
    id_in(show).filter(comp).or_else(|| doc.roots_named(show).into_iter().find(comp))
}

fn name(book: &Book<'_>, page: Option<NodeId>, n: NodeId) -> String {
    called_so(book.doc, n).filter(|s| !s.is_empty() && !s.starts_with(['#', '~']) && !s.contains(|c: char| c.is_whitespace() || "=;\"\\{}[]".contains(c)) && !RESERVED.contains(s) && book.named(page, s) == Ok(n)).map_or(n.to_string(), str::to_owned)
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


/// What a text can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key {
    Leaf(Leaf),
    /// A page's own time, along its timeline.
    Time(NodeId),
}

/// One step as a reader comes to it: with no other inside.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub id: NodeId,
    /// The page it is about: its own, or that of the last one before it that has one.
    pub page: Option<NodeId>,
    /// Its own, or that of the step around it.
    pub focus: String,
    /// It goes to a page of its own, and takes no time.
    pub cut: bool,
    /// What it begins to change, as `pitch 3, bar.fill red`.
    pub says: String,
    pub errors: Vec<String>,
}

/// One change that can be made: from the beginning of step `start` it comes, up to the end of the one before `end`; and across `back` it goes.
#[derive(Clone, Debug)]
pub struct Change {
    pub id: NodeId,
    pub step: NodeId,
    pub start: usize,
    pub end: usize,
    pub back: Option<(usize, usize)>,
    /// What it is called: `bar.fill`.
    pub what: String,
    /// To what, as it is written.
    pub to: String,
    pub(crate) key: Key,
    pub(crate) value: Value,
    /// So many of its units a second, at an even pace; 0: whatever it takes.
    pub(crate) pace: f64,
}

/// A line as steps, and what they change, in its order.
#[derive(Clone, Debug, Default)]
pub struct Story {
    pub steps: Vec<Step>,
    pub changes: Vec<Change>,
    /// Which of the innermost steps each step of the line is, or has in it.
    pub spans: BTreeMap<NodeId, (usize, usize)>,
    /// How many of them that take their time lie before each, and before the end.
    pub(crate) counts: Vec<usize>,
    /// Which of the changes are of one thing, in their order.
    pub(crate) of: BTreeMap<Key, Vec<usize>>,
    /// What it was made of: when one of these is another, so may the story be.
    pub reads: BTreeSet<NodeId>,
}

fn ty(name: &str) -> TypeId {
    TypeId::lookup(name).expect("registered type")
}

fn is(doc: Tree<'_>, n: NodeId, name: &str) -> bool {
    doc.live(n).is_some_and(|x| x.ty.name() == name)
}

/// What a `Ref` leaf points at, if anything.
pub(crate) fn ref_of(slot: &Slot) -> Option<NodeId> {
    match slot.constant() {
        Some(Value::Ref(n)) if *n != NodeId::from_raw(0) => Some(*n),
        _ => None,
    }
}

/// What a `Ref` leaf holds for `n`, or for nothing.
pub fn to_ref(n: Option<NodeId>) -> Slot {
    Slot::Const(Value::Ref(n.unwrap_or(NodeId::from_raw(0))))
}

fn text_of(slot: &Slot) -> &str {
    slot.constant().and_then(Value::as_str).unwrap_or_default()
}

/// The line `narrative` speaks of.
pub fn line_of(doc: Tree<'_>, narrative: NodeId) -> Option<NodeId> {
    ref_of(&doc.get::<facet::Narrative>(narrative)?.line).filter(|&l| is(doc, l, "line"))
}

/// The steps in `within` (a line, or a step), each before those in it.
pub fn steps_in(doc: Tree<'_>, within: NodeId) -> Vec<NodeId> {
    doc.descendants(within).into_iter().filter(|&n| is(doc, n, "step")).collect()
}

/// Of each step in `order`: which it is, and the page that is shown once it is met, by the last up to there that goes `to` one.
fn pages(doc: Tree<'_>, order: &[NodeId], to: impl Fn(NodeId) -> Option<NodeId>) -> BTreeMap<NodeId, (usize, Option<NodeId>)> {
    let mut now = None;
    order.iter().enumerate().map(|(i, &s)| { now = to(s).filter(|&p| is(doc, p, "composition")).or(now); (s, (i, now)) }).collect()
}

/// The line that a text speaks of: the one `narrative` has, or that of the first step it names.
pub(crate) fn line_for<'a>(doc: Tree<'_>, narrative: NodeId, said: &[Said], blocks: impl Iterator<Item = &'a BlockContent>) -> Option<NodeId> {
    let of = |id: &str| doc.top_root(id_in(id).filter(|&s| is(doc, s, "step"))?).filter(|&l| is(doc, l, "line"));
    line_of(doc, narrative).or_else(|| said.iter().filter_map(|s| s.id.clone()).chain(blocks.flat_map(BlockContent::links)).find_map(|id| of(&id)))
}

/// The page a step goes to, if it goes to one.
pub fn page_of(doc: Tree<'_>, step: NodeId) -> Option<NodeId> {
    ref_of(&doc.get::<facet::Step>(step)?.page)
}

/// What a change does, and what it is called; or why it can do nothing. `reads`: the nodes that say so, also those that are gone, for they can come back.
fn told(book: &Book<'_>, page: Option<NodeId>, c: &facet::Change, reads: &mut BTreeSet<NodeId>) -> (String, String, Result<(Key, Value, f64), String>) {
    let doc = book.doc;
    let (what, to) = spell_change(book, page, c, true);
    reads.extend(ref_of(&c.of));
    reads.extend(ref_of(&c.value));
    let mut does = || {
        let of = ref_of(&c.of).ok_or("it does not say of what")?;
        doc.live(of).ok_or_else(|| format!("{of} is gone"))?;
        let v = c.value.constant().ok_or("a formula says to what: a step sets values")?;
        if text_of(&c.prop) == "time" {
            let t = match v {
                Value::Number(t) if *t >= 0. && t.is_finite() => *t,
                Value::Ref(k) => {
                    let k = clip(doc, of, &k.to_string())?;
                    reads.extend(doc.children(k).iter().copied());
                    time::start(doc, k) + time::length(&time::keys(doc, k))
                }
                _ => return Err("no time in seconds, and no clip of the page".to_owned()),
            };
            return Ok((Key::Time(of), Value::Number(t), 1.));
        }
        let l = Leaf { node: of, path: text_of(&c.prop).parse().map_err(|e: crate::facet::LeafError| e.to_string())? };
        if l.path.facet == FacetKind::Args && let Some(def) = crate::expand::linked_definition(doc, of) {
            reads.insert(def);
            reads.extend(crate::definition::inputs_of(doc, def).ok().into_iter().flatten().filter(|i| i.name == l.path.field).map(|i| i.spec));
        }
        Ok((Key::Leaf(l), kept(doc, l, v)?, knob(doc, l).1))
    };
    let does = does();
    (what, to, does)
}

struct Walk<'a> {
    book: Book<'a>,
    out: Story,
    /// Of each step, as `pages` says.
    pages: BTreeMap<NodeId, (usize, Option<NodeId>)>,
    /// Which change ends with which step, and in which it goes back.
    ends: Vec<(Option<NodeId>, Option<NodeId>)>,
}

impl Walk<'_> {
    fn step(&mut self, id: NodeId, around: &str) {
        let doc = self.book.doc;
        let s = doc.get::<facet::Step>(id).cloned().unwrap_or_default();
        self.out.reads.insert(id);
        let mut errors = Vec::new();
        let own = ref_of(&s.page);
        self.out.reads.extend(own);
        errors.extend(own.filter(|&p| !is(doc, p, "composition")).map(|p| format!("page={p}: that is gone")));
        let page = self.pages[&id].1;
        let focus = Some(text_of(&s.focus)).filter(|f| !f.is_empty()).unwrap_or(around);
        for f in text_of(&s.focus).split_whitespace().filter_map(|f| f.parse().ok()) {
            self.out.reads.insert(f);
            if !doc.is_live(f) {
                errors.push(format!("focus={f}: that is gone"));
            }
        }
        let first = self.out.steps.len();
        let kids = doc.children(id).to_vec();
        if !kids.iter().any(|&k| is(doc, k, "step")) {
            self.out.steps.push(Step { id, page, focus: focus.to_owned(), cut: own.is_some(), says: String::new(), errors: Vec::new() });
        }
        // What a step changes lies beneath what those in it do.
        let (inner, own): (Vec<_>, Vec<_>) = kids.into_iter().partition(|&k| is(doc, k, "step"));
        let mut mine = Vec::new();
        for k in own {
            if let Some(c) = doc.get::<facet::Change>(k) {
                self.out.reads.insert(k);
                let (what, to, does) = told(&self.book, page, c, &mut self.out.reads);
                match does {
                    Ok((key, value, pace)) => {
                        mine.push(self.out.changes.len());
                        self.out.changes.push(Change { id: k, step: id, start: first, end: first, back: None, what, to, key, value, pace });
                        self.ends.push((ref_of(&c.over).filter(|o| *o != id), ref_of(&c.until)));
                    }
                    Err(e) => errors.push(format!("{what}={to}: {e}")),
                }
            }
        }
        inner.into_iter().for_each(|k| self.step(k, focus));
        let end = self.out.steps.len();
        self.out.spans.insert(id, (first, end));
        mine.into_iter().for_each(|i| self.out.changes[i].end = end);
        self.out.steps[first].errors.append(&mut errors);
    }

    /// Where each change ends. One whose end is not where it may be is left out, and its step says why.
    fn end(mut self) -> Story {
        let mut wrong = Vec::new();
        self.out.counts = std::iter::once(0).chain(self.out.steps.iter().scan(0, |n, s| { *n += !s.cut as usize; Some(*n) })).collect();
        let ends = std::mem::take(&mut self.ends);
        let changes = std::mem::take(&mut self.out.changes);
        for (mut c, (over, until)) in changes.into_iter().zip(ends) {
            // It begins where this one has ended, or later: so it is neither around this one nor in it.
            let mut later = |word: &str, to: NodeId, after: usize| match self.out.spans.get(&to) {
                Some(&span) if span.0 >= after => Some(span),
                there => {
                    let why = if there.is_none() { "that step is gone, or not of this line" } else if word == "until" { "that step begins before it has come" } else { "that step is no later one" };
                    wrong.push((c.start, format!("{} {word}={}: {why}", c.what, called_so(self.book.doc, to).map_or(to.to_string(), str::to_owned))));
                    None
                }
            };
            if let Some(o) = over {
                let Some((_, end)) = later("over", o, c.end) else { continue };
                c.end = end;
            }
            if let Some(u) = until {
                let Some(back) = later("until", u, c.end) else { continue };
                c.back = Some(back);
            }
            if !(self.out.steps[c.start].cut && c.end == c.start + 1) {
                let says = &mut self.out.steps[c.start].says;
                *says += &format!("{}{} {}", if says.is_empty() { "" } else { ", " }, c.what, c.to);
            }
            self.out.of.entry(c.key).or_default().push(self.out.changes.len());
            self.out.changes.push(c);
        }
        for (n, e) in wrong {
            self.out.steps[n].errors.push(e);
        }
        self.out
    }
}

/// What the line that `narrative` speaks of comes to.
pub fn story(doc: Tree<'_>, narrative: NodeId) -> Story {
    let line = line_of(doc, narrative);
    let pages = line.map(|l| pages(doc, &steps_in(doc, l), |s| page_of(doc, s))).unwrap_or_default();
    let mut walk = Walk { book: Book::of(doc), out: Story::default(), pages, ends: Vec::new() };
    walk.out.reads.insert(narrative);
    // Also a line that is gone: it can come back.
    walk.out.reads.extend(doc.get::<facet::Narrative>(narrative).and_then(|n| ref_of(&n.line)));
    if let Some(line) = line {
        for s in doc.children(line).iter().copied().filter(|&s| is(doc, s, "step")).collect::<Vec<_>>() {
            walk.step(s, "");
        }
    }
    walk.end()
}

// ---- in: from what is written to ops --------------------------------------

/// What a text says of a step, between the braces.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Said {
    /// Who links to it, in the same text.
    pub key: String,
    /// The one that is there already: `#15`, or a name. None: a new one.
    #[serde(default)]
    pub id: Option<String>,
    /// `as`: how the same edit can speak of it.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub show: Option<String>,
    #[serde(default)]
    pub focus: Option<String>,
    #[serde(default)]
    pub sets: Vec<Set>,
    /// The step whose words it is written in.
    #[serde(default)]
    pub within: Option<String>,
    /// In which block of a text, or in front of which; None: behind all, or as its link stands.
    #[serde(skip)]
    pub at: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Set {
    pub what: String,
    pub to: String,
    #[serde(default)]
    pub over: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
}

impl Said {
    /// Only a link to a step: it stays as it is.
    pub(crate) fn bare(&self) -> bool {
        self.id.is_some() && self.name.is_none() && self.show.is_none() && self.focus.is_none() && self.sets.is_empty()
    }
}

/// What a text says that something becomes, as it is kept: of what, which property, and the value or the name of one.
fn put(book: &Book<'_>, page: Option<NodeId>, key: &str, raw: &str) -> Result<(NodeId, String, Value), String> {
    let doc = book.doc;
    let own = key.strip_suffix(".time").and_then(|p| p.parse().ok()).filter(|&p| is(doc, p, "composition"));
    if key == "time" || own.is_some() {
        let p = own.or_else(|| composition::composition_of(doc, id_in(raw)?)).or(page).ok_or("no page is shown whose time it could be")?;
        let t = match raw.parse::<f64>().ok().filter(|t| *t >= 0. && t.is_finite()) { Some(t) => Value::Number(t), None => Value::Ref(clip(doc, p, raw)?) };
        return Ok((p, "time".into(), t));
    }
    let l = leaf(book, page, key)?;
    let v = value(doc, l, raw)?;
    Ok((l.node, l.path.to_string(), if knob(doc, l).0.contains_key(raw) { Value::Str(raw.to_owned()) } else { v }))
}

fn changes_of(doc: Tree<'_>, step: NodeId) -> Vec<(NodeId, facet::Change)> {
    doc.children(step).iter().filter_map(|&c| Some((c, doc.get::<facet::Change>(c)?.clone()))).collect()
}

/// The line while steps are put into it: who is in whom, in order.
struct Kids {
    kids: BTreeMap<NodeId, Vec<(NodeId, OrderKey, bool)>>,
    up: BTreeMap<NodeId, NodeId>,
    /// Which go to a page.
    turns: BTreeSet<NodeId>,
}

impl Kids {
    fn of(doc: Tree<'_>, line: Option<NodeId>) -> Self {
        let mut out = Kids { kids: BTreeMap::new(), up: BTreeMap::new(), turns: BTreeSet::new() };
        let mut todo: Vec<NodeId> = line.into_iter().collect();
        while let Some(n) = todo.pop() {
            let kids: Vec<_> = doc.children(n).iter().filter_map(|&k| Some((k, doc.live(k)?.order.clone(), is(doc, k, "step")))).collect();
            out.up.extend(kids.iter().map(|k| (k.0, n)));
            todo.extend(kids.iter().filter(|k| k.2).map(|k| k.0));
            out.turns.extend(page_of(doc, n).map(|_| n));
            out.kids.insert(n, kids);
        }
        out
    }
    /// The steps in `n`, each before those in it.
    fn order(&self, n: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut todo = vec![n];
        while let Some(n) = todo.pop() {
            out.push(n);
            todo.extend(self.kids.get(&n).into_iter().flatten().filter(|k| k.2).map(|k| k.0).rev());
        }
        out.remove(0);
        out
    }
    /// Puts `id` in `parent`, as its `at`th child: its key there.
    fn put(&mut self, id: NodeId, parent: NodeId, at: usize, step: bool) -> Result<OrderKey, String> {
        let all = self.kids.entry(parent).or_default();
        let key = OrderKey::between(at.checked_sub(1).map(|i| &all[i].1), all.get(at).map(|k| &k.1)).map_err(|e| format!("ordering: {e:?}"))?;
        all.insert(at, (id, key.clone(), step));
        self.up.insert(id, parent);
        Ok(key)
    }
    /// `id` stays where it is in `parent`, or goes to `at` if it stands before that. `at` is behind it then.
    fn keep(&mut self, id: NodeId, parent: NodeId, at: &mut usize) -> Result<Option<Op>, String> {
        let is = self.kids[&parent].iter().position(|k| k.0 == id).expect("it is in there");
        if is >= *at {
            *at = is + 1;
            return Ok(None);
        }
        self.kids.get_mut(&parent).expect("looked at above").remove(is);
        Ok(Some(Op::Reorder { id, order: self.put(id, parent, *at - 1, false)? }))
    }
    /// Behind the changes of `parent`, and before the first step in it.
    fn front(&self, parent: NodeId) -> usize {
        self.kids.get(&parent).map_or(0, |all| all.iter().position(|k| k.2).unwrap_or(all.len()))
    }
    /// A new step in `root`: after the last that is `met`, with those behind it that are not `linked`, for one without words goes with the one before it,
    /// but on the page that is shown there; and before what is in that and not met yet. Out of all that is over with it.
    fn place(&mut self, id: NodeId, root: NodeId, met: &BTreeSet<NodeId>, linked: &BTreeSet<NodeId>) -> Result<(NodeId, OrderKey), String> {
        let order = self.order(root);
        let from = order.iter().rposition(|s| met.contains(s)).map_or_else(|| order.first().is_some_and(|s| self.turns.contains(s) && !linked.contains(s)) as usize, |i| i + 1);
        let last = order[..from + order[from..].iter().take_while(|s| !linked.contains(s) && !self.turns.contains(s)).count()].last();
        let (parent, at) = match last {
            None => (root, self.front(root)),
            Some(&last) if !self.order(last).is_empty() => (last, self.front(last)),
            Some(&last) => {
                let mut n = last;
                while self.up[&n] != root && self.order(self.up[&n]).last() == Some(&last) {
                    n = self.up[&n];
                }
                (self.up[&n], self.kids[&self.up[&n]].iter().position(|k| k.0 == n).expect("it is in there") + 1)
            }
        };
        self.put(id, parent, at, true).map(|key| (parent, key))
    }
}

/// Where a text goes.
pub(crate) struct Into<'a> {
    pub narrative: NodeId,
    /// What it speaks of from now on; None: a new one, if there is anything new to say; and if not, none if it is `anew`.
    pub line: Option<NodeId>,
    pub anew: bool,
    /// What `narrative` will have, in order. The links of what is written are keys of `said`; here they become ids.
    pub blocks: &'a mut [(NodeId, BlockContent)],
    /// Which of them are written now; and if none is, the one after which all is said.
    pub written: &'a BTreeSet<NodeId>,
    pub after: Option<NodeId>,
}

#[derive(Default)]
pub(crate) struct Lowered {
    pub ops: Vec<Op>,
    /// The new steps by their keys.
    pub made: BTreeMap<String, NodeId>,
    /// What cannot be found or set, in words. It is left out.
    pub wrong: Vec<String>,
}

/// The ops that make the line what `said` says. First each step gets its place: one that is there stays where it is, a new one goes after the last that who reads
/// the text through has met by then (steps-in-the-document.md §2). Then the line says which page each is about, and what is named is looked up on that.
/// Nothing is taken away but what a step that is written out no longer says.
pub(crate) fn lower(doc: Tree<'_>, into: Into<'_>, said: &[Said], fresh: &mut impl Iterator<Item = NodeId>) -> Result<Lowered, String> {
    let (book, mut said) = (Book::of(doc), said.to_vec());
    let Lowered { mut ops, mut made, mut wrong } = Lowered::default();
    let steps = into.line.map(|l| steps_in(doc, l)).unwrap_or_default();
    // A step by its id, or by its name: one of this text before one of the line.
    let named: Vec<(String, String)> = said.iter().filter_map(|s| Some((s.name.clone()?, s.key.clone()))).chain(steps.iter().filter_map(|&s| Some((called_so(doc, s)?.to_owned(), s.to_string())))).collect();
    let step = |s: &str| -> Result<String, String> {
        if s.starts_with('#') {
            return s.parse().ok().filter(|n| steps.contains(n)).map(|n| n.to_string()).ok_or_else(|| format!("{s} is no step of this text's line"));
        }
        let (here, there): (Vec<_>, Vec<_>) = named.iter().filter(|(n, _)| n == s).map(|(_, k)| k).partition(|k| k.starts_with('~'));
        match if here.is_empty() { there } else { here }[..] {
            [one] => Ok(one.clone()),
            [] => Err("no step has that name: give one as=".to_owned()),
            _ => Err("several steps have that name: write its id".to_owned()),
        }
    };
    // Which steps are meant, and what page each goes to: that stays, unless another is written.
    let mut pageless = BTreeSet::new();
    for s in &mut said {
        let bare = s.bare();
        if let Some(id) = s.id.take() {
            s.id = Some(step(&id).unwrap_or_else(|e| { wrong.push(e); String::new() }));
        }
        let had = s.id.as_ref().and_then(|id| page_of(doc, id.parse().ok()?));
        s.show = match s.show.take() {
            Some(show) => page(doc, &show).or(had.filter(|p| p.to_string() == show)).or_else(|| { wrong.push(format!("::view: no page is called {show:?}")); None }),
            None => had.filter(|_| !bare),
        }.map(|p| p.to_string());
        if s.show.is_some() || had.is_some() || !into.blocks.iter().any(|(_, c)| c.kind == "view" && c.step == s.key) {
            continue;
        }
        // The page of one that this text itself makes is told there.
        if s.id.as_ref().is_some_and(|id| pageless.contains(id)) {
            pageless.insert(s.key.clone());
        } else if !s.id.as_ref().is_some_and(|id| id.is_empty() || id.starts_with('~')) {
            wrong.push("::view says which page: ::view[Caption.]{show=page}".into());
            // Its caption is words, and what else it does, if anything, a step without any.
            pageless.insert(s.key.clone());
            if s.id.is_none() && s.name.is_none() && s.focus.is_none() && s.sets.is_empty() {
                s.id = Some(String::new());
            }
        }
    }
    let index: BTreeMap<String, usize> = said.iter().enumerate().map(|(i, s)| (s.key.clone(), i)).collect();
    let mut tree = Kids::of(doc, into.line);
    let line = into.line.or_else(|| said.iter().any(|s| s.id.is_none()).then(|| {
        let l = fresh.next().expect("reserved");
        let order = doc.last_root().and_then(|r| doc.live(r)).map_or_else(OrderKey::first, |n| OrderKey::after(&n.order));
        // A narrative that is made in the same edit comes before it.
        ops.push(Op::Create { id: l, ty: ty("line"), parent: None, order: OrderKey::after(&order), facets: vec![] });
        l
    }));
    let has = doc.get::<facet::Narrative>(into.narrative);
    if has.and_then(|n| ref_of(&n.line)) != line && (line.is_some() || into.anew) {
        ops.push(if has.is_some() {
            Op::Set { id: into.narrative, path: LeafPath { facet: FacetKind::Narrative, field: "line" }, slot: to_ref(line) }
        } else {
            Op::AddFacet { id: into.narrative, facet: facet::Narrative { line: to_ref(line) }.wrap() }
        });
    }
    let line = line.unwrap_or(NodeId::from_raw(0));

    // All that is read, in its order: what is said of a step that no words link to stands with the block it is written before or in, or behind what is written.
    let mut events: Vec<Result<usize, NodeId>> = Vec::new();
    let mut starts = Vec::new();
    let (mut next, mut nth) = (0, 0);
    let mut upto = |events: &mut Vec<_>, i: usize| { events.extend((next..i).map(Ok)); next = next.max(i); };
    let last = into.blocks.iter().rev().find(|b| into.written.contains(&b.0)).map(|b| b.0).or(into.after);
    if last.is_none() {
        upto(&mut events, said.len());
    }
    for (b, c) in into.blocks.iter() {
        nth += into.written.contains(b) as usize;
        let (links, here) = (c.links(), said.partition_point(|s| s.at.is_some_and(|at| at < nth)));
        upto(&mut events, links.iter().filter_map(|l| index.get(l).copied()).min().map_or(here, |i| i.min(here)));
        starts.push(events.len());
        for l in links {
            match index.get(&l) { Some(&i) => upto(&mut events, i + 1), None => events.extend(l.parse().ok().map(Err)) }
        }
        upto(&mut events, if Some(*b) == last { said.len() } else { here });
    }
    let mut linked: BTreeSet<NodeId> = into.blocks.iter().flat_map(|(_, c)| c.links()).filter_map(|l| l.parse().ok()).collect();
    linked.extend(said.iter().filter_map(|s| s.id.as_ref()?.parse::<NodeId>().ok()));
    let (mut met, mut written, mut new) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
    // Which step each of them is.
    let mut went = Vec::new();
    for e in events {
        let i = match e {
            Err(there) => { met.insert(there); went.push(Some(there)); continue }
            // What could not be found makes nothing.
            Ok(i) if said[i].id.as_deref() == Some("") => { went.push(None); continue }
            Ok(i) => i,
        };
        let s = &said[i];
        let there = s.id.as_ref().map(|id| made.get(id).copied().or_else(|| id.parse().ok()).ok_or_else(|| format!("{} is spoken of before it is written: say what it does where words speak of it first", index.get(id).and_then(|&i| said[i].name.as_deref()).unwrap_or(id))));
        let id = match there.transpose()? {
            Some(id) => id,
            None => {
                let id = fresh.next().expect("reserved");
                let root = s.within.as_ref().and_then(|w| made.get(w).copied().or_else(|| w.parse().ok())).filter(|w| tree.up.contains_key(w)).unwrap_or(line);
                let (parent, order) = tree.place(id, root, &met, &linked)?;
                new.push((i, id, parent, order));
                linked.insert(id);
                id
            }
        };
        made.insert(s.key.clone(), id);
        met.insert(id);
        went.push(Some(id));
        if !s.bare() && !written.insert(id) {
            return Err(format!("{id} is written out twice: say once what it changes, and {{{id}}} where else words speak of it"));
        }
    }

    // Now the line is as it will be. Names mean what they do on the page that is shown there.
    let order = tree.order(line);
    let to: BTreeMap<NodeId, NodeId> = said.iter().filter_map(|s| Some((*made.get(&s.key)?, s.show.as_ref()?.parse().ok()?))).collect();
    let pages = pages(doc, &order, |s| to.get(&s).copied().or_else(|| page_of(doc, s)));
    let node = |shown, name: &str| -> Result<String, String> {
        if !name.starts_with('#') { return book.named(shown, name).map(|n| n.to_string()) }
        name.parse().ok().filter(|&n| doc.is_live(n)).map(|_| name.to_owned()).ok_or_else(|| format!("{name} is gone, or no id"))
    };
    // What is written as it stands, in `was`, may be gone.
    let all = |shown, names: &str, was: &str, wrong: &mut Vec<String>| {
        let one = |n: &str| if was.split_whitespace().any(|w| w == n) { Some(n.to_owned()) } else { node(shown, n).map_err(|e| wrong.push(e)).ok() };
        names.split_whitespace().filter_map(one).collect::<Vec<_>>().join(" ")
    };
    for s in said.iter_mut().filter(|s| !s.bare()) {
        let Some(id) = made.get(&s.key) else { continue };
        let was = doc.get::<facet::Step>(*id).map(|x| text_of(&x.focus)).unwrap_or_default();
        s.focus = s.focus.take().map(|f| all(pages[id].1, &f, was, &mut wrong));
    }
    for (i, id, parent, order) in new {
        let facets = [step_facet(&said[i])].into_iter().chain(said[i].name.as_ref().map(|n| named_facet(n))).collect();
        ops.push(Op::Create { id, ty: ty("step"), parent: Some(parent), order, facets });
    }
    for s in said.iter().filter(|s| !s.bare()) {
        let Some(&id) = made.get(&s.key) else { continue };
        let (shown, mut has) = (pages[&id].1, if s.id.is_some() { changes_of(doc, id) } else { Vec::new() });
        if s.id.is_some() {
            let old = doc.get::<facet::Step>(id).cloned().unwrap_or_default();
            write_over(&mut ops, id, &step_facet(s), &old.wrap(), &["page", "focus"]);
            match (&s.name, called_so(doc, id)) {
                (Some(n), Some(was)) if n != was => ops.push(Op::Set { id, path: "name.text".parse().expect("declared leaf"), slot: Slot::Const(Value::Str(n.clone())) }),
                (Some(n), None) => ops.push(Op::AddFacet { id, facet: named_facet(n) }),
                (None, Some(_)) => ops.push(Op::RemoveFacet { id, kind: FacetKind::Name }),
                _ => {}
            }
        }
        // As a change that is there says it already; or what it is to be.
        let mut puts: Vec<Result<NodeId, facet::Change>> = Vec::new();
        for x in &s.sets {
            let mut lost = Vec::new();
            let mut end = |word: &str, e: &Option<String>| {
                let Some(e) = e else { return to_ref(None) };
                to_ref(step(e).map_err(|why| lost.push(format!("{word}={e}: {why}"))).ok().and_then(|k| made.get(&k).copied().or_else(|| k.parse().ok())).or_else(|| id_in(e)))
            };
            let (over, until) = (end("over", &x.over), end("until", &x.until));
            let same = |c: &facet::Change| (&c.over, &c.until) == (&over, &until) && [false, true].iter().any(|n| spell_change(&book, shown, c, *n) == (x.what.clone(), x.to.clone()));
            if let Some(i) = has.iter().position(|(_, c)| same(c)) {
                puts.push(Ok(has.remove(i).0));
                continue;
            }
            wrong.append(&mut lost);
            match put(&book, shown, &x.what, &x.to) {
                Ok((of, prop, value)) => {
                    let mut c = facet::Change::default();
                    (c.of, c.prop, c.value, c.over, c.until) = (to_ref(Some(of)), Slot::Const(Value::Str(prop)), Slot::Const(value), over, until);
                    puts.push(Err(c));
                }
                Err(e) => wrong.push(format!("{}={}: {e}", x.what, x.to)),
            }
        }
        // In the order they are written, for each lies over the one before.
        let mut at = 0;
        for x in puts {
            let c = match x {
                Ok(c) => c,
                Err(new) => match has.iter().position(|(_, c)| c.of == new.of && c.prop == new.prop) {
                    Some(i) => {
                        let (c, was) = has.remove(i);
                        write_over(&mut ops, c, &new.wrap(), &was.wrap(), &["value", "over", "until"]);
                        c
                    }
                    None => {
                        let c = fresh.next().expect("reserved");
                        ops.push(Op::Create { id: c, ty: ty("change"), parent: Some(id), order: tree.put(c, id, at, false)?, facets: vec![new.wrap()] });
                        c
                    }
                },
            };
            ops.extend(tree.keep(c, id, &mut at)?);
        }
        ops.extend(has.into_iter().map(|(id, _)| Op::Delete { id }));
    }
    // What names something in words before all steps is about the page that one without words turns to there.
    let front = order.first().filter(|s| !linked.contains(s)).and_then(|s| pages[s].1);
    // Also what no text can set, `#7.query.value`; and what is gone and was spoken of already.
    let had: BTreeSet<String> = narrative::blocks(doc, into.narrative).into_iter().flat_map(|(_, c)| c.marks).filter_map(|m| m.target).collect();
    let shows = |id: &str| id.starts_with('#') && id.split_once('.').and_then(|(n, path)| Some((n.parse::<NodeId>().ok()?, path.parse::<LeafPath>().ok()?))).is_some_and(|(n, path)| doc.live(n).is_some_and(|n| n.ty.spec().allows(path.facet)));
    let known = |t: &str| had.contains(t) || id_in(t).is_some_and(|n| doc.node(n).is_some_and(|n| !n.is_live()));
    for ((_, c), start) in into.blocks.iter_mut().zip(starts).filter(|((b, _), _)| into.written.contains(b)) {
        let before = went[..start].iter().flatten().filter_map(|s| pages.get(s)).max().map_or(front, |x| x.1);
        let told = c.told_in();
        for (m, told) in c.marks.iter_mut().zip(told) {
            let shown = told.and_then(|s| pages.get(&made.get(&s).copied().or_else(|| s.parse().ok())?)).map_or(before, |x| x.1);
            let Some(t) = m.target.as_mut() else { continue };
            match m.kind.as_str() {
                "mention" | "value" if known(t) => {}
                "mention" => *t = all(shown, t, "", &mut wrong),
                "value" => match if shows(t) { Ok(t.clone()) } else { leaf(&book, shown, t).map(|l| l.to_string()) } {
                    Ok(l) => *t = l,
                    Err(e) => { wrong.push(e); t.clear(); }
                },
                _ => {}
            }
        }
        c.lose(str::is_empty);
    }
    for (_, c) in into.blocks.iter_mut() {
        // Words brought here from a text of another line are words. A link to what is gone stays: that can come back.
        let other = |l: &str| l.parse().is_ok_and(|s| doc.is_live(s) && !tree.up.contains_key(&s));
        c.relink(|l| if l.starts_with('~') { made.get(l).filter(|_| !pageless.contains(l)).map(|n| n.to_string()) } else { Some(l.to_owned()).filter(|l| !other(l)) });
    }
    made.retain(|k, _| said[index[k]].id.is_none());
    Ok(Lowered { ops, made, wrong })
}

/// Of `fields`, those that are another in `new`.
pub(crate) fn write_over(ops: &mut Vec<Op>, id: NodeId, new: &Facet, was: &Facet, fields: &[&'static str]) {
    let other = fields.iter().filter(|f| new.get(f) != was.get(f));
    ops.extend(other.map(|&field| Op::Set { id, path: LeafPath { facet: new.kind(), field }, slot: new.get(field).expect("declared").clone() }));
}

fn step_facet(s: &Said) -> Facet {
    facet::Step { page: to_ref(s.show.as_ref().and_then(|p| p.parse().ok())), focus: Slot::Const(Value::Str(s.focus.clone().unwrap_or_default())) }.wrap()
}

fn named_facet(n: &str) -> Facet {
    let mut f = facet::Name::default();
    f.text = Slot::Const(Value::Str(n.to_owned()));
    f.wrap()
}

// ---- out: how it is written -------------------------------------------------

/// What a change changes, and to what: by the names on the page, where one finds it again, or by ids.
fn spell_change(book: &Book<'_>, page: Option<NodeId>, c: &facet::Change, names: bool) -> (String, String) {
    let doc = book.doc;
    let (of, prop) = (ref_of(&c.of), text_of(&c.prop));
    let of_text = || of.map_or("#0".to_owned(), |n| n.to_string());
    if prop == "time" {
        let what = if of.is_some() && of == page { "time".to_owned() } else { format!("{}.time", of_text()) };
        let by_name = |k: NodeId| called_so(doc, k).filter(|n| names && n.parse::<f64>().is_err() && of.is_some_and(|p| clip(doc, p, n) == Ok(k))).map(str::to_owned);
        let to = spell_value(&c.value);
        return (what, ref_of(&c.value).and_then(by_name).unwrap_or(to));
    }
    let what = match (of.filter(|&n| names && doc.is_live(n)), prop.parse()) {
        (Some(node), Ok(path)) => called(book, page, Leaf { node, path }),
        _ => format!("{}.{prop}", of_text()),
    };
    (what, spell_value(&c.value))
}

fn spell_value(v: &Slot) -> String {
    let s = v.constant().map(Value::to_string).unwrap_or_default();
    match v.constant() { Some(Value::Color(_)) => s.strip_suffix("ff").map_or(s.clone(), str::to_owned), _ => s }
}

/// How a text is written out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// For who looks at the whole document: each thing by its id, and each block.
    View,
    /// To be changed and written back: steps by their ids, the rest by name.
    Edit,
    /// To be read, and written into another document: by name.
    Export,
}

/// A step that no words of a text tell, and where it stands: after the words of the one before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Quiet {
    pub step: NodeId,
    /// The block, as a number, and where in its words.
    pub block: usize,
    pub at: usize,
    /// In so many steps of the words there; and whether it is the first in the innermost.
    pub within: usize,
    pub first: bool,
    /// Behind something, and not in front of all.
    pub after: bool,
}

/// The words that speak of a step first, in how many others they stand.
pub(crate) struct Words {
    pub block: usize,
    pub from: usize,
    pub to: usize,
    pub within: usize,
    /// It is the step of a view block, and they are the caption.
    pub page: bool,
}

pub(crate) fn first_words(blocks: &[BlockContent]) -> BTreeMap<NodeId, Words> {
    let mut words: BTreeMap<NodeId, Words> = BTreeMap::new();
    for (block, c) in blocks.iter().enumerate() {
        if let Ok(s) = c.step.parse() {
            words.entry(s).or_insert(Words { block, from: 0, to: c.text.encode_utf16().count(), within: 0, page: true });
        }
        let gos = c.gos();
        for (i, m) in gos.iter().enumerate() {
            let within = gos[..i].iter().filter(|x| x.end >= m.end).count();
            if let Some(s) = m.target.as_ref().and_then(|t| t.parse().ok()) {
                words.entry(s).or_insert(Words { block, from: m.start, to: m.end, within, page: false });
            }
        }
    }
    words
}

/// The steps of `line` that `blocks` do not speak of, in order.
pub fn quiet(doc: Tree<'_>, line: NodeId, blocks: &[BlockContent]) -> Vec<Quiet> {
    let words = first_words(blocks);
    let all = steps_in(doc, line);
    let up = |n: NodeId| doc.parent_of(n).filter(|&p| p != line);
    // In front of all, also if no step has words.
    let first = all.iter().find_map(|s| words.get(s)).map_or(0, |w| w.block);
    let mut out: Vec<Quiet> = Vec::new();
    for (i, &step) in all.iter().enumerate().filter(|(_, s)| !words.contains_key(s)) {
        // The outermost step that is over by then, and has words.
        let mut over = None;
        let mut n = i.checked_sub(1).map(|i| all[i]);
        while let Some(x) = n.filter(|x| Some(*x) != up(step)) {
            over = words.get(&x).or(over);
            n = up(x);
        }
        let q = match (over, up(step).and_then(|p| words.get(&p))) {
            // Behind a page it stands in front of the caption: no letter is typed before it there.
            (Some(&Words { block, to, within, .. }), _) => Quiet { step, block, at: if over.is_some_and(|w| w.page) { 0 } else { to }, within, first: false, after: true },
            (None, _) if let Some(before) = i.checked_sub(1).and_then(|i| out.iter().find(|q| q.step == all[i])) => Quiet { step, ..before.clone() },
            (None, Some(&Words { block, from: at, within, .. })) => Quiet { step, block, at, within: within + 1, first: true, after: true },
            _ => Quiet { step, block: first, at: 0, within: 0, first: false, after: false },
        };
        out.push(q);
    }
    out
}

/// The other way than `lower`: a narrative as it is written. In `blocks` the target of a link becomes all that stands between its braces; and what
/// stands so of each step without words.
pub(crate) fn spell(doc: Tree<'_>, narrative: NodeId, blocks: &mut [BlockContent], form: Form) -> Vec<(Quiet, String)> {
    let (book, line) = (Book::of(doc), line_of(doc, narrative));
    let steps = line.map(|l| steps_in(doc, l)).unwrap_or_default();
    // A link to what is not there is words.
    for c in blocks.iter_mut() {
        c.relink(|l| l.parse().is_ok_and(|s| steps.contains(&s)).then(|| l.to_owned()));
        c.part_links();
    }
    let quiet = line.map(|l| quiet(doc, l, blocks)).unwrap_or_default();
    // In another document there are no ids of ours: a step that is spoken of twice has a name.
    let ends: Vec<NodeId> = steps.iter().flat_map(|&s| changes_of(doc, s)).flat_map(|(_, c)| [ref_of(&c.over), ref_of(&c.until)]).flatten().collect();
    let count = |s: NodeId| blocks.iter().flat_map(|c| c.links()).filter(|l| l.parse() == Ok(s)).count();
    let given = |s: NodeId| called_so(doc, s).filter(|n| !n.is_empty() && !n.starts_with(['#', '~']) && (form != Form::Export || steps.iter().filter(|x| called_so(doc, **x) == Some(*n)).count() == 1));
    let mut names: BTreeMap<NodeId, String> = steps.iter().filter_map(|&s| Some((s, given(s)?.to_owned()))).collect();
    if form == Form::Export {
        for (i, &s) in steps.iter().enumerate() {
            if !names.contains_key(&s) && (ends.contains(&s) || count(s) > 1) {
                let name = std::iter::successors(Some(format!("s{}", i + 1)), |n| Some(format!("{n}-"))).find(|n| !names.values().any(|x| x == n)).expect("there is always another");
                names.insert(s, name);
            }
        }
    }
    let mut out = BTreeSet::new();
    let mut braces = |s: NodeId, shown: Option<NodeId>| {
        let id = s.to_string();
        if !out.insert(s) {
            return if form == Form::Export { narrative::attr_value(&names[&s]) } else { id };
        }
        let mut parts: Vec<String> = Vec::new();
        if form != Form::Export {
            parts.push(id);
        }
        let attr = |k: &str, v: &str| format!("{k}={}", narrative::attr_value(v));
        let f = doc.get::<facet::Step>(s).cloned().unwrap_or_default();
        // Elsewhere the id of what is gone here is another thing's.
        let there = |n: NodeId| form != Form::Export || doc.is_live(n);
        if let Some(p) = ref_of(&f.page).filter(|p| there(*p)) {
            let name = narrative::name(doc, p);
            parts.push(attr("show", &if form != Form::View && page(doc, &name) == Some(p) { name } else { p.to_string() }));
        }
        // Those with the same ends stand together, in their order: each lies over the one before.
        let end = |n: Option<NodeId>| n.map(|n| if form == Form::Export { names.get(&n).cloned().unwrap_or(n.to_string()) } else { n.to_string() });
        let mut groups: Vec<((Option<NodeId>, Option<NodeId>), Vec<String>)> = Vec::new();
        let told = |c: &facet::Change| form != Form::Export || ref_of(&c.of).is_some_and(there) && ref_of(&c.value).is_none_or(there) && [&c.over, &c.until].into_iter().filter_map(ref_of).all(|s| steps.contains(&s));
        for (_, c) in changes_of(doc, s).into_iter().filter(|(_, c)| told(c)) {
            let (ends, (what, to)) = ((ref_of(&c.over), ref_of(&c.until)), spell_change(&book, shown, &c, form != Form::View));
            match groups.last_mut().filter(|g| g.0 == ends) { Some(g) => g.1.push(attr(&what, &to)), None => groups.push((ends, vec![attr(&what, &to)])) }
        }
        let mut groups = groups.into_iter().map(|((over, until), all)| {
            let ends = [("over", over), ("until", until)].into_iter().filter_map(|(k, n)| Some(attr(k, &end(n)?)));
            all.into_iter().chain(ends).collect::<Vec<_>>().join(" ")
        });
        parts.extend(groups.next());
        parts.extend(names.get(&s).map(|n| attr("as", n)));
        let focus: Vec<&str> = text_of(&f.focus).split_whitespace().filter(|id| id.parse().is_ok_and(there)).collect();
        if !focus.is_empty() {
            let one = |id: &str| id.parse().ok().filter(|_| form != Form::View).map_or(id.to_owned(), |n| name(&book, shown, n));
            parts.push(attr("focus", &focus.into_iter().map(one).collect::<Vec<_>>().join(" ")));
        }
        for group in groups {
            if let Some(last) = parts.last_mut() { last.push(';') }
            parts.push(group);
        }
        parts.join(" ")
    };
    let pages = pages(doc, &steps, |s| page_of(doc, s));
    let at = |s: NodeId| pages[&s].1;
    // How far one has come, and the page there.
    let mut top = None;
    let mut silent = quiet.into_iter().peekable();
    let mut said = Vec::new();
    for (b, c) in blocks.iter_mut().enumerate() {
        while let Some(q) = silent.next_if(|q| q.block <= b && !q.after) {
            top = top.max(Some(pages[&q.step]));
            said.push((q.clone(), braces(q.step, at(q.step))));
        }
        let (before, told) = (top.and_then(|x| x.1), c.told_in());
        top = c.links().iter().map(|l| pages[&l.parse().expect("a step")]).max().max(top);
        c.step = c.step.parse().map(|s| braces(s, at(s))).unwrap_or_default();
        for (m, told) in c.marks.iter_mut().zip(told) {
            let Some(t) = m.target.clone() else { continue };
            let shown = told.map_or(before, |s| at(s.parse().expect("a step")));
            m.target = Some(match m.kind.as_str() {
                "go" => { let s = t.parse().expect("a step"); braces(s, at(s)) }
                _ if form == Form::View => t,
                "value" => leaf(&book, shown, &t).map_or(t, |l| called(&book, shown, l)),
                _ => t.split_whitespace().map(|n| n.parse().map_or(n.to_owned(), |n| name(&book, shown, n))).collect::<Vec<_>>().join(" "),
            });
        }
        while let Some(q) = silent.next_if(|q| q.block <= b) {
            top = top.max(Some(pages[&q.step]));
            said.push((q.clone(), braces(q.step, at(q.step))));
        }
    }
    said.extend(silent.map(|q| { let t = braces(q.step, at(q.step)); (q, t) }));
    said
}
