//! Lining a drag up with its surroundings, or with the page's grid. What it can
//! meet is fixed at the press, in the space of the page the view shows, whether
//! what moves is on that page or in an artboard on it.
use crate::{View, boxes::Boxes, select, shapes};
use iron_document::{
    Leaf, NodeId, ProducerId, Store,
    composition,
    contexts::{self, Field},
};
use iron_spatial::snap::{Guide, Line, Targets};
use kurbo::{Affine, BezPath, Point, Rect, Vec2};

pub struct Snap {
    down: Point,
    start: Rect,
    grid: Option<(f64, Point)>,
    targets: Targets,
    path: BezPath,
}

// A sibling driven by the mover or by a live producer won't stay at its
// press-time position. Paused clips and resting machines are still targets.
fn unstable(doc: &Store, node: NodeId, movers: &[NodeId]) -> bool {
    let tree = doc.tree();
    let reactive = doc.reactive();
    let moving = |l: Leaf| {
        movers.iter().any(|&m| l.node == m || tree.is_ancestor(m, l.node))
            || reactive.signal(l).is_some_and(|s| match s.producer {
                ProducerId::CLIPS => iron_document::timeline_view::clip_of(tree, l)
                    .and_then(|(clip, _)| iron_document::time::home(tree, clip))
                    .is_some_and(|p| crate::clock::playing_on(doc, p)),
                ProducerId::MACHINES => !doc.running_machines().is_empty(),
                ProducerId::STEPS | ProducerId::PRESENCE => true,
                p => p.0 >= ProducerId::FIRST_HOST.0,
            })
    };
    [
        "transform2d.x",
        "transform2d.y",
        "transform2d.rot",
        "transform2d.sx",
        "transform2d.sy",
        "size.w",
        "size.h",
        "radius.rx",
        "radius.ry",
    ]
    .iter()
    .any(|p| {
        let l = Leaf {
            node,
            path: p.parse().unwrap(),
        };
        moving(l) || reactive.transitive_deps(l).into_iter().any(moving)
    })
}

impl Snap {
    /// For moving or resizing `ids`. `space` takes their composition to the
    /// view's page, where `at` is. Without `objects` only a grid counts.
    pub fn begin(doc: &Store, boxes: &Boxes, v: &View, space: Affine, ids: &[NodeId], at: Point, objects: bool) -> Option<Self> {
        let tree = doc.tree();
        let id = *ids.first()?;
        let placed = |n: NodeId| space * Affine::new(doc.world_affine(n).0);
        let covers = |n: NodeId| Some(placed(n).transform_rect_bbox(boxes.get(doc, n)?));
        let start = ids.iter().filter_map(|&n| covers(n)).reduce(|a, b| a.union(b))?;
        let resolver = doc.resolver();
        let positive = |g: &f64| g.is_finite() && *g > 0.;
        let notation = v.policy.get(Field::GRID).parse().ok().filter(positive);
        let grid = notation
            .map(|g| (g, placed(id) * Point::ORIGIN))
            .or_else(|| Some((shapes::page_grid(doc, v.page)?, start.origin())));
        let mut boxes_near = Vec::new();
        if grid.is_none() && objects {
            let panel = Rect::new(0., 0., v.rect[2] as f64, v.rect[3] as f64);
            let visible = v.transform.inverse().transform_rect_bbox(panel);
            let board = composition::composition_of(tree, id)
                .filter(|&c| c != v.page)
                .and_then(|c| select::artboard(doc, c, v.page));
            let mut seen = Vec::new();
            for &id in ids {
                let Some(parent) = tree.parent_of(id).filter(|p| !seen.contains(p)) else {
                    continue;
                };
                seen.push(parent);
                let mut chain = contexts::chain_of(tree, id);
                let Some(index) = chain.len().checked_sub(1) else { continue };
                if chain[..index].iter().any(|&n| unstable(doc, n, ids)) {
                    continue;
                }
                // Shapes placed straight on an artboard line up with its edges.
                if index == 0
                    && let Some(b) = board
                {
                    let at = Affine::new(doc.world_affine(b).0);
                    boxes_near.extend(select::own(doc, boxes, b).map(|r| at.transform_rect_bbox(r)));
                }
                let prefix = board.map_or(vec![], |b| contexts::chain_of(tree, b));
                let index = index + prefix.len();
                chain.splice(..0, prefix);
                boxes_near.extend(tree.children(parent).iter().filter_map(|&n| {
                    chain[index] = n;
                    if ids.contains(&n) || !resolver.values(&chain, index).is(Field::SNAP_TARGET, "yes") {
                        return None;
                    }
                    let b = covers(n)?;
                    (visible.overlaps(b) && !unstable(doc, n, ids)).then_some(b)
                }));
            }
        }
        Some(Self {
            down: at,
            start,
            grid,
            targets: Targets::new(boxes_near),
            path: BezPath::new(),
        })
    }

    /// For moving `start` among boxes, or points, which are boxes of no size.
    pub fn from(start: Rect, others: impl IntoIterator<Item = Rect>, at: Point) -> Self {
        Self {
            down: at,
            start,
            grid: None,
            targets: Targets::new(others),
            path: BezPath::new(),
        }
    }

    /// For moving a point from `from` among others.
    pub fn points(from: Point, others: impl Iterator<Item = Point>, at: Point) -> Self {
        let dot = |p: Point| Rect::from_points(p, p);
        Self::from(dot(from), others.map(dot), at)
    }

    /// Where the pointer should be for the edges a resize moves to line up.
    /// `frame` takes the unit square onto the box at the press; `grip` is the
    /// part of it held and `anchor` the part that stays.
    pub fn resize(&mut self, v: &View, frame: Affine, grip: Point, anchor: Point, at: Point, mods: u8) -> Point {
        self.path.truncate(0);
        let [a, b, c, d, ..] = frame.as_coeffs();
        // A turned box's edges are not on the axes.
        let turned = b.abs().max(c.abs()) > 1e-9 * a.abs().max(d.abs());
        if turned || mods & 10 != 0 || !frame.inverse().is_finite() {
            return at;
        }
        let (from, to) = (frame.inverse() * self.down, frame.inverse() * at);
        let mut out = at;
        let mut moved = [(0., 1.), (0., 1.)];
        let mut held = [vec![], vec![]];
        for i in [0, 1] {
            let axis = |p: Point| if i == 0 { p.x } else { p.y };
            let (g, a, from, to) = (axis(grip), axis(anchor), axis(from), axis(to));
            if g == 0.5 || (from - a).abs() < 1e-9 {
                continue;
            }
            let scale = (to - a) / (from - a);
            let place = |u: f64| axis(frame * Point::new(u, u));
            let edges = if a == 0.5 { vec![0., 1.] } else { vec![g] };
            let lines: Vec<_> = edges
                .iter()
                .map(|e| Line {
                    at: place(a + (e - a) * scale),
                    rate: (e - a) / (from - a),
                })
                .collect();
            let by = match self.grid {
                Some((g, _)) => lines.iter().find(|l| l.rate.abs() > 1e-9).map(|l| ((l.at / g).round() * g - l.at) / l.rate),
                None => self.targets.snap_lines(i == 0, &lines, reach(v)),
            };
            let by = by.unwrap_or(0.);
            if i == 0 { out.x += by } else { out.y += by }
            let scale = (axis(frame.inverse() * out) - a) / (from - a);
            moved[i] = (a + (0. - a) * scale, a + (1. - a) * scale);
            held[i] = edges.iter().map(|e| place(a + (e - a) * scale)).collect();
        }
        if self.grid.is_none() {
            let r = frame.transform_rect_bbox(Rect::new(moved[0].0, moved[1].0, moved[0].1, moved[1].1));
            for i in [0, 1] {
                for guide in self.targets.guides_at(r, i == 0, &held[i]) {
                    self.draw(v, &guide, false);
                }
            }
        }
        out
    }

    pub fn update(&mut self, v: &View, at: Point, mods: u8) -> Point {
        self.path.truncate(0);
        let mut delta = at - self.down;
        let mut axes = [true, true];
        if mods & 1 != 0 {
            let x = delta.x.abs() > delta.y.abs();
            axes = [x, !x];
            if x {
                delta.y = 0.;
            } else {
                delta.x = 0.;
            }
        }
        // Ctrl or Meta bypasses both grid and alignment.
        if mods & 10 != 0 {
            return self.down + delta;
        }
        if let Some((g, origin)) = self.grid {
            let to = origin + delta;
            if axes[0] {
                delta.x = (to.x / g).round() * g - origin.x;
            }
            if axes[1] {
                delta.y = (to.y / g).round() * g - origin.y;
            }
            return self.down + delta;
        }
        let hit = self.targets.snap(self.start + delta, reach(v), axes);
        for guide in &hit.guides {
            self.draw(v, guide, true);
        }
        self.down + delta + hit.delta
    }

    /// A guide in panel pixels: a cross at each thing it meets, and the line
    /// through them if `line`.
    fn draw(&mut self, v: &View, guide: &Guide, line: bool) {
        let arm = 2.5 * v.dpr;
        let point = |m| {
            let mut p = v.transform
                * if guide.vertical {
                    Point::new(guide.at, m)
                } else {
                    Point::new(m, guide.at)
                };
            let axis = if guide.vertical { &mut p.x } else { &mut p.y };
            *axis = (*axis - v.dpr * 0.5).round() + v.dpr * 0.5;
            p
        };
        if line {
            let (lo, hi) = guide.span();
            self.path.move_to(point(lo));
            self.path.line_to(point(hi));
        }
        for &m in &guide.marks {
            let c = point(m);
            for d in [Vec2::new(arm, arm), Vec2::new(arm, -arm)] {
                self.path.move_to(c - d);
                self.path.line_to(c + d);
            }
        }
    }

    pub fn guides(&self) -> BezPath {
        self.path.clone()
    }
}

/// How near counts as lined up, in the page's units.
fn reach(v: &View) -> f64 {
    let [a, b, ..] = v.transform.as_coeffs();
    5. * v.dpr / a.hypot(b).max(1e-9)
}
