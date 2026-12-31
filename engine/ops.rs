//! Document operations the shell and SDK call that need no renderer. Each
//! reads or commits through the Store. Hosts only route to them.
use super::{NodeId, Store, document, json};
use serde_json::Value as Json;

use crate::host::timestamp;
fn fail(e: impl ToString) -> String {
    json!({"ok": false, "error": e.to_string()}).to_string()
}
fn inspector_targets(node: &str, options: &Json) -> Result<Vec<NodeId>, String> {
    document::inspector_targets(node, options)
}

/// None when `name` is not one of these operations.
pub(super) fn call(store: &mut Store, name: &str, args: &[Json]) -> Option<Result<String, String>> {
    fn at<T: serde::de::DeserializeOwned>(args: &[Json], i: usize) -> Result<T, String> {
        serde_json::from_value(args[i].clone()).map_err(|e| format!("argument {i}: {e}"))
    }
    let expected = match name {
        "fonts" => 0,
        "font_previews" | "table" | "netlist" | "netlists" | "computed" | "detach"
        | "export_svg" | "reset_state" | "port_candidates" | "narrative_read"
        | "narrative_targets" => 1,
        "author" | "text_style" | "text_point" | "narrative_markdown" => 2,
        "table_edit" | "narrative_create" | "narrative_end" => 3,
        "link" => 4,
        "narrative_edit" => 5,
        _ => return None,
    };
    if args.len() != expected {
        return Some(Err(format!(
            "expected {expected} arguments, got {}",
            args.len()
        )));
    }
    let mut run = || -> Result<String, String> {
        let s = |i| at::<String>(args, i);
        Ok(match name {
            "fonts" => fonts(),
            "font_previews" => font_previews(at(args, 0)?),
            "table" => table(store, s(0)?),
            "netlist" => netlist(store, s(0)?),
            "netlists" => netlists(store, at(args, 0)?),
            "computed" => computed(store, s(0)?),
            "detach" => detach(store, s(0)?),
            "export_svg" => export_svg(store, s(0)?),
            "reset_state" => reset_state(store, s(0)?),
            "port_candidates" => port_candidates(store, s(0)?),
            "narrative_read" => narrative_read(store, s(0)?),
            "narrative_markdown" => narrative_markdown(store, s(0)?, at(args, 1)?),
            "narrative_end" => narrative_end(store, s(0)?, s(1)?, s(2)?),
            "narrative_targets" => narrative_targets(store, s(0)?),
            "author" => author(store, s(0)?, s(1)?),
            "text_style" => text_style(store, s(0)?, s(1)?),
            "text_point" => text_point(store, s(0)?, s(1)?)?,
            "table_edit" => table_edit(store, s(0)?, s(1)?, s(2)?),
            "narrative_create" => narrative_create(store, s(0)?, s(1)?, s(2)?),
            "link" => link(store, s(0)?, s(1)?, s(2)?, s(3)?),
            "narrative_edit" => narrative_edit(store, s(0)?, s(1)?, s(2)?, s(3)?, s(4)?),
            _ => unreachable!(),
        })
    };
    Some(run())
}

/// Every node id a command's arguments name (`#…`), at any depth: what it
/// acts on. Other strings (a table cell, a state's name) are not ids.
fn named_nodes(args: &Json) -> Vec<NodeId> {
    match args {
        Json::String(s) if s.starts_with('#') => s.parse().into_iter().collect(),
        Json::String(_) => Vec::new(),
        Json::Array(xs) => xs.iter().flat_map(named_nodes).collect(),
        Json::Object(m) => m.values().flat_map(named_nodes).collect(),
        _ => Vec::new(),
    }
}

/// Component authoring from the UI (component-authoring.md): one entry for
/// its verbs, each one transaction. `args` is a JSON object:
///
/// - `add_port {main, x, y, dir?, follow?}`: a port on a main at (x, y) in
///   the main's space;
/// - `add_input {def, name, default?}`: a setting;
/// - `edit_port {spec, patch}`: `author::PortPatch`;
/// - `create-control {ids, x?, y?}`: siblings under a control at the chosen pivot;
/// - `place-pivot {node, x, y}`: relocate a static control without moving its contents;
/// - `connect {a, b}`: two ports, by a line;
/// - `add_empty {parent, x, y}`: an empty in `parent` (a main: its definition).
fn author(store: &mut Store, verb: String, args: String) -> String {
    let mut run = || -> Result<Json, String> {
        use iron_document::author;
        let a: Json = serde_json::from_str(&args).map_err(|e| e.to_string())?;
        let id = |k: &str| -> Result<NodeId, String> {
            a.get(k)
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("{k} missing"))?
                .parse()
                .map_err(|e| format!("{k}: {e}"))
        };
        let num = |k: &str| a.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        // A command authors from values: current ones, not stale (§8.9).
        // The pages of the nodes it names are brought up to date (`EN-9`).
        store.pull_nodes(&named_nodes(&a));
        let doc = store.tree();
        if verb == "attachment_info" {
            let target = id("target")?;
            let main = target.path()[0];
            let template = iron_document::expand::main_template(doc, main)
                .ok_or("Select a main component or one of its parts")?;
            let name = |n| {
                doc.get::<iron_document::facet::Name>(n)
                    .and_then(|v| v.text.constant())
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_owned()
            };
            let shown = |n| NodeId::expanded(main, n).unwrap().to_string();
            let controls: Vec<_> = doc.descendants(template).into_iter().filter(|&n| !n.is_expanded() && doc.live(n).is_some_and(|v| v.ty.name() == "empty")).map(|n| json!({"id": shown(n), "name": name(n), "port": doc.get::<iron_document::facet::Anchor>(n).is_some()})).collect();
            let paths: Vec<_> = doc.descendants(template).into_iter().filter(|&n| !n.is_expanded() && doc.live(n).is_some_and(|v| v.ty.name() == "path")).map(|n| {
                let points: Vec<_> = iron_document::contour::contours(&*store, n).into_iter().flat_map(|c| c.points).enumerate().map(|(i, (p, _))| {
                    let attachment = doc.get::<iron_document::facet::Attachment>(p).map(|v| json!({"control": v.control.constant().and_then(|v| v.as_ref()).map(shown), "dx": store.resolved(p, "attachment.dx".parse().unwrap()).and_then(|v| v.as_f64()), "dy": store.resolved(p, "attachment.dy".parse().unwrap()).and_then(|v| v.as_f64())}));
                    json!({"id": shown(p), "index": i + 1, "attachment": attachment})
                }).collect();
                json!({"id": shown(n), "name": name(n), "packed": iron_document::contour::packed(doc, n).is_some(), "points": points})
            }).collect();
            return Ok(
                json!({"ok": true, "main": main.to_string(), "name": name(main), "controls": controls, "paths": paths}),
            );
        }
        // Make clips a behaviour (promote.rs, `EN-22`): `dry` plans it and
        // says what it would do, or why not; otherwise it is applied.
        // Without `clips`, every clip on the instance's parts.
        if verb == "promote" {
            use iron_document::promote;
            let entity = id("entity")?;
            let words = |k: &str| {
                a.get(k)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            };
            let all = promote::clips_of(doc, entity);
            let clips: Vec<NodeId> = match a.get("clips").and_then(|v| v.as_array()) {
                Some(xs) => xs.iter().filter_map(|x| x.as_str()?.parse().ok()).collect(),
                None => all.clone(),
            };
            let name = |n: NodeId| {
                doc.get::<iron_document::facet::Name>(n)
                    .and_then(|x| x.text.constant())
                    .and_then(|v| v.as_str())
                    .map_or_else(|| n.to_string(), str::to_owned)
            };
            let listed: Vec<_> = all.iter().map(|&c| json!({"id": c.to_string(), "name": name(c), "prop": doc.get::<iron_document::facet::Clip>(c).and_then(|x| x.prop.constant()).and_then(|v| v.as_str()).map(str::to_owned)})).collect();
            let ask = promote::Ask {
                entity,
                clips,
                machine: a
                    .get("machine")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_owned(),
                states: words("states"),
                at: words("at").iter().filter_map(|w| w.parse().ok()).collect(),
                inputs: Vec::new(),
            };
            let plan = match promote::plan(doc, &ask) {
                Ok(p) => p,
                Err(e) if a.get("dry").and_then(|v| v.as_bool()).unwrap_or(false) => {
                    return Ok(
                        json!({"ok": true, "instance": name(entity), "clips": listed, "error": e}),
                    );
                }
                Err(e) => return Err(e),
            };
            let summary = json!({"ok": true, "instance": name(entity), "clips": listed, "definition": plan.definition.to_string(), "component": name(plan.definition), "states": plan.states, "stops": plan.stops, "changes": plan.changes.iter().map(|&c| name(c)).collect::<Vec<_>>()});
            if a.get("dry").and_then(|v| v.as_bool()).unwrap_or(false) {
                return Ok(summary);
            }
            store
                .apply(iron_document::TransactionInput {
                    label: "make it a behaviour".into(),
                    actor: iron_document::Actor::Human,
                    ts: timestamp(),
                    idempotency_key: None,
                    ops: plan.ops,
                    exact: false,
                })
                .map_err(|es| {
                    es.iter()
                        .map(|e| e.to_string())
                        .collect::<Vec<_>>()
                        .join("; ")
                })?;
            return Ok(summary);
        }
        // Pin a state on its main (session only, machines.md §6): no
        // transaction.
        // `scrub: {from, to, progress}` shows a moment of a transition on
        // the main instead (the machine panel's transition playhead).
        // The slices the timeline's selected bars and diamonds stand for
        // (machines.md §6): the editor's easing and stagger act on them.
        if verb == "selected_slices" {
            let nodes: Vec<NodeId> = a
                .get("nodes")
                .and_then(|v| v.as_array())
                .map(|xs| xs.iter().filter_map(|x| x.as_str()?.parse().ok()).collect())
                .unwrap_or_default();
            let mut out: Vec<Json> = Vec::new();
            let mut seen = std::collections::BTreeSet::new();
            for n in nodes {
                // A slice's bar or diamond stands for its tween; a part's bar
                // for all of the part's (its `with`).
                for w in iron_document::timeline_view::projected_tweens(doc, n) {
                    if seen.insert(w) {
                        let t = doc.get::<iron_document::facet::Tween>(w);
                        out.push(json!({"tween": w.to_string(), "channel": t.and_then(|t| t.channel.constant()).and_then(|v| v.as_str())}));
                    }
                }
            }
            return Ok(json!({"ok": true, "slices": out}));
        }
        if verb == "pin_state" {
            let scrub = a.get("scrub").filter(|v| v.is_object()).map(|v| {
                let t = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_owned();
                (
                    t("from"),
                    t("to"),
                    v.get("progress").and_then(|x| x.as_f64()).unwrap_or(0.0),
                )
            });
            let pin = match a.get("state").and_then(|v| v.as_str()) {
                Some(state) => Some(iron_document::machine::Pinned {
                    def: id("def")?,
                    machine: id("machine")?,
                    state: state.to_owned(),
                    scrub,
                }),
                None => None,
            };
            store.pin_state(pin);
            return Ok(json!({"ok": true}));
        }
        if verb == "add_state" {
            let def = id("def")?;
            let word = |k: &str| a.get(k).and_then(|v| v.as_str()).map(str::to_owned);
            let (ops, name) = iron_document::machine::add_named_state_ops(
                doc,
                def,
                word("first").as_deref(),
                word("name").as_deref(),
            )?;
            let label = format!("add state {name}");
            store
                .apply(iron_document::TransactionInput {
                    label,
                    actor: iron_document::Actor::Human,
                    ts: timestamp(),
                    idempotency_key: None,
                    ops,
                    exact: false,
                })
                .map_err(|es| {
                    es.iter()
                        .map(|e| e.to_string())
                        .collect::<Vec<_>>()
                        .join("; ")
                })?;
            // The new state is pinned, so the next edits shape it.
            let doc = store.tree();
            if let Some(&(machine, _)) = iron_document::machine::machines(doc, def).first() {
                store.pin_state(Some(iron_document::machine::Pinned::state(
                    def,
                    machine,
                    name.clone(),
                )));
            }
            return Ok(json!({"ok": true, "state": name}));
        }
        // A pin that a rename moves, set once the rename has applied.
        let mut repin: Option<iron_document::machine::Pinned> = None;
        let (label, ops, made): (String, Vec<iron_document::Op>, Option<NodeId>) = match verb
            .as_str()
        {
            "rename_state" => {
                let state = id("state")?;
                let ops = iron_document::machine::rename_state_ops(
                    doc,
                    state,
                    a.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                )?;
                // A pin on the old name follows the rename.
                let old = doc
                    .get::<iron_document::facet::Name>(state)
                    .and_then(|n| n.text.constant())
                    .and_then(|v| v.as_str())
                    .map(str::to_owned);
                let new = ops.iter().find_map(|o| match o {
                    iron_document::Op::Set { id, slot, .. } if *id == state => {
                        slot.constant().and_then(|v| v.as_str()).map(str::to_owned)
                    }
                    _ => None,
                });
                // A pin on the old name (of this machine) follows the rename,
                // the scrubbed transition's ends too.
                let machine = doc.live(state).and_then(|n| n.parent);
                if let (Some(old), Some(new), Some(mut pin)) =
                    (old, new, store.pinned_state().cloned())
                    && Some(pin.machine) == machine
                {
                    let swap = |s: &mut String| {
                        if *s == old {
                            *s = new.clone()
                        }
                    };
                    swap(&mut pin.state);
                    if let Some((f, t, _)) = &mut pin.scrub {
                        swap(f);
                        swap(t);
                    }
                    repin = Some(pin);
                }
                ("rename state".into(), ops, None)
            }
            // The machine panel (machines.md §6): one pair of states its own
            // timing; a channel its own slice of a transition, or not.
            "add_transition" => {
                let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
                let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
                let (ops, t) = iron_document::machine::add_transition_ops(
                    doc,
                    &read,
                    id("def")?,
                    id("machine")?,
                    &s("from"),
                    &s("to"),
                )?;
                ("add transition".into(), ops, Some(t))
            }
            // The state editor (machines.md §6): a pair's timing, edited as
            // one step (its own transition made first when it used the
            // default), or copied from another, mirrored for a reverse leg.
            "edit_pair" | "copy_timing" => {
                use iron_document::machine;
                let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
                let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
                let edit = if verb == "copy_timing" {
                    machine::copied_timing(
                        doc,
                        &read,
                        id("source")?,
                        a.get("mirrored").and_then(|v| v.as_bool()).unwrap_or(false),
                    )?
                } else {
                    let f = |v: &Json, k: &str| v.get(k).and_then(|x| x.as_f64());
                    let t =
                        |v: &Json, k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
                    machine::PairEdit {
                        ms: f(&a, "ms"),
                        ease: t(&a, "ease"),
                        name: t(&a, "name"),
                        slices: a
                            .get("slices")
                            .and_then(|v| v.as_array())
                            .map(|xs| {
                                xs.iter()
                                    .map(|x| machine::Slice {
                                        channel: t(x, "channel").unwrap_or_default(),
                                        start: f(x, "start"),
                                        end: f(x, "end"),
                                        ease: t(x, "ease"),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        follow: a
                            .get("follow")
                            .and_then(|v| v.as_array())
                            .map(|xs| {
                                xs.iter()
                                    .filter_map(|x| x.as_str().map(str::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        only: false,
                    }
                };
                let (ops, t) = machine::edit_pair_ops(
                    doc,
                    &read,
                    id("def")?,
                    id("machine")?,
                    &s("from"),
                    &s("to"),
                    &edit,
                )?;
                (
                    a.get("label")
                        .and_then(|v| v.as_str())
                        .map_or_else(|| verb.replace('_', " "), str::to_owned),
                    ops,
                    Some(t),
                )
            }
            "copy_pose" => {
                let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
                (
                    "copy look".into(),
                    iron_document::machine::copy_pose_ops(doc, &read, id("state")?, id("from")?)?,
                    None,
                )
            }
            "set_value" => {
                let channel = a.get("channel").and_then(|v| v.as_str()).unwrap_or("");
                (
                    format!("set {channel}"),
                    iron_document::machine::set_value_ops(
                        doc,
                        id("state")?,
                        channel,
                        a.get("value").and_then(|v| v.as_str()).unwrap_or(""),
                    )?,
                    None,
                )
            }
            "reset_value" => (
                "reset value".into(),
                iron_document::machine::reset_value_ops(
                    doc,
                    id("state")?,
                    a.get("channel").and_then(|v| v.as_str()).unwrap_or(""),
                )?,
                None,
            ),
            // Shared values (patches.md §3.4): one state's own, a patch
            // widened to or narrowed from a state, some values moved to
            // other states.
            "own_value" => {
                let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
                (
                    "only in this state".into(),
                    iron_document::machine::own_value_ops(
                        doc,
                        &read,
                        id("state")?,
                        a.get("channel").and_then(|v| v.as_str()).unwrap_or(""),
                    )?,
                    None,
                )
            }
            "widen" | "narrow" => {
                let state = a.get("state").and_then(|v| v.as_str()).unwrap_or("");
                (
                    format!("{verb} to {state}"),
                    iron_document::machine::widen_ops(doc, id("patch")?, state, verb == "widen")?,
                    None,
                )
            }
            "split" => {
                let fields: Vec<String> = a
                    .get("channels")
                    .and_then(|v| v.as_array())
                    .map(|xs| {
                        xs.iter()
                            .filter_map(|x| x.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                let region = iron_document::variation::Region::parse(
                    a.get("states").and_then(|v| v.as_str()).unwrap_or(""),
                );
                (
                    "share values".into(),
                    iron_document::machine::split_ops(doc, id("patch")?, &fields, &region)?,
                    None,
                )
            }
            "delete_state" => (
                "delete state".into(),
                iron_document::machine::delete_state_ops(doc, id("state")?)?,
                None,
            ),
            "set_default_state" => (
                "set default state".into(),
                iron_document::machine::set_default_state_ops(doc, id("state")?)?,
                None,
            ),
            "add_tween" => {
                let (ops, w) = iron_document::machine::add_tween_ops(
                    doc,
                    id("transition")?,
                    a.get("channel").and_then(|v| v.as_str()).unwrap_or(""),
                )?;
                ("add tween".into(), ops, Some(w))
            }
            "remove_node" => {
                let n = id("node")?;
                if !matches!(
                    doc.live(n).map(|x| x.ty.name()),
                    Some("tween" | "transition")
                ) {
                    return Err("remove_node takes a tween or a transition".into());
                }
                (
                    format!("remove {}", doc.live(n).map_or("", |x| x.ty.name())),
                    vec![iron_document::Op::Delete { id: n }],
                    None,
                )
            }
            "attach_points" | "detach_points" => {
                let points: Vec<NodeId> =
                    serde_json::from_value(a.get("points").cloned().ok_or("points missing")?)
                        .map_err(|e| e.to_string())?;
                let ops = if verb == "attach_points" {
                    iron_document::attachment::attach(&*store, id("control")?, &points)?
                } else {
                    iron_document::attachment::detach(&*store, &points)?
                };
                (verb.replace('_', " "), ops, None)
            }
            "expose_control" => (
                "expose control as port".into(),
                author::expose_control(
                    store.tree(),
                    store.authored(),
                    id("control")?,
                    a.get("dir").and_then(|v| v.as_str()).unwrap_or("in"),
                    true,
                )?,
                None,
            ),
            "expand_path_points" => {
                let path = iron_document::attachment::authored(doc, id("path")?)?;
                (
                    "expand path points".into(),
                    iron_document::contour::expand_points(&*store, path),
                    None,
                )
            }
            "add_port" => {
                let main = id("main")?;
                let dir = a.get("dir").and_then(|v| v.as_str()).unwrap_or("in");
                let follow = a.get("follow").and_then(|v| v.as_bool()).unwrap_or(false);
                let (ops, _, anchor) =
                    author::add_port(store.authored(), main, [num("x"), num("y")], dir, follow)?;
                ("add port".into(), ops, NodeId::expanded(main, anchor))
            }
            "add_input" => {
                let def = id("def")?;
                let default = match a.get("default").and_then(|v| v.as_str()) {
                    Some(t) => t
                        .trim()
                        .parse::<f64>()
                        .map(iron_document::Value::Number)
                        .or_else(|_| iron_document::Value::parse_quantity(t))
                        .map_err(|_| format!("{t:?} is not a number or quantity"))?,
                    None => iron_document::Value::Number(0.0),
                };
                let (ops, spec) = author::add_input(
                    store.authored(),
                    def,
                    a.get("name").and_then(|v| v.as_str()).unwrap_or("input"),
                    default,
                )?;
                ("add input".into(), ops, Some(spec))
            }
            "edit_port" => {
                let patch: author::PortPatch =
                    serde_json::from_value(a.get("patch").cloned().unwrap_or_default())
                        .map_err(|e| e.to_string())?;
                (
                    "edit port".into(),
                    author::edit_port(store.authored(), id("spec")?, &patch)?,
                    None,
                )
            }
            "create-control" => {
                let ids: Vec<NodeId> = a
                    .get("ids")
                    .and_then(|v| v.as_array())
                    .ok_or("ids missing")?
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .ok_or("Invalid selection id".to_owned())?
                            .parse()
                            .map_err(|e| format!("Invalid selection id: {e}"))
                    })
                    .collect::<Result<_, _>>()?;
                let pivot = match (a.get("x"), a.get("y")) {
                    (None, None) => None,
                    (Some(x), Some(y)) => Some([
                        x.as_f64().ok_or("Invalid pivot x")?,
                        y.as_f64().ok_or("Invalid pivot y")?,
                    ]),
                    _ => return Err("Specify both pivot x and y".into()),
                };
                let (ops, empty) = author::create_control(&*store, &ids, pivot)?;
                // Inside a main the empty lands in the definition: select its picture there.
                let parent = ids
                    .first()
                    .and_then(|&n| store.tree().live(n))
                    .and_then(|n| n.parent);
                let shown = parent
                    .and_then(|p| p.path().first().copied())
                    .filter(|&m| iron_document::expand::main_definition(store.tree(), m).is_some())
                    .and_then(|m| NodeId::expanded(m, empty));
                ("create control".into(), ops, Some(shown.unwrap_or(empty)))
            }
            "place-pivot" => (
                "place control pivot".into(),
                author::relocate_pivot(
                    &*store,
                    id("node")?,
                    [
                        a.get("x")
                            .and_then(|v| v.as_f64())
                            .ok_or("Pivot x missing")?,
                        a.get("y")
                            .and_then(|v| v.as_f64())
                            .ok_or("Pivot y missing")?,
                    ],
                )?,
                None,
            ),
            "resizable" => {
                let def = id("def")?;
                let on = a.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
                let extent = |n: NodeId| store.extent(n);
                (
                    if on {
                        "make resizable"
                    } else {
                        "make fixed size"
                    }
                    .into(),
                    author::resizable(store.tree(), def, on, &extent)?,
                    None,
                )
            }
            "add_token" => {
                // A new colour token (palette.rs) in the document's palette,
                // made if there is none: light and dark as hex.
                let name: String = a
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|n| n.trim().trim_start_matches('@').to_owned())
                    .filter(|n| {
                        !n.is_empty()
                            && n.chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    })
                    .ok_or("a token's name is letters, digits, - and _ (series-9)")?;
                if iron_document::palette::tokens(doc).contains_key(&name) {
                    return Err(format!("@{name} already exists"));
                }
                let colour = |k: &str| {
                    a.get(k)
                        .and_then(|v| v.as_str())
                        .map(|h| iron_document::palette::hex(h))
                        .ok_or(format!("{k} missing"))
                };
                (
                    format!("add token @{name}"),
                    iron_document::palette::add_ops(doc, &name, colour("light")?, colour("dark")?),
                    None,
                )
            }
            "rename" => {
                let node = id("node")?;
                let name = a
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .ok_or("a name is needed")?;
                (
                    "rename".into(),
                    vec![iron_document::Op::Set {
                        id: node,
                        path: "name.text".parse().expect("declared leaf"),
                        slot: iron_document::Slot::Const(iron_document::Value::Str(
                            name.to_owned(),
                        )),
                    }],
                    None,
                )
            }
            "picture_here" => {
                let (ops, picture) = iron_document::compose::picture_ops(
                    doc,
                    id("entity")?,
                    id("page")?,
                    [num("x"), num("y")],
                )?;
                ("picture here".into(), ops, Some(picture))
            }
            "delete_entity" => (
                "delete entity".into(),
                author::delete_entity_ops(doc, id("entity")?)?,
                None,
            ),
            "connect" => {
                let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
                (
                    "connect".into(),
                    author::connect(store.tree(), &read, id("a")?, id("b")?)?,
                    None,
                )
            }
            "add_empty" => {
                let parent = id("parent")?;
                let e = doc.next_id();
                let mut t = iron_document::facet::Transform2d::default();
                t.x = iron_document::Slot::Const(iron_document::Value::Number(num("x")));
                t.y = iron_document::Slot::Const(iron_document::Value::Number(num("y")));
                let mut name = iron_document::facet::Name::default();
                name.text = iron_document::Slot::Const(iron_document::Value::Str("empty".into()));
                use iron_document::LeafStruct;
                let order = doc
                    .children(parent)
                    .iter()
                    .filter(|c| !c.is_expanded())
                    .filter_map(|&c| doc.live(c))
                    .map(|n| n.order.clone())
                    .max()
                    .map_or_else(iron_document::OrderKey::first, |k| {
                        iron_document::OrderKey::after(&k)
                    });
                let shown = if iron_document::expand::main_definition(doc, parent).is_some() {
                    NodeId::expanded(parent, e)
                } else {
                    None
                };
                (
                    "add empty".into(),
                    vec![iron_document::Op::Create {
                        id: e,
                        ty: iron_document::TypeId::lookup("empty").expect("registered"),
                        parent: Some(parent),
                        order,
                        facets: vec![t.wrap(), name.wrap()],
                    }],
                    Some(shown.unwrap_or(e)),
                )
            }
            "reset_crop" => {
                let ops = iron_document::crop::reset_crop(&*store, id("node")?)?;
                if ops.is_empty() {
                    return Ok(json!({"ok": true}));
                }
                ("reset crop".into(), ops, None)
            }
            "new_composition" => {
                // A root composition (ECM §5), made from the "+" menu's New
                // composition: a name no other composition has, 2D or 3D, and
                // its notation (free or schematic).
                let name = a
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .ok_or("a name is needed")?;
                let name_of = |c: NodeId| {
                    doc.get::<iron_document::facet::Name>(c).and_then(|n| {
                        n.text
                            .constant()
                            .and_then(|v| v.as_str().map(str::to_owned))
                    })
                };
                if iron_document::composition::compositions(doc)
                    .into_iter()
                    .any(|c| name_of(c).as_deref() == Some(name))
                {
                    return Err(format!("a composition named {name:?} already exists"));
                }
                let dims = a.get("dims").and_then(|v| v.as_str()).unwrap_or("2d");
                if !matches!(dims, "2d" | "3d") {
                    return Err(format!("dims {dims:?}: 2d or 3d"));
                }
                let notation = a.get("notation").and_then(|v| v.as_str()).unwrap_or("free");
                if !matches!(notation, "free" | "schematic")
                    || (notation == "schematic" && dims == "3d")
                {
                    return Err(format!("notation {notation:?}: free, or schematic in 2D"));
                }
                use iron_document::LeafStruct;
                let mut c = iron_document::facet::Composition::default();
                c.dims = iron_document::Slot::Const(iron_document::Value::Enum(dims.into()));
                c.notation = iron_document::Slot::Const(iron_document::Value::Str(notation.into()));
                let mut n = iron_document::facet::Name::default();
                n.text = iron_document::Slot::Const(iron_document::Value::Str(name.into()));
                let id = doc.next_id();
                let order = doc
                    .roots()
                    .iter()
                    .filter(|r| !r.is_session())
                    .filter_map(|&r| doc.live(r))
                    .map(|r| r.order.clone())
                    .max()
                    .map_or_else(iron_document::OrderKey::first, |k| {
                        iron_document::OrderKey::after(&k)
                    });
                (
                    "new composition".into(),
                    vec![iron_document::Op::Create {
                        id,
                        ty: iron_document::TypeId::lookup("composition").expect("registered"),
                        parent: None,
                        order,
                        facets: vec![n.wrap(), c.wrap()],
                    }],
                    Some(id),
                )
            }
            "delete_composition" => {
                // The composition and everything in it, as one undoable entry.
                let node = id("node")?;
                if node.is_session()
                    || !iron_document::composition::compositions(doc).contains(&node)
                {
                    return Err(format!("{node} is not a composition of the document"));
                }
                (
                    "delete composition".into(),
                    vec![iron_document::Op::Delete { id: node }],
                    None,
                )
            }
            other => return Err(format!("no authoring verb {other:?}")),
        };
        let applied = store
            .apply(iron_document::TransactionInput {
                label,
                actor: iron_document::Actor::Human,
                ts: timestamp(),
                idempotency_key: None,
                ops,
                exact: false,
            })
            .map_err(|es| {
                es.iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
        if repin.is_some() {
            store.pin_state(repin);
        }
        Ok(json!({"ok": true, "version": applied.version.0, "made": made.map(|m| m.to_string())}))
    };
    let result = run();
    if verb != "attachment_info" {}
    result.map(|v| v.to_string()).unwrap_or_else(fail)
}

/// Make or rewrite a table (layout-and-tables.md §5.2): `spec` is JSON,
/// `{parent, x, y, rows, preset?, header?, label_col?, emphasis?, align?,
/// caption?, actor?}` to make one, where `rows` is a list of rows of cells
/// or text with one row per line and cells split by `|`, and `emphasis` is
/// 0-based. With `id`, the table's words are replaced (`table::replace_ops`),
/// and a `header` or a different `preset` is applied in the same history
/// entry. A `caption` puts the caption and the table in a vertical stack.
/// Returns the table's id.
fn table(store: &mut Store, spec: String) -> String {
    let mut run = || -> Result<Json, String> {
        use iron_document::{Actor, NodeId, Op, OrderKey, Slot, TransactionInput, Value, table};
        let v: Json = serde_json::from_str(&spec).map_err(|e| e.to_string())?;
        let id_of = |k: &str| {
            v.get(k)
                .and_then(|p| p.as_str())
                .map(|p| p.parse::<NodeId>().map_err(|e| format!("{k}: {e}")))
                .transpose()
        };
        let rows: Vec<Vec<String>> = match v.get("rows") {
            Some(Json::String(text)) => table::parse_rows(text),
            Some(Json::Array(rows)) => rows
                .iter()
                .map(|r| {
                    r.as_array()
                        .map(|r| {
                            r.iter()
                                .map(|c| {
                                    c.as_str()
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| c.to_string())
                                })
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .collect(),
            _ => return Err("rows: a list of rows, or text with one row per line".into()),
        };
        let actor = if v.get("actor").and_then(|a| a.as_str()) == Some("model") {
            Actor::Model
        } else {
            Actor::Human
        };
        let tx = |label: &str, ops| TransactionInput {
            label: label.into(),
            actor,
            ts: timestamp(),
            idempotency_key: None,
            ops,
            exact: false,
        };
        let err = |es: Vec<iron_document::op::ApplyError>| {
            es.iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        };
        // A command authors from values: current ones, not stale (§8.9).
        // The pages of the nodes it names are brought up to date (`EN-9`).
        store.pull_nodes(&named_nodes(&v));
        if let Some(t) = id_of("id")? {
            let mut ops = table::replace_ops(&*store, t, &rows)?;
            if let Some(h) = v.get("header").and_then(|h| h.as_u64()) {
                ops.push(Op::Set {
                    id: t,
                    path: "table.header".parse().expect("declared leaf"),
                    slot: Slot::Const(Value::Number(h as f64)),
                });
            }
            let first = store.apply(tx("replace table", ops)).map_err(err)?.version;
            let mut version = first;
            let now = store
                .resolved(t, "table.preset".parse().expect("declared leaf"))
                .and_then(|p| p.as_str().map(str::to_owned));
            if let Some(p) = v
                .get("preset")
                .and_then(|p| p.as_str())
                .filter(|p| Some(*p) != now.as_deref())
            {
                let (ops, _) = table::edit_ops(&*store, t, &format!("preset:{p}"), &[])?;
                version = store.apply(tx("replace table", ops)).map_err(err)?.version;
                store.merge_with_previous(first, "replace table");
            }
            return Ok(json!({"ok": true, "version": version.0, "table": t.to_string()}));
        }
        let parent = id_of("parent")?;
        let spec = table::Spec {
            rows,
            preset: table::Preset::parse(
                v.get("preset").and_then(|p| p.as_str()).unwrap_or("light"),
            ),
            header: v.get("header").and_then(|h| h.as_u64()).unwrap_or(1) as usize,
            label_col: v
                .get("label_col")
                .and_then(|b| b.as_bool())
                .unwrap_or(false),
            emphasis: v
                .get("emphasis")
                .and_then(|e| e.as_u64())
                .map(|e| e as usize),
            align: v
                .get("align")
                .and_then(|a| a.as_str())
                .map(|a| a.split_whitespace().map(str::to_owned).collect())
                .unwrap_or_default(),
        };
        let at = [
            v.get("x").and_then(|x| x.as_f64()).unwrap_or(0.0),
            v.get("y").and_then(|y| y.as_f64()).unwrap_or(0.0),
        ];
        let doc = store.tree();
        // Last among its siblings: drawn on top.
        let siblings = match parent {
            Some(p) => doc.children(p).to_vec(),
            None => doc.roots().to_vec(),
        };
        let order = siblings
            .iter()
            .filter(|c| !c.is_expanded())
            .filter_map(|&c| doc.live(c))
            .map(|n| n.order.clone())
            .max()
            .map_or_else(OrderKey::first, |k| OrderKey::after(&k));
        let caption = v
            .get("caption")
            .and_then(|c| c.as_str())
            .filter(|c| !c.trim().is_empty());
        let (ops, made) = table::captioned_ops(doc, parent, order, at, &spec, caption)?;
        let applied = store.apply(tx("add table", ops)).map_err(err)?;
        Ok(json!({"ok": true, "version": applied.version.0, "table": made.to_string()}))
    };
    let result = run();
    result.map(|v| v.to_string()).unwrap_or_else(fail)
}

/// Edit a table's structure (layout-and-tables.md §5.1): `verb` is one of
/// `table::edit_ops`'s, `cells` a JSON list of the selected cells (for merge
/// and split). One transaction.
fn table_edit(store: &mut Store, table: String, verb: String, cells: String) -> String {
    let mut run = || -> Result<Json, String> {
        let table = table.parse::<NodeId>().map_err(|e| e.to_string())?;
        let cells: Vec<String> = serde_json::from_str(&cells).map_err(|e| e.to_string())?;
        let cells = cells
            .iter()
            .map(|s| s.parse::<NodeId>().map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        // A command authors from values: current ones, not stale (§8.9).
        store.pull_nodes(&[&[table][..], &cells[..]].concat());
        let (ops, label) = iron_document::table::edit_ops(&*store, table, &verb, &cells)?;
        let applied = store
            .apply(iron_document::TransactionInput {
                label,
                actor: iron_document::Actor::Human,
                ts: timestamp(),
                idempotency_key: None,
                ops,
                exact: false,
            })
            .map_err(|es| {
                es.iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
        Ok(json!({"ok": true, "version": applied.version.0}))
    };
    let result = run();
    result.map(|v| v.to_string()).unwrap_or_else(fail)
}

/// The netlists of `sheets` (`parts::netlist`), by name: what is wired to
/// what, and the solved voltages. `{"ok": true, "netlists": [{"sheet",
/// "netlist"}]}`. A sheet that is not a live schematic composition is
/// skipped.
fn netlists(store: &mut Store, sheets: Vec<String>) -> String {
    let doc = store.tree();
    let netlists: Vec<Json> = sheets
        .iter()
        .filter_map(|s| s.parse::<NodeId>().ok())
        .filter(|&c| {
            iron_document::composition::notation(doc, c).as_deref()
                == Some(iron_document::parts::NOTATION)
        })
        .map(|c| {
            let sheet = doc
                .get::<iron_document::facet::Name>(c)
                .and_then(|n| n.text.constant())
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| c.to_string());
            json!({"sheet": sheet, "netlist": iron_document::parts::netlist(&*store, c)})
        })
        .collect();
    json!({"ok": true, "netlists": netlists}).to_string()
}

/// A sheet's netlist, SPICE-like, with each net's solved voltage
/// (schematic.md §5; `parts::netlist`). `sheet` is a composition's id or
/// name.
fn netlist(store: &mut Store, sheet: String) -> String {
    let run = || -> Result<Json, String> {
        let doc = store.tree();
        let id = match sheet.parse::<NodeId>() {
            Ok(id) if sheet.starts_with('#') => id,
            _ => iron_document::parts::sheet_named(doc, &sheet)?,
        };
        Ok(json!({"ok": true, "netlist": iron_document::parts::netlist(&*store, id)}))
    };
    run().map(|v| v.to_string()).unwrap_or_else(fail)
}

/// What the contexts resolve for a node, each value with the rule that set
/// it (contexts.md §2.6), through the node's own containers.
fn computed(store: &mut Store, node: String) -> String {
    let run = || -> Result<Json, String> {
        let id = node.parse::<NodeId>().map_err(|e| e.to_string())?;
        let doc = store.tree();
        if !doc.is_live(id) {
            return Err(format!("{id} is not a live node"));
        }
        let chain = iron_document::contexts::chain_of(doc, id);
        let r = iron_document::contexts::Resolver::new(doc, store.contexts());
        let i = chain.len() - 1;
        let values: Vec<Json> = r
            .computed(&chain, i)
            .into_iter()
            .map(|(f, v, by)| json!({"field": f, "value": v, "by": by}))
            .collect();
        Ok(json!({"ok": true, "values": values, "text": r.computed_markup(&chain, i)}))
    };
    run().map(|v| v.to_string()).unwrap_or_else(fail)
}

/// Detach a linked instance (component-model.md §5.2): what it derives
/// becomes authored, one transaction.
fn detach(store: &mut Store, entity: String) -> String {
    let mut run = || -> Result<Json, String> {
        let id = entity.parse::<NodeId>().map_err(|e| e.to_string())?;
        // A command authors from values: current ones, not stale (§8.9).
        store.pull_nodes(&[id]);
        let ops = iron_document::definition::detach_ops(store.tree(), id)?;
        let applied = store
            .apply(iron_document::TransactionInput {
                label: "detach instance".into(),
                actor: iron_document::Actor::Human,
                ts: timestamp(),
                idempotency_key: None,
                ops,
                exact: false,
            })
            .map_err(|es| {
                es.iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
        Ok(json!({"ok": true, "version": applied.version.0}))
    };
    let result = run();
    result.map(|v| v.to_string()).unwrap_or_else(fail)
}

fn link(store: &mut Store, a: String, b: String, keep: String, actor: String) -> String {
    use NodeId;
    use iron_document::composition::{self, LinkError};
    let parse = |s: &str| s.parse::<NodeId>().map_err(|e| e.to_string());
    let (a, b) = match (parse(&a), parse(&b)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return fail(e),
    };
    let keep = if keep.is_empty() {
        None
    } else {
        match parse(&keep) {
            Ok(k) => Some(k),
            Err(e) => return fail(e),
        }
    };
    let actor = if actor == "model" {
        iron_document::Actor::Model
    } else {
        iron_document::Actor::Human
    };
    // A command authors from values: current ones, not stale (§8.9).
    // The pages of what it links are brought up to date (`EN-9`).
    store.pull_nodes(&[a, b].into_iter().chain(keep).collect::<Vec<_>>());
    let result = match store.link(a, b, keep, actor) {
        Err(LinkError::Question(q)) => json!({"ok": false, "question": q}),
        Err(e @ LinkError::AlreadyLinked(entity)) => {
            json!({"ok": false, "error": e.to_string(), "entity": entity.to_string()})
        }
        Err(e) => json!({"ok": false, "error": e.to_string()}),
        Ok(tx) => match store.apply(tx) {
            Ok(applied) => {
                let entity = composition::figure_of(store.tree(), a).map(|(_, e)| e.to_string());
                json!({"ok": true, "version": applied.version.0, "entity": entity})
            }
            Err(errors) => {
                json!({"ok": false, "error": errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")})
            }
        },
    };
    result.to_string()
}

fn export_svg(store: &mut Store, scope: String) -> String {
    use iron_document::composition;
    let doc = store.tree();
    let scope = if scope == "selection" {
        iron_svg::Scope::Nodes(store.selection().into_iter().map(|(id, _)| id).collect())
    } else if scope.starts_with('#')
        && let Ok(id) = scope.parse::<NodeId>()
    {
        match doc.live(id).map(|n| n.ty.name()) {
            Some("composition") => iron_svg::Scope::Composition(id),
            Some(_) => iron_svg::Scope::Nodes(vec![id]),
            None => return fail(format!("no node {id}")),
        }
    } else {
        match crate::picture::target(doc, &scope) {
            Ok((c, _, _)) => iron_svg::Scope::Composition(c),
            Err(error) => return fail(error),
        }
    };
    // The resting pages it draws solve their clusters first, as all do
    // before a save (`EN-18` step 5).
    let pages: std::collections::BTreeSet<NodeId> = match &scope {
        iron_svg::Scope::Composition(c) => [*c].into(),
        iron_svg::Scope::Nodes(ids) => ids
            .iter()
            .filter_map(|&n| composition::composition_of(doc, n))
            .collect(),
    };
    for page in pages {
        store.solve_resting_for(page);
    }
    // A file handed to the user: what it draws is current, pulled page by
    // page as the export reads it (`EN-9`).
    match store.current(|s| iron_svg::export(s, &scope)) {
        Ok(out) => json!({"ok": true, "svg": out.svg, "cuts": out.cuts}).to_string(),
        Err(e) => json!({"ok": false, "error": e}).to_string(),
    }
}

/// The font picker's list (plans/specs/text.md §4): the catalog, the
/// installed families on a native host, and which are loaded now.
fn fonts() -> String {
    let e = iron_text::engine();
    let mut v: Json = serde_json::from_str(&iron_text::catalog::to_json()).expect("catalog JSON");
    v["system"] = json!(e.system_families());
    v["loaded"] = json!(
        iron_text::catalog::FAMILIES
            .iter()
            .filter(|f| e.has_family(f.name))
            .map(|f| f.name)
            .collect::<Vec<_>>()
    );
    v.to_string()
}

/// Live previews for families the build step could not draw (installed
/// fonts), as `previews.json` holds them.
fn font_previews(names: Vec<String>) -> String {
    iron_text::previews_json(&names, 20.0).to_string()
}

/// Style text (plans/specs/text.md §2.1): `patch` is a `RunStyle` as JSON.
/// While `node` is being edited with a range selected, the range takes it
/// (previewed with the edit, committed with it); otherwise the whole node
/// does, in one transaction, and its runs lose the properties it sets, as
/// in Figma.
fn text_style(store: &mut Store, node: String, patch: String) -> String {
    use iron_document::facet::Fill;
    use iron_document::{Actor, FacetKind, LeafStruct, Op, Slot, TransactionInput, Value};
    let fail = |e: String| json!({"ok": false, "error": e}).to_string();
    let options: Json = match serde_json::from_str(&patch) {
        Ok(v) => v,
        Err(e) => return fail(e.to_string()),
    };
    let ids = match inspector_targets(&node, &options) {
        Ok(ids) => ids,
        Err(e) => return fail(e),
    };
    let patch: iron_text::RunStyle = match serde_json::from_str(&patch) {
        Ok(p) => p,
        Err(e) => return fail(e.to_string()),
    };
    // A command authors from values: current ones, not stale (§8.9).
    store.pull_nodes(&ids);
    let mut ops = Vec::new();
    for id in ids {
        if store.tree().live(id).is_none_or(|n| n.ty.name() != "text") {
            return fail(format!("{id} is not text"));
        }
        let leaf = |p: &str| p.parse::<iron_document::LeafPath>().expect("declared leaf");
        let mut set = |path: &str, v: Value| {
            ops.push(Op::Set {
                id,
                path: leaf(path),
                slot: Slot::Const(v),
            })
        };
        if let Some(f) = &patch.family {
            set("font.family", Value::Str(f.clone()));
        }
        if let Some(v) = patch.size {
            set("font.size", Value::Number(v as f64));
        }
        if let Some(v) = patch.weight {
            set("font.weight", Value::Number(v as f64));
        }
        if let Some(v) = patch.italic {
            set("font.italic", Value::Bool(v));
        }
        if let Some(v) = patch.underline {
            set("font.underline", Value::Bool(v));
        }
        if let Some(v) = patch.strike {
            set("font.strike", Value::Bool(v));
        }
        if let Some(c) = patch.color {
            if store.tree().facet(id, FacetKind::Fill).is_some() {
                set("fill.color", Value::Color(c));
            } else {
                let mut fill = Fill::default();
                fill.color = Slot::Const(Value::Color(c));
                ops.push(Op::AddFacet {
                    id,
                    facet: fill.wrap(),
                });
            }
        }
        let text = iron_document::text::content(&*store, id);
        let runs = iron_document::text::runs(&*store, id);
        let cleared = iron_text::runs::clear(&text, &runs, &patch);
        if cleared != runs {
            ops.push(Op::Set {
                id,
                path: leaf("text.runs"),
                slot: Slot::Const(Value::Str(iron_text::runs::to_json(&cleared))),
            });
        }
    }
    if ops.is_empty() {
        return json!({"ok": true}).to_string();
    }
    let input = TransactionInput {
        label: "style text".into(),
        actor: Actor::Human,
        ts: timestamp(),
        idempotency_key: None,
        ops,
        exact: false,
    };
    match store.apply(input) {
        Ok(a) => json!({"ok": true, "version": a.version.0}).to_string(),
        Err(es) => fail(
            es.iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; "),
        ),
    }
}

/// Place texts by another point of their boxes, `{anchor?, baseline?, nodes?}`,
/// leaving them where they are (text.md §9.1).
fn text_point(store: &mut Store, node: String, patch: String) -> Result<String, String> {
    use iron_document::{Actor, TransactionInput};
    let patch: Json = serde_json::from_str(&patch).map_err(|e| e.to_string())?;
    let ids = inspector_targets(&node, &patch)?;
    store.pull_nodes(&ids);
    let word = |k: &str| patch.get(k).and_then(Json::as_str);
    let ops = ids.iter().flat_map(|id| iron_document::text::place_by(store, *id, word("anchor"), word("baseline"))).collect();
    let input = TransactionInput { label: "place text".into(), actor: Actor::Human, ts: timestamp(), idempotency_key: None, ops, exact: false };
    Ok(match store.apply(input) {
        Ok(a) => json!({"ok": true, "version": a.version.0}).to_string(),
        Err(es) => json!({"ok": false, "error": es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")}).to_string(),
    })
}

/// The Entities panel's list (`EN-21`): every entity under the model root,
/// with its definition, the pages that picture it (none: pictured nowhere)
/// and whether it is awake. `{"ok", "entities": [{"id", "name",
/// "definition": {"id", "name"} | null, "pages": [{"id", "name", "figure",
/// "figures"}] (each page once, with its first figure and how many),
/// "awake"}]}`. Reads the model root and each entity's figures only.
/// Start an entity's accumulators and traces over (`EN-21`, the
/// Inspector's Reset): each accumulator back at its initial value, each
/// trace forgetting its past. Session state, so no transaction and no undo.
/// `{"ok", "reset": n}`.
fn reset_state(store: &mut Store, entity: String) -> String {
    let Ok(entity) = entity.parse::<NodeId>() else {
        return fail(format!("{entity:?} is not a node id"));
    };
    if !store.tree().is_live(entity) {
        return fail(format!("{entity} is not in the document"));
    }
    let n = store.reset_state(entity);
    json!({"ok": true, "reset": n}).to_string()
}

/// The ports of other entities `port` could be connected to now (`EN-21`,
/// the Inspector's Connect menu), asked when it opens:
/// `{"ok", "ports": [{"port", "name", "entity", "entity_name"}]}`.
fn port_candidates(store: &mut Store, port: String) -> String {
    let Ok(port) = port.parse::<NodeId>() else {
        return fail(format!("{port:?} is not a node id"));
    };
    let doc = store.tree();
    let name_of = |n: NodeId| {
        doc.get::<iron_document::facet::Name>(n).and_then(|n| {
            n.text
                .constant()
                .and_then(|v| v.as_str().map(str::to_owned))
        })
    };
    let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
    // Entities drawn on a page this one is drawn on (all of them when it is
    // drawn nowhere): a wire to a page out of sight is the agent's or the
    // model view's to make, not a menu's of every plot in the document.
    let pages = |e: NodeId| -> Vec<NodeId> {
        iron_document::composition::figures_of(doc, e)
            .into_iter()
            .filter_map(|f| iron_document::composition::composition_of(doc, f))
            .collect()
    };
    let here = doc
        .live(port)
        .and_then(|n| n.parent)
        .map(pages)
        .unwrap_or_default();
    let ports: Vec<Json> = iron_document::author::port_candidates(doc, &read, port)
        .into_iter()
        .filter(|(_, e)| here.is_empty() || pages(*e).iter().any(|p| here.contains(p)))
        .map(|(q, e)| json!({"port": q.to_string(), "name": name_of(q), "entity": e.to_string(), "entity_name": name_of(e)}))
        .collect();
    json!({"ok": true, "ports": ports}).to_string()
}

fn narrative_run(
    store: &mut Store,
    run: impl FnOnce(&mut Store) -> Result<Json, String>,
) -> String {
    run(store).map(|v| v.to_string()).unwrap_or_else(fail)
}

fn edit_actor(actor: &str) -> iron_document::Actor {
    if actor == "model" {
        iron_document::Actor::Model
    } else {
        iron_document::Actor::Human
    }
}

fn apply_ops(
    store: &mut Store,
    label: &str,
    actor: &str,
    ops: Vec<iron_document::Op>,
) -> Result<u64, String> {
    if ops.is_empty() {
        return Ok(store.authored().version().0);
    }
    let applied = store
        .apply(iron_document::TransactionInput {
            label: label.into(),
            actor: edit_actor(actor),
            ts: timestamp(),
            idempotency_key: None,
            ops,
            exact: false,
        })
        .map_err(|es| {
            es.iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        })?;
    Ok(applied.version.0)
}

fn narrative_source(store: &Store, source: &str) -> Result<NodeId, String> {
    iron_document::narrative::find(store.tree(), source)
        .ok_or_else(|| format!("no narrative {source:?}"))
}

/// One narrative for the panel: its blocks, and the line it speaks of. Each mention and value mark also carries its target's `label` (name,
/// else type) and `stale` (the target is gone); a link to a step only `stale`. A view block carries what its step shows. A place, and where a
/// change begins and ends, are counted in the steps that take their time.
fn narrative_read(store: &mut Store, source: String) -> String {
    narrative_run(store, |store| {
        let n = narrative_source(store, &source)?;
        let doc = store.tree();
        let label = |t: NodeId| -> String {
            match doc.live(t) {
                None => String::new(),
                Some(node) => doc
                    .get::<iron_document::facet::Name>(t)
                    .and_then(|nm| {
                        nm.text
                            .constant()
                            .and_then(|v| v.as_str().map(str::to_owned))
                    })
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| node.ty.name().to_owned()),
            }
        };
        let story = iron_document::line::story(doc, n);
        let words = iron_document::narrative::words(doc, n);
        let blocks: Vec<Json> = iron_document::narrative::blocks(doc, n)
            .into_iter()
            .map(|(id, c)| {
                let mut v = serde_json::to_value(&c).expect("block serialises");
                v["id"] = json!(id.to_string());
                if let Some(marks) = v["marks"].as_array_mut() {
                    for m in marks.iter_mut() {
                        if let Some(t) = m["target"]
                            .as_str()
                            .and_then(iron_document::narrative::target_node)
                        {
                            if m["type"] != "go" {
                                m["label"] = json!(label(t));
                            }
                            m["stale"] = json!(!doc.is_live(t));
                        }
                    }
                }
                if c.kind == "view" {
                    let step = c.step.parse().ok().and_then(|s| doc.get::<iron_document::facet::Step>(s));
                    let text = |s: Option<&iron_document::Slot>| s.and_then(|s| s.constant()).map(ToString::to_string).filter(|s| s != "#0").unwrap_or_default();
                    v["show"] = json!(text(step.map(|s| &s.page)));
                    v["focus"] = json!(text(step.map(|s| &s.focus)));
                    v["at"] = json!(c.step.parse().ok().and_then(|s| story.spans.get(&s)).map(|s| story.count(s.0)));
                }
                v
            })
            .collect();
        // What is wrong with one that takes no time is told at the next that does.
        let mut wrong = Vec::new();
        let mut steps: Vec<Json> = Vec::new();
        for s in &story.steps {
            wrong.extend(s.errors.iter().cloned());
            if !s.cut {
                let (block, said) = words.get(&s.id).map(|(b, w)| (b.to_string(), w.clone())).unwrap_or_default();
                steps.push(json!({"id": s.id.to_string(), "block": block, "words": if said.is_empty() { iron_document::narrative::name(doc, s.id) } else { said }, "says": s.says, "errors": std::mem::take(&mut wrong)}));
            }
        }
        if let Some(last) = steps.last_mut().filter(|_| !wrong.is_empty()) {
            last["errors"].as_array_mut().expect("a list").extend(wrong.into_iter().map(Json::from));
        }
        let contents: Vec<_> = iron_document::narrative::blocks(doc, n).into_iter().map(|(_, c)| c).collect();
        // Who else has words for them.
        let mine = iron_document::line::line_of(doc, n);
        let others: Vec<_> = iron_document::narrative::narratives(doc).into_iter().filter(|&o| o != n && mine.is_some() && iron_document::line::line_of(doc, o) == mine).map(|o| (iron_document::narrative::name(doc, o), iron_document::narrative::words(doc, o))).collect();
        let quiet: Vec<Json> = mine.map(|l| iron_document::line::quiet(doc, l, &contents)).unwrap_or_default().iter().map(|q| json!({"step": q.step.to_string(), "block": q.block, "at": q.at, "show": story.steps.iter().find(|s| s.id == q.step && s.cut).and_then(|s| s.page).map(|p| p.to_string()), "other": others.iter().find(|(_, w)| w.contains_key(&q.step)).map(|(name, _)| name)})).collect();
        Ok(
            json!({"ok": true, "id": n.to_string(), "line": iron_document::line::line_of(doc, n).map(|l| l.to_string()), "name": iron_document::narrative::name(doc, n), "version": doc.version().0, "blocks": blocks,
                "steps": steps, "quiet": quiet,
                "changes": story.changes.iter().map(|c| json!({"id": c.id.to_string(), "step": c.step.to_string(), "what": c.what, "to": c.to, "start": story.count(c.start), "end": story.count(c.back.map_or(c.end, |b| b.1)), "goes": c.back.map(|b| story.count(b.0))})).collect::<Vec<_>>(),
                "reads": story.reads.iter().map(ToString::to_string).collect::<Vec<_>>(), "at": store.read_place(n).map(|(n, far)| json!({"n": n, "far": far}))}),
        )
    })
}

/// Apply block edits (`narrative::Edit`, JSON list) as one transaction, with what they say of new steps (`line::Said`, a list), whose links
/// are their keys: `{"ok", "version", "minted": {key: id}}`.
fn narrative_edit(
    store: &mut Store,
    source: String,
    edits: String,
    steps: String,
    label: String,
    actor: String,
) -> String {
    narrative_run(store, |store| {
        let n = narrative_source(store, &source)?;
        let edits: Vec<iron_document::narrative::Edit> =
            serde_json::from_str(&edits).map_err(|e| format!("edits: {e}"))?;
        let said: Vec<iron_document::line::Said> = serde_json::from_str(&steps).map_err(|e| format!("steps: {e}"))?;
        let planned = iron_document::narrative::plan(store.tree(), n, &edits, &said, Default::default())?;
        if !planned.wrong.is_empty() {
            return Err(planned.wrong.join("; "));
        }
        let label = if label.is_empty() {
            "edit narrative".to_owned()
        } else {
            label
        };
        let version = apply_ops(store, &label, &actor, planned.ops)?;
        let minted: serde_json::Map<String, Json> = planned
            .minted
            .into_iter()
            .map(|(k, v)| (k, json!(v.to_string())))
            .collect();
        Ok(json!({"ok": true, "version": version, "minted": minted}))
    })
}

/// Someone pulls the end of a change to `step`: it is done with it, or, if it goes back, does so in it.
fn narrative_end(store: &mut Store, source: String, change: String, step: String) -> String {
    narrative_run(store, |store| {
        let doc = store.tree();
        let story = iron_document::line::story(doc, narrative_source(store, &source)?);
        let [id, step] = [change, step].map(|s| s.parse::<NodeId>().map_err(|e| e.to_string()));
        let (id, step) = (id?, step?);
        let c = story.changes.iter().find(|c| c.id == id).ok_or("no such change")?;
        let (own, to) = (story.spans[&c.step], *story.spans.get(&step).ok_or("no such step")?);
        let (leaf, to) = match c.back {
            Some(_) if to.0 < c.end => return Err("it cannot go back before it has come".into()),
            Some(_) => ("change.until", Some(step)),
            None => ("change.over", Some(step).filter(|_| to.1 > own.1)),
        };
        let slot = iron_document::line::to_ref(to);
        let version = apply_ops(store, "end of a change", "human", vec![iron_document::Op::Set { id, path: leaf.parse().expect("declared"), slot }])?;
        Ok(json!({"ok": true, "version": version}))
    })
}

/// A new narrative named `name` holding `markdown`'s blocks: `{"ok", "id", "version"}`.
fn narrative_create(store: &mut Store, name: String, markdown: String, actor: String) -> String {
    narrative_run(store, |store| {
        let mut text = iron_document::narrative::parse_markdown(&markdown);
        if text.blocks.is_empty() {
            text.blocks.push(iron_document::narrative::BlockContent::default());
        }
        // What is imported may speak of what is not here: of that it keeps the words.
        let (id, ops, problems) = iron_document::narrative::create_ops(store.tree(), &name, text)?;
        let version = apply_ops(store, &format!("add narrative {name}"), &actor, ops)?;
        Ok(json!({"ok": true, "id": id.to_string(), "version": version, "problems": problems}))
    })
}

/// A narrative as markdown: `{"ok", "name", "markdown"}`. `ids`: with those of its steps, to be written back; else for another document.
fn narrative_markdown(store: &mut Store, source: String, ids: bool) -> String {
    narrative_run(store, |store| {
        let n = narrative_source(store, &source)?;
        Ok(
            json!({"ok": true, "name": iron_document::narrative::name(store.tree(), n), "markdown": iron_document::narrative::to_markdown(store.tree(), n, if ids { iron_document::line::Form::Edit } else { iron_document::line::Form::Export })}),
        )
    })
}

/// Nodes a mention can name (the `#` menu): live, named, not session or
/// derived, whose name contains `query` (case-insensitive), at most 20,
/// best first. `{"ok", "targets": [{"id", "name", "type", "composition"}]}`.
fn narrative_targets(store: &mut Store, query: String) -> String {
    narrative_run(store, |store| {
        let doc = store.tree();
        let q = query.to_lowercase();
        let skip = [
            "block",
            "narrative",
            "line",
            "step",
            "change",
            "session",
            "selection",
            "port_spec",
            "template",
            "override",
            "constraint",
            "contour",
            "point",
        ];
        let mut hits: Vec<(usize, String, NodeId)> = Vec::new();
        for node in doc.nodes() {
            let id = node.id;
            if id.is_session()
                || id.is_expanded()
                || node.tombstoned.is_some()
                || skip.contains(&node.ty.name())
            {
                continue;
            }
            let Some(name) = doc
                .get::<iron_document::facet::Name>(id)
                .and_then(|n| {
                    n.text
                        .constant()
                        .and_then(|v| v.as_str().map(str::to_owned))
                })
                .filter(|n| !n.is_empty())
            else {
                continue;
            };
            let lower = name.to_lowercase();
            let Some(at) = lower.find(&q) else { continue };
            hits.push((at * 1000 + name.len(), name, id));
        }
        hits.sort();
        let targets: Vec<_> = hits
            .into_iter()
            .take(20)
            .map(|(_, name, id)| {
                let comp = iron_document::composition::composition_of(doc, id).and_then(|c| doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned))));
                json!({"id": id.to_string(), "name": name, "type": doc.live(id).map(|n| n.ty.name()), "composition": comp})
            })
            .collect();
        Ok(json!({"ok": true, "targets": targets}))
    })
}
