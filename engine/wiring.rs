//! Components on the canvas: the pins of a selected one and the lines between
//! them, ports plugged onto one another, and controls. The document decides
//! what may connect and writes it; this finds what is under the pointer and
//! draws it. Distances are panel pixels, `v.dpr` of them to a CSS pixel.
use crate::{View, boxes::Boxes, interaction, select, snap::Snap};
use iron_document::{
    DragHandle, FacetKind, LeafPath, NodeId, Plugging, Store, TypeId, Value, Version, author, composition,
    contexts::Field,
    expand,
    facet::{Anchor, Name, Port},
    machine,
    plug::{self, PortAnchor},
    types::Type,
};
use kurbo::{Affine, BezPath, Circle, Point, Rect, RoundedRect, Shape, Vec2};

type Color = [f32; 4];
const TEAL: Color = [0.05, 0.72, 0.58, 1.];
const VIOLET: Color = [0.49, 0.30, 1., 1.];
const GHOST: Color = [0.66, 0.55, 1., 1.];
pub const WHITE: Color = [1.; 4];
const GREY: Color = [0.35, 0.35, 0.42, 1.];
const REST: Color = [0.45, 0.55, 0.75, 0.85];
const BLUE: Color = [0.05, 0.6, 1., 1.];

/// Between pins, and from the box's top to the first.
const PIN_STEP: f64 = 20.;
const PIN_TOP: f64 = 14.;
const PIN_HIT: f64 = 9.;
const PORT_HIT: f64 = 9.;
/// How far a dragged port jumps onto another.
const PLUG_REACH: f64 = 24.;
/// Half the length and thickness of a joint's handle, and its middle's radius.
const JOINT: [f64; 3] = [26., 10., 8.];
/// A control's name shows when the pointer is this near.
const NEAR: f64 = 52.;
const ARM: f64 = 34.;

const RED: Color = [0.9, 0.24, 0.22, 1.];

/// Something drawn over a view, in its pixels, beside the selection's box.
#[derive(Clone, PartialEq)]
pub struct Mark {
    pub path: BezPath,
    pub fill: Option<Color>,
    /// Width, colour, and whether it is dashed.
    pub stroke: Option<(f64, Color, bool)>,
    /// Drawn only inside it.
    pub within: Option<Rect>,
}

pub fn filled(shape: impl Shape, fill: Color) -> Mark {
    Mark { path: shape.to_path(0.1), fill: Some(fill), stroke: None, within: None }
}
pub fn drawn(shape: impl Shape, width: f64, color: Color, dashed: bool) -> Mark {
    Mark { path: shape.to_path(0.1), fill: None, stroke: Some((width, color, dashed)), within: None }
}

/// A name's outline and width.
pub fn words(text: &str, size: f64) -> (BezPath, f64) {
    let style = iron_text::TextStyle { size: size as f32, weight: 550., ..Default::default() };
    let l = iron_text::engine().layout(text, &style, &[], None);
    ((*l.outline).clone(), l.width)
}

fn name(doc: &Store, id: NodeId, other: &str) -> String {
    let text = doc.tree().get::<Name>(id).and_then(|n| n.text.constant());
    text.and_then(|v| v.as_str()).unwrap_or(other).to_owned()
}

/// A setting of a component, or an output with no place on its picture, on its
/// box's edge: inputs on the left, outputs on the right.
#[derive(Clone, PartialEq)]
pub struct Pin {
    owner: NodeId,
    /// A main's port spec, or an instance's own port.
    port: NodeId,
    name: String,
    out: bool,
    main: bool,
    at: Point,
}

#[derive(Clone, PartialEq)]
pub struct Plugged {
    pub port: PortAnchor,
    space: Affine,
    at: Point,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    A,
    B,
    Middle,
}

/// Two connected ports on one spot. `a`'s side of its handle is along `axis`.
#[derive(Clone, PartialEq)]
pub struct Joint {
    a: Plugged,
    b: Plugged,
    axis: Vec2,
    pub part: Option<Part>,
}

impl Joint {
    /// The port its held side pulls off, or, held by the middle, the loose
    /// end that carries it (`Ok`) or the rigid part to move (`Err`).
    pub fn pulls(&self) -> Option<&Plugged> {
        match self.part? {
            Part::A => Some(&self.a),
            Part::B => Some(&self.b),
            Part::Middle => None,
        }
    }
    pub fn carried(&self, doc: &Store) -> Result<NodeId, NodeId> {
        match (self.a.port.follow, self.b.port.follow) {
            (true, true) => {
                let held = self.a.port.connection.and_then(|c| plug::held_end(doc.tree(), c));
                let b = held == Some(self.b.port.outer);
                Ok(if b { self.b.port.anchor } else { self.a.port.anchor })
            }
            (false, _) => Err(self.a.port.body),
            _ => Err(self.b.port.body),
        }
    }
}

/// What is under the pointer, ahead of the shapes there.
#[derive(Clone, PartialEq)]
pub enum Hot {
    Pin(Pin),
    /// A control, by its middle or name, or by the end that turns it.
    Control(NodeId, bool),
    Joint(Joint),
    Port(Plugged),
}

impl Hot {
    pub fn cursor(&self) -> Option<&'static str> {
        match self {
            Hot::Pin(_) => Some("crosshair"),
            Hot::Control(_, turn) => Some(if *turn { "rotate:0" } else { "move" }),
            Hot::Joint(j) => j.part.map(|_| "grab"),
            Hot::Port(_) => Some("grab"),
        }
    }
    /// Whether the shape beneath is out of reach.
    pub fn covers(&self) -> bool {
        self.cursor().is_some()
    }
}

/// A view as this module sees it.
pub struct Look<'a> {
    pub doc: &'a Store,
    pub boxes: &'a Boxes,
    pub v: &'a View,
    pub selected: &'a [NodeId],
    pub deep: bool,
    pub hidden: bool,
    pub hovered: Option<NodeId>,
}

/// A component's tag above its box: a main's four diamonds or an instance's
/// one, and its name.
fn tag(out: &mut Vec<Mark>, at: Point, main: bool, name: &str, k: f64) {
    let [size, pad, icon] = [11., 4., 9.].map(|x| x * k);
    let (text, w) = words(name, size);
    let high = size + 2. * pad;
    let r = Rect::new(at.x, at.y - high - 2. * k, at.x + pad * 3. + icon + w, at.y - 2. * k);
    out.push(filled(RoundedRect::from_rect(r, 3. * k), if main { VIOLET } else { GHOST }));
    let c = Point::new(r.x0 + pad + icon / 2., r.y0 + high / 2.);
    let diamond = |c: Point, r: f64| {
        let mut p = BezPath::new();
        p.move_to((c.x, c.y - r));
        p.line_to((c.x + r, c.y));
        p.line_to((c.x, c.y + r));
        p.line_to((c.x - r, c.y));
        p.close_path();
        p
    };
    if main {
        let r = icon * 0.22;
        for (x, y) in [(0., -1.), (1., 0.), (0., 1.), (-1., 0.)] {
            out.push(filled(diamond(c + Vec2::new(x, y) * (r * 1.1), r), WHITE));
        }
    } else {
        out.push(drawn(diamond(c, icon * 0.45), 1.2 * k, WHITE, false));
    }
    out.push(filled(Affine::translate((r.x0 + pad * 2. + icon, r.y0 + pad)) * text, WHITE));
}

/// The frame a view wears while a drag there would record keys.
pub fn recording(v: &View) -> Vec<Mark> {
    let k = v.dpr;
    let r = Rect::new(0., 0., v.rect[2] as f64, v.rect[3] as f64);
    let (text, w) = words("Auto-keyframe", 11. * k);
    let chip = Rect::from_origin_size((8. * k, 8. * k), (w + 10. * k, 21. * k));
    vec![
        drawn(r.inset(-1.5 * k), 3. * k, RED, false),
        filled(RoundedRect::from_rect(chip, 4. * k), RED),
        filled(Affine::translate((13. * k, 13. * k)) * text, WHITE),
    ]
}

/// An instance's input shows when its author says so, or once it is connected,
/// bound or changed.
fn shows(doc: &Store, spec: NodeId, entity: NodeId, port: NodeId, name: &str) -> bool {
    let tree = doc.tree();
    let Some(p) = tree.get::<Port>(spec) else { return true };
    let connected = plug::connection_of(tree, port).is_some();
    match p.show.constant().and_then(|v| v.as_str()) {
        Some("pin") => true,
        Some("settings") => connected,
        _ => {
            let path = LeafPath::new(FacetKind::Args, name).ok();
            let changed = path.and_then(|path| tree.leaf(entity, path)).is_some_and(|slot| {
                slot.expr().is_some()
                    || slot.constant().zip(p.signal.constant()).is_some_and(|(v, default)| match (v, default) {
                        (Value::Number(a), Value::Number(b)) => !(a == b || a.is_nan() && b.is_nan()),
                        (a, b) => a.as_str().zip(b.as_str()).map_or(a != b, |(x, y)| x != y),
                    })
            });
            connected || changed
        }
    }
}

impl Look<'_> {
    /// The compositions the view shows, and where on its page.
    fn spaces(&self) -> Vec<(NodeId, Affine)> {
        let tree = self.doc.tree();
        let boards = composition::embeds_in(tree, self.v.page).into_iter().filter_map(|e| {
            let c = composition::embedded(tree, e)?;
            let flat = composition::dims(tree, c) == Some(composition::Dims::Two);
            flat.then(|| (c, Affine::new(self.doc.world_affine(e).0)))
        });
        std::iter::once((self.v.page, Affine::IDENTITY)).chain(boards).collect()
    }

    fn place(&self, id: NodeId) -> Option<Affine> {
        Some(self.v.transform * select::placed(self.doc, id, self.v.page)?)
    }

    fn pins(&self, owner: NodeId, all: bool) -> (Vec<Pin>, usize) {
        self.pins_of(owner, all).unwrap_or_default()
    }

    /// A component's pins, `all` of an instance's inputs or those that show,
    /// and how many do not.
    fn pins_of(&self, owner: NodeId, all: bool) -> Option<(Vec<Pin>, usize)> {
        let (doc, tree, k) = (self.doc, self.doc.tree(), self.v.dpr);
        let main = expand::main_definition(tree, owner);
        let entity = if main.is_some() { None } else { Some(expand::use_entity(tree, owner)?) };
        let def = main.or_else(|| expand::linked_definition(tree, entity?))?;
        let r = self.place(owner)?.transform_rect_bbox(self.boxes.get(doc, owner)?);
        let machines = machine::machines(tree, def);
        let state = |name: &str| machines.iter().any(|(_, port)| *port == name);
        let (mut pins, mut rows, mut folded) = (Vec::new(), [0, 0], 0);
        for (spec, name, dir, placed) in author::ports_of(tree, def) {
            let out = dir == "out";
            let mut pin = Pin { owner, port: spec, name, out, main: main.is_some(), at: Point::ZERO };
            if placed {
                // A main's placed port links from where it sits. An instance's plugs.
                let marks = |&n: &NodeId| {
                    let port = tree.get::<Anchor>(n).and_then(|a| a.port.constant()).and_then(|v| v.as_ref());
                    port == Some(spec)
                };
                if let Some(m) = main.and_then(|_| tree.descendants(owner).into_iter().find(marks)) {
                    pin.at = self.place(m)? * Point::ORIGIN;
                    pins.push(pin);
                }
                continue;
            }
            match entity {
                // A state input drives its machine. No part of a main reads it.
                None if state(&pin.name) => continue,
                None => {}
                Some(e) => {
                    let Some(port) = NodeId::expanded(e, spec) else { continue };
                    pin.port = port;
                    if !all && !out && !shows(doc, spec, e, port, &pin.name) {
                        folded += usize::from(!state(&pin.name));
                        continue;
                    }
                }
            }
            let row = &mut rows[usize::from(out)];
            pin.at = Point::new(if out { r.x1 } else { r.x0 }, r.y0 + (PIN_TOP + PIN_STEP * *row as f64) * k);
            *row += 1;
            pins.push(pin);
        }
        Some((pins, folded))
    }

    /// The other components a line can land on.
    fn others(&self, owner: NodeId) -> Vec<NodeId> {
        let tree = self.doc.tree();
        let Some(page) = composition::composition_of(tree, owner) else { return vec![] };
        let kind = TypeId::lookup("use").expect("registered");
        let mut out = tree.children(page).to_vec();
        out.retain(|&n| n != owner && tree.ty_of(n) == Some(kind) && expand::main_definition(tree, n).is_none());
        out
    }

    /// From each of a component's pins to what it is connected to, or, dashed
    /// from a main's, to the parts that read it.
    fn lines(&self, owner: NodeId, pins: &[Pin]) -> Vec<(Point, Point, bool)> {
        let tree = self.doc.tree();
        let mut out = Vec::new();
        let mut far: Option<Vec<Pin>> = None;
        for pin in pins {
            if pin.main {
                for n in tree.descendants(owner) {
                    let reads = tree.facets_of(n).any(|f| {
                        let expr = |field| f.get(field).and_then(|s| s.expr());
                        f.field_names()
                            .into_iter()
                            .filter_map(expr)
                            .any(|e| e.deps().iter().any(|d| d.node == pin.port))
                    });
                    if let Some(m) = self.place(n).filter(|_| reads) {
                        out.push((pin.at, m * Point::ORIGIN, true));
                    }
                }
            } else if let Some((_, partner)) = plug::connection_of(tree, pin.port) {
                let far = far.get_or_insert_with(|| self.others(owner).into_iter().flat_map(|o| self.pins(o, false).0).collect());
                out.extend(far.iter().find(|p| p.port == partner).map(|p| (pin.at, p.at, false)));
            }
        }
        out
    }

    /// The one component whose pins show.
    fn wired(&self) -> Option<NodeId> {
        let &[id] = self.selected else { return None };
        (!self.v.page.is_session() && !self.v.policy.is(Field::COMPONENT, "off")).then_some(id)
    }

    /// Whether a node is a component's main, and what to call it: a main by its
    /// component's name, an instance by its own.
    fn component(&self, id: NodeId) -> Option<(bool, String)> {
        let tree = self.doc.tree();
        let main = expand::main_definition(tree, id);
        if let Some(def) = main {
            return Some((true, name(self.doc, def, "component")));
        }
        let entity = expand::use_entity(tree, id)?;
        let def = expand::linked_definition(tree, entity)?;
        let other = name(self.doc, id, &name(self.doc, def, "component"));
        Some((false, name(self.doc, entity, &other)))
    }

    fn controls(&self) -> Vec<(NodeId, Affine)> {
        let tree = self.doc.tree();
        let empty = TypeId::lookup("empty").expect("registered");
        let mut out = Vec::new();
        for (page, space) in self.spaces() {
            let mut ids = tree.nodes_of_type_in(page, empty);
            ids.sort_unstable();
            for id in ids {
                let port = tree.has(id, FacetKind::Anchor);
                let selected = self.selected.contains(&id);
                if port || self.hidden && !selected || composition::composition_of(tree, id) != Some(page) {
                    continue;
                }
                if selected || interaction::target(self.doc, id, self.selected, false, false) == Some(id) {
                    out.push((id, self.v.transform * space * Affine::new(self.doc.world_affine(id).0)));
                }
            }
        }
        out
    }

    /// Where a control is, the end that turns it, and its name's tag.
    fn handles(&self, id: NodeId, m: Affine) -> (Point, Point, Rect) {
        let k = self.v.dpr;
        let at = m * Point::ORIGIN;
        let up = m * Point::new(0., -1.) - at;
        let width = words(&name(self.doc, id, "Control"), 11. * k).1;
        let tag = Rect::new(at.x + 16. * k, at.y - 22. * k, at.x + 26. * k + width, at.y - 3. * k);
        (at, at + up / up.hypot().max(1e-9) * (ARM * k), tag)
    }

    fn ports(&self) -> Vec<Plugged> {
        let place = |(page, space): (NodeId, Affine)| {
            let at = move |p: &PortAnchor| self.v.transform * space * Point::new(p.world[0], p.world[1]);
            let ports = self.doc.port_anchors(page).into_iter();
            ports.map(move |port| Plugged { at: at(&port), port, space })
        };
        self.spaces().into_iter().flat_map(place).collect()
    }

    /// The port nearest a point, if a press there would take what it is on.
    fn port_at(&self, ports: &[Plugged], at: Point, reach: f64) -> Option<Plugged> {
        let near = ports.iter().filter(|p| !p.port.sealed && p.at.distance(at) <= reach);
        // Of two on one spot, the one in front, as for shapes.
        let depth = |p: &Plugged| {
            let tree = self.doc.tree();
            let page = p.port.composition?;
            tree.children(page).iter().position(|&c| c == p.port.body)
        };
        let far = |p: &Plugged| p.at.distance(at) - 1e-3 * depth(p).unwrap_or(0) as f64;
        let reached = |p: &&Plugged| {
            self.deep || interaction::target(self.doc, p.port.anchor, self.selected, false, false) == Some(p.port.body)
        };
        near.filter(reached).min_by(|a, b| far(a).total_cmp(&far(b))).cloned()
    }

    /// Pins and controls, which come before the selection's own handles.
    pub fn over(&self, at: Point) -> Option<Hot> {
        let k = self.v.dpr;
        let near = |p: &Pin| p.at.distance(at);
        let pins = self.wired().map(|id| self.pins(id, false).0).unwrap_or_default();
        let pin = pins.into_iter().filter(|p| near(p) <= PIN_HIT * k).min_by(|a, b| near(a).total_cmp(&near(b)));
        if let Some(pin) = pin {
            return Some(Hot::Pin(pin));
        }
        if self.deep {
            return None;
        }
        self.controls().into_iter().rev().find_map(|(id, m)| {
            let (middle, tip, tag) = self.handles(id, m);
            if self.selected.contains(&id) && tip.distance(at) <= 10. * k {
                return Some(Hot::Control(id, true));
            }
            let held = middle.distance(at) <= 12. * k || tag.contains(at) && self.named(id, middle, tag, at);
            held.then_some(Hot::Control(id, false))
        })
    }

    fn named(&self, id: NodeId, middle: Point, tag: Rect, at: Point) -> bool {
        self.selected.contains(&id) || middle.distance(at) <= NEAR * self.v.dpr || tag.contains(at)
    }

    /// Ports and joints, which come after them and before the shapes.
    pub fn under(&self, at: Point) -> Option<Hot> {
        let k = self.v.dpr;
        let ports = self.ports();
        if ports.is_empty() {
            return None;
        }
        let joint = self.port_at(&ports, at, JOINT[0] * k).and_then(|a| {
            let partner = a.port.partner?;
            let b = ports.iter().find(|b| b.port.outer == partner && b.port.anchor != a.port.anchor)?.clone();
            // Along the way the port faces, `a`'s side toward its own part.
            let facing = Vec2::new(a.port.facing.cos(), a.port.facing.sin());
            let middle = |p: &Plugged| self.doc.extent(p.port.body).map(|r| r.center());
            let away = middle(&a).zip(middle(&b)).is_some_and(|(p, q)| facing.dot(p - q) < 0.);
            let mut j = Joint { axis: if away { -facing } else { facing }, a, b, part: None };
            let (c, axis) = self.lie(&j);
            let (along, off) = ((at - c).dot(axis), (at - c).cross(axis).abs());
            if off <= (JOINT[1] + 2.) * k && along.abs() <= (JOINT[0] + 2.) * k {
                j.part = Some(match along {
                    t if t.abs() <= JOINT[2] * k => Part::Middle,
                    t if t > 0. => Part::A,
                    _ => Part::B,
                });
            }
            Some(Hot::Joint(j))
        });
        joint.or_else(|| self.port_at(&ports, at, PORT_HIT * k).map(Hot::Port))
    }

    fn lie(&self, j: &Joint) -> (Point, Vec2) {
        let along = self.v.transform * j.a.space * (j.a.at_world() + j.axis) - j.a.at;
        (j.a.at, along / along.hypot().max(1e-9))
    }

    /// Everything of this module's in the view.
    pub fn marks(&self, hot: Option<&Hot>, pointer: Option<Point>, busy: bool) -> Vec<Mark> {
        let k = self.v.dpr;
        let mut out = Vec::new();
        for (id, m) in self.controls() {
            let (at, tip, tag) = self.handles(id, m);
            let selected = self.selected.contains(&id);
            let hot = selected || pointer.is_some_and(|p| self.named(id, at, tag, p));
            let c = if hot { BLUE } else { REST };
            out.push(filled(Circle::new(at, 7. * k), [1., 1., 1., 0.9]));
            out.push(drawn(Circle::new(at, 7. * k), 1.5 * k, c, false));
            let y = (tip - at) / ARM;
            let x = Vec2::new(-y.y, y.x);
            let mut cross = BezPath::new();
            cross.move_to(at - x * 11.);
            cross.line_to(at + x * 22.);
            cross.move_to(at - y * 11.);
            cross.line_to(tip);
            out.push(drawn(cross, k, c, false));
            if selected {
                out.push(filled(Circle::new(tip, 4. * k), c));
            }
            if hot {
                out.push(filled(RoundedRect::from_rect(tag, 3. * k), c));
                let text = words(&name(self.doc, id, "Control"), 11. * k).0;
                out.push(filled(Affine::translate((tag.x0 + 5. * k, tag.y0 + 4. * k)) * text, WHITE));
            }
        }
        let named = !self.v.policy.is(Field::COMPONENT, "off");
        let hovered = self.hovered.filter(|h| !self.selected.contains(h));
        for &id in self.selected.iter().chain(&hovered).filter(|_| named) {
            if let Some((main, name)) = self.component(id)
                && let Some((m, r)) = self.place(id).zip(self.boxes.get(self.doc, id))
            {
                tag(&mut out, m.transform_rect_bbox(r).origin(), main, &name, k);
            }
            // A port's anchor points the way the port faces.
            if self.doc.tree().has(id, FacetKind::Anchor)
                && let Some(m) = self.place(id)
            {
                let at = m * Point::ORIGIN;
                let way = m * Point::new(1., 0.) - at;
                let (way, end) = (way / way.hypot().max(1e-9), 22. * k);
                let side = Vec2::new(-way.y, way.x) * (4. * k);
                let mut arrow = BezPath::new();
                arrow.move_to(at);
                arrow.line_to(at + way * end);
                arrow.move_to(at + way * (end - 5. * k) + side);
                arrow.line_to(at + way * end);
                arrow.line_to(at + way * (end - 5. * k) - side);
                out.push(drawn(arrow, 1.5 * k, TEAL, false));
            }
        }
        if let Some(owner) = self.wired().filter(|_| !busy) {
            let (pins, folded) = self.pins(owner, false);
            for (a, b, link) in self.lines(owner, &pins) {
                out.push(drawn(noodle(a, b), 1.5 * k, if link { VIOLET } else { TEAL }, link));
            }
            for p in &pins {
                p.draw(&mut out, false, k);
            }
            if folded > 0
                && let Some(m) = self.place(owner).zip(self.boxes.get(self.doc, owner))
            {
                let r = m.0.transform_rect_bbox(m.1);
                let row = pins.iter().filter(|p| !p.out && !p.main).count();
                let (x, y) = (r.x0, r.y0 + (PIN_TOP + PIN_STEP * row as f64) * k);
                let (text, w) = words(&format!("+{folded} more"), 10. * k);
                let pill = RoundedRect::new(x - w - 18. * k, y - 8. * k, x - 4. * k, y + 8. * k, 8. * k);
                out.push(filled(pill, WHITE));
                out.push(drawn(pill, k, TEAL, false));
                out.push(filled(Affine::translate((x - w - 11. * k, y - 6. * k)) * text, GREY));
            }
        }
        match hot {
            Some(Hot::Joint(j)) => self.draw_joint(j, &mut out),
            Some(Hot::Port(p)) => {
                ring(&mut out, p.at, 6., 2., 0.22, k);
                out.push(filled(Circle::new(p.at, 2.5 * k), TEAL));
            }
            _ => {}
        }
        out
    }

    /// A pill along the joint, a half on each part's side, round a circle.
    fn draw_joint(&self, j: &Joint, out: &mut Vec<Mark>) {
        let k = self.v.dpr;
        let (c, axis) = self.lie(j);
        let at = Affine::translate(c.to_vec2()) * Affine::rotate(axis.atan2());
        let [h, w, r] = JOINT.map(|x| x * k);
        let pill = at * RoundedRect::new(-h, -w, h, w, w).to_path(0.1);
        out.push(filled(pill.clone(), [0.96, 0.96, 0.975, 0.97]));
        for (part, sign) in [(Part::A, 1.), (Part::B, -1.)] {
            if j.part == Some(part) {
                let half = RoundedRect::new(0., -w, h, w, (0., w, w, 0.)).to_path(0.1);
                out.push(filled(at * Affine::scale_non_uniform(sign, 1.) * half, [TEAL[0], TEAL[1], TEAL[2], 0.18]));
            }
            for (x, y) in [12., 19.].into_iter().flat_map(|x| [-5., 0., 5.].map(|y| (x, y))) {
                let dot = Circle::new(at * Point::new(sign * x * k, y * k), 1.6 * k);
                out.push(filled(dot, [0.72, 0.73, 0.78, 1.]));
            }
        }
        out.push(drawn(pill, k, [0.78, 0.79, 0.84, 1.], false));
        let r = if j.part == Some(Part::Middle) { r + 1.5 * k } else { r };
        for (r, color) in [(r, TEAL), (r * 0.62, WHITE), (r * 0.32, TEAL)] {
            out.push(filled(Circle::new(c, r), color));
        }
    }
}

impl Plugged {
    fn at_world(&self) -> Point {
        Point::new(self.port.world[0], self.port.world[1])
    }
}

impl Pin {
    fn draw(&self, out: &mut Vec<Mark>, hot: bool, k: f64) {
        let dot = Circle::new(self.at, if hot { 6. } else { 4.5 } * k);
        out.push(filled(dot, WHITE));
        out.push(drawn(dot, 1.5 * k, if self.out { VIOLET } else { TEAL }, false));
        let (text, w) = words(&self.name, 10. * k);
        let x = if self.out { self.at.x + 8. * k } else { self.at.x - 8. * k - w };
        out.push(filled(Affine::translate((x, self.at.y - 6. * k)) * text, GREY));
    }
}

fn ring(out: &mut Vec<Mark>, at: Point, r: f64, width: f64, halo: f32, k: f64) {
    if halo > 0. {
        out.push(filled(Circle::new(at, (r + 5.) * k), [TEAL[0], TEAL[1], TEAL[2], halo]));
    }
    out.push(filled(Circle::new(at, r * k), WHITE));
    out.push(drawn(Circle::new(at, r * k), width * k, TEAL, false));
}

/// A line's curve, leaving and arriving level.
fn noodle(a: Point, b: Point) -> BezPath {
    let d = Vec2::new(((b.x - a.x).abs() * 0.5).max(30.).copysign(b.x - a.x), 0.);
    let mut p = BezPath::new();
    p.move_to(a);
    p.curve_to(a + d, b - d, b);
    p
}

enum End {
    Pin(Pin),
    /// Of the main the line is from.
    Part(NodeId),
}

/// A line being drawn from a pin.
pub struct Link {
    from: Pin,
    at: Point,
    /// The pins it could land on.
    ends: Vec<Pin>,
    end: Option<End>,
}

pub enum Linked {
    Nothing,
    /// Connect these, as this step.
    Connect(NodeId, NodeId, String),
    /// The shell asks how the port drives the part.
    Ask { spec: NodeId, part: NodeId },
}

impl Link {
    pub fn begin(look: &Look, from: Pin) -> Self {
        let tree = look.doc.tree();
        let ty = |p: NodeId| {
            let named = tree.get::<Port>(p).and_then(|x| x.datatype.constant()).and_then(|v| v.as_str());
            named.and_then(|t| Type::parse(t).ok()).unwrap_or(Type::ANY)
        };
        let fits = |p: &Pin| {
            let (a, b) = if from.out { (&from, p) } else { (p, &from) };
            p.out != from.out && ty(a.port).feeds(&ty(b.port)).is_ok()
        };
        let others = if from.main { vec![] } else { look.others(from.owner) };
        let ends = others.into_iter().flat_map(|o| look.pins(o, true).0).filter(fits).collect();
        Self { at: from.at, from, ends, end: None }
    }

    /// `hit` is the shape under the pointer.
    pub fn drag(&mut self, look: &Look, at: Point, hit: Option<NodeId>) {
        self.at = at;
        self.end = if self.from.main {
            hit.filter(|&n| look.doc.tree().is_ancestor(self.from.owner, n)).map(End::Part)
        } else {
            let far = |p: &&Pin| p.at.distance(at);
            let near = self.ends.iter().filter(|p| far(p) <= PIN_HIT * 2.5 * look.v.dpr);
            near.min_by(|a, b| far(a).total_cmp(&far(b))).cloned().map(End::Pin)
        };
    }

    pub fn marks(&self, look: &Look) -> Vec<Mark> {
        let k = look.v.dpr;
        let mut out = Vec::new();
        for p in &self.ends {
            p.draw(&mut out, false, k);
        }
        let mut to = self.at;
        match &self.end {
            Some(End::Pin(p)) => {
                p.draw(&mut out, true, k);
                to = p.at;
            }
            Some(End::Part(n)) => {
                if let Some((m, r)) = look.place(*n).zip(look.boxes.get(look.doc, *n)) {
                    out.push(drawn(m * r.to_path(0.1), 1.5 * k, VIOLET, false));
                }
            }
            None => {}
        }
        let main = self.from.main;
        out.push(drawn(noodle(self.from.at, to), 1.5 * k, if main { VIOLET } else { TEAL }, main));
        self.from.draw(&mut out, true, k);
        out
    }

    pub fn finish(self) -> Linked {
        match self.end {
            None => Linked::Nothing,
            Some(End::Part(part)) => Linked::Ask { spec: self.from.port, part },
            Some(End::Pin(to)) => {
                let (a, b) = if self.from.out { (self.from.port, to.port) } else { (to.port, self.from.port) };
                Linked::Connect(a, b, format!("connect {} to {}", self.from.name, to.name))
            }
        }
    }
}

/// A port on its way onto another.
pub struct Plug {
    plugging: Plugging,
    into: Affine,
    offset: Vec2,
    at: Point,
    targets: Vec<PortAnchor>,
    target: Option<PortAnchor>,
}

impl Plug {
    /// `at` is on the view's page.
    pub fn begin(doc: &mut Store, port: &Plugged, at: Point) -> Result<Self, String> {
        let into = port.space.inverse();
        let plugging = doc.begin_plug(port.port.anchor, port.port.body)?;
        let from = Point::new(plugging.from.world[0], plugging.from.world[1]);
        Ok(Self { offset: from - into * at, plugging, into, at: from, targets: vec![], target: None })
    }

    pub fn drag(&mut self, doc: &mut Store, v: &View, at: Point) {
        let q = self.into * at + self.offset;
        let place = |t: &PortAnchor| Point::new(t.world[0], t.world[1]);
        let zoom = (v.transform * self.into.inverse()).determinant().abs().sqrt();
        let reach = PLUG_REACH * v.dpr / zoom.max(1e-9);
        self.targets = doc.plug_targets(&self.plugging);
        let near = self.targets.iter().filter(|t| place(t).distance(q) <= reach);
        self.target = near.min_by(|a, b| place(a).distance(q).total_cmp(&place(b).distance(q))).cloned();
        self.at = self.target.as_ref().map_or(q, place);
        doc.plug_drag(&self.plugging, [q.x, q.y], self.target.as_ref());
    }

    pub fn marks(&self, v: &View) -> Vec<Mark> {
        let k = v.dpr;
        let m = v.transform * self.into.inverse();
        let mut out = Vec::new();
        for t in &self.targets {
            let on = self.target.as_ref().is_some_and(|s| s.anchor == t.anchor);
            let (r, width, halo) = if on { (8., 2.5, 0.3) } else { (4.5, 1.5, 0.) };
            ring(&mut out, m * Point::new(t.world[0], t.world[1]), r, width, halo, k);
        }
        out.push(filled(Circle::new(m * self.at, 3.5 * k), TEAL));
        out
    }

    pub fn finish(self, doc: &mut Store, cancel: bool) -> Result<(), String> {
        if cancel {
            doc.cancel_plug(self.plugging);
            return Ok(());
        }
        doc.finish_plug(self.plugging, self.target).map(|_| ())
    }
}

/// Carry a joint of two loose ends. `at` is on the view's page.
pub fn carry(doc: &mut Store, v: &View, anchor: NodeId, at: Point) -> Option<DragHandle> {
    let at = select::placed(doc, anchor, v.page)?.inverse() * at;
    doc.begin_gesture(&[anchor]);
    Some(doc.begin_drag(anchor, [at.x, at.y]))
}

/// A standard component on its way out of the Library.
pub fn ghost(key: &str, at: Point, k: f64) -> Vec<Mark> {
    let r = Rect::from_origin_size(at, (110. * k, 70. * k));
    let entry = iron_document::standard::ENTRIES.iter().find(|e| e.key == key);
    let (text, w) = words(entry.map_or(key, |e| e.name), 11. * k);
    let chip = Rect::new(at.x, at.y - 21. * k, at.x + w + 8. * k, at.y - 2. * k);
    vec![
        filled(r, [VIOLET[0], VIOLET[1], VIOLET[2], 0.08]),
        drawn(r, 1.5 * k, GHOST, true),
        filled(RoundedRect::from_rect(chip, 3. * k), GHOST),
        filled(Affine::translate((chip.x0 + 4. * k, chip.y0 + 4. * k)) * text, WHITE),
    ]
}

/// A control's pivot waiting to be put somewhere.
pub struct Placing {
    pub panel: String,
    pub ids: Vec<NodeId>,
    /// Move a control's pivot, rather than put a new control round shapes.
    pub relocate: bool,
    pub version: Version,
    snap: Snap,
}

impl Placing {
    pub fn begin(look: &Look, relocate: bool) -> Result<Self, String> {
        let (doc, ids) = (look.doc, look.selected.to_vec());
        let me = Self { panel: look.v.id.clone(), ids, relocate, version: doc.authored().version(), snap: surroundings(look) };
        let here = me.ids.first().map(|&id| doc.local_affine(id).translation());
        me.plan(doc, here.filter(|_| relocate)).map(|_| me)
    }

    /// What putting it at `pivot`, beside the selection, writes. None is the
    /// middle of the selection.
    pub fn plan(&self, doc: &Store, pivot: Option<[f64; 2]>) -> Result<(Vec<iron_document::Op>, Option<NodeId>), String> {
        if !self.relocate {
            return author::create_control(doc, &self.ids, pivot).map(|(ops, id)| (ops, Some(id)));
        }
        let &[id] = &self.ids[..] else { return Err("Select one control".into()) };
        let middle = || doc.extent(id).map_or(doc.local_affine(id).translation(), |r| [r.center().x, r.center().y]);
        author::relocate_pivot(doc, id, pivot.unwrap_or_else(middle)).map(|ops| (ops, None))
    }

    /// Where a click at `at` on the view's page puts it, on that page.
    pub fn aim(&mut self, v: &View, at: Point, mods: u8, snapping: bool) -> Point {
        if snapping { self.snap.update(v, at, mods & !1) } else { at }
    }

    pub fn guides(&self) -> BezPath {
        self.snap.guides()
    }

    /// A point on the view's page, beside the selection.
    pub fn local(&self, doc: &Store, v: &View, at: Point) -> Option<[f64; 2]> {
        let id = *self.ids.first()?;
        let own = Affine::new(doc.local_affine(id).0);
        let p = own * select::placed(doc, id, v.page)?.inverse() * at;
        p.is_finite().then_some([p.x, p.y])
    }
}

pub fn pivot(at: Point, k: f64) -> Mark {
    drawn(Circle::new(at, 10. * k), 2. * k, BLUE, false)
}

/// A pivot lines up with the boxes, points and controls beside the selection
/// and inside it.
fn surroundings(look: &Look) -> Snap {
    let (doc, tree) = (look.doc, look.doc.tree());
    let mut near = Vec::new();
    let mut open: Vec<NodeId> = look.selected.first().and_then(|&id| tree.parent_of(id)).map_or(vec![], |p| tree.children(p).to_vec());
    while let Some(n) = open.pop() {
        let Some(m) = select::placed(doc, n, look.v.page) else { continue };
        near.extend(look.boxes.get(doc, n).map(|r| m.transform_rect_bbox(r)));
        let dot = |p: Point| Rect::from_points(m * p, m * p);
        match tree.ty_of(n).map(|t| t.name()) {
            Some("empty") => {
                near.push(dot(Point::ORIGIN));
                open.extend(tree.children(n).iter().copied());
            }
            Some("group") => open.extend(tree.children(n).iter().copied()),
            Some("path") if iron_document::contour::packed(tree, n).is_none() => {
                let points = iron_document::contour::contours(doc, n).into_iter().flat_map(|c| c.points);
                near.extend(points.map(|(_, a)| dot(a.at)));
            }
            _ => {}
        }
    }
    Snap::from(Rect::from_points(Point::ORIGIN, Point::ORIGIN), near, Point::ORIGIN)
}
