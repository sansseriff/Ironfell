//! The model's component verbs (component-model.md §5, ECM §5): place an
//! instance of a definition in a 2D or 3D composition, picture an entity it
//! already has in another one, and make a component from a selection, as
//! one transaction. The `<circuit>` markup does the same for schematic parts
//! (`parts::circuit_ops`); these are its counterpart outside schematics.
//!
//! ```xml
//! <make-component of="#a #b" name="pump" id="$pump"/>
//! <place def="$pump" in="#bench" x="300" y="80" name="P1" id="$p1" rate="2"/>
//! <place entity="$p1" in="#overview" x="40" y="40"/>
//! <place entity="$p1" in="#room" position="4,2,0" rotation="0,0.4,0"/>
//! <place def="std:laser" in="#bench" x="40" y="200" power="5 mW"/>
//! ```
//!
//! A `place` names a definition (`def`: an id, `std:<key>` for a standard
//! component, copied in on first use, or an earlier verb's `$alias`) or an
//! entity it already has (`entity`), and where the picture goes (`in`: a
//! composition, by id or name, or a group in one). Its `use.notation` is the
//! composition's notation unless `notation` says otherwise. A new entity
//! goes under the model root, named by `name`; any other attribute
//! (`args.k` or a bare `k`) is an argument, a value of the input's kind or
//! a `{= expr}` binding. A `make-component` makes a component of `of`
//! (plain shapes become a definition shown by its main; uses of linked
//! instances become one instance of a new definition that nests them).
//! They run inside an `<edit>` (edit.rs), which names each one (`id="$p"`).

use crate::Tree;
use crate::composition::{self, Dims};
use crate::definition::{self, Placement};
use crate::expr::Expr;
use crate::facet::{Composition, Facet, FacetKind, Name};
use crate::id::NodeId;
use crate::op::Op;
use crate::parts::El;
use crate::registry::TypeId;
use crate::value::{Slot, Value, ValueKind};
use std::collections::BTreeMap;

fn ty(n: &str) -> TypeId {
    TypeId::lookup(n).expect("registered type")
}

/// What a component verb's `id="$p"` names: the definition a verb made or placed, the
/// entity it placed (or made), and that entity's picture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Named {
    pub(crate) definition: NodeId,
    pub(crate) entity: Option<NodeId>,
    pub(crate) picture: NodeId,
}

/// Attributes of `<place>` that are not arguments.
const PLACE_ATTRS: &[&str] = &["def", "entity", "in", "x", "y", "rot", "notation", "name", "id", "size.w", "size.h"];

/// What the component verbs made: their ops, one summary line and the end
/// of its ops for each verb, and what each `as` named.
pub(crate) struct Composed {
    pub(crate) ops: Vec<Op>,
    pub(crate) lines: Vec<String>,
    pub(crate) ends: Vec<usize>,
    pub(crate) named: BTreeMap<String, Named>,
}

/// The component verbs (an edit's `<place>`s and `<make-component>`s,
/// edit.rs), run on the edit plan's scratch: each verb sees what came before
/// it (so a `<place>` can name a definition the edit creates) and its ops are
/// applied to `scratch` as it goes. A failure fails the whole plan, so a
/// half-applied scratch is thrown away.
pub(crate) fn compose_els(scratch: &mut crate::StoreCore, els: Vec<El>) -> Result<Composed, String> {
    let mut ops: Vec<Op> = Vec::new();
    let mut aliases: BTreeMap<String, Named> = BTreeMap::new();
    let mut lines = Vec::new();
    let mut ends = Vec::new();
    for (i, el) in els.iter().enumerate() {
        let at = |m: String| format!("<{}> {}: {m}", el.name, i + 1);
        // An argument's binding may read an earlier place: `$plot.x_hi`.
        let mut el = el.clone();
        let names = crate::markup::Names { nodes: BTreeMap::new(), places: aliases.iter().map(|(k, v)| (k.trim_start_matches('$').to_owned(), *v)).collect(), doc: Some(scratch.tree()) };
        for (k, v) in el.attrs.iter_mut() {
            if !PLACE_ATTRS.contains(&k.as_str()) {
                *v = crate::markup::bindings(v, &names).map_err(at)?;
            }
        }
        drop(names);
        let el = &el;
        let (new, line, named) = match el.name.as_str() {
            "place" => place(scratch, el, &aliases).map_err(at)?,
            "make-component" => make(scratch, el, &aliases).map_err(at)?,
            other => return Err(format!("<{other}>: these verbs are place and make-component")),
        };
        scratch
            .apply(crate::TransactionInput { label: "scratch".into(), actor: crate::Actor::Model, ts: 0, idempotency_key: None, ops: new.clone(), exact: false })
            .map_err(|e| at(e.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")))?;
        ops.extend(new);
        if let Some(a) = el.attr("id") {
            aliases.insert(a.to_owned(), named);
        }
        lines.push(line);
        ends.push(ops.len());
    }
    Ok(Composed { ops, lines, ends, named: aliases })
}

/// A node id as written: `#3F`, or an earlier verb's `$alias` through `pick`.
fn node(doc: Tree<'_>, raw: &str, aliases: &BTreeMap<String, Named>, pick: impl Fn(&Named) -> Option<NodeId>, what: &str) -> Result<NodeId, String> {
    if raw.starts_with('$') {
        let named = aliases.get(raw).ok_or_else(|| format!("{raw} is not named by an earlier component verb (id=\"{raw}\"); place what you name after it"))?;
        return pick(named).ok_or_else(|| format!("{raw} names no {what}"));
    }
    let id: NodeId = raw.parse().map_err(|_| format!("{raw:?} is not a node id"))?;
    doc.live(id).map(|_| id).ok_or_else(|| format!("{raw} is not a live node"))
}

fn name_of(doc: Tree<'_>, id: NodeId) -> Option<String> {
    doc.get::<Name>(id)?.text.constant()?.as_str().map(str::to_owned)
}

/// Another picture of `entity` on `page` at `at` (`EN-21`, the Inspector's
/// "Show on this page"): `<place entity=… in=…>` for a person. The page's
/// notation picks the template. Answers the ops and the new picture.
pub fn picture_ops(doc: Tree<'_>, entity: NodeId, page: NodeId, at: [f64; 2]) -> Result<(Vec<Op>, NodeId), String> {
    let comp = composition::composition_of(doc, page).filter(|&c| c == page).ok_or_else(|| format!("{page} is not a page"))?;
    crate::expand::linked_definition(doc, entity).ok_or("Only an instance of a definition can be pictured again; this entity has no definition")?;
    let notation = doc.get::<Composition>(comp).and_then(|c| c.notation.constant()).and_then(|v| v.as_str()).unwrap_or("free").to_owned();
    let mut ops = definition::place_figures(doc, entity, &notation, Some(page), last(doc, page)).map_err(|e| format!("{e}: this page's notation is {notation}"))?;
    let mut picture = None;
    for op in ops.iter_mut() {
        if let Op::Create { id, ty: t, facets, .. } = op
            && t.name() == "use"
        {
            picture.get_or_insert(*id);
            for f in facets.iter_mut() {
                if let Facet::Transform3d(tr) = f {
                    tr.x = Slot::Const(Value::Number(at[0]));
                    tr.y = Slot::Const(Value::Number(at[1]));
                }
                if let Facet::Transform2d(tr) = f {
                    tr.x = Slot::Const(Value::Number(at[0]));
                    tr.y = Slot::Const(Value::Number(at[1]));
                }
            }
        }
    }
    Ok((ops, picture.ok_or("the definition's template made no picture")?))
}

/// The last authored child's order key under `parent`.
fn last(doc: Tree<'_>, parent: NodeId) -> Option<crate::order::OrderKey> {
    doc.children(parent).iter().filter(|c| !c.is_expanded()).filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max()
}

/// One argument's slot: a `{= expr}` binding, or a constant of the kind
/// the input's default has.
/// `$self.k` in a binding is the entity being placed's argument `k`
/// (`#entity.args.k`), so one argument can read another (plot.md §10 Q4).
fn arg_slot(kind: ValueKind, raw: &str, entity: NodeId) -> Result<Slot, String> {
    let t = raw.trim();
    if let Some(e) = t.strip_prefix("{=").and_then(|r| r.strip_suffix('}')) {
        let e = e.trim().replace("$self.", &format!("{entity}.args."));
        return Expr::parse(&e).map(Slot::bound).map_err(|err| format!("{raw:?}: {err}"));
    }
    let v = match kind {
        // One value is a series of one.
        ValueKind::Series => match Value::parse_series(t) {
            Some(s) => s.map_err(|e| format!("{raw:?}: {e}"))?,
            None => match Value::parse_quantity(t).ok().or_else(|| t.parse::<f64>().ok().map(Value::Number)).and_then(|v| v.as_quantity()) {
                Some((si, dim)) => Value::series(vec![si], dim),
                None => return Err(format!("{raw:?}: expected numbers, then an optional unit (400 450 500 nm), or {{= range(…)}}")),
            },
        },
        ValueKind::Enum => Value::Enum(t.to_owned()),
        ValueKind::Color => hex_color(t).ok_or_else(|| format!("{raw:?}: expected a colour, #rrggbb or #rrggbbaa, or {{= rgb(…)}}"))?,
        ValueKind::Number if t.eq_ignore_ascii_case("nan") || t == "auto" => Value::Number(f64::NAN),
        ValueKind::Number => Value::Number(t.parse().map_err(|_| format!("{raw:?}: expected a number"))?),
        ValueKind::Bool => Value::Bool(match t {
            "true" => true,
            "false" => false,
            _ => return Err(format!("{raw:?}: expected true or false")),
        }),
        ValueKind::Str => Value::Str(raw.to_owned()),
        ValueKind::Quantity => Value::parse_quantity(t)?,
        ValueKind::Ref => Value::Ref(t.parse().map_err(|_| format!("{raw:?}: expected a node, #id"))?),
        ValueKind::Asset => Value::Asset(crate::value::AssetRef::parse(t).ok_or_else(|| format!("{raw:?}: expected a content hash, 64 lowercase hex digits"))?),
        _ => Value::parse_quantity(t).or_else(|_| t.parse::<f64>().map(Value::Number)).unwrap_or_else(|_| Value::Str(raw.to_owned())),
    };
    Ok(Slot::Const(v))
}

/// `#rrggbb` or `#rrggbbaa`.
pub(crate) fn hex_color(t: &str) -> Option<Value> {
    let h = t.strip_prefix('#')?;
    if !matches!(h.len(), 6 | 8) || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let ch = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|b| b as f32 / 255.0);
    Some(Value::Color([ch(0)?, ch(2)?, ch(4)?, if h.len() == 8 { ch(6)? } else { 1.0 }]))
}

fn place(store: &crate::StoreCore, el: &El, aliases: &BTreeMap<String, Named>) -> Result<(Vec<Op>, String, Named), String> {
    let doc = store.tree();
    let parent = {
        let raw = el.need("in")?;
        if raw.starts_with('#') || raw.starts_with('$') { node(doc, raw, aliases, |n| Some(n.picture), "picture")? } else { crate::parts::sheet_named(doc, raw)? }
    };
    let comp = composition::composition_of(doc, parent).ok_or_else(|| format!("{parent} is not in a composition"))?;
    let comp_notation = doc.get::<Composition>(comp).and_then(|c| c.notation.constant()).and_then(|v| v.as_str()).unwrap_or("free").to_owned();
    let notation = el.attr("notation").map_or(comp_notation, str::to_owned);
    let three = composition::dims(doc, comp) == Some(Dims::Three);
    let triples = [("position", ["x", "y", "z"]), ("rotation", ["rx", "ry", "rz"]), ("scale", ["sx", "sy", "sz"])];
    if three && ["x", "y", "rot"].iter().any(|k| el.attr(k).is_some()) {
        return Err("use position, rotation and scale triples to place in 3D".into());
    }
    let (x, y, rot) = (el.num("x")?, el.num("y")?, el.num("rot")?.to_radians());

    let mut ops = Vec::new();
    // The document as the ops so far leave it: the store's own until one is
    // pushed (a library, a model or a standard definition made first), so
    // a placement copies the document only then (`EN-9`).
    let mut scratch: std::borrow::Cow<'_, crate::document::Document> = std::borrow::Cow::Borrowed(store.authored());
    let stamp = scratch.version().next();
    let mut push = |scratch: &mut std::borrow::Cow<'_, crate::document::Document>, new: Vec<Op>| -> Result<(), String> {
        for op in &new {
            crate::op::apply_op_to(scratch.to_mut(), 0, op, stamp).map_err(|e| e.message)?;
        }
        ops.extend(new);
        Ok(())
    };
    let root = |scratch: &mut std::borrow::Cow<'_, crate::document::Document>, push: &mut dyn FnMut(&mut std::borrow::Cow<'_, crate::document::Document>, Vec<Op>) -> Result<(), String>, t: &str| -> Result<NodeId, String> {
        if let Some(r) = crate::standard::root_of(Tree::authored_only(scratch), t) {
            return Ok(r);
        }
        let r = scratch.next_id();
        let order = crate::standard::after_last(Tree::authored_only(scratch), None);
        push(scratch, vec![Op::Create { id: r, ty: ty(t), parent: None, order, facets: vec![] }])?;
        Ok(r)
    };

    let (existing, def) = if let Some(raw) = el.attr("entity") {
        if el.attr("def").is_some() {
            return Err("give def (a new instance) or entity (another picture of one), not both".into());
        }
        let e = node(doc, raw, aliases, |n| n.entity, "entity")?;
        let def = crate::expand::linked_definition(doc, e).ok_or_else(|| {
            format!("{e} is not a linked instance of a definition; to picture a plain entity, draw the shape and join it with <link-figures>")
        })?;
        (Some(e), def)
    } else {
        let raw = el.need("def").map_err(|_| "<place> needs def (a definition, or std:<key>) or entity".to_owned())?;
        let def = if let Some(key) = raw.strip_prefix("std:") {
            match crate::standard::find(Tree::authored_only(&scratch), key) {
                Some(d) => d,
                None => {
                    let library = root(&mut scratch, &mut push, "library")?;
                    let order = crate::standard::after_last(Tree::authored_only(&scratch), Some(library));
                    let first = scratch.next_id().raw();
                    let (def_ops, d) = crate::standard::definition_ops(key, library, order, first).map_err(|e| {
                        format!("{e}; standard components: {}", crate::standard::ENTRIES.iter().map(|e| format!("std:{}", e.key)).collect::<Vec<_>>().join(", "))
                    })?;
                    push(&mut scratch, def_ops)?;
                    d
                }
            }
        } else {
            let d = if !raw.starts_with('#') && !raw.starts_with('$') {
                let def_ty = ty("definition");
                let tree = Tree::authored_only(&scratch);
                tree.nodes_of_type(def_ty)
                    .find(|&id| !id.is_session() && name_of(tree, id).as_deref() == Some(raw))
                    .ok_or_else(|| format!("no component {raw:?}; iron.library.list() names them"))?
            } else {
                node(doc, raw, aliases, |n| Some(n.definition), "definition")?
            };
            if doc.live(d).is_none_or(|n| n.ty.name() != "definition") {
                return Err(format!("{raw} is not a definition"));
            }
            d
        };
        (None, def)
    };
    let fresh = existing.is_none();
    let (entity, inst) = if let Some(entity) = existing {
        // Nothing is pushed on this branch, so the store's own tree reads
        // as the scratch would, copies included: the entity may be a copy,
        // nested in another instance.
        (entity, definition::place_figures(doc, entity, &notation, Some(parent), last(doc, parent))?)
    } else {
        let model = root(&mut scratch, &mut push, "model")?;
        let name = match el.attr("name") {
            Some(n) => n.to_owned(),
            None => name_of(Tree::authored_only(&scratch), def).unwrap_or_else(|| "component".into()),
        };
        let place = Placement { entity_parent: Some(model), entity_after: last(Tree::authored_only(&scratch), model), figure_parent: Some(parent), figure_after: last(Tree::authored_only(&scratch), parent) };
        definition::instantiate(Tree::authored_only(&scratch), def, &notation, &name, &place)?
    };
    // A sized picture's box: `w`/`h` (unless the definition has inputs of
    // those names, which they then set) or `size.w`/`size.h`.
    let input_names: Vec<&str> = definition::inputs_of(Tree::authored_only(&scratch), def)?.iter().map(|i| i.name).collect();
    let size_word = |k: &str| -> Option<&str> {
        if input_names.contains(&k) {
            return None;
        }
        el.attr(k)
    };
    let box_w = el.attr("size.w").or_else(|| size_word("w"));
    let box_h = el.attr("size.h").or_else(|| size_word("h"));
    let as_size = |k: &str, v: Option<&str>| -> Result<Option<f64>, String> {
        v.map(|v| v.trim().trim_end_matches("px").trim().parse::<f64>().map_err(|_| format!("{k}={v:?} is not a number"))).transpose()
    };
    let (box_w, box_h) = (as_size("w", box_w)?, as_size("h", box_h)?);
    let mut sized = false;
    let mut inst = inst;
    let mut picture = None;
    for op in inst.iter_mut() {
        let Op::Create { id, ty: t, facets, .. } = op else { continue };
        if t.name() != "use" {
            continue;
        }
        picture = Some(*id);
        for f in facets.iter_mut() {
            if let Facet::Transform2d(tr) = f {
                tr.x = Slot::Const(Value::Number(x));
                tr.y = Slot::Const(Value::Number(y));
                tr.rot = Slot::Const(Value::Number(rot));
            }
            if let Facet::Transform3d(_) = f {
                for (key, axes) in triples {
                    let Some(raw) = el.attr(key) else { continue };
                    let triple = crate::markup::slot(ValueKind::Vec3, raw, &Default::default());
                    let Ok(Slot::Const(Value::Vec3(values))) = triple else {
                        return Err(format!("{key} needs three numbers"));
                    };
                    for (axis, v) in axes.into_iter().zip(values) {
                        if !v.is_finite() { return Err(format!("{key} needs finite numbers")); }
                        f.set(axis, Slot::Const(Value::Number(v))).expect("axis");
                    }
                }
            }
            if let Facet::Size(s) = f {
                sized = true;
                if let Some(w) = box_w {
                    s.w = Slot::Const(Value::Number(w));
                }
                if let Some(h) = box_h {
                    s.h = Slot::Const(Value::Number(h));
                }
            }
        }
    }
    if !sized && (box_w.is_some() || box_h.is_some()) {
        return Err(format!("{def}'s template has no size, so its picture cannot be given w or h; give the template a size (size.w, size.h) and bind its parts to it"));
    }
    let picture = picture.ok_or("no picture placed")?;
    // How the picture sits in a layout group it is placed in
    // (`layout_item.w="fill"`).
    let mut item = FacetKind::LayoutItem.default_facet();
    let mut has_item = false;
    for (k, v) in &el.attrs {
        let Some(field) = k.strip_prefix("layout_item.") else { continue };
        let v = v.trim();
        let value = v.parse::<f64>().map(Value::Number).unwrap_or_else(|_| match v {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ => Value::Enum(v.to_owned()),
        });
        item.set(field, Slot::Const(value)).map_err(|e| format!("{k}={v:?}: {e}"))?;
        has_item = true;
    }
    if has_item && let Some(Op::Create { facets, .. }) = inst.iter_mut().find(|op| matches!(op, Op::Create { id, .. } if *id == picture)) {
        facets.push(item);
    }
    if let Some(slot_name) = el.attr("slot.name")
        && let Some(Op::Create { facets, .. }) = inst.iter_mut().find(|op| matches!(op, Op::Create { id, .. } if *id == picture))
    {
        let mut s = FacetKind::Slot.default_facet();
        s.set("name", Slot::Const(Value::Str(slot_name.to_owned()))).map_err(|e| format!("slot.name={slot_name:?}: {e}"))?;
        facets.push(s);
    }
    // Nothing reads the scratch after this, and the plan's own apply checks
    // these ops: added, not applied to a copy of the document (`EN-9`).
    ops.extend(inst);

    // Arguments: `args.k` or a bare `k`, each an input of the definition.
    let inputs = definition::inputs_of(Tree::authored_only(&scratch), def)?;
    let mut sets = Vec::new();
    for (k, v) in &el.attrs {
        if PLACE_ATTRS.contains(&k.as_str()) || (three && triples.iter().any(|(name, _)| name == k)) || k.starts_with("layout_item.") || k == "slot.name" || (matches!(k.as_str(), "w" | "h") && !input_names.contains(&k.as_str())) {
            continue;
        }
        let name = k.strip_prefix("args.").unwrap_or(k);
        let input = inputs.iter().find(|i| i.name == name).ok_or_else(|| {
            let declared: Vec<&str> = inputs.iter().map(|i| i.name).collect();
            format!("{def} has no input {name:?} ({})", if declared.is_empty() { "it has none".to_owned() } else { declared.join(", ") })
        })?;
        if !fresh {
            return Err(format!("{name}=…: set an existing entity's arguments with <set id=\"{entity}\" args.{name}=…/>"));
        }
        // The declared type says how to read the text (types-and-units.md);
        // a NaN default ("auto") takes a quantity as well as a number.
        use crate::types::Base;
        let declared = match &input.ty.base {
            _ if v.trim() == "auto" && input.ty.auto => None,
            Base::Choice(_) => Some(ValueKind::Enum),
            Base::Color => Some(ValueKind::Color),
            Base::Text => Some(ValueKind::Str),
            Base::Bool => Some(ValueKind::Bool),
            Base::Series(_) => Some(ValueKind::Series),
            Base::Node => Some(ValueKind::Ref),
            // Declared `any`: the text says what it is, not the default.
            Base::Any if input.declared => Some(ValueKind::Any),
            Base::Quantity { .. } | Base::Like(_) if Value::parse_quantity(v.trim()).is_ok() => Some(ValueKind::Quantity),
            _ => None,
        };
        // A colour token (`@series-2`) is a binding to it.
        if v.trim().starts_with('@') {
            let slot = Expr::parse(v.trim()).map(Slot::bound).map_err(|e| format!("{name}: {e}"))?;
            sets.push(Op::Set { id: entity, path: format!("args.{name}").parse().map_err(|e| format!("args.{name}: {e:?}"))?, slot });
            continue;
        }
        let kind = declared.unwrap_or(if matches!(input.default, Value::Number(x) if x.is_nan()) && Value::parse_quantity(v.trim()).is_ok() { ValueKind::Quantity } else { input.kind });
        let slot = arg_slot(kind, v, entity).map_err(|e| format!("{name}: {e}"))?;
        sets.push(Op::Set { id: entity, path: format!("args.{name}").parse().map_err(|e| format!("args.{name}: {e:?}"))?, slot });
    }
    ops.extend(sets);

    let line = format!("  <placed entity=\"{entity}\" use=\"{picture}\" in=\"{comp}\" definition=\"{def}\" notation=\"{notation}\"/>");
    Ok((ops, line, Named { definition: def, entity: Some(entity), picture }))
}

fn make(store: &crate::StoreCore, el: &El, aliases: &BTreeMap<String, Named>) -> Result<(Vec<Op>, String, Named), String> {
    let doc = store.tree();
    let of = el.need("of")?;
    let selection = of.split_whitespace().map(|raw| node(doc, raw, aliases, |n| Some(n.picture), "picture")).collect::<Result<Vec<_>, _>>()?;
    if selection.is_empty() {
        return Err("of=\"…\" lists no nodes".into());
    }
    let name = el.attr("name").filter(|n| !n.trim().is_empty()).unwrap_or("component");
    let (made, tx) = store.make_component(&selection, name, crate::Actor::Model)?;
    // From plain shapes the picture is the definition's main, which figures
    // no entity; from instances it is the new instance's use.
    let main = made.entity == made.picture;
    let line = if main {
        format!("  <made definition=\"{}\" main=\"{}\"/>", made.definition, made.picture)
    } else {
        format!("  <made definition=\"{}\" entity=\"{}\" use=\"{}\"/>", made.definition, made.entity, made.picture)
    };
    Ok((tx.ops, line, Named { definition: made.definition, entity: (!main).then_some(made.entity), picture: made.picture }))
}
