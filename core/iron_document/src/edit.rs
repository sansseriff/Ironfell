//! The edit language (plans/specs/markup.md): one `<edit>` is one
//! transaction. Its elements are node markup (markup.rs), each a new node
//! and its children, and verbs on what exists:
//!
//! ```xml
//! <edit expect-version="7">
//!   <group in="#C" id="$g" name="readout" x="40" y="300">
//!     <text id="$t" content="{= fmt($v, 2)}"/>
//!     <place def="std:plot" id="$plot" x="0" y="40" w="300" h="200" ys="{= $self.xs * 2}" marks_x="{= $v}"/>
//!     <text x="{= $plot.transform2d.x}" y="250" content="{= fmt($plot.x_hi, 1)}"/>
//!   </group>
//!   <let in="#C" id="$v" name="v" value="0.5"/>
//!   <set id="#P" x="12" size.h="{= #O.slider.value * 200}"/>
//!   <add id="#N" stroke.width="2"/>
//!   <delete id="#3"/>
//!   <reparent id="#4" in="#1" first="true"/>
//!   <link from="$clip" to="#Q" rel="animates" offset="0.5"/>
//!   <unlink id="r1"/>
//!   <circuit sheet="circuit"><place part="resistor" x="200" y="100"/>…</circuit>
//!   <table in="#4" x="80" y="400" preset="light">a | b
//!   1 | 2</table>
//!   <context name="…">…</context>
//!   <import-svg in="#4" x="100" y="50"><svg …>…</svg></import-svg>
//!   <link-figures a="#l" b="#Q" keep="#v"/>
//!   <write narrative="#N" after="#B">markdown</write>   (after="all": in place of what it says; line="new": and its steps on another line)
//!   <rewrite block="#B">markdown</rewrite>
//! </edit>
//! ```
//!
//! A top-level node goes `in` a node that exists (or one this edit makes,
//! written earlier, or a composition by name; none: a root), after its
//! last child unless `after` or `first` says where. `id="$x"` names a new
//! node for the whole edit, `id="$p"` on a `<place>` or `<make-component>`
//! what it made. The nodes and the component verbs (wherever written) are
//! made first, so every other verb may name them; those then apply in the
//! order written, each seeing what came before it. Inside a node every
//! element is a node, except `<place>`, `<make-component>` and `<link>`;
//! at the top level `set`, `table` and `context` are verbs.
//!
//! A place's `$p.facet.field` is its picture's leaf and `$p.port` its
//! instance's port (`#use.port` for an instance the document has), so a
//! mark can sit on a plot: leaves that read a place are set once it exists.

use crate::compose::{self, Named};
use crate::document::{RelKind, Relation};
use crate::facet::LeafPath;
use crate::id::{NodeId, RelationId};
use crate::markup::{self, Names};
use crate::op::Op;
use crate::order::OrderKey;
use crate::parts::El;
use crate::registry::TypeId;
use crate::value::{Slot, Value, ValueKind};
use crate::{Actor, StoreCore, TransactionInput};
use serde::Serialize;
use std::collections::BTreeMap;

#[path = "math_edit.rs"]
mod math_edit;
pub use math_edit::{MathPath, valid_key as valid_math_part_key};

/// The verbs; any other top-level element is a node.
pub const VERBS: &[&str] = &[
    "set", "add", "delete", "reparent", "link", "unlink", "place", "make-component", "set-override", "fork-component", "set-token", "circuit", "table", "context", "import-svg", math_edit::VERB, "link-figures", "write", "rewrite", "wrap", "promote",
];

/// The verbs that only write ops, which may be planned together.
const PLAIN: &[&str] = &["set", "add", "delete", "reparent", "link", "unlink"];

/// An edit, planned: its ops as one transaction, and how to talk about
/// them in the edit's own terms.
#[derive(Debug, Serialize)]
pub struct Plan {
    pub ops: Vec<Op>,
    /// Each `$name` the edit gave, and the node it named.
    pub aliases: BTreeMap<String, NodeId>,
    /// For each op, the verb (top-level element, from 0) that wrote it.
    pub op_verb: Vec<usize>,
    /// Each verb, briefly: `create $sinv`, `set #P`.
    pub verbs: Vec<String>,
    /// Lines for the `<applied>` answer: what was created, placed, built.
    pub summary: Vec<String>,
    /// The steps that a text spoke of and has no words for now. They still happen.
    pub silent: Vec<NodeId>,
    pub expect_version: u64,
    pub exact: bool,
}

/// What went wrong, at a verb (`op`, counting the edit's elements from 0).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VerbError {
    pub op: Option<usize>,
    pub kind: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verb: Option<String>,
}

#[derive(Debug)]
pub enum Failure {
    Errors(Vec<VerbError>),
    /// An answer already in markup: `<link-figures>` asking which entity to keep.
    Markup(String),
}

impl Failure {
    /// One line, for callers that only report it.
    pub fn message(&self) -> String {
        match self {
            Failure::Errors(es) => es.iter().map(|e| match e.op {
                Some(op) => format!("op {op} ({}): {}", e.verb.as_deref().unwrap_or("?"), e.message),
                None => e.message.clone(),
            }).collect::<Vec<_>>().join("; "),
            Failure::Markup(m) => m.clone(),
        }
    }
}

/// SVG text to a fragment and what it could not carry (iron_svg, which
/// this crate does not depend on).
pub type SvgImport<'a> = &'a dyn Fn(&str) -> Result<(crate::copy::Fragment, Vec<String>), String>;
pub type MathImport<'a> = &'a dyn Fn(usize, &str, &str, f64) -> Result<Vec<MathPath>, String>;

/// TeX attributes, as decoded by the same reader that will plan the edit.
pub fn math_sources(doc: crate::Tree<'_>, xml: &str) -> Vec<(usize, String, String)> {
    let Ok(els) = crate::parts::elements(xml) else { return Vec::new() };
    let [root] = els.as_slice() else { return Vec::new() };
    if root.name != "edit" { return Vec::new() }
    root.children.iter().enumerate()
        .filter(|(_, el)| el.name == math_edit::VERB)
        .filter_map(|(i, el)| {
            let existing = el.attr("id").and_then(|id| id.parse().ok());
            let (source, font) = math_edit::source_and_font(doc, el, existing).ok()?;
            Some((i, source.to_owned(), font.to_owned()))
        })
        .collect()
}

/// Plan `xml` (one `<edit>`) against `store`: nothing is applied.
pub fn plan(store: &StoreCore, xml: &str, svg: Option<SvgImport>) -> Result<Plan, Failure> {
    plan_with_math(store, xml, svg, None)
}

pub fn plan_with_math(store: &StoreCore, xml: &str, svg: Option<SvgImport>, math: Option<MathImport>) -> Result<Plan, Failure> {
    let parse = |m: String| Failure::Errors(vec![VerbError { op: None, kind: "parse".into(), message: m, verb: None }]);
    let els = crate::parts::elements(xml).map_err(|e| parse(format!("not well-formed: {e}")))?;
    let root = match els.as_slice() {
        [r] if r.name == "edit" => r,
        _ => return Err(parse("expected one <edit> element".into())),
    };
    let expect_version = root.attr("expect-version").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    let exact = root.attr("exact").is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "yes" | "1"));
    if !root.text.trim().is_empty() {
        return Err(parse(format!("text inside <edit> is not read ({:?}); write prose outside the <edit>", root.text.trim().chars().take(40).collect::<String>())));
    }
    plan_elements(store, &root.children, expect_version, exact, svg, math, &BTreeMap::new())
}

/// Plan typed intents (bitter-lesson `BL-10`, the agent SDK's `tx_apply`):
/// a JSON list, each `{op, …}`, lowered to the elements an `<edit>` holds
/// and planned by the same planner, with no markup read or written.
///
/// - `{op: "create", type, in, id?, after?, first?, props, children?}`;
///   a child is `{type, id?, props, children?}`.
/// - `{op: "set" | "add", id, props}`, `{op: "delete", id}`,
///   `{op: "reparent", id, in, after?, first?}`.
/// - `{op: "place", def, in, id?, props}`; `{op: "link", from, to, rel?, props?}`.
///
/// A prop is a number, text, a bool, a list (joined with commas),
/// `{bind: formula}`, or `{record: {...}}` (constant record on `set`/`add`);
/// `$name` refers to a node an earlier intent made.
///
/// `{op: "editModel", id, old, new}` splices a code model's literal source
/// (one unique match, applied in order). `{op: "sourceRev", id, rev}` is a
/// guard and writes nothing: the batch is refused unless the model's source,
/// as the document holds it before this transaction, still has revision `rev`
/// ([`source_rev`]), so an edit planned from an earlier read can't land on a
/// source a person or another script changed since.
pub fn plan_intents(store: &StoreCore, intents: &serde_json::Value) -> Result<Plan, Failure> {
    let parse = |m: String| Failure::Errors(vec![VerbError { op: None, kind: "parse".into(), message: m, verb: None }]);
    let list = intents.as_array().ok_or_else(|| parse("intents must be a list".into()))?;
    let taken = existing_names(store, list);
    if !taken.is_empty() {
        return Err(Failure::Errors(taken));
    }
    let mut sources = crate::tables::HashMap::default();
    let mut consts = BTreeMap::new();
    let literal_source = |node: NodeId| store.tree().get::<crate::facet::Query>(node)
        .filter(|query| query.model.constant().and_then(|value| value.as_str()).is_some_and(|m| m == "code:js" || m == crate::query::FEED))
        .and_then(|query| query.source.constant()?.as_str().map(str::to_owned));
    // Guards write no element; `kept[i]` is the intent each element came from, for errors.
    let mut kept = Vec::new();
    let els = list.iter().enumerate().filter_map(|(index, item)| {
        let error = |message: String| Failure::Errors(vec![VerbError { op: Some(index), kind: "parse".into(), message, verb: None }]);
        if item["op"] == "sourceRev" {
            let (Some(id), Some(rev)) = (item["id"].as_str(), item["rev"].as_str()) else {
                return Some(Err(error("sourceRev needs string id and rev".into())));
            };
            let now = id.parse::<NodeId>().ok().and_then(literal_source).map(|s| source_rev(&s));
            return match now {
                None => Some(Err(error(format!("{id}: expected a code model or feed with literal source")))),
                Some(now) if now != rev => Some(Err(Failure::Errors(vec![VerbError {
                    op: Some(index), kind: "stale".into(), verb: None,
                    message: format!("{id}: source changed since it was read (rev {rev}, now {now}); reread it and rebuild the edit"),
                }]))),
                Some(_) => None,
            };
        }
        // Record constants are looked up by element index, after dropping guards.
        let verb = kept.len();
        kept.push(index);
        Some((|| {
        if item["op"] != "editModel" {
            return intent(item, true, verb, &mut consts).map_err(error);
        }
        let field = |name: &str| item[name].as_str().ok_or_else(|| error(format!("editModel needs string {name}")));
        let id = field("id")?;
        let node: NodeId = id.parse().map_err(|_| error("editModel needs an existing model id".into()))?;
        if list.iter().any(|other| other["id"] == id && matches!(other["op"].as_str(), Some("set" | "add")) &&
            ["source", "query.source"].iter().any(|key| !other["props"][*key].is_null())) {
            return Err(error(format!("{id}: cannot mix editModel and source replacement")));
        }
        let original = literal_source(node).ok_or_else(|| error(format!("{id}: expected a code model or feed with literal source")))?;
        let source = sources.entry(node).or_insert(original);
        let old = field("old")?;
        let new = field("new")?;
        let Some(start) = source.find(old).filter(|_| !old.is_empty() && old != new) else {
            return Err(error(format!("{id}: expected a nonempty, changed source match; reread the model")));
        };
        if source[start..].chars().next().is_some_and(|first| source[start + first.len_utf8()..].contains(old)) {
            return Err(error(format!("{id}: ambiguous source match; include more context")));
        }
        source.replace_range(start..start + old.len(), new);
        intent(&serde_json::json!({"op":"set", "id":id, "props":{"source":source}}), true, verb, &mut consts).map_err(error)
        })())
    }).collect::<Result<Vec<_>, _>>()?;
    // Name errors and ops by the intent, not the element, when a guard was dropped.
    let at = |verb: usize| kept.get(verb).copied().unwrap_or(verb);
    match plan_elements(store, &els, 0, false, None, None, &consts) {
        Ok(mut plan) => {
            for verb in &mut plan.op_verb {
                *verb = at(*verb);
            }
            Ok(plan)
        }
        Err(Failure::Errors(mut errors)) => {
            for e in &mut errors {
                e.op = e.op.map(at);
            }
            Err(Failure::Errors(errors))
        }
        Err(other) => Err(other),
    }
}

/// A code model source's revision, as `iron.source` reports it and the
/// `sourceRev` guard checks: its UTF-8 length in base 36, then its 32-bit
/// FNV-1a hash in hex (`src-ui/model/source-workspace.ts` computes the same).
pub fn source_rev(source: &str) -> String {
    let hash = source.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    let mut len = source.len();
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit((len % 36) as u32, 36).unwrap());
        len /= 36;
        if len == 0 {
            break;
        }
    }
    format!("{}-{hash:08x}", digits.iter().rev().collect::<String>())
}

/// Creation is write-once (bitter-lesson `BL-13`): a `create` or `place`
/// naming a node its parent already has (same name and type; for a place,
/// the same component) is refused, with the node's id. Re-running an old
/// script would otherwise make copies, or, if it updated them, silently undo
/// what the person changed since. Edits read the node and patch it.
fn existing_names(store: &StoreCore, list: &[serde_json::Value]) -> Vec<VerbError> {
    use serde_json::Value as J;
    let doc = store.tree();
    let name_of = |n: NodeId| doc.get::<crate::facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str().map(str::to_owned));
    let mut errors = Vec::new();
    for (i, it) in list.iter().enumerate() {
        let text = |k: &str| it.get(k).and_then(J::as_str);
        let Some(name) = it.get("props").and_then(|p| p.get("name")).and_then(J::as_str) else { continue };
        let parent: Option<NodeId> = match text("in") {
            Some(p) if p.starts_with('#') => match p.parse().ok().filter(|&n| doc.live(n).is_some()) {
                Some(n) => Some(n),
                None => continue,
            },
            Some(_) => continue, // made in this transaction: nothing there yet
            None => None,
        };
        let siblings: Vec<NodeId> = match parent {
            Some(p) => doc.authored_children(p).to_vec(),
            None => doc.roots().to_vec(),
        };
        let same = |c: NodeId| match text("op") {
            Some("create") => doc.ty_of(c).is_some_and(|t| Some(t.name()) == text("type")),
            Some("place") => doc.ty_of(c).is_some_and(|t| t.name() == "use") && {
                let got = crate::agent_api::instance_of(doc, c);
                let want = text("def");
                got.as_deref() == want || got.and_then(|g| g.parse::<NodeId>().ok()).and_then(name_of).as_deref() == want
            },
            _ => false,
        };
        if let Some(&found) = siblings.iter().find(|&&c| !c.is_expanded() && name_of(c).as_deref() == Some(name) && same(c)) {
            let what = text("def").or(text("type")).unwrap_or("node");
            let place = parent.map_or("at the top level".to_owned(), |p| format!("in {p}"));
            errors.push(VerbError {
                op: Some(i),
                kind: "exists".into(),
                message: format!("{found} ({what} {name:?}) already exists {place}; creation never updates, so a rerun can't undo the person's edits. Read it (iron.get) and patch it (set, setCodeModel, delete), or give a new name"),
                verb: None,
            });
        }
    }
    errors
}

/// One intent as the element `<edit>` would hold.
pub(crate) fn intent(v: &serde_json::Value, top: bool, verb: usize, consts: &mut BTreeMap<(usize, String), Value>) -> Result<El, String> {
    use serde_json::Value as J;
    let o = v.as_object().ok_or("an intent is an object")?;
    let text = |k: &str| o.get(k).and_then(J::as_str);
    let op = if top { text("op").ok_or("an intent needs op")? } else { "create" };
    let (name, keys): (String, &[&str]) = match op {
        "create" => (text("type").ok_or("create needs type")?.to_owned(), &["in", "id", "after", "first"]),
        "set" | "add" | "delete" => (op.to_owned(), &["id"]),
        "reparent" => (op.to_owned(), &["id", "in", "after", "first"]),
        "place" => (op.to_owned(), &["def", "in", "id"]),
        "link" => (op.to_owned(), &["from", "to", "rel"]),
        "override" => ("set-override".to_owned(), &["of", "part"]),
        "fork" => ("fork-component".to_owned(), &["of", "name", "id"]),
        "context" => {
            // JS supplies ordered declarations. Only the document codec owns markup.
            let name = text("name").filter(|n| !n.trim().is_empty()).ok_or("context needs name")?;
            let mut attrs = vec![("name".to_owned(), name.to_owned())];
            for k in ["for", "extends"] {
                if let Some(value) = o.get(k) {
                    let v = value.as_str().ok_or_else(|| format!("{k} must be a string"))?;
                    if k == "extends" && (crate::contexts::Library::builtin().get(v).is_none() || name == v) {
                        return Err(format!("extends must name another built-in context, got {v}"));
                    }
                    attrs.push((k.to_owned(), v.to_owned()));
                }
            }
            let mut inner = String::new();
            for rule in o.get("rules").and_then(J::as_array).ok_or("context needs rules")? {
                let fields = rule.as_object().ok_or("expected a context rule")?;
                if !fields.get("match").and_then(J::as_str).is_some_and(|s| !s.trim().is_empty()) { return Err("rule needs match".into()); }
                inner.push_str("<rule");
                for (k, v) in fields {
                    if k != "match" && crate::contexts::Field::lookup(k).is_none() { return Err(format!("unknown context field {k}")); }
                    if !v.is_string() && !v.is_number() { return Err(format!("expected string or number for {k}")); }
                    inner += &format!(" {k}=\"{}\"", escape(&prop(v)?).replace('"',"&quot;"));
                }
                inner.push_str("/>");
            }
            return Ok(El { name: op.to_owned(), attrs, inner, ..El::default() });
        }
        "narrate" => {
            let (to, body) = text("narrative").zip(text("text")).ok_or("narrate needs narrative and text")?;
            let was = text("was").map(|w| ("was".to_owned(), w.to_owned()));
            return Ok(El { name: "write".into(), attrs: [("narrative".into(), to.to_owned()), ("after".into(), "all".into())].into_iter().chain(was).collect(), text: body.to_owned(), closed: true, ..El::default() });
        }
        "token" => ("set-token".to_owned(), &["name", "light", "dark"]),
        other => return Err(format!("unknown op {other:?}; ops: create, set, add, delete, reparent, place, link, override, fork, token, context, narrate")),
    };
    let mut attrs = Vec::new();
    for k in keys {
        if let Some(v) = o.get(*k).filter(|v| !v.is_null()) {
            attrs.push(((*k).to_owned(), prop(v).map_err(|e| format!("{k}: {e}"))?));
        }
    }
    if let Some(props) = o.get("props").and_then(J::as_object) {
        for (k, v) in props.iter().filter(|(_, v)| !v.is_null()) {
            if let Some(rec) = v.as_object().filter(|m| m.len() == 1).and_then(|m| m.get("record")) {
                if !top || !matches!(op, "set" | "add") { return Err(format!("{k}: constant record props are supported on set/add only")); }
                if matches!(k.as_str(), "id" | "type" | "path" | "bind") || k.ends_with(".bind") { return Err(format!("{k}: cannot be a constant record")); }
                if props.get(&format!("{k}.bind")).is_some_and(|x| !x.is_null()) { return Err(format!("{k} and {k}.bind name one leaf; give it once")); }
                if props.get("path").is_some_and(|x| !x.is_null()) { return Err(format!("{k}: cannot combine path with a constant record prop")); }
                consts.insert((verb, k.clone()), record_value(rec, 0).map_err(|e| format!("{k}: {e}"))?);
                attrs.push((k.clone(), String::new()));
            } else {
                attrs.push((k.clone(), prop(v).map_err(|e| format!("{k}: {e}"))?));
            }
        }
    }
    let children = match o.get("children") {
        Some(J::Array(cs)) if op == "create" => cs.iter().map(|c| intent(c, false, verb, consts)).collect::<Result<_, _>>()?,
        Some(_) => return Err("children is a list, on create only".into()),
        None => Vec::new(),
    };
    Ok(El { name, attrs, children, closed: true, ..El::default() })
}

/// A prop's value as the planner reads it.
fn prop(v: &serde_json::Value) -> Result<String, String> {
    use serde_json::Value as J;
    Ok(match v {
        J::String(s) => s.clone(),
        J::Number(n) => n.as_f64().filter(|x| x.is_finite()).map(|x| x.to_string()).ok_or("not a finite number")?,
        J::Bool(b) => b.to_string(),
        J::Array(xs) => xs.iter().map(prop).collect::<Result<Vec<_>, _>>()?.join(","),
        J::Object(m) => match m.get("bind").and_then(J::as_str) {
            Some(f) if m.len() == 1 => format!("{{= {f}}}"),
            _ => return Err("an object prop is {bind: formula} or {record: {...}}".into()),
        },
        J::Null => String::new(),
    })
}

fn record_value(v: &serde_json::Value, depth: usize) -> Result<Value, String> {
    if depth > 8 { return Err("record nesting too deep".into()); }
    let fields = v.as_object().ok_or("record must be an object")?;
    if fields.len() > u16::MAX as usize { return Err("record has too many fields".into()); }
    let mut pairs = Vec::with_capacity(fields.len());
    for (k, x) in fields {
        if k.is_empty() || k.len() > 1024 || k.chars().any(char::is_control) || matches!(k.as_str(), "__proto__" | "prototype" | "constructor") { return Err(format!("invalid record key {k:?}")); }
        pairs.push((k.as_str(), const_value(x, depth + 1)?));
    }
    Ok(Value::record("record", pairs))
}

fn const_value(v: &serde_json::Value, depth: usize) -> Result<Value, String> {
    use serde_json::Value as J;
    match v {
        J::Number(n) => n.as_f64().filter(|x| x.is_finite()).map(|x| Value::Number(if x == 0.0 { 0.0 } else { x })).ok_or_else(|| "record numbers must be finite".into()),
        J::Bool(b) => Ok(Value::Bool(*b)),
        J::String(s) => Ok(Value::Str(s.clone())),
        J::Object(_) => record_value(v, depth),
        J::Array(xs) if depth <= 8 => {
            let items = xs.iter().map(|x| const_value(x, depth + 1)).collect::<Result<Vec<_>, _>>()?;
            Ok(if !items.is_empty() && items.iter().all(|x| matches!(x, Value::Number(_))) {
                Value::series(items.into_iter().map(|x| x.as_f64().expect("number")).collect::<Vec<_>>(), crate::units::Dim::NONE)
            } else { Value::list(items) })
        }
        J::Array(_) => Err("record nesting too deep".into()),
        J::Null => Err("record values cannot be null".into()),
    }
}

/// Plan an edit's top-level elements, however they were read.
fn plan_elements(store: &StoreCore, children: &[El], expect_version: u64, exact: bool, svg: Option<SvgImport>, math: Option<MathImport>, consts: &BTreeMap<(usize, String), Value>) -> Result<Plan, Failure> {
    let parse = |m: String| Failure::Errors(vec![VerbError { op: None, kind: "parse".into(), message: m, verb: None }]);
    // `$__…` is the planner's own (an unnamed place or node it must name).
    fn own_names(els: &[El]) -> Option<String> {
        els.iter().find_map(|e| e.attr("id").filter(|v| v.starts_with("$__") || *v == "$self").map(str::to_owned).or_else(|| own_names(&e.children)))
    }
    if let Some(v) = own_names(children) {
        return Err(parse(format!("id=\"{v}\": $self and names starting with two _ are the planner's own")));
    }
    let verbs: Vec<String> = children.iter().map(describe).collect();
    let mut p = Planner { store, svg, math, verbs: &verbs, consts, scratch: store.scratch(), ops: Vec::new(), op_verb: Vec::new(), summary: Vec::new(), silent: Vec::new(), nodes: BTreeMap::new(), places: BTreeMap::new(), pending: Vec::new() };
    for (i, el) in children.iter().enumerate() {
        if !VERBS.contains(&el.name.as_str()) && TypeId::lookup(&el.name).is_none() {
            return Err(Failure::Errors(vec![p.error(i, "parse", format!("<{}> is not a verb or a node type; verbs: {}", el.name, VERBS.join(", ")))]));
        }
    }
    let links = p.build(children).map_err(Failure::Errors)?;
    // A plain verb's mistake is collected and planning goes on, so the
    // answer lists every one; a verb that reads the document stops it.
    let mut errors: Vec<VerbError> = Vec::new();
    let run = |p: &mut Planner, i: usize, el: &El, errors: &mut Vec<VerbError>| -> Result<(), Failure> {
        match p.verb(i, el) {
            Err(Failure::Errors(es)) if PLAIN.contains(&el.name.as_str()) => {
                errors.extend(es);
                Ok(())
            }
            Err(Failure::Errors(es)) => {
                errors.extend(es);
                Err(Failure::Errors(std::mem::take(errors)))
            }
            other => other,
        }
    };
    for (i, el) in children.iter().enumerate() {
        if TypeId::lookup(&el.name).is_some() && !VERBS.contains(&el.name.as_str()) {
            for link in links.iter().filter(|(v, _)| *v == i) {
                run(&mut p, i, &link.1, &mut errors)?;
            }
        } else if !matches!(el.name.as_str(), "place" | "make-component") {
            run(&mut p, i, el, &mut errors)?;
        }
    }
    if let Err(es) = p.flush() {
        errors.extend(es);
    }
    if !errors.is_empty() {
        return Err(Failure::Errors(errors));
    }
    let mut aliases = BTreeMap::new();
    for (name, (id, _)) in &p.nodes {
        if !name.starts_with("__") {
            aliases.insert(format!("${name}"), *id);
        }
    }
    for (name, placed) in &p.places {
        if !name.starts_with("__") {
            aliases.insert(format!("${name}"), placed.picture);
        }
    }
    let mut summary: Vec<String> = aliases.iter().map(|(a, id)| format!("  <created alias=\"{a}\" id=\"{id}\"/>")).collect();
    summary.extend(p.summary);
    let silent = p.silent;
    Ok(Plan { ops: p.ops, aliases, op_verb: p.op_verb, verbs, summary, silent, expect_version, exact })
}

/// [`plan`] as a transaction, for callers that apply an edit as the system
/// (the demo's gallery): its errors as one message.
pub fn transaction(store: &StoreCore, xml: &str, label: &str, actor: Actor) -> Result<(TransactionInput, Plan), String> {
    let plan = plan(store, xml, None).map_err(|f| f.message())?;
    Ok((TransactionInput { label: label.into(), actor, ts: 0, idempotency_key: None, ops: plan.ops.clone(), exact: plan.exact }, plan))
}

/// A verb in the edit's own terms, for errors: what it names, or what it
/// makes and where.
fn describe(el: &El) -> String {
    let a = |k: &str| el.attr(k).unwrap_or("");
    match el.name.as_str() {
        "link" => format!("link {} {} {}", a("from"), el.attr("rel").unwrap_or("references"), a("to")),
        "place" | "make-component" => match el.attr("id") {
            Some(id) => format!("{} {id}", el.name),
            None => el.name.clone(),
        },
        n if VERBS.contains(&n) => {
            let what = ["id", "block", "narrative", "sheet", "name", "in", "a"].iter().find_map(|k| el.attr(k)).unwrap_or("");
            format!("{n} {what}").trim().to_owned()
        }
        n => match el.attr("id") {
            Some(id) => format!("create {id}"),
            None => format!("create {n}{}", el.attr("in").map(|p| format!(" in {p}")).unwrap_or_default()),
        },
    }
}

struct Planner<'a, 'v> {
    store: &'a StoreCore,
    svg: Option<SvgImport<'a>>,
    math: Option<MathImport<'a>>,
    verbs: &'v [String],
    consts: &'a BTreeMap<(usize, String), Value>,
    /// The document with every op so far applied: what each verb reads.
    scratch: StoreCore,
    ops: Vec<Op>,
    op_verb: Vec<usize>,
    summary: Vec<String>,
    silent: Vec<NodeId>,
    nodes: BTreeMap<String, (NodeId, TypeId)>,
    places: BTreeMap<String, Named>,
    /// Ops of plain verbs (set, add, delete, reparent, link, unlink) not yet
    /// applied to the scratch document, with their verbs: the store checks a
    /// transaction whole (a connection's two links), so they apply together,
    /// before the next verb that reads the document, and at the end.
    pending: Vec<(Op, usize)>,
}

/// A component verb lifted out of a node (or written at the top level):
/// the verb it belongs to, the local name of the node it sits in.
struct Lifted {
    verb: usize,
    owner: Option<String>,
    el: El,
}

impl Planner<'_, '_> {
    fn error(&self, verb: usize, kind: &str, message: String) -> VerbError {
        // An id that names nothing reads as the store says it, wherever the
        // message names it (`in="#P": no node #P`).
        let kind = if message.contains("no node #") || message.contains("is not a live node") { "unknown_node" } else { kind };
        // A node this edit deleted: the version the store names is the plan's own.
        let message = match message.split_once(" was deleted at version ") {
            Some((id, v)) if v.trim().parse::<u64>().is_ok_and(|v| v > self.store.authored().version().0) => format!("{id} was deleted earlier in this edit"),
            _ => message,
        };
        VerbError { op: Some(verb), kind: kind.into(), message: self.named(&message), verb: self.verbs.get(verb).cloned() }
    }

    /// `message` with each id this edit minted written as the name it gave.
    fn named(&self, message: &str) -> String {
        let mut by_id: BTreeMap<NodeId, String> = self.nodes.iter().filter(|(k, _)| !k.starts_with("__")).map(|(k, (id, _))| (*id, format!("${k}"))).collect();
        by_id.extend(self.places.iter().filter(|(k, _)| !k.starts_with("__")).map(|(k, p)| (p.picture, format!("${k}"))));
        let mut out = String::with_capacity(message.len());
        let mut rest = message;
        while let Some(i) = rest.find('#') {
            out.push_str(&rest[..i]);
            let tail = &rest[i..];
            let end = 1 + tail[1..].find(|c: char| !(c.is_alphanumeric() || c == '/' || c == '~')).unwrap_or(tail.len() - 1);
            match tail[..end].parse::<NodeId>().ok().and_then(|id| by_id.get(&id)) {
                Some(name) => out.push_str(name),
                None => out.push_str(&tail[..end]),
            }
            rest = &tail[end..];
        }
        out.push_str(rest);
        out
    }

    fn names(&self) -> Names<'_> {
        Names { nodes: self.nodes.clone(), places: self.places.clone(), doc: Some(self.scratch.tree()) }
    }

    /// Apply `ops`, written by verb `verb`, to the scratch document and
    /// keep them.
    fn push(&mut self, verb: usize, ops: Vec<Op>) -> Result<(), Vec<VerbError>> {
        if ops.is_empty() {
            return Ok(());
        }
        let tx = TransactionInput { label: "plan".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: ops.clone(), exact: false };
        self.scratch.apply(tx).map_err(|es| es.iter().map(|e| self.error(verb, &kind_name(e), e.message.clone())).collect::<Vec<_>>())?;
        self.op_verb.extend(std::iter::repeat_n(verb, ops.len()));
        self.ops.extend(ops);
        Ok(())
    }

    /// A node as written: `#id`, or a `$name` this edit gave (a place's
    /// is its picture).
    fn node(&self, raw: &str) -> Result<NodeId, String> {
        let raw = raw.trim();
        if let Some(name) = raw.strip_prefix('$') {
            // `$laser.out`: the port `out` of the entity `$laser` placed, so
            // an edit wires what it places without knowing port ids.
            if let Some((placed, port)) = name.split_once('.')
                && let Some(entity) = self.places.get(placed).and_then(|p| p.entity)
            {
                let doc = self.scratch.tree();
                let named = |c: NodeId| doc.get::<crate::facet::Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).is_some_and(|n| n == port);
                return doc.children(entity).iter().copied().find(|&c| doc.live(c).is_some_and(|n| n.ty.name() == "port") && named(c)).ok_or_else(|| {
                    let ports: Vec<String> = doc.children(entity).iter().filter_map(|&c| doc.get::<crate::facet::Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str().map(str::to_owned))).collect();
                    format!("{raw}: ${placed} has no port {port:?} ({})", ports.join(", "))
                });
            }
            return self.nodes.get(name).map(|(id, _)| *id).or_else(|| self.places.get(name).map(|p| p.picture)).ok_or_else(|| format!("{raw} names no node made in this edit"));
        }
        let id: NodeId = raw.parse().map_err(|_| format!("{raw:?} is not a node id (#…) or a $name"))?;
        self.scratch.tree().live(id).map(|_| id).ok_or_else(|| format!("no node {raw}"))
    }

    /// Order keys for `count` new children of `parent`: after its last
    /// child, first (`first`), or right after `after`; among what exists
    /// and `planned` (children this edit has put there, not yet applied),
    /// where a node in `planned` or `gone` (moved away by a verb not yet
    /// applied) no longer sits where the document has it.
    fn keys(&self, parent: Option<NodeId>, after: Option<&str>, first: bool, count: usize, planned: &[(NodeId, OrderKey)], gone: &[NodeId]) -> Result<Vec<OrderKey>, String> {
        let doc = self.scratch.tree();
        let siblings: Vec<NodeId> = match parent {
            Some(p) if doc.live(p).is_some() => doc.authored_children(p).to_vec(),
            Some(_) => Vec::new(),
            None => doc.roots().to_vec(),
        };
        let moved = |c: &NodeId| gone.contains(c) || planned.iter().any(|(p, _)| p == c);
        let mut keys: Vec<(NodeId, OrderKey)> = siblings.iter().filter(|c| !c.is_expanded() && !moved(c)).filter_map(|&c| doc.live(c).map(|n| (c, n.order.clone()))).collect();
        keys.extend(planned.iter().cloned());
        keys.sort_by(|a, b| a.1.cmp(&b.1));
        let (mut lo, hi) = if first {
            (None, keys.first().map(|k| k.1.clone()))
        } else if let Some(a) = after {
            let a = self.node(a)?;
            let at = keys.iter().position(|k| k.0 == a).ok_or_else(|| format!("{a} is not a child of {}", parent.map_or("the document".to_owned(), |p| p.to_string())))?;
            (Some(keys[at].1.clone()), keys.get(at + 1).map(|k| k.1.clone()))
        } else {
            (keys.last().map(|k| k.1.clone()), None)
        };
        let mut out = Vec::new();
        for _ in 0..count {
            let k = OrderKey::between(lo.as_ref(), hi.as_ref()).map_err(|e| format!("{e:?}"))?;
            lo = Some(k.clone());
            out.push(k);
        }
        Ok(out)
    }

    /// `ids` (children of `parent`) one after another in that order, where
    /// the first of them sits: between the siblings around it, so none of
    /// them moves and no two share a key.
    fn restack(&self, parent: NodeId, ids: &[NodeId]) -> Result<Vec<Op>, String> {
        let doc = self.scratch.tree();
        let keys: Vec<OrderKey> = ids.iter().filter_map(|&id| doc.live(id)).map(|n| n.order.clone()).collect();
        let Some(start) = keys.iter().min().cloned() else { return Ok(Vec::new()) };
        let others: Vec<OrderKey> = doc.authored_children(parent).iter().filter(|c| !ids.contains(c)).filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).collect();
        let mut lo = others.iter().filter(|k| **k < start).max().cloned();
        let hi = others.iter().filter(|k| **k > start).min().cloned();
        let mut ops = Vec::new();
        for &id in ids {
            let key = OrderKey::between(lo.as_ref(), hi.as_ref()).map_err(|e| format!("{e:?}"))?;
            ops.push(Op::Reparent { id, parent: Some(parent), order: key.clone() });
            lo = Some(key);
        }
        Ok(ops)
    }

    /// The nodes and component verbs, as markup builds them: every node,
    /// then the places, then the leaves that read a place. Returns the
    /// `<link>`s found inside nodes, each with its verb.
    fn build(&mut self, children: &[El]) -> Result<Vec<(usize, El)>, Vec<VerbError>> {
        let one = |p: &Self, verb: usize, m: String| vec![p.error(verb, "parse", m)];
        // The component verbs' names: an unnamed one is named here.
        let mut trees: Vec<(usize, El)> = Vec::new();
        let mut top: Vec<Lifted> = Vec::new();
        let mut place_count = 0;
        let mut place_names: Vec<String> = Vec::new();
        fn name_places(el: &mut El, count: &mut usize, names: &mut Vec<String>) -> Result<(), String> {
            if matches!(el.name.as_str(), "place" | "make-component") {
                match el.attr("id") {
                    Some(v) => {
                        let local = v.strip_prefix('$').filter(|l| !l.is_empty() && !l.starts_with("__") && l.chars().all(|c| c.is_alphanumeric() || c == '_')).ok_or_else(|| format!("<{} id=\"{v}\">: a name is a $ then letters, digits or _ (not two _ first)", el.name))?;
                        if names.iter().any(|n| n == local) {
                            return Err(format!("id=\"{v}\" names two places"));
                        }
                        names.push(local.to_owned());
                    }
                    None => el.attrs.push(("id".into(), format!("$__place_{count}"))),
                }
                *count += 1;
                return Ok(());
            }
            for c in el.children.iter_mut() {
                name_places(c, count, names)?;
            }
            Ok(())
        }
        for (i, el) in children.iter().enumerate() {
            let is_node = TypeId::lookup(&el.name).is_some() && !VERBS.contains(&el.name.as_str());
            if !is_node && !matches!(el.name.as_str(), "place" | "make-component") {
                continue;
            }
            let mut el = el.clone();
            name_places(&mut el, &mut place_count, &mut place_names).map_err(|e| one(self, i, e))?;
            if is_node {
                trees.push((i, el));
            } else {
                top.push(Lifted { verb: i, owner: None, el });
            }
        }

        // Lift the component verbs and links out of the nodes, each with
        // the node it sits in (one is named if it has no name), and set
        // aside the leaves that read a place: they are written after it.
        struct Lift<'p> {
            places: Vec<Lifted>,
            links: Vec<(usize, El)>,
            deferred: Vec<(usize, String, String, String)>,
            sequences: Vec<(usize, Option<String>, Vec<Sibling>)>,
            synthetic: usize,
            place_names: &'p [String],
        }
        enum Sibling {
            Node(String),
            Place(String),
        }
        /// A leaf written after the places: a binding that reads one.
        fn defers_to_place(k: &str, v: &str, places: &[String]) -> bool {
            !matches!(k, "id" | "in" | "after" | "first") && (k.ends_with(".bind") || v.trim_start().starts_with("{=")) && markup::reads_place(v, places)
        }
        /// [`defers_to_place`] for an element's attribute, where `k.bind`
        /// beside a plain `k` wins (markup::leaf_attrs): the plain one is
        /// never read, so never deferred.
        fn defers(el: &El, k: &str, v: &str, places: &[String]) -> bool {
            let shadowed = !k.ends_with(".bind") && el.attrs.iter().any(|(b, _)| b.strip_suffix(".bind") == Some(k));
            !shadowed && defers_to_place(k, v, places)
        }
        fn lift(els: &mut Vec<El>, owner: Option<&str>, verb: usize, top: bool, l: &mut Lift) {
            let has_place = !top && els.iter().any(|e| matches!(e.name.as_str(), "place" | "make-component"));
            let mut sequence = Vec::new();
            let mut kept = Vec::with_capacity(els.len());
            for mut el in els.drain(..) {
                if matches!(el.name.as_str(), "place" | "make-component") {
                    sequence.push(Sibling::Place(el.attr("id").expect("named above").to_owned()));
                    l.places.push(Lifted { verb, owner: owner.map(str::to_owned), el });
                    continue;
                }
                if el.name == "link" {
                    l.links.push((verb, el));
                    continue;
                }
                let deferred: Vec<String> = el.attrs.iter().filter(|(k, v)| defers(&el, k, v, l.place_names)).map(|(k, _)| k.clone()).collect();
                let defers = !deferred.is_empty();
                let holds = el.children.iter().any(|c| matches!(c.name.as_str(), "place" | "make-component" | "link"));
                if (defers || has_place || holds) && el.attr("id").is_none() {
                    el.attrs.push(("id".into(), format!("$__node_{}", l.synthetic)));
                    l.synthetic += 1;
                }
                let local = el.attr("id").and_then(|i| i.strip_prefix('$')).map(str::to_owned);
                if defers {
                    // A deferred `k.bind` still wins over a plain `k` beside it.
                    el.attrs.retain(|(k, _)| !deferred.iter().any(|d| d.strip_suffix(".bind") == Some(k.as_str())));
                    let local = local.clone().expect("named above");
                    for (k, v) in el.attrs.iter_mut() {
                        if deferred.contains(k) {
                            // `k.bind="e"` is `k="{= e}"`.
                            let (key, raw) = match k.strip_suffix(".bind") {
                                Some(key) => (key.to_owned(), format!("{{= {}}}", std::mem::take(v))),
                                None => (k.clone(), std::mem::take(v)),
                            };
                            l.deferred.push((verb, local.clone(), key, raw));
                            *k = format!("__defer:{k}");
                        }
                    }
                }
                if has_place {
                    sequence.push(Sibling::Node(local.clone().expect("named above")));
                }
                lift(&mut el.children, local.as_deref(), verb, false, l);
                kept.push(el);
            }
            if has_place {
                l.sequences.push((verb, owner.map(str::to_owned), sequence));
            }
            *els = kept;
        }
        // Every node's id is a `$name` (markup::local_name) before any is read.
        fn check_ids(el: &El) -> Result<(), String> {
            if matches!(el.name.as_str(), "place" | "make-component" | "link") {
                return Ok(());
            }
            markup::local_name(el)?;
            el.children.iter().try_for_each(check_ids)
        }
        for (verb, el) in &trees {
            check_ids(el).map_err(|e| one(self, *verb, e))?;
        }
        let mut l = Lift { places: Vec::new(), links: Vec::new(), deferred: Vec::new(), sequences: Vec::new(), synthetic: 0, place_names: &place_names };
        for (verb, el) in trees.iter_mut() {
            let mut one_tree = vec![std::mem::replace(el, El::default())];
            lift(&mut one_tree, None, *verb, true, &mut l);
            *el = one_tree.pop().expect("one");
        }
        let Lift { places: mut lifted, links, deferred, sequences, .. } = l;
        let mut appended_places: Vec<(usize, String)> = top.iter().filter_map(|p| Some((p.verb, p.el.attr("id")?.to_owned()))).collect();
        // Top-level component verbs keep their place in the edit's order.
        lifted.extend(top);
        lifted.sort_by_key(|p| p.verb);

        // Trees whose `in=` targets a `<place>` made in this edit wait until
        // after `compose_els` places it (`BL-20` slotted children in one tx).
        let mut after_aliases: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut before_trees = Vec::new();
        let mut after_trees = Vec::new();
        for (verb, el) in trees {
            let needs_place = el.attr("in").and_then(|s| s.strip_prefix('$')).is_some_and(|n| place_names.iter().any(|p| p == n) || after_aliases.contains(n));
            if needs_place {
                fn collect_aliases(e: &El, out: &mut std::collections::BTreeSet<String>) {
                    if let Some(a) = e.attr("id").and_then(|s| s.strip_prefix('$')) { out.insert(a.to_owned()); }
                    for c in &e.children { collect_aliases(c, out); }
                }
                collect_aliases(&el, &mut after_aliases);
                after_trees.push((verb, el));
            } else {
                before_trees.push((verb, el));
            }
        }
        // Ids for every pre-place node first, so any may name another.
        let mut next = self.scratch.authored().next_id().raw();
        let mut ids = Vec::new();
        // A clip given in= might need its page's timeline made: an id kept
        // for that just before the clip's own, so ids rise in the order the
        // nodes are made (`EN-20`).
        let mut timeline_ids: BTreeMap<usize, NodeId> = BTreeMap::new();
        for (verb, el) in &before_trees {
            if el.name == "clip" && el.attr("in").is_some() {
                timeline_ids.insert(*verb, NodeId::from_raw(next));
                next += 1;
            }
            markup::number(std::slice::from_ref(el), &mut next, &mut self.nodes, &mut ids).map_err(|e| one(self, *verb, e))?;
        }
        for n in &place_names {
            if self.nodes.contains_key(n) {
                return Err(vec![self.error(lifted.iter().find(|p| p.el.attr("id") == Some(&format!("${n}"))).map_or(0, |p| p.verb), "parse", format!("${n} names a node and a place"))]);
            }
        }
        let mut ids = ids.into_iter();
        let mut made: Vec<(Op, usize)> = Vec::new();
        // Top-level nodes and places appended to one parent keep the order
        // written (`<place in="#C"/>` then `<rect in="#C"/>`: the rect on top).
        enum Top {
            Node(NodeId),
            Place(String),
        }
        let mut appended: Vec<(usize, Top)> = Vec::new();
        for (verb, el) in &before_trees {
            let verb = *verb;
            let parent = match el.attr("in") {
                // Only a page, the model, the library, the palette, the
                // timeline, a narrative or a document variable stands alone;
                // a shape needs the 2D or 3D space of a page (`EN-18`).
                None => match TypeId::lookup(&el.name) {
                    Some(t) if !t.spec().may_be_root() => {
                        let home = if el.name == "definition" { "a library: give in=\"#library\"" } else { "a page: give in=\"#page\" (a composition, or something in one)" };
                        return Err(one(self, verb, format!("<{}> must go in {home}", el.name)));
                    }
                    _ => None,
                },
                Some(raw) if raw.starts_with('#') || raw.starts_with('$') => {
                    let p = self.node(raw).map_err(|e| one(self, verb, format!("in=\"{raw}\": {e}")))?;
                    if raw.starts_with('$') && !made.iter().any(|(op, _)| matches!(op, Op::Create { id, .. } if *id == p)) {
                        return Err(one(self, verb, format!("in=\"{raw}\": {raw} is made later in this edit; write it first")));
                    }
                    Some(p)
                }
                Some(name) => Some(crate::parts::sheet_named(self.scratch.tree(), name).map_err(|e| one(self, verb, format!("in=\"{name}\": {e}")))?),
            };
            // A clip in a page goes in that page's timeline (`EN-20`), made
            // by this edit when the page has none.
            let parent = match parent {
                // The page may be one this edit makes, earlier.
                Some(p)
                    if el.name == "clip"
                        && (self.scratch.tree().live(p).is_some_and(|n| n.ty.name() == "composition")
                            || made.iter().any(|(op, _)| matches!(op, Op::Create { id, ty, .. } if *id == p && ty.name() == "composition"))) =>
                {
                    let doc = self.scratch.tree();
                    let planned = made.iter().find_map(|(op, _)| match op {
                        Op::Create { id, ty, parent: Some(pp), .. } if *pp == p && ty.name() == "timeline" => Some(*id),
                        _ => None,
                    });
                    match crate::timeline_view::timeline_of(doc, p).or(planned) {
                        Some(t) => Some(t),
                        None => {
                            let id = timeline_ids[&verb];
                            let order = self.keys(Some(p), None, false, 1, &[], &[]).map_err(|e| one(self, verb, e))?.remove(0);
                            let mut name = crate::facet::Name::default();
                            name.text = Slot::Const(Value::Str("timeline".into()));
                            made.push((Op::Create { id, ty: TypeId::lookup("timeline").expect("registered"), parent: Some(p), order, facets: vec![crate::LeafStruct::wrap(name)] }, verb));
                            Some(id)
                        }
                    }
                }
                other => other,
            };
            // Keys among what exists and what this edit already put there.
            let order = {
                let planned: Vec<(NodeId, OrderKey)> = made.iter().filter_map(|(op, _)| match op {
                    Op::Create { id, parent: p, order, .. } if *p == parent => Some((*id, order.clone())),
                    _ => None,
                }).collect();
                self.keys(parent, el.attr("after"), el.attr("first").is_some_and(|f| f != "false"), 1, &planned, &[]).map_err(|e| one(self, verb, e))?.remove(0)
            };
            let names = Names { nodes: self.nodes.clone(), places: BTreeMap::new(), doc: Some(self.scratch.tree()) };
            let mut ops = Vec::new();
            markup::emit(el, parent, markup::space(self.scratch.tree(), parent, &made), order, &mut ids, &names, &mut ops).map_err(|e| one(self, verb, e))?;
            if let (Some(_), None, None, Some(Op::Create { id, .. })) = (el.attr("in"), el.attr("after"), el.attr("first"), ops.first()) {
                appended.push((verb, Top::Node(*id)));
            }
            made.extend(ops.into_iter().map(|op| (op, verb)));
        }
        let (before, before_verb): (Vec<Op>, Vec<usize>) = made.into_iter().unzip();

        // The component verbs, each `in` the node it sat in.
        let mut verbs = Vec::new();
        for p in &lifted {
            if p.owner.is_some() && p.el.attr("in").is_some() {
                return Err(one(self, p.verb, format!("<{}> inside a node goes in that node; give in= only at the top level", p.el.name)));
            }
            let mut el = p.el.clone();
            // Ids for this edit's nodes; a place's names are compose.rs's.
            let names = Names { nodes: self.nodes.clone(), places: BTreeMap::new(), doc: Some(self.scratch.tree()) };
            for (k, v) in el.attrs.iter_mut() {
                if k != "id" {
                    *v = markup::refs(k, v, &names).map_err(|e| one(self, p.verb, format!("{k}=\"{v}\": {e}")))?;
                }
            }
            if el.name == "place" && el.attr("in").is_none() {
                let target = match &p.owner {
                    Some(local) => self.nodes.get(local).map(|(id, _)| *id).ok_or_else(|| one(self, p.verb, format!("no node ${local}")))?,
                    None => return Err(one(self, p.verb, "a <place> at the top level needs in=".into())),
                };
                el.attrs.push(("in".into(), target.to_string()));
            }
            verbs.push(el);
        }
        if verbs.is_empty() {
            self.push_each(before, before_verb)?;
        } else {
            // On the plan's own scratch, `before` first (`EN-18b`: not a
            // second copy of the store replaying it).
            self.push_each(before, before_verb)?;
            let composed = compose::compose_els(&mut self.scratch, verbs).map_err(|m| {
                // `<place> 2: why`: the second component verb; the edit
                // names it by its own number.
                let (n, why) = m.strip_prefix('<').and_then(|r| r.split_once("> ")).and_then(|(_, r)| r.split_once(": ")).and_then(|(n, why)| Some((n.trim().parse::<usize>().ok()?, why.to_owned()))).unwrap_or((1, m.clone()));
                let verb = lifted.get(n.saturating_sub(1)).map_or(0, |p| p.verb);
                vec![self.error(verb, "compose", why)]
            })?;
            // Already applied to the scratch, verb by verb.
            let mut start = 0;
            for (k, &end) in composed.ends.iter().enumerate() {
                self.op_verb.extend(std::iter::repeat_n(lifted[k].verb, end - start));
                start = end;
            }
            self.ops.extend(composed.ops);
            self.summary.extend(composed.lines);
            for (alias, named) in composed.named {
                self.places.insert(alias.trim_start_matches('$').to_owned(), named);
            }
        }
        if !after_trees.is_empty() {
            let mut next = self.scratch.authored().next_id().raw();
            let mut post_ids = Vec::new();
            for (verb, el) in &after_trees {
                markup::number(std::slice::from_ref(el), &mut next, &mut self.nodes, &mut post_ids).map_err(|e| one(self, *verb, e))?;
            }
            let mut post_ids = post_ids.into_iter();
            let mut post: Vec<(Op, usize)> = Vec::new();
            for (verb, el) in &after_trees {
                let verb = *verb;
                let raw = el.attr("in").expect("deferred tree has in=");
                let parent = Some(self.node(raw).map_err(|e| one(self, verb, format!("in=\"{raw}\": {e}")))?);
                let planned: Vec<(NodeId, OrderKey)> = post.iter().filter_map(|(op, _)| match op {
                    Op::Create { id, parent: p, order, .. } if *p == parent => Some((*id, order.clone())),
                    _ => None,
                }).collect();
                let order = self.keys(parent, el.attr("after"), el.attr("first").is_some_and(|f| f != "false"), 1, &planned, &[]).map_err(|e| one(self, verb, e))?.remove(0);
                let names = self.names();
                let mut ops = Vec::new();
                markup::emit(el, parent, markup::space(self.scratch.tree(), parent, &post), order, &mut post_ids, &names, &mut ops).map_err(|e| one(self, verb, e))?;
                post.extend(ops.into_iter().map(|op| (op, verb)));
            }
            let (ops, op_verb): (Vec<Op>, Vec<usize>) = post.into_iter().unzip();
            self.push_each(ops, op_verb)?;
        }

        // Siblings back in markup order: a mark written after a plot paints
        // over it.
        let mut later = Vec::new();
        for (verb, owner, sequence) in &sequences {
            let Some(parent) = owner.as_ref().and_then(|o| self.nodes.get(o)).map(|(id, _)| *id) else { continue };
            let ids: Vec<NodeId> = sequence.iter().filter_map(|s| match s {
                Sibling::Node(local) => self.nodes.get(local).map(|(id, _)| *id),
                Sibling::Place(alias) => self.places.get(alias.trim_start_matches('$')).map(|p| p.picture),
            }).collect();
            later.extend(self.restack(parent, &ids).map_err(|e| one(self, *verb, e))?.into_iter().map(|op| (op, *verb)));
        }
        // So do top-level nodes and places appended to one parent, however
        // its in= was spelled.
        appended.extend(appended_places.drain(..).map(|(verb, alias)| (verb, Top::Place(alias))));
        appended.sort_by_key(|(verb, _)| *verb);
        let mut groups: Vec<(NodeId, bool, Vec<(usize, NodeId)>)> = Vec::new();
        for (verb, t) in &appended {
            let (id, place) = match t {
                Top::Node(id) => (*id, false),
                Top::Place(alias) => match self.places.get(alias.trim_start_matches('$')) {
                    Some(p) => (p.picture, true),
                    None => continue,
                },
            };
            let Some(parent) = self.scratch.authored().live(id).and_then(|n| n.parent) else { continue };
            match groups.iter_mut().find(|g| g.0 == parent) {
                Some(g) => {
                    g.1 |= place;
                    g.2.push((*verb, id));
                }
                None => groups.push((parent, place, vec![(*verb, id)])),
            }
        }
        for (parent, place, group) in groups {
            if !place || group.len() < 2 {
                continue;
            }
            let ids: Vec<NodeId> = group.iter().map(|g| g.1).collect();
            let ops = self.restack(parent, &ids).map_err(|e| one(self, group[0].0, e))?;
            later.extend(ops.into_iter().zip(group.iter().map(|g| g.0)));
        }
        // The leaves that read a place, now that it exists.
        for (verb, local, key, raw) in deferred {
            let (id, ty) = self.nodes[&local];
            let text = raw.trim().strip_prefix("{=").and_then(|r| r.strip_suffix('}')).ok_or_else(|| one(self, verb, format!("{key}=\"{raw}\": a leaf that reads a place is a binding, {{= …}}")))?.trim().to_owned();
            let names = self.names();
            let text = markup::resolve(&text, &names).map_err(|e| one(self, verb, format!("{key}=\"{raw}\": {e}")))?;
            let (kind, field) = markup::leaf(ty, &key, crate::composition::space(self.scratch.tree(), Some(id))).map_err(|e| one(self, verb, e))?;
            let path = LeafPath::new(kind, &field).map_err(|e| one(self, verb, format!("{key}: {e:?}")))?;
            let expr = crate::expr::Expr::parse(&text).map_err(|e| one(self, verb, format!("{key}=\"{raw}\": {e}")))?;
            later.push((Op::Set { id, path, slot: Slot::bound(expr) }, verb));
        }
        let (ops, op_verb): (Vec<Op>, Vec<usize>) = later.into_iter().unzip();
        self.push_each(ops, op_verb)?;
        Ok(links)
    }

    /// Apply the plain verbs' ops held back so far.
    fn flush(&mut self) -> Result<(), Vec<VerbError>> {
        let (ops, op_verb): (Vec<Op>, Vec<usize>) = std::mem::take(&mut self.pending).into_iter().unzip();
        self.push_each(ops, op_verb)
    }

    /// Hold a plain verb's ops for the next [`Planner::flush`].
    fn hold(&mut self, verb: usize, ops: Vec<Op>) {
        self.pending.extend(ops.into_iter().map(|op| (op, verb)));
    }

    /// [`Planner::push`] for ops written by several verbs, in one go.
    fn push_each(&mut self, ops: Vec<Op>, op_verb: Vec<usize>) -> Result<(), Vec<VerbError>> {
        if ops.is_empty() {
            return Ok(());
        }
        let tx = TransactionInput { label: "plan".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: ops.clone(), exact: false };
        self.scratch.apply(tx).map_err(|es| es.iter().map(|e| self.error(op_verb.get(e.op).copied().unwrap_or(0), &kind_name(e), e.message.clone())).collect::<Vec<_>>())?;
        self.op_verb.extend(op_verb);
        self.ops.extend(ops);
        Ok(())
    }

    /// One verb, planned and applied to the scratch document.
    /// `set`/`add`'s leaves on one node.
    fn set_leaves(&mut self, i: usize, el: &El, id: NodeId, ty: TypeId) -> Result<(), Failure> {
        let fail = |p: &Self, kind: &str, m: String| Failure::Errors(vec![p.error(i, kind, m)]);
        let mut pairs: Vec<(String, String)> = Vec::new();
        let skip: &[&str] = if el.attr("path").is_some() { &["id", "type", "path", "value", "bind"] } else { &["id", "type"] };
        if let Some(path) = el.attr("path") {
            pairs.push((path.to_owned(), match el.attr("bind") {
                Some(b) => format!("{{= {b}}}"),
                None => el.attr("value").unwrap_or("").to_owned(),
            }));
        }
        pairs.extend(markup::leaf_attrs(el, skip).into_iter().map(|(k, v)| (k, v.into_owned())));
        if pairs.is_empty() {
            return Err(fail(self, "parse", "nothing to set; give leaf attributes such as x=\"10\", or path=\"size.h\" value=\"10\"".into()));
        }
        let names = self.names();
        let doc = self.scratch.tree();
        // A facet the node has, or that a verb before this one adds.
        let has = |kind: crate::facet::FacetKind| {
            doc.facets_of(id).any(|f| f.kind() == kind)
                || self.pending.iter().any(|(op, _)| matches!(op, Op::AddFacet { id: n, facet } if *n == id && facet.kind() == kind))
        };
        // On an entity, a bare input name is its argument, as on <place>.
        let inputs: Vec<String> = match ty.name() {
            "entity" => crate::expand::linked_definition(doc, id)
                .and_then(|d| crate::definition::inputs_of(doc, d).ok())
                .map(|v| v.iter().map(|i| i.name.to_owned()).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut ops = Vec::new();
        let mut added: Vec<crate::facet::Facet> = Vec::new();
        let mut seen: Vec<(crate::facet::FacetKind, String, String)> = Vec::new();
        let dims = crate::composition::space(doc, Some(id));
        for (orig, raw) in &pairs {
            let k = if !orig.contains('.') && markup::leaf(ty, orig, dims).is_err() && inputs.contains(orig) { format!("args.{orig}") } else { orig.clone() };
            let (kind, field) = markup::leaf(ty, &k, dims).map_err(|e| fail(self, "parse", e))?;
            if let Some((.., first)) = seen.iter().find(|(sk, sf, _)| *sk == kind && *sf == field) {
                return Err(fail(self, "parse", format!("{first} and {k} name one leaf; give it once")));
            }
            seen.push((kind, field.clone(), k.clone()));
            let slot = match self.consts.get(&(i, orig.clone())) {
                Some(val) => {
                    let want = markup::kind_of(kind, &field);
                    if !want.matches(val) { return Err(fail(self, "parse", format!("{k}: expected {}, got {}", want.name(), val.kind().name()))); }
                    Slot::Const(val.clone())
                }
                None => markup::slot(markup::kind_of(kind, &field), raw, &names).map_err(|e| fail(self, "parse", format!("{k}=\"{raw}\": {e}")))?,
            };
            // Setting a field of a facet the node lacks adds the facet
            // (its type allows it: leaf() checked), as <add> would.
            if el.name == "set" && has(kind) {
                ops.push(Op::Set { id, path: LeafPath::new(kind, &field).map_err(|e| fail(self, "parse", format!("{k}: {e:?}")))?, slot });
            } else {
                if !added.iter().any(|f| f.kind() == kind) {
                    added.push(kind.default_facet());
                }
                match added.iter_mut().find(|f| f.kind() == kind).expect("added") {
                    crate::facet::Facet::Args(a) => a.insert(&field, slot),
                    f => {
                        f.set(&field, slot).map_err(|e| fail(self, "parse", format!("{k}: {e}")))?;
                    }
                }
            }
        }
        drop(names);
        // A set that added a facet says so in the applied summary
        // (AF-34): a leaf meant for another facet shows here at once.
        if el.name == "set" {
            for f in &added {
                let by: Vec<&str> = seen.iter().filter(|(k, ..)| *k == f.kind()).map(|(.., shown)| shown.as_str()).collect();
                self.summary.push(format!("  <facet-added id=\"{id}\" facet=\"{}\" by=\"{}\"/>", f.kind().name(), by.join(" ")));
            }
        }
        ops.extend(added.into_iter().map(|facet| Op::AddFacet { id, facet }));
        self.hold(i, ops);
        Ok(())
    }

    fn verb(&mut self, i: usize, el: &El) -> Result<(), Failure> {
        let fail = |p: &Self, kind: &str, m: String| Failure::Errors(vec![p.error(i, kind, m)]);
        // A derived node it names that a resting page has not made yet (an
        // item its repeat now makes) is made when asked for (pull on ask,
        // `EN-18b`): the scratch keeps the store's rest state.
        let asked: Vec<NodeId> = el.attrs.iter().filter_map(|(_, v)| v.trim().parse::<NodeId>().ok()).filter(|id| id.is_expanded() && !self.scratch.tree().is_live(*id)).collect();
        if !asked.is_empty() {
            self.scratch.pull_nodes(&asked);
        }
        // What a verb would not read is refused, not dropped.
        if (PLAIN.contains(&el.name.as_str()) || el.name == "link-figures") && (!el.children.is_empty() || !el.text.trim().is_empty()) {
            return Err(fail(self, "parse", format!("<{}> holds nothing; give what it changes as attributes", el.name)));
        }
        // A verb that reads the document sees the plain verbs before it.
        if !PLAIN.contains(&el.name.as_str()) {
            self.flush().map_err(Failure::Errors)?;
        }
        match el.name.as_str() {
            "set" | "add" => {
                let id = self.node(el.need("id").map_err(|e| fail(self, "parse", e))?).map_err(|e| fail(self, "parse", e))?;
                let ty = self.scratch.tree().live(id).map(|n| n.ty).ok_or_else(|| fail(self, "unknown_node", format!("no node {} (deleted earlier in this edit)", el.attr("id").unwrap_or(""))))?;
                // A placed picture's arguments are its entity's: `set` on
                // the picture with an input's name sets the entity; its box
                // (x, y, w, h) stays on the picture (bitter-lesson `BL-13`).
                if ty.name() == "use"
                    && let Some(entity) = crate::expand::use_entity(self.scratch.tree(), id)
                    && let Some(def) = crate::expand::linked_definition(self.scratch.tree(), entity)
                    && let Ok(inputs) = crate::definition::inputs_of(self.scratch.tree(), def)
                {
                    if let Some((k, v)) = el.attrs.iter().find(|(k, _)| k.starts_with("inputs.")) {
                        let name = &k["inputs.".len()..];
                        return Err(fail(self, "parse", format!("{k}: set a placed part's input by its name, as at the place: {{ {name}: {v} }}")));
                    }
                    let is_input = |k: &str| inputs.iter().any(|i| i.name == k || k.strip_prefix("args.") == Some(i.name));
                    let (args, rest): (Vec<_>, Vec<_>) = el.attrs.iter().filter(|(k, _)| k != "id").cloned().partition(|(k, _)| is_input(k));
                    if !args.is_empty() {
                        let mut fwd = el.clone();
                        fwd.attrs = std::iter::once(("id".to_owned(), entity.to_string())).chain(args).collect();
                        self.verb(i, &fwd)?;
                        if rest.is_empty() {
                            return Ok(());
                        }
                    }
                    let mut boxed = el.clone();
                    boxed.attrs = el.attrs.iter().filter(|(k, _)| !is_input(k)).map(|(k, v)| (match k.as_str() { "w" => "size.w".to_owned(), "h" => "size.h".to_owned(), _ => k.clone() }, v.clone())).collect();
                    return self.set_leaves(i, &boxed, id, ty);
                }
                self.set_leaves(i, el, id, ty)
            }
            "delete" => {
                let id = self.node(el.need("id").map_err(|e| fail(self, "parse", e))?).map_err(|e| fail(self, "parse", e))?;
                self.hold(i, vec![Op::Delete { id }]);
                Ok(())
            }
            "reparent" => {
                let id = self.node(el.need("id").map_err(|e| fail(self, "parse", e))?).map_err(|e| fail(self, "parse", e))?;
                let parent = match el.attr("in") {
                    Some(raw) => Some(self.node(raw).map_err(|e| fail(self, "parse", e))?),
                    None => None,
                };
                // Where earlier held verbs left each node they moved (its
                // last move; none once deleted): those are not where the
                // document has them, and neither is this one.
                let mut now: Vec<(NodeId, Option<(Option<NodeId>, OrderKey)>)> = Vec::new();
                for (op, _) in &self.pending {
                    let (n, at) = match op {
                        Op::Reparent { id, parent: p, order } => (*id, Some((*p, order.clone()))),
                        Op::Delete { id } => (*id, None),
                        _ => continue,
                    };
                    now.retain(|(m, _)| *m != n);
                    now.push((n, at));
                }
                let planned: Vec<(NodeId, OrderKey)> = now.iter().filter(|(n, _)| *n != id).filter_map(|(n, at)| at.as_ref().filter(|(p, _)| *p == parent).map(|(_, k)| (*n, k.clone()))).collect();
                let mut gone: Vec<NodeId> = now.iter().map(|(n, _)| *n).collect();
                gone.push(id);
                let order = self.keys(parent, el.attr("after"), el.attr("first").is_some_and(|f| f != "false"), 1, &planned, &gone).map_err(|e| fail(self, "parse", e))?.remove(0);
                self.hold(i, vec![Op::Reparent { id, parent, order }]);
                Ok(())
            }
            "link" => {
                let from = self.node(el.need("from").map_err(|e| fail(self, "parse", e))?).map_err(|e| fail(self, "parse", e))?;
                let to = self.node(el.need("to").map_err(|e| fail(self, "parse", e))?).map_err(|e| fail(self, "parse", e))?;
                let rel_name = el.attr("rel").unwrap_or("references");
                let rel = RelKind::from_name(rel_name).ok_or_else(|| fail(self, "parse", format!("rel=\"{rel_name}\": one of {}", RelKind::ALL.map(|k| k.name()).join(", "))))?;
                let mut data = BTreeMap::new();
                for (k, raw) in el.attrs.iter().filter(|(k, _)| !matches!(k.as_str(), "from" | "to" | "rel" | "id")) {
                    match markup::slot(ValueKind::Any, raw, &Names::default()).map_err(|e| fail(self, "parse", format!("{k}: {e}")))? {
                        Slot::Const(v) => {
                            data.insert(k.clone(), v);
                        }
                        _ => return Err(fail(self, "parse", format!("{k}: a relation's data is a value, not a binding"))),
                    }
                }
                // After the links held back, which have not taken theirs yet.
                let held = self.pending.iter().filter(|(op, _)| matches!(op, Op::Link { .. })).count() as u64;
                let id = self.scratch.authored().next_relation_id().offset(held);
                self.hold(i, vec![Op::Link { rel: Relation { id, from, to, rel, data } }]);
                Ok(())
            }
            "unlink" => {
                let raw = el.need("id").map_err(|e| fail(self, "parse", e))?;
                let id: RelationId = raw.parse().map_err(|_| fail(self, "parse", format!("{raw:?} is not a relation id (r…)")))?;
                self.hold(i, vec![Op::Unlink { id }]);
                Ok(())
            }
            "set-override" => {
                let f = |p: &Self, m: String| fail(p, "override", m);
                let of_raw = el.need("of").map_err(|e| f(self, e))?;
                let of_id = self.node(of_raw).map_err(|e| f(self, e))?;
                let part = el.need("part").map_err(|e| f(self, e))?;
                let doc = self.scratch.tree();
                let of_ty = doc.live(of_id).ok_or_else(|| f(self, format!("no node {of_raw}")))?.ty.name();
                let (use_id, entity) = match of_ty {
                    "use" => (Some(of_id), crate::expand::use_entity(doc, of_id).ok_or_else(|| f(self, format!("{of_raw} figures no entity")))?),
                    "entity" => (None, of_id),
                    other => return Err(f(self, format!("{of_raw} is a {other}, not a placed component"))),
                };
                let dims = crate::composition::space(doc, use_id);
                let notation = use_id.and_then(|u| doc.get::<crate::facet::Use>(u)?.notation.constant()?.as_str()).unwrap_or("free");
                let mut cur_def = crate::expand::linked_definition(doc, entity).ok_or_else(|| f(self, format!("{of_raw} is not a linked instance")))?;
                let name_of = |n: NodeId| doc.get::<crate::facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str().map(str::to_owned));
                let (mut steps, mut is_ent, mut target_ty) = (Vec::new(), true, TypeId::lookup("entity").expect("registered"));
                for seg in part.split('/').filter(|s| !s.is_empty()) {
                    if let Some(&e) = doc.children(cur_def).iter().find(|&&c| doc.ty_of(c).is_some_and(|t| t.name() == "entity") && name_of(c).as_deref() == Some(seg)) {
                        steps.push(e);
                        cur_def = crate::expand::linked_definition(doc, e).ok_or_else(|| f(self, format!("child part {seg:?} is not a linked instance")))?;
                    } else if let Some(n) = crate::definition::template_of(doc, cur_def, notation, dims).and_then(|t| doc.descendants(t).into_iter().find(|&c| !c.is_expanded() && name_of(c).as_deref() == Some(seg))) {
                        steps.push(n);
                        is_ent = false;
                        target_ty = doc.ty_of(n).expect("live");
                        break;
                    } else {
                        let avail: Vec<String> = doc.children(cur_def).iter().filter(|&&c| doc.ty_of(c).is_some_and(|t| t.name() == "entity")).filter_map(|&c| name_of(c)).collect();
                        return Err(f(self, format!("component has no child part {seg:?} (parts: {})", if avail.is_empty() { "none".into() } else { avail.join(", ") })));
                    }
                }
                let target = NodeId::from_path(&steps).ok_or_else(|| f(self, format!("empty part path {part:?}")))?;
                let owner = if is_ent { entity } else { use_id.ok_or_else(|| f(self, "template part override needs a placed use".into()))? };
                let inputs = if is_ent { crate::definition::inputs_of(doc, cur_def).map_err(|e| f(self, e))? } else { Vec::new() };
                let names = self.names();
                let mut ops = Vec::new();
                let mut next_id = self.scratch.authored().next_id().raw();
                let mut after = doc.authored_children(owner).iter().filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max();
                for (k, raw) in el.attrs.iter().filter(|(k, _)| !matches!(k.as_str(), "of" | "part")) {
                    let (leaf_str, kind) = if is_ent {
                        let p = k.strip_prefix("args.").unwrap_or(k);
                        let spec = inputs.iter().find(|i| i.name == p).ok_or_else(|| f(self, format!("part {part:?} has no input {p:?} (inputs: {})", inputs.iter().map(|i| i.name).collect::<Vec<_>>().join(", "))))?;
                        (format!("args.{p}"), spec.kind)
                    } else {
                        let (fk, field) = markup::leaf(target_ty, k, dims).map_err(|e| f(self, e))?;
                        (format!("{}.{field}", fk.name()), markup::kind_of(fk, &field))
                    };
                    let Slot::Const(val) = markup::slot(kind, raw, &names).map_err(|e| f(self, format!("{k}=\"{raw}\": {e}")))? else {
                        return Err(f(self, format!("{k}: an override value must be a constant")));
                    };
                    let existing = doc.authored_children(owner).iter().copied().find(|&c| {
                        doc.get::<crate::facet::Override>(c).is_some_and(|o| o.target.constant() == Some(&Value::Ref(target)) && o.leaf.constant().and_then(|v| v.as_str()) == Some(leaf_str.as_str()))
                    });
                    if let Some(ov_id) = existing {
                        ops.push(Op::Set { id: ov_id, path: LeafPath::new(crate::FacetKind::Override, "value").expect("declared"), slot: Slot::Const(val) });
                    } else {
                        let id = NodeId::from_raw(next_id);
                        next_id += 1;
                        let order = after.as_ref().map_or_else(OrderKey::first, OrderKey::after);
                        after = Some(order.clone());
                        let mut ov = crate::facet::Override::default();
                        (ov.target, ov.leaf, ov.value) = (Slot::Const(Value::Ref(target)), Slot::Const(Value::Str(leaf_str)), Slot::Const(val));
                        ops.push(Op::Create { id, ty: TypeId::lookup("override").expect("registered"), parent: Some(owner), order, facets: vec![crate::LeafStruct::wrap(ov)] });
                    }
                }
                drop(names);
                self.push(i, ops).map_err(Failure::Errors)?;
                Ok(())
            }
            "set-token" => {
                // A colour token (palette.rs): made in the document's palette
                // (and the palette with the built-in theme, if it has none),
                // or its colours changed when it exists. `@name` reads it.
                let f = |p: &Self, m: String| fail(p, "token", m);
                let name = el.need("name").map_err(|e| f(self, e))?.trim().to_owned();
                if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    return Err(f(self, format!("token name {name:?}: a letter, then letters, digits, - or _ (used as @{name})")));
                }
                let colour = |p: &Self, k: &str| -> Result<[f32; 4], Failure> {
                    let raw = el.need(k).map_err(|e| f(p, e))?;
                    match crate::compose::hex_color(raw.trim()) {
                        Some(Value::Color(c)) => Ok(c),
                        _ => Err(f(p, format!("{k}={raw:?}: a colour, #rrggbb or #rrggbbaa"))),
                    }
                };
                let (light, dark) = (colour(self, "light")?, colour(self, "dark")?);
                let doc = self.scratch.tree();
                let ops = match crate::palette::tokens(doc).get(&name) {
                    Some(&t) => ["light", "dark"].into_iter().zip([light, dark]).map(|(field, c)| Op::Set { id: t, path: LeafPath::new(crate::FacetKind::Token, field).expect("declared"), slot: Slot::Const(Value::Color(c)) }).collect(),
                    None => crate::palette::add_ops(doc, &name, light, dark),
                };
                self.push(i, ops).map_err(Failure::Errors)?;
                Ok(())
            }
            "fork-component" => {
                let f = |p: &Self, m: String| fail(p, "fork", m);
                let of_raw = el.need("of").map_err(|e| f(self, e))?;
                let new_name = el.need("name").map_err(|e| f(self, e))?;
                let def_ty = TypeId::lookup("definition").expect("registered");
                let mut ops = Vec::new();
                let mut next_id = self.scratch.authored().next_id().raw();
                let mut next_rel = self.scratch.authored().next_relation_id().raw();
                let lib = match crate::standard::root_of(self.scratch.tree(), "library") {
                    Some(l) => l,
                    None => {
                        let l = NodeId::from_raw(next_id);
                        next_id += 1;
                        let order = crate::standard::after_last(self.scratch.tree(), None);
                        ops.push(Op::Create { id: l, ty: TypeId::lookup("library").expect("registered"), parent: None, order, facets: vec![] });
                        l
                    }
                };
                let order = if ops.is_empty() { crate::standard::after_last(self.scratch.tree(), Some(lib)) } else { OrderKey::first() };
                let set_name = |facets: &mut Vec<crate::Facet>| {
                    facets.retain(|x| x.kind() != crate::FacetKind::Import && x.kind() != crate::FacetKind::Name);
                    let mut nm = crate::facet::Name::default();
                    nm.text = Slot::Const(Value::Str(new_name.to_owned()));
                    facets.push(crate::LeafStruct::wrap(nm));
                };
                let new_def = if let Some(key) = of_raw.strip_prefix("std:") {
                    let (mut def_ops, d) = crate::standard::definition_ops(key, lib, order, next_id).map_err(|e| f(self, e))?;
                    if let Some(Op::Create { facets, .. }) = def_ops.first_mut() { set_name(facets); }
                    ops.extend(def_ops);
                    d
                } else {
                    let doc = self.scratch.tree();
                    let of_id = if of_raw.starts_with('#') || of_raw.starts_with('$') {
                        self.node(of_raw).map_err(|e| f(self, e))?
                    } else {
                        let name_of = |n: NodeId| doc.get::<crate::facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str().map(str::to_owned));
                        doc.nodes_of_type(def_ty).find(|&d| !d.is_session() && name_of(d).as_deref() == Some(of_raw)).ok_or_else(|| f(self, format!("no component {of_raw:?}")))?
                    };
                    let (old_def, rebind) = match doc.live(of_id).ok_or_else(|| f(self, format!("no node {of_raw}")))?.ty.name() {
                        "definition" => (of_id, None),
                        "use" => {
                            let e = crate::expand::use_entity(doc, of_id).ok_or_else(|| f(self, format!("{of_raw} figures no entity")))?;
                            (crate::expand::linked_definition(doc, e).ok_or_else(|| f(self, format!("{of_raw} is not a linked instance")))?, Some((e, Some(of_id))))
                        }
                        "entity" => (crate::expand::linked_definition(doc, of_id).ok_or_else(|| f(self, format!("{of_raw} is not a linked instance")))?, Some((of_id, None))),
                        other => return Err(f(self, format!("{of_raw} is a {other}, not a component or placed instance"))),
                    };
                    let mut src_nodes = vec![old_def];
                    let mut stack: Vec<NodeId> = doc.authored_children(old_def).iter().rev().copied().collect();
                    while let Some(n) = stack.pop() {
                        src_nodes.push(n);
                        stack.extend(doc.authored_children(n).iter().rev().copied());
                    }
                    let mut map = BTreeMap::new();
                    for &n in &src_nodes { map.insert(n, NodeId::from_raw(next_id)); next_id += 1; }
                    let remap = |id: NodeId| -> NodeId {
                        let steps: Vec<NodeId> = id.path().into_iter().map(|s| map.get(&s).copied().unwrap_or(s)).collect();
                        NodeId::from_path(&steps).unwrap_or(id)
                    };
                    for &old in &src_nodes {
                        let node = doc.live(old).expect("live");
                        let new_id = map[&old];
                        let parent = if old == old_def { Some(lib) } else { node.parent.map(&remap) };
                        let ord = if old == old_def { order.clone() } else { node.order.clone() };
                        let mut facets: Vec<crate::Facet> = doc.facets_of(old).cloned().map(|mut fc| {
                            for field in fc.field_names() {
                                match fc.get(field) {
                                    Some(Slot::Bound(e)) => { let _ = fc.set(field, Slot::bound(e.map_refs(&|l| crate::Leaf { node: remap(l.node), path: l.path }))); }
                                    Some(Slot::Const(Value::Ref(r))) => { let _ = fc.set(field, Slot::Const(Value::Ref(remap(*r)))); }
                                    _ => {}
                                }
                            }
                            fc
                        }).collect();
                        if old == old_def { set_name(&mut facets); }
                        ops.push(Op::Create { id: new_id, ty: node.ty, parent, order: ord, facets });
                    }
                    for &old in &src_nodes {
                        for rel in doc.relations_from(old).filter(|r| !r.id.is_expanded() && map.contains_key(&r.to)) {
                            let id = RelationId::from_raw(next_rel);
                            next_rel += 1;
                            ops.push(Op::Link { rel: Relation { id, from: map[&rel.from], to: map[&rel.to], rel: rel.rel, data: rel.data.clone() } });
                        }
                    }
                    if let Some((entity, use_opt)) = rebind {
                        let new_d = map[&old_def];
                        ops.push(Op::Set { id: entity, path: LeafPath::new(crate::FacetKind::Instance, "def").expect("declared"), slot: Slot::Const(Value::Ref(new_d)) });
                        for owner in std::iter::once(entity).chain(use_opt) {
                            for &c in doc.authored_children(owner) {
                                if let Some(ov) = doc.get::<crate::facet::Override>(c)
                                    && let Some(t) = ov.target.constant().and_then(|v| v.as_ref())
                                {
                                    let rt = remap(t);
                                    if rt != t {
                                        ops.push(Op::Set { id: c, path: LeafPath::new(crate::FacetKind::Override, "target").expect("declared"), slot: Slot::Const(Value::Ref(rt)) });
                                    }
                                }
                            }
                        }
                    }
                    map[&old_def]
                };
                if let Some(alias) = el.attr("id").and_then(|s| s.strip_prefix('$')) {
                    self.nodes.insert(alias.to_owned(), (new_def, def_ty));
                }
                self.push(i, ops).map_err(Failure::Errors)?;
                Ok(())
            }
            "circuit" => {
                // Its names as ids, written back as markup for parts.rs.
                let names = self.names();
                fn written(el: &El, names: &Names) -> Result<String, String> {
                    if !el.text.trim().is_empty() {
                        return Err(format!("<{}>: text inside a circuit is not read", el.name));
                    }
                    let attrs = el.attrs.iter().map(|(k, v)| markup::refs(k, v, names).map(|v| format!(" {k}=\"{}\"", escape(&v).replace('"', "&quot;")))).collect::<Result<String, String>>()?;
                    let children = el.children.iter().map(|c| written(c, names)).collect::<Result<String, String>>()?;
                    Ok(if children.is_empty() { format!("<{}{attrs}/>", el.name) } else { format!("<{}{attrs}>{children}</{}>", el.name, el.name) })
                }
                let markup = written(el, &names).map_err(|e| fail(self, "circuit", e))?;
                let sheet = markup::refs("sheet", el.attr("sheet").unwrap_or(""), &names).map_err(|e| fail(self, "circuit", e))?;
                if sheet.starts_with('#') {
                    self.node(&sheet).map_err(|e| fail(self, "circuit", e))?;
                }
                drop(names);
                // On the plan's own scratch, which it applies to as it goes.
                let (ops, summary) = crate::parts::circuit_ops_on(&mut self.scratch, &markup).map_err(|e| fail(self, "circuit", e))?;
                self.op_verb.extend(std::iter::repeat_n(i, ops.len()));
                self.ops.extend(ops);
                self.summary.push(format!("  <circuit>{summary}</circuit>"));
                if let Ok(id) = crate::parts::sheet_named(self.scratch.tree(), &sheet) {
                    self.summary.push(format!("  <netlist sheet=\"{sheet}\">\n{}\n  </netlist>", crate::parts::netlist(&self.scratch, id)));
                }
                Ok(())
            }
            "table" => self.table(i, el).map_err(|e| fail(self, "table", e)),
            "wrap" => self.wrap(i, el).map_err(|e| fail(self, "wrap", e)),
            // Clips on one instance become its component's behaviour
            // (promote.rs, `EN-22`).
            "promote" => {
                let f = |p: &Self, e: String| fail(p, "promote", e);
                let ids = |p: &Self, key: &str| -> Result<Vec<NodeId>, String> { el.attr(key).unwrap_or("").split_whitespace().map(|w| p.node(w)).collect() };
                let ask = crate::promote::Ask {
                    entity: self.node(el.need("entity").map_err(|e| f(self, e))?).map_err(|e| f(self, e))?,
                    clips: ids(self, "clips").map_err(|e| f(self, e))?,
                    machine: el.need("machine").map_err(|e| f(self, e))?.to_owned(),
                    states: el.attr("states").unwrap_or("").split_whitespace().map(str::to_owned).collect(),
                    at: el.attr("at").unwrap_or("").split_whitespace().map(|w| w.trim_end_matches('s').parse::<f64>().map_err(|_| format!("at: {w:?} is not a time in seconds"))).collect::<Result<_, _>>().map_err(|e| f(self, e))?,
                    inputs: ids(self, "inputs").map_err(|e| f(self, e))?,
                };
                let plan = crate::promote::plan(self.scratch.tree(), &ask).map_err(|e| f(self, e))?;
                self.push(i, plan.ops).map_err(Failure::Errors)?;
                let changes = plan.changes.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
                self.summary.push(format!("  <promoted definition=\"{}\" machine=\"{}\" states=\"{}\" clip=\"{}\"{}/>", plan.definition, plan.machine, plan.states.join(" "), plan.clip, if changes.is_empty() { String::new() } else { format!(" changes=\"{changes}\"") }));
                Ok(())
            }
            "context" => {
                // A context printed by a view carries its node's id; the name decides.
                let attrs: String = el.attrs.iter().filter(|(k, _)| k != "id").map(|(k, v)| format!(" {k}=\"{}\"", escape(v).replace('"', "&quot;"))).collect();
                let markup = format!("<context{attrs}>{}</context>", el.inner);
                let (ops, node) = crate::contexts::put_ops(self.scratch.tree(), &markup).map_err(|e| fail(self, "context", e))?;
                self.push(i, ops).map_err(Failure::Errors)?;
                self.summary.push(format!("  <context id=\"{node}\"/>"));
                Ok(())
            }
            "import-svg" => {
                let svg = self.svg.ok_or_else(|| fail(self, "import_svg", "SVG import is not available here".into()))?;
                let parent = self.node(el.need("in").map_err(|e| fail(self, "parse", format!("{e} (a composition or group)")))?).map_err(|e| fail(self, "parse", e))?;
                let (fragment, cuts) = svg(el.text.trim()).map_err(|e| fail(self, "import_svg", e))?;
                let at = [el.num("x").map_err(|e| fail(self, "parse", e))?, el.num("y").map_err(|e| fail(self, "parse", e))?];
                let place = crate::copy::Placement { parent: Some(parent), beside: false, offset: at, share_entities: false };
                let pasted = crate::copy::paste(&self.scratch, &fragment, &place, "import").map_err(|e| fail(self, "import_svg", e))?;
                self.push(i, pasted.ops).map_err(Failure::Errors)?;
                self.summary.push(format!("  <imported roots=\"{}\"/>", pasted.roots.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(" ")));
                self.summary.extend(cuts.iter().map(|c| format!("  <cut>{}</cut>", escape(c))));
                Ok(())
            }
            math_edit::VERB => {
                let fail_math = |p: &Self, error| fail(p, "typeset_math", error);
                let target = if let Some(id) = el.attr("id").filter(|id| id.starts_with('#')) {
                    math_edit::Target::Existing(self.node(id).map_err(|e| fail_math(self, e))?)
                } else {
                    let parent = self.node(el.need("in").map_err(|e| fail_math(self, e))?).map_err(|e| fail_math(self, e))?;
                    let doc = self.scratch.tree();
                    if let Some(comp) = crate::composition::composition_of(doc, parent)
                        && crate::composition::dims(doc, comp) != Some(crate::composition::Dims::Two) {
                        return Err(fail_math(self, "LaTeX outlines belong in a 2D composition".into()));
                    }
                    let first = el.attr("first").is_some_and(|v| matches!(v, "true" | "yes" | "1"));
                    let order = self.keys(Some(parent), el.attr("after"), first, 1, &[], &[])
                        .map_err(|e| fail_math(self, e))?.remove(0);
                    math_edit::Target::New { parent, order }
                };
                let (ops, aliases) = math_edit::build(self.scratch.tree(), &self.names(), self.scratch.authored().next_id(), el, target, |source, font, size| {
                    self.math.ok_or("LaTeX typesetting is unavailable")?(i, source, font, size)
                }).map_err(|e| fail_math(self, e))?;
                self.push(i, ops).map_err(Failure::Errors)?;
                self.nodes.extend(aliases);
                Ok(())
            }
            "link-figures" => {
                let a = self.node(el.need("a").map_err(|e| fail(self, "parse", e))?).map_err(|e| fail(self, "parse", e))?;
                let b = self.node(el.need("b").map_err(|e| fail(self, "parse", e))?).map_err(|e| fail(self, "parse", e))?;
                let keep = match el.attr("keep").filter(|k| !k.is_empty()) {
                    Some(k) => Some(self.node(k).map_err(|e| fail(self, "parse", e))?),
                    None => None,
                };
                match self.scratch.link(a, b, keep, Actor::Model) {
                    Ok(tx) => self.push(i, tx.ops).map_err(Failure::Errors),
                    Err(crate::composition::LinkError::Question(q)) => Err(Failure::Markup(question(self.store.authored().version().0, a, b, &q))),
                    Err(e) => Err(fail(self, "link", e.to_string())),
                }
            }
            "write" | "rewrite" => self.narrative(i, el).map_err(|e| fail(self, &el.name, e)),
            other => Err(fail(self, "parse", format!("<{other}> is not a verb"))),
        }
    }

    /// `<table>` (plans/specs/layout-and-tables.md §5.2): rows of cells, one
    /// per line, split by `|`; `<` merges a position into the cell on its
    /// left, `^` into the one above; `{= expr}` binds a cell. With `in`
    /// (and `x`, `y`, `preset`, `header`, `label-col`, `emphasis` (1-based),
    /// `align`, `caption`) it makes a table; with `id` it replaces that
    /// table's words, keeping each cell's id when the shape holds. The
    /// `<cells>` and `<style>` lines of a table's view are not rows.
    fn table(&mut self, i: usize, el: &El) -> Result<(), String> {
        use crate::table;
        let text = markup::bindings(&el.text, &self.names())?;
        let rows = table::parse_rows(&text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"));
        let num = |k: &str| -> Result<Option<f64>, String> { el.attr(k).filter(|v| !v.trim().is_empty()).map(|v| v.trim().parse::<f64>().map_err(|_| format!("{k}=\"{v}\": expected a number"))).transpose() };
        let flatten = |es: Vec<VerbError>| es.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("; ");
        if let Some(raw) = el.attr("id") {
            let t = self.node(raw)?;
            let mut ops = table::replace_ops(&self.scratch, t, &rows)?;
            if let Some(h) = num("header")? {
                ops.push(Op::Set { id: t, path: "table.header".parse().expect("declared leaf"), slot: Slot::Const(Value::Number(h)) });
            }
            self.push(i, ops).map_err(flatten)?;
            let preset = "table.preset".parse().expect("declared leaf");
            let now = self.scratch.current(|s| s.resolved(t, preset)).and_then(|p| p.as_str().map(str::to_owned));
            if let Some(p) = el.attr("preset").filter(|p| Some(*p) != now.as_deref()) {
                let (ops, _) = table::edit_ops(&self.scratch, t, &format!("preset:{p}"), &[])?;
                self.push(i, ops).map_err(flatten)?;
            }
            self.summary.push(format!("  <table id=\"{t}\"/>"));
            return Ok(());
        }
        let parent = self.node(el.attr("in").ok_or("<table> needs in=\"#id\" (a composition or group) to make a table, or id=\"#table\" to replace one")?)?;
        let spec = table::Spec {
            rows,
            preset: table::Preset::parse(el.attr("preset").unwrap_or("light")),
            header: num("header")?.unwrap_or(1.0) as usize,
            label_col: el.attr("label-col") == Some("true"),
            emphasis: num("emphasis")?.filter(|e| *e >= 1.0).map(|e| e as usize - 1),
            align: el.attr("align").map(|a| a.split_whitespace().map(str::to_owned).collect()).unwrap_or_default(),
        };
        let at = [num("x")?.unwrap_or(0.0), num("y")?.unwrap_or(0.0)];
        let order = self.keys(Some(parent), None, false, 1, &[], &[])?.remove(0);
        let doc = self.scratch.tree();
        let (ops, made) = table::captioned_ops(doc, Some(parent), order, at, &spec, el.attr("caption"))?;
        self.push(i, ops).map_err(flatten)?;
        self.summary.push(format!("  <table id=\"{made}\"/>"));
        Ok(())
    }

    /// `<wrap ids="#a #b" id="$g" name="…"/>` (AF-25): a group in the
    /// nodes' parent, in the topmost one's place, holding them in their
    /// order (the canvas's Group, `commands::group_ops`). Its transform
    /// starts at the identity, so nothing moves; other leaves given here are
    /// the group's. `id="$g"` names it for the verbs after this one.
    fn wrap(&mut self, i: usize, el: &El) -> Result<(), String> {
        let ids = el.need("ids")?.split_whitespace().map(|raw| self.node(raw)).collect::<Result<Vec<_>, _>>()?;
        if ids.is_empty() {
            return Err("ids=\"…\" names the nodes to wrap".into());
        }
        let (mut ops, g) = crate::commands::group_ops(self.scratch.tree(), &ids)?;
        let group = TypeId::lookup("group").expect("registered");
        let names = self.names();
        let mut leaves = Vec::new();
        for (k, raw) in markup::leaf_attrs(el, &["ids", "id"]) {
            let (kind, field) = markup::leaf(group, &k, crate::composition::space(self.scratch.tree(), Some(ids[0])))?;
            leaves.push((kind, field.clone(), markup::slot(markup::kind_of(kind, &field), &raw, &names).map_err(|e| format!("{k}=\"{raw}\": {e}"))?));
        }
        drop(names);
        let Some(Op::Create { facets, .. }) = ops.first_mut() else { unreachable!("group_ops creates the group first") };
        for (kind, field, slot) in leaves {
            if !facets.iter().any(|f| f.kind() == kind) {
                facets.push(kind.default_facet());
            }
            facets.iter_mut().find(|f| f.kind() == kind).expect("added").set(&field, slot).map_err(|e| format!("{field}: {e}"))?;
        }
        if let Some(alias) = markup::local_name(el)?
            && self.nodes.insert(alias.to_owned(), (g, group)).is_some()
        {
            return Err(format!("id=\"${alias}\" names two nodes"));
        }
        self.push(i, ops).map_err(|es| es.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("; "))?;
        if markup::local_name(el)?.is_none() {
            self.summary.push(format!("  <wrapped id=\"{g}\"/>"));
        }
        Ok(())
    }

    /// `<write narrative after>` and `<rewrite block>` (plans/specs/
    /// narrative-panel.md §4): markdown with directives into a narrative.
    fn narrative(&mut self, i: usize, el: &El) -> Result<(), String> {
        use crate::narrative::{self, Edit};
        let body = el.text.strip_prefix('\n').unwrap_or(&el.text).trim_end().to_owned();
        // A `$name` this edit gave, as its id.
        let id_of = |k: &str| -> Result<Option<String>, String> {
            match el.attr(k) {
                Some(v) if v.trim().starts_with('$') || v.trim().starts_with('#') => self.node(v).map(|id| Some(id.to_string())),
                v => Ok(v.map(str::to_owned)),
            }
        };
        let (source, after, block) = (id_of("narrative")?, id_of("after")?, id_of("block")?);
        let doc = self.scratch.tree();
        let mut text = narrative::parse_markdown(&body);
        let mut edits = Vec::new();
        let mut keys = Vec::new();
        // The block before what is written, and one that it takes the place of.
        let (n, mut prev, mut first) = if el.name == "write" {
            let source = source.ok_or("<write> needs narrative=\"#N\" (and after=\"#B\", or after=\"end\")")?;
            let n = narrative::find(doc, &source).ok_or_else(|| format!("no narrative {source:?}"))?;
            let prev = match after.as_deref().unwrap_or("end") {
                "" => None,
                "end" => doc.children(n).last().map(|b| b.to_string()),
                "all" => {
                    edits.extend(doc.children(n).iter().map(|b| Edit::Delete { id: b.to_string() }));
                    None
                }
                a => Some(a.to_owned()),
            };
            if text.blocks.is_empty() && text.said.is_empty() {
                return Err("nothing to write: the markdown has no blocks".into());
            }
            (n, prev, None)
        } else {
            let block = block.as_deref().ok_or("<rewrite> needs block=\"#B\"")?;
            let id = block.parse::<NodeId>().map_err(|e| e.to_string())?;
            let n = doc.live(id).and_then(|b| b.parent).filter(|p| narrative::narratives(doc).contains(p)).ok_or_else(|| format!("{block} is not a narrative block"))?;
            if text.blocks.is_empty() {
                edits.push(Edit::Delete { id: block.to_owned() });
            }
            (n, doc.children(n).iter().take_while(|b| **b != id).last().map(|b| b.to_string()), Some(block.to_owned()))
        };
        let how = narrative::How { after: prev.as_ref().and_then(|p| p.parse().ok()), anew: el.attr("line") == Some("new"), fresh: 0 };
        // What was read may be another by now: other names, other steps. What this edit itself has changed before is no matter.
        if el.attr("was").is_some_and(|was| was != narrative::to_markdown(self.store.tree(), n, crate::line::Form::Edit)) {
            return Err("the text, its steps or what they name have changed since it was read: read it again".into());
        }
        // On a new line all steps are new.
        let line = if how.anew { None } else { crate::line::line_for(doc, Some(n), &text.said, [].iter()) };
        let wrong = crate::line::resolve(doc, &mut text, line, &narrative::links_to(doc, n, prev.as_deref()));
        if !wrong.is_empty() {
            return Err(wrong.join("; "));
        }
        for (k, block) in text.blocks.into_iter().enumerate() {
            let key = match first.take() {
                Some(id) => { edits.push(Edit::Set { id: id.clone(), block }); id }
                None => { let key = format!("w{k}"); edits.push(Edit::Insert { key: key.clone(), after: prev, block }); key }
            };
            keys.push(key.clone());
            prev = Some(key);
        }
        let planned = narrative::plan(doc, n, &edits, &text.said, how)?;
        let silent: Vec<String> = planned.silent.iter().map(ToString::to_string).collect();
        self.silent.extend(planned.silent);
        let blocks: Vec<String> = keys.into_iter().map(|k| planned.minted.get(&k).map_or(k, |v| v.to_string())).collect();
        self.push(i, planned.ops).map_err(|es| es.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("; "))?;
        // They still happen: only their words are gone.
        let silent = if silent.is_empty() { String::new() } else { format!(" steps-without-words=\"{}\"", silent.join(" ")) };
        self.summary.push(format!("  <{} blocks=\"{}\"{silent}/>", el.name, blocks.join(" ")));
        Ok(())
    }
}

/// A store error's kind as the store names it (`cycle`, `unknown_node`).
fn kind_name(e: &crate::ApplyError) -> String {
    serde_json::to_value(&e.kind).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| "store".into())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// `<link-figures>` asking which entity to keep (ECM I5), as markup.
fn question(version: u64, a: NodeId, b: NodeId, q: &crate::composition::LinkQuestion) -> String {
    let entity = |e: &crate::composition::EntitySummary| {
        let attr = |s: &str| escape(s).replace('"', "&quot;");
        format!(
            "    <entity id=\"{}\"{}{}{} figures=\"{}\"{}/>",
            e.entity,
            e.name.as_ref().map(|n| format!(" name=\"{}\"", attr(n))).unwrap_or_default(),
            e.def.as_ref().map(|d| format!(" definition=\"{}\"", attr(d))).unwrap_or_default(),
            e.args.iter().map(|(k, v)| format!(" {k}=\"{}\"", attr(v))).collect::<String>(),
            e.figures.iter().map(|f| f.to_string()).collect::<Vec<_>>().join(" "),
            if e.ports.is_empty() { String::new() } else { format!(" ports=\"{}\"", e.ports.join(" ")) },
        )
    };
    let collisions = if q.port_collisions.is_empty() { String::new() } else { format!("\n    <port-collision names=\"{}\"/>", q.port_collisions.join(" ")) };
    format!(
        "<edit-failed applied=\"none\" version=\"{version}\">\n  <question kind=\"merge\" a=\"{a}\" b=\"{b}\">\n{}\n{}{collisions}\n    Both already picture an entity. Resend <link-figures> with keep=\"{}\" or keep=\"{}\"; the other entity is deleted and its figures move to the one kept.\n  </question>\n</edit-failed>",
        entity(&q.a),
        entity(&q.b),
        q.a.entity,
        q.b.entity
    )
}
