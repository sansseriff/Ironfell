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
    /// Why its formula has no value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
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
    /// The code model whose scene this group repeats (`handle::scene_model_of`),
    /// only when a single model owns it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene_of: Option<String>,
    /// Every code model whose `'scene'` list this group repeats (`scenes::scene_sources`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scene_models: Vec<String>,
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
#[serde(rename_all = "camelCase")]
pub struct InputDto {
    pub name: String,
    /// Provenance: `"source"`, `"computed"`, `"instance"`, or `"time"` (`5B-4`).
    pub kind: crate::handle::InputKind,
    /// The authored leaf to write to change it (`handle::ModelInput::source`);
    /// absent for computed, instance-owned and time-driven inputs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceDto>,
    /// For `kind == Instance`, the authored instance owning the leaf.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<InstanceOwnerDto>,
    /// Every leaf the input's formula directly reads.
    pub reads: Vec<LeafRef>,
    /// Terminal dependencies after following intermediate bindings when they
    /// differ from `reads` (e.g. upstream models or clocks read through lets/ports).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub depends: Vec<LeafRef>,
}

/// The authored instance owning an `InputKind::Instance` input.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceOwnerDto {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub def: Option<String>,
    #[serde(rename = "use", skip_serializing_if = "Option::is_none")]
    pub figure: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<String>,
}

/// An input's editable leaf, its placed figure(s) when it is a component
/// instance's argument (`args.level` of a placed slider), and its linear
/// conversion / units when scaled or physical (`5B-5`, `5B-6`).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDto {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub leaf: String,
    /// Placed `use` showing this entity, only when there is a single live figure (`5B-6`).
    #[serde(rename = "use", skip_serializing_if = "Option::is_none")]
    pub figure: Option<String>,
    /// All live figures showing this entity when there are multiple (`5B-6`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<String>,
    /// Linear factor `a` in `input = a * source + b`, when not identity (`5B-5`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// Linear offset `b` in `input = a * source + b`, when non-zero (`5B-5`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<f64>,
    /// Unit of the source leaf (SI unit for a quantity leaf, slider's `args.unit`
    /// when a quantity, or slider's `args.suffix`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// SI unit of the model input when it evaluates to a physical quantity (`"W"`, …).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_unit: Option<String>,
}

/// One step of what derives a node (`NodeDto::owners`).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OwnerDto {
    /// An item of a repeat (or conditional) group `of`: `item` is the
    /// item's own node, `key` its preserved key (`5B-3`), `template` the
    /// authored template node this copy came from for an ordinary repeat
    /// (`5B-8`), `model` the unique code model whose scene the group draws,
    /// and `models` every code model feeding a scene group (`5B-9`).
    #[serde(rename_all = "camelCase")]
    Item {
        of: String,
        derived: bool,
        item: String,
        key: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        template: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        models: Vec<String>,
    },
    /// A part of instance `of` (a placed `use` or an entity): `part` is the
    /// definition node it copies and `name` that node's name; `def` is what
    /// `of` is an instance of. `derived` when `of` is itself a part of an
    /// outer instance or item, and so not edited directly. When `of` is an
    /// authored `entity`, `use` (unique) or `uses` (multiple) names its figures.
    #[serde(rename_all = "camelCase")]
    Part {
        of: String,
        derived: bool,
        part: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        def: Option<String>,
        #[serde(rename = "use", skip_serializing_if = "Option::is_none")]
        figure: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        uses: Vec<String>,
    },
}

/// Live authored figures (`use` nodes) showing `entity`, in deterministic id order.
fn authored_figures(doc: Tree<'_>, entity: NodeId) -> Vec<NodeId> {
    if !doc.ty_of(entity).is_some_and(|t| t.name() == "entity") {
        return Vec::new();
    }
    let mut figs: Vec<NodeId> = crate::composition::figures_of(doc, entity)
        .into_iter()
        .filter(|u| !u.is_expanded() && !u.is_session())
        .collect();
    figs.sort();
    figs.dedup();
    figs
}

/// Split `figs` into `(single_use, multiple_uses)` so callers never receive an
/// arbitrary first figure when an entity has several (`5B-6`).
fn figure_targets(figs: Vec<NodeId>) -> (Option<String>, Vec<String>) {
    match figs.as_slice() {
        [] => (None, Vec::new()),
        [only] => (Some(only.to_string()), Vec::new()),
        many => (None, many.iter().map(ToString::to_string).collect()),
    }
}

/// The original item key for repeat item scope `cur` of `of`, preserving
/// Unicode and punctuation keys instead of the sanitized ASCII path step (`5B-3`).
fn item_key_text(doc: Tree<'_>, reactive: &crate::graph::Reactive, of: NodeId, cur: NodeId) -> String {
    let step = cur.item_of(of).unwrap_or_default();
    let label = |v: &crate::value::Value| {
        v.field("key").or_else(|| v.field("id")).unwrap_or(v).as_str().map(str::to_owned)
    };
    if doc.is_live(cur)
        && let Some(v) = reactive.read(doc, crate::expr::Leaf { node: cur, path: "item.value".parse().unwrap() })
    {
        return label(&v).unwrap_or(step);
    }
    // Omission removes the live copy. Match by the exact identity assigned
    // during expansion, including index-keyed rows and custom key functions.
    let read = |path: &str| reactive.read(doc, crate::expr::Leaf { node: of, path: path.parse().unwrap() });
    if doc.is_live(of)
        && let Some(rows) = read("repeat.each").and_then(|v| v.elements())
        && let Ok(keys) = crate::item_keys(&rows, true, read("repeat.key").as_ref())
        && let Some(i) = keys.iter().position(|key| key == &step)
        && let Some(key) = label(&rows[i])
    {
        return key;
    }
    step
}

/// What derives `id`, innermost first, from its id's path and the
/// document's groups and instances; works for an id no longer live, as long
/// as its owners are.
pub fn owners(doc: Tree<'_>, reactive: &crate::graph::Reactive, id: NodeId) -> Vec<OwnerDto> {
    let mut out = Vec::new();
    let mut cur = id;
    let mut item_template: Option<NodeId> = None;
    while let Some((of, local)) = cur.expanded_parts() {
        if crate::expand::is_item_owner(doc, of) {
            let scene_models: Vec<String> = crate::scenes::scene_sources(doc, reactive, of)
                .unwrap_or_default()
                .into_iter()
                .map(|m| m.to_string())
                .collect();
            let model = crate::handle::scene_model_of(doc, reactive, of).map(|m| m.to_string());
            let tpl = item_template.take();
            let template = tpl.filter(|&t| scene_models.is_empty() && !of.is_expanded() && doc.is_live(t)).map(|t| t.to_string());
            out.push(OwnerDto::Item {
                of: of.to_string(),
                derived: of.is_expanded(),
                item: cur.to_string(),
                key: item_key_text(doc, reactive, of, cur),
                template,
                model,
                models: scene_models,
            });
        } else if of.is_item_scope() {
            // An item's own node holds its copies; remember the template child
            // for the enclosing repeat step.
            item_template = Some(local);
        } else {
            item_template = None;
            let (figure, uses) = if !of.is_expanded() { figure_targets(authored_figures(doc, of)) } else { (None, Vec::new()) };
            out.push(OwnerDto::Part {
                of: of.to_string(),
                derived: of.is_expanded(),
                part: local.to_string(),
                name: name(doc, local),
                def: instance_of(doc, of),
                figure,
                uses,
            });
        }
        cur = of;
    }
    out
}

/// Why a scope is not in the document, from tombstones or what would derive it:
/// a deleted node, an omitted or undrawn repeat item, or a part its instance no
/// longer has (`5C-6`, `5B-3`).
fn missing(doc: Tree<'_>, reactive: &crate::graph::Reactive, id: NodeId) -> String {
    if let Some(v) = doc.node(id).and_then(|n| n.tombstoned) {
        return format!("no node {id}: was deleted at version {}", v.0);
    }
    let why = owners(doc, reactive, id).into_iter().find_map(|o| match o {
        OwnerDto::Item { of, key, model, models, .. } => {
            let of_id: NodeId = of.parse().ok()?;
            if doc.is_live(of_id) {
                let step = id.item_of(of_id).unwrap_or_default();
                let omitted = LeafPath::new(FacetKind::Repeat, "omit")
                    .ok()
                    .and_then(|path| reactive.read(doc, crate::expr::Leaf { node: of_id, path }))
                    .and_then(|v| v.elements())
                    .is_some_and(|els| els.iter().any(|e| e.as_str() == Some(step.as_str())));
                return Some(match (omitted, model, models.is_empty()) {
                    (true, Some(m), _) => format!(": item key '{key}' of code model {m} is omitted in its scene {of}"),
                    (true, None, false) => format!(": item key '{key}' of scene {of} (code models {}) is omitted", models.join(", ")),
                    (true, None, true) => format!(": item key '{key}' of group {of} is omitted"),
                    (false, Some(m), _) => format!(": code model {m} does not draw item key '{key}' in its scene {of} now"),
                    (false, None, false) => format!(": scene {of} (code models {}) does not draw item key '{key}' now", models.join(", ")),
                    (false, None, true) => format!(": group {of} has no item key '{key}' now"),
                });
            }
            doc.node(of_id).and_then(|n| n.tombstoned).map(|v| format!(": owner {of} was deleted at version {}", v.0))
        }
        OwnerDto::Part { of, .. } => {
            let of_id: NodeId = of.parse().ok()?;
            if doc.is_live(of_id) {
                Some(format!(": instance {of} has no such part now"))
            } else {
                doc.node(of_id).and_then(|n| n.tombstoned).map(|v| format!(": owner {of} was deleted at version {}", v.0))
            }
        }
    });
    let why = why.or_else(|| {
        let root = id.expanded_root()?;
        if let Some(v) = doc.node(root).and_then(|n| n.tombstoned) {
            Some(format!(": owner {root} was deleted at version {}", v.0))
        } else if !doc.is_live(root) {
            Some(format!(": owner {root} is not in the document"))
        } else {
            None
        }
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
    /// An internal inventory reads all matches in one document version.
    pub all: bool,
    pub types: Vec<String>,
    /// Requested facet.field names whose bindings suffice. Keep a mixed
    /// inventory at one version without materializing large computed values.
    pub authored_fields: Vec<String>,
    pub page_children: bool,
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

/// Source and input units for an editable model input (`5B-5`).
fn source_units(store: &StoreCore, source: crate::expr::Leaf, read_leaf: Option<crate::expr::Leaf>, linear: Option<(f64, f64)>) -> (Option<String>, Option<String>) {
    let doc = store.tree();
    let mut unit = store.resolved(source.node, source.path).and_then(|v| match v {
        crate::value::Value::Quantity { dim, .. } if !dim.is_none() => Some(dim.canonical_unit()),
        _ => None,
    });
    let input_dim = read_leaf.and_then(|r| store.resolved(r.node, r.path)).and_then(|v| match v {
        crate::value::Value::Quantity { dim, .. } if !dim.is_none() => Some(dim),
        _ => None,
    });
    let mut input_unit = input_dim.map(|d| d.canonical_unit());
    if doc.ty_of(source.node).is_some_and(|t| t.name() == "entity") && source.path.facet == FacetKind::Args && source.path.field == "level" {
        if let Ok(unit_path) = LeafPath::new(FacetKind::Args, "unit")
            && let Some(u) = store.resolved(source.node, unit_path)
        {
            match u {
                crate::value::Value::Quantity { dim, .. } if !dim.is_none() => {
                    unit = Some(u.to_string());
                    if input_unit.is_none() {
                        input_unit = Some(dim.canonical_unit());
                    }
                }
                _ => {
                    if let Ok(sfx_path) = LeafPath::new(FacetKind::Args, "suffix")
                        && let Some(crate::value::Value::Str(sfx)) = store.resolved(source.node, sfx_path)
                        && !sfx.trim().is_empty()
                    {
                        unit = Some(sfx.trim().to_owned());
                    }
                }
            }
        }
        if unit.is_none()
            && let (Some(dim), Some((a, b))) = (input_dim, linear)
            && b.abs() <= 1e-12
        {
            unit = Some(crate::value::Value::Quantity { si: a, dim }.to_string());
        }
    }
    (unit, input_unit)
}

fn node_dto(store: &StoreCore, id: NodeId, go_in: bool, include_derived: bool, leaves: &Leaves, authored_only: bool, authored_fields: &[String]) -> Option<NodeDto> {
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
    let scene_models = if node.ty.name() == "group" {
        crate::scenes::scene_sources(doc, store.reactive(), id)
            .unwrap_or_default()
            .into_iter()
            .map(|m| m.to_string())
            .collect()
    } else {
        Vec::new()
    };
    let inputs = (node.ty.name() == "code_model").then(|| {
        crate::handle::model_inputs(doc, store.reactive(), id)
            .into_iter()
            .map(|i| {
                let read_leaf = i.reads.first().copied();
                let source = i.source.map(|src| {
                    let l = src.leaf;
                    let (figure, uses) = figure_targets(authored_figures(doc, l.node));
                    let (scale, offset) = match src.linear {
                        Some((a, b)) => (Some(a), (b.abs() > 1e-12).then_some(b)),
                        None => (None, None),
                    };
                    let (unit, input_unit) = source_units(store, l, read_leaf, src.linear);
                    SourceDto {
                        id: l.node.to_string(),
                        ty: doc.ty_of(l.node).map_or("?", |t| t.name()).to_owned(),
                        leaf: l.path.to_string(),
                        figure,
                        uses,
                        scale,
                        offset,
                        unit,
                        input_unit,
                    }
                });
                let owner = i.instance.and_then(|l| {
                    let root = l.node.expanded_root()?;
                    let (figure, uses) = figure_targets(authored_figures(doc, root));
                    Some(InstanceOwnerDto {
                        id: root.to_string(),
                        ty: doc.ty_of(root).map_or("?", |t| t.name()).to_owned(),
                        def: instance_of(doc, root),
                        figure,
                        uses,
                    })
                });
                let depends = if i.depends != i.reads { i.depends.into_iter().map(LeafRef::of).collect() } else { Vec::new() };
                InputDto {
                    name: i.name,
                    kind: i.kind,
                    source,
                    owner,
                    reads: i.reads.into_iter().map(LeafRef::of).collect(),
                    depends,
                }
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
        scene_models,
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
                let key = format!("{}.{field}", kind.name());
                let resolved = if authored_only || authored_fields.contains(&key) { serde_json::Value::Null } else { store.resolved(id, path).map_or(serde_json::Value::Null, |v| crate::query::to_plain(&v)) };
                out.leaves.insert(key, LeafDto { authored: slot_json(slot), resolved, error: store.reactive().errors.get(&crate::expr::Leaf { node: id, path }).cloned() });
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
    /// status leaves say how it answered its newest input. A feed goes on by
    /// itself: only what its source says first is waited for, or told of by an
    /// edit, whatever its inputs do meanwhile (plans/specs/shared-memory.md §4).
    pub fn query_busy(&self, n: NodeId) -> bool {
        if self.is_feed(n) {
            let field = |field| self.resolved(n, LeafPath { facet: FacetKind::Query, field });
            let source = field("source");
            let source = self.with_imports(source.as_ref().and_then(crate::Value::as_str).unwrap_or_default(), self.queries.linked(n));
            // One whose input fails is asked nothing. That a program it reads has not answered is no failure.
            return (field("input").is_some() || self.reads_a_placeholder(n)) && !self.queries.told(n, &source.text);
        }
        self.queries.busy(n) || self.program_busy(n) || self.reactive.is_woken(n, FacetKind::Query)
    }

    /// An idle model with no usable input cannot make progress until edited.
    pub fn can_request_model(&self, id: NodeId) -> bool {
        let field = |field| self.resolved(id, LeafPath { facet: FacetKind::Query, field });
        field("model").as_ref().and_then(crate::Value::as_str).is_some_and(|m| !m.is_empty())
            && field("input").is_some()
    }

    /// Whether `n` is a runtime `code_model` or feed the engine steps (in
    /// `owner_index.query_owner`, live, non-session, and not inside a repeat
    /// template — so never a `library` definition blueprint).
    pub fn is_live_code_model(&self, n: NodeId) -> bool {
        let doc = self.tree();
        self.owner_index.query_owner.contains_key(&n)
            && doc.is_live(n)
            && !n.is_session()
            && !crate::expand::in_repeat_template(doc, n)
            && (self.is_program(n) || self.is_feed(n))
    }

    /// Every runtime `code_model` the engine steps (authored and derived
    /// kernels across non-library roots, never definition blueprints, with no
    /// `agent_find` limit).
    pub fn live_code_models(&self) -> Vec<NodeId> {
        let mut ids: Vec<_> = self.owner_index.query_owner.keys().copied().filter(|&n| self.is_live_code_model(n)).collect();
        ids.sort();
        ids
    }

    /// Models to await for a committed SDK edit. Use the same authored and
    /// solver writes that drive document invalidation, after intent translation.
    pub fn committed_models(&self, version: Version) -> Vec<NodeId> {
        let Some(tx) = self.history.log.back().filter(|tx| tx.version == version) else { return vec![] };
        let mut changes = crate::changes::Changes::default();
        changes.note(self.tree(), &self.docs.gone, tx.ops.iter().chain(&tx.derived_ops), &tx.inverse);
        let nodes = changes.created.into_iter().chain(changes.slots.iter().map(|l| l.node)).collect();
        let mut models = self.model_targets(nodes, changes.slots, false);
        let imports = self.importers_of(tx.ops.iter().chain(&tx.inverse));
        models.extend(self.model_targets(imports.iter().copied().collect(), Default::default(), false).into_iter().filter(|n| !models.contains(n)).collect::<Vec<_>>());
        models.retain(|&n| !self.is_feed(n) || self.query_busy(n));
        models
    }

    /// The automatic layout report follows the pending edit, including
    /// the old parents of removed or moved drawings and reached models.
    pub fn layout_pages(&self, models: &[NodeId]) -> BTreeMap<String, String> {
        let doc = self.tree();
        let (changed, _, _) = self.reactive.peek();
        let pages: BTreeSet<_> = self.pending.nodes().into_iter().chain(changed.iter().map(|l| l.node))
            .chain(models.iter().copied()).filter_map(|n| crate::composition::composition_of(doc, n)).collect();
        pages.into_iter().filter(|&c| !c.is_session() && !doc.children(c).is_empty()
            && crate::composition::dims(doc, c) == Some(crate::composition::Dims::Two))
            .map(|c| (c.to_string(), name(doc, c).unwrap_or_else(|| c.to_string()))).collect()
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
        models.extend(self.reactive.code_models_reading(leaves).into_iter().filter(|&n| self.is_live_code_model(n) && (!visited_only || self.query_published(n).is_some())));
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
        self.programs.answered(n).or_else(|| self.queries.published(n))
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
                && let Some(dto) = node_dto(self, id, go_in, q.include_derived, &q.leaves, q.authored_only, &[])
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
            (None, None) if !q.types.is_empty() => {
                let mut ids = std::collections::BTreeSet::new();
                for name in &q.types {
                    let t = crate::TypeId::lookup(name).ok_or_else(|| format!("no node type {name:?}"))?;
                    ids.extend(doc.nodes_of_type(t));
                    if q.page_children && name == "composition" {
                        for page in doc.nodes_of_type(t) {
                            ids.extend(doc.authored_children(page).iter().copied());
                        }
                    }
                }
                ids.into_iter().collect()
            }
            (None, None) if !q.include_derived => self.authored().live_nodes().map(|n| n.id).collect(),
            (Some(w), Some(t)) => doc.nodes_of_type_in(w, t),
            (Some(w), None) => doc.descendants(w),
            (None, Some(t)) => doc.nodes_of_type(t).collect(),
            (None, None) => doc.live_nodes().map(|n| n.id).collect(),
        };
        let limit = q.limit.or_else(|| (!q.all).then_some(LIMIT));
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
            if limit.is_none_or(|n| nodes.len() < n)
                && let Some(dto) = node_dto(self, id, false, q.include_derived, &q.leaves, q.authored_only, &q.authored_fields)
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
                let mut now = self.resolved(id, path).map_or_else(|| slot_json(after), |v| crate::query::to_plain(&v));
                if *after == before { return None; }
                let mut prior = slot_json(&before);
                // Omission stores repeat IDs. Report the original scene keys on both sides
                // of a deletion or undo, even when the item itself is no longer live.
                if path.facet == FacetKind::Repeat && path.to_string() == "repeat.omit"
                    && let Some(rows) = self.resolved(id, "repeat.each".parse().unwrap()).and_then(|v| v.elements())
                {
                    let keys: BTreeMap<_, _> = rows.iter().filter_map(|row| Some((
                        row.field("id")?.as_str()?, row.field("key")?.as_str()?
                    ))).collect();
                    for value in [&mut prior, &mut now] {
                        if let Some(ids) = value.as_array_mut() {
                            for item in ids {
                                if let Some(key) = item.as_str().and_then(|k| keys.get(k)) {
                                    *item = (*key).into();
                                }
                            }
                        }
                    }
                }
                Some(LeafChange {
                    id: id.to_string(),
                    name: name(doc, id),
                    ty: doc.ty_of(id).map_or("?", |t| t.name()).to_owned(),
                    leaf: path.to_string(),
                    before: prior,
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
