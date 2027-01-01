//! The timeline as a composition (plans/specs/timeline.md §4.3, §5): a
//! session 2D composition generated from the document's clips, drawn by an
//! ordinary composition view in the `timeline` notation (`std:timeline`).
//!
//! **Structure is generated; values are bound.** A [`Plan`] says what the
//! timeline shows: its rows (by object, then property), each clip's segments,
//! the ruler's extent and tick spacing, which clips are in error. The view
//! is regenerated only when the plan changes. Positions are bindings on the
//! clips' leaves, the session clock and the composition's `axis`, so
//! retiming a clip moves its segment without regenerating, and dragging a
//! segment edits the clip by binding inversion (the axis is held, §4.2).
//! Static pieces are bound to expressions that read no free leaf, so a drag
//! cannot move them.
//!
//! **Reconciled by key.** Every generated node is named for what it stands
//! for (`seg <clip> <target>`), and regeneration keeps the nodes whose key
//! survives, so session ids and the selection survive too.

use crate::Tree;
use crate::document::{RelKind, Relation};
use crate::expr::{Expr, Leaf};
use crate::facet::{Axis, Composition, ContextOf, Corners, Facet, FacetKind, Fill, Font, LeafPath, LeafStruct, Name, Size, Stroke, Text, Track, Transform2d};
use crate::id::NodeId;
use crate::op::Op;
use crate::order::OrderKey;
use crate::registry::TypeId;
use crate::value::{Slot, Value};
use crate::{Store, StoreCore};
use std::collections::{BTreeMap, BTreeSet};

/// The session composition's name, as a view's source names it.
pub const TIMELINE: &str = "timeline";
/// Its notation, whose built-in context is `std:timeline`.
pub const NOTATION: &str = "timeline";

/// The ruler's height and a row's, in document px, which a view at 100%
/// shows as CSS px: the ruler is as tall as the transport the DOM column
/// puts over its left end (§12.3).
pub const RULER_H: f64 = 56.0;
pub const ROW_H: f64 = 22.0;
const SEG_H: f64 = 16.0;
/// A state lane's stretch: nearly the row, so its names have room.
const LANE_H: f64 = ROW_H - 2.0;
/// How far the background, header and lines reach, in px.
const FAR: f64 = 8000.0;
/// The ruler's labels, px.
const LABEL_PX: f64 = 13.0;
/// Ticks are about this far apart at the current zoom, in px.
const TICK_PX: f64 = 80.0;

/// What the timeline shows. Equal plans draw the same structure.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub clock: NodeId,
    pub objects: Vec<Object>,
    /// The ruler runs from 0 to here, seconds.
    pub end: f64,
    /// Seconds between ticks.
    pub tick: f64,
    pub errors: BTreeSet<NodeId>,
    /// Drawn in the light theme's colours (the shell's appearance).
    pub light: bool,
    /// Inside one transition of a component (machines.md §6, the state
    /// editor), or `None` for the document's clock.
    pub inside: Option<Inside>,
    /// The composition whose clips it lists (`Store::timeline_focus`).
    pub focus: Option<NodeId>,
    /// What happens at the words of a text: each cue, when it begins and its name.
    pub cues: Vec<(crate::time::Cue, String)>,
}

/// The `end` of a plan skipped while hidden: no real plan has it, so the
/// next one differs and is drawn.
const STALE: f64 = -1.0;

impl Plan {
    /// Skipped while hidden, since when the document may have changed.
    pub fn is_stale(&self) -> bool {
        self.end == STALE
    }
}

/// A transition seen from inside (machines.md §6): the same timeline at a
/// second level. Its rows are the component's parts and their properties,
/// its bars the properties' slices of the transition, its ruler the
/// transition's own time, and its playhead how far into it the main shows
/// (`axis.cursor`).
#[derive(Clone, Debug, PartialEq)]
pub struct Inside {
    pub def: NodeId,
    pub machine: NodeId,
    pub from: String,
    pub to: String,
    /// The transition the pair uses, and whether it is the pair's own (a
    /// pair on the default timing shows it, but its bars do not move).
    pub transition: Option<NodeId>,
    pub own: bool,
    /// Its length, seconds.
    pub secs: f64,
    /// The parts shown open (a row per property); the rest show one row.
    pub open: BTreeSet<NodeId>,
    /// The slices selected (their bars are outlined).
    pub picked: BTreeSet<NodeId>,
    /// Per part, the slice that starts first: its bar's start is the part
    /// bar's, so dragging the part bar moves all of the part's slices.
    pub earliest: BTreeMap<NodeId, NodeId>,
    /// Each slice's easing as it plays (its own, or the transition's), for
    /// the curve drawn in its bar.
    pub curves: BTreeMap<NodeId, String>,
}

/// Inside a transition the editor's header sits over the view's top: the
/// pieces start below it, document px (the DOM reads these from
/// `timeline_rows`).
pub const INSIDE_TOP: f64 = 32.0;
pub const INSIDE_INSET: f64 = 0.0;
/// Inside, the ruler is a strip: its transport is in the editor's header.
pub const INSIDE_RULER_H: f64 = 26.0;

impl Plan {
    /// Where the ruler starts, from the composition's top.
    pub fn top(&self) -> f64 {
        if self.inside.is_some() { INSIDE_TOP } else { 0.0 }
    }
    /// Where the label column starts, from the composition's left.
    pub fn inset(&self) -> f64 {
        if self.inside.is_some() { INSIDE_INSET } else { 0.0 }
    }
    pub fn ruler_h(&self) -> f64 {
        if self.inside.is_some() { INSIDE_RULER_H } else { RULER_H }
    }
}

/// A row inside a transition: one channel of the component, and its slice
/// (the tween that gives it its own timing, or none: it follows the
/// transition's curve over all of it).
#[derive(Clone, Debug, PartialEq)]
pub struct SliceRow {
    pub channel: String,
    pub tween: Option<NodeId>,
}

/// One animated node: a row naming it, then a row per property.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub target: NodeId,
    pub label: String,
    pub props: Vec<Prop>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub prop: String,
    pub segments: Vec<Segment>,
    /// A component's state port (machines.md §6): drawn as a lane of named
    /// stretches. `rest`: the state it holds where nothing keys it, with its
    /// index among the machine's states.
    pub lane: bool,
    pub rest: Option<(String, usize)>,
    /// What the row says, when not the leaf's own name (inside a
    /// transition: the property, `X`, `Opacity`).
    pub label: Option<String>,
    /// Inside a transition: the channel and its slice.
    pub slice: Option<SliceRow>,
}

/// A clip on one of its targets, shifted by the relation's stagger offset,
/// with its keys in time order.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub clip: NodeId,
    /// The relation's offset, and where the clip's cue begins.
    pub offset: f64,
    pub label: String,
    pub keys: Vec<NodeId>,
    /// On a component's keyed state (machines.md §4.2): each key that
    /// changes it, with its transition's own length in seconds and name,
    /// drawn as a progress band after the key.
    pub bands: Vec<(NodeId, f64, String)>,
    /// On a keyed state: each key's state and its index among the
    /// machine's states (its lane colour).
    pub states: Vec<(NodeId, String, usize)>,
    /// The state it holds before its first key (its own argument).
    pub before: Option<(String, usize)>,
}

fn ty(n: &str) -> TypeId {
    TypeId::lookup(n).expect("registered type")
}

fn name_of(store: &StoreCore, id: NodeId) -> Option<String> {
    store.tree().get::<Name>(id).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn label_of(store: &StoreCore, id: NodeId) -> String {
    name_of(store, id).unwrap_or_else(|| format!("{} {id}", store.tree().live(id).map_or("node", |n| n.ty.name())))
}

fn number(store: &StoreCore, id: NodeId, facet: FacetKind, field: &str) -> Option<f64> {
    store.resolved(id, LeafPath::new(facet, field).ok()?)?.as_f64()
}

/// The session's timeline composition, if it has been built.
pub fn find(store: &StoreCore) -> Option<NodeId> {
    let doc = store.tree();
    doc.roots_named(TIMELINE).into_iter().find(|&r| r.is_session() && doc.live(r).is_some_and(|n| n.ty.name() == "composition"))
}

/// Tick spacing: the smallest of 1, 2, 5 × 10ⁿ s at least `TICK_PX` apart.
fn tick_for(pps: f64) -> f64 {
    let pps = if pps.is_finite() && pps > 0.0 { pps } else { 100.0 };
    let mut base = 0.01;
    loop {
        for m in [1.0, 2.0, 5.0] {
            let t: f64 = base * m;
            if t * pps >= TICK_PX || t >= 3600.0 {
                return t;
            }
        }
        base *= 10.0;
    }
}

/// What the timeline would show now. `comp` is the composition, whose axis
/// decides the tick spacing.
pub fn plan(store: &StoreCore, clock: NodeId, comp: Option<NodeId>) -> Plan {
    // A transition previewed in the state editor: the timeline is inside it.
    if let Some(pin) = store.pinned_state()
        && let Some((from, to, _)) = &pin.scrub
    {
        return inside_plan(store, clock, comp, pin, from, to);
    }
    let doc = store.tree();
    let mut objects: Vec<Object> = Vec::new();
    let mut end: f64 = 0.0;
    // The focused composition's clips and instances, from the owner index
    // (`EN-18`): never the whole document's.
    let (clips, entities) = store.timeline_items(page(store));
    let mut clips: Vec<NodeId> = clips.into_iter().filter(|c| !c.is_session() && !c.is_expanded() && doc.is_live(*c)).collect();
    let cues = page(store).and_then(|p| timeline_of(doc, p)).map(|t| crate::time::cues(doc, t, &Default::default())).unwrap_or_default();
    // Told by a text, the rows come in the order in which things begin to move.
    if !cues.is_empty() {
        clips.sort_by(|a, b| crate::time::start(doc, *a).total_cmp(&crate::time::start(doc, *b)));
    }
    for &clip in &clips {
        let prop = doc.get::<crate::facet::Clip>(clip).and_then(|c| c.prop.constant()).and_then(|v| v.as_str()).unwrap_or("").to_owned();
        let start = crate::time::start(doc, clip);
        let keys = crate::time::keys(doc, clip);
        let label = name_of(store, clip).unwrap_or_else(|| "clip".into());
        for r in doc.relations_from(clip).filter(|r| r.rel == RelKind::Animates && doc.is_live(r.to)) {
            let offset = r.data.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0);
            end = end.max(start + offset + crate::time::length(&keys));
            // A part's settings are its entity's, and how it is seen its picture's: one thing to who looks.
            let whole = |n: NodeId| crate::expand::use_entity(doc, n).unwrap_or(n);
            let i = match objects.iter().position(|o| whole(o.target) == whole(r.to)) {
                Some(i) => i,
                None => {
                    objects.push(Object { target: r.to, label: label_of(store, r.to), props: Vec::new() });
                    objects.len() - 1
                }
            };
            let o = &mut objects[i];
            let bands = state_bands(store, r.to, &prop, &keys);
            for (k, len, _) in &bands {
                let t = keys.iter().find(|x| x.id == *k).map_or(0.0, |x| x.t);
                end = end.max(start + offset + t + len);
            }
            let names = machine_states(store, r.to, &prop);
            let states = match &names {
                Some(n) => keys.iter().filter_map(|k| k.value.as_str().map(|v| (k.id, v.to_owned(), n.iter().position(|x| x == v).unwrap_or(0)))).collect(),
                None => Vec::new(),
            };
            let before = names.as_ref().and_then(|n| {
                let port = prop.strip_prefix("args.")?;
                let v = doc.leaf(r.to, LeafPath::new(FacetKind::Args, port).ok()?)?.constant()?.as_str()?.to_owned();
                let i = n.iter().position(|x| *x == v).unwrap_or(0);
                Some((v, i))
            });
            let offset = offset + start - crate::time::own_start(doc, clip);
            let segment = Segment { clip, offset, label: label.clone(), keys: keys.iter().map(|k| k.id).collect(), bands, states, before };
            match o.props.iter_mut().find(|p| p.prop == prop) {
                Some(p) => p.segments.push(segment),
                None => o.props.push(Prop { prop: prop.clone(), segments: vec![segment], lane: names.is_some(), rest: None, label: None, slice: None }),
            }
        }
    }
    // Every instance of a component with states gets a lane, keyed or not,
    // so what state each one is in reads off the timeline (machines.md §6).
    for e in entities.into_iter().filter(|&e| !e.is_session() && !e.is_expanded() && doc.is_live(e)) {
        let Some(def) = crate::expand::linked_definition(doc, e) else { continue };
        for (_, port) in crate::machine::machines(doc, def) {
            let prop = format!("args.{port}");
            if objects.iter().any(|o| o.target == e && o.props.iter().any(|p| p.prop == prop)) {
                continue;
            }
            let Ok(path) = LeafPath::new(FacetKind::Args, &port) else { continue };
            let Some(state) = store.resolved(e, path).and_then(|v| v.as_str().map(str::to_owned)) else { continue };
            let names = machine_states(store, e, &prop).unwrap_or_default();
            let index = names.iter().position(|n| *n == state).unwrap_or(0);
            let i = match objects.iter().position(|o| o.target == e) {
                Some(i) => i,
                None => {
                    objects.push(Object { target: e, label: label_of(store, e), props: Vec::new() });
                    objects.len() - 1
                }
            };
            objects[i].props.push(Prop { prop, segments: Vec::new(), lane: true, rest: Some((state, index)), label: None, slice: None });
        }
    }
    let pps = comp.and_then(|c| number(store, c, FacetKind::Axis, "pps")).unwrap_or(100.0);
    let t0 = comp.and_then(|c| number(store, c, FacetKind::Axis, "t0")).unwrap_or(0.0);
    let errors = store.time_errors().keys().copied().filter(|c| clips.contains(c)).collect();
    // The ruler's extent grows in 5 s steps, past the last clip's end and
    // a wide panel's worth past the left edge, so most retimes and pans
    // leave the structure alone.
    let seen = t0 + 2400.0 / pps.max(1.0);
    let end = ((end.max(seen) / 5.0).ceil() * 5.0 + 5.0).max(10.0);
    Plan { clock, objects, end, tick: tick_for(pps), errors, light: false, inside: None, focus: page(store), cues: cues.into_iter().map(|c| (label_of(store, c.id), c)).map(|(l, c)| (c, l)).collect() }
}

/// A property's name in a row: `X`, `Opacity`, `Fill`.
pub fn property_label(path: LeafPath) -> String {
    let known = match (path.facet.name(), path.field) {
        ("transform2d", "x") => "X",
        ("transform2d", "y") => "Y",
        ("transform2d", "rot") => "Rotation",
        ("transform2d", "sx") => "Scale X",
        ("transform2d", "sy") => "Scale Y",
        ("size", "w") => "Width",
        ("size", "h") => "Height",
        ("ellipse", "rx") => "Radius X",
        ("ellipse", "ry") => "Radius Y",
        ("appearance", "opacity") => "Opacity",
        ("fill", "color") => "Fill",
        ("stroke", "color") => "Stroke",
        ("stroke", "width") => "Stroke width",
        ("text", "content") => "Text",
        ("font", "size") => "Font size",
        ("trim", "start") => "Trim start",
        ("trim", "end") => "Trim end",
        _ => "",
    };
    if known.is_empty() { format!("{} {}", path.facet.name(), path.field.replace('_', " ")) } else { known.to_owned() }
}

/// What the timeline shows inside the transition a pinned state previews
/// (machines.md §6): a row per part of the component that reads a channel,
/// a row per such property under it, each with its slice.
fn inside_plan(store: &StoreCore, clock: NodeId, comp: Option<NodeId>, pin: &crate::machine::Pinned, from: &str, to: &str) -> Plan {
    use crate::machine;
    let doc = store.tree();
    let read = |l: Leaf| store.resolved(l.node, l.path);
    let p = machine::plan(doc, &read, pin.def, pin.machine, from, to);
    let own = machine::own_transition(doc, &read, pin.def, pin.machine, from, to).is_some();
    let secs = p.as_ref().map_or(0.0, |p| p.ms / 1000.0);
    let tweens: BTreeMap<String, NodeId> = p
        .as_ref()
        .map(|p| doc.children(p.transition).iter().copied().filter(|&w| doc.live(w).is_some_and(|n| n.ty.name() == "tween")).filter_map(|w| Some((doc.get::<crate::facet::Tween>(w)?.channel.constant()?.as_str()?.to_owned(), w))).collect())
        .unwrap_or_default();
    // The parts as the main shows them, so a row names what the canvas
    // selects and hovers.
    let main = crate::expand::main_of(doc, pin.def);
    let readers = machine::readers(doc, pin.def);
    let mut objects: Vec<Object> = Vec::new();
    for (c, name, _) in machine::channels(doc, pin.def) {
        let (part, label) = match readers.get(&c).and_then(|v| v.first()) {
            Some(&(part, path)) => (main.and_then(|m| NodeId::expanded(m, part)).unwrap_or(part), property_label(path)),
            None => (pin.def, name.clone()),
        };
        let i = match objects.iter().position(|o| o.target == part) {
            Some(i) => i,
            None => {
                let label = if part == pin.def { "Not drawn".to_owned() } else { readers.get(&c).and_then(|v| v.first()).map_or_else(|| label_of(store, part), |&(p, _)| label_of(store, p)) };
                objects.push(Object { target: part, label, props: Vec::new() });
                objects.len() - 1
            }
        };
        objects[i].props.push(Prop { prop: name.clone(), segments: Vec::new(), lane: false, rest: None, label: Some(label), slice: Some(SliceRow { channel: name.clone(), tween: tweens.get(&name).copied() }) });
    }
    let pps = comp.and_then(|c| number(store, c, FacetKind::Axis, "pps")).unwrap_or(100.0);
    let leaf_num = |w: NodeId, f: &str| store.resolved(w, LeafPath::new(FacetKind::Tween, f).expect("tween field")).and_then(|v| v.as_f64());
    let mut earliest = BTreeMap::new();
    for o in &objects {
        let ws: Vec<NodeId> = o.props.iter().filter_map(|p| p.slice.as_ref()?.tween).collect();
        if ws.len() == o.props.len()
            && let Some(&w) = ws.iter().min_by(|a, b| leaf_num(**a, "start").unwrap_or(0.0).total_cmp(&leaf_num(**b, "start").unwrap_or(0.0)))
        {
            earliest.insert(o.target, w);
        }
    }
    let whole = p.as_ref().and_then(|p| store.resolved(p.transition, LeafPath::new(FacetKind::Transition, "ease").expect("field"))).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| "easy_ease".into());
    let curves = tweens.values().map(|&w| (w, store.resolved(w, LeafPath::new(FacetKind::Tween, "ease").expect("field")).and_then(|v| v.as_str().map(str::to_owned)).filter(|e| !e.trim().is_empty()).unwrap_or_else(|| whole.clone()))).collect();
    let picked = store.selection().into_iter().flat_map(|(n, _)| projected_tweens(doc, n)).filter(|w| tweens.values().any(|x| x == w)).collect();
    let inside = Inside { def: pin.def, machine: pin.machine, from: from.to_owned(), to: to.to_owned(), transition: p.as_ref().map(|p| p.transition), own, secs, open: store.inside_open().clone(), picked, earliest, curves };
    Plan { clock, objects, end: secs, tick: tick_for(pps), errors: BTreeSet::new(), light: false, inside: Some(inside), focus: page(store), cues: Vec::new() }
}

/// Where `page`'s animation ends, seconds: each of its clips' last key, or
/// a keyed state's transition after it, whichever is later (a state keyed
/// late runs on past its key, machines.md §4.2); the pages it shows through
/// embeds' too, since they play in step with it (`EN-20`).
pub fn clips_end(store: &StoreCore, page: NodeId) -> f64 {
    let doc = store.tree();
    let mut end: f64 = 0.0;
    let clips: Vec<NodeId> = store.pages_shown_from(page).into_iter().flat_map(|p| store.clips_on(p)).collect();
    for clip in clips.into_iter().filter(|c| !c.is_session() && !c.is_expanded() && doc.is_live(*c)) {
        let prop = doc.get::<crate::facet::Clip>(clip).and_then(|c| c.prop.constant()).and_then(|v| v.as_str()).unwrap_or("").to_owned();
        let start = crate::time::start(doc, clip);
        let keys = crate::time::keys(doc, clip);
        for r in doc.relations_from(clip).filter(|r| r.rel == RelKind::Animates && doc.is_live(r.to)) {
            let offset = r.data.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0);
            end = end.max(start + offset + crate::time::length(&keys));
            for (k, len, _) in state_bands(store, r.to, &prop, &keys) {
                let t = keys.iter().find(|x| x.id == k).map_or(0.0, |x| x.t);
                let span = doc.get::<crate::facet::Key>(k).and_then(|f| f.span.constant()).and_then(|v| v.as_f64()).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(len);
                end = end.max(start + offset + t + span);
            }
        }
    }
    end
}

/// The states of the machine an instance's `prop` (`args.<port>`) is the
/// state of, in order; `None` when it is not a state port.
fn machine_states(store: &StoreCore, target: NodeId, prop: &str) -> Option<Vec<String>> {
    let doc = store.tree();
    let port = prop.strip_prefix("args.")?;
    let def = crate::expand::linked_definition(doc, target)?;
    let (m, _) = crate::machine::machines(doc, def).into_iter().find(|(_, p)| p == port)?;
    Some(crate::machine::state_names(doc, m))
}

/// The transitions a keyed state's keys select: (key, the transition's own
/// length in seconds, its name), for each key that changes the state.
fn state_bands(store: &StoreCore, target: NodeId, prop: &str, keys: &[crate::time::KeyAt]) -> Vec<(NodeId, f64, String)> {
    let doc = store.tree();
    let Some(port) = prop.strip_prefix("args.") else { return Vec::new() };
    let Some(def) = crate::expand::linked_definition(doc, target) else { return Vec::new() };
    let Some((m, _)) = crate::machine::machines(doc, def).into_iter().find(|(_, p)| p == port) else { return Vec::new() };
    let mc = crate::machine::copy_of(doc, Some(target), m);
    let read = |l: Leaf| store.resolved(l.node, l.path);
    let word = |v: &Value| v.as_str().map(str::to_owned);
    let authored = doc.leaf(target, LeafPath::new(FacetKind::Args, port).ok().expect("an argument path")).and_then(|s| s.constant()).and_then(word);
    let mut out = Vec::new();
    for (i, k) in keys.iter().enumerate() {
        let (Some(to), from) = (word(&k.value), if i > 0 { word(&keys[i - 1].value) } else { authored.clone() }) else { continue };
        let Some(from) = from.filter(|f| *f != to) else { continue };
        if let Some(p) = crate::machine::plan(doc, &read, def, mc, &from, &to).filter(|p| p.ms > 0.0) {
            out.push((k.id, p.ms / 1000.0, name_of(store, p.transition).unwrap_or_else(|| format!("{from} → {to}"))));
        }
    }
    out
}

/// One row of the timeline, for its two halves (§12.3): the canvas draws
/// its bars and keys at `y`, the DOM column its name and controls.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// `object` or `property`.
    pub kind: &'static str,
    pub label: String,
    pub y: f64,
    pub target: NodeId,
    /// A property row's leaf path and its first clip.
    pub prop: Option<String>,
    pub clip: Option<NodeId>,
    pub error: bool,
    /// A component's state lane.
    pub lane: bool,
}

/// The rows, top to bottom, in document px from the composition's top.
pub fn rows(plan: &Plan) -> Vec<Row> {
    let mut out = Vec::new();
    let mut y = plan.top() + plan.ruler_h() + 4.0;
    for o in &plan.objects {
        let error = o.props.iter().flat_map(|p| &p.segments).any(|s| plan.errors.contains(&s.clip));
        out.push(Row { kind: "object", label: o.label.clone(), y, target: o.target, prop: None, clip: None, error, lane: false });
        y += ROW_H;
        // Inside a transition a part shows its properties when open.
        if plan.inside.as_ref().is_some_and(|i| !i.open.contains(&o.target)) {
            continue;
        }
        for p in &o.props {
            let short = p.label.clone().unwrap_or_else(|| p.prop.rsplit('.').next().unwrap_or(&p.prop).to_owned());
            let error = p.segments.iter().any(|s| plan.errors.contains(&s.clip));
            out.push(Row { kind: "property", label: short, y, target: o.target, prop: Some(p.prop.clone()), clip: p.segments.first().map(|s| s.clip), error, lane: p.lane });
            y += ROW_H;
        }
    }
    out
}

/// The tweens a piece inside a transition stands for: a slice's bar or
/// diamond its own, a part's bar all of the part's (the leaves it moves).
pub fn projected_tweens(doc: Tree<'_>, piece: NodeId) -> Vec<NodeId> {
    let is_tween = |n: NodeId| doc.live(n).is_some_and(|x| x.ty.name() == "tween");
    let mut out: Vec<NodeId> = Vec::new();
    for r in doc.relations_from(piece).filter(|r| r.rel == RelKind::Projects) {
        if is_tween(r.to) && !out.contains(&r.to) {
            out.push(r.to);
        }
        if let Some(with) = r.data.get("with").and_then(|v| v.as_str()) {
            for w in with.split_whitespace().filter_map(|l| l.split_once('.')).filter_map(|(id, _)| id.parse::<NodeId>().ok()) {
                if is_tween(w) && !out.contains(&w) {
                    out.push(w);
                }
            }
        }
    }
    out
}

/// The generated pieces by their key (`slice <part> <channel>`, …).
pub fn pieces(store: &StoreCore, comp: NodeId) -> BTreeMap<String, NodeId> {
    let doc = store.tree();
    let mut out = BTreeMap::new();
    let mut stack = doc.children(comp).to_vec();
    while let Some(k) = stack.pop() {
        if let Some(key) = name_of(store, k) {
            out.insert(key, k);
        }
        stack.extend(doc.children(k).iter().copied());
    }
    out
}

/// `min` or `max` of several expressions, nested two at a time.
fn fold(f: &str, items: &[String]) -> String {
    match items {
        [] => "0".into(),
        [one] => one.clone(),
        [first, rest @ ..] => format!("{f}({first}, {})", fold(f, rest)),
    }
}

/// One node the timeline should have.
struct Want {
    key: String,
    ty: TypeId,
    facets: Vec<Facet>,
    /// A `projects` relation to what it stands for.
    projects: Option<NodeId>,
    /// The relation's `with`: a second leaf of the subject a drag moves
    /// by as much (`handle::rigid`; a slice's bar).
    with: Option<String>,
    /// The role group it is in (a key), or the composition.
    parent: Option<String>,
}

/// The role groups, bottom to top, and the built-in context each names
/// (std_contexts.xml): what their children afford is that data.
const GROUPS: [(&str, &str); 7] = [
    ("backdrop", "std:timeline-static"),
    ("tracks", "std:timeline-tracks"),
    ("keys", "std:timeline-keys"),
    ("cues", "std:timeline-overlay"),
    ("headers", "std:timeline-static"),
    ("ruler", "std:timeline-ruler"),
    ("overlay", "std:timeline-overlay"),
];

fn bound(e: &str) -> Slot {
    Slot::bound(Expr::parse(e).unwrap_or_else(|err| panic!("timeline binding {e:?}: {err}")))
}

fn lit(v: f64) -> String {
    if v < 0.0 { format!("(0 - {})", -v) } else { format!("{v}") }
}

fn named(key: &str) -> Facet {
    let mut n = Name::default();
    n.text = Slot::Const(Value::Str(key.into()));
    n.wrap()
}

fn paint(c: [f32; 4]) -> Facet {
    let mut f = Fill::default();
    f.color = Slot::Const(Value::Color(c));
    f.wrap()
}

/// A position bound to `x` and `y` expressions.
fn place(x: &str, y: &str) -> Facet {
    let mut t = Transform2d::default();
    t.x = bound(x);
    t.y = bound(y);
    t.wrap()
}

fn sized(w: &str, h: &str) -> Facet {
    let mut s = Size::default();
    s.w = bound(w);
    s.h = bound(h);
    s.wrap()
}

/// The playhead's head, Figma's: `w` wide, its top corners rounded by `r`,
/// straight sides `side` tall, then a point `tip` below them, centred.
fn head_shape(w: f64, side: f64, tip: f64, r: f64) -> Facet {
    let k = r * 0.448; // a quarter circle's control points, from its corner
    let (m, b) = (w / 2.0, side + tip);
    let mut shape = crate::facet::PathShape::default();
    let d = format!("M 0,{r} C 0,{k} {k},0 {r},0 L {a},0 C {c},0 {w},{k} {w},{r} L {w},{side} L {m},{b} L 0,{side} Z", a = w - r, c = w - k);
    let g = crate::geometry::Geometry::from_svg_path(&d).expect("the playhead's head");
    shape.d = Slot::Const(Value::Geometry(std::sync::Arc::new(g)));
    shape.wrap()
}

fn rounded(r: f64) -> Facet {
    let mut c = Corners::default();
    for s in [&mut c.tl, &mut c.tr, &mut c.br, &mut c.bl] {
        *s = Slot::Const(Value::Number(r));
    }
    c.wrap()
}

fn words(content: &str, size: f64, weight: f64) -> [Facet; 2] {
    let mut t = Text::default();
    t.content = Slot::Const(Value::Str(content.into()));
    let mut f = Font::default();
    f.size = Slot::Const(Value::Number(size));
    f.weight = Slot::Const(Value::Number(weight));
    [t.wrap(), f.wrap()]
}

const ERROR: [f32; 4] = [0.9, 0.3, 0.3, 1.0];
/// The playhead's orange (#ff9933), its grip's and its transition bands':
/// not the record colour (`--record`), which marks auto-keyframe.
const PLAYHEAD: [f32; 4] = [1.0, 0.6, 0.2, 1.0];
/// The loop's span on the ruler: the playhead's orange, faint.
const LOOP: [f32; 4] = [PLAYHEAD[0], PLAYHEAD[1], PLAYHEAD[2], 0.22];
/// A state lane's stretches, by the state's index: muted hues that read in
/// both themes under light or dark labels.
const LANE: [[f32; 4]; 6] = [
    [0.36, 0.52, 0.80, 0.75],
    [0.30, 0.66, 0.54, 0.75],
    [0.72, 0.50, 0.82, 0.75],
    [0.84, 0.60, 0.30, 0.75],
    [0.80, 0.42, 0.52, 0.75],
    [0.50, 0.58, 0.40, 0.75],
];

/// The timeline's colours for one theme, in sRGB: each is a shell token
/// (src-ui/app.css), so the canvas is one surface with the app and with
/// the DOM column (TimelinePanel.svelte), which uses the tokens themselves.
/// Change them together.
struct Palette {
    /// The rows: `--bg`.
    bg: [f32; 4],
    /// Under the label column, and the ruler: `--bg-timeline`.
    header: [f32; 4],
    ruler: [f32; 4],
    /// The grid's lines: `--border`.
    grid: [f32; 4],
    /// Major ticks: `--fg-faint`; minor ones: `--border-strong`.
    tick: [f32; 4],
    dim: [f32; 4],
    /// The ruler's labels: `--fg-muted`.
    label: [f32; 4],
    summary: [f32; 4],
    key: [f32; 4],
    key_edge: [f32; 4],
    /// A clip's bar: `--accent`.
    segment: [f32; 4],
}
const fn hex(c: u32) -> [f32; 4] {
    [((c >> 16) & 0xff) as f32 / 255.0, ((c >> 8) & 0xff) as f32 / 255.0, (c & 0xff) as f32 / 255.0, 1.0]
}
const DARK: Palette = Palette {
    bg: hex(0x121314),
    header: hex(0x1c1d1f),
    ruler: hex(0x1c1d1f),
    grid: hex(0x2b2b2b),
    tick: hex(0x6e7681),
    dim: hex(0x3c3c3c),
    label: hex(0x9d9d9d),
    summary: [0.45, 0.47, 0.52, 0.55],
    key: hex(0xcccccc),
    key_edge: hex(0x121314),
    segment: hex(0x0078d4),
};
const LIGHT: Palette = Palette {
    bg: hex(0xffffff),
    header: hex(0xfafafa),
    ruler: hex(0xfafafa),
    grid: hex(0xe5e5e5),
    tick: hex(0x8b8b8b),
    dim: hex(0xcecece),
    label: hex(0x616161),
    summary: [0.0, 0.373, 0.722, 0.28],
    key: hex(0xffffff),
    key_edge: hex(0x3b3b3b),
    segment: hex(0x005fb8),
};
/// A key's diamond: a square this wide, turned 45°.
const KEY_PX: f64 = 10.0;

/// Every node the plan draws: the role groups, bottom to top, each with its
/// pieces in drawing order.
fn wants(plan: &Plan, comp: NodeId) -> Vec<Want> {
    if let Some(inside) = &plan.inside {
        return inside_wants(plan, comp, inside);
    }
    let ax = |f: &str| format!("{comp}.axis.{f}");
    let (lw, t0, pps, y0) = (ax("label_w"), ax("t0"), ax("pps"), ax("y0"));
    // A row's y, `v` px from the top, scrolled by the axis's `y0`: the rows
    // scroll under the ruler, which stays.
    let ry = |v: f64| format!("{} - {y0}", lit(v));
    // Where time `e` (an expression) is, in px.
    let at = |e: &str| format!("{lw} + ({e} - {t0}) * {pps}");
    // The static pieces reach well past any panel, so the view reads as
    // one surface however it is sized or scrolled.
    let h = lit(FAR);
    let clock = plan.clock;
    let pal = if plan.light { &LIGHT } else { &DARK };
    let mut by: BTreeMap<&'static str, Vec<Want>> = BTreeMap::new();
    let mut push = |group: &'static str, key: String, ty_name: &str, facets: Vec<Facet>, projects: Option<NodeId>| {
        let mut facets = facets;
        facets.push(named(&key));
        by.entry(group).or_default().push(Want { key, ty: ty(ty_name), facets, projects, with: None, parent: Some(group.to_owned()) });
    };
    let width = at(&lit(plan.end));

    // Backdrop and grid.
    push("backdrop", "background".into(), "rect", vec![place("0", "0"), sized(&lit(FAR), &h), paint(pal.bg)], None);
    let ticks = (plan.end / plan.tick).round() as usize;
    for k in 0..=ticks {
        let x = at(&lit(k as f64 * plan.tick));
        push("backdrop", format!("grid {k}"), "rect", vec![place(&x, &lit(RULER_H)), sized("1", &lit(FAR - RULER_H)), paint(pal.grid)], None);
    }

    // The ruler: a track laying the clock's time along it (std:timeline-
    // ruler), so a press anywhere on it moves the playhead there.
    push("ruler", "ruler bar".into(), "rect", vec![place(&lw, "0"), sized(&format!("({}) - {lw}", width), &lit(RULER_H)), paint(pal.ruler)], None);
    push("ruler", "loop".into(), "rect", vec![place(&at(&format!("{clock}.clock.loop_in")), "0"), sized(&format!("max({clock}.clock.loop_out - {clock}.clock.loop_in, 0) * {pps}"), &lit(RULER_H)), paint(LOOP)], None);
    const MINOR: usize = 5;
    for k in 0..=ticks * MINOR {
        let t = k as f64 * plan.tick / MINOR as f64;
        let x = at(&lit(t));
        let major = k % MINOR == 0;
        let len = if major { 14.0 } else { 6.0 };
        push("ruler", format!("tick {k}"), "rect", vec![place(&x, &lit(RULER_H - len)), sized("1", &lit(len)), paint(if major { pal.tick } else { pal.dim })], None);
        if major {
            let text = if plan.tick < 1.0 { format!("{t:.1}s") } else { format!("{t}s") };
            let mut f = vec![place(&format!("{x} + 4"), "8")];
            f.extend(words(&text, LABEL_PX, 500.0));
            f.push(paint(pal.label));
            push("ruler", format!("tick label {}", k / MINOR), "text", f, None);
        }
    }
    let head = at(&format!("{clock}.clock.t"));
    // The playhead's head, low on the ruler under the labels.
    push("ruler", "playhead grip".into(), "path", vec![place(&format!("{head} - 6"), &lit(RULER_H - 21.0)), head_shape(12.0, 14.0, 6.0, 3.0), paint(PLAYHEAD)], None);

    // Rows (their names and controls are the DOM column's, §12.3): per
    // object a summary of its keys, per property a thin line per clip and a
    // diamond per key.
    let rows = rows(plan);
    let mut ri = rows.iter();
    // What a text tells is short and there to be pulled: its bars are as thick as a finger on a key.
    let bar = if plan.cues.is_empty() { 2.0 } else { 10.0 };
    let key_x = |s: &Segment, k: NodeId| format!("{}.timing.start + {} + {k}.key.t", s.clip, lit(s.offset));
    for o in &plan.objects {
        let row = ri.next().expect("an object row");
        // A state lane says everything its keys do, so it has no summary.
        let all: Vec<String> = o.props.iter().filter(|p| !p.lane).flat_map(|p| &p.segments).flat_map(|s| s.keys.iter().map(move |&k| key_x(s, k))).collect();
        if !all.is_empty() && plan.cues.is_empty() {
            let (lo, hi) = (fold("min", &all), fold("max", &all));
            push("backdrop", format!("summary {}", o.target), "rect", vec![place(&at(&lo), &ry(row.y + 5.0)), sized(&format!("max(({hi}) - ({lo}), 0) * {pps}"), &lit(ROW_H - 10.0)), rounded(3.0), paint(pal.summary)], None);
        }
        for p in &o.props {
            let row = ri.next().expect("a property row");
            // A state lane (machines.md §6): a stretch per state, named,
            // from its key to the next, under the bar (which stays, clear,
            // for dragging the clip). An unkeyed one holds all along.
            // A keyed stretch stands for its key (in the tracks: a click
            // selects that occurrence, a drag moves it, a double-click opens
            // the state); one before the first key, or an unkeyed lane's, is
            // static.
            // A stretch is opaque (its hue over the rows' colour), so it
            // covers a label that ran past the piece before it.
            let over = |index: usize, a: f32| {
                let c = LANE[index % LANE.len()];
                [pal.bg[0] + (c[0] - pal.bg[0]) * a, pal.bg[1] + (c[1] - pal.bg[1]) * a, pal.bg[2] + (c[2] - pal.bg[2]) * a, 1.0]
            };
            let ink = if plan.light { [0.12, 0.12, 0.14, 0.92] } else { [1.0, 1.0, 1.0, 0.92] };
            let stretch = |push: &mut dyn FnMut(&'static str, String, &str, Vec<Facet>, Option<NodeId>), key: String, from: String, to: String, name: &str, index: usize, faint: bool, of: Option<NodeId>| {
                let group = if of.is_some() { "tracks" } else { "backdrop" };
                push(group, format!("lane {key}"), "rect", vec![place(&at(&from), &ry(row.y + 1.0)), sized(&format!("max(({to}) - ({from}), 0) * {pps}"), &lit(LANE_H)), rounded(4.0), paint(over(index, if faint { 0.4 } else { 0.75 }))], of);
                // A name that does not fit its stretch is left out.
                let need = name.chars().count() as f64 * 6.6 + 16.0;
                let fits = format!("((({to}) - ({from})) * {pps} >= {} ? 0 : {})", lit(need), lit(FAR * 2.0));
                // A keyed stretch starts at its key's diamond: the name clears it.
                let lead = if of.is_some() { 12.0 } else { 8.0 };
                let mut f = vec![place(&format!("{} + {lead} - {fits}", at(&from)), &ry(row.y + 4.5))];
                f.extend(words(name, 11.0, 600.0));
                f.push(paint(ink));
                push(group, format!("lane label {key}"), "text", f, None);
            };
            if let Some((state, index)) = &p.rest {
                stretch(&mut push, format!("{} {}", o.target, p.prop), "0".into(), lit(plan.end), state, *index, true, None);
            }
            for s in &p.segments {
                if let (Some((name, index)), Some((first, ..))) = (&s.before, s.states.first()) {
                    stretch(&mut push, format!("before {} {}", s.clip, o.target), "0".into(), key_x(s, *first), name, *index, true, None);
                }
                for (i, (k, name, index)) in s.states.iter().enumerate() {
                    let next = s.states.get(i + 1).map(|(n, ..)| key_x(s, *n));
                    let to = next.clone().unwrap_or_else(|| lit(plan.end));
                    let from = key_x(s, *k);
                    // A key that changes the state has two pieces: the
                    // transition (its hue, pale, rising to full over the
                    // transition's length, or the key's own span; named
                    // for the transition) and then the hold (the hue,
                    // named for the state). A key that comes before the
                    // transition ends cuts it short.
                    let hold = match s.bands.iter().find(|(b, ..)| b == k) {
                        Some((_, len, t)) => {
                            let own = format!("(isnan({k}.key.span) || {k}.key.span <= 0 ? {} : {k}.key.span)", lit(*len));
                            let secs = match &next {
                                Some(n) => format!("max(min({own}, ({n}) - ({from})), 0)"),
                                None => own,
                            };
                            let w = format!("({secs}) * {pps}");
                            push("tracks", format!("band {k} {}", o.target), "rect", vec![place(&at(&from), &ry(row.y + 1.0)), sized(&w, &lit(LANE_H)), rounded(4.0), paint(over(*index, 0.3))], Some(*k));
                            let h = LANE_H;
                            let mut shape = crate::facet::PathShape::default();
                            shape.d = Slot::bound(Expr::parse(&format!("'M 0,{h} L ' + str({w}) + ',0 L ' + str({w}) + ',{h} Z'")).expect("a band's path"));
                            let mut fill = Fill::default();
                            fill.color = Slot::Const(Value::Color(over(*index, 0.75)));
                            push("tracks", format!("band ramp {k} {}", o.target), "path", vec![place(&at(&from), &ry(row.y + 1.0)), shape.wrap(), fill.wrap()], Some(*k));
                            let said = format!("{t} · {} s", (len * 100.0).round() / 100.0);
                            let need = said.chars().count() as f64 * 6.2 + 18.0;
                            let mut f = vec![place(&format!("{} + 12 - ({w} >= {} ? 0 : {})", at(&from), lit(need), lit(FAR * 2.0)), &ry(row.y + 4.5))];
                            f.extend(words(&said, 11.0, 500.0));
                            f.push(paint(ink));
                            push("tracks", format!("band label {k} {}", o.target), "text", f, None);
                            // Where the transition ends and the hold begins.
                            push("tracks", format!("band end {k} {}", o.target), "rect", vec![place(&format!("{} + {w} - 1", at(&from)), &ry(row.y + 1.0)), sized("1", &lit(LANE_H)), paint([ink[0], ink[1], ink[2], 0.45])], None);
                            format!("{from} + {secs}")
                        }
                        None => from,
                    };
                    stretch(&mut push, format!("{k} {}", o.target), hold, to, name, *index, false, Some(*k));
                }
            }
            for s in &p.segments {
                let mut colour = if plan.errors.contains(&s.clip) { ERROR } else { pal.segment };
                if !s.states.is_empty() && !plan.errors.contains(&s.clip) {
                    colour = [colour[0], colour[1], colour[2], 0.0];
                }
                let times: Vec<String> = s.keys.iter().map(|&k| format!("{k}.key.t")).collect();
                let (lo, hi) = (fold("min", &times), fold("max", &times));
                // The clip's thin timing line: from its first key to its last. A drag
                // retimes the clip (it projects the clip, so its start is
                // the leaf the drag moves); Delete deletes the clip.
                let x = at(&format!("{}.timing.start + {} + {lo}", s.clip, lit(s.offset)));
                // A state lane's stretches stand in for its bar.
                if s.states.is_empty() || plan.errors.contains(&s.clip) {
                    push("tracks", format!("bar {} {}", s.clip, o.target), "rect", vec![place(&x, &ry(row.y + (ROW_H - bar) / 2.0)), sized(&format!("max(({hi}) - ({lo}), 0) * {pps}"), &lit(bar)), rounded(bar / 4.0), paint(colour)], Some(s.clip));
                }
                // A diamond per key: a drag moves the key in time (it
                // projects the key), Delete deletes it.
                let side = KEY_PX / std::f64::consts::SQRT_2;
                for (i, &k) in s.keys.iter().enumerate() {
                    let mut t = Transform2d::default();
                    t.x = bound(&at(&key_x(s, k)));
                    t.y = bound(&ry(row.y + (ROW_H - KEY_PX * std::f64::consts::SQRT_2) / 2.0));
                    t.rot = bound(&lit(std::f64::consts::FRAC_PI_4));
                    let mut st = Stroke::default();
                    st.color = Slot::Const(Value::Color(pal.key_edge));
                    st.width = Slot::Const(Value::Number(1.0));
                    let mut facets = vec![t.wrap(), sized(&lit(side * std::f64::consts::SQRT_2), &lit(side * std::f64::consts::SQRT_2)), paint(pal.key), st.wrap()];
                    // The first and last keys are where the clip starts and
                    // ends: moving them trims it, and the cursor says so
                    // (Figma's trim cursors, §12.5).
                    let end = if s.keys.len() < 2 { None } else if i == 0 { Some("trim-start") } else if i + 1 == s.keys.len() { Some("trim-end") } else { None };
                    if let Some(cursor) = end {
                        let mut a = crate::facet::Affords::default();
                        a.style = Slot::Const(Value::Str(format!("cursor: {cursor}")));
                        facets.push(a.wrap());
                    }
                    push("keys", format!("key {k} {}", o.target), "rect", facets, Some(k));
                }
            }
        }
    }
    // A line where each cue begins, over the bars, and its name on the ruler where there is room for it before the next.
    for (i, (cue, name)) in plan.cues.iter().enumerate() {
        let x = at(&lit(cue.start));
        push("cues", format!("cue {}", cue.id), "rect", vec![place(&x, &lit(RULER_H)), sized("1", &h), paint(pal.tick)], None);
        let room = plan.cues.get(i + 1).map_or(FAR, |(n, _)| n.start - cue.start);
        let need = name.chars().count() as f64 * 6.2 + 10.0;
        let mut f = vec![place(&format!("{x} + 3 - ({} * {pps} >= {} ? 0 : {})", lit(room), lit(need), lit(FAR * 2.0)), &lit(RULER_H - 30.0))];
        f.extend(words(name, 11.0, 600.0));
        f.push(paint(pal.label));
        push("ruler", format!("cue name {}", cue.id), "text", f, None);
    }
    push("headers", "header".into(), "rect", vec![place("0", "0"), sized(&lw, &h), paint(pal.header)], None);
    // The playhead's line, over everything and transparent to the pointer.
    push("overlay", "playhead".into(), "rect", vec![place(&format!("{head} - 1"), "0"), sized("2", &h), paint(PLAYHEAD)], None);

    let mut out = Vec::new();
    for (group, context) in GROUPS {
        let mut c = ContextOf::default();
        c.name = Slot::Const(Value::Str(context.into()));
        let mut facets = vec![named(group), c.wrap()];
        if group == "ruler" {
            // The clock's time along the ruler: local x means
            // `t0 + (x - label_w) / pps`.
            let mut track = Track::default();
            track.value = bound(&format!("{clock}.clock.t"));
            track.origin = bound(&format!("{t0} - {lw} / {pps}"));
            track.scale = bound(&format!("1 / {pps}"));
            // Time starts at 0 and runs on: the playhead never goes before it.
            track.min = Slot::Const(Value::Number(0.0));
            track.max = Slot::Const(Value::Number(0.0));
            facets.push(track.wrap());
        }
        out.push(Want { key: group.into(), ty: ty("group"), facets, projects: None, with: None, parent: None });
        out.extend(by.remove(group).unwrap_or_default());
    }
    out
}

/// The nodes inside a transition (machines.md §6): the same grammar as the
/// document's timeline, in the transition's time. A slice is a bar between
/// two diamonds: the bar moves the slice (its start and end together), a
/// diamond trims that end. A pair on the default timing shows its curve
/// but does not move until it has timing of its own.
fn inside_wants(plan: &Plan, comp: NodeId, inside: &Inside) -> Vec<Want> {
    let ax = |f: &str| format!("{comp}.axis.{f}");
    let (lw, t0, pps, y0, cursor) = (ax("label_w"), ax("t0"), ax("pps"), ax("y0"), ax("cursor"));
    let (top, inset, rh) = (plan.top(), plan.inset(), plan.ruler_h());
    let left = format!("{} + {lw}", lit(inset));
    let at = |e: &str| format!("{left} + ({e} - {t0}) * {pps}");
    let ry = |v: f64| format!("{} - {y0}", lit(v));
    // The transition's length, live: retiming it rescales the bars.
    let secs = match inside.transition {
        Some(t) => format!("({t}.transition.ms / 1000)"),
        None => lit(inside.secs),
    };
    let h = lit(FAR);
    let pal = if plan.light { &LIGHT } else { &DARK };
    // A selected bar's outline: `--fg`.
    let pick = if plan.light { hex(0x1f1f1f) } else { hex(0xffffff) };
    // And its fill: the accent, deeper.
    let deep = [pal.segment[0] * 0.62, pal.segment[1] * 0.62, pal.segment[2] * 0.62, 1.0];
    let mut by: BTreeMap<&'static str, Vec<Want>> = BTreeMap::new();
    let mut push = |group: &'static str, key: String, ty_name: &str, facets: Vec<Facet>, projects: Option<NodeId>, with: Option<String>| {
        let mut facets = facets;
        facets.push(named(&key));
        by.entry(group).or_default().push(Want { key, ty: ty(ty_name), facets, projects, with, parent: Some(group.to_owned()) });
    };
    push("backdrop", "background".into(), "rect", vec![place("0", "0"), sized(&lit(FAR), &h), paint(pal.bg)], None, None);
    let ticks = (plan.end / plan.tick).floor() as usize;
    for k in 0..=ticks {
        let x = at(&lit(k as f64 * plan.tick));
        push("backdrop", format!("grid {k}"), "rect", vec![place(&x, &lit(top + rh)), sized("1", &lit(FAR)), paint(pal.grid)], None, None);
    }
    // The end of the transition: past it there is no time.
    push("backdrop", "after".into(), "rect", vec![place(&at(&secs), &lit(top)), sized(&lit(FAR), &h), paint(pal.header)], None, None);

    push("ruler", "ruler bar".into(), "rect", vec![place(&left, &lit(top)), sized(&format!("max(({}) - ({left}), 0)", at(&secs)), &lit(rh)), paint(pal.ruler)], None, None);
    const MINOR: usize = 5;
    let digits = if plan.tick >= 1.0 { 0 } else if plan.tick >= 0.1 { 1 } else { 2 };
    for k in 0..=ticks * MINOR {
        let t = k as f64 * plan.tick / MINOR as f64;
        if t > plan.end + 1e-9 {
            break;
        }
        let x = at(&lit(t));
        let major = k % MINOR == 0;
        let len = if major { 10.0 } else { 5.0 };
        push("ruler", format!("tick {k}"), "rect", vec![place(&x, &lit(top + rh - len)), sized("1", &lit(len)), paint(if major { pal.tick } else { pal.dim })], None, None);
        if major {
            let mut f = vec![place(&format!("{x} + 4"), &lit(top + 3.0))];
            f.extend(words(&format!("{t:.digits$}s"), 11.0, 500.0));
            f.push(paint(pal.label));
            push("ruler", format!("tick label {}", k / MINOR), "text", f, None, None);
        }
    }
    let head = at(&cursor);
    push("ruler", "playhead grip".into(), "path", vec![place(&format!("{head} - 5"), &lit(top + rh - 14.0)), head_shape(10.0, 9.0, 5.0, 2.5), paint(PLAYHEAD)], None, None);

    let rows = rows(plan);
    let mut ri = rows.iter();
    let side = KEY_PX / std::f64::consts::SQRT_2;
    for o in &plan.objects {
        let row = ri.next().expect("an object row");
        let (los, his): (Vec<String>, Vec<String>) = o.props.iter().filter_map(|p| p.slice.as_ref()).map(|s| match s.tween {
            Some(w) => (format!("{w}.tween.start"), format!("{w}.tween.end")),
            None => ("0".into(), "1".into()),
        }).unzip();
        let open = inside.open.contains(&o.target);
        match inside.earliest.get(&o.target).filter(|_| inside.own) {
            // The part's bar: from its first slice's start to its last's
            // end. A drag moves all of the part's slices together (its x
            // reads the first one's start; the rest move with it).
            Some(&first) => {
                let ws: Vec<NodeId> = o.props.iter().filter_map(|p| p.slice.as_ref()?.tween).collect();
                let with = ws.iter().flat_map(|w| [format!("{w}.tween.start"), format!("{w}.tween.end")]).collect::<Vec<_>>().join(" ");
                let all_picked = !ws.is_empty() && ws.iter().all(|w| inside.picked.contains(w));
                let mut c = if all_picked { deep } else { pal.segment };
                c[3] = if open { 0.3 } else if all_picked { 1.0 } else { 0.85 };
                let mut facets = vec![place(&at(&format!("{first}.tween.start * {secs}")), &ry(row.y + 4.0)), sized(&format!("max(({hi}) - {first}.tween.start, 0) * {secs} * {pps}", hi = fold("max", &his)), &lit(ROW_H - 8.0)), rounded(4.0), paint(c)];
                if all_picked && !inside.picked.is_empty() {
                    let mut st = Stroke::default();
                    st.color = Slot::Const(Value::Color(pick));
                    st.width = Slot::Const(Value::Number(2.0));
                    facets.push(st.wrap());
                }
                push("tracks", format!("part {}", o.target), "rect", facets, Some(first), Some(with));
                // A grip at each end: the ends trim (inert marks; the bar
                // takes the press).
                if !open {
                    let (x0, x1) = (at(&format!("{first}.tween.start * {secs}")), at(&format!("({}) * {secs}", fold("max", &his))));
                    let wide = format!("(({x1}) - ({x0}) > 24 ? 1 : 0)");
                    // Two ridges at each end, as a handle has.
                    for (end, x) in [("start", format!("{x0} + 4")), ("start b", format!("{x0} + 8")), ("end", format!("{x1} - 6")), ("end b", format!("{x1} - 10"))] {
                        push("overlay", format!("grip {end} {}", o.target), "rect", vec![place(&x, &ry(row.y + 7.0)), sized(&format!("2 * {wide}"), &lit(ROW_H - 14.0)), rounded(1.0), paint([1.0, 1.0, 1.0, 0.9])], None, None);
                    }
                }
            }
            None if !los.is_empty() => {
                let (lo, hi) = (fold("min", &los), fold("max", &his));
                push("backdrop", format!("summary {}", o.target), "rect", vec![place(&at(&format!("({lo}) * {secs}")), &ry(row.y + 5.0)), sized(&format!("max(({hi}) - ({lo}), 0) * {secs} * {pps}"), &lit(ROW_H - 10.0)), rounded(3.0), paint(pal.summary)], None, None);
            }
            None => {}
        }
        if !open {
            continue;
        }
        for p in &o.props {
            let row = ri.next().expect("a property row");
            let Some(slice) = &p.slice else { continue };
            let key = format!("{} {}", o.target, slice.channel);
            match slice.tween.filter(|_| inside.own) {
                Some(w) => {
                    // The bar moves the slice: its x reads the start, and the
                    // drag carries the end with it (`with`).
                    // Keyed by the slice itself: a kept piece keeps what it
                    // projects, so another transition's bars are new ones.
                    // A selected slice is outlined; the others stay as
                    // they are.
                    let picked = inside.picked.contains(&w);
                    let c = if picked { deep } else { pal.segment };
                    let width = format!("max({w}.tween.end - {w}.tween.start, 0) * {secs} * {pps}");
                    let mut facets = vec![place(&at(&format!("{w}.tween.start * {secs}")), &ry(row.y + ROW_H / 2.0 - 1.0)), sized(&width, "2"), rounded(1.0), paint(c)];
                    if picked {
                        let mut st = Stroke::default();
                        st.color = Slot::Const(Value::Color(pick));
                        st.width = Slot::Const(Value::Number(1.0));
                        facets.push(st.wrap());
                    }
                    push("tracks", format!("slice {w}"), "rect", facets, Some(w), Some("tween.end".to_owned()));
                    // Its easing stays readable above the thin timing line (inert).
                    if let Some(curve) = inside.curves.get(&w).and_then(|e| crate::time::curve(e).ok()) {
                        const N: usize = 16;
                        let (top_y, h) = (2.5, SEG_H - 5.0);
                        let mut d = format!("'M 0,{} ", lit(top_y + h));
                        for i in 1..=N {
                            let u = i as f64 / N as f64;
                            let y = top_y + h * (1.0 - curve.at(u));
                            d.push_str(&format!("L ' + str(({width}) * {u}) + ',{y:.2} "));
                        }
                        d.push('\'');
                        let mut shape = crate::facet::PathShape::default();
                        shape.d = Slot::bound(Expr::parse(&d).expect("a curve's path"));
                        let mut st = Stroke::default();
                        st.color = Slot::Const(Value::Color(pal.segment));
                        st.width = Slot::Const(Value::Number(1.25));
                        push("overlay", format!("curve {w}"), "path", vec![place(&at(&format!("{w}.tween.start * {secs}")), &ry(row.y + 3.0)), shape.wrap(), st.wrap()], None, None);
                    }
                    for (end, field, cursor) in [("start", "start", "trim-start"), ("end", "end", "trim-end")] {
                        let mut t = Transform2d::default();
                        t.x = bound(&at(&format!("{w}.tween.{field} * {secs}")));
                        t.y = bound(&ry(row.y + (ROW_H - KEY_PX * std::f64::consts::SQRT_2) / 2.0));
                        t.rot = bound(&lit(std::f64::consts::FRAC_PI_4));
                        let mut st = Stroke::default();
                        st.color = Slot::Const(Value::Color(pal.key_edge));
                        st.width = Slot::Const(Value::Number(1.0));
                        let mut a = crate::facet::Affords::default();
                        a.style = Slot::Const(Value::Str(format!("cursor: {cursor}")));
                        push("keys", format!("{end} {w}"), "rect", vec![t.wrap(), sized(&lit(side * std::f64::consts::SQRT_2), &lit(side * std::f64::consts::SQRT_2)), paint(pal.key), st.wrap(), a.wrap()], Some(w), None);
                    }
                }
                None => {
                    // Following the transition's curve over all of it (or a
                    // pair on the default timing): drawn, not a target.
                    let (a, b) = match slice.tween {
                        Some(w) => (format!("{w}.tween.start"), format!("{w}.tween.end")),
                        None => ("0".into(), "1".into()),
                    };
                    let mut c = pal.segment;
                    c[3] = 0.28;
                    push("backdrop", format!("follow {key}"), "rect", vec![place(&at(&format!("({a}) * {secs}")), &ry(row.y + ROW_H / 2.0 - 1.0)), sized(&format!("max(({b}) - ({a}), 0) * {secs} * {pps}"), "2"), rounded(1.0), paint(c)], None, None);
                }
            }
        }
    }
    // The column and the editor's header are DOM over these.
    push("headers", "header".into(), "rect", vec![place("0", "0"), sized(&left, &h), paint(pal.header)], None, None);
    push("headers", "top".into(), "rect", vec![place("0", "0"), sized(&lit(FAR), &lit(top)), paint(pal.header)], None, None);
    push("overlay", "playhead".into(), "rect", vec![place(&format!("{head} - 1"), &lit(top)), sized("2", &h), paint(PLAYHEAD)], None, None);

    let mut out = Vec::new();
    for (group, context) in GROUPS {
        let mut c = ContextOf::default();
        c.name = Slot::Const(Value::Str(context.into()));
        let mut facets = vec![named(group), c.wrap()];
        if group == "ruler" {
            // How far into the transition, along the ruler.
            let mut track = Track::default();
            track.value = bound(&cursor);
            track.origin = bound(&format!("{t0} - ({left}) / {pps}"));
            track.scale = bound(&format!("1 / {pps}"));
            track.min = Slot::Const(Value::Number(0.0));
            track.max = Slot::Const(Value::Number(inside.secs.max(1e-3)));
            facets.push(track.wrap());
        }
        out.push(Want { key: group.into(), ty: ty("group"), facets, projects: None, with: None, parent: None });
        out.extend(by.remove(group).unwrap_or_default());
    }
    out
}

/// The session ops that make the store's timeline composition show `plan`:
/// the composition created when missing (with an axis), nodes whose key
/// survives kept and updated in place, the rest created or deleted.
pub fn reconcile(store: &StoreCore, plan: &Plan) -> Vec<Op> {
    let doc = store.tree();
    let mut ops = Vec::new();
    let existing = find(store);
    let comp = match existing {
        Some(c) => c,
        None => {
            let id = doc.next_session_ids(1)[0];
            let mut c = Composition::default();
            c.dims = Slot::Const(Value::Enum("2d".into()));
            c.notation = Slot::Const(Value::Str(NOTATION.into()));
            let order = doc.last_root().and_then(|r| doc.live(r)).map_or_else(OrderKey::first, |n| OrderKey::after(&n.order));
            ops.push(Op::Create { id, ty: ty("composition"), parent: None, order, facets: vec![named(TIMELINE), c.wrap(), Axis::default().wrap()] });
            id
        }
    };
    let wants = wants(plan, comp);
    // Every generated node, at any depth, by its key.
    let mut have: BTreeMap<String, NodeId> = BTreeMap::new();
    if existing.is_some() {
        let mut stack: Vec<NodeId> = doc.children(comp).to_vec();
        while let Some(k) = stack.pop() {
            if let Some(key) = name_of(store, k) {
                have.insert(key, k);
            }
            stack.extend(doc.children(k).iter().copied());
        }
    }
    let fresh = wants.iter().filter(|w| !have.get(&w.key).is_some_and(|&id| doc.live(id).is_some_and(|n| n.ty == w.ty))).count();
    let mut ids = doc.next_session_ids(fresh + ops.len()).into_iter().skip(ops.len());
    let links: Vec<_> = wants.iter().filter(|w| w.projects.is_some()).collect();
    let mut rel_ids = doc.next_session_relation_ids(links.len()).into_iter();
    let wanted: BTreeSet<&str> = wants.iter().map(|w| w.key.as_str()).collect();
    let doomed: Vec<NodeId> = have
        .iter()
        .filter(|(key, id)| !(wanted.contains(key.as_str()) && wants.iter().any(|w| &w.key == *key && doc.live(**id).is_some_and(|n| n.ty == w.ty))))
        .map(|(_, &id)| id)
        .collect();
    // Deleting a group deletes its pieces: delete only the outermost.
    for &id in &doomed {
        if !doomed.iter().any(|&o| o != id && doc.is_ancestor(o, id)) {
            ops.push(Op::Delete { id });
        }
    }
    // A node's id once known, by key: groups come before their pieces.
    let mut placed: BTreeMap<String, NodeId> = BTreeMap::new();
    let mut orders: BTreeMap<Option<String>, OrderKey> = BTreeMap::new();
    for w in wants {
        let parent = match &w.parent {
            Some(g) => *placed.get(g).expect("a group before its pieces"),
            None => comp,
        };
        let order = orders.get(&w.parent).map_or_else(OrderKey::first, OrderKey::after);
        orders.insert(w.parent.clone(), order.clone());
        let kept = have.get(&w.key).copied().filter(|&id| doc.live(id).is_some_and(|n| n.ty == w.ty));
        match kept {
            Some(id) => {
                placed.insert(w.key.clone(), id);
                if doc.live(id).is_some_and(|n| n.parent != Some(parent)) {
                    ops.push(Op::Reparent { id, parent: Some(parent), order: order.clone() });
                } else if doc.live(id).is_some_and(|n| n.order != order) {
                    ops.push(Op::Reorder { id, order: order.clone() });
                }
                for f in w.facets {
                    match doc.facet(id, f.kind()) {
                        None => ops.push(Op::AddFacet { id, facet: f }),
                        Some(e) if *e != f => {
                            for field in f.field_names() {
                                if e.get(field) != f.get(field) {
                                    let path = LeafPath::new(f.kind(), field).expect("declared field");
                                    ops.push(Op::Set { id, path, slot: f.get(field).cloned().expect("declared field") });
                                }
                            }
                        }
                        Some(_) => {}
                    }
                }
                // A kept piece can stand for something else now: inside
                // another transition `slice m1 …` or m1's part bar is the
                // same piece over that transition's tweens. Its projection
                // follows, or a selection of it names the old leg's slices.
                let data = w.with.clone().map(|p| BTreeMap::from([("with".to_owned(), Value::Str(p))])).unwrap_or_default();
                let had: Vec<(crate::id::RelationId, NodeId, bool)> = doc.relations_from(id).filter(|r| r.rel == RelKind::Projects).map(|r| (r.id, r.to, r.data == data)).collect();
                let current = matches!((w.projects, had.as_slice()), (Some(to), [(_, t, true)]) if *t == to) || (w.projects.is_none() && had.is_empty());
                if !current {
                    ops.extend(had.iter().map(|&(rel, _, _)| Op::Unlink { id: rel }));
                    if let Some(to) = w.projects {
                        let rel = rel_ids.next().expect("a relation id per link");
                        ops.push(Op::Link { rel: Relation { id: rel, from: id, to, rel: RelKind::Projects, data } });
                    }
                }
            }
            None => {
                let id = ids.next().expect("an id per new node");
                placed.insert(w.key.clone(), id);
                ops.push(Op::Create { id, ty: w.ty, parent: Some(parent), order: order.clone(), facets: w.facets });
                if let Some(to) = w.projects {
                    let rel = rel_ids.next().expect("a relation id per link");
                    let data = w.with.clone().map(|p| BTreeMap::from([("with".to_owned(), Value::Str(p))])).unwrap_or_default();
                    ops.push(Op::Link { rel: Relation { id: rel, from: id, to, rel: RelKind::Projects, data } });
                }
            }
        }
    }
    ops
}

/// Bring the timeline composition up to date: build it when missing,
/// regenerate it when `last` (the plan it was built from) differs. The
/// clock is created when missing. Returns the ids the ops touched, `None`
/// when nothing changed.
pub fn sync(store: &mut Store, last: &mut Option<(NodeId, Plan)>) -> Result<Option<Vec<NodeId>>, String> {
    sync_themed(store, last, false)
}

/// `sync`, drawn in the light theme's colours when `light`.
pub fn sync_themed(store: &mut Store, last: &mut Option<(NodeId, Plan)>, light: bool) -> Result<Option<Vec<NodeId>>, String> {
    let Some(page) = page(store) else { return Ok(None) };
    let clock = store.ensure_clock(page).map_err(|e| e.message)?;
    // The composition as last built, found again only when it is gone, not
    // by a pass over the roots every frame (`EN-10`).
    let comp = last.as_ref().map(|(c, _)| *c).filter(|&c| store.tree().is_live(c)).or_else(|| find(store));
    // Planned only while shown (or before it is built): the plan lists
    // every clip and machine of the document, which no one needs while no
    // view shows the timeline (`EN-10`). One left unplanned is marked
    // stale (`Plan::is_stale`), so it is planned and redrawn when shown
    // again; the host lets a stale, shown timeline through its idle gate.
    if let (Some(c), Some((lc, lp))) = (comp, last.as_mut())
        && *lc == c
        && !store.shows(c)
    {
        lp.light = light;
        lp.focus = Some(page);
        lp.end = STALE;
        return Ok(None);
    }
    let mut plan = plan(store, clock, comp);
    plan.light = light;
    // Inside a transition the playhead is the preview: the main shows the
    // moment it is at. Entering one puts the playhead where the preview is.
    if let (Some(c), Some(inside)) = (comp, &plan.inside)
        && let Some(pin) = store.pinned_state().cloned()
        && let Some((from, to, progress)) = pin.scrub.clone()
    {
        let entering = last.as_ref().and_then(|(_, lp)| lp.inside.as_ref()).is_none_or(|was| (was.def, was.machine, &was.from, &was.to) != (inside.def, inside.machine, &inside.from, &inside.to));
        let secs = inside.secs.max(1e-6);
        let cursor_path = LeafPath::new(FacetKind::Axis, "cursor").expect("axis field");
        if entering {
            store.apply_session(vec![Op::Set { id: c, path: cursor_path, slot: Slot::Const(Value::Number(progress * secs)) }]).map_err(|e| e.message)?;
        } else {
            let p = (number(store, c, FacetKind::Axis, "cursor").unwrap_or(0.0) / secs).clamp(0.0, 1.0);
            if (p - progress).abs() > 1e-9 {
                store.pin_state(Some(crate::machine::Pinned { scrub: Some((from, to, p)), ..pin }));
            }
        }
    }
    if let (Some(c), Some((lc, lp))) = (comp, last.as_ref())
        && *lc == c
        && *lp == plan
    {
        return Ok(None);
    }
    let ops = reconcile(store, &plan);
    let mut touched = Vec::new();
    for op in &ops {
        match op {
            Op::Create { id, .. } | Op::Delete { id } | Op::Set { id, .. } | Op::AddFacet { id, .. } | Op::Reorder { id, .. } | Op::Reparent { id, .. } => touched.push(*id),
            _ => {}
        }
    }
    if !ops.is_empty() {
        store.apply_session(ops).map_err(|e| e.message)?;
    }
    let comp = find(store).ok_or("the timeline composition was not built")?;
    *last = Some((comp, plan));
    Ok(Some(touched))
}

/// Zoom limits for the axis, px per second.
pub const PPS: (f64, f64) = (4.0, 4000.0);

fn axis_ops(store: &StoreCore, t0: f64, pps: f64) -> Result<(NodeId, Vec<Op>), String> {
    let comp = find(store).ok_or("no timeline composition")?;
    let set = |f: &str, v: f64| Op::Set { id: comp, path: LeafPath::new(FacetKind::Axis, f).expect("axis field"), slot: Slot::Const(Value::Number(v)) };
    Ok((comp, vec![set("t0", t0.max(0.0)), set("pps", pps.clamp(PPS.0, PPS.1))]))
}

/// Navigate the timeline's time axis (timeline.md §6): pan by `dx` document
/// px (positive moves later), and zoom by `zoom` (log scale, positive zooms
/// out) keeping the time under document x `at` where it is. Session ops:
/// how a view is looked at is never an edit.
pub fn navigate(store: &mut Store, dx: f64, zoom: f64, at: f64) -> Result<(), String> {
    let Some(comp) = find(store) else { return Ok(()) };
    let read = |f: &str, d: f64| number(store, comp, FacetKind::Axis, f).unwrap_or(d);
    let inset = page(store).and_then(|p| store.clock_of(p)).map(|c| plan(store, c, Some(comp)).inset()).unwrap_or(0.0);
    let (t0, pps, lw) = (read("t0", 0.0), read("pps", 100.0), read("label_w", 160.0) + inset);
    let under = t0 + (at - lw) / pps;
    let next = (pps * (-zoom).exp()).clamp(PPS.0, PPS.1);
    let t0 = under - (at - lw) / next + dx / next;
    let (_, ops) = axis_ops(store, t0, next)?;
    store.apply_session(ops).map_err(|e| e.message)
}

/// Scroll the rows by `dy` document px (positive shows later rows), between
/// the top and the last row just under the ruler. A session op, as
/// [`navigate`] is.
pub fn scroll(store: &mut Store, dy: f64) -> Result<(), String> {
    let Some(comp) = find(store) else { return Ok(()) };
    let y0 = number(store, comp, FacetKind::Axis, "y0").unwrap_or(0.0);
    let last = page(store).and_then(|p| store.clock_of(p)).map(|c| {
        let p = plan(store, c, Some(comp));
        rows(&p).last().map_or(0.0, |r| r.y - p.top() - p.ruler_h() - 4.0)
    }).unwrap_or(0.0);
    let next = (y0 + dy).clamp(0.0, last.max(0.0));
    if next == y0 {
        return Ok(());
    }
    let op = Op::Set { id: comp, path: LeafPath::new(FacetKind::Axis, "y0").expect("axis field"), slot: Slot::Const(Value::Number(next)) };
    store.apply_session(vec![op]).map_err(|e| e.message)
}

/// Bring what happens in `of`, a cue, or the rows of `of`, a part, into sight, in a view `width` by `height` document px, if they are not.
pub fn show(store: &mut Store, of: NodeId, width: f64, height: f64) -> Result<(), String> {
    let Some((comp, clock)) = find(store).zip(page(store).and_then(|p| store.clock_of(p))) else { return Ok(()) };
    let plan = plan(store, clock, Some(comp));
    let doc = store.tree();
    let read = |f: &str, d: f64| number(store, comp, FacetKind::Axis, f).unwrap_or(d);
    let (mut t0, pps, mut y0) = (read("t0", 0.0), read("pps", 100.0), read("y0", 0.0));
    let wide = (width - read("label_w", 160.0)) / pps;
    if let Some((c, _)) = plan.cues.iter().find(|(c, _)| c.id == of)
        && (c.start < t0 || c.end > t0 + wide - 0.3)
    {
        t0 = (c.start - 0.1 * wide).max(0.0);
    }
    let whole = |n: NodeId| crate::expand::use_entity(doc, n).unwrap_or(n);
    let meant = |r: &Row| whole(r.target) == whole(of) || plan.objects.iter().filter(|o| o.target == r.target).flat_map(|o| &o.props).any(|p| Some(&p.prop) == r.prop.as_ref() && p.segments.iter().any(|s| doc.parent_of(s.clip) == Some(of)));
    let ys: Vec<f64> = rows(&plan).iter().filter(|r| r.prop.is_some() && meant(r)).map(|r| r.y).collect();
    let (top, low) = (ys.iter().copied().fold(f64::INFINITY, f64::min) - ROW_H, ys.iter().copied().fold(0.0, f64::max) + ROW_H);
    if !ys.is_empty() && (top < y0 + plan.ruler_h() || low > y0 + height) {
        y0 = (top - plan.ruler_h() - 4.0).max(0.0);
    }
    let (_, mut ops) = axis_ops(store, t0, pps)?;
    ops.push(Op::Set { id: comp, path: LeafPath::new(FacetKind::Axis, "y0").expect("axis field"), slot: Slot::Const(Value::Number(y0)) });
    store.apply_session(ops).map_err(|e| e.message)
}

/// Fit every clip into `width` document px of the view (`F`): the axis
/// starts at 0, and the last clip's end sits a little short of the edge.
pub fn fit(store: &mut Store, width: f64) -> Result<(), String> {
    let Some(comp) = find(store) else { return Ok(()) };
    let lw = number(store, comp, FacetKind::Axis, "label_w").unwrap_or(160.0);
    // Inside a transition: all of it, from its start.
    if let Some(p) = page(store).and_then(|p| store.clock_of(p)).map(|c| plan(store, c, Some(comp))).filter(|p| p.inside.is_some()) {
        // Short of the edge by the view's settings button, so the last
        // diamonds stay clear of it.
        let pps = (width - lw - p.inset() - 56.0).max(40.0) / p.end.max(0.05);
        let (_, ops) = axis_ops(store, 0.0, pps)?;
        return store.apply_session(ops).map_err(|e| e.message);
    }
    let end = page(store).map_or(0.0, |p| clips_end(store, p));
    let pps = (width - lw - 24.0).max(40.0) / end.max(1.0);
    let (_, ops) = axis_ops(store, 0.0, pps)?;
    store.apply_session(ops).map_err(|e| e.message)
}

// ---- Keys (§12.2) -------------------------------------------------------------

/// How near the playhead a key counts as at it: half a frame (1/30 s).
pub const AT_KEY: f64 = 1.0 / 60.0;

/// The first clip animating `leaf`, with the target's stagger offset.
pub fn clip_of(doc: Tree<'_>, leaf: Leaf) -> Option<(NodeId, f64)> {
    let path = leaf.path.to_string();
    doc.relations_to(leaf.node).filter(|r| r.rel == RelKind::Animates && doc.is_live(r.from)).find_map(|r| {
        let prop = doc.get::<crate::facet::Clip>(r.from)?.prop.constant()?.as_str()?.to_owned();
        (prop == path).then(|| (r.from, r.data.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0)))
    })
}

/// What `clip` animates (the first of its targets).
pub fn leaf_of(doc: Tree<'_>, clip: NodeId) -> Option<Leaf> {
    let to = doc.relations_from(clip).find(|r| r.rel == RelKind::Animates)?.to;
    Some(Leaf { node: to, path: doc.get::<crate::facet::Clip>(clip)?.prop.constant()?.as_str()?.parse().ok()? })
}

/// Every clip animating `leaf`, with the target's stagger offset, and when its first and last keys are.
fn clips_of(doc: Tree<'_>, leaf: Leaf) -> Vec<(NodeId, f64, f64, f64)> {
    let path = leaf.path.to_string();
    let on = |c: NodeId| doc.get::<crate::facet::Clip>(c).and_then(|f| f.prop.constant()).and_then(|v| v.as_str()) == Some(&path);
    doc.relations_to(leaf.node).filter(|r| r.rel == RelKind::Animates && doc.is_live(r.from) && on(r.from)).filter_map(|r| {
        let offset = r.data.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let (at, keys) = (crate::time::start(doc, r.from) + offset, crate::time::keys(doc, r.from));
        Some((r.from, offset, at + keys.first()?.t, at + keys.last()?.t))
    }).collect()
}

/// Of the clips animating `leaf`, the one that has it at the playhead: the last that has begun, or the first to begin.
pub fn clip_now(store: &StoreCore, leaf: Leaf) -> Option<(NodeId, f64)> {
    let all = clips_of(store.tree(), leaf);
    let now = store.clip_time(all.first()?.0) + AT_KEY;
    let begun = all.iter().filter(|c| c.2 <= now).max_by(|a, b| a.2.total_cmp(&b.2));
    begun.or_else(|| all.iter().min_by(|a, b| a.2.total_cmp(&b.2))).map(|c| (c.0, c.1))
}

/// How long a movement takes that is made by hand, seconds.
const MOVE: f64 = 0.5;

/// Where a text has cues, what is done to `leaf` at the playhead is a movement of its own in the cue that is played there, unless one goes on there
/// already (None: that one's keys are meant). It goes from what is seen to `to`, or nowhere yet.
fn cue_move_ops(store: &StoreCore, leaf: Leaf, to: Option<Value>) -> Option<Vec<Op>> {
    let doc = store.tree();
    let page = page_for(store, leaf.node)?;
    let now = store.playhead(page);
    let cues = crate::time::cues(doc, timeline_of(doc, page)?, &Default::default());
    let cue = cues.iter().rev().find(|c| c.start <= now + AT_KEY).or(cues.first())?;
    if clips_of(doc, leaf).iter().any(|&(c, _, from, end)| doc.parent_of(c) == Some(cue.id) && from <= now + AT_KEY && now <= end + AT_KEY) {
        return None;
    }
    let usual = leaf.path.facet.default_facet();
    let from = store.resolved(leaf.node, leaf.path).or_else(|| usual.get(leaf.path.field)?.constant().cloned())?;
    let (to, at) = (to.unwrap_or_else(|| from.clone()), (now - cue.start).max(0.0));
    let keys = if crate::time::lerp(&from, &to, 0.5).is_some_and(|_| !matches!(from, Value::Bool(_) | Value::Str(_) | Value::Enum(_))) { vec![(0.0, from.clone(), "ease_in_out"), (MOVE, to, "ease_in_out")] } else { vec![(0.0, to, "hold")] };
    let mut ops = Vec::new();
    // A clip moves only what is written on the thing itself.
    if doc.facet(leaf.node, leaf.path.facet).is_none() {
        ops.push(Op::AddFacet { id: leaf.node, facet: usual });
    } else if doc.leaf(leaf.node, leaf.path).is_none_or(|s| s.constant().is_none()) {
        ops.push(Op::Set { id: leaf.node, path: leaf.path, slot: Slot::Const(from) });
    }
    ops.extend(new_clip_ops(store, page, leaf, &keys, Some((cue.id, at))));
    Some(ops)
}

/// A movement was just made in a cue: the playhead goes to its end, where one says what it comes to.
pub fn go_to_its_end(store: &mut Store, ops: &[Op]) {
    let doc = store.tree();
    let end = ops.iter().find_map(|op| match op {
        Op::Create { id, ty: t, parent: Some(p), .. } if *t == ty("clip") && doc.live(*p).is_some_and(|n| n.ty.name() == "cue") => Some((crate::time::home(doc, *id)?, crate::time::start(doc, *id) + crate::time::length(&crate::time::keys(doc, *id)))),
        _ => None,
    });
    if let Some((page, t)) = end {
        store.set_playhead(page, t);
    }
}

/// The page the timeline shows and the transport plays (`EN-20`): the
/// focused one, else the first shown, else (nothing observed: a test, a
/// headless store) the first page, the one case that looks at the roots.
pub fn page(store: &StoreCore) -> Option<NodeId> {
    store.timeline_focus().or_else(|| match store.shown_compositions() {
        Some(shown) => shown.into_iter().find(|c| !c.is_session()),
        None => crate::composition::compositions(store.tree()).into_iter().find(|c| !c.is_session()),
    })
}

/// The page a new clip animating `node` goes on: the page `node` is on,
/// else (an entity's input, a document variable) the timeline's page.
pub fn page_for(store: &StoreCore, node: NodeId) -> Option<NodeId> {
    crate::composition::composition_of(store.tree(), node).filter(|c| !c.is_session()).or_else(|| page(store))
}

/// `page`'s timeline: the one directly in it.
pub fn timeline_of(doc: Tree<'_>, page: NodeId) -> Option<NodeId> {
    let t = ty("timeline");
    doc.children(page).iter().copied().find(|&c| doc.live(c).is_some_and(|n| n.ty == t))
}

/// Whether auto-keyframe is on (the timeline page's clock's `autokey`).
pub fn autokey(store: &StoreCore) -> bool {
    page(store).and_then(|p| store.clock_of(p)).and_then(|c| store.resolved(c, LeafPath::new(FacetKind::Clock, "autokey").ok()?)) == Some(Value::Bool(true))
}

/// The timeline a new clip on `page` goes in, with the op making it when
/// `page` has none yet.
fn timeline_for(doc: Tree<'_>, page: NodeId, made: &mut BTreeMap<NodeId, NodeId>, next: &mut dyn FnMut() -> NodeId, ops: &mut Vec<Op>) -> NodeId {
    if let Some(t) = timeline_of(doc, page).or_else(|| made.get(&page).copied()) {
        return t;
    }
    let id = next();
    let order = doc.children(page).iter().filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max().map_or_else(OrderKey::first, |o| OrderKey::after(&o));
    ops.push(Op::Create { id, ty: ty("timeline"), parent: Some(page), order, facets: vec![named("timeline")] });
    made.insert(page, id);
    id
}

/// `v` moved by `to − from`, for the kinds that move (numbers, quantities,
/// vectors, colours).
fn shifted(v: &Value, from: &Value, to: &Value) -> Option<Value> {
    use Value::*;
    let d = |v: f64, a: f64, b: f64| v + (b - a);
    Some(match (v, from, to) {
        (Number(v), Number(a), Number(b)) => Number(d(*v, *a, *b)),
        (Quantity { si: v, dim }, Quantity { si: a, .. }, Quantity { si: b, .. }) => Quantity { si: d(*v, *a, *b), dim: *dim },
        (Vec2(v), Vec2(a), Vec2(b)) => Vec2([d(v[0], a[0], b[0]), d(v[1], a[1], b[1])]),
        (Vec3(v), Vec3(a), Vec3(b)) => Vec3([d(v[0], a[0], b[0]), d(v[1], a[1], b[1]), d(v[2], a[2], b[2])]),
        (Color(v), Color(a), Color(b)) => Color(std::array::from_fn(|i| (v[i] + (b[i] - a[i])).clamp(0.0, 1.0))),
        _ => return None,
    })
}

fn key_facet(t: f64, value: Value, easing: &str) -> Facet {
    let mut k = crate::facet::Key::default();
    k.t = Slot::Const(Value::Number(t));
    k.value = Slot::Const(value);
    k.easing = Slot::Const(Value::Enum(easing.into()));
    k.wrap()
}

fn key_path(f: &str) -> LeafPath {
    LeafPath::new(FacetKind::Key, f).expect("a key field")
}

/// Ids for the ops a commit makes, handed out in order.
struct Ids {
    nodes: std::vec::IntoIter<NodeId>,
    rels: std::vec::IntoIter<crate::id::RelationId>,
}

/// A key at clip-local time `u` in `clip`: when `u` is before the clip's
/// start, the start moves to it and every key shifts to keep its time.
fn insert_key(doc: Tree<'_>, clip: NodeId, keys: &[crate::time::KeyAt], u: f64, value: Value, ids: &mut Ids, ops: &mut Vec<Op>) {
    let mut t = u;
    if u < 0.0 {
        let start = crate::time::own_start(doc, clip);
        ops.push(Op::Set { id: clip, path: LeafPath::new(FacetKind::Timing, "start").expect("timing.start"), slot: Slot::Const(Value::Number(start + u)) });
        for k in keys {
            ops.push(Op::Set { id: k.id, path: key_path("t"), slot: Slot::Const(Value::Number(k.t - u)) });
        }
        t = 0.0;
    }
    let order = doc.children(clip).iter().filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max().map_or_else(OrderKey::first, |o| OrderKey::after(&o));
    let easing = keys.iter().rev().find(|k| k.t <= t).map_or("linear", |k| k.easing.as_str()).to_owned();
    let id = ids.nodes.next().expect("an id per new node");
    ops.push(Op::Create { id, ty: ty("key"), parent: Some(clip), order, facets: vec![key_facet(t, value, &easing)] });
}

/// What committing these previewed leaves writes when they are animated, or
/// when auto-keyframe is on (§12.2): key ops for each leaf it applies to,
/// and those leaves. Every other leaf is an ordinary `Set` (the caller's).
pub fn key_ops(store: &StoreCore, leaves: &[(Leaf, Value)]) -> (Vec<Op>, Vec<Leaf>) {
    let doc = store.tree();
    let auto = autokey(store);
    let mut ids = Ids { nodes: doc.next_ids(leaves.len() * 4 + 1).into_iter(), rels: doc.next_relation_ids(leaves.len()).into_iter() };
    let mut made = BTreeMap::new();
    let mut ops = Vec::new();
    let mut handled = Vec::new();
    for (leaf, value) in leaves {
        if leaf.node.is_session() {
            continue;
        }
        // A leaf the gesture carried but did not change (a horizontal drag's
        // y) writes nothing: no key, no animation.
        let same = |a: &Value, b: &Value| match (a, b) {
            (Value::Number(x), Value::Number(y)) => (x - y).abs() < 1e-9,
            (a, b) => a == b,
        };
        // The time the leaf is keyed at: its clip's page's playhead, or the
        // page a new clip would go on.
        let now = match clip_now(store, *leaf) {
            Some((clip, _)) => store.clip_time(clip),
            None => page_for(store, leaf.node).map_or(0.0, |p| store.playhead(p)),
        };
        let shown = clip_now(store, *leaf)
            .and_then(|(clip, offset)| crate::time::value_at(&crate::time::keys(doc, clip), now - crate::time::start(doc, clip) - offset))
            .or_else(|| doc.leaf(leaf.node, leaf.path).and_then(|s| s.constant()).cloned());
        if shown.as_ref().is_some_and(|v| same(v, value)) {
            handled.push(*leaf);
            continue;
        }
        match clip_now(store, *leaf) {
            Some((clip, offset)) => {
                let keys = crate::time::keys(doc, clip);
                let u = now - crate::time::start(doc, clip) - offset;
                if let Some(k) = keys.iter().find(|k| (k.t - u).abs() <= AT_KEY) {
                    // On a key: that key's value.
                    ops.push(Op::Set { id: k.id, path: key_path("value"), slot: Slot::Const(value.clone()) });
                } else if auto {
                    insert_key(doc, clip, &keys, u, value.clone(), &mut ids, &mut ops);
                } else if keys.first().is_none_or(|k| u < k.t) {
                    // Before the clip drives it: the authored value.
                    continue;
                } else {
                    // Between keys or after them, auto-keyframe off: the
                    // whole animation moves by the drag.
                    let Some(was) = crate::time::value_at(&keys, u) else { continue };
                    let moved: Vec<Op> = keys.iter().filter_map(|k| Some(Op::Set { id: k.id, path: key_path("value"), slot: Slot::Const(shifted(&k.value, &was, value)?) })).collect();
                    if moved.len() != keys.len() {
                        continue;
                    }
                    ops.extend(moved);
                }
                handled.push(*leaf);
            }
            None if auto && now > AT_KEY => {
                // Auto-keyframe on an unanimated leaf: an animation from its
                // value now, at 0, to the dragged one at the playhead.
                let Some(before) = doc.leaf(leaf.node, leaf.path).and_then(|s| s.constant()).cloned() else { continue };
                if crate::time::lerp(&before, value, 0.5).is_none() {
                    continue;
                }
                let Some(page) = page_for(store, leaf.node) else { continue };
                let tl = timeline_for(doc, page, &mut made, &mut || ids.nodes.next().expect("an id"), &mut ops);
                let clip = ids.nodes.next().expect("an id");
                let mut timing = crate::facet::Timing::default();
                timing.start = Slot::Const(Value::Number(0.0));
                let mut c = crate::facet::Clip::default();
                c.prop = Slot::Const(Value::Str(leaf.path.to_string()));
                let label = format!("{} {}", name_of(store, leaf.node).unwrap_or_else(|| doc.live(leaf.node).map_or("node", |n| n.ty.name()).to_owned()), leaf.path.field);
                let order = doc.children(tl).iter().filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max().map_or_else(OrderKey::first, |o| OrderKey::after(&o));
                ops.push(Op::Create { id: clip, ty: ty("clip"), parent: Some(tl), order, facets: vec![timing.wrap(), c.wrap(), named(&label)] });
                let k0 = OrderKey::first();
                ops.push(Op::Create { id: ids.nodes.next().expect("an id"), ty: ty("key"), parent: Some(clip), order: k0.clone(), facets: vec![key_facet(0.0, before, "ease_in_out")] });
                ops.push(Op::Create { id: ids.nodes.next().expect("an id"), ty: ty("key"), parent: Some(clip), order: OrderKey::after(&k0), facets: vec![key_facet(now, value.clone(), "ease_in_out")] });
                ops.push(Op::Link { rel: Relation { id: ids.rels.next().expect("a relation id"), from: clip, to: leaf.node, rel: RelKind::Animates, data: BTreeMap::new() } });
                handled.push(*leaf);
            }
            None => {}
        }
    }
    (ops, handled)
}

/// The previous (`dir < 0`) or next key of `clip` from the playhead, as a
/// clock time (‹ and ›).
pub fn step_key(store: &StoreCore, clip: NodeId, dir: i32) -> Option<f64> {
    let doc = store.tree();
    let offset = doc.relations_from(clip).find(|r| r.rel == RelKind::Animates).and_then(|r| r.data.get("offset").and_then(|v| v.as_f64())).unwrap_or(0.0);
    let base = crate::time::start(doc, clip) + offset;
    let now = store.clip_time(clip);
    // In a text's cues a property has many clips, and one row.
    let more = leaf_of(doc, clip).into_iter().flat_map(|l| clips_of(doc, l)).flat_map(|(_, _, a, b)| [a, b]);
    let times = crate::time::keys(doc, clip).into_iter().map(|k| base + k.t).chain(more);
    if dir < 0 { times.filter(|&t| t < now - AT_KEY).fold(None, |a: Option<f64>, t| Some(a.map_or(t, |a| a.max(t)))) } else { times.filter(|&t| t > now + AT_KEY).fold(None, |a: Option<f64>, t| Some(a.map_or(t, |a| a.min(t)))) }
}

/// ◇: remove the key at the playhead, or add one there holding the value
/// shown now (the first target's). Removing the last key removes the clip.
pub fn toggle_key_ops(store: &StoreCore, clip: NodeId) -> Result<Vec<Op>, String> {
    let doc = store.tree();
    let rel = doc.relations_from(clip).find(|r| r.rel == RelKind::Animates && doc.is_live(r.to)).ok_or("the clip animates nothing")?;
    let offset = rel.data.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let path: LeafPath = doc.get::<crate::facet::Clip>(clip).and_then(|c| c.prop.constant()).and_then(|v| v.as_str()).ok_or("the clip has no prop")?.parse().map_err(|e| format!("{e}"))?;
    let keys = crate::time::keys(doc, clip);
    let u = store.clip_time(clip) - crate::time::start(doc, clip) - offset;
    if let Some(k) = keys.iter().find(|k| (k.t - u).abs() <= AT_KEY) {
        // A movement of a text has two ends, and goes with either.
        let least = if doc.parent_of(clip).and_then(|p| doc.live(p)).is_some_and(|p| p.ty.name() == "cue") { 2 } else { 1 };
        return Ok(vec![Op::Delete { id: if keys.len() <= least { clip } else { k.id } }]);
    }
    let value = store.resolved(rel.to, path).ok_or("no value to key")?;
    let mut ids = Ids { nodes: doc.next_ids(1).into_iter(), rels: Vec::new().into_iter() };
    let mut ops = Vec::new();
    insert_key(doc, clip, &keys, u, value, &mut ids, &mut ops);
    Ok(ops)
}

/// A new clip animating `leaf` with `keys` (clock times, values, easing):
/// on the timeline of `page` (`page_for`), made if it has none.
/// Or in `cue`, that far into it, with the keys' times from there.
fn new_clip_ops(store: &StoreCore, page: NodeId, leaf: Leaf, keys: &[(f64, Value, &str)], cue: Option<(NodeId, f64)>) -> Vec<Op> {
    let doc = store.tree();
    let mut ids = doc.next_ids(keys.len() + 2).into_iter();
    let mut ops = Vec::new();
    let tl = cue.map_or_else(|| timeline_for(doc, page, &mut BTreeMap::new(), &mut || ids.next().expect("an id"), &mut ops), |c| c.0);
    let clip = ids.next().expect("an id");
    let mut timing = crate::facet::Timing::default();
    timing.start = Slot::Const(Value::Number(cue.map_or(0.0, |c| c.1)));
    let mut c = crate::facet::Clip::default();
    c.prop = Slot::Const(Value::Str(leaf.path.to_string()));
    let label = format!("{} {}", name_of(store, leaf.node).unwrap_or_else(|| doc.live(leaf.node).map_or("node", |n| n.ty.name()).to_owned()), leaf.path.field);
    let order = doc.children(tl).iter().filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max().map_or_else(OrderKey::first, |o| OrderKey::after(&o));
    ops.push(Op::Create { id: clip, ty: ty("clip"), parent: Some(tl), order, facets: vec![timing.wrap(), c.wrap(), named(&label)] });
    let mut k = OrderKey::first();
    for (t, v, easing) in keys {
        ops.push(Op::Create { id: ids.next().expect("an id"), ty: ty("key"), parent: Some(clip), order: k.clone(), facets: vec![key_facet(*t, v.clone(), easing)] });
        k = OrderKey::after(&k);
    }
    let rel = doc.next_relation_ids(1)[0];
    ops.push(Op::Link { rel: Relation { id: rel, from: clip, to: leaf.node, rel: RelKind::Animates, data: BTreeMap::new() } });
    ops
}

/// The inspector's ◇ on a property (After Effects' stopwatch, timeline.md
/// §12.3): an animated leaf toggles its key at the playhead; an unanimated
/// one starts an animation with a key there holding its value now.
pub fn key_leaf_ops(store: &StoreCore, leaf: Leaf) -> Result<Vec<Op>, String> {
    let formula = store.tree().leaf(leaf.node, leaf.path).is_some_and(|s| s.expr().is_some());
    if !formula && let Some(ops) = cue_move_ops(store, leaf, None) {
        return Ok(ops);
    }
    if let Some((clip, _)) = clip_now(store, leaf) {
        return toggle_key_ops(store, clip);
    }
    let value = store.resolved(leaf.node, leaf.path).ok_or("no value to key")?;
    // Words (a component's state) step: hold keys (machines.md §4.2).
    let steps = matches!(value, Value::Str(_) | Value::Enum(_));
    if !steps && crate::time::lerp(&value, &value, 0.5).is_none() {
        return Err(format!("{} does not animate", leaf.path));
    }
    if store.tree().leaf(leaf.node, leaf.path).is_some_and(|s| s.expr().is_some()) {
        return Err(format!("{} is set by a formula; remove the formula to key it", leaf.path));
    }
    let page = page_for(store, leaf.node).ok_or("there is no page to animate it on")?;
    Ok(new_clip_ops(store, page, leaf, &[(store.playhead(page), value, if steps { "hold" } else { "easy_ease" })], None))
}

/// "Draw on" (After Effects' Trim Paths recipe): `trim.end` keyed from 0 at
/// the playhead to 1 `secs` later with Easy Ease, adding the trim if the
/// shape has none. One transaction.
pub fn draw_on_ops(store: &StoreCore, node: NodeId, secs: f64) -> Result<Vec<Op>, String> {
    let doc = store.tree();
    let spec = doc.live(node).ok_or("no such node")?.ty.spec();
    if !spec.allows(FacetKind::Trim) {
        return Err("only rectangles, ellipses and paths draw on".into());
    }
    let leaf = Leaf { node, path: LeafPath::new(FacetKind::Trim, "end").expect("trim.end") };
    if clip_of(doc, leaf).is_some() {
        return Err("its trim end is already animated; edit those keys".into());
    }
    let mut ops = Vec::new();
    if doc.facet(node, FacetKind::Trim).is_none() {
        ops.push(Op::AddFacet { id: node, facet: FacetKind::Trim.default_facet() });
    }
    let page = page_for(store, node).ok_or("there is no page to animate it on")?;
    let now = store.playhead(page);
    ops.extend(new_clip_ops(store, page, leaf, &[(now, Value::Number(0.0), "easy_ease"), (now + secs.max(0.05), Value::Number(1.0), "easy_ease")], None));
    Ok(ops)
}

/// A value set from the inspector on an animated leaf (After Effects: with
/// the stopwatch on, a change keys the playhead): the key there takes it,
/// or a new key is added there. `None` for a leaf no clip animates.
pub fn set_animated_ops(store: &StoreCore, leaf: Leaf, value: Value) -> Option<Vec<Op>> {
    let doc = store.tree();
    let (clip, offset) = clip_now(store, leaf)?;
    if let Some(ops) = cue_move_ops(store, leaf, Some(value.clone())) {
        return Some(ops);
    }
    let keys = crate::time::keys(doc, clip);
    let u = store.clip_time(clip) - crate::time::start(doc, clip) - offset;
    if let Some(k) = keys.iter().find(|k| (k.t - u).abs() <= AT_KEY) {
        return Some(vec![Op::Set { id: k.id, path: key_path("value"), slot: Slot::Const(value) }]);
    }
    let mut ids = Ids { nodes: doc.next_ids(1).into_iter(), rels: Vec::new().into_iter() };
    let mut ops = Vec::new();
    insert_key(doc, clip, &keys, u, value, &mut ids, &mut ops);
    Some(ops)
}
