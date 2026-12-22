//! Rectangle and ellipse placement in iron_engine. Resolve the parent once at press.
use iron_document::{
    Actor, LeafStruct, NodeId, Op, OrderKey, Slot, Store, TransactionInput, TypeId, Value,
    composition::{self, Dims},
    contexts::{Field, Focus, Resolver},
    expand::main_definition,
    facet::{Fill, Font, Frame, Name, Radius, Size, Text, Transform2d},
};
use kurbo::{Affine, Point, Rect, Vec2};

#[derive(Clone, Copy)]
pub struct Destination {
    pub parent: NodeId,
    pub local: Affine,
    pub(crate) grid: Option<f64>,
}

/// A page's own grid, while it is shown and things land on it.
pub fn page_grid(doc: &Store, page: NodeId) -> Option<f64> {
    let get = |p: &str| doc.resolved(page, p.parse().unwrap());
    if get("composition.grid")?.as_str()? == "off" || get("composition.grid_snap")? != Value::Bool(true) {
        return None;
    }
    get("composition.grid_spacing")?
        .as_f64()
        .filter(|g| g.is_finite() && *g > 0.)
}

fn grid(doc: &Store, page: NodeId) -> Option<f64> {
    let focus = Focus {
        world: Some(page),
        ..Default::default()
    };
    let resolver = Resolver::new(doc.tree(), doc.contexts());
    let values = resolver.view_values(&focus);
    let positive = |g: &f64| g.is_finite() && *g > 0.;
    values
        .get(Field::GRID)
        .parse()
        .ok()
        .filter(positive)
        .or_else(|| page_grid(doc, page))
}

// Without an explicit frame, the artboard spans the source's painted content.
fn content(doc: &Store, parent: NodeId) -> Option<Rect> {
    doc.tree()
        .children(parent)
        .iter()
        .filter_map(|&id| {
            let bounds = doc
                .local_bounds(id)
                .map(|b| b.geometry.inflate(b.paint_pad, b.paint_pad))
                .or_else(|| content(doc, id))?;
            Some(Affine::new(doc.local_affine(id).0).transform_rect_bbox(bounds))
        })
        .reduce(|a, b| a.union(b))
}

fn artboard(doc: &Store, id: NodeId, p: Point) -> Option<NodeId> {
    let tree = doc.tree();
    let source = composition::embedded(tree, id)?;
    if composition::dims(tree, source) != Some(Dims::Two) {
        return None;
    }
    let region = if let Some(f) = tree.get::<Frame>(id) {
        let n = |s: &Slot| s.constant().and_then(Value::as_f64).unwrap_or(0.);
        Rect::new(n(&f.x0), n(&f.y0), n(&f.x1), n(&f.y1))
    } else {
        content(doc, source)?
    };
    region.contains(p).then_some(source)
}

pub fn destination(doc: &Store, page: NodeId, at: Point) -> Option<Destination> {
    let tree = doc.tree();
    if composition::dims(tree, page) != Some(Dims::Two) {
        return None;
    }
    let grid = grid(doc, page);
    let root = Destination {
        parent: page,
        local: Affine::IDENTITY,
        grid,
    };
    let children = tree.children(page);
    if !children.iter().any(|&id| {
        tree.ty_of(id)
            .is_some_and(|t| matches!(t.name(), "embed" | "group") || main_definition(tree, id).is_some())
    }) {
        return Some(root);
    }
    Some(hit(doc, page, at, root, root).unwrap_or(root))
}

// Walk front to back. A main takes hits on its descendants, not the empty
// space between them. Only an embed directly on the page is an artboard.
fn hit(doc: &Store, parent: NodeId, at: Point, root: Destination, target: Destination) -> Option<Destination> {
    let tree = doc.tree();
    for &id in tree.children(parent).iter().rev() {
        let local = Affine::new(doc.local_affine(id).0).inverse();
        if !local.is_finite() {
            continue;
        }
        let p = local * at;
        if tree.ty_of(id)?.name() == "embed" {
            if let Some(source) = artboard(doc, id, p) {
                return Some(if parent == root.parent {
                    Destination {
                        parent: source,
                        local,
                        ..root
                    }
                } else {
                    root
                });
            }
        } else if !tree.children(id).is_empty() {
            let next = if target.parent == root.parent && main_definition(tree, id).is_some() {
                Destination {
                    parent: id,
                    local: Affine::new(doc.world_affine(id).0).inverse(),
                    ..root
                }
            } else {
                target
            };
            if let Some(found) = hit(doc, id, p, root, next) {
                return Some(found);
            }
        }
        if doc.local_bounds(id).is_some_and(|b| b.geometry.contains(p)) {
            return Some(target);
        }
    }
    None
}

impl Destination {
    pub fn snap(&self, at: Point, mods: u8) -> Point {
        // Ctrl or Meta bypasses the page grid for both corners.
        let at = self
            .grid
            .filter(|_| mods & (2 | 8) == 0)
            .map_or(at, |g| Point::new((at.x / g).round() * g, (at.y / g).round() * g));
        self.local * at
    }

    pub fn rect(&self, start: Point, end: Point, mods: u8, clicked: bool) -> Rect {
        let a = self.snap(start, mods);
        if clicked {
            return Rect::from_origin_size(a, (100., 100.));
        }
        let mut d = self.snap(end, mods) - a;
        if mods & 1 != 0 {
            let side = d.x.abs().max(d.y.abs());
            d = Vec2::new(side.copysign(d.x), side.copysign(d.y));
        }
        Rect::from_points(if mods & 4 != 0 { a - d } else { a }, a + d)
    }

    pub fn create(&self, doc: &mut Store, kind: &str, rect: Rect, now: u64) -> Result<NodeId, String> {
        if !rect.is_finite() || (rect.width() < 1. && rect.height() < 1.) {
            return Err("empty shape".into());
        }
        let n = |v| Slot::Const(Value::Number(v));
        let (label, origin, geometry) = match kind {
            "rect" => (
                "rectangle",
                rect.origin(),
                Size {
                    w: n(rect.width()),
                    h: n(rect.height()),
                }
                .wrap(),
            ),
            "ellipse" => (
                "ellipse",
                rect.center(),
                Radius {
                    rx: n(rect.width() / 2.),
                    ry: n(rect.height() / 2.),
                }
                .wrap(),
            ),
            _ => return Err(format!("unknown shape {kind}")),
        };
        let transform = Transform2d {
            x: n(origin.x),
            y: n(origin.y),
            ..Default::default()
        };
        let fill = Fill {
            color: Slot::Const(Value::Color([0.851, 0.851, 0.851, 1.])),
            ..Default::default()
        };
        self.insert(doc, kind, label, format!("draw {label}"), vec![transform.wrap(), geometry, fill.wrap()], now)
    }

    /// The tools that place one thing with a click: a table, a control, or a
    /// port on the component under it.
    pub fn author(&self, doc: &mut Store, kind: &str, at: Point, now: u64) -> Result<NodeId, String> {
        let tree = doc.tree();
        let main = main_definition(tree, self.parent).is_some();
        let (label, ops, made) = match kind {
            "empty" => {
                let n = |v| Slot::Const(Value::Number(v));
                let place = Transform2d { x: n(at.x), y: n(at.y), ..Default::default() };
                return self.insert(doc, "empty", "Control", "add control".into(), vec![place.wrap()], now);
            }
            "port" if !main => return Err("Click a component's main to place a port on it".into()),
            "port" => {
                let (ops, _, anchor) =
                    iron_document::author::add_port(doc.authored(), self.parent, [at.x, at.y], "in", false)?;
                ("add port", ops, NodeId::expanded(self.parent, anchor).unwrap_or(anchor))
            }
            _ => {
                use iron_document::table::{Preset, Spec, create_ops};
                let row = |cells: [&str; 3]| cells.map(str::to_owned).to_vec();
                let cells = || row(["Cell"; 3]);
                let spec = Spec {
                    rows: vec![row(["Column 1", "Column 2", "Column 3"]), cells(), cells()],
                    preset: Preset::Light,
                    header: 1,
                    label_col: false,
                    emphasis: None,
                    align: vec!["left".into(); 3],
                };
                let (ops, table) = create_ops(tree, Some(self.parent), self.front(tree), [at.x, at.y], &spec)?;
                ("add table", ops, table)
            }
        };
        let input = TransactionInput {
            label: label.into(),
            actor: Actor::Human,
            ts: now,
            exact: false,
            idempotency_key: None,
            ops,
        };
        doc.apply(input).map_err(|e| format!("{e:?}"))?;
        Ok(made)
    }

    /// In front of everything already there.
    fn front(&self, tree: iron_document::Tree<'_>) -> OrderKey {
        tree.children(self.parent)
            .last()
            .and_then(|&s| tree.live(s))
            .map_or_else(OrderKey::first, |s| OrderKey::after(&s.order))
    }

    /// An empty text at a click, or a fixed box from a drag.
    pub fn create_text(&self, doc: &mut Store, at: Point, rect: Option<Rect>, now: u64) -> Result<NodeId, String> {
        let n = |v| Slot::Const(Value::Number(v));
        let origin = rect.map_or(at, |r| r.origin());
        if !origin.is_finite() {
            return Err("no place for text here".into());
        }
        let transform = Transform2d {
            x: n(origin.x),
            y: n(origin.y),
            ..Default::default()
        };
        let mut body = Text::default();
        let mut size = Size::default();
        if let Some(r) = rect {
            body.sizing = Slot::Const(Value::Enum("fixed".into()));
            size = Size {
                w: n(r.width().max(8.)),
                h: n(r.height().max(8.)),
            };
        }
        let fill = Fill {
            color: iron_document::text::ink(doc, composition::composition_of(doc.tree(), self.parent).unwrap_or(self.parent)),
            ..Default::default()
        };
        let facets = vec![transform.wrap(), body.wrap(), Font::default().wrap(), size.wrap(), fill.wrap()];
        self.insert(doc, "text", "Text", "add text".into(), facets, now)
    }

    /// Append a node in front of the destination's others.
    fn insert(
        &self,
        doc: &mut Store,
        kind: &str,
        name: &str,
        label: String,
        mut facets: Vec<iron_document::Facet>,
        now: u64,
    ) -> Result<NodeId, String> {
        facets.push(
            Name {
                text: Slot::Const(Value::Str(name.into())),
            }
            .wrap(),
        );
        let tree = doc.tree();
        let id = tree.next_ids(1)[0];
        let selected = if main_definition(tree, self.parent).is_some() {
            NodeId::expanded(self.parent, id).ok_or("cannot expand shape")?
        } else {
            id
        };
        let order = self.front(tree);
        doc.apply(TransactionInput {
            label,
            actor: Actor::Human,
            ts: now,
            exact: false,
            idempotency_key: None,
            ops: vec![Op::Create {
                id,
                ty: TypeId::lookup(kind).unwrap(),
                parent: Some(self.parent),
                order,
                facets,
            }],
        })
        .map_err(|e| format!("{e:?}"))?;
        Ok(selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_and_click_use_page_grid_before_local_transform() {
        let d = Destination {
            parent: Store::new().authored().next_id(),
            local: Affine::translate((-3., -5.)),
            grid: Some(10.),
        };
        let a = Point::new(14., 16.);
        let b = Point::new(-7., 27.);
        assert_eq!(d.snap(a, 2), Point::new(11., 11.));
        assert_eq!(d.snap(a, 8), Point::new(11., 11.));
        assert_eq!(d.rect(a, b, 0, false), Rect::new(-13., 15., 7., 25.));
        assert_eq!(d.rect(a, b, 1, false), Rect::new(-13., 15., 7., 35.));
        assert_eq!(d.rect(a, b, 5, false), Rect::new(-13., -5., 27., 35.));
        assert_eq!(d.rect(a, b, 5, true), Rect::new(7., 15., 107., 115.));
    }

    #[test]
    fn shapes_inside_artboard_append_and_undo_independently() {
        let mut doc = Store::new();
        let plan = iron_document::edit::plan(
            &doc,
            r#"<edit>
            <composition id="$source" name="source" dims="2d">
                <rect x="0" y="0" w="100" h="100"/>
            </composition>
            <composition id="$page" name="page" dims="2d" grid="lines">
                <embed embed.source="$source" x="30" y="50"/>
            </composition>
        </edit>"#,
            None,
        )
        .unwrap_or_else(|f| panic!("{}", f.message()));
        let page = plan.aliases["$page"];
        let source = plan.aliases["$source"];
        doc.apply(TransactionInput {
            label: "scene".into(),
            actor: Actor::Human,
            ts: 0,
            exact: false,
            idempotency_key: None,
            ops: plan.ops,
        })
        .unwrap();
        let at = Point::new(40., 60.);
        let d = destination(&doc, page, at).unwrap();
        assert_eq!(d.parent, source);
        assert_eq!(d.local * at, Point::new(10., 10.));
        assert_eq!(d.snap(Point::new(46., 66.), 0), Point::new(10., 10.));
        assert_eq!(destination(&doc, page, Point::ORIGIN).unwrap().parent, page);
        let r = Rect::new(10., 10., 30., 50.);
        let a = d.create(&mut doc, "rect", r, 1).unwrap();
        let b = d.create(&mut doc, "ellipse", r, 2).unwrap();
        assert_eq!(doc.tree().children(source).last(), Some(&b));
        for id in [a, b] {
            let world = Affine::new(doc.world_affine(id).0);
            assert_eq!(world.transform_rect_bbox(doc.local_bounds(id).unwrap().geometry), r);
        }
        doc.undo(3).unwrap().unwrap();
        assert_eq!(doc.tree().children(source).last(), Some(&a));
        assert!(!doc.tree().is_live(b));
    }
}
