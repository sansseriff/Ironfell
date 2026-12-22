//! Numeric pointer controls in the hit composition's coordinates.
use iron_document::{
    Actor, GestureId, Handle, Leaf, NodeId, Store, Value, composition,
    contexts::{self, Field, Focus},
    slider,
};
use kurbo::{Affine, Point, Vec2};

/// A decoration must let the hit search continue to the next painted item.
pub fn pickable(doc: &Store, hit: NodeId) -> bool {
    let tree = doc.tree();
    let chain = contexts::chain_of(tree, hit);
    let resolver = doc.resolver();
    // Selection and input are independent. A non-selectable track
    // still owns drags on its ticks. Inert artwork always passes through.
    let mut selectable = true;
    let mut control = false;
    for i in (0..chain.len()).rev() {
        let fields = resolver.values(&chain, i);
        if fields.is(Field::SELECT, "inert") {
            return false;
        }
        selectable &= fields.source(Field::SELECT).is_none() || !fields.is(Field::SELECT, "none");
        control |= matches!(fields.get(Field::DRAG), "track" | "ring")
            || matches!(fields.get(Field::ACTIVATE), "step" | "toggle" | "cycle" | "edit");
    }
    selectable || control || doc.listens_for(hit, "drag").is_some()
}

pub enum Control {
    Blocked,
    Action {
        listener: NodeId,
        gesture: GestureId,
        last: Point,
        label: String,
    },
    Drive(Drive),
    Activate(Leaf, String, f64),
}

pub struct Drive {
    gesture: GestureId,
    leaf: Leaf,
    inverse: Affine,
    axis: Vec2,
    mapping: Mapping,
    last: Point,
}

enum Mapping {
    Ring {
        value: f64,
        angle: f64,
    },
    Slider {
        width: f64,
        min: f64,
        max: f64,
        step: f64,
    },
    Track {
        origin: f64,
        scale: f64,
        min: f64,
        max: f64,
    },
    Relative {
        start: f64,
        value: f64,
    },
}

impl Control {
    pub fn trace_target(&self) -> (&'static str, Option<Leaf>) {
        match self {
            Self::Action { .. } => ("drag action", None),
            Self::Blocked => ("blocked", None),
            Self::Activate(leaf, ..) => ("activate", Some(*leaf)),
            Self::Drive(d) => (
                match d.mapping {
                    Mapping::Slider { .. } => "slider",
                    Mapping::Ring { .. } => "ring",
                    Mapping::Track { .. } => "track",
                    Mapping::Relative { .. } => "relative drag",
                },
                Some(d.leaf),
            ),
        }
    }

    pub fn begin(doc: &mut Store, hit: NodeId, point: Point) -> Option<Self> {
        if doc.writes_frozen() {
            return None;
        }
        let tree = doc.tree();
        let chain = contexts::chain_of(tree, hit);
        let resolver = doc.resolver();
        // A tick, label or other painted descendant can belong to a track.
        for (i, &node) in chain.iter().enumerate().rev() {
            let fields = resolver.values(&chain, i);
            let drag = fields.get(Field::DRAG);
            let action = fields.get(Field::ACTIVATE);
            if !matches!(drag, "track" | "ring") && !matches!(action, "step" | "toggle" | "cycle") {
                continue;
            }
            let drives = fields.get(Field::DRIVES);
            let native =
                drag == "track" && drives.is_empty() && tree.live(node)?.ty.name() == "slider";
            if !native && drives.is_empty() {
                continue;
            }
            let path = if native { "slider.value" } else { drives }.parse().ok()?;
            let leaf = Leaf { node, path };
            if matches!(doc.handle(node, path), Handle::Locked(_)) {
                return Some(Self::Blocked);
            }
            if matches!(action, "step" | "toggle" | "cycle") {
                return Some(Self::Activate(
                    leaf,
                    action.into(),
                    fields.get(Field::STEP).parse().unwrap_or(1.),
                ));
            }
            if action != "none" {
                continue;
            }
            let inverse = Affine::new(doc.world_affine(node).0).inverse();
            let local = inverse * point;
            if !local.is_finite() {
                return None;
            }
            let number = |name: &str| {
                doc.resolved(node, name.parse().ok()?)?
                    .as_f64()
                    .filter(|x| x.is_finite())
            };
            let value = doc.resolved(node, path)?.as_f64()?;
            let axis = match fields.get(Field::AXIS) {
                _ if native => Vec2::new(1., 0.),
                "y" => Vec2::new(0., 1.),
                "-x" => Vec2::new(-1., 0.),
                "-y" => Vec2::new(0., -1.),
                _ => Vec2::new(1., 0.),
            };
            let (mapping, jump) = if native {
                let width = number("size.w").unwrap_or(200.);
                let height = number("size.h").unwrap_or(24.);
                let min = number("slider.min").unwrap_or(0.);
                let max = number("slider.max").unwrap_or(1.);
                let step = number("slider.step").unwrap_or(0.);
                let shown = doc.presented_number(leaf).unwrap_or(value);
                let t = if max > min {
                    ((shown - min) / (max - min)).clamp(0., 1.)
                } else {
                    0.
                };
                (
                    Mapping::Slider {
                        width,
                        min,
                        max,
                        step,
                    },
                    !slider::thumb_hit(width, height, t, local),
                )
            } else if drag == "ring" {
                (
                    Mapping::Ring {
                        value,
                        angle: local.to_vec2().atan2(),
                    },
                    false,
                )
            } else if let (Some(origin), Some(scale)) =
                (number("track.origin"), number("track.scale"))
            {
                let min = number("track.min").unwrap_or(0.);
                let max = number("track.max").unwrap_or(0.);
                (
                    Mapping::Track {
                        origin,
                        scale,
                        min,
                        max,
                    },
                    true,
                )
            } else {
                (
                    Mapping::Relative {
                        start: local.to_vec2().dot(axis),
                        value,
                    },
                    false,
                )
            };
            let focus = Focus {
                world: composition::composition_of(tree, node),
                ..Default::default()
            };
            let unkeyed = resolver.view_values(&focus).is(Field::ANIMATE_KEYS, "off");
            let gesture = doc.begin_gesture(&[node]);
            if unkeyed {
                doc.unkeyed_gesture();
            }
            let mut drive = Drive {
                gesture,
                leaf,
                inverse,
                axis,
                mapping,
                last: point,
            };
            if jump {
                drive.preview(doc, local);
            }
            return Some(Self::Drive(drive));
        }
        // Capture the listener, not the painted child. A repeat row may
        // disappear or be replaced while the gesture changes the viewport.
        let listener = doc.listens_for(hit, "drag")?;
        // Explicit row handles (e.g. legend offsets) own their own drags.
        if ["transform2d.x", "transform2d.y"]
            .iter()
            .any(|field| matches!(doc.handle(hit, field.parse().unwrap()), Handle::Entry(_)))
        {
            return None;
        }
        let focus = Focus {
            world: composition::composition_of(tree, listener),
            ..Default::default()
        };
        let unkeyed = resolver.view_values(&focus).is(Field::ANIMATE_KEYS, "off");
        let gesture = doc.begin_gesture(&[listener]);
        if unkeyed {
            doc.unkeyed_gesture();
        }
        Some(Self::Action {
            listener,
            gesture,
            last: point,
            label: "drag".into(),
        })
    }

    pub fn update(&mut self, doc: &mut Store, point: Point, moved: bool) {
        match self {
            Self::Action {
                listener,
                gesture,
                last,
                label,
            } if point != *last && doc.active_gesture() == Some(*gesture) => {
                let local = Affine::new(doc.world_affine(*listener).0).inverse() * point;
                let delta = point - *last;
                if !local.is_finite() || !delta.is_finite() {
                    return;
                }
                *last = point;
                match doc.pointer_action(
                    *listener,
                    "drag",
                    [delta.x, delta.y, local.x, local.y, 0.],
                ) {
                    Ok(Some(name)) => *label = name,
                    Ok(None) => doc.cancel_gesture(),
                    Err(why) => {
                        doc.cancel_gesture();
                        log::warn!("Cannot preview drag: {why}");
                    }
                }
            }
            Self::Drive(drive) => drive.update(doc, point),
            Self::Activate(..) if moved => *self = Self::Blocked,
            _ => {}
        }
    }
    pub fn finish(self, doc: &mut Store, cancel: bool, now: u64) {
        match self {
            Self::Action { gesture, label, .. } if doc.active_gesture() == Some(gesture) => {
                if cancel {
                    doc.cancel_gesture();
                } else if let Some(Err(errors)) = doc.commit_gesture(label, Actor::Human, now) {
                    log::warn!("Cannot commit drag: {errors:?}");
                }
            }
            Self::Drive(drive) => drive.finish(doc, cancel, now),
            Self::Activate(Leaf { node, path }, kind, step) if !cancel => {
                let value = match (kind.as_str(), doc.resolved(node, path)) {
                    ("toggle", Some(Value::Bool(b))) => Value::Bool(!b),
                    ("step", Some(Value::Number(v))) => Value::Number(v + step),
                    ("cycle", Some(Value::Enum(v))) => {
                        let Some(options) =
                            path.facet.options(path.field).filter(|o| !o.is_empty())
                        else {
                            return;
                        };
                        let next = options
                            .iter()
                            .position(|&o| o == v)
                            .map_or(0, |i| (i + 1) % options.len());
                        Value::Enum(options[next].into())
                    }
                    _ => return,
                };
                if let Err(e) = doc.set_through_handle(
                    node,
                    path,
                    value,
                    format!("{kind} {path}"),
                    Actor::Human,
                    now,
                ) {
                    log::warn!("Cannot activate {node}.{path}: {e}");
                }
            }
            _ => {}
        }
    }
}
impl Drive {
    pub fn update(&mut self, doc: &mut Store, point: Point) {
        if self.last != point && doc.active_gesture() == Some(self.gesture) {
            self.last = point;
            self.preview(doc, self.inverse * point);
        }
    }

    fn preview(&mut self, doc: &mut Store, local: Point) {
        let x = local.to_vec2().dot(self.axis);
        let value = match self.mapping {
            Mapping::Ring {
                ref mut value,
                ref mut angle,
            } => {
                if local == Point::ORIGIN {
                    return;
                }
                let next = local.to_vec2().atan2();
                let delta = next - *angle;
                *value += delta.sin().atan2(delta.cos());
                *angle = next;
                *value
            }
            Mapping::Slider {
                width,
                min,
                max,
                step,
            } => {
                let t = (x / width.max(1.)).clamp(0., 1.);
                let mut value = min + t * (max - min);
                if step > 0. {
                    value = min + ((value - min) / step).round() * step;
                }
                doc.cancel_presentation(self.leaf);
                value.clamp(min.min(max), min.max(max))
            }
            Mapping::Track {
                origin,
                scale,
                min,
                max,
            } => {
                let value = origin + x * scale;
                if max > min {
                    value.clamp(min, max)
                } else {
                    value.max(min)
                }
            }
            Mapping::Relative { start, value } => value + (x - start),
        };
        let Leaf { node, path } = self.leaf;
        if value.is_finite()
            && doc.resolved(node, path).and_then(|v| v.as_f64()) != Some(value)
            && let Err(why) = doc.preview_target(node, path, Value::Number(value))
        {
            log::warn!("Cannot preview {node}.{path}: {why}");
        }
    }

    pub fn finish(self, doc: &mut Store, cancel: bool, now: u64) {
        if doc.active_gesture() != Some(self.gesture) {
            return;
        }
        if cancel {
            doc.cancel_gesture();
        } else if let Some(Err(errors)) =
            doc.commit_gesture(format!("set {}", self.leaf.path), Actor::Human, now)
        {
            log::warn!("Cannot commit drive: {errors:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iron_document::{LeafStruct, Op, OrderKey, TransactionInput, TypeId, facet, timeline_view};

    fn scene() -> (Store, NodeId) {
        let mut doc = Store::new();
        let id = doc.authored().next_id();
        doc.apply(TransactionInput {
            label: "page".into(),
            actor: Actor::Human,
            ts: 0,
            idempotency_key: None,
            exact: false,
            ops: vec![Op::Create {
                id,
                ty: TypeId::lookup("composition").unwrap(),
                parent: None,
                order: OrderKey::first(),
                facets: vec![
                    facet::Name::default().wrap(),
                    facet::Composition::default().wrap(),
                ],
            }],
        })
        .unwrap();
        (doc, id)
    }

    fn num(doc: &Store, node: NodeId, path: &str) -> f64 {
        doc.resolved(node, path.parse().unwrap())
            .unwrap()
            .as_f64()
            .unwrap()
    }

    #[test]
    fn slider_in_a_stack_previews_and_undoes_one_edit() {
        let (mut doc, page) = scene();
        doc.place_standard("slider", page, [70., 45.], Actor::Human)
            .unwrap();
        let id = doc
            .tree()
            .nodes()
            .find(|n| n.id.is_expanded() && n.ty.name() == "slider")
            .unwrap()
            .id;
        let world = Affine::new(doc.world_affine(id).0);
        let width = num(&doc, id, "size.w");
        let at = |t| world * Point::new(width * t, 12.);
        let level = |doc: &Store| num(doc, id, "slider.value");
        let mut drive = Control::begin(&mut doc, id, at(0.751)).unwrap();
        assert_eq!(level(&doc), 15.);
        drive.update(&mut doc, at(1.5), true);
        assert_eq!(level(&doc), 20.);
        drive.finish(&mut doc, false, 1);
        assert_eq!(level(&doc), 20.);
        doc.undo(2).unwrap().unwrap();
        assert_eq!(level(&doc), 10.);
        let drive = Control::begin(&mut doc, id, at(0.52)).unwrap();
        assert_eq!(level(&doc), 10.);
        drive.finish(&mut doc, true, 3);
    }

    #[test]
    fn ruler_descendant_scrubs_clock_and_cancels() {
        let (mut doc, page) = scene();
        let clock = doc.ensure_clock(page).unwrap();
        let mut last = None;
        timeline_view::sync(&mut doc, &mut last).unwrap();
        let pieces = timeline_view::pieces(&doc, last.unwrap().0);
        let ruler = pieces["ruler"];
        assert!(pickable(&doc, pieces["ruler bar"]));
        assert!(pickable(&doc, pieces["playhead grip"]));
        let origin = num(&doc, ruler, "track.origin");
        let scale = num(&doc, ruler, "track.scale");
        let at = |t| Point::new((t - origin) / scale, 10.);
        let time = |doc: &Store| num(doc, clock, "clock.t");
        let mut drive = Control::begin(&mut doc, pieces["ruler bar"], at(3.)).unwrap();
        assert!((time(&doc) - 3.).abs() < 1e-8);
        drive.update(&mut doc, at(-1.), true);
        assert_eq!(time(&doc), 0.);
        drive.update(&mut doc, at(7.), true);
        drive.finish(&mut doc, true, 1);
        assert_eq!(time(&doc), 0.);
    }

    #[test]
    fn component_ring_unwraps_and_step_obeys_click_slop() {
        let (mut doc, page) = scene();
        doc.place_standard("meter", page, [0., 0.], Actor::Human)
            .unwrap();
        let named = |doc: &Store, name: &str, expanded: bool| {
            doc.tree()
                .nodes()
                .find(|n| {
                    n.id.is_expanded() == expanded
                        && doc
                            .resolved(n.id, "name.text".parse().unwrap())
                            .and_then(|v| v.as_str().map(str::to_owned))
                            .as_deref()
                            == Some(name)
                })
                .unwrap()
                .id
        };
        let pivot = named(&doc, "pivot", false);
        let mut affords = facet::Affords::default();
        affords.style =
            iron_document::Slot::Const(Value::Str("drag: ring; drives: transform2d.rot".into()));
        doc.apply(TransactionInput {
            label: "ring".into(),
            actor: Actor::Human,
            ts: 0,
            idempotency_key: None,
            exact: false,
            ops: vec![Op::AddFacet {
                id: pivot,
                facet: affords.wrap(),
            }],
        })
        .unwrap();
        let pivot = named(&doc, "pivot", true);
        let needle = named(&doc, "needle", true);
        let old = num(&doc, pivot, "transform2d.rot");
        let m = Affine::new(doc.world_affine(pivot).0);
        let mut control = Control::begin(&mut doc, needle, m * Point::new(-1., 1.)).unwrap();
        control.update(&mut doc, m * Point::new(-1., -1.), true);
        control.finish(&mut doc, false, 1);
        assert!(
            (num(&doc, pivot, "transform2d.rot") - old - std::f64::consts::FRAC_PI_2).abs() < 1e-7
        );
        let step = || {
            Control::Activate(
                Leaf {
                    node: pivot,
                    path: "transform2d.rot".parse().unwrap(),
                },
                "step".into(),
                0.25,
            )
        };
        let mut click = step();
        let initial = num(&doc, pivot, "transform2d.rot");
        click.update(&mut doc, Point::ORIGIN, true);
        click.finish(&mut doc, false, 2);
        assert_eq!(num(&doc, pivot, "transform2d.rot"), initial);
        step().finish(&mut doc, false, 3);
        assert!((num(&doc, pivot, "transform2d.rot") - initial - 0.25).abs() < 1e-7);
    }
}

/// The cell of a table under a point in its space: its box takes a press, not
/// only its words.
pub fn cell(doc: &Store, hit: NodeId, at: Point) -> NodeId {
    let Some(grid) = doc.table_grid(hit) else {
        return hit;
    };
    let track = |tracks: &[(f64, f64)], x: f64| tracks.iter().position(|&(start, size)| (start..start + size).contains(&x));
    let (Some(col), Some(row)) = (track(&grid.columns, at.x), track(&grid.rows, at.y)) else {
        return hit;
    };
    let covers = |start: usize, span: usize, i: usize| (start..start + span.max(1)).contains(&i);
    let cell = grid.cells.iter().find(|c| covers(c.col, c.span_x, col) && covers(c.row, c.span_y, row));
    cell.map_or(hit, |c| c.id)
}

pub fn point_editable(doc: &Store, id: NodeId) -> bool {
    let chain = contexts::chain_of(doc.tree(), id);
    !chain.is_empty()
        && doc
            .resolver()
            .values(&chain, chain.len() - 1)
            .is(Field::EDIT, "points")
}

pub fn movable(doc: &Store, id: NodeId) -> bool {
    let chain = contexts::chain_of(doc.tree(), id);
    if chain.is_empty() {
        return false;
    }
    let fields = doc.resolver().values(&chain, chain.len() - 1);
    fields.source(Field::DRAG).is_none() || !fields.is(Field::DRAG, "none")
}

/// Use the document's context rules for both hover and press. An explicit
/// repeated-item handle must stay reachable inside its component.
pub fn target(
    doc: &Store,
    hit: NodeId,
    selected: &[NodeId],
    deep: bool,
    enter: bool,
) -> Option<NodeId> {
    let tree = doc.tree();
    let chain = contexts::chain_of(tree, hit);
    if chain.is_empty() {
        return None;
    }
    let r = doc.resolver();
    if ["transform2d.x", "transform2d.y"]
        .iter()
        .any(|k| matches!(doc.handle(hit, k.parse().unwrap()), Handle::Entry(_)))
    {
        return Some(hit);
    }
    let open = |i: usize| {
        selected.iter().any(|&id| {
            let ancestry = contexts::chain_of(tree, id);
            ancestry.len() > i + 1 && ancestry.starts_with(&chain[..=i])
        })
    };
    let mut i = iron_document::interaction::target(&r, &chain, &open, false);
    let normal = r.values(&chain, i);
    if deep && !normal.is(Field::SELECTION, "modifier") && !normal.is(Field::SELECT, "closed") {
        i = chain.len() - 1;
    } else if enter
        && selected.contains(&chain[i])
        && i + 1 < chain.len()
        && !normal.is(Field::SELECT, "closed")
        && !normal.is(Field::ENTER, "open")
    {
        let inner = iron_document::interaction::enter(&r, &chain, i);
        if r.values(&chain, inner).selectable() {
            i = inner;
        }
    }
    let fields = r.values(&chain, i);
    (fields.selectable() || fields.source(Field::SELECT).is_none()).then_some(chain[i])
}
