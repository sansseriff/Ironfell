use iron_document::{Actor, NodeId, Store, TransactionInput};
use kurbo::{Affine, Point};
struct View {
    page: NodeId,
    transform: Affine,
    dpr: f64,
}
impl View {
    fn reach(&self) -> f64 {
        self.dpr
    }
}
mod tools {
    #[derive(Default)]
    pub struct Overlay {
        pub outline: kurbo::BezPath,
        pub anchors: Vec<kurbo::Point>,
    }
}
#[path = "../transform.rs"]
mod transform;

fn scene() -> (Store, NodeId, View) {
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(
        &doc,
        r#"<edit>
        <composition id="$page" name="page" dims="2d">
            <rect id="$box" x="10" y="20" w="100" h="60"/>
        </composition>
    </edit>"#,
        None,
    )
    .unwrap_or_else(|f| panic!("{}", f.message()));
    let page = plan.aliases["$page"];
    let id = plan.aliases["$box"];
    doc.apply(TransactionInput {
        label: "scene".into(),
        actor: Actor::Human,
        ts: 0,
        exact: false,
        idempotency_key: None,
        ops: plan.ops,
    })
    .unwrap();
    (
        doc,
        id,
        View {
            page,
            transform: Affine::scale(2.),
            dpr: 2.,
        },
    )
}

#[test]
fn resize_and_undo() {
    let (mut doc, id, v) = scene();
    let mut o = tools::Overlay::default();
    let mut g = transform::overlay(&doc, id, &v, Point::new(110., 50.), &mut o).unwrap();
    assert_eq!(o.anchors.len(), 4);
    assert_eq!(g.cursor(), "resize:0");
    g.start(&mut doc);
    g.update(&mut doc, Point::new(135., 50.), 5);
    assert_eq!(
        doc.local_bounds(id).unwrap().geometry.size(),
        kurbo::Size::new(150., 90.)
    );
    assert_eq!(doc.local_affine(id).translation(), [-15., 5.]);
    g.update(&mut doc, Point::new(130., 50.), 0);
    g.finish(&mut doc, false, 1);
    assert_eq!(doc.local_affine(id).translation(), [10., 20.]);
    assert_eq!(doc.local_bounds(id).unwrap().geometry.width(), 120.);
    doc.undo(2).unwrap().unwrap();
    assert_eq!(doc.local_bounds(id).unwrap().geometry.width(), 100.);
}

#[test]
fn rotate_and_cancel() {
    let (mut doc, id, v) = scene();
    let mut g = transform::overlay(&doc, id, &v, Point::new(120., 10.), &mut tools::Overlay::default()).unwrap();
    assert!(g.cursor().starts_with("rotate:"));
    let before = doc.local_affine(id);
    g.start(&mut doc);
    g.update(&mut doc, Point::new(101., 110.), 1);
    let m = Affine::new(doc.local_affine(id).0);
    assert!((m * Point::new(50., 30.)).distance(Point::new(60., 50.)) < 1e-8);
    assert!((m * Point::ORIGIN).distance(Point::new(90., 0.)) < 1e-8);
    g.finish(&mut doc, true, 1);
    assert_eq!(doc.local_affine(id).0, before.0);
}

#[test]
fn rotated_corner_keeps_opposite_fixed_and_stale_grip_cannot_commit() {
    let (mut doc, id, v) = scene();
    let mut rotate = transform::overlay(&doc, id, &v, Point::new(120., 10.), &mut tools::Overlay::default()).unwrap();
    rotate.start(&mut doc);
    rotate.update(&mut doc, Point::new(100., 110.), 1);
    rotate.finish(&mut doc, false, 1);

    let mut grip = transform::overlay(&doc, id, &v, Point::new(30., 100.), &mut tools::Overlay::default()).unwrap();
    grip.start(&mut doc);
    grip.update(&mut doc, Point::new(20., 120.), 0);
    assert_eq!(
        doc.local_bounds(id).unwrap().geometry.size(),
        kurbo::Size::new(120., 70.)
    );
    let m = Affine::new(doc.local_affine(id).0);
    assert!((m * Point::ORIGIN).distance(Point::new(90., 0.)) < 1e-8);
    let next = doc.begin_gesture(&[id]);
    grip.update(&mut doc, Point::ORIGIN, 0);
    grip.finish(&mut doc, false, 2);
    assert_eq!(doc.active_gesture(), Some(next));
    assert_eq!(doc.local_bounds(id).unwrap().geometry.width(), 100.);
}
