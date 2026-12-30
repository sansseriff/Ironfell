//! The playheads (plans/specs/timeline.md §4.1, `EN-20`), as the panels read
//! and set them: one per page, and the transport works on the timeline's
//! page (the focused one). The players that move them while they play are
//! the store's (`Store::advance`).

use iron_document::facet::{FacetKind, LeafPath};
use iron_document::{NodeId, Op, Slot, Store, Value};

/// The page the transport and timeline work on.
pub fn page(store: &Store) -> Option<NodeId> {
    iron_document::timeline_view::page(store)
}

/// A field of `page`'s clock as read (a gesture's preview counts).
pub fn read_on(store: &Store, page: NodeId, field: &str) -> Option<Value> {
    let clock = store.clock_of(page)?;
    let path = LeafPath::new(FacetKind::Clock, field).ok()?;
    store.resolved(clock, path)
}

/// A field of the timeline page's clock.
pub fn read(store: &Store, field: &str) -> Option<Value> {
    read_on(store, page(store)?, field)
}

/// Whether the timeline page's playhead plays.
pub fn playing(store: &Store) -> bool {
    read(store, "playing") == Some(Value::Bool(true))
}

/// Whether `page`'s playhead plays.
pub fn playing_on(store: &Store, page: NodeId) -> bool {
    read_on(store, page, "playing") == Some(Value::Bool(true))
}

/// Where the timeline page's last clip ends: the default stop for a clock
/// with no loop.
pub fn end_of_clips(store: &Store) -> f64 {
    // Keyed states run their transitions past their keys.
    page(store).map_or(0.0, |p| iron_document::timeline_view::clips_end(store, p))
}

/// Play one clip of its page, from its beginning to its end, or stand at one
/// of the two: what reading a `go` does (narrative-panel.md §10).
pub fn go(store: &mut Store, clip: NodeId, how: &str) -> Result<serde_json::Value, String> {
    let doc = store.tree();
    if !doc.live(clip).is_some_and(|n| n.ty.name() == "clip") {
        return Err(format!("{clip} is no clip"));
    }
    let page = iron_document::composition::composition_of(doc, clip).ok_or("the clip is on no page")?;
    let start = iron_document::time::start(doc, clip);
    let end = start + iron_document::time::length(&iron_document::time::keys(doc, clip));
    let n = Value::Number;
    let (t, plays) = match how {
        "play" => (start, end > start),
        // The reader is quicker than the picture: it catches up.
        "on" => (Some(store.playhead(page)).filter(|t| *t < end).unwrap_or(start), end > start),
        "start" => (start, false),
        "end" => (end, false),
        _ => return Err(format!("unknown way to go {how:?}: play, on, start or end")),
    };
    set_on(store, page, &[("playing", Value::Bool(plays)), ("until", n(if plays { end } else { 0. })), ("t", n(t))])?;
    Ok(serde_json::json!({"ok": true, "page": page.to_string(), "start": start, "end": end}))
}

/// Set fields of the timeline page's clock as one session op batch
/// (creating the clock if needed).
pub fn set(store: &mut Store, fields: &[(&str, Value)]) -> Result<(), String> {
    let page = page(store).ok_or("there is no page to play")?;
    set_on(store, page, fields)
}

/// Set fields of `page`'s clock, and of the pages it shows through embeds:
/// until an embed maps time of its own (`EN-16`), what a page shows plays
/// in step with it (`EN-20`).
pub fn set_on(store: &mut Store, page: NodeId, fields: &[(&str, Value)]) -> Result<(), String> {
    for p in store.pages_shown_from(page) {
        set_one(store, p, fields)?;
    }
    Ok(())
}

fn set_one(store: &mut Store, page: NodeId, fields: &[(&str, Value)]) -> Result<(), String> {
    let clock = store.ensure_clock(page).map_err(|e| e.message)?;
    // `t` goes through `set_playhead`, which resamples once.
    let mut ops = Vec::new();
    for (field, value) in fields {
        if *field == "t" {
            continue;
        }
        let path = LeafPath::new(FacetKind::Clock, field).map_err(|e| e.to_string())?;
        ops.push(Op::Set {
            id: clock,
            path,
            slot: Slot::Const(value.clone()),
        });
    }
    if !ops.is_empty() {
        store.apply_session(ops).map_err(|e| e.message)?;
    }
    if let Some((_, v)) = fields.iter().find(|(f, _)| *f == "t") {
        // Time starts at 0.
        let t = v.as_f64().ok_or("clock.t is a number")?.max(0.0);
        store.set_playhead(page, t);
    }
    Ok(())
}

pub fn clock_read(store: &mut Store) -> Result<serde_json::Value, String> {
    let n = |f: &str| self::read(store, f).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let page = self::page(store);
    let id = page.and_then(|p| store.clock_of(p));
    Ok(serde_json::json!({
        "ok": true,
        "page": page.map(|p| p.to_string()).unwrap_or_default(),
        "page_name": page.and_then(|p| store.tree().get::<iron_document::facet::Name>(p).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned)).unwrap_or_default(),
        "id": id.map(|c| c.to_string()).unwrap_or_default(),
        "t": page.map_or(0.0, |p| store.playhead(p)),
        "playing": self::playing(store),
        "autokey": iron_document::timeline_view::autokey(store),
        "rate": if id.is_some() { n("rate") } else { 1.0 },
        "loop_in": n("loop_in"),
        "loop_out": n("loop_out"),
        "end": self::end_of_clips(store),
    }))
}

pub fn clock_set(store: &mut Store, fields: &str) -> Result<serde_json::Value, String> {
    let map: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&fields).map_err(|e| format!("clock_set: {e}"))?;
    let mut out: Vec<(&str, iron_document::Value)> = Vec::new();
    for (k, v) in &map {
        let value = match (k.as_str(), v) {
            ("playing" | "autokey", serde_json::Value::Bool(b)) => iron_document::Value::Bool(*b),
            ("t" | "rate" | "loop_in" | "loop_out", serde_json::Value::Number(x)) => {
                iron_document::Value::Number(x.as_f64().unwrap_or(0.0))
            }
            _ => return Err(format!("clock_set: bad field {k} = {v}")),
        };
        out.push((k.as_str(), value));
    }
    // Whoever plays or stops it here plays it on.
    if map.contains_key("playing") {
        out.push(("until", iron_document::Value::Number(0.0)));
    }
    self::set(store, &out)?;
    let t = self::page(store).map_or(0.0, |p| store.playhead(p));
    Ok(serde_json::json!({"ok": true, "t": t}))
}

pub fn timeline_axis(store: &mut Store, fields: &str) -> Result<serde_json::Value, String> {
    use iron_document::timeline_view as tv;
    let v: serde_json::Value =
        serde_json::from_str(&fields).map_err(|e| format!("timeline_axis: {e}"))?;
    let n = |k: &str| v.get(k).and_then(|x| x.as_f64());
    if let Some(part) = v
        .get("open")
        .and_then(|x| x.as_str())
        .and_then(|x| x.parse::<iron_document::NodeId>().ok())
    {
        // A part's rows inside a transition, open or closed (session).
        store.set_inside_open(part, v.get("on").and_then(|x| x.as_bool()).unwrap_or(true));
    } else if let (Some(t0), Some(pps)) = (n("t0"), n("pps")) {
        // Put the axis back where it was (the state editor, leaving a
        // transition, restores the document's view).
        let comp = tv::find(store).ok_or("no timeline composition")?;
        let set = |f: &str, v: f64| iron_document::Op::Set {
            id: comp,
            path: iron_document::facet::LeafPath::new(iron_document::facet::FacetKind::Axis, f)
                .expect("axis field"),
            slot: iron_document::Slot::Const(iron_document::Value::Number(v)),
        };
        store
            .apply_session(vec![
                set("t0", t0.max(0.0)),
                set("pps", pps.clamp(tv::PPS.0, tv::PPS.1)),
                set("y0", n("y0").unwrap_or(0.0).max(0.0)),
            ])
            .map_err(|e| e.message)?;
    } else if let Some(t) = n("cursor") {
        // The playhead inside a transition (its preview), seconds.
        let comp = tv::find(store).ok_or("no timeline composition")?;
        store
            .apply_session(vec![iron_document::Op::Set {
                id: comp,
                path: iron_document::facet::LeafPath::new(
                    iron_document::facet::FacetKind::Axis,
                    "cursor",
                )
                .expect("axis field"),
                slot: iron_document::Slot::Const(iron_document::Value::Number(t.max(0.0))),
            }])
            .map_err(|e| e.message)?;
    } else if let Some(w) = n("fit") {
        tv::fit(store, w)?;
    } else if let Some(dy) = n("scroll") {
        tv::scroll(store, dy)?;
    } else {
        tv::navigate(
            store,
            n("pan").unwrap_or(0.0),
            n("zoom").unwrap_or(0.0),
            n("at").unwrap_or(0.0),
        )?;
    }
    let comp = tv::find(store).ok_or("no timeline composition")?;
    let read = |f: &str| {
        iron_document::facet::LeafPath::new(iron_document::facet::FacetKind::Axis, f)
            .ok()
            .and_then(|p| store.resolved(comp, p))
            .and_then(|v| v.as_f64())
    };
    Ok(serde_json::json!({"ok": true, "t0": read("t0"), "pps": read("pps"), "y0": read("y0")}))
}

pub fn machine_view(store: &Store, node: &str) -> Result<serde_json::Value, String> {
    use iron_document::{NodeId, expand, machine};
    let doc = store.tree();
    let name_of = |n: NodeId| {
        doc.get::<iron_document::facet::Name>(n)
            .and_then(|x| x.text.constant())
            .and_then(|v| v.as_str())
            .map(str::to_owned)
    };
    let read = |l: iron_document::Leaf| store.resolved(l.node, l.path);
    let text = |n: NodeId, p: &str| {
        read(iron_document::Leaf {
            node: n,
            path: p.parse().expect("declared"),
        })
        .and_then(|v| v.as_str().map(str::to_owned))
    };
    let num = |n: NodeId, p: &str| {
        read(iron_document::Leaf {
            node: n,
            path: p.parse().expect("declared"),
        })
        .and_then(|v| v.as_f64())
    };
    let kids = |n: NodeId, t: &str| {
        doc.children(n)
            .iter()
            .copied()
            .filter(|c| !c.is_expanded() && doc.live(*c).is_some_and(|x| x.ty.name() == t))
            .collect::<Vec<_>>()
    };
    let pin = store.pinned_state().cloned();
    let pinned = pin.as_ref().map(|p| serde_json::json!({"def": p.def.to_string(), "name": name_of(p.def), "machine": p.machine.to_string(), "state": p.state, "scrub": p.scrub.as_ref().map(|(f, t, x)| serde_json::json!({"from": f, "to": t, "progress": x}))}));
    // Which component: the main the node is in, else the instance it shows.
    let node: Option<NodeId> = node.parse().ok().filter(|&n| doc.is_live(n));
    let main = node
        .map(|n| n.path()[0])
        .filter(|&m| expand::main_definition(doc, m).is_some());
    let entity = if main.is_some() {
        None
    } else {
        node.and_then(|n| {
            if doc.live(n).is_some_and(|x| x.ty.name() == "entity") {
                Some(n)
            } else {
                iron_document::composition::figured_by(doc, n)
            }
        })
    };
    // A definition named directly: the editor opened on a component.
    let named_def = node.filter(|&n| doc.live(n).is_some_and(|x| x.ty.name() == "definition"));
    let entity = if named_def.is_some() { None } else { entity };
    let def = named_def
        .or_else(|| main.and_then(|m| expand::main_definition(doc, m)))
        .or_else(|| entity.and_then(|e| expand::linked_definition(doc, e)));
    let Some(def) = def else {
        return Ok(
            serde_json::json!({"ok": true, "view": null, "pinned": pinned, "shared": store.shared_edits()}),
        );
    };
    let machines: Vec<serde_json::Value> = machine::machines(doc, def)
            .into_iter()
            .map(|(m, port)| {
                let states: Vec<String> = machine::state_names(doc, m);
                let transitions: Vec<_> = kids(m, "transition").into_iter().map(|t| {
                    let tweens: Vec<_> = kids(t, "tween").into_iter().map(|w| serde_json::json!({
                        "id": w.to_string(), "channel": text(w, "tween.channel"), "start": num(w, "tween.start"), "end": num(w, "tween.end"), "ease": text(w, "tween.ease"),
                        "shaped": matches!(read(iron_document::Leaf { node: w, path: "tween.shape".parse().expect("declared") }), Some(iron_document::Value::Fn(_))),
                    })).collect();
                    serde_json::json!({"id": t.to_string(), "name": name_of(t), "from": text(t, "transition.from"), "to": text(t, "transition.to"), "ms": num(t, "transition.ms"), "ease": text(t, "transition.ease"), "tweens": tweens,
                        "ms_formula": doc.leaf(t, "transition.ms".parse().expect("declared")).is_some_and(|s| s.expr().is_some())})
                }).collect();
                let mc = machine::copy_of(doc, entity, m);
                let mut pairs = Vec::new();
                for a in &states {
                    for b in states.iter().filter(|b| *b != a) {
                        let p = machine::plan(doc, &read, def, mc, a, b);
                        let moves = machine::arrow(doc, &read, def, m, a, b).map(|x| x.2).unwrap_or_default();
                        pairs.push(serde_json::json!({"from": a, "to": b, "transition": p.as_ref().map(|p| machine::copy_source(p.transition).to_string()), "ms": p.as_ref().map(|p| p.ms), "moves": moves}));
                    }
                }
                // Each state's pose: a value per channel, which it sets (the
                // rest are the channel's rest value), and for each set one
                // the patch it comes from and the states that share it.
                let all = machine::patches(doc, m);
                let state_ids: Vec<_> = kids(m, "state").into_iter().map(|s| {
                    let name = name_of(s).unwrap_or_default();
                    let pose = machine::pose(doc, &read, def, m, &name).unwrap_or_default();
                    let mut own = Vec::new();
                    let mut by = serde_json::Map::new();
                    for (_, c, _) in machine::channels(doc, def) {
                        let Some(p) = iron_document::variation::winner(&all, &states, &name, &c) else { continue };
                        let ties = iron_document::variation::ties(&all, &states, &name, &c).len();
                        by.insert(c.clone(), serde_json::json!({"patch": p.id.to_string(), "states": p.region.values(&states), "ties": ties}));
                        own.push(c);
                    }
                    let values: serde_json::Map<String, serde_json::Value> = machine::channels(doc, def).into_iter().map(|(c, n, _)| (n, pose.get(&c).map_or(serde_json::Value::Null, shown_value))).collect();
                    serde_json::json!({"id": s.to_string(), "name": name_of(s), "pose": values, "own": own, "by": by})
                }).collect();
                let current = entity.map(|e| {
                    let leaf = iron_document::Leaf { node: e, path: iron_document::facet::LeafPath::new(iron_document::FacetKind::Args, &port).expect("an argument path") };
                    let state = read(leaf).and_then(|v| v.as_str().map(str::to_owned));
                    let run = machine_running(store, &read, def, m, e, leaf);
                    serde_json::json!({"state": state, "transition": run.as_ref().map(|r| r.0.to_string()), "progress": run.as_ref().map(|r| r.1), "from": run.as_ref().map(|r| r.2.clone()), "to": run.as_ref().map(|r| r.3.clone())})
                });
                serde_json::json!({
                    "id": m.to_string(), "port": port, "states": state_ids, "transitions": transitions, "pairs": pairs,
                    "layout": if machine::is_strip(doc, &read, m) { "strip" } else { "graph" },
                    "order": machine::strip_order(doc, &read, m),
                    "pinned": pin.as_ref().filter(|p| p.machine == m).map(|p| p.state.clone()),
                    "default": doc.children(def).iter().copied().find(|&c| doc.get::<iron_document::facet::Port>(c).is_some() && name_of(c).as_deref() == Some(port.as_str())).and_then(|c| doc.get::<iron_document::facet::Port>(c).and_then(|p| p.signal.constant()).and_then(|v| v.as_str()).map(str::to_owned)),
                    "current": current,
                })
            })
            .collect();
    // The component's main, for "Edit main" from an instance.
    let main_of = expand::main_of(doc, def);
    // Each channel with the parts that read it (the editor's rows are
    // parts and their properties): the part as the main shows it.
    let readers = machine::readers(doc, def);
    let channels: Vec<_> = machine::channels(doc, def).into_iter().map(|(c, n, rest)| {
            let kind = match rest { iron_document::Value::Color(_) => "color", iron_document::Value::Str(_) => "text", _ => "number" };
            let parts: Vec<_> = readers.get(&c).into_iter().flatten().map(|(p, path)| serde_json::json!({
                "node": p.to_string(), "shown": main_of.and_then(|u| NodeId::expanded(u, *p)).map(|s| s.to_string()), "name": name_of(*p).unwrap_or_else(|| doc.live(*p).map_or("part", |x| x.ty.name()).to_owned()), "path": path.to_string(),
            })).collect();
            serde_json::json!({"id": c.to_string(), "name": n, "rest": shown_value(&rest), "kind": kind, "parts": parts})
        }).collect();
    Ok(
        serde_json::json!({"ok": true, "pinned": pinned, "shared": store.shared_edits(), "view": {
            "def": def.to_string(), "name": name_of(def), "main": main.map(|m| m.to_string()), "entity": entity.map(|e| e.to_string()), "machines": machines, "channels": channels, "main_of": main_of.map(|u| u.to_string()),
        }}),
    )
}

/// A channel's value as the state editor shows it: a number, a colour as
/// `#rrggbbaa`, or words.
fn shown_value(v: &iron_document::Value) -> serde_json::Value {
    match v {
        iron_document::Value::Number(x) => serde_json::json!(x),
        iron_document::Value::Str(t) => serde_json::json!(t),
        other => serde_json::json!(other.to_string()),
    }
}

/// The transition an instance's machine `m` (a definition's) is going
/// through now: the keyed one the clock drives, else one an event started
/// (the player's last advance). (the definition's transition, progress,
/// from, to).
pub fn machine_running(
    store: &iron_document::Store,
    read: &dyn Fn(iron_document::Leaf) -> Option<iron_document::Value>,
    def: iron_document::NodeId,
    m: iron_document::NodeId,
    entity: iron_document::NodeId,
    leaf: iron_document::Leaf,
) -> Option<(iron_document::NodeId, f64, String, String)> {
    use iron_document::machine;
    let doc = store.tree();
    if let Some((t, p, f, g)) = machine::progress_at(
        doc,
        read,
        def,
        machine::copy_of(doc, Some(entity), m),
        leaf,
        &|c| store.clip_time(c),
    ) {
        return Some((machine::copy_source(t), p, f, g));
    }
    store.running_machines().iter().find_map(|r| {
        let t = machine::copy_source(r.transition);
        (r.entity == entity && doc.live(t).and_then(|n| n.parent) == Some(m))
            .then(|| (t, r.progress, r.from.clone(), r.to.clone()))
    })
}
