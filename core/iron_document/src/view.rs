//! Views: typed, elided reads of the document for a model or a host
//! (plans/specs/document-spine.md §8; doc 04 §6).
//!
//! Three relations (ECM §11): the raw tree; the model (entities, their
//! definitions, arguments and figures); and one composition's layout, with
//! each figure's entity as an `of` attribute. Output is XML-ish because
//! nesting is the data. Elision is always marked: a reader must be able to
//! tell "empty" from "not shown".

use crate::Tree;
use crate::facet::{Facet, FacetKind};
use crate::id::NodeId;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fidelity {
    /// Types, ids, names and counts. No leaves.
    Skeleton,
    /// Leaves, but large child lists are elided to a count and two samples.
    Summary,
    /// Everything to the depth limit.
    Full,
}

/// Which structure a view walks. JSON: `"tree"`, `"model"`, or
/// `{"composition": "#4"}`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewRelation {
    /// Every node under its parent, as stored.
    #[default]
    Tree,
    /// Entities: what things are, and where each is pictured.
    Model,
    /// One composition's layout tree; a figure names its entity with `of`.
    Composition(NodeId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewQuery {
    #[serde(default)]
    pub relation: ViewRelation,
    /// `None` renders every root.
    #[serde(default)]
    pub scope: Option<NodeId>,
    pub fidelity: Fidelity,
    /// Levels below the scope to descend. `None` is unlimited.
    #[serde(default)]
    pub depth: Option<u32>,
    /// Instances whose expanded insides to show, marked `derived`
    /// (component-model.md §9). Otherwise only an instance's ports, its
    /// interface, are shown of what it derives.
    #[serde(default)]
    pub expand: Vec<NodeId>,
    /// Leave out constant leaves at their facet's default (`rot="0"`,
    /// `opacity="1"`): what the model reads, where every attribute is a cost.
    /// Bound leaves and solver variables always show.
    #[serde(default)]
    pub omit_defaults: bool,
    /// Nodes whose connections follow the view (`<look connections>`,
    /// `EN-14`): where each is, what it derives from, why each leaf has its
    /// value, what drives it and what it drives (`Store::inspect`).
    #[serde(default)]
    pub connections: Vec<NodeId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViewError(pub String);

impl std::fmt::Display for ViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ViewError {}

/// Child lists longer than this are elided at summary fidelity.
const SUMMARY_MAX_CHILDREN: usize = 8;
const SUMMARY_SAMPLES: usize = 2;

/// Which cluster maintains each solver variable, for `.by` markers.
pub type By = std::collections::BTreeMap<crate::expr::Leaf, NodeId>;

thread_local! {
    /// What is wrong, by the node that shows it, while a view is rendered
    /// (`with_problems`): a view prints each as a `problem` attribute.
    static PROBLEMS: std::cell::RefCell<std::collections::BTreeMap<NodeId, Vec<String>>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// Render with `problems` shown on their nodes (reactivity.md §4.3), as
/// `vm::eval_program` passes the node's `@name` token bindings directly.
/// A short `<problems>` block for the top of a view (AF-13): what failed,
/// grouped by the leaf it failed from (a failure propagates, "depends on
/// #a.let.value"), root causes first, so a reader mends one thing instead
/// of reading `problem=` across the tree. Empty when nothing failed.
pub fn problem_digest(problems: &std::collections::BTreeMap<NodeId, Vec<String>>) -> String {
    // cause → (what it says, the other nodes failing with it)
    let mut causes: Vec<(String, String, Vec<NodeId>)> = Vec::new();
    for (&node, notes) in problems {
        for note in notes.iter().filter(|n| !n.starts_with("and ")) {
            let body = note.split_once(": ").filter(|(head, _)| head.starts_with('#') && !head.contains(' ')).map_or(note.as_str(), |(_, b)| b);
            let (key, says) = match body.split_once("depends on ") {
                Some((_, rest)) => {
                    let leaf = rest.split([',', ' ', ';']).next().unwrap_or(rest).to_owned();
                    let why = rest.split_once("which failed: ").map(|(_, w)| w.to_owned()).unwrap_or_default();
                    (leaf, why)
                }
                None => (format!("{node}"), body.to_owned()),
            };
            match causes.iter_mut().find(|(k, ..)| *k == key || k.split('.').next() == Some(key.as_str()) || key.split('.').next() == Some(k.as_str())) {
                Some((_, said, with)) => {
                    if said.is_empty() {
                        *said = says;
                    }
                    if !with.contains(&node) && key.split('.').next() != Some(&node.to_string()) {
                        with.push(node);
                    }
                }
                None => causes.push((key.clone(), says, if key.split('.').next() == Some(&node.to_string()) { Vec::new() } else { vec![node] })),
            }
        }
    }
    if causes.is_empty() {
        return String::new();
    }
    let failing = problems.len();
    let mut out = format!("<problems nodes=\"{failing}\" causes=\"{}\">\n", causes.len());
    for (key, says, with) in causes.iter().take(8) {
        let says = if says.is_empty() { "failed".to_owned() } else { escape(says) };
        let with = match with.len() {
            0 => String::new(),
            n => format!(" (fails {n} more: {}{})", with.iter().take(6).map(|n| n.to_string()).collect::<Vec<_>>().join(" "), if n > 6 { " …" } else { "" }),
        };
        writeln!(out, "  {key}: {says}{with}").expect("string write");
    }
    if causes.len() > 8 {
        writeln!(out, "  and {} more causes", causes.len() - 8).expect("string write");
    }
    out.push_str("</problems>\n");
    out
}

pub fn with_problems<T>(problems: std::collections::BTreeMap<NodeId, Vec<String>>, f: impl FnOnce() -> T) -> T {
    let before = PROBLEMS.with(|p| std::mem::replace(&mut *p.borrow_mut(), problems));
    let out = f();
    PROBLEMS.with(|p| *p.borrow_mut() = before);
    out
}

pub fn render_tree(
    doc: Tree<'_>,
    reactive: &crate::graph::Reactive,
    by: &By,
    q: &ViewQuery,
) -> Result<String, ViewError> {
    let mut out = String::new();
    match q.relation {
        ViewRelation::Tree => {}
        ViewRelation::Model => return Ok(render_model(doc, reactive, by, q)),
        ViewRelation::Composition(c) => {
            if crate::composition::composition_of(doc, c) != Some(c) {
                return Err(ViewError(format!("{c} is not a live composition")));
            }
            let q = ViewQuery { connections: Vec::new(), scope: Some(q.scope.unwrap_or(c)), ..q.clone() };
            if crate::composition::composition_of(doc, q.scope.expect("set")) != Some(c) {
                return Err(ViewError(format!("{} is not in composition {c}", q.scope.expect("set"))));
            }
            writeln!(out, "<composition-view of=\"{c}\" version=\"{}\">", doc.version().0).expect("string write");
            node(doc, reactive, by, &q, q.scope.expect("set"), 0, &mut out);
            out.push_str("</composition-view>\n");
            return Ok(out);
        }
    }
    writeln!(out, "<document version=\"{}\">", doc.version().0).expect("string write");
    let roots: Vec<NodeId> = match q.scope {
        Some(id) => {
            if !doc.is_live(id) {
                return Err(ViewError(format!("{id} is not a live node")));
            }
            vec![id]
        }
        // The session tier is not part of the document a model reads.
        None => doc.roots().iter().copied().filter(|r| !r.is_session()).collect(),
    };
    for id in roots {
        node(doc, reactive, by, q, id, 0, &mut out);
    }
    out.push_str("</document>\n");
    Ok(out)
}

/// The document's index (`EN-19`): one line per root with its type, name
/// and how many children it has, which roots are shown, and the shared
/// roots' contents by name (the library's definitions, the theme's
/// tokens). What an agent reads first; it opens anything else with a
/// look. It reads the roots and those two child lists only, so it pulls
/// no page and does not grow with what the pages hold.
pub fn render_index(doc: Tree<'_>, shown: &std::collections::BTreeSet<NodeId>, time: &dyn Fn(NodeId) -> (f64, bool)) -> String {
    let name = |id: NodeId| doc.get::<crate::facet::Name>(id).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
    let mut out = String::new();
    writeln!(out, "<index version=\"{}\">", doc.version().0).expect("string write");
    for &root in doc.roots().iter().filter(|r| !r.is_session()) {
        let Some(n) = doc.live(root) else { continue };
        let ty = n.ty.name();
        let children = doc.children(root);
        let mut attrs = vec![("id".to_owned(), root.to_string())];
        if let Some(nm) = name(root) {
            attrs.push(("name".into(), nm));
        }
        attrs.push(("children".into(), children.len().to_string()));
        if shown.contains(&root) {
            attrs.push(("shown".into(), "yes".into()));
        }
        // Each page's playhead (`EN-20`), so "now" and "here" in a request
        // resolve (vision 04 §9.8).
        if ty == "composition" {
            let (t, playing) = time(root);
            attrs.push(("time".into(), format!("{}s", crate::value::fmt_num(t))));
            if playing {
                attrs.push(("playing".into(), "yes".into()));
            }
        }
        write_open(&mut out, "  ", ty, &attrs);
        // The shared roots' contents are what an edit names from any page.
        if matches!(ty, "library" | "palette") && !children.is_empty() {
            out.push_str(">\n");
            for &c in children.iter() {
                let Some(cn) = doc.live(c) else { continue };
                let mut a = vec![("id".to_owned(), c.to_string())];
                if let Some(nm) = name(c) {
                    a.push(("name".into(), nm));
                }
                write_open(&mut out, "    ", cn.ty.name(), &a);
                out.push_str("/>\n");
            }
            writeln!(out, "  </{ty}>").expect("string write");
        } else {
            out.push_str("/>\n");
        }
    }
    out.push_str("</index>\n");
    out
}

fn node(
    doc: Tree<'_>,
    reactive: &crate::graph::Reactive,
    by: &By,
    q: &ViewQuery,
    id: NodeId,
    level: u32,
    out: &mut String,
) {
    let n = doc.live(id).expect("live");
    let indent = "  ".repeat(level as usize + 1);
    let mut attrs = leaf_attrs(doc, reactive, by, q, id);
    if let Some(notes) = PROBLEMS.with(|p| p.borrow().get(&id).cloned()) {
        attrs.push(("problem".into(), notes.join("; ")));
    }
    // A table reads as its rows of words (layout-and-tables.md §5.2), unless
    // its cells are asked for (`expand`).
    if n.ty.name() == "table" && q.fidelity != Fidelity::Skeleton && !q.expand.contains(&id) {
        let read = |node: NodeId, leaf: &str| reactive.read(doc, crate::expr::Leaf { node, path: leaf.parse().expect("declared leaf") });
        let bound = |cell: NodeId| doc.leaf(cell, "text.content".parse().expect("declared leaf")).and_then(|s| s.expr()).map(|e| e.to_string());
        let (more, lines) = crate::table::compact(doc, &read, &bound, id);
        let keep = ["id", "name", "x", "x.bind", "x.by", "y", "y.bind", "y.by"];
        attrs.retain(|(k, _)| keep.contains(&k.as_str()));
        // Its size, which layout decides, to the pixel: a reader needs the
        // extent, not the float noise.
        for (k, leaf) in [("w", "size.w"), ("h", "size.h")] {
            if let Some(v) = read(id, leaf).and_then(|v| v.as_f64()) {
                attrs.push((k.into(), format!("{}", v.round())));
            }
        }
        attrs.extend(more);
        write_open(out, &indent, "table", &attrs);
        out.push_str(">\n");
        for line in lines {
            writeln!(out, "{indent}  {line}").expect("string write");
        }
        writeln!(out, "{indent}</table>").expect("string write");
        return;
    }
    // A narrative reads as markdown, each block's first line tagged with its
    // id (narrative-panel.md §4): what the model edits with `<write>` and
    // `<rewrite>`. Its blocks as nodes are shown when it is expanded.
    if n.ty.name() == "narrative" && q.fidelity != Fidelity::Skeleton && !q.expand.contains(&id) {
        attrs.retain(|(k, _)| k == "id" || k == "name");
        attrs.push(("count".into(), doc.children(id).len().to_string()));
        write_open(out, &indent, "narrative", &attrs);
        out.push_str(">\n");
        for line in crate::narrative::to_markdown(doc, id, crate::line::Form::View).lines() {
            writeln!(out, "{indent}  {}", escape(line)).expect("string write");
        }
        writeln!(out, "{indent}</narrative>").expect("string write");
        return;
    }
    // A document's context reads as the markup it is written in
    // (contexts.md §2.3), the same a model writes and `std:*` is read in.
    if n.ty.name() == "context" && q.fidelity != Fidelity::Skeleton {
        let markup = doc.get::<crate::facet::ContextDef>(id).and_then(|d| d.markup.constant().and_then(|v| v.as_str()).map(str::to_owned)).unwrap_or_default();
        if let Ok(contexts) = crate::contexts::parse(&markup) {
            for c in contexts {
                let printed = crate::contexts::print_context(&c).replacen("<context ", &format!("<context id=\"{id}\" "), 1);
                for line in printed.lines() {
                    writeln!(out, "{indent}{line}").expect("string write");
                }
            }
            return;
        }
    }
    // In a composition view a figure names what it pictures, in place of
    // the relation element (ECM §11).
    let as_of = matches!(q.relation, ViewRelation::Composition(_));
    if as_of && let Some(entity) = crate::composition::figured_by(doc, id) {
        attrs.push(("of".into(), entity.to_string()));
    }

    // An instance's insides are derived: shown only when asked for, except
    // its ports, which are its interface.
    let kids_all = doc.children(id);
    let kids_vec: Vec<NodeId> = kids_all
        .iter()
        .copied()
        .filter(|k| match k.expanded_parts() {
            None => true,
            // A repeat's items show when the repeat is asked for, and with
            // them their copies (`<look expand="#repeat"/>`).
            Some(_) if k.is_item_scope() => q.expand.contains(&id),
            Some(_) if id.is_item_scope() => true,
            Some((owner, _)) => q.expand.contains(&owner) || doc.live(*k).is_some_and(|n| n.ty.name() == "port"),
        })
        .collect();
    let kids = kids_vec.as_slice();
    // A repeat shows its template; its items are derived and only counted.
    if crate::expand::is_item_owner(doc, id) {
        attrs.push(("copies".into(), kids_all.iter().filter(|k| k.is_item_scope() && k.item_of(id).is_some()).count().to_string()));
    }
    if id.is_expanded() {
        attrs.push(("derived".into(), "true".into()));
    }
    let rels: Vec<_> = doc.relations_from(id).filter(|r| !(as_of && r.rel == crate::document::RelKind::Figures)).collect();
    // The reverse direction: what drives this node (doc 05 §5.3). Bindings
    // already show as `<attr>.bind`; relations arrive from elsewhere.
    let drivers: Vec<_> = doc.relations_to(id).filter(|r| !r.from.is_session()).collect();
    let at_limit = q.depth.is_some_and(|d| level >= d);
    let shown: &[NodeId] = if at_limit {
        &[]
    } else if q.fidelity == Fidelity::Summary && kids.len() > SUMMARY_MAX_CHILDREN {
        &kids[..SUMMARY_SAMPLES]
    } else {
        kids
    };
    let elided = shown.len() < kids.len();
    if !kids.is_empty() || matches!(n.ty.spec().children, crate::registry::ChildPolicy::Any) {
        attrs.push(("children".into(), kids.len().to_string()));
    }
    if elided {
        attrs.push(("elided".into(), String::new()));
    }
    write_open(out, &indent, n.ty.name(), &attrs);
    if shown.is_empty() && rels.is_empty() && drivers.is_empty() {
        out.push_str("/>\n");
        return;
    }
    out.push_str(">\n");
    for r in rels {
        write!(out, "{indent}  <{} to=\"{}\"", r.rel.name(), r.to).expect("string write");
        for (k, v) in &r.data {
            write!(out, " {k}=\"{}\"", escape(&v.to_string())).expect("string write");
        }
        out.push_str("/>\n");
    }
    for r in drivers {
        write!(out, "{indent}  <driven-by ref=\"{}\" rel=\"{}\"", r.from, r.rel.name()).expect("string write");
        if let Some(prop) = doc.get::<crate::facet::Clip>(r.from).and_then(|c| c.prop.constant()).and_then(|v| v.as_str()) {
            write!(out, " prop=\"{}\"", escape(prop)).expect("string write");
        }
        for (k, v) in &r.data {
            write!(out, " {k}=\"{}\"", escape(&v.to_string())).expect("string write");
        }
        out.push_str("/>\n");
    }
    for &k in shown {
        node(doc, reactive, by, q, k, level + 1, out);
    }
    writeln!(out, "{indent}</{}>", n.ty.name()).expect("string write");
}

fn write_open(out: &mut String, indent: &str, tag: &str, attrs: &[(String, String)]) {
    write!(out, "{indent}<{tag}").expect("string write");
    for (k, v) in attrs {
        if k == "elided" {
            out.push_str(" elided");
        } else {
            write!(out, " {k}=\"{}\"", escape(v)).expect("string write");
        }
    }
}

/// The model view (ECM §11): every live entity with its definition, its
/// arguments (value, binding, solver marker as in the tree view) and each
/// figure with the composition it is drawn in. Signals arrive with ports.
fn render_model(doc: Tree<'_>, reactive: &crate::graph::Reactive, by: &By, q: &ViewQuery) -> String {
    use crate::composition;
    let mut out = String::new();
    writeln!(out, "<model-view version=\"{}\">", doc.version().0).expect("string write");
    let entity = crate::registry::TypeId::lookup("entity").expect("registered");
    let name_of = |n: NodeId| {
        doc.get::<crate::facet::Name>(n).and_then(|c| c.text.constant()).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_owned)
    };
    // Authored instances; a nested component's inner ones are derived, shown
    // only when its instance is expanded.
    // A definition's own inner entities are library content, not the model.
    let in_definition = |mut n: NodeId| {
        while let Some(p) = doc.live(n).and_then(|x| x.parent) {
            if doc.live(p).is_some_and(|x| x.ty.name() == "definition") {
                return true;
            }
            n = p;
        }
        false
    };
    let model = crate::composition::model_root(doc);
    let in_model = |ty: crate::registry::TypeId| model.map(|m| doc.nodes_of_type_in(m, ty)).unwrap_or_default();
    for id in in_model(entity).into_iter().filter(|&e| doc.is_live(e) && !in_definition(e) && e.expanded_root().is_none_or(|r| q.expand.contains(&r))) {
        if q.scope.is_some_and(|s| s != id) {
            continue;
        }
        let mut attrs = leaf_attrs(doc, reactive, by, q, id);
        let def = doc.get::<crate::facet::Instance>(id).and_then(|i| i.def.constant()).and_then(|v| match v {
            crate::value::Value::Ref(d) => Some(*d),
            _ => None,
        });
        if let Some(d) = def.and_then(name_of) {
            attrs.push(("definition".into(), d));
        }
        let figures = composition::figures_of(doc, id);
        let ports: Vec<NodeId> = doc.children(id).iter().copied().filter(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port")).collect();
        if figures.is_empty() && ports.is_empty() {
            write_open(&mut out, "  ", "entity", &attrs);
            out.push_str("/>\n");
            continue;
        }
        write_open(&mut out, "  ", "entity", &attrs);
        out.push_str(">\n");
        // Ports with their live values (ECM §6.1): a one-way kind shows its
        // signal, a pair its across and through.
        for p in ports {
            let port = doc.get::<crate::facet::Port>(p);
            let text = |slot: Option<&crate::value::Slot>| slot.and_then(|s| s.constant()).and_then(|v| v.as_str()).unwrap_or("").to_owned();
            let kind = text(port.map(|c| &c.kind));
            let mut pa: Vec<(String, String)> = vec![("id".into(), p.to_string())];
            if let Some(n) = name_of(p) {
                pa.push(("name".into(), n));
            }
            pa.push(("kind".into(), kind.clone()));
            pa.push(("dir".into(), text(port.map(|c| &c.dir))));
            let read = |f: &str| f.parse::<crate::facet::LeafPath>().ok().and_then(|path| reactive.read(doc, crate::expr::Leaf { node: p, path })).map(|v| shown(&v));
            let pair = crate::port::kind(&kind).is_some_and(|k| k.flow == crate::port::Flow::Pair);
            for f in if pair { &["across", "through"][..] } else { &["signal"][..] } {
                if let Some(v) = read(&format!("port.{f}")) {
                    pa.push(((*f).into(), v));
                }
            }
            write_open(&mut out, "    ", "port", &pa);
            out.push_str("/>\n");
        }
        for f in figures {
            let ty = doc.live(f).map(|n| n.ty.name()).unwrap_or("?");
            let mut fa: Vec<(String, String)> = vec![("id".into(), f.to_string()), ("type".into(), ty.to_owned())];
            if let Some(n) = name_of(f) {
                fa.push(("name".into(), n));
            }
            if let Some(c) = composition::composition_of(doc, f) {
                fa.push(("in".into(), c.to_string()));
                if let Some(n) = name_of(c) {
                    fa.push(("composition".into(), n));
                }
            }
            write_open(&mut out, "    ", "figure", &fa);
            out.push_str("/>\n");
        }
        out.push_str("  </entity>\n");
    }
    // Connections, as `entity.port` names for both ends.
    let connection = crate::registry::TypeId::lookup("connection").expect("registered");
    let end_name = |p: NodeId| {
        let owner = doc.live(p).and_then(|n| n.parent);
        format!("{}.{}", owner.and_then(name_of).unwrap_or_else(|| owner.map(|o| o.to_string()).unwrap_or_default()), name_of(p).unwrap_or_else(|| p.to_string()))
    };
    for c in in_model(connection).into_iter().filter(|&c| doc.is_live(c)) {
        let Some((a, b)) = crate::port::ends(doc, c) else { continue };
        let mut ca: Vec<(String, String)> = vec![("id".into(), c.to_string()), ("a".into(), end_name(a)), ("b".into(), end_name(b))];
        if let Some(k) = doc.get::<crate::facet::Port>(a).and_then(|p| p.kind.constant()).and_then(|v| v.as_str()) {
            ca.push(("kind".into(), k.to_owned()));
        }
        write_open(&mut out, "  ", "connection", &ca);
        out.push_str("/>\n");
    }
    out.push_str("</model-view>\n");
    out
}

/// Significant digits a value read in a view keeps (AF-12): enough for a
/// position to a hundredth of a pixel at 1000 px, without float noise
/// (`91.23999999999998` is `91.24`). Views only: stored values are exact,
/// and writing a shown value back is fine.
const SHOWN_DIGITS: usize = 6;

fn round_sig(n: f64) -> f64 {
    if !n.is_finite() || n == 0.0 {
        return n;
    }
    format!("{:.*e}", SHOWN_DIGITS - 1, n).parse().unwrap_or(n)
}

/// A value as a view shows it: numbers and quantities rounded.
pub fn shown(v: &crate::value::Value) -> String {
    use crate::value::Value;
    match v {
        Value::Number(n) => Value::Number(round_sig(*n)).to_string(),
        Value::Vec2([x, y]) => Value::Vec2([round_sig(*x), round_sig(*y)]).to_string(),
        Value::Vec3([x, y, z]) => Value::Vec3([round_sig(*x), round_sig(*y), round_sig(*z)]).to_string(),
        Value::Quantity { si, dim } => Value::Quantity { si: round_sig(*si), dim: *dim }.to_string(),
        other => other.to_string(),
    }
}

/// A node's id, name and (unless skeleton) leaves: each as its current
/// value, plus `<attr>.bind` for a binding and `<attr>.by` for a solver
/// variable.
fn leaf_attrs(doc: Tree<'_>, reactive: &crate::graph::Reactive, by: &By, q: &ViewQuery, id: NodeId) -> Vec<(String, String)> {
    let fidelity = q.fidelity;
    let mut attrs: Vec<(String, String)> = vec![("id".into(), id.to_string())];

    let comps: Vec<&Facet> = doc.facets_of(id).collect();
    let ty = doc.live(id).map(|n| n.ty).expect("live");
    if let Some(name) = comps.iter().find(|c| c.kind() == FacetKind::Name) {
        if let Some(text) = name
            .get("text")
            .and_then(|s| s.constant())
            .and_then(|v| v.as_str())
            && !text.is_empty()
        {
            attrs.push(("name".into(), text.to_owned()));
        }
    }
    if fidelity != Fidelity::Skeleton {
        // Attribute names are bare field names unless two facets on this
        // node share one, in which case both get the full `kind.field` path.
        let mut seen: Vec<&str> = Vec::new();
        let mut dup: Vec<&str> = Vec::new();
        for c in &comps {
            for f in c.field_names() {
                if seen.contains(&f) {
                    dup.push(f);
                } else {
                    seen.push(f);
                }
            }
        }
        for c in &comps {
            if c.kind() == FacetKind::Name {
                continue;
            }
            for f in c.field_names() {
                // What a repeat or `when` publishes to each item (its element,
                // index, presence) is the template's to read, not authored;
                // on the group it reads as a value someone set (AF-29).
                if matches!((c.kind(), f), (FacetKind::Repeat, "item" | "index" | "presence" | "leaving") | (FacetKind::When, "presence" | "leaving")) {
                    continue;
                }
                let slot = c.get(f).expect("declared");
                // An expanded path's `d` is empty: its outlines are its
                // children. A packed one's shows as a summary (`Geometry`'s
                // `Display`); the anchors themselves are in the file form.
                if slot.constant().and_then(crate::value::Value::as_geometry).is_some_and(|g| g.is_empty()) {
                    continue;
                }
                // A bound slot shows its current value like any other, and
                // its binding as `<attr>.bind`, so a reader sees both what a
                // value is and why.
                let leaf = crate::expr::Leaf {
                    node: id,
                    path: crate::facet::LeafPath::new(c.kind(), f).expect("declared"),
                };
                if q.omit_defaults
                    && let Some(v) = slot.constant()
                    && !by.contains_key(&leaf)
                    && reactive.signal(leaf).is_none()
                    && c.kind().default_facet().get(f).and_then(|d| d.constant()).is_some_and(|d| d == v || matches!((d, v), (crate::value::Value::Number(a), crate::value::Value::Number(b)) if a.is_nan() && b.is_nan()))
                {
                    continue;
                }
                let value = reactive
                    .read(doc, leaf)
                    .map(|v| shown(&v))
                    .unwrap_or_else(|| "?".to_owned());
                // What an edit reads it as (`markup::leaf`), so a name read
                // back writes the same leaf: `size.w` beside a group's
                // `group_clip.w`, never a bare `w` that means another.
                let key = if c.kind().is_dynamic() {
                    if dup.contains(&f) { format!("{}.{f}", c.kind().name()) } else { f.to_owned() }
                } else {
                    crate::markup::attr_name(ty, c.kind(), f)
                };
                attrs.push((key.clone(), value));
                // A path's shape, checkable without a picture (AF-14): its
                // bounds and where each open contour starts and ends, in the
                // path's own space. Read only.
                if (c.kind(), f) == (FacetKind::PathShape, "d")
                    && let Some(g) = reactive.read(doc, leaf).as_ref().and_then(crate::value::Value::as_geometry).filter(|g| !g.is_empty())
                {
                    let b = g.bounds();
                    let n = |v: f64| shown(&crate::value::Value::Number(v));
                    attrs.push(("bounds".into(), format!("{} {} {} {}", n(b.x0), n(b.y0), n(b.x1), n(b.y1))));
                    // Dots have no endpoints. The tiny segments in their fallback
                    // path are a rasterization detail, never authored geometry.
                    let contours = if g.series().is_some_and(|s| s.is_cloud()) { &[][..] } else { g.contours() };
                    let open: Vec<String> = contours.iter().filter(|c| !c.draws_closed() && c.anchors.len() > 1).take(4).map(|c| {
                        let (a, z) = (c.anchors[0].at, c.anchors[c.anchors.len() - 1].at);
                        format!("{},{} {},{}", n(a.x), n(a.y), n(z.x), n(z.y))
                    }).collect();
                    if !open.is_empty() {
                        attrs.push(("ends".into(), open.join("; ")));
                    }
                }
                if let Some(e) = slot.expr() {
                    attrs.push((format!("{key}.bind"), e.to_string()));
                }
                // A solver variable: writing it directly makes it a driver
                // whose effect spreads through the cluster (CS §9.3).
                if let Some(cluster) = by.get(&leaf) {
                    attrs.push((format!("{key}.by"), cluster.to_string()));
                } else if reactive.signal(leaf).is_some_and(|s| s.producer == crate::graph::ProducerId::LAYOUT) {
                    // Placed by its group's layout (layout-and-tables.md
                    // §2.4): the value shown is the layout's, locked.
                    if let Some(group) = doc.live(id).and_then(|n| n.parent) {
                        attrs.push((format!("{key}.by"), group.to_string()));
                    }
                }
            }
        }
    }

    attrs
}

fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}
