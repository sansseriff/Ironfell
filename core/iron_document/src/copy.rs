//! Copy, paste and duplicate (plans/specs/clipboard-and-assets.md).
//!
//! Copying takes a set of roots and works out its *closure*: the roots and
//! their descendants, plus the nodes that belong with them although nobody
//! selected them. The result is a [`Fragment`], a small document holding the
//! copied nodes under their original ids. Pasting turns a fragment into
//! ordinary `Create` and `Link` ops with fresh ids, so a paste is one
//! transaction and undoes like any other. There is no copy op.
//!
//! What happens to each reference that leaves the copied set:
//!
//! | Reference | Rule |
//! |---|---|
//! | `figures` (shape → entity) | the entity is copied too, with its ports and equations: a copied laser is a second laser |
//! | `connection` (two `connects`) | copied when both ports are; otherwise left behind, and the copy's port is unconnected |
//! | `constraint` (`constrains`) | copied when every operand is; otherwise left behind |
//! | clip (`animates`) | copied when every target is |
//! | `after`, `during`, `aligns_to`, `references` | copied when both ends are |
//! | binding reading an outside leaf | kept in the same document; frozen to the value it read when pasted elsewhere |
//! | `instance.def`, `embed.source`, `embed_camera.camera` | kept: definitions and embedded compositions are shared |
//! | `selects` (session) | never copied |
//!
//! A reference inside the set always follows the copy. `encapsulate` (ECM
//! §9) asks the same boundary question of a selection: what crosses it.
//!
//! The fragment's text form is the canonical file format wrapped with the
//! paste metadata, so a fragment survives the system clipboard. A fragment
//! from an older schema is refused, as an old file is.

use crate::Tree;
use crate::facet::{Facet, FacetKind, LeafPath};
use crate::composition;
use crate::document::{Document, Node, RelKind, Relation};
use crate::expr::{Expr, Leaf};
use crate::geom::Affine2;
use crate::id::{NodeId, RelationId};
use crate::op::Op;
use crate::order::OrderKey;
use crate::registry::TypeId;
use crate::value::{Slot, Value};
use crate::StoreCore;
use std::collections::{BTreeMap, BTreeSet};

/// The format version of [`Fragment::to_text`].
pub const FRAGMENT_FORMAT: u64 = 1;

/// Types a copy starts from. Roots of the tree (compositions, the model, the
/// library, timelines), the session, and the parts of a definition are never
/// copied on their own; ports, equations, contours and points come with their owner.
fn copyable(ty: &str) -> bool {
    !matches!(
        ty,
        "composition" | "model" | "library" | "timeline" | "narrative" | "block" | "line" | "step" | "change" | "session" | "selection" | "definition" | "port_spec" | "template" | "port" | "equation" | "contour" | "point"
    )
}

/// What was copied: the nodes under their original ids, and how to put
/// them back.
#[derive(Clone, Debug)]
pub struct Fragment {
    /// The copied nodes, facets and inside relations. Roots and extras
    /// have no parent here.
    pub doc: Document,
    /// What was asked for, outermost only, in painter order.
    pub roots: Vec<NodeId>,
    /// Nodes the closure pulled in: entities, connections, constraints,
    /// clips. They go beside their originals, not where the roots go.
    pub extras: Vec<NodeId>,
    /// Each root's and extra's parent and sibling key where it was copied.
    pub homes: BTreeMap<NodeId, (Option<NodeId>, OrderKey)>,
    /// Each root's parent's world affine (document 2D space), to keep its
    /// place when pasted into another container.
    pub parent_world: BTreeMap<NodeId, Affine2>,
    /// The value every outside leaf read by a copied binding had, to freeze
    /// it with when the paste cannot keep the reference.
    pub externals: BTreeMap<Leaf, Value>,
    /// Who copied: the caller's token for the document and session. A
    /// paste keeps outside references only under the same token.
    pub origin: String,
    /// One line per reference that was left behind, for a person.
    pub dropped: Vec<String>,
}

/// Where a paste goes.
#[derive(Clone, Debug, Default)]
pub struct Placement {
    /// The container for the roots; `None` puts each back in its own.
    pub parent: Option<NodeId>,
    /// Each root right above its original (duplicate) rather than on top of
    /// its container (paste).
    pub beside: bool,
    /// Added to each root's position, document 2D space.
    pub offset: [f64; 2],
    /// Figures relink to the entities they picture instead of copying them,
    /// when those are live here: the first paste after a cut is a move.
    pub share_entities: bool,
}

/// A paste, ready to apply as one transaction.
#[derive(Clone, Debug, PartialEq)]
pub struct Pasted {
    pub ops: Vec<Op>,
    /// The new roots, in the fragment's order: what to select.
    pub roots: Vec<NodeId>,
    /// The node each root copies, alongside `roots`.
    pub sources: Vec<NodeId>,
    /// One line per binding frozen or reference that could not be kept.
    pub notes: Vec<String>,
}

fn ty(name: &str) -> TypeId {
    TypeId::lookup(name).expect("registered type")
}

fn type_name(doc: Tree<'_>, id: NodeId) -> &'static str {
    doc.node(id).map(|n| n.ty.name()).unwrap_or("")
}

/// Where `id` sits in preorder (painter order), as its place among its
/// siblings at each level from the top: sorting by it sorts by preorder
/// without walking the document (`EN-9`).
fn preorder_key(doc: Tree<'_>, id: NodeId) -> Vec<usize> {
    let mut key = Vec::new();
    let mut at = id;
    loop {
        let parent = doc.node(at).and_then(|n| n.parent);
        let siblings = match parent {
            Some(p) => doc.children(p),
            None => std::borrow::Cow::Borrowed(doc.roots()),
        };
        key.push(siblings.iter().position(|&s| s == at).unwrap_or(usize::MAX));
        match parent {
            Some(p) => at = p,
            None => break,
        }
    }
    key.reverse();
    key
}

/// The first top-level node of type `name` in root order.
fn top_of_type(doc: Tree<'_>, name: &str) -> Option<NodeId> {
    doc.root_of_type(ty(name))
}

/// The page a fragment made in a scratch store is laid out in, as node
/// `id` (nothing stands outside a page); [`lift`] takes it away again.
pub fn scratch_page(id: NodeId) -> Op {
    let mut name = crate::facet::Name::default();
    name.text = crate::Slot::Const(crate::Value::Str("scratch".into()));
    let mut comp = crate::facet::Composition::default();
    comp.dims = crate::Slot::Const(crate::Value::Enum("2d".into()));
    Op::Create { id, ty: ty("composition"), parent: None, order: OrderKey::first(), facets: vec![crate::LeafStruct::wrap(name), crate::LeafStruct::wrap(comp)] }
}

/// A fragment's document made in a scratch store (an SVG import, a pasted
/// table): nothing stands outside a page, so its content was laid out in
/// the scratch page `page`; here it stands at the root, as a copy's does,
/// with the page gone.
pub fn lift(doc: &Document, page: NodeId) -> Document {
    let tree = Tree::authored_only(doc);
    let mut nodes: BTreeMap<NodeId, Node> = BTreeMap::new();
    let mut facets: BTreeMap<FacetKind, BTreeMap<NodeId, Facet>> = BTreeMap::new();
    for n in doc.live_nodes().filter(|n| n.id != page) {
        nodes.insert(n.id, Node { id: n.id, ty: n.ty, parent: n.parent.filter(|&p| p != page), order: n.order.clone(), tombstoned: None });
        for c in tree.facets_of(n.id) {
            facets.entry(c.kind()).or_default().insert(n.id, c.clone());
        }
    }
    let relations = doc.relations().filter(|r| r.from != page && r.to != page).map(|r| (r.id, r.clone())).collect();
    Document::from_parts(nodes, facets, relations, Default::default(), doc.version())
}

/// Copy `roots` (and what belongs with them) out of `store`. Roots inside
/// another root, dead nodes and uncopyable types are skipped; `Err` when
/// nothing is left.
pub fn fragment(store: &StoreCore, roots: &[NodeId], origin: &str) -> Result<Fragment, String> {
    let doc = store.tree();
    let mut roots: Vec<NodeId> = roots
        .iter()
        .copied()
        .filter(|&r| doc.live(r).is_some_and(|n| copyable(n.ty.name())))
        .collect();
    roots.sort_by_cached_key(|&r| preorder_key(doc, r));
    roots.dedup();
    let all = roots.clone();
    roots.retain(|&r| !all.iter().any(|&o| o != r && doc.is_ancestor(o, r)));
    if roots.is_empty() {
        return Err("nothing to copy".into());
    }

    let mut set: BTreeSet<NodeId> = BTreeSet::new();
    // An instance's expanded nodes are not copied: the copy re-derives
    // them, and a reference to one follows its instance (`within`, `paste`).
    let subtree = |id: NodeId, set: &mut BTreeSet<NodeId>| {
        set.insert(id);
        set.extend(doc.descendants(id).into_iter().filter(|d| !d.is_expanded()));
    };
    let within = |set: &BTreeSet<NodeId>, n: NodeId| set.contains(&n) || n.expanded_parts().is_some_and(|(owner, _)| set.contains(&owner));
    for &r in &roots {
        subtree(r, &mut set);
    }
    let mut extras: Vec<NodeId> = Vec::new();
    let mut dropped: Vec<String> = Vec::new();

    // The entities the copied shapes picture.
    for n in set.clone() {
        if let Some(e) = composition::figured_by(doc, n)
            && !set.contains(&e)
        {
            extras.push(e);
            subtree(e, &mut set);
        }
    }
    // Connections, constraints and clips whose ends are all copied come
    // along; one with an end outside stays behind (and a constraint inside
    // the set that reaches out is left out of it).
    let ends_of = |id: NodeId, rel: RelKind| -> Vec<NodeId> { doc.relations_from(id).filter(|r| r.rel == rel).map(|r| r.to).collect() };
    // Found from the copied nodes' relations (and their instances' derived
    // nodes'), not by a pass over every one in the document (`EN-9`).
    // Each kind from the set as the kinds before it left it: a clip of a
    // connection that came along comes too.
    for (kind, rel) in [("connection", RelKind::Connects), ("constraint", RelKind::Constrains), ("clip", RelKind::Animates)] {
        // The copied nodes and, under each, the nodes an instance derives
        // (each walked once, from its nearest copied ancestor).
        let mut ended: BTreeSet<NodeId> = BTreeSet::new();
        for &n in &set {
            let derived = doc.children(n).iter().copied().filter(|c| c.is_expanded()).flat_map(|c| std::iter::once(c).chain(doc.descendants(c))).collect::<Vec<_>>();
            for m in std::iter::once(n).chain(derived) {
                ended.extend(doc.relations_to(m).filter(|r| r.rel == rel).map(|r| r.from));
            }
        }
        for c in ended.into_iter().filter(|&c| type_name(doc, c) == kind) {
            let ends = ends_of(c, rel);
            let inside = ends.iter().filter(|e| within(&set, **e)).count();
            if ends.is_empty() || inside == 0 {
                continue;
            }
            if inside == ends.len() {
                if !set.contains(&c) {
                    extras.push(c);
                    set.insert(c);
                }
            } else {
                if set.remove(&c) {
                    roots.retain(|&r| r != c);
                }
                let outside: Vec<String> = ends.iter().filter(|e| !within(&set, **e)).map(|e| e.to_string()).collect();
                dropped.push(format!("{kind} {c} not copied: {} outside the copy", outside.join(", ")));
            }
        }
    }

    // The fragment's tables.
    let mut nodes: BTreeMap<NodeId, Node> = BTreeMap::new();
    let mut facets: BTreeMap<FacetKind, BTreeMap<NodeId, Facet>> = BTreeMap::new();
    let mut relations: BTreeMap<RelationId, Relation> = BTreeMap::new();
    let mut externals: BTreeMap<Leaf, Value> = BTreeMap::new();
    for &id in &set {
        let n = doc.live(id).expect("closure is live");
        let parent = n.parent.filter(|p| set.contains(p));
        nodes.insert(id, Node { id, ty: n.ty, parent, order: n.order.clone(), tombstoned: None });
        for c in doc.facets_of(id) {
            for field in c.field_names() {
                if let Some(expr) = c.get(field).and_then(|s| s.expr()) {
                    for dep in expr.deps() {
                        if !within(&set, dep.node)
                            && let Some(v) = store.resolved(dep.node, dep.path)
                        {
                            externals.insert(dep, v);
                        }
                    }
                }
            }
            facets.entry(c.kind()).or_default().insert(id, c.clone());
        }
        for r in doc.relations_from(id) {
            if r.rel != RelKind::Selects && within(&set, r.to) && !r.id.is_session() && !r.id.is_expanded() {
                relations.insert(r.id, r.clone());
            }
        }
    }
    let fragment_doc = Document::from_parts(nodes, facets, relations, Default::default(), doc.version());

    let mut homes = BTreeMap::new();
    let mut parent_world = BTreeMap::new();
    for &id in roots.iter().chain(&extras) {
        let n = doc.live(id).expect("live");
        homes.insert(id, (n.parent, n.order.clone()));
    }
    for &r in &roots {
        let pw = doc.live(r).and_then(|n| n.parent).map_or(Affine2::IDENTITY, |p| store.world_affine(p));
        parent_world.insert(r, pw);
    }
    Ok(Fragment { doc: fragment_doc, roots, extras, homes, parent_world, externals, origin: origin.to_owned(), dropped })
}

/// A sibling key just after `after` under `parent` in `doc`, before the
/// next sibling.
fn key_after(doc: Tree<'_>, parent: Option<NodeId>, after: &OrderKey) -> OrderKey {
    let siblings = match parent {
        Some(p) => doc.children(p),
        None => std::borrow::Cow::Borrowed(doc.roots()),
    };
    let next = siblings.iter().filter_map(|&s| doc.is_live(s).then(|| doc.order_of(s)).flatten()).find(|k| *k > after);
    OrderKey::between(Some(after), next).unwrap_or_else(|_| OrderKey::after(after))
}

/// A sibling key after every child of `parent`.
fn key_last(doc: Tree<'_>, parent: Option<NodeId>) -> OrderKey {
    let siblings = match parent {
        Some(p) => doc.children(p),
        None => std::borrow::Cow::Borrowed(doc.roots()),
    };
    siblings.last().and_then(|&s| doc.live(s)).map_or_else(OrderKey::first, |s| OrderKey::after(&s.order))
}

fn num(c: &Facet, field: &str) -> Option<f64> {
    c.get(field)?.constant()?.as_f64()
}

/// Move a root's `transform2d` by `m` (its new parent space ← its old one).
/// A bound position stays where its binding puts it.
fn place_transform(c: &mut Facet, m: Affine2, notes: &mut Vec<String>, id: NodeId) {
    if m.max_diff(&Affine2::IDENTITY) < 1e-12 {
        return;
    }
    let (Some(x), Some(y)) = (num(c, "x"), num(c, "y")) else {
        notes.push(format!("{id}: its position is bound, so the copy sits where the binding puts it"));
        return;
    };
    let [a, b, cc, d, _, _] = m.0;
    let linear = (a - 1.0).abs() < 1e-12 && b.abs() < 1e-12 && cc.abs() < 1e-12 && (d - 1.0).abs() < 1e-12;
    let set = |c: &mut Facet, f: &str, v: f64| {
        let _ = c.set(f, Slot::Const(Value::Number(v)));
    };
    if linear {
        let p = m.apply([x, y]);
        set(c, "x", p[0]);
        set(c, "y", p[1]);
        return;
    }
    let (Some(rot), Some(sx), Some(sy)) = (num(c, "rot"), num(c, "sx"), num(c, "sy")) else {
        let p = m.apply([x, y]);
        set(c, "x", p[0]);
        set(c, "y", p[1]);
        return;
    };
    // The new local affine is m · L; read it back as T · R · S, shear dropped.
    let l = m.then(Affine2::from_trs(x, y, rot, sx, sy));
    let [a, b, cc, d, e, f] = l.0;
    let nsx = a.hypot(b).max(1e-12);
    set(c, "x", e);
    set(c, "y", f);
    set(c, "rot", b.atan2(a));
    set(c, "sx", nsx);
    set(c, "sy", (a * d - b * cc) / nsx);
}

/// The ops that put `frag` into `store`'s document. `here` is the caller's
/// token for this document and session (see [`Fragment::origin`]).
pub fn paste(store: &StoreCore, frag: &Fragment, place: &Placement, here: &str) -> Result<Pasted, String> {
    let doc = store.tree();
    let same = frag.origin == here;
    let mut notes = Vec::new();

    // Entities shared rather than copied (a move after a cut).
    let shared: BTreeSet<NodeId> = if place.share_entities && same {
        frag.extras.iter().copied().filter(|&e| type_name(Tree::authored_only(&frag.doc), e) == "entity" && doc.is_live(e)).flat_map(|e| std::iter::once(e).chain(frag.doc.descendants(e))).collect()
    } else {
        BTreeSet::new()
    };

    // Creation order: each root's subtree, then each extra's, parents first.
    let mut create: Vec<NodeId> = Vec::new();
    for &r in frag.roots.iter().chain(&frag.extras) {
        if shared.contains(&r) {
            continue;
        }
        create.push(r);
        create.extend(frag.doc.descendants(r));
    }
    // Extras go in their root (definitions in the library, entities and
    // connections in the model), and clips in the timeline of the page
    // pasted into (`EN-20`), made if missing: nothing stands outside one.
    let extra_types: BTreeSet<&str> = frag.extras.iter().map(|&e| type_name(Tree::authored_only(&frag.doc), e)).collect();
    let wants_model = extra_types.contains("entity") || extra_types.contains("connection");
    let library = top_of_type(doc, "library");
    let model = if wants_model { composition::model_root(doc) } else { None };
    let clip_page = if extra_types.contains("clip") { place.parent.and_then(|p| composition::composition_of(doc, p)).or_else(|| crate::timeline_view::page(store)) } else { None };
    let timeline = clip_page.and_then(|p| crate::timeline_view::timeline_of(doc, p));
    let needs_library = library.is_none() && extra_types.contains("definition");
    let needs_model = model.is_none() && wants_model;
    let needs_timeline = timeline.is_none() && clip_page.is_some();
    let mut ids = doc.next_ids(create.len() + usize::from(needs_library) + usize::from(needs_model) + usize::from(needs_timeline));
    let made_library = needs_library.then(|| ids.remove(0));
    let made_model = needs_model.then(|| ids.remove(0));
    let made_timeline = needs_timeline.then(|| ids.remove(0));
    let (library, model, timeline) = (library.or(made_library), model.or(made_model), timeline.or(made_timeline));
    let map: BTreeMap<NodeId, NodeId> = create.iter().copied().zip(ids.iter().copied()).collect();
    // A copied node, or an expanded node of a copied instance: the paste's.
    let follow = |n: NodeId| -> Option<NodeId> { map.get(&n).copied().or_else(|| n.expanded_parts().and_then(|(owner, local)| map.get(&owner).and_then(|&o| NodeId::expanded(o, local)))) };

    // A reference into the fragment follows the copy; one out of it is kept
    // while it means the same thing here.
    let keep = |n: NodeId| same && doc.is_live(n);
    let leaf_for = |l: Leaf| -> Option<Leaf> {
        match follow(l.node) {
            Some(n) => Some(Leaf { node: n, path: l.path }),
            None if keep(l.node) => Some(l),
            None => None,
        }
    };

    let offset = Affine2::translate(place.offset[0], place.offset[1]);
    let mut last_key: BTreeMap<Option<NodeId>, OrderKey> = BTreeMap::new();
    let mut ops = Vec::new();
    let mut root_key: Option<OrderKey> = None;
    if let (Some(id), Some(page)) = (made_timeline, clip_page) {
        let mut name = crate::facet::Name::default();
        name.text = crate::Slot::Const(crate::Value::Str("timeline".into()));
        ops.push(Op::Create { id, ty: ty("timeline"), parent: Some(page), order: key_last(doc, Some(page)), facets: vec![crate::LeafStruct::wrap(name)] });
    }
    for (made, kind) in [(made_library, "library"), (made_model, "model")] {
        if let Some(id) = made {
            let root_key = root_key.insert(root_key.as_ref().map_or_else(|| key_last(doc, None), OrderKey::after));
            let mut name = crate::facet::Name::default();
            name.text = crate::Slot::Const(crate::Value::Str(kind.into()));
            let facets = if kind == "library" { vec![] } else { vec![crate::LeafStruct::wrap(name)] };
            ops.push(Op::Create { id, ty: ty(kind), parent: None, order: root_key.clone(), facets });
            last_key.insert(None, root_key.clone());
        }
    }
    for &old in &create {
        let node = frag.doc.node(old).expect("fragment node");
        let is_root = frag.roots.contains(&old);
        let is_extra = frag.extras.contains(&old);
        let home = frag.homes.get(&old).cloned();
        let (parent, order) = if is_root {
            let parent = place.parent.or_else(|| home.as_ref().and_then(|h| h.0)).filter(|p| doc.is_live(*p));
            let parent = parent.or(place.parent);
            let beside = place.beside && same && home.as_ref().is_some_and(|h| h.0 == parent && doc.is_live(old));
            let order = if beside {
                key_after(doc, parent, &home.as_ref().expect("home").1)
            } else {
                let k = match last_key.get(&parent) {
                    Some(k) => OrderKey::after(k),
                    None => key_last(doc, parent),
                };
                last_key.insert(parent, k.clone());
                k
            };
            (parent, order)
        } else if is_extra {
            let (hp, hk) = home.clone().expect("extra has a home");
            let at_home = same && hp.is_none_or(|p| doc.is_live(p)) && doc.is_live(old);
            if at_home {
                (hp, key_after(doc, hp, &hk))
            } else {
                // Elsewhere: an entity or connection goes in the model, a
                // clip in the page's timeline, a constraint with the roots.
                let parent = match node.ty.name() {
                    "entity" | "connection" => model,
                    "definition" => library,
                    "clip" => timeline,
                    _ => place.parent,
                };
                let k = match last_key.get(&parent) {
                    Some(k) => OrderKey::after(k),
                    None => key_last(doc, parent),
                };
                last_key.insert(parent, k.clone());
                (parent, k)
            }
        } else {
            (node.parent.map(|p| map[&p]), node.order.clone())
        };

        let mut comps: Vec<Facet> = Vec::new();
        for c in frag.doc.facets_of(old) {
            let mut c = c.clone();
            for field in c.field_names() {
                let Some(slot) = c.get(field).cloned() else { continue };
                let new = match slot {
                    Slot::Bound(expr) => {
                        let frozen = std::cell::RefCell::new(Vec::new());
                        let rewritten = expr.replace_refs(&|l| match leaf_for(l) {
                            Some(l) => Expr::Ref(l),
                            None => {
                                frozen.borrow_mut().push(l);
                                Expr::Lit(frag.externals.get(&l).cloned().unwrap_or(Value::Number(0.0)))
                            }
                        });
                        for l in frozen.into_inner() {
                            notes.push(format!("{}.{}.{field}: froze its read of {l}", map[&old], c.kind().name()));
                        }
                        Slot::bound(rewritten)
                    }
                    Slot::Const(Value::Ref(r)) => Slot::Const(Value::Ref(follow(r).unwrap_or(r))),
                    other => other,
                };
                let _ = c.set(field, new);
            }
            if is_root && c.kind() == FacetKind::Transform2d {
                let src = frag.parent_world.get(&old).copied().unwrap_or(Affine2::IDENTITY);
                let dst = parent.map_or(Affine2::IDENTITY, |p| store.world_affine(p));
                let m = dst.inverse().unwrap_or(Affine2::IDENTITY).then(offset).then(src);
                place_transform(&mut c, m, &mut notes, map[&old]);
            }
            comps.push(c);
        }
        ops.push(Op::Create { id: map[&old], ty: node.ty, parent, order, facets: comps });
    }

    // Relations inside the fragment, re-pointed; with shared entities, a
    // relation to one keeps its original end.
    let rels: Vec<&Relation> = frag.doc.relations().collect();
    let rel_ids = doc.next_relation_ids(rels.len());
    let end = |n: NodeId| follow(n).or_else(|| (shared.contains(&n) || n.expanded_parts().is_some_and(|(o, _)| shared.contains(&o))).then_some(n));
    let mut used = 0;
    for r in rels {
        let (Some(from), Some(to)) = (end(r.from), end(r.to)) else { continue };
        if from == r.from && to == r.to {
            // Both ends shared: the original relation still stands.
            continue;
        }
        let mut data = r.data.clone();
        // A pin holds its operand at a world point, which moves with it.
        if r.rel == RelKind::Constrains
            && let Some(at) = data.get("at").and_then(|v| v.as_vec2())
        {
            data.insert("at".into(), Value::Vec2(offset.apply(at)));
        }
        ops.push(Op::Link { rel: Relation { id: rel_ids[used], from, to, rel: r.rel, data } });
        used += 1;
    }

    mains_to_instances(doc, &mut ops);
    let (sources, roots) = frag.roots.iter().filter_map(|r| map.get(r).map(|n| (*r, *n))).unzip();
    Ok(Pasted { ops, roots, sources, notes })
}

/// A copy of a main is an instance of its definition (component-authoring.md
/// §1, as Figma's copy of a main component): the copied `use` loses `main`
/// and figures a new linked entity in the model.
fn mains_to_instances(doc: Tree<'_>, ops: &mut Vec<Op>) {
    use crate::facet::{Args, Instance, LeafStruct, Name};
    let Some(model) = top_of_type(doc, "model") else { return };
    let mut next = ops
        .iter()
        .filter_map(|op| match op {
            // This client's own: another's ids count in their own range.
            Op::Create { id, .. } if id.client() == Some(doc.client()) => Some(id.raw() + 1),
            _ => None,
        })
        .max()
        .unwrap_or(0)
        .max(doc.next_id().raw());
    let mut next_rel = ops
        .iter()
        .filter_map(|op| match op {
            Op::Link { rel } if rel.id.client() == Some(doc.client()) => Some(rel.id.raw() + 1),
            _ => None,
        })
        .max()
        .unwrap_or(0)
        .max(doc.next_relation_id().raw());
    // The model's last entity's key, found once a main is pasted (children
    // are in key order), not every entity's (`EN-9`).
    let mut entity_order: Option<Option<OrderKey>> = None;
    let mut extra = Vec::new();
    let mut made: Vec<NodeId> = Vec::new();
    for op in ops.iter_mut() {
        let Op::Create { id, ty, facets, .. } = op else { continue };
        if ty.name() != "use" {
            continue;
        }
        let def = facets.iter().find_map(|f| match f {
            Facet::Instance(i) if i.mode.constant().and_then(|v| v.as_str()) == Some("main") => i.def.constant().and_then(|v| v.as_ref()),
            _ => None,
        });
        let Some(def) = def else { continue };
        facets.retain(|f| !matches!(f, Facet::Instance(_)));
        // An instance is numbered after the main and the instances there
        // are (the main "card", then "card 2", "card 3"), so the two can be told apart by
        // name wherever they are listed.
        let count = crate::expand::holders_of(doc, def).into_iter().filter(|&e| !e.is_session() && crate::expand::linked_definition(doc, e) == Some(def)).count() + made.iter().filter(|&&d| d == def).count();
        made.push(def);
        let name = facets.iter_mut().find_map(|f| match f {
            Facet::Name(n) => {
                let base = n.text.constant().and_then(|v| v.as_str()).map(str::to_owned)?;
                let numbered = format!("{base} {}", count + 2);
                n.text = Slot::Const(Value::Str(numbered.clone()));
                Some(numbered)
            }
            _ => None,
        });
        let entity = NodeId::from_raw(next);
        next += 1;
        let mut inst = Instance::default();
        inst.def = Slot::Const(Value::Ref(def));
        let mut args = Args::default();
        for s in crate::definition::inputs_of(doc, def).unwrap_or_default() {
            args.insert(s.name, Slot::Const(s.default.clone()));
        }
        let mut n = Name::default();
        n.text = Slot::Const(Value::Str(name.unwrap_or_default()));
        let last = entity_order.get_or_insert_with(|| doc.children(model).iter().rev().find_map(|&c| doc.live(c)).map(|n| n.order.clone()));
        let order = last.as_ref().map_or_else(OrderKey::first, OrderKey::after);
        *last = Some(order.clone());
        extra.push(Op::Create { id: entity, ty: TypeId::lookup("entity").expect("registered"), parent: Some(model), order, facets: vec![inst.wrap(), args.wrap(), n.wrap()] });
        extra.push(Op::Link { rel: Relation { id: crate::id::RelationId::from_raw(next_rel), from: *id, to: entity, rel: RelKind::Figures, data: BTreeMap::new() } });
        next_rel += 1;
    }
    // After the pasted nodes (ids are created in increasing order), entities
    // before the `figures` links that need them.
    let links: Vec<Op> = extra.iter().filter(|o| matches!(o, Op::Link { .. })).cloned().collect();
    ops.extend(extra.into_iter().filter(|o| matches!(o, Op::Create { .. })));
    ops.extend(links);
}

/// Duplicate `roots` in place, each right above its original: Cmd+D. A
/// main's duplicate is an instance, which looks the same: it goes to the
/// main's right instead, so the two can be told apart.
pub fn duplicate(store: &StoreCore, roots: &[NodeId]) -> Result<Pasted, String> {
    const HERE: &str = "duplicate";
    let frag = fragment(store, roots, HERE)?;
    let doc = store.tree();
    let mains = roots.iter().filter(|&&r| crate::expand::main_definition(doc, r).is_some());
    let width = mains.filter_map(|&r| store.extent(r)).map(|e| e.width()).fold(0.0, f64::max);
    let offset = if width > 0.0 { [width + 24.0, 0.0] } else { [0.0, 0.0] };
    let mut pasted = paste(store, &frag, &Placement { beside: true, offset, ..Default::default() }, HERE)?;
    pasted.notes.extend(frag.dropped);
    Ok(pasted)
}

impl Fragment {
    /// The JSON text that goes on the clipboard.
    pub fn to_text(&self) -> String {
        use serde_json::json;
        let doc: serde_json::Value = serde_json::from_str(&crate::serial::save(&self.doc)).expect("saved document parses");
        let homes: serde_json::Map<String, serde_json::Value> = self
            .homes
            .iter()
            .map(|(id, (p, k))| (id.to_string(), json!({"parent": p.map(|p| p.to_string()), "order": k.as_str()})))
            .collect();
        let worlds: serde_json::Map<String, serde_json::Value> = self.parent_world.iter().map(|(id, a)| (id.to_string(), json!(a.0))).collect();
        let externals: Vec<serde_json::Value> = self.externals.iter().map(|(l, v)| json!({"leaf": l.to_string(), "value": v.to_json()})).collect();
        json!({
            "iron_fragment": FRAGMENT_FORMAT,
            "origin": self.origin,
            "roots": self.roots.iter().map(|r| r.to_string()).collect::<Vec<_>>(),
            "extras": self.extras.iter().map(|r| r.to_string()).collect::<Vec<_>>(),
            "homes": homes,
            "parent_world": worlds,
            "externals": externals,
            "dropped": self.dropped,
            "document": doc,
        })
        .to_string()
    }

    /// Whether `text` looks like a fragment, without parsing all of it.
    pub fn is_fragment_text(text: &str) -> bool {
        text.trim_start().starts_with('{') && text.contains("\"iron_fragment\":")
    }

    pub fn from_text(text: &str) -> Result<Fragment, String> {
        let j: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let format = j.get("iron_fragment").and_then(|v| v.as_u64()).ok_or("not an Iron fragment")?;
        if format > FRAGMENT_FORMAT {
            return Err(format!("fragment format {format} is newer than this build reads ({FRAGMENT_FORMAT})"));
        }
        let id = |v: &serde_json::Value| -> Result<NodeId, String> { v.as_str().ok_or("ids are strings")?.parse().map_err(|e: crate::id::IdParseError| e.to_string()) };
        let ids = |k: &str| -> Result<Vec<NodeId>, String> { j.get(k).and_then(|v| v.as_array()).ok_or(format!("missing {k}"))?.iter().map(id).collect() };
        let doc = crate::serial::load_fragment(&j.get("document").ok_or("missing document")?.to_string()).map_err(|e| e.0)?;
        let mut homes = BTreeMap::new();
        for (k, v) in j.get("homes").and_then(|v| v.as_object()).ok_or("missing homes")? {
            let parent = match v.get("parent") {
                Some(serde_json::Value::Null) | None => None,
                Some(p) => Some(id(p)?),
            };
            let order = OrderKey::parse(v.get("order").and_then(|o| o.as_str()).ok_or("home without order")?).map_err(|e| e.to_string())?;
            homes.insert(k.parse().map_err(|e: crate::id::IdParseError| e.to_string())?, (parent, order));
        }
        let mut parent_world = BTreeMap::new();
        for (k, v) in j.get("parent_world").and_then(|v| v.as_object()).ok_or("missing parent_world")? {
            let a: [f64; 6] = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
            parent_world.insert(k.parse().map_err(|e: crate::id::IdParseError| e.to_string())?, Affine2(a));
        }
        let mut externals = BTreeMap::new();
        for e in j.get("externals").and_then(|v| v.as_array()).ok_or("missing externals")? {
            let text = e.get("leaf").and_then(|v| v.as_str()).ok_or("external without leaf")?;
            let (node, path) = text.split_once('.').ok_or("bad leaf")?;
            let leaf = Leaf { node: node.parse().map_err(|e: crate::id::IdParseError| e.to_string())?, path: path.parse::<LeafPath>().map_err(|e| e.to_string())? };
            externals.insert(leaf, Value::from_json(e.get("value").ok_or("external without value")?)?);
        }
        let dropped = j.get("dropped").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()).unwrap_or_default();
        let origin = j.get("origin").and_then(|v| v.as_str()).unwrap_or("").to_owned();
        let frag = Fragment { doc, roots: ids("roots")?, extras: ids("extras")?, homes, parent_world, externals, origin, dropped };
        for r in frag.roots.iter().chain(&frag.extras) {
            if frag.doc.live(*r).is_none() || !frag.homes.contains_key(r) {
                return Err(format!("fragment root {r} is missing"));
            }
        }
        Ok(frag)
    }
}
