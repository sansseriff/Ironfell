//! Canonical JSON.
//!
//! Flat tables keyed by id, sorted keys, one record per line, a schema
//! version at the top. Nesting would encode location, and identity is
//! separate from location (plans/specs/document-spine.md §7). The layout is chosen
//! so that a git diff of a saved file reads as an op log.

use crate::expr::Leaf;
use crate::facet::{Facet, FacetKind, LeafPath};
use crate::document::{Counters, Document, Node, Relation};
use crate::id::{NodeId, RelationId, ScopeId, Version};
use crate::order::OrderKey;
use crate::registry::TypeId;
use crate::value::{Slot, Value};
use serde_json::{Map, Value as J, json};
use std::collections::BTreeMap;
use std::fmt;

/// The format's version. Only this one loads: there are no saved files
/// from earlier versions to keep (decided 2026-11-02), so a format change
/// bumps it and drops the old reader rather than migrating. In schema 32 a code
/// model's shapes are nodes of their own kinds, copied from one child of each
/// in its one scene group (`drawn.rs`), with no formulas. Schema 31 has one kind
/// of code model: a `code:js` source calls `defineModel` with signals, and
/// `run()` is gone (plans/specs/one-graph.md OG-5). Schema 30 adds light
/// nodes and composition.ground. Schema 29 stores
/// numeric transform3d axes and template dimensions. Schema 28 adds
/// CSS min/max sizes to layout containers (`layout.min_w` … `layout.max_h`)
/// and drops the `slider-accent` token (sliders take the theme's accent).
/// Schema 27 types
/// `mesh.image` as an asset reference (`{"asset": "<sha256>"}`, `asset('…')`
/// in a formula) instead of text, so saving walks authored references for
/// its manifest (plans/integration-recovery.md 2A). Schema 26 moves
/// image plane pixels out of the document into content-addressed assets
/// (`mesh.image`, `mesh.image_width`, `mesh.image_height`, and `mesh.crop_*`).
/// Schema 25 adds
/// indexed mesh geometry, unlit surfaces and per-mesh roughness and
/// metallic. Schema 24
/// re-cut `std:plot`'s ports into lists of records (`series`, `marks`,
/// `lines`; bitter-lesson `BL-2`), so a document's saved copy of the old
/// plot is not reused; 23
/// added `query.source` and the `code_model` node (code-model-experiment.md); 22
/// moved machine states' values into patches (`EN-15`); 21 moved clips into their page's timeline (`EN-20`); 20
/// added the `blur` and `mask` facets (layer blur, use as mask); 19
/// added `trace.profile` (the signal fiber); 18
/// refused shapes outside a page (`EN-18`); 17
/// dropped `on.node` (an action listens on its parent, `EN-18`); 16 added
/// flat persisted solver poses (`solved`, `Op::Solve`, EN-12); 15 added
/// `layout.contain`; 14 permits a context on component templates; 13 added
/// themed slider colours; 12 made
/// ids `client_counter` and the header's counters one per client; 11 added
/// `composition.grid_snap`; 10 the composition canvas settings
/// (background, grid); 9 named
/// the scope in the header (scopes.md §3); 8 packed paths' outlines into
/// `path.d`; history before that is in git.
pub const SCHEMA: u64 = 32;

#[derive(Debug, Clone, PartialEq)]
pub struct LoadError(pub String);

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot load document: {}", self.0)
    }
}
impl std::error::Error for LoadError {}

fn node_json(n: &Node) -> J {
    let mut m = Map::new();
    m.insert("ty".into(), json!(n.ty.name()));
    m.insert(
        "parent".into(),
        n.parent.map(|p| json!(p.to_string())).unwrap_or(J::Null),
    );
    m.insert("order".into(), json!(n.order.as_str()));
    if let Some(v) = n.tombstoned {
        m.insert("tombstoned".into(), json!(v.0));
    }
    J::Object(m)
}

/// Serialise to the canonical text form.
pub fn save(doc: &Document) -> String {
    let next = doc.counters();
    let (next_ids, next_rels) = (counters_json(&next.nodes), counters_json(&next.relations));
    let mut out = String::new();
    let scope = doc
        .scope()
        .map(|s| format!(" \"scope\": \"{s}\","))
        .unwrap_or_default();
    out.push_str(&format!(
        "{{\"schema\": {SCHEMA},{scope} \"next_ids\": {next_ids}, \"next_rels\": {next_rels}, \"version\": {},\n",
        doc.version().0
    ));

    out.push_str(" \"nodes\": {");
    let mut first = true;
    // The session tier (selection and the like) is never saved, nor are
    // instances' expanded nodes: they are derived on load.
    for (id, n) in doc.raw_nodes().iter().filter(|(id, _)| !id.is_session() && !id.is_expanded()) {
        out.push_str(if first { "\n" } else { ",\n" });
        first = false;
        out.push_str(&format!("  \"{id}\": {}", n_compact(&node_json(n))));
    }
    out.push_str("\n },\n");

    out.push_str(" \"facets\": {");
    let mut first_kind = true;
    for (kind, table) in doc.raw_facets() {
        if table.keys().all(|id| id.is_session() || id.is_expanded()) {
            continue;
        }
        out.push_str(if first_kind { "\n" } else { ",\n" });
        first_kind = false;
        out.push_str(&format!("  \"{}\": {{", kind.name()));
        let mut first = true;
        for (id, c) in table.iter().filter(|(id, _)| !id.is_session() && !id.is_expanded()) {
            out.push_str(if first { "\n" } else { ",\n" });
            first = false;
            out.push_str(&format!("   \"{id}\": {}", n_compact(&c.to_json())));
        }
        out.push_str("\n  }");
    }
    out.push_str("\n },\n");

    out.push_str(" \"relations\": [");
    let mut first = true;
    // A relation to an expanded node (a connection to an instance's port)
    // is saved by its id, which the instance re-derives on load.
    for r in doc.relations().filter(|r| !r.id.is_session() && !r.from.is_session() && !r.to.is_session() && !r.from.is_expanded() && !r.id.is_expanded()) {
        out.push_str(if first { "\n" } else { ",\n" });
        first = false;
        out.push_str(&format!(
            "  {}",
            n_compact(&serde_json::to_value(r).expect("relation serialises"))
        ));
    }
    if doc.solved().is_empty() {
        out.push_str("\n ]}\n");
    } else {
        out.push_str("\n ],\n \"solved\": {");
        let mut first = true;
        for (leaf, slot) in doc.solved() {
            let Some(v) = slot.constant() else { continue };
            out.push_str(if first { "\n" } else { ",\n" });
            first = false;
            out.push_str(&format!("  \"{leaf}\": {}", n_compact(&v.to_json())));
        }
        out.push_str("\n }}\n");
    }
    out
}

/// A header's counters, `{"<client>": <next counter>}` with the client in
/// base62 as ids print it, in client order.
fn counters_json(next: &BTreeMap<u32, u64>) -> String {
    let entries: Vec<String> = next.iter().map(|(c, n)| format!("\"{}\": {n}", crate::id::base62(u64::from(*c)))).collect();
    format!("{{{}}}", entries.join(", "))
}

fn parse_counters(v: &J, what: &str) -> Result<BTreeMap<u32, u64>, LoadError> {
    let bad = || LoadError(format!("{what} must map clients to counters"));
    v.as_object()
        .ok_or_else(bad)?
        .iter()
        .map(|(k, n)| {
            let client = crate::id::parse_base62(k).filter(|&c| c < u64::from(crate::id::CLIENT_LIMIT)).ok_or_else(bad)?;
            Ok((client as u32, n.as_u64().ok_or_else(bad)?))
        })
        .collect()
}

/// Whether `minted` (an id's client and counter) is one `next` has not yet
/// counted past.
fn uncounted(minted: Option<(u32, u64)>, next: &BTreeMap<u32, u64>) -> bool {
    minted.is_some_and(|(c, n)| n >= next.get(&c).copied().unwrap_or(1))
}

/// serde_json's compact form has sorted keys because the maps are BTreeMaps.
fn n_compact(v: &J) -> String {
    serde_json::to_string(v).expect("json serialises")
}

pub fn load(text: &str) -> Result<Document, LoadError> {
    load_with(text, true)
}

/// A copy fragment's document (`copy::Fragment`): what was copied stands at
/// its root until a paste places it in a page.
pub(crate) fn load_fragment(text: &str) -> Result<Document, LoadError> {
    load_with(text, false)
}

fn load_with(text: &str, in_pages: bool) -> Result<Document, LoadError> {
    let root: J = serde_json::from_str(text).map_err(|e| LoadError(e.to_string()))?;
    let obj = root
        .as_object()
        .ok_or_else(|| LoadError("top level must be an object".into()))?;
    let field = |k: &str| {
        obj.get(k)
            .ok_or_else(|| LoadError(format!("missing {k:?}")))
    };

    let schema = field("schema")?
        .as_u64()
        .ok_or_else(|| LoadError("schema must be an integer".into()))?;
    if schema != SCHEMA {
        return Err(LoadError(format!(
            "schema {schema} is not supported (this build reads only {SCHEMA})"
        )));
    }
    let next = Counters { nodes: parse_counters(field("next_ids")?, "next_ids")?, relations: parse_counters(field("next_rels")?, "next_rels")? };
    let version = Version(
        field("version")?
            .as_u64()
            .ok_or_else(|| LoadError("version must be an integer".into()))?,
    );

    let scope = match obj.get("scope") {
        None | Some(J::Null) => None,
        Some(J::String(s)) => Some(
            s.parse::<ScopeId>()
                .map_err(|e| LoadError(format!("scope: {e}")))?,
        ),
        Some(_) => return Err(LoadError("scope must be a string".into())),
    };

    let mut nodes: BTreeMap<NodeId, Node> = BTreeMap::new();
    let raw_nodes = field("nodes")?
        .as_object()
        .ok_or_else(|| LoadError("nodes must be an object".into()))?;
    for (k, v) in raw_nodes {
        let id: NodeId = k
            .parse()
            .map_err(|e: crate::id::IdParseError| LoadError(e.to_string()))?;
        let o = v
            .as_object()
            .ok_or_else(|| LoadError(format!("node {id} must be an object")))?;
        let ty_name = o
            .get("ty")
            .and_then(J::as_str)
            .ok_or_else(|| LoadError(format!("node {id}: missing ty")))?;
        let ty = TypeId::lookup(ty_name)
            .ok_or_else(|| LoadError(format!("node {id}: unknown type {ty_name:?}")))?;
        let parent = match o.get("parent") {
            None | Some(J::Null) => None,
            Some(J::String(s)) => Some(
                s.parse()
                    .map_err(|e: crate::id::IdParseError| LoadError(e.to_string()))?,
            ),
            Some(_) => {
                return Err(LoadError(format!(
                    "node {id}: parent must be an id or null"
                )));
            }
        };
        let order = o
            .get("order")
            .and_then(J::as_str)
            .ok_or_else(|| LoadError(format!("node {id}: missing order")))
            .and_then(|s| OrderKey::parse(s).map_err(|e| LoadError(format!("node {id}: {e}"))))?;
        let tombstoned = match o.get("tombstoned") {
            None => None,
            Some(v) => {
                Some(Version(v.as_u64().ok_or_else(|| {
                    LoadError(format!("node {id}: bad tombstoned"))
                })?))
            }
        };
        if uncounted(id.minted(), &next.nodes) {
            return Err(LoadError(format!("node {id} is at or past its client's next_ids")));
        }
        nodes.insert(
            id,
            Node {
                id,
                ty,
                parent,
                order,
                tombstoned,
            },
        );
    }
    for n in nodes.values() {
        if in_pages && n.parent.is_none() && n.is_live() && !n.ty.spec().may_be_root() {
            return Err(LoadError(format!("{} ({}) is outside every page", n.id, n.ty)));
        }
        if let Some(p) = n.parent {
            let pn = nodes
                .get(&p)
                .ok_or_else(|| LoadError(format!("node {} has unknown parent {p}", n.id)))?;
            if n.is_live() && !pn.is_live() {
                return Err(LoadError(format!(
                    "live node {} under tombstoned parent {p}",
                    n.id
                )));
            }
            if n.is_live() && !pn.ty.spec().admits_child(n.ty) {
                return Err(LoadError(format!(
                    "{p} ({}) does not admit {} ({})",
                    pn.ty, n.id, n.ty
                )));
            }
        }
    }
    // Cycle check over parent pointers.
    for n in nodes.values() {
        let mut cur = n.parent;
        let mut steps = 0usize;
        while let Some(p) = cur {
            if p == n.id {
                return Err(LoadError(format!("cycle through {}", n.id)));
            }
            steps += 1;
            if steps > nodes.len() {
                return Err(LoadError(format!("cycle reachable from {}", n.id)));
            }
            cur = nodes.get(&p).and_then(|x| x.parent);
        }
    }

    let mut facets: BTreeMap<FacetKind, BTreeMap<NodeId, Facet>> = BTreeMap::new();
    let raw_comps = field("facets")?
        .as_object()
        .ok_or_else(|| LoadError("facets must be an object".into()))?;
    for (kname, table) in raw_comps {
        let kind = FacetKind::from_name(kname)
            .ok_or_else(|| LoadError(format!("unknown component {kname:?}")))?;
        let table = table
            .as_object()
            .ok_or_else(|| LoadError(format!("facets.{kname} must be an object")))?;
        for (k, v) in table {
            let id: NodeId = k
                .parse()
                .map_err(|e: crate::id::IdParseError| LoadError(e.to_string()))?;
            let node = nodes
                .get(&id)
                .ok_or_else(|| LoadError(format!("{kname} on unknown node {id}")))?;
            if !node.ty.spec().allows(kind) {
                return Err(LoadError(format!(
                    "{} ({}) does not allow {kname}",
                    id, node.ty
                )));
            }
            let c = Facet::from_json(kind, v).map_err(|e| LoadError(format!("{id}: {e}")))?;
            facets.entry(kind).or_default().insert(id, c);
        }
    }
    for n in nodes.values().filter(|n| n.is_live()) {
        for req in n.ty.spec().required() {
            if !facets.get(&req).is_some_and(|t| t.contains_key(&n.id)) {
                return Err(LoadError(format!(
                    "{} ({}) is missing required {}",
                    n.id,
                    n.ty,
                    req.name()
                )));
            }
        }
    }

    let mut relations: BTreeMap<RelationId, Relation> = BTreeMap::new();
    let raw_rels = field("relations")?
        .as_array()
        .ok_or_else(|| LoadError("relations must be an array".into()))?;
    for v in raw_rels {
        let r: Relation =
            serde_json::from_value(v.clone()).map_err(|e| LoadError(e.to_string()))?;
        // An expanded endpoint exists once its instance is expanded.
        // An expanded endpoint exists once its authored root is expanded,
        // however deep it is nested.
        let known = |id: NodeId| nodes.contains_key(&id) || id.expanded_root().is_some_and(|root| nodes.contains_key(&root));
        if !known(r.from) || !known(r.to) {
            return Err(LoadError(format!(
                "relation {} references an unknown node",
                r.id
            )));
        }
        if uncounted(r.id.minted(), &next.relations) {
            return Err(LoadError(format!("relation {} is at or past its client's next_rels", r.id)));
        }
        if relations.insert(r.id, r.clone()).is_some() {
            return Err(LoadError(format!("duplicate relation {}", r.id)));
        }
    }

    let mut solved: BTreeMap<Leaf, Slot> = BTreeMap::new();
    if let Some(raw_solved) = obj.get("solved") {
        let map = raw_solved
            .as_object()
            .ok_or_else(|| LoadError("solved must be an object".into()))?;
        for (k, v) in map {
            let (id_str, path_str) = k
                .split_once('.')
                .ok_or_else(|| LoadError(format!("solved key {k:?} is not a leaf")))?;
            let node: NodeId = id_str
                .parse()
                .map_err(|e: crate::id::IdParseError| LoadError(format!("solved {k:?}: {e}")))?;
            if !node.is_expanded() {
                return Err(LoadError(format!("solved key {k:?} must target a derived copy")));
            }
            if !node.expanded_root().is_some_and(|root| nodes.contains_key(&root)) {
                return Err(LoadError(format!("solved key {k:?} references an unknown owner")));
            }
            let path: LeafPath = path_str
                .parse()
                .map_err(|e| LoadError(format!("solved {k:?}: {e}")))?;
            let val = Value::from_json(v).map_err(|e| LoadError(format!("solved {k:?}: {e}")))?;
            if !path.kind().matches(&val) {
                return Err(LoadError(format!("solved {k:?}: value does not match field kind")));
            }
            solved.insert(Leaf { node, path }, Slot::Const(val));
        }
    }

    let mut doc = Document::from_parts(nodes, facets, relations, next, version);
    doc.set_solved(solved);
    doc.set_scope(scope);
    doc.check_invariants().map_err(LoadError)?;
    if in_pages { crate::op::check_document_spaces(&doc).map_err(LoadError)?; }
    if let Some(why) = doc.derived_content() {
        return Err(LoadError(format!("{why}: a document holds authored nodes only")));
    }
    Ok(doc)
}
