//! Plugging and mates (component-model.md §4.3).
//!
//! A port's anchor is where it sits on a picture and the way it faces
//! (`anchor.rs`). This module reads them back as [`PortAnchor`]s, decides
//! which ports may be plugged together, writes the ops that connect them,
//! and derives the **mates** that connections between two rigid anchors
//! imply: one `mate` constraint per such connection, held by the solver
//! (`solve.rs`) and never stored. The connection is the one authored fact.

use crate::Tree;
use crate::constraint::{self, ConstraintInfo, Operand};
use crate::document::{RelKind, Relation};
use crate::expr::Leaf;
use crate::facet::{Anchor, Connection, FacetKind, LeafPath, LeafStruct, Name, Port};
use crate::geom;
use crate::id::NodeId;
use crate::op::Op;
use crate::order::OrderKey;
use crate::registry::TypeId;
use crate::value::Value;
use std::collections::BTreeMap;

/// One port's anchor on one picture, as a plug gesture sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct PortAnchor {
    /// The `empty` carrying the anchor.
    pub anchor: NodeId,
    /// The port it marks.
    pub port: NodeId,
    /// The port a connection from outside reaches it through: the outermost
    /// one exposing it, or `port` itself.
    pub outer: NodeId,
    /// `outer` is inside a component that does not expose it, so nothing
    /// outside may connect to it (§8).
    pub sealed: bool,
    pub follow: bool,
    pub kind: String,
    pub dir: String,
    /// Its connector type and gender ("" and `any` match anything).
    pub connector: String,
    pub gender: String,
    /// The dimension of its value (a `value` port's power, voltage…).
    pub dim: Option<crate::units::Dim>,
    /// The port's name, for labels.
    pub name: String,
    pub composition: Option<NodeId>,
    /// What carries the anchor: its outermost authored ancestor below the
    /// composition. A mate holds bodies; a rigid plug moves one.
    pub body: NodeId,
    /// Where it is and the way it faces, in its composition.
    pub world: [f64; 2],
    pub facing: f64,
    /// The connection on `outer`, and the port at its other end.
    pub connection: Option<NodeId>,
    pub partner: Option<NodeId>,
}

fn anchor_leaf(id: NodeId, field: &str) -> Leaf {
    Leaf { node: id, path: LeafPath::new(FacetKind::Anchor, field).expect("declared") }
}

fn port_text(doc: Tree<'_>, port: NodeId, field: &str) -> String {
    doc.get::<Port>(port)
        .and_then(|p| match field {
            "kind" => p.kind.constant(),
            "connector" => p.connector.constant(),
            "gender" => p.gender.constant(),
            _ => p.dir.constant(),
        })
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned()
}

/// The end of a connection that holds a joint of two loose ends: the port
/// its relation marks `held` (component-authoring.md §5).
pub fn held_end(doc: Tree<'_>, connection: NodeId) -> Option<NodeId> {
    doc.relations_from(connection)
        .find(|r| r.rel == RelKind::Connects && r.data.get("held").and_then(|v| v.as_bool()) == Some(true))
        .map(|r| r.to)
}

/// The outermost port exposing `port`.
pub(crate) fn outer_port(doc: Tree<'_>, mut port: NodeId) -> NodeId {
    for _ in 0..16 {
        match doc.relations_to(port).find(|r| r.rel == RelKind::Exposes && doc.is_live(r.from)) {
            Some(r) => port = r.from,
            None => break,
        }
    }
    port
}

/// The connection on `port` and the port at its other end.
pub fn connection_of(doc: Tree<'_>, port: NodeId) -> Option<(NodeId, NodeId)> {
    let c = doc.relations_to(port).find(|r| r.rel == RelKind::Connects && doc.is_live(r.from))?.from;
    let (a, b) = crate::port::ends(doc, c)?;
    Some((c, if a == port { b } else { a }))
}

/// A node's outermost authored ancestor below its composition (itself
/// when it is one).
fn body_of(doc: Tree<'_>, id: NodeId) -> NodeId {
    let mut at = id.expanded_root().unwrap_or(id);
    while let Some(p) = doc.live(at).and_then(|n| n.parent) {
        if doc.live(p).is_some_and(|n| n.ty.name() == "composition") {
            break;
        }
        at = p;
    }
    at
}

/// The port anchors in `composition` (a page), with resolved positions
/// (engine spec §4.4, kind 2).
pub fn port_anchors(doc: Tree<'_>, composition: NodeId, read: &dyn Fn(Leaf) -> Option<Value>) -> Vec<PortAnchor> {
    let num = |l: Leaf| read(l).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let mut out = Vec::new();
    for a in doc.nodes_with_in(composition, FacetKind::Anchor) {
        if !doc.live(a).is_some_and(|n| n.ty.name() == "empty") {
            continue;
        }
        let Some(facet) = doc.get::<Anchor>(a) else { continue };
        let Some(port) = facet.port.constant().and_then(|v| v.as_ref()).filter(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port")) else { continue };
        let composition = crate::composition::composition_of(doc, a);
        // An anchor inside a definition's template marks where the port
        // will sit; only placed pictures plug.
        if composition.is_none() {
            continue;
        }
        let outer = outer_port(doc, port);
        let sealed = outer.is_expanded() && outer.path().len() > 2;
        let (connection, partner) = connection_of(doc, outer).map_or((None, None), |(c, p)| (Some(c), Some(p)));
        out.push(PortAnchor {
            anchor: a,
            port,
            outer,
            sealed,
            follow: facet.follow.constant().and_then(|v| v.as_bool()) == Some(true),
            kind: port_text(doc, outer, "kind"),
            dir: port_text(doc, outer, "dir"),
            connector: port_text(doc, outer, "connector"),
            gender: port_text(doc, outer, "gender"),
            dim: read(Leaf { node: outer, path: LeafPath::new(FacetKind::Port, "signal").expect("declared") }).and_then(|v| v.as_quantity()).map(|(_, d)| d),
            name: doc.get::<Name>(outer).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).unwrap_or("").to_owned(),
            composition,
            body: body_of(doc, a),
            world: [num(anchor_leaf(a, "wx")), num(anchor_leaf(a, "wy"))],
            facing: num(anchor_leaf(a, "wrot")),
            connection,
            partner,
        });
    }
    out
}

/// Whether the port `grabbed` is dragged from may be plugged into
/// `target`'s, and why not. `grabbed`'s own connection is taken as gone
/// (a plug drag unplugs first).
pub fn compatible(doc: Tree<'_>, grabbed: &PortAnchor, target: &PortAnchor) -> Result<(), String> {
    if target.sealed {
        return Err(format!("{} is inside a component that does not expose it", target.port));
    }
    if grabbed.body == target.body {
        return Err("both ports belong to one part".into());
    }
    if grabbed.composition != target.composition {
        return Err("the ports are in different compositions".into());
    }
    if grabbed.kind != target.kind {
        return Err(format!("{} carries {}, {} carries {}", grabbed.name, grabbed.kind, target.name, target.kind));
    }
    // A `value` input with a unit takes only that unit; a plain-number one
    // (a readout's) takes any.
    if grabbed.kind == "value" {
        let (src, dst) = if grabbed.dir == "in" { (target, grabbed) } else { (grabbed, target) };
        if let (Some(a), Some(b)) = (src.dim, dst.dim)
            && !b.is_none()
            && a != b
        {
            return Err(format!("{} is in {}, {} in {}", src.name, a.canonical_unit(), dst.name, b.canonical_unit()));
        }
    }
    if !grabbed.connector.is_empty() && !target.connector.is_empty() && grabbed.connector != target.connector {
        return Err(format!("{} is a {} connector, {} a {}", grabbed.name, grabbed.connector, target.name, target.connector));
    }
    let pairs = match (grabbed.gender.as_str(), target.gender.as_str()) {
        ("any" | "", _) | (_, "any" | "") => true,
        ("male", "female") | ("female", "male") | ("neutral", "neutral") => true,
        _ => false,
    };
    if !pairs {
        return Err(format!("{} ({}) does not mate with {} ({})", grabbed.name, grabbed.gender, target.name, target.gender));
    }
    let flow = crate::port::kind(&grabbed.kind).map(|k| k.flow);
    if flow == Some(crate::port::Flow::Signal) {
        let dirs = (grabbed.dir.as_str(), target.dir.as_str());
        if !matches!(dirs, ("out", "in") | ("in", "out")) {
            return Err(format!("a {} connection joins an out port to an in port", grabbed.kind));
        }
    }
    if let Some(p) = target.partner
        && p != grabbed.outer
    {
        return Err(format!("{} is already connected", target.name));
    }
    let _ = doc;
    Ok(())
}

/// The ops connecting `a` to `b` (outer ports): a `connection` beside the
/// entity of `a`, with its two ends; `held`, when both are loose ends, is
/// the one that keeps its place. `id` and `rels` are fresh.
pub fn plug_ops(doc: Tree<'_>, a: NodeId, b: NodeId, held: Option<NodeId>, id: NodeId, rels: [crate::id::RelationId; 2]) -> Result<Vec<Op>, String> {
    let entity = a.expanded_root().unwrap_or(a);
    let parent = doc.live(entity).and_then(|n| n.parent).ok_or_else(|| format!("{a} belongs to no placed entity"))?;
    let order = doc.children(parent).iter().rev().find(|c| !c.is_expanded()).and_then(|&c| doc.live(c)).map_or_else(OrderKey::first, |n| OrderKey::after(&n.order));
    let end = |e: &str, port: NodeId| {
        let mut data = BTreeMap::from([("end".to_owned(), Value::Str(e.into()))]);
        if held == Some(port) {
            data.insert("held".to_owned(), Value::Bool(true));
        }
        data
    };
    let ty = TypeId::lookup("connection").expect("registered");
    Ok(vec![
        Op::Create { id, ty, parent: Some(parent), order, facets: vec![Connection::default().wrap()] },
        Op::Link { rel: Relation { id: rels[0], from: id, to: a, rel: RelKind::Connects, data: end("a", a) } },
        Op::Link { rel: Relation { id: rels[1], from: id, to: b, rel: RelKind::Connects, data: end("b", b) } },
    ])
}

/// A structurally connected pair of rigid anchors on different bodies in one
/// composition (Stage 2 candidate mate, engine.md §3.6 EN-2b). Eligibility
/// (`plug.mate` context rule) and local anchor frames are evaluated in Stage 3
/// (`eval_mates`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CandidateMate {
    pub(crate) connection: NodeId,
    pub(crate) composition: NodeId,
    pub(crate) anchor_a: NodeId,
    pub(crate) body_a: NodeId,
    pub(crate) anchor_b: NodeId,
    pub(crate) body_b: NodeId,
}

/// Candidate mates scoped to one top-level root (per-composition attachment,
/// reading only through keyed `Tree` lookups and `With(root, Anchor)`).
pub(crate) fn candidate_mates_in(doc: Tree<'_>, root: NodeId) -> Vec<CandidateMate> {
    struct Plugged {
        anchor: NodeId,
        outer: NodeId,
        composition: NodeId,
        body: NodeId,
        connection: NodeId,
        partner: NodeId,
    }
    let anchors: Vec<Plugged> = doc
        .nodes_with_in(root, FacetKind::Anchor)
        .into_iter()
        .filter_map(|a| {
            if !doc.live(a).is_some_and(|n| n.ty.name() == "empty") {
                return None;
            }
            let facet = doc.get::<Anchor>(a)?;
            if facet.follow.constant().and_then(|v| v.as_bool()) == Some(true) {
                return None;
            }
            let port = facet.port.constant().and_then(|v| v.as_ref()).filter(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port"))?;
            let outer = outer_port(doc, port);
            if outer.is_expanded() && outer.path().len() > 2 {
                return None;
            }
            let (connection, partner) = connection_of(doc, outer)?;
            let composition = crate::composition::composition_of(doc, a)?;
            Some(Plugged { anchor: a, outer, composition, body: body_of(doc, a), connection, partner })
        })
        .collect();
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for a in &anchors {
        let (c, partner) = (a.connection, a.partner);
        if !seen.insert((c, a.composition)) {
            continue;
        }
        let Some(b) = anchors.iter().find(|b| b.outer == partner && b.composition == a.composition) else { continue };
        if a.body == b.body {
            continue;
        }
        out.push(CandidateMate {
            connection: c,
            composition: a.composition,
            anchor_a: a.anchor,
            body_a: a.body,
            anchor_b: b.anchor,
            body_b: b.body,
        });
    }
    out
}

/// Evaluate candidate mates in Stage 3: filters by context eligibility
/// (`plug.mate != "no"`) and computes each anchor's local frame in its body's
/// space.
pub(crate) fn eval_mates(doc: Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, lib: &crate::contexts::Library, mates_list: &[CandidateMate]) -> Vec<ConstraintInfo> {
    if mates_list.is_empty() {
        return Vec::new();
    }
    let spec = constraint::spec("mate").expect("declared kind");
    // Whether an anchor's context lets a connection hold it (`plug.mate`):
    // a schematic's wires join pins without moving parts.
    let resolver = crate::contexts::Resolver::new(doc, lib);
    let eligible = |anchor: NodeId| {
        let chain = crate::contexts::chain_of(doc, anchor);
        chain.is_empty() || resolver.get(&chain, chain.len() - 1, crate::contexts::Field::MATE) != "no"
    };
    let mut out = Vec::new();
    for m in mates_list {
        if !doc.is_live(m.connection)
            || !doc.is_live(m.anchor_a)
            || !doc.is_live(m.anchor_b)
            || !doc.is_live(m.body_a)
            || !doc.is_live(m.body_b)
        {
            continue;
        }
        if !eligible(m.anchor_a) || !eligible(m.anchor_b) {
            continue;
        }
        let operand = |role: &'static str, anchor: NodeId, body: NodeId| -> Option<Operand> {
            if !doc.has(body, FacetKind::Transform2d) {
                return None;
            }
            // The anchor's frame in its body's space: the local transforms
            // between them, not the body's world chain (which a solve moves,
            // and which a native grouping would then follow on every frame).
            let mut chain = Vec::new();
            let mut cur = Some(anchor);
            while let Some(n) = cur.filter(|&n| n != body) {
                chain.push(n);
                cur = doc.live(n).and_then(|l| l.parent);
            }
            let xf = if cur == Some(body) {
                chain.iter().rev().fold(geom::Affine2::IDENTITY, |acc, &n| acc.then(geom::local_affine(doc, read, n)))
            } else {
                geom::world_affine(doc, read, body).inverse()?.then(geom::world_affine(doc, read, anchor))
            };
            let [ma, mb, ..] = xf.0;
            Some(Operand { role, node: body, anchor: xf.apply([0.0, 0.0]), at: None, turn: mb.atan2(ma) })
        };
        let (Some(oa), Some(ob)) = (operand("a", m.anchor_a, m.body_a), operand("b", m.anchor_b, m.body_b)) else { continue };
        out.push(ConstraintInfo { id: m.connection, spec, value: 0.0, enabled: true, operands: vec![oa, ob] });
    }
    out
}

/// The mates connections imply (§4.3): for every connection between two
/// rigid anchors on different bodies in one composition, a `mate` between
/// the bodies at the anchors, named by the connection.
pub fn implied_mates(doc: Tree<'_>, read: &dyn Fn(Leaf) -> Option<Value>, lib: &crate::contexts::Library) -> Vec<ConstraintInfo> {
    let mut candidates = Vec::new();
    for &root in doc.roots() {
        candidates.extend(candidate_mates_in(doc, root));
    }
    eval_mates(doc, read, lib, &candidates)
}
