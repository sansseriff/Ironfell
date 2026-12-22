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
        pub radii: Vec<kurbo::Point>,
    }
}
#[path = "../boxes.rs"]
mod boxes;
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
    let mut g = transform::overlay(&doc, &Default::default(), id, &v, Point::new(110., 50.), &mut o).unwrap();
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
    let mut g = transform::overlay(&doc, &Default::default(), id, &v, Point::new(120., 10.), &mut tools::Overlay::default()).unwrap();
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
    let mut rotate = transform::overlay(&doc, &Default::default(), id, &v, Point::new(120., 10.), &mut tools::Overlay::default()).unwrap();
    rotate.start(&mut doc);
    rotate.update(&mut doc, Point::new(100., 110.), 1);
    rotate.finish(&mut doc, false, 1);

    let mut grip = transform::overlay(&doc, &Default::default(), id, &v, Point::new(30., 100.), &mut tools::Overlay::default()).unwrap();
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

fn radii(doc: &Store, id: NodeId) -> [f64; 4] {
    ["corners.tl", "corners.tr", "corners.br", "corners.bl"].map(|key| {
        doc.resolved(id, key.parse().unwrap())
            .and_then(|v| v.as_f64())
            .unwrap_or(0.)
    })
}

#[test]
fn radius_dots_use_css_pixels_on_each_axis() {
    let (doc, id, mut v) = scene();
    v.transform = Affine::scale_non_uniform(4., 1.6);
    let mut o = tools::Overlay::default();
    let grip = transform::overlay(&doc, &Default::default(), id, &v, Point::new(20.5, 37.5), &mut o).unwrap();
    assert_eq!(grip.cursor(), "radius");
    assert_eq!(
        o.radii,
        [
            Point::new(68., 60.),
            Point::new(412., 60.),
            Point::new(412., 100.),
            Point::new(68., 100.),
        ]
    );
    assert!(transform::overlay(&doc, &Default::default(), id, &v, Point::new(20.6, 37.5), &mut tools::Overlay::default()).is_none());
    v.transform = Affine::scale_non_uniform(4., 1.59);
    let mut small = tools::Overlay::default();
    transform::overlay(&doc, &Default::default(), id, &v, Point::ORIGIN, &mut small);
    assert!(small.radii.is_empty());
    assert_eq!(small.anchors.len(), 4);
}

#[test]
fn radius_tracks_local_pointer_and_commits_once() {
    let (mut doc, id, v) = scene();
    let mut grip = transform::overlay(&doc, &Default::default(), id, &v, Point::new(96., 66.), &mut tools::Overlay::default()).unwrap();
    grip.start(&mut doc);
    grip.update(&mut doc, Point::new(90., 55.), 1);
    assert_eq!(radii(&doc, id), [22.5; 4]);
    let mut o = tools::Overlay::default();
    transform::overlay(&doc, &Default::default(), id, &v, Point::ORIGIN, &mut o);
    assert_eq!(o.radii[2], Point::new(175., 115.));
    grip.update(&mut doc, Point::new(30., 30.), 4);
    assert_eq!(radii(&doc, id), [22.5, 22.5, 30., 22.5]);
    grip.finish(&mut doc, false, 1);
    assert_eq!(radii(&doc, id), [22.5, 22.5, 30., 22.5]);
    doc.undo(2).unwrap().unwrap();
    assert_eq!(radii(&doc, id), [0.; 4]);
}

#[test]
fn alt_radius_changes_only_one_corner_and_cancels() {
    let (mut doc, id, v) = scene();
    let mut grip = transform::overlay(&doc, &Default::default(), id, &v, Point::new(96., 34.), &mut tools::Overlay::default()).unwrap();
    grip.start(&mut doc);
    grip.update(&mut doc, Point::new(84., 34.), 4);
    assert_eq!(radii(&doc, id), [0., 20., 0., 0.]);
    grip.update(&mut doc, Point::new(120., 18.), 4);
    assert_eq!(radii(&doc, id), [0.; 4]);
    grip.update(&mut doc, Point::new(90., 40.), 4);
    grip.finish(&mut doc, true, 1);
    assert_eq!(radii(&doc, id), [0.; 4]);
}

#[test]
fn a_change_measures_its_node_and_the_groups_above() {
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(
        &doc,
        r#"<edit><composition id="$page" name="page" dims="2d">
            <group id="$outer"><group id="$a" x="100"><rect id="$r" w="10" h="10"/><rect id="$s" y="20" w="10" h="10"/></group>
            <group id="$b"><rect id="$t" w="5" h="5"/></group></group>
        </composition></edit>"#,
        None,
    )
    .unwrap_or_else(|f| panic!("{}", f.message()));
    let ids = plan.aliases;
    let commit = |doc: &mut Store, ops| {
        doc.apply(TransactionInput {
            label: "change".into(),
            actor: Actor::Human,
            ts: 0,
            exact: false,
            idempotency_key: None,
            ops,
        })
        .unwrap();
    };
    commit(&mut doc, plan.ops);
    let mut boxes = boxes::Boxes::default();
    let mut take = |doc: &mut Store, boxes: &mut boxes::Boxes| {
        doc.resolve_physics();
        let delta = doc.take_changes();
        boxes.changed(doc, &delta.geometry);
        assert!(!doc.changes_pending());
        // Whatever was kept agrees with measuring everything again.
        for id in ids.values().filter(|&&id| doc.tree().is_live(id)) {
            assert_eq!(boxes.get(doc, *id), boxes::Boxes::default().get(doc, *id));
        }
        boxes.get(doc, ids["$outer"]).unwrap()
    };
    let rect = kurbo::Rect::new;
    assert_eq!(take(&mut doc, &mut boxes), rect(0., 0., 110., 30.));
    let kept = boxes.len();
    // Drag one shape: only it and the groups above are dropped.
    doc.begin_gesture(&[ids["$r"]]);
    doc.preview(ids["$r"], "transform2d.x".parse().unwrap(), iron_document::Value::Number(50.));
    doc.resolve_physics();
    let delta = doc.take_changes();
    boxes.changed(&doc, &delta.geometry);
    // `$r` stays measured in its own space; its place, `$a`, `$outer` and the page go.
    assert_eq!(kept - boxes.len(), 6);
    assert_eq!(take(&mut doc, &mut boxes), rect(0., 0., 160., 30.));
    doc.cancel_gesture();
    assert_eq!(take(&mut doc, &mut boxes), rect(0., 0., 110., 30.));
    commit(&mut doc, vec![iron_document::Op::Delete { id: ids["$s"] }]);
    assert_eq!(take(&mut doc, &mut boxes), rect(0., 0., 110., 10.));
    commit(&mut doc, vec![iron_document::Op::Delete { id: ids["$a"] }]);
    assert_eq!(take(&mut doc, &mut boxes), rect(0., 0., 5., 5.));
    doc.undo(1).unwrap().unwrap();
    assert_eq!(take(&mut doc, &mut boxes), rect(0., 0., 110., 10.));
}
