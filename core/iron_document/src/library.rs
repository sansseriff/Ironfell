//! The component library as the agent reads it (bitter-lesson plan 1,
//! `BL-1`): a catalogue of what can be placed, and each definition's
//! interface as a TypeScript section generated from its port specs, so an
//! agent composes library parts instead of drawing them.

use crate::facet::{Name, Port};
use crate::types::Type;
use crate::{NodeId, StoreCore, Tree};
use serde::Serialize;

/// One placeable definition: `std:<key>`, or a document definition's id.
#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub name: String,
    pub title: String,
    pub about: String,
}

fn text(doc: Tree<'_>, id: NodeId) -> Option<String> {
    doc.get::<Name>(id).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned)
}

/// The standard components, then the document's own definitions.
pub fn catalogue(doc: Tree<'_>) -> Vec<Item> {
    let mut out: Vec<Item> = crate::standard::ENTRIES.iter().map(|e| Item { name: format!("std:{}", e.key), title: e.name.to_owned(), about: e.about.to_owned() }).collect();
    out.extend(crate::standard::MODULES.iter().map(|m| Item { name: format!("std:{}", m.0), title: m.0.to_owned(), about: format!("code to import: {}", m.2.lines().filter_map(|l| l.strip_prefix("export const ")?.split([' ', '=']).next()).collect::<Vec<_>>().join(", ") + "; " + m.1) }));
    if let Some(library) = crate::standard::root_of(doc, crate::standard::LIBRARY) {
        for &m in doc.children(library).iter().filter(|m| doc.ty_of(**m).is_some_and(|t| t.name() == "code_model")) {
            out.push(Item { name: m.to_string(), title: text(doc, m).unwrap_or_default(), about: "this document's own code to import".into() });
        }
    }
    let imported = |d: NodeId| doc.get::<crate::facet::Import>(d).and_then(|i| i.source.constant()).and_then(|v| v.as_str()).is_some_and(|s| s.starts_with("std:"));
    if let Some(def) = crate::TypeId::lookup("definition") {
        for d in doc.nodes_of_type(def).filter(|d| !d.is_expanded() && !d.is_session() && !imported(*d)) {
            out.push(Item { name: d.to_string(), title: text(doc, d).unwrap_or_default(), about: "this document's own component".into() });
        }
    }
    out
}

/// One port as `describe` writes it.
struct PortLine {
    name: String,
    ty: String,
    default: Option<String>,
    show: String,
    group: String,
}

fn ports(doc: Tree<'_>, def: NodeId) -> (Vec<PortLine>, Vec<PortLine>) {
    let (mut ins, mut outs) = (Vec::new(), Vec::new());
    for &c in doc.children(def).iter() {
        let (Some(p), Some(name)) = (doc.get::<Port>(c), text(doc, c)) else { continue };
        let s = |slot: &crate::Slot| slot.constant().and_then(|v| v.as_str()).unwrap_or("").to_owned();
        let declared = Type::parse(&s(&p.datatype)).unwrap_or(Type::ANY);
        let default = p.signal.constant();
        let ty = if !declared.is_loose() {
            declared.typescript()
        } else {
            match default {
                Some(crate::Value::Ref(_)) => "NodeRef".into(),
                Some(v) => Type::of_value(v).typescript(),
                None => "any".into(),
            }
        };
        let shown = |v: &crate::Value| {
            let t = match v {
                crate::Value::Number(x) if x.is_nan() => "auto".to_owned(),
                crate::Value::Ref(_) => "none".to_owned(),
                crate::Value::Str(t) => format!("'{t}'"),
                crate::Value::List(l) if l.is_empty() => "[]".to_owned(),
                v => v.to_string(),
            };
            if t.chars().count() > 40 { format!("{}…", t.chars().take(37).collect::<String>()) } else { t }
        };
        let line = PortLine { name, ty, default: default.map(shown), show: s(&p.show), group: s(&p.group) };
        if s(&p.dir) == "out" { outs.push(line) } else { ins.push(line) }
    }
    (ins, outs)
}

/// The definition `name` names: `std:<key>` (built apart when the
/// document has none yet), a definition's id, or its name.
fn resolve(store: &StoreCore, name: &str) -> Result<(Option<StoreCore>, NodeId), String> {
    let doc = store.tree();
    if let Some(key) = name.strip_prefix("std:") {
        return match crate::standard::find(doc, key) {
            Some(d) => Ok((None, d)),
            None => crate::standard::scratch_definition(key).map(|(s, d)| (Some(s), d)),
        };
    }
    let def = crate::TypeId::lookup("definition").ok_or("no definition type")?;
    let found = name.parse::<NodeId>().ok().filter(|d| doc.ty_of(*d) == Some(def)).or_else(|| doc.nodes_of_type(def).find(|d| text(doc, *d).as_deref() == Some(name)));
    found.map(|d| (None, d)).ok_or_else(|| format!("no component {name:?}; iron.library.list() names them"))
}

/// `name`'s interface as a TypeScript section: its inputs (common ones
/// first, `show="settings"` ones under advanced), its outputs, and an
/// example placement.
pub fn describe(store: &StoreCore, name: &str) -> Result<String, String> {
    // A module of the document's by its id, as `catalogue` lists it.
    if let Some(n) = name.parse::<NodeId>().ok().filter(|&n| {
        let doc = store.tree();
        let of = |n: NodeId, ty: &str| doc.ty_of(n).is_some_and(|t| t.name() == ty);
        of(n, "code_model") && doc.parent_of(n).is_some_and(|p| of(p, "library"))
    }) {
        let source = store.resolved(n, crate::LeafPath { facet: crate::FacetKind::Query, field: "source" });
        return Ok(format!("// import {{ … }} from '{}'\n{}", text(store.tree(), n).unwrap_or_default(), source.as_ref().and_then(crate::Value::as_str).unwrap_or_default()));
    }
    if let Some(source) = crate::imports::exported(store.tree(), name).filter(|_| !crate::standard::ENTRIES.iter().any(|e| name.strip_prefix("std:") == Some(e.key))) && resolve(store, name).is_err() {
        return Ok(format!("// import {{ … }} from '{name}'\n{source}"));
    }
    let (scratch, def) = resolve(store, name)?;
    let doc = scratch.as_ref().map_or_else(|| store.tree(), |s| s.tree());
    let title = text(doc, def).unwrap_or_else(|| name.to_owned());
    let pascal: String = title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect();
    let entry = name.strip_prefix("std:").and_then(|k| crate::standard::ENTRIES.iter().find(|e| e.key == k));
    let (ins, outs) = ports(doc, def);
    let mut out = format!("/** {name}: {} */\ninterface {pascal}Inputs {{\n", entry.map_or(title.as_str(), |e| e.about));
    let line = |p: &PortLine| format!("  {}?: {};{}\n", p.name, p.ty, p.default.as_ref().map_or(String::new(), |d| format!("  // default {d}")));
    let mut group = String::new();
    for p in ins.iter().filter(|p| p.show != "settings") {
        if !p.group.is_empty() && p.group != group {
            group = p.group.clone();
            out.push_str(&format!("  // {group}\n"));
        }
        out.push_str(&line(p));
    }
    let advanced: Vec<&PortLine> = ins.iter().filter(|p| p.show == "settings").collect();
    if !advanced.is_empty() {
        out.push_str("  // advanced\n");
        for p in advanced {
            out.push_str(&line(p));
        }
    }
    out.push_str("}\n");
    if !outs.is_empty() {
        out.push_str(&format!("interface {pascal}Outputs {{ {} }}  // read one: placed.out('name')\n", outs.iter().map(|p| format!("{}: {}", p.name, if p.ty == "any" { "number" } else { &p.ty })).collect::<Vec<_>>().join("; ")));
    }
    out.push_str(&format!("// {}\n", entry.map_or_else(|| format!("tx.place('{name}', page, {{ x, y, inputs: {{ … }} }});"), |e| e.example.replace('\n', "\n// "))));
    // Include source so the agent can read and extend parts without probing (`BL-21`).
    if let Some(key) = name.strip_prefix("std:")
        && let Some((source, _, kernels)) = crate::standard::component(key)
    {
        out.push_str(&format!("\n// --- source ({key}.component.js) ---\n{source}"));
        for &kname in kernels {
            if let Some(js) = crate::standard::kernel(kname) {
                out.push_str(&format!("\n// --- kernel ({kname}.js) ---\n{js}"));
            }
        }
    } else {
        // A document definition has no source module. Report authored
        // bindings with stable ids, without expanding instances or rows.
        let tree = store.agent_tree(&crate::agent_api::TreeQuery {
            scope: Some(def.to_string()), depth: None, include_derived: false,
            leaves: crate::agent_api::Leaves::Only(vec!["-query.source".into()]),
            authored_only: true, limit: None,
        })?;
        out.push_str("\n// --- authored parts ---\n");
        for part in tree.nodes {
            let props: serde_json::Map<_,_> = part.leaves.into_iter().map(|(k,l)| (k,l.authored)).collect();
            let data = serde_json::json!({"id":part.id,"type":part.ty,"name":part.name,"parent":part.parent,"props":props,"entity":part.entity});
            out.push_str(&format!("{data}\n"));
        }
        if tree.truncated { out.push_str("// More parts available via iron.tree\n"); }
        for d in doc.descendants(def) {
            if let Some(q) = doc.get::<crate::facet::Query>(d)
                && let Some(src) = q.source.constant().and_then(|v| v.as_str())
                && !src.is_empty()
            {
                let kname = text(doc, d).unwrap_or_else(|| d.to_string());
                out.push_str(&format!("\n// --- kernel ({kname}, {d}) ---\n{src}\n"));
            }
        }
    }
    Ok(out)
}
