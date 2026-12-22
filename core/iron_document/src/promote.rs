//! Promotion, part 1 (`EN-22`, plans/notes/promotion-to-behaviour.md): clips
//! on a page's timeline that animate one instance's parts become a
//! behaviour of its component, in one transaction of ordinary ops.
//!
//! The stops (the selection's first and last moments, or times given)
//! become states; each leg between two stops a transition whose tweens are
//! the keyed motion, placed on its progress; each animated part's property
//! a channel the part is bound to. The clips are replaced by one clip that
//! keys the new state input at each leg's start, its `span` the leg's
//! length, so the page plays the same as before. Nothing at runtime is
//! new: the machine is an ordinary machine.

use crate::facet::{LeafPath, LeafStruct};
use crate::id::NodeId;
use crate::machine::{self, children, differs, name_of, named, order_after_last, recordable, ty};
use crate::op::Op;
use crate::order::OrderKey;
use crate::document::{RelKind, Relation};
use crate::value::{Slot, Value};
use crate::variation::Region;
use crate::Tree;
use std::collections::BTreeMap;

/// What to promote: the instance, its clips, the new machine's name (its
/// state input's), and optionally the states' names, the stops' times on
/// the page, and clips whose final value becomes an input of the
/// component.
#[derive(Clone, Debug)]
pub struct Ask {
    pub entity: NodeId,
    pub clips: Vec<NodeId>,
    pub machine: String,
    pub states: Vec<String>,
    pub at: Vec<f64>,
    pub inputs: Vec<NodeId>,
}

/// A promotion planned: its ops, and what it does to the rest of the
/// document.
#[derive(Clone, Debug)]
pub struct Plan {
    pub ops: Vec<Op>,
    pub definition: NodeId,
    pub machine: NodeId,
    pub states: Vec<String>,
    pub stops: Vec<f64>,
    /// The clip keying the new state input.
    pub clip: NodeId,
    /// Other instances of the component whose drawing changes: they start
    /// in the first state's look.
    pub changes: Vec<NodeId>,
}

/// One clip's property: the template part, the leaf, its keys on the
/// page's time (time, value, easing into the next), its value now.
struct Track {
    clip: NodeId,
    part: NodeId,
    path: LeafPath,
    keys: Vec<(f64, Value, String)>,
    now: Value,
}

impl Track {
    /// The value at page time `t`: the clip's, or before its first key what
    /// the part shows without it.
    fn at(&self, t: f64) -> Value {
        let Some(i) = self.keys.iter().rposition(|k| k.0 <= t + 1e-9) else { return self.now.clone() };
        let (a, b) = (&self.keys[i], self.keys.get(i + 1));
        match b {
            Some(b) if a.2 != "hold" && b.0 > a.0 => crate::time::lerp(&a.1, &b.1, crate::time::ease(&a.2, (t - a.0) / (b.0 - a.0))).unwrap_or_else(|| a.1.clone()),
            _ => a.1.clone(),
        }
    }

    fn label(&self, doc: Tree<'_>) -> String {
        format!("{}.{}", name_of(doc, self.part).unwrap_or_else(|| self.part.to_string()), self.path)
    }
}

fn secs(t: f64) -> String {
    format!("{}s", (t * 1000.0).round() / 1000.0)
}

/// Plan the promotion `ask`, or say why it cannot be done.
pub fn plan(doc: Tree<'_>, ask: &Ask) -> Result<Plan, String> {
    let entity = ask.entity;
    let def = crate::expand::linked_definition(doc, entity).ok_or_else(|| format!("{entity} is not an instance of a component"))?;
    let port = ask.machine.trim().replace(' ', "_");
    if port.is_empty() || !port.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return Err("name the behaviour: letters, digits and _ (it becomes the component's state input)".into());
    }
    if children(doc, def, "port_spec").iter().any(|&p| name_of(doc, p).as_deref() == Some(port.as_str())) {
        return Err(format!("the component already has an input {port:?}"));
    }
    if ask.clips.is_empty() {
        return Err("pick the clips to promote".into());
    }
    let templates = children(doc, def, "template");
    let timeline = doc.live(ask.clips[0]).and_then(|n| n.parent).ok_or_else(|| format!("no clip {}", ask.clips[0]))?;
    let mut tracks: Vec<Track> = Vec::new();
    for &clip in &ask.clips {
        if doc.live(clip).map(|n| (n.ty.name(), n.parent)) != Some(("clip", Some(timeline))) {
            return Err(format!("{clip} is not a clip on the same page's timeline as {}", ask.clips[0]));
        }
        let path: LeafPath = doc.get::<crate::facet::Clip>(clip).and_then(|c| c.prop.constant()).and_then(|v| v.as_str()).unwrap_or("").parse().map_err(|e| format!("{clip}: {e}"))?;
        let rels: Vec<_> = doc.relations_from(clip).filter(|r| r.rel == RelKind::Animates).collect();
        let [rel] = rels[..] else { return Err(format!("{clip} animates {} things; promote a clip on one part", rels.len())) };
        let Some((owner, part)) = rel.to.expanded_parts() else { return Err(format!("{clip} animates {}, not a part of the instance", rel.to)) };
        let pictured = if doc.live(owner).is_some_and(|n| n.ty.name() == "entity") { Some(owner) } else { crate::expand::use_entity(doc, owner) };
        if pictured != Some(entity) {
            return Err(format!("{clip} animates a part of another instance"));
        }
        if part.is_expanded() || !templates.iter().any(|&t| doc.is_ancestor(t, part)) {
            return Err(format!("{clip} animates a part inside a part; only the component's own parts can be promoted"));
        }
        let slot = doc.leaf(part, path).ok_or_else(|| format!("{part} has no {path}"))?;
        let now = slot.constant().cloned().ok_or_else(|| format!("{path} on {} is set by a formula", name_of(doc, part).unwrap_or_default()))?;
        let start = crate::time::start(doc, clip) + rel.data.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let keys: Vec<(f64, Value, String)> = crate::time::keys(doc, clip).into_iter().map(|k| (start + k.t, k.value, k.easing)).collect();
        if keys.iter().any(|k| !recordable(path, &k.1)) {
            return Err(format!("{clip}: only numbers, colours and words become a behaviour"));
        }
        let track = Track { clip, part, path, keys, now };
        if tracks.iter().any(|t| t.part == part && t.path == path) {
            return Err(format!("two clips animate {}", track.label(doc)));
        }
        tracks.push(track);
    }
    // The stops: the first and last moments unless given.
    let stops: Vec<f64> = if ask.at.is_empty() {
        let first = tracks.iter().filter_map(|t| t.keys.first()).map(|k| k.0).fold(f64::INFINITY, f64::min);
        let last = tracks.iter().filter_map(|t| t.keys.last()).map(|k| k.0).fold(f64::NEG_INFINITY, f64::max);
        vec![first, last]
    } else {
        ask.at.clone()
    };
    if stops.len() < 2 || stops.windows(2).any(|w| !(w[1] > w[0] + 1e-9)) {
        return Err("give two or more stops, each later than the one before".into());
    }
    let states: Vec<String> = if ask.states.is_empty() {
        if stops.len() == 2 { vec!["start".into(), "end".into()] } else { (1..=stops.len()).map(|i| format!("stop_{i}")).collect() }
    } else {
        ask.states.iter().map(|s| machine::state_name(s)).collect::<Result<_, _>>()?
    };
    if states.len() != stops.len() {
        return Err(format!("{} states for {} stops", states.len(), stops.len()));
    }
    if (1..states.len()).any(|i| states[..i].contains(&states[i])) {
        return Err("each state needs its own name".into());
    }
    // Each leg's tweens: a track moves along one stretch of keys within it.
    let mut legs: Vec<Vec<(usize, f64, f64, String)>> = Vec::new();
    for (i, w) in stops.windows(2).enumerate() {
        let (t0, t1) = (w[0], w[1]);
        let d = t1 - t0;
        let mut leg = Vec::new();
        for (j, tr) in tracks.iter().enumerate() {
            let moving: Vec<_> = tr.keys.windows(2).filter(|k| k[0].0 < t1 - 1e-9 && k[1].0 > t0 + 1e-9 && differs(&k[0].1, &k[1].1)).collect();
            match moving[..] {
                [] => {}
                [k] => {
                    if k[0].0 < t0 - 1e-9 || k[1].0 > t1 + 1e-9 {
                        return Err(format!("{} moves across the stop at {}: put the stops at its keys", tr.label(doc), secs(if k[0].0 < t0 { t0 } else { t1 })));
                    }
                    // Words, and a held key, change at the next key.
                    let steps = k[0].2 == "hold" || !matches!(k[0].1, Value::Number(_) | Value::Color(_));
                    let (a, b) = ((k[0].0 - t0) / d, (k[1].0 - t0) / d);
                    leg.push(if steps { (j, b, b, "linear".into()) } else { (j, a, b, k[0].2.clone()) });
                }
                _ => return Err(format!("{} has a key at {} between {} and {}: add a stop there", tr.label(doc), secs(moving[0][1].0), states[i], states[i + 1])),
            }
        }
        legs.push(leg);
    }
    // Clips elsewhere on these parts would stop playing once they follow a
    // channel (a leaf is bound or animated, not both).
    // Every copy of a part: under the component's holders (its entities, its
    // main) and the entities' pictures.
    let holders = crate::expand::holders_of(doc, def);
    let owners: Vec<NodeId> = holders.iter().flat_map(|&h| std::iter::once(h).chain(crate::composition::figures_of(doc, h))).collect();
    let mut broken = Vec::new();
    for tr in &tracks {
        for copy in std::iter::once(tr.part).chain(owners.iter().filter_map(|&h| NodeId::expanded(h, tr.part))) {
            for r in doc.relations_to(copy).filter(|r| r.rel == RelKind::Animates && doc.is_live(r.from) && !ask.clips.contains(&r.from)) {
                if doc.get::<crate::facet::Clip>(r.from).and_then(|c| c.prop.constant()).and_then(|v| v.as_str()) == Some(tr.path.to_string().as_str()) {
                    let page = crate::time::home(doc, r.from).and_then(|p| name_of(doc, p)).unwrap_or_default();
                    broken.push(format!("{} ({} on page {page})", name_of(doc, r.from).unwrap_or_else(|| r.from.to_string()), tr.label(doc)));
                }
            }
        }
    }
    if !broken.is_empty() {
        return Err(format!("promoting would stop other clips playing: {}; promote them together or remove them first", broken.join(", ")));
    }
    let first: Vec<Value> = tracks.iter().map(|t| t.at(stops[0])).collect();
    let changes: Vec<NodeId> = if tracks.iter().zip(&first).any(|(t, v)| differs(&t.now, v)) {
        holders.iter().copied().filter(|&h| h != entity && doc.live(h).is_some_and(|n| n.ty.name() == "entity")).collect()
    } else {
        Vec::new()
    };

    // The ops, ids in the order made.
    let mut next = doc.next_id();
    let mut take = || {
        let id = next;
        next = next.offset(1);
        id
    };
    let (mut ops, m) = machine::new_machine_ops(doc, def, &port, &states, &mut take);
    let text = |t: &str| Slot::Const(Value::Str(t.into()));
    let num = |x: f64| Slot::Const(Value::Number(x));
    // A channel per track, resting at the first stop's value; the part
    // bound to it.
    let mut order = OrderKey::after(&OrderKey::after(&order_after_last(doc, def)));
    let mut names: Vec<String> = machine::channels(doc, def).into_iter().map(|(_, n, _)| n).collect();
    let mut channel_of = Vec::new();
    for (tr, rest) in tracks.iter().zip(&first) {
        let base = format!("{}_{}", name_of(doc, tr.part).unwrap_or_else(|| "part".into()), tr.path.field).replace([' ', '-'], "_");
        let mut name = base.clone();
        let mut k = 2;
        while names.contains(&name) {
            name = format!("{base}_{k}");
            k += 1;
        }
        names.push(name.clone());
        let ch = take();
        let mut c = crate::facet::Channel::default();
        c.value = Slot::Const(rest.clone());
        ops.push(Op::Create { id: ch, ty: ty("channel"), parent: Some(def), order: order.clone(), facets: vec![named(&name), c.wrap()] });
        order = OrderKey::after(&order);
        ops.push(Op::Set { id: tr.part, path: tr.path, slot: Slot::bound(crate::expr::Expr::Ref(crate::expr::Leaf { node: ch, path: "channel.value".parse().expect("declared") })) });
        channel_of.push(name);
    }
    // An input for each clip asked: its final value, which every state
    // showing that value reads.
    let mut input_of: BTreeMap<usize, NodeId> = BTreeMap::new();
    for &c in &ask.inputs {
        let j = tracks.iter().position(|t| t.clip == c).ok_or_else(|| format!("{c} is not one of the clips promoted"))?;
        let spec = take();
        let mut p = crate::facet::Port::default();
        p.kind = text("value");
        p.dir = Slot::Const(Value::Enum("in".into()));
        p.signal = Slot::Const(tracks[j].at(*stops.last().expect("two stops")));
        ops.push(Op::Create { id: spec, ty: ty("port_spec"), parent: Some(def), order: order.clone(), facets: vec![named(&channel_of[j]), p.wrap()] });
        order = OrderKey::after(&order);
        input_of.insert(j, spec);
    }
    // The states' values: each state sets what differs from the first's
    // (where the channels rest).
    let mut k = (0..states.len()).fold(OrderKey::first(), |k, _| OrderKey::after(&k));
    for (i, s) in states.iter().enumerate() {
        let mut args = crate::facet::Args::default();
        for (j, tr) in tracks.iter().enumerate() {
            let v = tr.at(stops[i]);
            let last = tr.at(*stops.last().expect("two stops"));
            match input_of.get(&j).filter(|_| !differs(&v, &last)) {
                Some(&spec) => args.insert(&channel_of[j], Slot::bound(crate::expr::Expr::Ref(crate::expr::Leaf { node: spec, path: "port.signal".parse().expect("declared") }))),
                None if i > 0 && differs(&v, &first[j]) => args.insert(&channel_of[j], Slot::Const(v)),
                None => {}
            }
        }
        if args.slots.is_empty() {
            continue;
        }
        let mut f = crate::facet::Patch::default();
        f.states = Slot::Const(Value::Str(Region::only(s).print()));
        ops.push(Op::Create { id: take(), ty: ty("patch"), parent: Some(m), order: k.clone(), facets: vec![f.wrap(), args.wrap()] });
        k = OrderKey::after(&k);
    }
    // A transition per leg, its tweens the keyed motion.
    for (i, leg) in legs.iter().enumerate() {
        let t = take();
        let mut tf = crate::facet::Transition::default();
        tf.from = text(&states[i]);
        tf.to = text(&states[i + 1]);
        tf.ms = num((stops[i + 1] - stops[i]) * 1000.0);
        tf.ease = text("linear");
        ops.push(Op::Create { id: t, ty: ty("transition"), parent: Some(m), order: k.clone(), facets: vec![tf.wrap(), named(&format!("{} to {}", states[i], states[i + 1]))] });
        k = OrderKey::after(&k);
        let mut wk = OrderKey::first();
        for (j, a, b, ease) in leg {
            let mut w = crate::facet::Tween::default();
            w.channel = text(&channel_of[*j]);
            w.start = num(*a);
            w.end = num(*b);
            w.ease = text(ease);
            ops.push(Op::Create { id: take(), ty: ty("tween"), parent: Some(t), order: wk.clone(), facets: vec![w.wrap()] });
            wk = OrderKey::after(&wk);
        }
    }
    // The page keys the state: each leg's next state at its start, over
    // the leg.
    for tr in &tracks {
        ops.push(Op::Delete { id: tr.clip });
    }
    let clip = take();
    let mut timing = crate::facet::Timing::default();
    timing.start = num(0.0);
    let mut c = crate::facet::Clip::default();
    c.prop = text(&format!("args.{port}"));
    let after = doc.children(timeline).iter().filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max().map_or_else(OrderKey::first, |o| OrderKey::after(&o));
    let label = format!("{} {port}", name_of(doc, entity).unwrap_or_else(|| "instance".into()));
    ops.push(Op::Create { id: clip, ty: ty("clip"), parent: Some(timeline), order: after, facets: vec![timing.wrap(), c.wrap(), named(&label)] });
    let mut kk = OrderKey::first();
    for (i, w) in stops.windows(2).enumerate() {
        let mut key = crate::facet::Key::default();
        key.t = num(w[0]);
        key.value = Slot::Const(Value::Enum(states[i + 1].clone()));
        key.easing = Slot::Const(Value::Enum("hold".into()));
        key.span = num(w[1] - w[0]);
        ops.push(Op::Create { id: take(), ty: ty("key"), parent: Some(clip), order: kk.clone(), facets: vec![key.wrap()] });
        kk = OrderKey::after(&kk);
    }
    let rel = doc.next_relation_ids(1)[0];
    ops.push(Op::Link { rel: Relation { id: rel, from: clip, to: entity, rel: RelKind::Animates, data: BTreeMap::new() } });
    Ok(Plan { ops, definition: def, machine: m, states, stops, clip, changes })
}

/// The instance whose part `node` is (a picture's copy of a part of its
/// component), if it is one.
pub fn instance_of_part(doc: Tree<'_>, node: NodeId) -> Option<NodeId> {
    let (owner, part) = node.expanded_parts()?;
    let entity = if doc.live(owner).is_some_and(|n| n.ty.name() == "entity") { owner } else { crate::expand::use_entity(doc, owner)? };
    let def = crate::expand::linked_definition(doc, entity)?;
    (!part.is_expanded() && children(doc, def, "template").iter().any(|&t| doc.is_ancestor(t, part))).then_some(entity)
}

/// The clips animating `entity`'s parts, through any of its pictures.
pub fn clips_of(doc: Tree<'_>, entity: NodeId) -> Vec<NodeId> {
    let Some(def) = crate::expand::linked_definition(doc, entity) else { return Vec::new() };
    let owners: Vec<NodeId> = std::iter::once(entity).chain(crate::composition::figures_of(doc, entity)).collect();
    let mut out = Vec::new();
    for t in children(doc, def, "template") {
        for part in doc.descendants(t).into_iter().filter(|p| !p.is_expanded()) {
            for copy in owners.iter().filter_map(|&o| NodeId::expanded(o, part)) {
                for r in doc.relations_to(copy).filter(|r| r.rel == RelKind::Animates && doc.is_live(r.from)) {
                    if !out.contains(&r.from) {
                        out.push(r.from);
                    }
                }
            }
        }
    }
    out
}
