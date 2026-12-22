//! Selection moves in iron_engine. Freeze page-space features at press.
use crate::{View, boxes::Boxes};
use iron_document::{
    Leaf, NodeId, ProducerId, Store, Value,
    contexts::{self, Field},
};
use iron_spatial::snap::Targets;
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
fn unstable(doc: &Store, node: NodeId, mover: NodeId) -> bool {
    let tree = doc.tree();
    let reactive = doc.reactive();
    let moving = |l: Leaf| {
        l.node == mover
            || tree.is_ancestor(mover, l.node)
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
    pub fn begin(doc: &Store, boxes: &Boxes, v: &View, ids: &[NodeId], at: Point) -> Option<Self> {
        let tree = doc.tree();
        let id = *ids.first()?;
        let parent = tree.parent_of(id)?;
        let world = Affine::new(doc.world_affine(id).0);
        let covers = |&n: &NodeId| Some(Affine::new(doc.world_affine(n).0).transform_rect_bbox(boxes.get(doc, n)?));
        let start = ids.iter().filter_map(covers).reduce(|a, b| a.union(b))?;
        let resolver = doc.resolver();
        let positive = |g: &f64| g.is_finite() && *g > 0.;
        let grid = v
            .policy
            .get(Field::GRID)
            .parse()
            .ok()
            .filter(positive)
            .map(|g| (g, world * Point::ORIGIN))
            .or_else(|| {
                let get = |p: &str| doc.resolved(v.page, p.parse().unwrap());
                if get("composition.grid")?.as_str()? == "off" || get("composition.grid_snap")? != Value::Bool(true) {
                    return None;
                }
                Some((
                    get("composition.grid_spacing")?.as_f64().filter(positive)?,
                    start.origin(),
                ))
            });
        let mut targets = Targets::default();
        let mut chain = contexts::chain_of(tree, id);
        let index = chain.len().checked_sub(1)?;
        if grid.is_none() && !chain[..index].iter().any(|&n| ids.iter().any(|&id| unstable(doc, n, id))) {
            let panel = Rect::new(0., 0., v.rect[2] as f64, v.rect[3] as f64);
            let visible = v.transform.inverse().transform_rect_bbox(panel);
            targets = Targets::new(tree.children(parent).iter().filter_map(|&n| {
                chain[index] = n;
                if ids.contains(&n) || !resolver.values(&chain, index).is(Field::SNAP_TARGET, "yes") {
                    return None;
                }
                let b = Affine::new(doc.world_affine(n).0).transform_rect_bbox(boxes.get(doc, n)?);
                (visible.overlaps(b) && !ids.iter().any(|&id| unstable(doc, n, id))).then_some(b)
            }));
        }
        Some(Self {
            down: at,
            start,
            grid,
            targets,
            path: BezPath::new(),
        })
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
        let [a, b, ..] = v.transform.as_coeffs();
        let tol = 5. * v.dpr / a.hypot(b).max(1e-9);
        let hit = self.targets.snap(self.start + delta, tol, axes);
        let arm = 2.5 * v.dpr;
        for guide in hit.guides {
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
            let (lo, hi) = guide.span();
            self.path.move_to(point(lo));
            self.path.line_to(point(hi));
            for &m in &guide.marks {
                let c = point(m);
                for d in [Vec2::new(arm, arm), Vec2::new(arm, -arm)] {
                    self.path.move_to(c - d);
                    self.path.line_to(c + d);
                }
            }
        }
        self.down + delta + hit.delta
    }

    pub fn guides(&self) -> BezPath {
        self.path.clone()
    }
}
