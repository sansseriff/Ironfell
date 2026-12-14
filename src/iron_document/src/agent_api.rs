//! The agent's scoped reads (bitter-lesson plan 1, `BL-10`): a subtree, a
//! search and what changed since a version, each as plain DTOs the SDK
//! wraps (`src-ui/model/code-tools.ts`). Nothing here serialises the whole
//! document: a read walks only the scope it is given and stops at `limit`.
//!
//! Each read sees the store as it is; a host pulls the pages a read covers
//! first (`Store::pull_nodes`), so a resting page answers current values.

use crate::facet::{FacetKind, LeafPath};
use crate::op::{Actor, Op};
use crate::value::Slot;
use crate::{NodeId, StoreCore, Tree, Version};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The most nodes one read returns unless it asks for fewer.
pub const LIMIT: usize = 500;

/// A leaf as written and as read now: `authored` is a constant's plain
/// value or `{bind: formula}`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LeafDto {
    pub authored: serde_json::Value,
    pub resolved: serde_json::Value,
}

/// One node of a read.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeDto {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub parent: Option<String>,
    /// The composition it is on, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// What a placed picture or an entity is an instance of: `std:<key>`,
    /// or its definition's id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub def: Option<String>,
    /// A placed picture's entity, whose `args.*` are its inputs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    /// The code model whose scene this group repeats (`handle::scene_model_of`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene_of: Option<String>,
    /// A code model's named inputs, in declaration order (`handle::model_inputs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Vec<InputDto>>,
    /// What derives this node, innermost first: each repeat item and each
    /// instance it is a part of (`NodeId::expanded_parts`). Empty for an
    /// authored node.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<OwnerDto>,
    /// Its children, in order, when the read went into them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<String>>,
    /// Authored children, and children an instance or repeat derives.
    pub child_count: usize,
    pub derived_count: usize,
    /// Leaves written away from their facet's default.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub leaves: BTreeMap<String, LeafDto>,
}

/// A leaf of a node: `{ id: "#8", leaf: "let.value" }`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LeafRef {
    pub id: String,
    pub leaf: String,
}

impl LeafRef {
    fn of(l: crate::expr::Leaf) -> Self {
        LeafRef { id: l.node.to_string(), leaf: l.path.to_string() }
    }
}

/// One named input of a code model.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InputDto {
    pub name: String,
    /// The authored leaf to write to change it (`handle::ModelInput::source`);
    /// absent for a computed input, which changes only through `reads`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceDto>,
    /// Every leaf the input's formula reads.
    pub reads: Vec<LeafRef>,
}

/// An input's editable leaf, and the placed `use` that shows it when the
/// leaf is a component instance's argument (`args.level` of a placed slider).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SourceDto {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub leaf: String,
    #[serde(rename = "use", skip_serializing_if = "Option::is_none")]
    pub figure: Option<String>,
}

/// One step of what derives a node (`NodeDto::owners`).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OwnerDto {
    /// An item of a repeat (or conditional) group `of`: `item` is the
    /// item's own node, `key` its key, and `model` the code model whose
    /// scene the group draws, if it draws one.
    #[serde(rename_all = "camelCase")]
    Item {
        of: String,
        derived: bool,
        item: String,
        key: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
    /// A part of instance `of` (a placed `use` or an entity): `part` is the
    /// definition node it copies and `name` that node's name; `def` is what
    /// `of` is an instance of. `derived` when `of` is itself a part of an
    /// outer instance or item, and so not edited directly.
    #[serde(rename_all = "camelCase")]
    Part {
        of: String,
        derived: bool,
        part: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        def: Option<String>,
    },
}

/// What derives `id`, innermost first, from its id's path and the
/// document's groups and instances; works for an id no longer live, as long
/// as its owners are.
pub fn owners(doc: Tree<'_>, reactive: &crate::graph::Reactive, id: NodeId) -> Vec<OwnerDto> {
    let mut out = Vec::new();
    let mut cur = id;
    while let Some((of, local)) = cur.expanded_parts() {
        if crate::expand::is_item_owner(doc, of) {
            out.push(OwnerDto::Item {
                of: of.to_string(),
                derived: of.is_expanded(),
                item: cur.to_string(),
                key: cur.item_of(of).unwrap_or_default(),
                model: crate::handle::scene_model_of(doc, reactive, of).map(|m| m.to_string()),
            });
        } else if !of.is_item_scope() {
            // An item's own node holds its copies; the next step names the item.
            out.push(OwnerDto::Part { of: of.to_string(), derived: of.is_expanded(), part: local.to_string(), name: name(doc, local), def: instance_of(doc, of) });
        }
        cur = of;
    }
    out
}

/// Why a scope is not in the document, from what would derive it: a
/// repeat item no longer drawn, or a part its instance no longer has.
fn missing(doc: Tree<'_>, reactive: &crate::graph::Reactive, id: NodeId) -> String {
    let why = owners(doc, reactive, id).into_iter().find_map(|o| match o {
        OwnerDto::Item { of, key, model, .. } if doc.is_live(of.parse().ok()?) => Some(match model {
            Some(m) => format!(": code model {m} does not draw item key '{key}' in its scene {of} now"),
            None => format!(": group {of} has no item key '{key}' now"),
        }),
        OwnerDto::Part { of, .. } if doc.is_live(of.parse().ok()?) => Some(format!(": instance {of} has no such part now")),
        _ => None,
    });
    format!("no node {id}{}", why.unwrap_or_default())
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TreeQuery {
    /// A node, or every root when absent.
    pub scope: Option<String>,
    /// Levels below the scope to go into; all when absent.
    pub depth: Option<usize>,
    /// Go into derived children (instance parts, repeat items) too.
    pub include_derived: bool,
    /// Report each node's written leaves.
    pub leaves: Leaves,
    /// Leaves as written only, without their resolved values.
    pub authored_only: bool,
    pub limit: Option<usize>,
}

/// Which leaves a read reports: all written ones (`true`), none (`false`),
/// or a list of `facet` or `facet.field` names, `-name` leaving one out
/// (`["-query.value"]`: all but a code model's whole output). A leaf named
/// exactly is reported even at its default.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Leaves {
    All(bool),
    Only(Vec<String>),
}

impl Default for Leaves {
    fn default() -> Self {
        Leaves::All(false)
    }
}

impl Leaves {
    fn any(&self) -> bool {
        !matches!(self, Leaves::All(false))
    }
    /// Whether the list names this leaf exactly: reported even at its default.
    fn names(&self, facet: &str, field: &str) -> bool {
        matches!(self, Leaves::Only(names) if names.iter().any(|n| n.split_once('.') == Some((facet, field))))
    }
    fn wants(&self, facet: &str, field: &str) -> bool {
        let hit = |n: &str| n == facet || n.split_once('.') == Some((facet, field));
        match self {
            Leaves::All(all) => *all,
            Leaves::Only(names) => {
                let mut want = names.iter().filter(|n| !n.starts_with('-'));
                let take = want.clone().next().is_none() || want.any(|n| hit(n));
                take && !names.iter().filter_map(|n| n.strip_prefix('-')).any(hit)
            }
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct TreeAnswer {
    pub version: u64,
    /// Preorder: each node before its children.
    pub nodes: Vec<NodeDto>,
    pub truncated: bool,
    /// Nodes the read would have returned without its limit.
    pub total: usize,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FindQuery {
    /// Under this node (not itself); anywhere when absent.
    #[serde(rename = "in")]
    pub within: Option<String>,
    #[serde(rename = "type")]
    pub ty: Option<String>,
    /// A substring of the name.
    pub name: Option<String>,
    /// Instances of the definition with this name (`std:plot`).
    pub def: Option<String>,
    pub include_derived: bool,
    pub leaves: Leaves,
    pub authored_only: bool,
    pub limit: Option<usize>,
}

fn name(doc: Tree<'_>, id: NodeId) -> Option<String> {
    doc.get::<crate::facet::Name>(id).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned)
}

/// A slot as the SDK reads it.
pub fn slot_json(slot: &Slot) -> serde_json::Value {
    match slot.expr() {
        Some(e) => serde_json::json!({ "bind": e.to_string() }),
        None => slot.constant().map_or(serde_json::Value::Null, crate::query::to_plain),
    }
}

/// The composition `id` is on.
pub fn page_of(doc: Tree<'_>, id: NodeId) -> Option<NodeId> {
    let composition = crate::TypeId::lookup("composition")?;
    std::iter::successors(Some(id), |n| doc.parent_of(*n)).find(|n| doc.ty_of(*n) == Some(composition))
}

/// `std:<key>` or the definition's id, for an instance or a placed picture.
pub(crate) fn instance_of(doc: Tree<'_>, id: NodeId) -> Option<String> {
    let entity = match doc.ty_of(id)?.name() {
        "use" => crate::expand::use_entity(doc, id)?,
        "entity" => id,
        _ => return None,
    };
    let def = crate::expand::linked_definition(doc, entity)?;
    let std = doc.get::<crate::facet::Import>(def).and_then(|i| i.source.constant()).and_then(|v| v.as_str()).filter(|s| s.starts_with("std:")).map(str::to_owned);
    Some(std.unwrap_or_else(|| def.to_string()))
}

fn node_dto(store: &StoreCore, id: NodeId, go_in: bool, include_derived: bool, leaves: &Leaves, authored_only: bool) -> Option<NodeDto> {
    let doc = store.tree();
    let node = doc.live(id)?;
    let kids = doc.children(id);
    let authored_kids = if id.is_expanded() { &[][..] } else { doc.authored_children(id) };
    let session_count = authored_kids.iter().filter(|c| c.is_session()).count();
    let derived_count = kids.iter().filter(|c| !c.is_session() && c.is_expanded()).count();
    let parent = if !include_derived && !id.is_expanded() {
        store.authored().live(id).and_then(|n| n.parent)
    } else {
        doc.parent_of(id)
    };
    let shown_children = || {
        if include_derived {
            kids.iter().filter(|c| !c.is_session()).map(ToString::to_string).collect()
        } else {
            authored_kids.iter().filter(|c| !c.is_session()).map(ToString::to_string).collect()
        }
    };
    let scene_of = (node.ty.name() == "group")
        .then(|| crate::handle::scene_model_of(doc, store.reactive(), id))
        .flatten()
        .map(|m| m.to_string());
    let inputs = (node.ty.name() == "code_model").then(|| {
        crate::handle::model_inputs(doc, store.reactive(), id)
            .into_iter()
            .map(|i| InputDto {
                name: i.name,
                source: i.source.map(|l| SourceDto {
                    id: l.node.to_string(),
                    ty: doc.ty_of(l.node).map_or("?", |t| t.name()).to_owned(),
                    leaf: l.path.to_string(),
                    figure: (doc.ty_of(l.node).is_some_and(|t| t.name() == "entity"))
                        .then(|| crate::composition::figures_of(doc, l.node).into_iter().next())
                        .flatten()
                        .map(|u| u.to_string()),
                }),
                reads: i.reads.into_iter().map(LeafRef::of).collect(),
            })
            .collect()
    });
    let mut out = NodeDto {
        id: id.to_string(),
        ty: node.ty.name().to_owned(),
        name: name(doc, id),
        parent: parent.map(|p| p.to_string()),
        page: page_of(doc, id).map(|p| p.to_string()),
        def: instance_of(doc, id),
        entity: (node.ty.name() == "use").then(|| crate::expand::use_entity(doc, id)).flatten().map(|e| e.to_string()),
        scene_of,
        inputs,
        owners: owners(doc, store.reactive(), id),
        children: go_in.then(shown_children),
        child_count: authored_kids.len() - session_count,
        derived_count,
        leaves: BTreeMap::new(),
    };
    if leaves.any() {
        for facet in doc.facets_of(id) {
            let kind = facet.kind();
            if kind == FacetKind::Name {
                continue;
            }
            let default = kind.default_facet();
            for field in facet.field_names() {
                let Some(slot) = facet.get(field) else { continue };
                if !leaves.wants(kind.name(), field) || (default.get(field) == Some(slot) && !leaves.names(kind.name(), field)) {
                    continue;
                }
                let Ok(path) = LeafPath::new(kind, field) else { continue };
                let resolved = if authored_only { serde_json::Value::Null } else { store.resolved(id, path).map_or(serde_json::Value::Null, |v| crate::query::to_plain(&v)) };
                out.leaves.insert(format!("{}.{field}", kind.name()), LeafDto { authored: slot_json(slot), resolved });
            }
        }
    }
    Some(out)
}

fn parse_id(s: &str) -> Result<NodeId, String> {
    s.parse().map_err(|_| format!("{s:?} is not a node id"))
}

impl StoreCore {
    /// Whether the query `n` (a code model) has work left: an input it has
    /// not asked about, or an answer not yet published. False once its
    /// status leaves say how it answered its newest input.
    pub fn query_busy(&self, n: NodeId) -> bool {
        self.queries.to_visit().any(|q| q == n) || self.reactive.is_woken(n, FacetKind::Query)
    }

    /// Whether `n` is a runtime `code_model` the engine steps (in
    /// `owner_index.live_queries`, live, non-session, and not inside a repeat
    /// template — so never a `library` definition blueprint).
    pub fn is_live_code_model(&self, n: NodeId) -> bool {
        let doc = self.tree();
        self.owner_index.live_queries.contains(&n)
            && doc.is_live(n)
            && !n.is_session()
            && !crate::expand::in_repeat_template(doc, n)
            && doc.ty_of(n).is_some_and(|t| t.name() == "code_model")
    }

    /// Every runtime `code_model` the engine steps (authored and derived
    /// kernels across non-library roots, never definition blueprints, with no
    /// `agent_find` limit).
    pub fn live_code_models(&self) -> Vec<NodeId> {
        self.owner_index.live_queries.iter().copied().filter(|&n| self.is_live_code_model(n)).collect()
    }

    /// Models to await for a committed SDK edit. Use the same authored and
    /// solver writes that drive document invalidation, after intent translation.
    pub fn committed_models(&self, version: Version) -> Vec<NodeId> {
        let Some(tx) = self.history.log.back().filter(|tx| tx.version == version) else { return vec![] };
        let mut changes = crate::changes::Changes::default();
        changes.note(self.tree(), &self.docs.gone, tx.ops.iter().chain(&tx.derived_ops), &tx.inverse);
        let nodes = changes.created.into_iter().chain(changes.slots.iter().map(|l| l.node)).collect();
        self.model_targets(nodes, changes.slots, false)
    }

    /// A placed control can feed an external model as well as its own kernels.
    fn model_targets(&self, nodes: BTreeSet<NodeId>, mut leaves: BTreeSet<crate::expr::Leaf>, visited_only: bool) -> Vec<NodeId> {
        let doc = self.tree();
        let mut models = BTreeSet::new();
        for id in nodes {
            if self.is_live_code_model(id) { models.insert(id); }
            if doc.ty_of(id).is_some_and(|t| t.name() == "use") {
                for root in std::iter::once(id).chain(crate::expand::use_entity(doc, id)) {
                    models.extend(doc.descendants(root).into_iter().filter(|&n| self.is_live_code_model(n)));
                    for f in doc.facets_of(root) {
                        leaves.extend(crate::changes::leaves(root, f));
                    }
                }
            }
        }
        models.extend(self.reactive.code_models_reading(leaves).into_iter().filter(|&n| self.is_live_code_model(n) && (!visited_only || self.queries.published(n).is_some())));
        models.into_iter().collect()
    }

    /// Explicit node queries cover all the node's leaves. A commit can be
    /// more selective because it knows which slots were written.
    pub fn code_models_reading(&self, nodes: &[NodeId]) -> Vec<NodeId> {
        let doc = self.tree();
        let leaves = nodes.iter().flat_map(|&id| doc.facets_of(id)
            .flat_map(move |f| crate::changes::leaves(id, f))).collect();
        self.model_targets(nodes.iter().copied().collect(), leaves, true)
    }

    /// The newest query request made, and the newest that code model `n`
    /// has published an answer to (`Queries::published`).
    pub fn query_seq(&self) -> u64 {
        self.queries.seq()
    }
    /// This store replaces one whose newest request was `floor`: its
    /// requests are numbered after it, so the host's late answers to the old
    /// store are dropped (`Queries::continue_after`).
    pub fn continue_query_seq(&mut self, floor: u64) {
        self.queries.continue_after(floor);
    }
    pub fn query_published(&self, n: NodeId) -> Option<u64> {
        self.queries.published(n)
    }

    /// A scope's subtree, preorder, at most `limit` nodes (module docs).
    pub fn agent_tree(&self, q: &TreeQuery) -> Result<TreeAnswer, String> {
        let doc = self.tree();
        let roots: Vec<NodeId> = match &q.scope {
            Some(s) => {
                let id = parse_id(s)?;
                if !doc.is_live(id) {
                    return Err(missing(doc, self.reactive(), id));
                }
                vec![id]
            }
            None => doc.roots().iter().copied().filter(|r| !r.is_session()).collect(),
        };
        let limit = q.limit.unwrap_or(LIMIT);
        let (mut nodes, mut total) = (Vec::new(), 0usize);
        let mut stack: Vec<(NodeId, usize)> = roots.into_iter().rev().map(|r| (r, 0)).collect();
        while let Some((id, depth)) = stack.pop() {
            let go_in = q.depth.is_none_or(|d| depth < d);
            total += 1;
            if nodes.len() < limit
                && let Some(dto) = node_dto(self, id, go_in, q.include_derived, &q.leaves, q.authored_only)
            {
                nodes.push(dto);
            }
            if go_in {
                if q.include_derived {
                    let kids = doc.children(id);
                    stack.extend(kids.iter().rev().filter(|c| !c.is_session()).map(|c| (*c, depth + 1)));
                } else {
                    let kids = doc.authored_children(id);
                    stack.extend(kids.iter().rev().filter(|c| !c.is_session()).map(|c| (*c, depth + 1)));
                }
            }
        }
        Ok(TreeAnswer { version: self.authored().version().0, truncated: total > nodes.len(), nodes, total })
    }

    /// Nodes matching every filter given, in document order.
    pub fn agent_find(&self, q: &FindQuery) -> Result<TreeAnswer, String> {
        let doc = self.tree();
        let within = q.within.as_deref().map(parse_id).transpose()?;
        let ty = q.ty.as_deref().map(|t| crate::TypeId::lookup(t).ok_or_else(|| format!("no node type {t:?}"))).transpose()?;
        // `std:key`, an id or a definition's name; one the document lacks matches nothing.
        let def = q.def.as_deref().map(|d| match d.strip_prefix("std:") {
            Some(key) => crate::standard::find(doc, key),
            None => d.parse::<NodeId>().ok().or_else(|| doc.nodes_of_type(crate::TypeId::lookup("definition")?).find(|n| name(doc, *n).as_deref() == Some(d))),
        });
        if def == Some(None) {
            return Ok(TreeAnswer { version: self.authored().version().0, nodes: Vec::new(), truncated: false, total: 0 });
        }
        let def = def.flatten();
        let candidates: Vec<NodeId> = match (within, ty) {
            (Some(w), Some(t)) => doc.nodes_of_type_in(w, t),
            (Some(w), None) => doc.descendants(w),
            (None, Some(t)) => doc.nodes_of_type(t).collect(),
            (None, None) => doc.live_nodes().map(|n| n.id).collect(),
        };
        let limit = q.limit.unwrap_or(LIMIT);
        let (mut nodes, mut total) = (Vec::new(), 0usize);
        for id in candidates {
            if id.is_session() || (!q.include_derived && id.is_expanded()) || within == Some(id) || !doc.is_live(id) {
                continue;
            }
            if let Some(t) = ty
                && doc.ty_of(id) != Some(t)
            {
                continue;
            }
            if let Some(n) = &q.name
                && !name(doc, id).is_some_and(|x| x.contains(n.as_str()))
            {
                continue;
            }
            if let Some(d) = def
                && doc.get::<crate::facet::Instance>(id).and_then(|i| i.def.constant()).and_then(|v| v.as_ref()) != Some(d)
            {
                continue;
            }
            total += 1;
            if nodes.len() < limit
                && let Some(dto) = node_dto(self, id, false, q.include_derived, &q.leaves, q.authored_only)
            {
                nodes.push(dto);
            }
        }
        Ok(TreeAnswer { version: self.authored().version().0, truncated: total > nodes.len(), nodes, total })
    }

    /// What the document's transactions changed after `since`, from the
    /// log (no snapshot): each leaf set on a node that existed before, as
    /// it was then and is now; nodes made and still there; nodes there
    /// before and deleted. `before` is as written then (`{bind}` for a
    /// formula), `after` as it reads now. `gap` when the log no longer
    /// reaches back.
    pub fn agent_changes(&self, since: u64) -> AgentChanges {
        let doc = self.tree();
        let version = self.authored().version().0;
        let Some(txs) = self.log_since(Version(since)) else {
            return AgentChanges { since, version, gap: true, ..AgentChanges::default() };
        };
        let actor = |a: Actor| match a {
            Actor::Human => "human",
            Actor::Model => "model",
            Actor::System => "system",
        };
        let mut leaves: BTreeMap<(NodeId, LeafPath), (Slot, &'static str)> = BTreeMap::new();
        let mut made: BTreeMap<NodeId, (String, &'static str)> = BTreeMap::new();
        let mut gone: BTreeMap<NodeId, String> = BTreeMap::new();
        for tx in txs {
            for op in &tx.ops {
                match op {
                    Op::Create { id, ty, .. } => {
                        made.insert(*id, (ty.name().to_owned(), actor(tx.actor)));
                    }
                    Op::Delete { id } => {
                        if made.remove(id).is_none() {
                            let ty = tx.inverse.iter().find_map(|o| match o {
                                Op::Create { id: c, ty, .. } if c == id => Some(ty.name().to_owned()),
                                _ => None,
                            });
                            gone.insert(*id, ty.unwrap_or_default());
                        }
                    }
                    Op::Set { id, path, .. } if !made.contains_key(id) => {
                        let before = tx.inverse.iter().find_map(|o| match o {
                            Op::Set { id: i, path: p, slot } if i == id && p == path => Some(slot.clone()),
                            _ => None,
                        });
                        match leaves.get_mut(&(*id, *path)) {
                            Some(entry) => entry.1 = actor(tx.actor),
                            None => {
                                if let Some(b) = before {
                                    leaves.insert((*id, *path), (b, actor(tx.actor)));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let leaf_changes = leaves
            .into_iter()
            .filter(|((id, _), _)| doc.is_live(*id) && !gone.contains_key(id))
            .filter_map(|((id, path), (before, by))| {
                let after = doc.leaf(id, path)?;
                // What it reads as now: a value written as a formula, resolved.
                let now = self.resolved(id, path).map_or_else(|| slot_json(after), |v| crate::query::to_plain(&v));
                (*after != before).then(|| LeafChange {
                    id: id.to_string(),
                    name: name(doc, id),
                    ty: doc.ty_of(id).map_or("?", |t| t.name()).to_owned(),
                    leaf: path.to_string(),
                    before: slot_json(&before),
                    after: now,
                    actor: by,
                })
            })
            .collect();
        let created = made
            .into_iter()
            .filter(|(id, _)| doc.is_live(*id))
            .map(|(id, (ty, by))| Made { id: id.to_string(), ty, name: name(doc, id), parent: doc.parent_of(id).map(|p| p.to_string()), page: page_of(doc, id).map(|p| p.to_string()), actor: by })
            .collect();
        let deleted = gone.into_iter().filter(|(id, _)| !doc.is_live(*id)).map(|(id, ty)| Gone { id: id.to_string(), ty }).collect();
        AgentChanges { since, version, gap: false, leaves: leaf_changes, created, deleted }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct AgentChanges {
    pub since: u64,
    pub version: u64,
    pub gap: bool,
    pub leaves: Vec<LeafChange>,
    pub created: Vec<Made>,
    pub deleted: Vec<Gone>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LeafChange {
    pub id: String,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub ty: String,
    pub leaf: String,
    pub before: serde_json::Value,
    pub after: serde_json::Value,
    pub actor: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct Made {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub name: Option<String>,
    pub parent: Option<String>,
    pub page: Option<String>,
    pub actor: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct Gone {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
}
