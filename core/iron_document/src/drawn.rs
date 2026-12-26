//! The shapes code models draw (plans/specs/one-graph.md, `OG-11`). Each is a
//! node of a kind there is, copied from the child of that type in the group
//! that shows it, and what its program says of it is a claim on one leaf of
//! that node. A shape has a number, and each leaf of its kind another, so that
//! what a program says reaches its cell with nothing looked up by name:
//! `drawn.json`, which `src-ui/model/drawn.ts` reads too, lists the leaves,
//! kinds in the order of their names.
//!
//! What a program last said is kept in `query::live::Picture`. Here is where
//! each shape stands in the document: one [`Place`] for each group's copy.

use crate::expr::Leaf;
use crate::facet::{FacetKind, LeafPath};
use crate::graph::ProducerId;
use crate::id::NodeId;
use crate::tables::{NodeMap, NodeSet};
use crate::registry::TypeId;
use crate::value::{RecordShape, Value};
use crate::{StoreCore, Tree};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// A kind of shape: the type its node has, and the leaves a program says.
pub(crate) struct Kind {
    pub(crate) name: &'static str,
    pub(crate) ty: TypeId,
    pub(crate) leaves: Vec<LeafPath>,
}

pub(crate) fn kinds() -> &'static [Kind] {
    static KINDS: OnceLock<Vec<Kind>> = OnceLock::new();
    KINDS.get_or_init(|| {
        let all: serde_json::Map<String, serde_json::Value> = serde_json::from_str(include_str!("drawn.json")).expect("drawn.json parses");
        all.into_iter()
            .map(|(name, leaves)| {
                let ty = TypeId::lookup(&name).unwrap_or_else(|| panic!("drawn.json: no type {name}"));
                Kind {
                    name: ty.name(),
                    ty,
                    leaves: leaves.as_array().expect("a list").iter().map(|l| l.as_str().and_then(|l| l.parse().ok()).unwrap_or_else(|| panic!("drawn.json: no leaf {l}"))).collect(),
                }
            })
            .collect()
    })
}

/// A shape as a list has it (`get(#model.query.value, 'scene')`): what makes
/// it one and not another, and nothing that is drawn. It changes when the
/// shape goes, comes or is another kind.
pub(crate) fn element(id: &str, about: &Value, kind: usize, of: NodeId, n: u32) -> Value {
    static SHAPE: OnceLock<Arc<RecordShape>> = OnceLock::new();
    let shape = SHAPE.get_or_init(|| {
        let (shape, order) = RecordShape::from_names("drawn", &["id", "inert", "key", "kind", "number", "of"]);
        debug_assert!(order.iter().enumerate().all(|(i, o)| i == *o as usize));
        shape
    });
    let key = about.field("key").cloned().unwrap_or_else(|| Value::Str(id.to_owned()));
    Value::record_with_shape(shape.clone(), vec![Value::Str(id.to_owned()), Value::Bool(inert(about)), key, Value::Str(kinds()[kind].name.to_owned()), Value::Number(n as f64), Value::Ref(of)])
}
pub(crate) fn inert(about: &Value) -> bool {
    about.field("inert").and_then(Value::as_bool).unwrap_or(false)
}

/// Which shape an element of a list is, if a program drew it.
pub(crate) struct Shape {
    pub(crate) of: NodeId,
    pub(crate) n: u32,
    pub(crate) ty: Option<TypeId>,
    pub(crate) inert: bool,
}
pub(crate) fn shape_of(element: &Value) -> Option<Shape> {
    let Value::Record { shape, .. } = element else { return None };
    if shape.kind() != "drawn" {
        return None;
    }
    let kind = element.field("kind")?.as_str()?;
    Some(Shape {
        of: element.field("of")?.as_ref()?,
        n: element.field("number")?.as_f64()? as u32,
        ty: kinds().iter().find(|k| k.name == kind).map(|k| k.ty),
        inert: inert(element),
    })
}

const NONE: u32 = u32::MAX;

/// One copy of a shape: an item of a group that shows it.
#[derive(Clone)]
struct Place {
    group: NodeId,
    of: NodeId,
    n: u32,
    /// The item, and the shape's own node in it.
    scope: NodeId,
    node: NodeId,
    /// The cell of each leaf the program drives, and of `item.value`.
    cells: Vec<u32>,
    about: u32,
    /// The leaves a person overrode, a bit for each: the program's value
    /// stays beneath, in its picture.
    over: u32,
}

#[derive(Clone, Default)]
pub(crate) struct Places {
    all: Vec<Option<Place>>,
    free: Vec<u32>,
    at: NodeMap<u32>,
    /// Those to be looked at whole: new ones, and those whose item changed.
    due: Vec<u32>,
    /// The items of each group that shows shapes, in order.
    shown: BTreeMap<NodeId, Vec<NodeId>>,
    /// The models that said something since the last look.
    said: Vec<NodeId>,
    /// Cells of copies that went.
    gone: Vec<u32>,
}

/// Where a group's list of shapes changed: those at `at` went, and these came
/// in their place: the item, the program and the shape's number.
pub(crate) struct Edit {
    pub(crate) at: std::ops::Range<usize>,
    pub(crate) came: Vec<(NodeId, NodeId, u32)>,
}

impl Places {
    /// Whether `scope` is an item that shows a shape in `group`.
    pub(crate) fn shows(&self, group: NodeId, scope: NodeId) -> bool {
        self.at.get(&scope).and_then(|&i| self.all[i as usize].as_ref()).is_some_and(|p| p.group == group)
    }
    pub(crate) fn said(&mut self, of: NodeId) {
        if !self.said.contains(&of) {
            self.said.push(of);
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.at.is_empty()
    }
    /// The item of `scope` may not be what it was.
    pub(crate) fn touch(&mut self, scope: NodeId) {
        if let Some(&p) = self.at.get(&scope) {
            self.due.push(p);
        }
    }
}

impl StoreCore {
    /// The items of `group` that show shapes are `now`.
    pub(crate) fn place_shapes(&mut self, group: NodeId, now: &[(NodeId, NodeId, u32)]) {
        let was = self.queries.places.shown.get(&group);
        if was.is_none() && now.is_empty() {
            return;
        }
        let at = 0..was.map_or(0, Vec::len);
        self.move_shapes(group, Edit { at, came: now.to_vec() });
    }

    /// `group`'s list of shapes changed in one place.
    pub(crate) fn move_shapes(&mut self, group: NodeId, Edit { at, came }: Edit) {
        let q = &mut self.queries;
        let shown = q.places.shown.entry(group).or_default();
        let went: Vec<NodeId> = shown.splice(at, came.iter().map(|x| x.0)).collect();
        if shown.is_empty() {
            q.places.shown.remove(&group);
        }
        let stay: NodeSet = came.iter().map(|x| x.0).collect();
        for scope in went.into_iter().filter(|s| !stay.contains(s)) {
            let Some(i) = q.places.at.remove(&scope) else { continue };
            let p = q.places.all[i as usize].take().expect("placed");
            q.places.gone.extend(p.cells.iter().chain([&p.about]).filter(|c| **c != NONE));
            q.places.free.push(i);
            if let Some(item) = q.picture_mut(p.of).and_then(|x| x.item_mut(p.n)) {
                item.places.retain(|x| *x != i);
            }
        }
        for (scope, of, n) in came {
            let i = match q.places.at.get(&scope) {
                Some(&i) => {
                    let p = q.places.all[i as usize].as_mut().expect("placed");
                    let (was, had) = (p.of, p.n);
                    if (was, had) == (of, n) {
                        continue;
                    }
                    (p.of, p.n) = (of, n);
                    if let Some(item) = q.picture_mut(was).and_then(|x| x.item_mut(had)) {
                        item.places.retain(|x| *x != i);
                    }
                    i
                }
                None => {
                    let place = Some(Place { group, of, n, scope, node: scope, cells: Vec::new(), about: NONE, over: 0 });
                    let i = match q.places.free.pop() {
                        Some(i) => {
                            q.places.all[i as usize] = place;
                            i
                        }
                        None => {
                            q.places.all.push(place);
                            q.places.all.len() as u32 - 1
                        }
                    };
                    q.places.at.insert(scope, i);
                    i
                }
            };
            q.places.due.push(i);
            if let Some(item) = q.picture_mut(of).and_then(|x| x.item_mut(n)) {
                item.places.push(i);
            }
        }
    }

    /// Write what programs said, and all of it into copies that are new.
    /// Whether anything was written.
    pub(crate) fn write_shapes(&mut self) -> bool {
        let q = &mut self.queries;
        if q.places.said.is_empty() && q.places.due.is_empty() && q.places.gone.is_empty() {
            return false;
        }
        let mut unset = std::mem::take(&mut q.places.gone);
        let mut set: Vec<(u32, Value)> = Vec::new();
        let mut due = std::mem::take(&mut q.places.due);
        due.sort_unstable();
        due.dedup();
        for i in due {
            let Some(mut p) = q.places.all[i as usize].take() else { continue };
            let item = q.picture_mut(p.of).and_then(|x| x.item_mut(p.n));
            let view = self.docs.views.views.get(&p.scope);
            // One that is on its way out keeps what it showed.
            if let (Some(item), Some(view)) = (item, view) {
                let kind = &kinds()[item.kind];
                let node = view.template.nodes.first().filter(|n| n.ty == kind.ty).and_then(|n| NodeId::expanded(p.scope, n.local));
                if node != Some(p.node) || p.cells.len() != kind.leaves.len() {
                    unset.extend(p.cells.iter().filter(|c| **c != NONE));
                    p.cells = vec![NONE; kind.leaves.len()];
                    p.node = node.unwrap_or(p.scope);
                }
                p.over = 0;
                if node.is_some() {
                    for (l, path) in kind.leaves.iter().enumerate() {
                        if view.template.overrides(&view.env, 0, *path) {
                            p.over |= 1 << l;
                        }
                        let value = item.values[l].as_ref().filter(|_| p.over & (1 << l) == 0);
                        match value {
                            Some(v) => {
                                if p.cells[l] == NONE {
                                    p.cells[l] = self.reactive.cell_of(Leaf { node: p.node, path: *path });
                                }
                                set.push((p.cells[l], v.clone()));
                            }
                            None if p.cells[l] != NONE => unset.push(std::mem::replace(&mut p.cells[l], NONE)),
                            None => {}
                        }
                    }
                }
                if p.about == NONE {
                    p.about = self.reactive.cell_of(Leaf { node: p.scope, path: LeafPath { facet: FacetKind::Item, field: "value" } });
                }
                set.push((p.about, item.about.clone()));
            }
            q.places.all[i as usize] = Some(p);
        }
        for of in std::mem::take(&mut q.places.said) {
            let Some(picture) = q.states.get_mut(&of).and_then(|s| s.live.as_mut()).map(|l| &mut l.picture) else { continue };
            for (n, l) in picture.take_said() {
                let Some(item) = picture.item_mut(n) else { continue };
                for &i in &item.places {
                    let p = q.places.all[i as usize].as_mut().expect("placed");
                    if l == crate::query::live::ABOUT {
                        if p.about != NONE {
                            set.push((p.about, item.about.clone()));
                        }
                        continue;
                    }
                    // One not drawn yet, or overridden.
                    if p.node == p.scope || p.over & (1 << l) != 0 {
                        continue;
                    }
                    let cell = &mut p.cells[l as usize];
                    match &item.values[l as usize] {
                        Some(v) => {
                            if *cell == NONE {
                                *cell = self.reactive.cell_of(Leaf { node: p.node, path: kinds()[item.kind].leaves[l as usize] });
                            }
                            set.push((*cell, v.clone()));
                        }
                        None if *cell != NONE => unset.push(std::mem::replace(cell, NONE)),
                        None => {}
                    }
                }
            }
        }
        if set.is_empty() && unset.is_empty() {
            return false;
        }
        self.reactive.publish_cells(Tree::of(&self.docs), ProducerId::PROGRAMS, set, unset);
        true
    }
}
