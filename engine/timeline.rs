//! The DOM column consumes the same plan as the generated canvas timeline.
use iron_document::{Actor, NodeId, Op, Store, TransactionInput, timeline_view as tv};
use serde_json::Value;
pub fn rows(store: &Store, id: NodeId, plan: &tv::Plan, zoom: f64) -> Value {
    let comp = Some(id);
    let doc = store.tree();
    let pieces = plan
        .inside
        .as_ref()
        .map(|_| tv::pieces(store, id))
        .unwrap_or_default();
    let rows: Vec<serde_json::Value> = tv::rows(plan)
            .into_iter()
            .map(|r| {
                // Of the clips on its property, the one that has it at the playhead.
                let clip = r.clip.and_then(|c| Some(tv::clip_now(store, tv::leaf_of(doc, c)?)?.0));
                let keyed = clip.is_some_and(|c| {
                    let base = iron_document::time::start(doc, c) + doc.relations_from(c).find(|x| x.rel == iron_document::RelKind::Animates).and_then(|x| x.data.get("offset").and_then(|v| v.as_f64())).unwrap_or(0.0);
                    let now = store.clip_time(c);
                    iron_document::time::keys(doc, c).iter().any(|k| (base + k.t - now).abs() <= tv::AT_KEY)
                });
                // A state lane says what state it is in at the playhead, and
                // the transition it is going through, if any.
                let mut state = serde_json::Value::Null;
                if r.lane
                    && let Some(port) = r.prop.as_deref().and_then(|p| p.strip_prefix("args."))
                    && let Ok(path) = iron_document::facet::LeafPath::new(iron_document::FacetKind::Args, port)
                {
                    let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
                    let leaf = iron_document::Leaf { node: r.target, path };
                    let now_state = read(leaf).and_then(|v| v.as_str().map(str::to_owned));
                    let run = iron_document::expand::linked_definition(doc, r.target).and_then(|def| {
                        let (m, _) = iron_document::machine::machines(doc, def).into_iter().find(|(_, p)| p == port)?;
                        let (t, p, from, to) = crate::clock::machine_running(store, &read, def, m, r.target, leaf)?;
                        let name = doc.get::<iron_document::facet::Name>(t).and_then(|x| x.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
                        Some(serde_json::json!({"name": name, "progress": p, "from": from, "to": to}))
                    });
                    // The state's place among the machine's states: its hue.
                    let names = iron_document::expand::linked_definition(doc, r.target).and_then(|def| iron_document::machine::machines(doc, def).into_iter().find(|(_, p)| p == port)).map(|(m, _)| iron_document::machine::state_names(doc, m)).unwrap_or_default();
                    let shown = run.as_ref().and_then(|r| r.get("to").and_then(|v| v.as_str()).map(str::to_owned)).or_else(|| now_state.clone());
                    let index = shown.and_then(|s| names.iter().position(|n| *n == s)).unwrap_or(0);
                    state = serde_json::json!({"state": now_state, "running": run, "index": index});
                }
                // Inside a transition: the channel's slice, if it has one.
                let tween = plan.inside.as_ref().and_then(|_|plan.objects.iter().find(|o|o.target==r.target)).into_iter().flat_map(|o| &o.props).find(|p| Some(&p.prop) == r.prop.as_ref() && p.slice.is_some()).and_then(|p| p.slice.as_ref()).and_then(|s| s.tween).map(|w| w.to_string());
                // Its bars (an object row: all its properties'), for the
                // column to select.
                let slice_bar = |p: &tv::Prop| p.slice.as_ref().and_then(|s| s.tween).and_then(|w| pieces.get(&format!("slice {w}"))).map(|n| n.to_string());
                let bars: Vec<String> = match (&plan.inside, r.kind) {
                    (Some(i), "object") if !i.open.contains(&r.target) => pieces.get(&format!("part {}", r.target)).map(|n| vec![n.to_string()]).unwrap_or_default(),
                    (Some(_), "object") => plan.objects.iter().find(|o| o.target == r.target).into_iter().flat_map(|o| &o.props).filter_map(slice_bar).collect(),
                    (Some(_), _) => plan.objects.iter().find(|o| o.target == r.target).into_iter().flat_map(|o| &o.props).filter(|p| Some(&p.prop) == r.prop.as_ref()).filter_map(slice_bar).collect(),
                    _ => Vec::new(),
                };
                // Why its clip does not drive the property (`EN-20`): it
                // cannot (the clip's error: its target is bound), or
                // something ranked above clips drives it now (waiting).
                let why = r.clip.and_then(|c| store.time_errors().get(&c).cloned()).or_else(|| {
                    let path: iron_document::LeafPath = r.prop.as_deref()?.parse().ok()?;
                    r.clip?;
                    let s = store.reactive().signal(iron_document::Leaf { node: r.target, path })?;
                    (s.producer != iron_document::ProducerId::CLIPS).then(|| {
                        let who = match s.producer {
                            iron_document::ProducerId::MACHINES => "its component's states".to_owned(),
                            iron_document::ProducerId::LAYOUT => "auto layout".to_owned(),
                            p => store.producer_name(p),
                        };
                        format!("waiting: {who} drives {} now, so the clip does not", r.prop.as_deref().unwrap_or("it"))
                    })
                });
                // An instance's part: its clips can become a behaviour.
                let instance = (r.kind == "object").then(|| iron_document::promote::instance_of_part(doc, r.target)).flatten().map(|e| e.to_string());
                serde_json::json!({"instance": instance, "kind": r.kind, "label": r.label, "y": r.y, "target": r.target.to_string(), "prop": r.prop, "clip": r.clip.map(|c| c.to_string()), "error": r.error || why.is_some(), "why": why, "keyed": keyed, "lane": r.lane, "state": state, "tween": tween, "bars": bars, "open": plan.inside.as_ref().map(|i| i.open.contains(&r.target))})
            })
            .collect();
    let axis = |f: &str, d: f64| {
        comp.and_then(|c| {
            iron_document::facet::LeafPath::new(iron_document::facet::FacetKind::Axis, f)
                .ok()
                .and_then(|p| store.resolved(c, p))
        })
        .and_then(|v| v.as_f64())
        .unwrap_or(d)
    };
    let label_w = axis("label_w", 160.0);
    let inside = plan.inside.as_ref().map(|i| serde_json::json!({"from": i.from, "to": i.to, "own": i.own, "secs": i.secs, "transition": i.transition.map(|t| t.to_string()), "cursor": axis("cursor", 0.0)}));
    serde_json::json!({"ok": true, "rows": rows, "y0": axis("y0", 0.0), "zoom": zoom, "label_w": label_w, "ruler_h": plan.ruler_h(), "row_h": tv::ROW_H, "top": plan.top(), "inset": plan.inset(), "inside": inside})
}
fn apply_ops(store: &mut Store, label: &str, ops: Vec<Op>) -> Result<u64, String> {
    if ops.is_empty() {
        return Ok(store.authored().version().0);
    }
    let done = store
        .apply(TransactionInput {
            label: label.into(),
            actor: Actor::Human,
            ts: crate::host::timestamp(),
            idempotency_key: None,
            ops: ops.clone(),
            exact: false,
        });
    if done.is_ok() {
        tv::go_to_its_end(store, &ops);
    }
    done
        .map(|a| a.version.0)
        .map_err(|errors| {
            errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ")
        })
}
pub fn key(store: &mut Store, action: &str, clip: &str) -> Result<Value, String> {
    let clip: iron_document::NodeId = clip.parse().map_err(|_| format!("not a node id: {clip}"))?;
    match action {
        "prev" | "next" => {
            let Some(t) = tv::step_key(store, clip, if action == "prev" { -1 } else { 1 }) else {
                return Ok(serde_json::json!({"ok": true, "t": store.clip_time(clip)}));
            };
            // The timeline's page, which carries the pages it shows:
            // the clip's among them, in step (`EN-20`).
            crate::clock::set(
                store,
                &[
                    ("playing", iron_document::Value::Bool(false)),
                    ("t", iron_document::Value::Number(t)),
                ],
            )?;
            Ok(serde_json::json!({"ok": true, "t": t}))
        }
        "toggle" => {
            // The row's: of the clips on its property, the one that is meant at the playhead.
            let ops = tv::key_leaf_ops(store, tv::leaf_of(store.tree(), clip).ok_or("the clip animates nothing")?)?;
            let label = if ops
                .iter()
                .any(|o| matches!(o, iron_document::Op::Delete { .. }))
            {
                "remove key"
            } else {
                "add key"
            };
            let version = apply_ops(store, label, ops)?;
            Ok(serde_json::json!({"ok": true, "version": version}))
        }
        _ => Err(format!(
            "timeline_key: unknown action {action:?} (prev, next, toggle)"
        )),
    }
}
pub fn animate(store: &mut Store, node: &str, leaf: &str, action: &str) -> Result<Value, String> {
    let id: iron_document::NodeId = node.parse().map_err(|_| format!("not a node id: {node}"))?;
    let (ops, label) = match action {
        "key" => {
            let path: iron_document::LeafPath = leaf.parse().map_err(|e| format!("{e}"))?;
            let ops = tv::key_leaf_ops(store, iron_document::Leaf { node: id, path })?;
            let label = if ops
                .iter()
                .any(|o| matches!(o, iron_document::Op::Delete { .. }))
            {
                "remove key"
            } else {
                "add key"
            };
            (ops, label)
        }
        "draw_on" => (tv::draw_on_ops(store, id, 1.0)?, "draw on"),
        _ => {
            return Err(format!(
                "inspect_animate: unknown action {action:?} (key, draw_on)"
            ));
        }
    };
    let version = apply_ops(store, label, ops)?;
    Ok(serde_json::json!({"ok": true, "version": version}))
}

pub fn state_key(store: &Store, key: &str) -> Result<Value, String> {
    use iron_document::machine;
    let doc = store.tree();
    let key: NodeId = key.parse().map_err(|_| format!("not a node id: {key}"))?;
    let clip = doc.live(key).and_then(|n| n.parent).ok_or("not a key")?;
    let prop = doc
        .get::<iron_document::facet::Clip>(clip)
        .and_then(|c| c.prop.constant())
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .ok_or("not a clip's key")?;
    let port = prop
        .strip_prefix("args.")
        .ok_or("not a state key")?
        .to_owned();
    let entity = doc
        .relations_from(clip)
        .find(|r| r.rel == iron_document::RelKind::Animates)
        .map(|r| r.to)
        .ok_or("animates nothing")?;
    let def = iron_document::expand::linked_definition(doc, entity).ok_or("not an instance")?;
    let (m, _) = machine::machines(doc, def)
        .into_iter()
        .find(|(_, p)| *p == port)
        .ok_or("no machine follows it")?;
    let keys = iron_document::time::keys(doc, clip);
    let i = keys
        .iter()
        .position(|k| k.id == key)
        .ok_or("not in its clip")?;
    let word = |v: &iron_document::Value| v.as_str().map(str::to_owned);
    let state = word(&keys[i].value);
    let from = if i > 0 {
        word(&keys[i - 1].value)
    } else {
        doc.leaf(
            entity,
            iron_document::facet::LeafPath::new(iron_document::FacetKind::Args, &port)
                .map_err(|e| e.to_string())?,
        )
        .and_then(|s| s.constant())
        .and_then(word)
    };
    let entity_name = doc
        .get::<iron_document::facet::Name>(entity)
        .and_then(|n| n.text.constant())
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    Ok(
        serde_json::json!({"ok": true, "def": def.to_string(), "machine": m.to_string(), "entity": entity.to_string(), "entity_name": entity_name, "state": state, "from": from.filter(|f| Some(f) != state.as_ref())}),
    )
}

pub fn navigate(store: &mut Store, dx: f64, dy: f64, zoom: f64, at: f64) {
    if (dx != 0. || zoom != 0.)
        && let Err(e) = tv::navigate(store, dx, zoom, at)
    {
        log::warn!("timeline axis: {e}");
    }
    if dy != 0.
        && let Err(e) = tv::scroll(store, dy)
    {
        log::warn!("timeline scroll: {e}");
    }
}
