//! Placing schematic parts and wiring pins (plans/specs/schematic.md §4). The
//! shared `parts` module makes the edits; this holds the pointer's half.
use crate::{View, tools::Overlay};
use iron_document::{
    Actor, NodeId, Op, Store,
    contexts::Field,
    parts::{self, Mark, Terminal},
};
use kurbo::{Affine, Point, Shape};

/// CSS px from a pin within which a click takes it.
const PIN: f64 = 9.;

#[derive(Default)]
pub struct Schematic {
    /// Quarter turns the next part takes.
    turns: u8,
    wire: Option<Wire>,
}

struct Wire {
    from: (Terminal, Point),
    corners: Vec<Point>,
    vertical_first: bool,
}

impl Wire {
    /// The start, the corners placed, the elbow, then `to`.
    fn points(&self, to: Point) -> Vec<Point> {
        let mut out = vec![self.from.1];
        out.extend(&self.corners);
        let last = out[out.len() - 1];
        out.extend(parts::elbow([last.x, last.y], [to.x, to.y], self.vertical_first).map(|[x, y]| Point::new(x, y)));
        out.push(to);
        // Drop repeats and corners that do not turn.
        out.dedup_by(|a, b| a.distance(*b) < 1e-6);
        let level = |a: f64, b: f64, c: f64| (a - b).abs() < 1e-6 && (b - c).abs() < 1e-6;
        let mut i = 1;
        while i + 1 < out.len() {
            let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
            if level(a.x, b.x, c.x) || level(a.y, b.y, c.y) {
                out.remove(i);
            } else {
                i += 1;
            }
        }
        out
    }
}

fn snap(v: &View, p: Point) -> Point {
    match v.policy.get(Field::GRID).parse::<f64>() {
        Ok(g) if g > 0. && g.is_finite() => Point::new((p.x / g).round() * g, (p.y / g).round() * g),
        _ => p,
    }
}

/// What a click at `at` would wire to: the nearest pin within reach, else a
/// wire there, on the grid where the grid lies on it.
fn hot(doc: &Store, v: &View, at: Point) -> Option<(Terminal, Point)> {
    let reach = PIN * v.reach();
    let near = |p: Point| (v.transform * p).distance(v.transform * at);
    let pin = parts::pins_on(doc, v.page)
        .into_iter()
        .map(|(end, [x, y])| (Terminal::Pin(end), Point::new(x, y)))
        .filter(|(_, p)| near(*p) <= reach)
        .min_by(|a, b| near(a.1).total_cmp(&near(b.1)));
    pin.or_else(|| {
        let zoom = v.transform.determinant().abs().sqrt().max(1e-9);
        let (path, [x, y]) = parts::wire_at(doc, v.page, [at.x, at.y], reach / zoom)?;
        let (on, grid) = (Point::new(x, y), snap(v, Point::new(x, y)));
        let on = match parts::wire_at(doc, v.page, [grid.x, grid.y], 1e-6) {
            Some((p, _)) if p == path => grid,
            _ => on,
        };
        Some((Terminal::Wire { path, at: [on.x, on.y] }, on))
    })
}

impl Schematic {
    /// Space: turn the part, or bend the wire the other way.
    pub fn turn(&mut self) {
        match &mut self.wire {
            Some(w) => w.vertical_first = !w.vertical_first,
            None => self.turns = (self.turns + 1) % 4,
        }
    }
    /// Esc drops the wire in progress. False when there is none.
    pub fn cancel(&mut self) -> bool {
        self.wire.take().is_some()
    }

    pub fn place(&self, doc: &mut Store, v: &View, key: &str, at: Point) -> Result<(), String> {
        let at = snap(v, at);
        let rot = f64::from(self.turns) * std::f64::consts::FRAC_PI_2;
        doc.place_part(key, v.page, [at.x, at.y], rot, Actor::Human).map(|_| ())
    }

    /// Start a wire, add a corner, or finish it: the edit that makes it.
    pub fn wire(&mut self, doc: &Store, v: &View, at: Point) -> Result<Option<Vec<Op>>, String> {
        let hot = hot(doc, v, at);
        let Some(mut w) = self.wire.take() else {
            self.wire = hot.map(|from| Wire {
                from,
                corners: vec![],
                vertical_first: false,
            });
            return Ok(None);
        };
        match hot {
            Some((t, p)) if t != w.from.0 => {
                let points: Vec<_> = w.points(p).into_iter().map(|p| [p.x, p.y]).collect();
                parts::wire_between(doc, v.page, w.from.0, t, &points).map(Some)
            }
            _ => {
                w.corners = w.points(snap(v, at))[1..].to_vec();
                self.wire = Some(w);
                Ok(None)
            }
        }
    }

    /// The part about to be placed, or the wire and the pin it would take.
    pub fn preview(&self, doc: &Store, v: &View, part: Option<&str>, at: Point) -> Overlay {
        let mut o = Overlay::default();
        if let Some(part) = part.and_then(parts::find) {
            let turn = Affine::rotate(f64::from(self.turns) * std::f64::consts::FRAC_PI_2);
            let m = v.transform * Affine::translate(snap(v, at).to_vec2()) * turn;
            let circle = |c: [f64; 2], r: f64| m * kurbo::Circle::new((c[0], c[1]), r).to_path(0.1);
            for mark in &part.symbol {
                match mark {
                    Mark::Path(contours) => {
                        let g = iron_document::geometry::Geometry::new(contours.clone());
                        o.outline.extend(m * (**g.outline()).clone());
                    }
                    Mark::Circle { at, r } | Mark::Dot { at, r } => o.outline.extend(circle(*at, *r)),
                    Mark::Label { .. } => {}
                }
            }
            o.anchors.extend(part.pins.iter().map(|p| m * Point::new(p.at[0], p.at[1])));
            return o;
        }
        let hot = hot(doc, v, at);
        if let Some(w) = &self.wire {
            for (i, p) in w.points(hot.map_or(snap(v, at), |h| h.1)).into_iter().enumerate() {
                if i == 0 {
                    o.outline.move_to(v.transform * p);
                } else {
                    o.outline.line_to(v.transform * p);
                }
            }
        }
        o.anchors.extend(hot.map(|h| v.transform * h.1));
        o
    }

    pub fn wiring(&self) -> bool {
        self.wire.is_some()
    }
}

/// Whether a page is one a part can be placed on.
pub fn sheet(doc: &Store, page: NodeId) -> bool {
    !page.is_session() && iron_document::composition::dims(doc.tree(), page) == Some(iron_document::composition::Dims::Two)
}
