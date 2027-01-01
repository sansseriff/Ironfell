//! Narratives (plans/specs/narrative-panel.md): flowing text stored as
//! nodes, so it has ops, undo, history and durability like everything else.
//!
//! A `narrative` root holds `block` children in order. Each block has a
//! `block` facet (its kind, a heading's level, a view block's composition)
//! and a `richtext` facet: its words and their marks, the marks as JSON with
//! offsets in UTF-16 code units (what the editor counts). This module reads
//! blocks, plans block-level edits as ops, keeps the span index (which
//! blocks mention which nodes), and converts to and from markdown with
//! generic directives (`:e[words]{#id}`, `:val{#id.facet.field}`,
//! `:go[words]{pitch=3 focus=#id}`, `::view{show=name}`), the exchange form for import, export and the model.
//! Words only link to steps, which are nodes of their own (`line.rs`).

use crate::Tree;
use crate::facet::{Block, Facet, LeafStruct, Name, RichText};
use crate::line::{self, Form, Said, Set};
use crate::id::NodeId;
use crate::op::Op;
use crate::order::OrderKey;
use crate::registry::TypeId;
use crate::value::{Slot, Value};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The character a value atom occupies in `richtext.text`.
pub const OBJECT: char = '\u{FFFC}';

pub const KINDS: &[&str] = &["paragraph", "heading", "bullet", "ordered", "quote", "code", "view"];

/// One mark over a range of a block's text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// `mention`, `value`, `go`, `strong`, `em`, `code` or `link`.
    #[serde(rename = "type")]
    pub kind: String,
    pub start: usize,
    pub end: usize,
    /// A mention's node (`#4`), a value's leaf (`#4.size.w`), or the step a `go` tells (`#15`; as it is written, a `Said`'s key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// A value's display unit and digits (`fmt(target, unit, digits)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
}

/// What a block holds, as the editor and edits exchange it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlockContent {
    pub kind: String,
    #[serde(default = "one")]
    pub level: u32,
    /// A view block's: the step that goes to its page.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub step: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub marks: Vec<Mark>,
}

fn one() -> u32 {
    1
}

impl Default for BlockContent {
    fn default() -> Self {
        BlockContent { kind: "paragraph".into(), level: 1, step: String::new(), text: String::new(), marks: Vec::new() }
    }
}

impl BlockContent {
    pub fn paragraph(text: &str) -> Self {
        BlockContent { text: text.into(), ..Default::default() }
    }

    /// The `block` and `richtext` facets that store this.
    pub fn facets(&self) -> Vec<Facet> {
        let b = Block { kind: Slot::Const(Value::Enum(self.kind.clone())), level: Slot::Const(Value::Number(self.level as f64)), step: line::to_ref(self.step.parse().ok()) };
        let r = RichText { text: Slot::Const(Value::Str(self.text.clone())), marks: Slot::Const(Value::Str(marks_json(&self.marks))) };
        vec![b.wrap(), r.wrap()]
    }

    /// The words that link to steps, in the order they are read: one in another behind it.
    pub(crate) fn gos(&self) -> Vec<&Mark> {
        let mut gos: Vec<&Mark> = self.marks.iter().filter(|m| m.kind == "go").collect();
        gos.sort_by_key(|m| (m.start, std::cmp::Reverse(m.end)));
        gos
    }

    /// The steps it speaks of, in the order they are read.
    pub fn links(&self) -> Vec<String> {
        Some(&self.step).filter(|s| !s.is_empty()).into_iter().chain(self.gos().iter().filter_map(|m| m.target.as_ref())).cloned().collect()
    }

    /// For each mark, the step it is read in or after: the last that the block speaks of by then.
    pub(crate) fn told_in(&self) -> Vec<Option<String>> {
        let (own, gos) = (Some(&self.step).filter(|s| !s.is_empty()), self.gos());
        self.marks.iter().map(|m| gos.iter().rev().find(|g| g.start <= m.start).and_then(|g| g.target.as_ref()).or(own).cloned()).collect()
    }

    /// A mention of what is not to be had is words, and a value of it three dots.
    pub(crate) fn lose(&mut self, mut gone: impl FnMut(&str) -> bool) {
        let mut units: Vec<u16> = self.text.encode_utf16().collect();
        self.marks.retain(|m| {
            let lost = ["mention", "value"].contains(&m.kind.as_str()) && m.target.as_deref().is_some_and(&mut gone);
            if lost && m.kind == "value" && let Some(u) = units.get_mut(m.start) {
                *u = '…' as u16;
            }
            !lost
        });
        self.text = String::from_utf16_lossy(&units);
    }

    /// Each link becomes `to` of it, or none.
    pub(crate) fn relink(&mut self, to: impl Fn(&str) -> Option<String>) {
        if !self.step.is_empty() {
            self.step = to(&self.step).unwrap_or_default();
            // Without its page a view is words.
            if self.step.is_empty() {
                self.kind = "paragraph".into();
            }
        }
        self.marks.retain_mut(|m| m.kind != "go" || { m.target = m.target.as_deref().and_then(&to); m.target.is_some() });
    }

    /// Links that lie across an edge of something else become two each, for only one thing in another can be written.
    pub(crate) fn part_links(&mut self) {
        let across = |marks: &[Mark]| marks.iter().enumerate().find_map(|(i, g)| marks.iter().find(|m| g.kind == "go" && m.start < g.start && g.start < m.end && m.end < g.end).map(|m| (i, m.end)));
        while let Some((i, at)) = across(&self.marks) {
            let rest = Mark { start: at, ..self.marks[i].clone() };
            self.marks[i].end = at;
            self.marks.insert(i + 1, rest);
        }
    }
}

/// What is written, in markdown or in the editor: blocks, and what is said of the steps they link to by key, in the order it is read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub blocks: Vec<BlockContent>,
    pub said: Vec<Said>,
}

impl Text {
    /// A text from elsewhere: an id in it is none of ours, but may be another thing's here. Its steps are its own; what else is said by an id is left out, and told.
    fn without_ids(&mut self) -> Vec<String> {
        let mut wrong = Vec::new();
        let mut ours = |s: &str| !s.starts_with('#') || { wrong.push(format!("{s}: an id means something only in the document it was written in")); false };
        for s in &mut self.said {
            if !s.bare() {
                s.id = s.id.take().filter(|id| !id.starts_with('#'));
            }
            s.show = s.show.take().filter(|p| ours(p));
            s.focus = s.focus.take().map(|f| f.split_whitespace().filter(|n| ours(n)).collect::<Vec<_>>().join(" "));
            s.sets.retain(|x| ours(&x.what) && (!x.what.ends_with("time") || ours(&x.to)) && [&x.over, &x.until].into_iter().flatten().all(|e| ours(e)));
        }
        for c in &mut self.blocks {
            c.lose(|t| !ours(t));
        }
        wrong
    }

    fn add(&mut self, kind: &str, words: &str) -> &mut BlockContent {
        let (text, marks) = parse_inline(words, &mut self.said);
        for s in self.said.iter_mut().rev().take_while(|s| s.at.is_none()) {
            s.at = Some(self.blocks.len());
        }
        self.blocks.push(BlockContent { kind: kind.into(), text, marks, ..Default::default() });
        self.blocks.last_mut().expect("just added")
    }
}

fn marks_json(marks: &[Mark]) -> String {
    if marks.is_empty() { String::new() } else { serde_json::to_string(marks).expect("marks serialise") }
}

fn ty(name: &str) -> TypeId {
    TypeId::lookup(name).expect("registered type")
}

fn str_of(slot: &Slot) -> String {
    slot.constant().and_then(|v| v.as_str()).unwrap_or_default().to_owned()
}

/// Every live narrative root, in document order.
pub fn narratives(doc: Tree<'_>) -> Vec<NodeId> {
    let t = ty("narrative");
    doc.roots().iter().copied().filter(|&r| doc.live(r).is_some_and(|n| n.ty == t)).collect()
}

/// A narrative by id (`#N`) or by name.
pub fn find(doc: Tree<'_>, source: &str) -> Option<NodeId> {
    let is_narrative = |&id: &NodeId| doc.live(id).is_some_and(|n| n.ty == ty("narrative"));
    source.parse().ok().filter(is_narrative)
        .or_else(|| doc.roots_named(source).into_iter().filter(is_narrative).min_by_key(|&id| doc.order_path(id)))
}

pub fn name(doc: Tree<'_>, id: NodeId) -> String {
    doc.get::<Name>(id).map(|n| str_of(&n.text)).unwrap_or_default()
}

/// A block's content; `None` for a node that is not a live block.
pub fn content(doc: Tree<'_>, id: NodeId) -> Option<BlockContent> {
    let node = doc.live(id)?;
    if node.ty != ty("block") {
        return None;
    }
    let b = doc.get::<Block>(id).cloned().unwrap_or_default();
    let r = doc.get::<RichText>(id).cloned().unwrap_or_default();
    let marks_text = str_of(&r.marks);
    let marks = if marks_text.trim().is_empty() { Vec::new() } else { serde_json::from_str(&marks_text).unwrap_or_default() };
    Some(BlockContent {
        kind: b.kind.constant().and_then(|v| v.as_str()).unwrap_or("paragraph").to_owned(),
        level: b.level.constant().and_then(|v| v.as_f64()).map_or(1, |l| l.clamp(1.0, 6.0) as u32),
        step: line::ref_of(&b.step).map(|s| s.to_string()).unwrap_or_default(),
        text: str_of(&r.text),
        marks,
    })
}

/// A narrative's blocks in order.
pub fn blocks(doc: Tree<'_>, narrative: NodeId) -> Vec<(NodeId, BlockContent)> {
    doc.children(narrative).iter().filter_map(|&b| content(doc, b).map(|c| (b, c))).collect()
}

/// Where each step is spoken of first: the block, and the words.
pub fn words(doc: Tree<'_>, narrative: NodeId) -> BTreeMap<NodeId, (NodeId, String)> {
    let (ids, all): (Vec<_>, Vec<_>) = blocks(doc, narrative).into_iter().unzip();
    let words = |b: usize, from: usize, to: usize| all[b].text.encode_utf16().skip(from).take(to - from).collect::<Vec<_>>();
    line::first_words(&all).into_iter().map(|(s, w)| (s, (ids[w.block], String::from_utf16_lossy(&words(w.block, w.from, w.to))))).collect()
}

/// The ops creating a narrative root named `name` that says `text`, which comes from elsewhere, after the last root, and what of it speaks of nothing that is here.
pub fn create_ops(doc: Tree<'_>, name: &str, mut text: Text) -> Result<(NodeId, Vec<Op>, Vec<String>), String> {
    let id = doc.next_id();
    let order = doc.last_root().and_then(|r| doc.live(r)).map_or_else(OrderKey::first, |n| OrderKey::after(&n.order));
    let mut nm = Name::default();
    nm.text = Slot::Const(Value::Str(name.into()));
    let mut wrong = text.without_ids();
    let blocks = text.blocks.into_iter().enumerate();
    let edits: Vec<Edit> = blocks.map(|(k, block)| Edit::Insert { key: format!("w{k}"), after: k.checked_sub(1).map(|p| format!("w{p}")), block }).collect();
    let mut ops = vec![Op::Create { id, ty: ty("narrative"), parent: None, order, facets: vec![nm.wrap()] }];
    let planned = plan_in(doc, id, &edits, &text.said, How { fresh: 1, anew: true, ..How::default() })?;
    ops.extend(planned.ops);
    wrong.extend(planned.wrong);
    Ok((id, ops, wrong))
}

// ---- edits --------------------------------------------------------------

/// One block-level change (narrative-panel.md §2). `after` names a block by
/// id (`#B`) or by the `key` of a block inserted earlier in the same list;
/// absent means first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Edit {
    Insert {
        key: String,
        #[serde(default)]
        after: Option<String>,
        block: BlockContent,
    },
    Set {
        id: String,
        block: BlockContent,
    },
    Delete {
        id: String,
    },
    Move {
        id: String,
        #[serde(default)]
        after: Option<String>,
    },
}

/// The ops for a list of edits, and the ids minted for inserted keys.
#[derive(Debug, Default)]
pub struct Planned {
    pub ops: Vec<Op>,
    pub minted: BTreeMap<String, NodeId>,
    /// The steps that had words in this narrative, and have none now.
    pub silent: Vec<NodeId>,
    /// What cannot be found or set, in words. The ops leave it out.
    pub wrong: Vec<String>,
}

/// Besides the edits themselves.
#[derive(Debug, Default)]
pub struct How {
    /// The block after which a text without blocks says what it says.
    pub after: Option<NodeId>,
    /// On another line, and not the one it has.
    pub anew: bool,
    /// How many new ids are taken already.
    pub fresh: u64,
}

/// `said`: what the blocks written now say of the steps they link to.
pub fn plan(doc: Tree<'_>, narrative: NodeId, edits: &[Edit], said: &[Said], how: How) -> Result<Planned, String> {
    if !narratives(doc).contains(&narrative) {
        return Err(format!("{narrative} is not a live narrative"));
    }
    plan_in(doc, narrative, edits, said, how)
}

fn plan_in(doc: Tree<'_>, narrative: NodeId, edits: &[Edit], said: &[Said], how: How) -> Result<Planned, String> {
    let current: Vec<NodeId> = doc.children(narrative).to_vec();
    let mine = |s: &str| -> Result<NodeId, String> {
        let id = s.parse::<NodeId>().map_err(|_| format!("{s:?} is not a block id"))?;
        if current.contains(&id) { Ok(id) } else { Err(format!("{s} is not a block of {narrative}")) }
    };
    let mut fresh = (how.fresh..).map(|i| doc.next_id().offset(i));
    let steps = line::line_of(doc, narrative).map(|l| line::steps_in(doc, l)).unwrap_or_default();
    let mut out = Planned::default();
    // The final sequence, by id; moved and inserted ones get new keys.
    let mut seq: Vec<NodeId> = current.clone();
    let mut placed: BTreeSet<NodeId> = Default::default();
    let mut created: BTreeMap<NodeId, BlockContent> = BTreeMap::new();
    let mut set: BTreeMap<NodeId, BlockContent> = BTreeMap::new();
    let resolve = |s: &str, minted: &BTreeMap<String, NodeId>| -> Result<NodeId, String> {
        if let Some(id) = minted.get(s) {
            return Ok(*id);
        }
        mine(s)
    };
    let position = |seq: &[NodeId], after: Option<NodeId>| -> Result<usize, String> {
        match after {
            None => Ok(0),
            Some(a) => seq.iter().position(|&x| x == a).map(|i| i + 1).ok_or_else(|| format!("{a} is not in the narrative")),
        }
    };
    for e in edits.iter() {
        match e {
            Edit::Insert { key, after, block } => {
                check(block)?;
                if out.minted.contains_key(key) {
                    return Err(format!("key {key:?} is used twice"));
                }
                let id = fresh.next().expect("reserved");
                let after = after.as_deref().map(|a| resolve(a, &out.minted)).transpose()?;
                let at = position(&seq, after)?;
                seq.insert(at, id);
                placed.insert(id);
                created.insert(id, block.clone());
                out.minted.insert(key.clone(), id);
            }
            Edit::Set { id, block } => {
                check(block)?;
                let id = resolve(id, &out.minted)?;
                if let Some(c) = created.get_mut(&id) {
                    *c = block.clone();
                    continue;
                }
                content(doc, id).ok_or_else(|| format!("{id} is not a block"))?;
                set.insert(id, block.clone());
            }
            // A step, by the one who sees it in the text.
            Edit::Delete { id } if let Some(step) = id.parse().ok().filter(|&s| steps.contains(&s)) => {
                if let Some(o) = narratives(doc).into_iter().find(|&o| o != narrative && words(doc, o).keys().any(|&s| s == step || line::steps_in(doc, step).contains(&s))) {
                    return Err(format!("{} has words for it", name(doc, o)));
                }
                out.ops.push(Op::Delete { id: step });
            }
            Edit::Delete { id } => {
                let id = resolve(id, &out.minted)?;
                seq.retain(|&x| x != id);
                set.remove(&id);
                if created.remove(&id).is_none() {
                    out.ops.push(Op::Delete { id });
                }
            }
            Edit::Move { id, after } => {
                let id = resolve(id, &out.minted)?;
                let after = after.as_deref().map(|a| resolve(a, &out.minted)).transpose()?;
                if after == Some(id) {
                    return Err(format!("{id} cannot follow itself"));
                }
                seq.retain(|&x| x != id);
                let at = position(&seq, after)?;
                seq.insert(at, id);
                placed.insert(id);
            }
        }
    }
    // The steps: what the text says of them, in the order of the whole.
    let links = |all: &[(NodeId, BlockContent)]| -> BTreeSet<NodeId> { all.iter().flat_map(|(_, c)| c.links()).filter_map(|l| l.parse().ok()).collect() };
    let before = links(&blocks(doc, narrative));
    let mut now: Vec<(NodeId, BlockContent)> = seq.iter().filter_map(|b| Some((*b, created.get(b).or(set.get(b)).cloned().or_else(|| content(doc, *b))?))).collect();
    let written = created.keys().chain(set.keys()).copied().collect();
    if let Some(a) = how.after.filter(|a| !seq.contains(a) && !current.contains(a)) {
        return Err(format!("{a} is not a block of {narrative}"));
    }
    let line = if how.anew { None } else { line::line_for(doc, narrative, said, now.iter().map(|b| &b.1)) };
    let line::Lowered { ops, made, wrong } = line::lower(doc, line::Into { narrative, line, anew: how.anew, blocks: &mut now, written: &written, after: how.after }, said, &mut fresh)?;
    out.wrong = wrong;
    let after = links(&now);
    out.silent = before.into_iter().filter(|s| !how.anew && !after.contains(s) && doc.is_live(*s) && !said.iter().any(|x| x.id.as_ref().is_some_and(|id| id.parse() == Ok(*s)))).collect();
    for (id, c) in now {
        if let Some(b) = created.get_mut(&id) {
            *b = c;
        } else if set.contains_key(&id) {
            let old = content(doc, id).expect("looked at above");
            for ((new, was), fields) in c.facets().iter().zip(&old.facets()).zip([&["kind", "level", "step"][..], &["text", "marks"]]) {
                line::write_over(&mut out.ops, id, new, was, fields);
            }
        }
    }
    out.minted.extend(made);
    // Keys: blocks that did not move keep theirs (their relative order is
    // unchanged); each placed one goes between its neighbours.
    let key_of = |id: NodeId| doc.live(id).map(|n| n.order.clone());
    let mut prev: Option<OrderKey> = None;
    let mut creates = Vec::new();
    let mut reorders = Vec::new();
    for (i, &id) in seq.iter().enumerate() {
        if !placed.contains(&id) {
            prev = key_of(id);
            continue;
        }
        let next = seq[i + 1..].iter().find(|x| !placed.contains(x)).and_then(|&x| key_of(x));
        let key = OrderKey::between(prev.as_ref(), next.as_ref()).map_err(|e| format!("ordering: {e:?}"))?;
        match created.get(&id) {
            Some(block) => creates.push((id, Op::Create { id, ty: ty("block"), parent: Some(narrative), order: key.clone(), facets: block.facets() })),
            None => reorders.push(Op::Reorder { id, order: key.clone() }),
        }
        prev = Some(key);
    }
    // New ones in the order of their ids.
    creates.sort_by_key(|(id, _)| *id);
    out.ops.extend(creates.into_iter().map(|(_, op)| op));
    out.ops.extend(ops);
    out.ops.extend(reorders);
    Ok(out)
}

pub fn check(b: &BlockContent) -> Result<(), String> {
    if !KINDS.contains(&b.kind.as_str()) {
        return Err(format!("unknown block kind {:?} ({})", b.kind, KINDS.join(", ")));
    }
    let len: usize = b.text.encode_utf16().count();
    for m in &b.marks {
        if m.start > m.end || m.end > len {
            return Err(format!("mark {} {}..{} is outside the text ({len})", m.kind, m.start, m.end));
        }
        if m.kind == "go" && m.start == m.end {
            return Err("a link to a step has words: :go[]{…} has none. A step without words is a line of its own: ::step{…}".into());
        }
    }
    Ok(())
}

// ---- the span index -----------------------------------------------------

/// A reference from a block to a node: a mention or a live value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reference {
    pub narrative: NodeId,
    pub block: NodeId,
    /// Index into the block's marks.
    pub mark: usize,
    pub kind: String,
    pub target: NodeId,
    /// The target is not a live node: the reference is stale.
    pub stale: bool,
}

/// The node a mark's target names: `#4` or the node of `#4.size.w`.
pub fn target_node(target: &str) -> Option<NodeId> {
    let head = target.split('.').next()?;
    head.parse().ok()
}

/// Every mention and value in every narrative (the span index, derived).
pub fn references(doc: Tree<'_>) -> Vec<Reference> {
    let mut out = Vec::new();
    for n in narratives(doc) {
        for (b, c) in blocks(doc, n) {
            for (i, m) in c.marks.iter().enumerate() {
                if let Some(t) = m.target.as_deref().and_then(target_node) {
                    out.push(Reference { narrative: n, block: b, mark: i, kind: m.kind.clone(), target: t, stale: !doc.is_live(t) });
                }
            }
        }
    }
    out
}

/// Which blocks refer to `target`.
pub fn references_to(doc: Tree<'_>, target: NodeId) -> Vec<Reference> {
    references(doc).into_iter().filter(|r| r.target == target).collect()
}

/// The expression a value mark shows: `fmt(target)`, with its unit and
/// digits when it has them.
pub fn value_expr(m: &Mark) -> Option<String> {
    let t = m.target.as_deref()?;
    Some(match (&m.unit, m.digits) {
        (Some(u), Some(d)) => format!("fmt({t}, \"{u}\", {d})"),
        (Some(u), None) => format!("fmt({t}, \"{u}\")"),
        (None, Some(d)) => format!("fmt({t}, {d})"),
        (None, None) => format!("fmt({t})"),
    })
}

// ---- markdown out -------------------------------------------------------

/// A narrative as markdown: one block per paragraph. For `Form::View` each
/// block's first line starts `[#B] ` (the model's view).
pub fn to_markdown(doc: Tree<'_>, narrative: NodeId, form: Form) -> String {
    let mut out = String::new();
    let mut put = |s: String| { if !out.is_empty() { out.push('\n') } out.push_str(&s); out.push('\n') };
    let (ids, mut said): (Vec<_>, Vec<_>) = blocks(doc, narrative).into_iter().unzip();
    let quiet = line::spell(doc, narrative, &mut said, form);
    for (b, c) in said.iter().enumerate() {
        // Behind or before all links of a block it stands on a line of its own, else in it.
        let gos = || c.marks.iter().filter(|m| m.kind == "go");
        let (before, rest): (Vec<_>, Vec<_>) = quiet.iter().filter(|(q, _)| q.block == b).partition(|(q, _)| q.within == 0 && !q.after && !gos().any(|m| m.start < q.at));
        let (after, within): (Vec<_>, Vec<_>) = rest.into_iter().partition(|(q, _)| q.within == 0 && !gos().any(|m| m.start >= q.at));
        before.into_iter().for_each(|(_, s)| put(format!("::step{{{s}}}")));
        let id = if form == Form::View { format!("[{}] ", ids[b]) } else { String::new() };
        put(id + &block_markdown(c, &within));
        after.into_iter().for_each(|(_, s)| put(format!("::step{{{s}}}")));
    }
    quiet.iter().filter(|(q, _)| q.block >= said.len()).for_each(|(_, s)| put(format!("::step{{{s}}}")));
    out
}

fn block_markdown(c: &BlockContent, quiet: &[&(line::Quiet, String)]) -> String {
    let inline = || inline_markdown(&c.text, &c.marks, quiet);
    match c.kind.as_str() {
        "heading" => format!("{} {}", "#".repeat(c.level.clamp(1, 6) as usize), inline()),
        "bullet" => format!("- {}", inline()),
        "ordered" => format!("1. {}", inline()),
        "quote" => format!("> {}", inline()),
        "code" => format!("```\n{}\n```", c.text),
        "view" => {
            let attrs = &c.step;
            let caption = inline();
            if caption.is_empty() { format!("::view{{{attrs}}}") } else { format!("::view[{caption}]{{{attrs}}}") }
        }
        _ => {
            let s = inline();
            // A paragraph that starts like a block marker would read back as one.
            match s.chars().next() {
                Some('#' | '>' | '-' | '+') => format!("\\{s}"),
                _ => s,
            }
        }
    }
}

pub(crate) fn attr_value(v: &str) -> String {
    if !v.is_empty() && v.chars().all(|c| c.is_alphanumeric() || "#._-/".contains(c)) { v.to_owned() } else {
        // A bracket would end the words of a step that this is in.
        let mut out = String::from("\"");
        for c in v.chars() {
            if "\\\"[]{}".contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
        out + "\""
    }
}

/// A block's text with its marks as markdown and directives.
pub fn inline_markdown(text: &str, marks: &[Mark], quiet: &[&(line::Quiet, String)]) -> String {
    // Marks by start, longest first, so an outer one opens before an inner; of the same words a step is around the others, and code within all.
    let mut order: Vec<usize> = (0..marks.len()).filter(|&i| marks[i].kind != "value").collect();
    order.sort_by_key(|&i| (marks[i].start, std::cmp::Reverse(marks[i].end), marks[i].kind != "go", marks[i].kind == "code"));
    let values: BTreeMap<usize, &Mark> = marks.iter().filter(|m| m.kind == "value").map(|m| (m.start, m)).collect();
    let mut out = String::new();
    let mut open: Vec<usize> = Vec::new();
    let mut pos = 0usize;
    let chars: Vec<char> = text.chars().collect();
    let close = |out: &mut String, m: &Mark| match m.kind.as_str() {
        "strong" => out.push_str("**"),
        "em" => out.push('*'),
        "code" => out.push('`'),
        "mention" | "go" => out.push_str(&format!("]{{{}}}", m.target.as_deref().unwrap_or(""))),
        "link" => out.push_str(&format!("]({})", m.href.as_deref().unwrap_or(""))),
        _ => {}
    };
    let opener = |out: &mut String, m: &Mark| match m.kind.as_str() {
        "strong" => out.push_str("**"),
        "em" => out.push('*'),
        "code" => out.push('`'),
        "mention" => out.push_str(":e["),
        "go" => out.push_str(":go["),
        "link" => out.push('['),
        _ => {}
    };
    // The steps without words that stand here, in so many others.
    let mut left: Vec<&(line::Quiet, String)> = quiet.to_vec();
    let mut still = |out: &mut String, open: &[usize], pos: usize, first: bool| {
        let within = open.iter().filter(|&&i| marks[i].kind == "go").count();
        left.retain(|(q, s)| (q.at, q.within, q.first) != (pos, within, first) || { out.push_str(&format!(":step{{{s}}}")); false });
    };
    let mut next = 0usize;
    for (ci, &ch) in chars.iter().enumerate() {
        // Close what ends here (reopening anything closed early).
        let mut reopen = Vec::new();
        while open.iter().any(|&i| marks[i].end <= pos) {
            still(&mut out, &open, pos, false);
            let top = open.pop().expect("non-empty");
            close(&mut out, &marks[top]);
            if marks[top].end > pos {
                reopen.push(top);
            }
        }
        for i in reopen.into_iter().rev() {
            opener(&mut out, &marks[i]);
            open.push(i);
        }
        still(&mut out, &open, pos, false);
        while next < order.len() && marks[order[next]].start <= pos {
            let i = order[next];
            next += 1;
            if marks[i].end > pos {
                opener(&mut out, &marks[i]);
                open.push(i);
                still(&mut out, &open, pos, true);
            }
        }
        let in_code = open.iter().any(|&i| marks[i].kind == "code");
        if ch == OBJECT
            && let Some(m) = values.get(&pos)
        {
            out.push_str(&value_directive(m));
        } else if in_code {
            out.push(ch);
        } else {
            match ch {
                '\\' | '*' | '`' | '[' | ']' => {
                    out.push('\\');
                    out.push(ch);
                }
                ':' if directive_follows(&chars[ci + 1..]) => out.push_str("\\:"),
                _ => out.push(ch),
            }
        }
        pos += ch.len_utf16();
    }
    still(&mut out, &open, pos, false);
    while let Some(top) = open.pop() {
        close(&mut out, &marks[top]);
        still(&mut out, &open, pos, false);
    }
    out
}

fn directive_follows(rest: &[char]) -> bool {
    let word: String = rest.iter().take_while(|c| c.is_ascii_alphabetic()).collect();
    !word.is_empty() && matches!(rest.get(word.len()), Some('[' | '{'))
}

fn value_directive(m: &Mark) -> String {
    let mut s = format!(":val{{{}", m.target.as_deref().unwrap_or(""));
    if let Some(u) = &m.unit {
        s.push_str(&format!(" unit={}", attr_value(u)));
    }
    if let Some(d) = m.digits {
        s.push_str(&format!(" digits={d}"));
    }
    s.push('}');
    s
}

// ---- markdown in --------------------------------------------------------

/// Blocks from markdown: headings, `-` and `1.` items, `>` quotes, fenced
/// code, `::view{show=…}` and paragraphs (consecutive lines join). A
/// leading `[#B] ` (the model view's id) is ignored.
pub fn parse_markdown(md: &str) -> Text {
    let mut out = Text::default();
    let mut para: Vec<String> = Vec::new();
    let flush = |para: &mut Vec<String>, out: &mut Text| {
        if !para.is_empty() {
            out.add("paragraph", &para.join(" "));
            para.clear();
        }
    };
    let mut lines = md.lines();
    while let Some(raw) = lines.next() {
        let line = strip_id(raw.trim_end());
        let t = line.trim_start();
        if t.is_empty() {
            flush(&mut para, &mut out);
            continue;
        }
        if t.starts_with("```") {
            flush(&mut para, &mut out);
            let mut code = Vec::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                code.push(l);
            }
            out.blocks.push(BlockContent { kind: "code".into(), text: code.join("\n"), ..Default::default() });
            continue;
        }
        if let Some(r) = t.strip_prefix("::step{") {
            flush(&mut para, &mut out);
            let end = closing(r, '{', '}').unwrap_or(r.len());
            say(&mut out.said, &r[..end], None);
            // Words behind it are a paragraph.
            para.extend(r.get(end + 1..).map(|w| w.trim().to_owned()).filter(|w| !w.is_empty()));
            continue;
        }
        if let Some(rest) = t.strip_prefix("::view") {
            flush(&mut para, &mut out);
            let (caption, rest) = match rest.strip_prefix('[') {
                Some(r) => {
                    let end = closing(r, '[', ']').unwrap_or(r.len());
                    (&r[..end], r.get(end + 1..).unwrap_or(""))
                }
                None => ("", rest),
            };
            let (attrs, rest) = rest.strip_prefix('{').and_then(|r| closing(r, '{', '}').map(|e| (&r[..e], &r[e + 1..]))).unwrap_or(("", rest));
            let step = say(&mut out.said, attrs, None);
            out.add("view", caption).step = step;
            para.extend(Some(rest.trim().to_owned()).filter(|w| !w.is_empty()));
            continue;
        }
        let hashes = t.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            flush(&mut para, &mut out);
            out.add("heading", t[hashes..].trim()).level = hashes as u32;
            continue;
        }
        let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
        let ordered = Some(&t[digits..]).filter(|_| digits > 0).and_then(|t| t.strip_prefix(". ").or_else(|| t.strip_prefix(") ")));
        let bullet = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("+ "));
        if let Some((kind, body)) = [("bullet", bullet), ("ordered", ordered), ("quote", t.strip_prefix('>'))].into_iter().find_map(|(k, b)| Some((k, b?))) {
            flush(&mut para, &mut out);
            out.add(kind, body.trim());
            continue;
        }
        para.push(t.to_owned());
    }
    flush(&mut para, &mut out);
    out
}

fn strip_id(line: &str) -> &str {
    let t = line.trim_start();
    if let Some(rest) = t.strip_prefix("[#")
        && let Some(end) = rest.find("] ")
        && rest[..end].chars().all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '_')
    {
        return &rest[end + 2..];
    }
    line
}

/// The index of the bracket closing the one just before `s`, skipping
/// escapes and nested pairs.
fn closing(s: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    let (mut escaped, mut quoted, mut after, mut last) = (false, false, 0, ' ');
    for (i, c) in s.char_indices() {
        if i < after {
            continue;
        }
        let was = std::mem::replace(&mut last, c);
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if open == '{' && c == '"' {
            // What an attribute is set to may have any sign in it.
            quoted = !quoted;
        } else if quoted {
        } else if open == '[' && c == '{' && was == ']' {
            // So may the attributes of a step within the words.
            after = closing(&s[i + 1..], '{', '}').map_or(0, |end| i + end + 2);
        } else if c == open {
            depth += 1;
        } else if c == close {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

#[derive(Default, Debug)]
struct Attrs {
    id: Option<String>,
    /// A word that is no `key=value`, or all there is in quotes: a name.
    word: Option<String>,
    named: Vec<(String, String)>,
}

impl Attrs {
    fn get(&self, key: &str) -> Option<String> {
        self.named.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }
}

/// What stands between the braces of a step, or of what links to one: `#15 pitch=3; running=true until=off`. Its key.
fn say(steps: &mut Vec<Said>, braces: &str, within: Option<&str>) -> String {
    let mut s = Said { key: format!("~{}", steps.len()), within: within.map(str::to_owned), ..Said::default() };
    let (mut quoted, mut escaped) = (false, false);
    let groups = braces.split(|c| {
        let end = c == ';' && !quoted;
        quoted ^= c == '"' && !escaped;
        escaped = c == '\\' && !escaped;
        end
    });
    for a in groups.map(parse_attrs) {
        s.id = s.id.take().or(a.id.clone()).or(a.word.clone());
        for (word, to) in [("as", &mut s.name), ("show", &mut s.show), ("focus", &mut s.focus)] {
            *to = to.take().or(a.get(word));
        }
        let (over, until) = (a.get("over"), a.get("until"));
        let sets = a.named.into_iter().filter(|(k, _)| !["as", "show", "focus", "over", "until"].contains(&k.as_str()));
        s.sets.extend(sets.map(|(what, to)| Set { what, to, over: over.clone(), until: until.clone(), ..Set::default() }));
    }
    steps.push(s);
    steps[steps.len() - 1].key.clone()
}

/// `#id key=value key="quoted value"`; or a name, `the bar`.
fn parse_attrs(s: &str) -> Attrs {
    let mut a = Attrs::default();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut quoted = |i: &mut usize| {
            let mut v = String::new();
            *i += 1;
            while *i < chars.len() && chars[*i] != '"' {
                *i += (chars[*i] == '\\' && *i + 1 < chars.len()) as usize;
                v.push(chars[*i]);
                *i += 1;
            }
            *i += 1;
            v
        };
        if chars.get(i) == Some(&'"') {
            a.word = Some(quoted(&mut i));
            continue;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '=' {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        if i < chars.len() && chars[i] == '=' {
            i += 1;
            let value = if i < chars.len() && chars[i] == '"' {
                quoted(&mut i)
            } else {
                let s = i;
                while i < chars.len() && !chars[i].is_whitespace() {
                    i += 1;
                }
                chars[s..i].iter().collect()
            };
            a.named.push((word, value));
        } else if word.starts_with('#') && a.id.is_none() {
            a.id = Some(word);
        } else if !word.is_empty() {
            a.word = Some(a.word.map_or(word.clone(), |w| format!("{w} {word}")));
        }
    }
    a
}

/// Inline markdown to text and marks: `**strong**`, `*em*`, `` `code` ``,
/// `[words](href)`, `:e[words]{#id}`, `:go[words]{pitch=3 focus=#id}`, `:step{pitch=3}`, `:val{#id.facet.field unit=… digits=…}`,
/// and `\` escapes. Unclosed emphasis ends with the text.
pub fn parse_inline(s: &str, steps: &mut Vec<Said>) -> (String, Vec<Mark>) {
    let mut text = String::new();
    let mut marks = Vec::new();
    inline_into(s, &mut text, &mut marks, steps, None);
    marks.sort_by_key(|m: &Mark| (m.start, std::cmp::Reverse(m.end)));
    (text, marks)
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn inline_into(s: &str, text: &mut String, marks: &mut Vec<Mark>, steps: &mut Vec<Said>, within: Option<&str>) {
    let mut open: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut i = 0;
    let toggle = |kind: &'static str, open: &mut BTreeMap<&'static str, usize>, text: &String, marks: &mut Vec<Mark>| {
        let here = utf16_len(text);
        match open.remove(kind) {
            Some(start) if start < here => marks.push(Mark { kind: kind.into(), start, end: here, ..Default::default() }),
            Some(_) => {}
            None => {
                open.insert(kind, here);
            }
        }
    };
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().expect("in bounds");
        if c == '\\'
            && let Some(n) = rest[1..].chars().next()
        {
            text.push(n);
            i += 1 + n.len_utf8();
            continue;
        }
        if rest.starts_with("**") {
            toggle("strong", &mut open, text, marks);
            i += 2;
            continue;
        }
        if c == '*' {
            toggle("em", &mut open, text, marks);
            i += 1;
            continue;
        }
        if c == '`'
            && let Some(end) = rest[1..].find('`')
        {
            let start = utf16_len(text);
            text.push_str(&rest[1..1 + end]);
            marks.push(Mark { kind: "code".into(), start, end: utf16_len(text), ..Default::default() });
            i += end + 2;
            continue;
        }
        if let Some((kind, r)) = rest.strip_prefix(":e[").map(|r| ("mention", r)).or_else(|| rest.strip_prefix(":go[").map(|r| ("go", r)))
            && let Some(close) = closing(r, '[', ']')
            && r[close + 1..].starts_with('{')
            && let Some(attr_end) = closing(&r[close + 2..], '{', '}')
        {
            // Before what is in it, also where that has the same words.
            let (start, at) = (utf16_len(text), marks.len());
            let braces = &r[close + 2..close + 2 + attr_end];
            let target = if kind == "go" { Some(say(steps, braces, within)) } else { let a = parse_attrs(braces); a.id.or(a.word) };
            inline_into(&r[..close], text, marks, steps, target.as_deref().filter(|_| kind == "go").or(within));
            marks.insert(at, Mark { kind: kind.into(), start, end: utf16_len(text), target, ..Default::default() });
            i += rest.len() - r.len() + close + 2 + attr_end + 1;
            continue;
        }
        if let Some(r) = rest.strip_prefix(":step{")
            && let Some(end) = closing(r, '{', '}')
        {
            say(steps, &r[..end], within);
            i += 6 + end + 1;
            continue;
        }
        if let Some(r) = rest.strip_prefix(":val{")
            && let Some(end) = closing(r, '{', '}')
        {
            let attrs = parse_attrs(&r[..end]);
            let start = utf16_len(text);
            text.push(OBJECT);
            marks.push(Mark {
                kind: "value".into(),
                start,
                end: start + 1,
                unit: attrs.get("unit"),
                digits: attrs.get("digits").and_then(|d| d.parse().ok()),
                target: attrs.id.or(attrs.word),
                ..Default::default()
            });
            i += 5 + end + 1;
            continue;
        }
        if c == '['
            && let Some(close) = closing(&rest[1..], '[', ']')
            && rest[1 + close + 1..].starts_with('(')
            && let Some(end) = rest[1 + close + 2..].find(')')
        {
            let start = utf16_len(text);
            inline_into(&rest[1..1 + close], text, marks, steps, within);
            let href = rest[1 + close + 2..1 + close + 2 + end].to_owned();
            marks.push(Mark { kind: "link".into(), start, end: utf16_len(text), href: Some(href), ..Default::default() });
            i += 1 + close + 2 + end + 1;
            continue;
        }
        text.push(c);
        i += c.len_utf8();
    }
    let here = utf16_len(text);
    for (kind, start) in open {
        if start < here {
            marks.push(Mark { kind: kind.into(), start, end: here, ..Default::default() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_round_trip() {
        for md in [
            "We have a :e[10 mW laser]{#4} feeding **the** fiber.",
            "Ours is :val{#9.size.w unit=mm digits=1} wide, *about* `w0`.",
            "Then :go[the lens *slides* in]{#4}, and :go[it stops]{#7}.",
            "See [the datasheet](https://example.com/sm980) and :e[**bold** words]{#1c}.",
            "Escapes: \\*not em\\*, \\[not a link\\], a time 10\\:e\\[x\\] stays.",
        ] {
            let mut said = Vec::new();
            let (text, marks) = parse_inline(md, &mut said);
            let mut c = BlockContent { text, marks, ..Default::default() };
            c.relink(|l| said.iter().find(|s| s.key == l).and_then(|s| s.id.clone()));
            let back = inline_markdown(&c.text, &c.marks, &[]);
            assert_eq!(back, md);
        }
        let (text, marks) = parse_inline("a :e[laser]{#4} b", &mut vec![]);
        assert_eq!(text, "a laser b");
        assert_eq!(marks, vec![Mark { kind: "mention".into(), start: 2, end: 7, target: Some("#4".into()), ..Default::default() }]);
        let (text, marks) = parse_inline("x :val{#9.size.w} y", &mut vec![]);
        assert_eq!(text, format!("x {OBJECT} y"));
        assert_eq!(marks[0].kind, "value");
        assert_eq!(value_expr(&marks[0]).as_deref(), Some("fmt(#9.size.w)"));
    }

    #[test]
    fn offsets_are_utf16() {
        let (text, marks) = parse_inline("µ😀 :e[x]{#4}", &mut vec![]);
        assert_eq!(marks[0].start, 4, "µ is 1 unit, 😀 is 2, the space 1");
        assert_eq!(inline_markdown(&text, &marks, &[]), "µ😀 :e[x]{#4}");
    }

    #[test]
    fn blocks_parse() {
        let md = "# Getting light in\n\nWe have a :e[laser]{#4}\nand a fiber.\n\n- one\n- two\n1. first\n> said\n\n```\nlet x = 1;\n```\n::view[The bench]{show=bench focus=#9}\n[#2a] tagged line";
        let t = parse_markdown(md);
        let b = &t.blocks;
        let kinds: Vec<&str> = b.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(kinds, ["heading", "paragraph", "bullet", "bullet", "ordered", "quote", "code", "view", "paragraph"]);
        assert_eq!(b[1].text, "We have a laser and a fiber.");
        assert_eq!(b[6].text, "let x = 1;");
        assert_eq!((t.said[0].show.as_deref(), t.said[0].focus.as_deref(), b[7].text.as_str(), &b[7].step, t.said[0].at), (Some("bench"), Some("#9"), "The bench", &t.said[0].key, Some(7)));
        assert_eq!(b[8].text, "tagged line");
        for c in b.iter().filter(|c| c.kind != "view") {
            let again = parse_markdown(&block_markdown(c, &[])).blocks;
            assert_eq!(again, vec![c.clone()], "{}", block_markdown(c, &[]));
        }
    }
}
