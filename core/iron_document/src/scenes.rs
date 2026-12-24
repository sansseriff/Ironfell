//! Which groups draw a code model's scene, and from which models (council
//! register 5B-1). Existence is separate from ownership: a repeat may read
//! the `'scene'` lists of several models and still be a drawn scene, while
//! the single edit owner, when there is one, stays `handle::scene_model_of`.

use crate::Tree;
use crate::expr::{Expr, Leaf};
use crate::facet::{FacetKind, LeafPath};
use crate::graph::Reactive;
use crate::id::NodeId;
use crate::value::Value;
use std::collections::BTreeSet;

/// Limit the repeat search to a page or group. For a model, follow the
/// inverse of the query and let edges that `scene_sources` recognizes.
pub fn groups(doc: Tree<'_>, reactive: &Reactive, scope: Option<NodeId>) -> Vec<NodeId> {
    let Some(id) = scope else { return doc.nodes_with(FacetKind::Repeat).collect() };
    match doc.ty_of(id).map(|t| t.name()) {
        Some("composition") => doc.nodes_with_in(id, FacetKind::Repeat),
        Some("group") => vec![id],
        Some("code_model") => {
            let mut stack = vec![Leaf { node: id, path: LeafPath { facet: FacetKind::Query, field: "value" } }];
            let mut seen = BTreeSet::new();
            let mut groups = BTreeSet::new();
            while let Some(leaf) = stack.pop() {
                if !seen.insert(leaf) { continue; }
                for reader in reactive.readers_of_leaf(leaf) {
                    let crate::graph::CellId::Leaf(l) = reader else { continue };
                    match (l.path.facet, l.path.field) {
                        (FacetKind::Let, _) => stack.push(l),
                        (FacetKind::Repeat, "each") => { groups.insert(l.node); }
                        _ => {}
                    }
                }
            }
            groups.into_iter().filter(|&g| scene_sources(doc, reactive, g).is_some_and(|s| s.contains(&id))).collect()
        }
        _ => Vec::new(),
    }
}

/// The code models whose `'scene'` list `group`'s `repeat.each` reads, in
/// id order: the subject of every `get(x, 'scene', …)` or `x.scene` in the
/// formula, directly or through lets. Models read only for other purposes
/// (a filter over another model's data) are not sources. `None` when the
/// repeat reads no model's scene (a `rasters` or `lines` sibling, a
/// component's sub-list), so it is not a scene view.
pub fn scene_sources(doc: Tree<'_>, reactive: &Reactive, group: NodeId) -> Option<Vec<NodeId>> {
    let each = Leaf { node: group, path: LeafPath::new(FacetKind::Repeat, "each").ok()? };
    let expr = |l: Leaf| reactive.expr_of(l).or_else(|| doc.leaf(l.node, l.path).and_then(|s| s.expr()));
    // `false`: look for scene reads; `true`: this formula is a scene subject,
    // so every model it reads is a source.
    let mut todo = vec![(each, false)];
    let mut seen = BTreeSet::new();
    let mut models = BTreeSet::new();
    while let Some((leaf, subject)) = todo.pop() {
        if !seen.insert((leaf, subject)) {
            continue;
        }
        let Some(e) = expr(leaf) else { continue };
        // What the scene subjects read.
        let mut reads = BTreeSet::new();
        if subject {
            reads = e.deps();
        } else {
            e.walk(&mut |x| match x {
                Expr::Call(f, args) if f == "get" && matches!(args.get(1), Some(Expr::Lit(Value::Str(k))) if k == "scene") => {
                    reads.extend(args.first().map(Expr::deps).unwrap_or_default());
                }
                Expr::Get(x, "scene") => reads.extend(x.deps()),
                _ => {}
            });
            todo.extend(e.deps().into_iter().filter(|d| d.path.facet == FacetKind::Let).map(|d| (d, false)));
        }
        for d in reads {
            match d.path.facet {
                FacetKind::Query => {
                    models.insert(d.node);
                }
                FacetKind::Let => todo.push((d, true)),
                _ => {}
            }
        }
    }
    (!models.is_empty()).then(|| models.into_iter().collect())
}
