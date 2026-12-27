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
#[allow(dead_code)]
#[path = "../shapes.rs"]
mod shapes;
#[allow(dead_code)]
#[path = "../select.rs"]
mod select;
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
    let mut g = transform::overlay(&doc, &Default::default(), &[id], &v, Point::new(110., 50.), &mut o).unwrap();
    assert_eq!(o.anchors.len(), 4);
    assert_eq!(g.cursor(), "resize:0");
    g.start(&mut doc, &Default::default());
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
    let mut g = transform::overlay(&doc, &Default::default(), &[id], &v, Point::new(120., 10.), &mut tools::Overlay::default()).unwrap();
    assert!(g.cursor().starts_with("rotate:"));
    let before = doc.local_affine(id);
    g.start(&mut doc, &Default::default());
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
    let mut rotate = transform::overlay(&doc, &Default::default(), &[id], &v, Point::new(120., 10.), &mut tools::Overlay::default()).unwrap();
    rotate.start(&mut doc, &Default::default());
    rotate.update(&mut doc, Point::new(100., 110.), 1);
    rotate.finish(&mut doc, false, 1);

    let mut grip = transform::overlay(&doc, &Default::default(), &[id], &v, Point::new(30., 100.), &mut tools::Overlay::default()).unwrap();
    grip.start(&mut doc, &Default::default());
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
    let grip = transform::overlay(&doc, &Default::default(), &[id], &v, Point::new(20.5, 37.5), &mut o).unwrap();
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
    assert!(transform::overlay(&doc, &Default::default(), &[id], &v, Point::new(20.6, 37.5), &mut tools::Overlay::default()).is_none());
    v.transform = Affine::scale_non_uniform(4., 1.59);
    let mut small = tools::Overlay::default();
    transform::overlay(&doc, &Default::default(), &[id], &v, Point::ORIGIN, &mut small);
    assert!(small.radii.is_empty());
    assert_eq!(small.anchors.len(), 4);
}

#[test]
fn radius_tracks_local_pointer_and_commits_once() {
    let (mut doc, id, v) = scene();
    let mut grip = transform::overlay(&doc, &Default::default(), &[id], &v, Point::new(96., 66.), &mut tools::Overlay::default()).unwrap();
    grip.start(&mut doc, &Default::default());
    grip.update(&mut doc, Point::new(90., 55.), 1);
    assert_eq!(radii(&doc, id), [22.5; 4]);
    let mut o = tools::Overlay::default();
    transform::overlay(&doc, &Default::default(), &[id], &v, Point::ORIGIN, &mut o);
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
    let mut grip = transform::overlay(&doc, &Default::default(), &[id], &v, Point::new(96., 34.), &mut tools::Overlay::default()).unwrap();
    grip.start(&mut doc, &Default::default());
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

fn build(markup: &str) -> (Store, std::collections::BTreeMap<String, NodeId>, View) {
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(&doc, &format!(r#"<edit><composition id="$page" name="page" dims="2d">{markup}</composition></edit>"#), None)
        .unwrap_or_else(|f| panic!("{}", f.message()));
    let ids = plan.aliases.into_iter().collect::<std::collections::BTreeMap<_, _>>();
    let input = TransactionInput { label: "scene".into(), actor: Actor::Human, ts: 0, exact: false, idempotency_key: None, ops: plan.ops };
    doc.apply(input).unwrap();
    let v = View { page: ids["$page"], transform: Affine::IDENTITY, dpr: 1. };
    (doc, ids, v)
}
fn drag(doc: &mut Store, ids: &[NodeId], v: &View, from: Point, to: Point, mods: u8) {
    let mut g = transform::overlay(doc, &Default::default(), ids, v, from, &mut tools::Overlay::default()).expect("a handle");
    g.start(doc, &Default::default());
    g.update(doc, to, mods);
    g.finish(doc, false, 1);
}
fn place(doc: &Store, id: NodeId) -> kurbo::Rect {
    Affine::new(doc.world_affine(id).0).transform_rect_bbox(boxes::Boxes::default().get(doc, id).unwrap())
}

#[test]
fn several_shapes_resize_and_turn_about_one_box() {
    let (mut doc, ids, v) = build(
        r#"<rect id="$a" x="0" y="0" w="100" h="50"/><ellipse id="$b" x="150" y="100" rx="50" ry="50"/>
           <group id="$g" x="0" y="100"><rect w="40" h="50"/></group>"#,
    );
    let all = [ids["$a"], ids["$b"], ids["$g"]];
    // The box is (0, 0) to (200, 150).
    drag(&mut doc, &all, &v, Point::new(200., 150.), Point::new(400., 300.), 0);
    let near = |a: kurbo::Rect, b: kurbo::Rect| (a.origin() - b.origin()).hypot() + (a.size() - b.size()).to_vec2().hypot() < 1e-6;
    assert!(near(place(&doc, all[0]), kurbo::Rect::new(0., 0., 200., 100.)));
    assert!(near(place(&doc, all[1]), kurbo::Rect::new(200., 100., 400., 300.)));
    assert!(near(place(&doc, all[2]), kurbo::Rect::new(0., 200., 80., 300.)));
    assert_eq!(doc.resolved(all[0], "size.w".parse().unwrap()).unwrap().as_f64(), Some(200.));
    // One step back.
    doc.undo(2).unwrap().unwrap();
    assert!(near(place(&doc, all[1]), kurbo::Rect::new(100., 50., 200., 150.)));
    // A quarter turn about the middle, (100, 75).
    drag(&mut doc, &all, &v, Point::new(210., -10.), Point::new(185., 185.), 1);
    assert!(near(place(&doc, all[0]), kurbo::Rect::new(125., -25., 175., 75.)), "{:?}", place(&doc, all[0]));
}

#[test]
fn a_path_keeps_its_stroke_and_text_its_letters() {
    let (mut doc, ids, v) = build(
        r#"<path id="$p" x="10" y="10" d="M0 0L100 0L100 100Z" stroke.width="4"/>
           <text id="$t" x="300" y="0" content="some words to wrap" font.size="20"/>"#,
    );
    let (p, t) = (ids["$p"], ids["$t"]);
    drag(&mut doc, &[p], &v, Point::new(110., 110.), Point::new(210., 60.), 0);
    assert_eq!(place(&doc, p), kurbo::Rect::new(10., 10., 210., 60.));
    let get = |doc: &Store, id, key: &str| doc.resolved(id, key.parse().unwrap()).unwrap();
    assert_eq!(get(&doc, p, "transform2d.sx").as_f64(), Some(1.));
    let r = place(&doc, t);
    drag(&mut doc, &[t], &v, Point::new(r.x1, r.center().y), Point::new(r.x1 - 60., r.center().y), 0);
    assert_eq!(get(&doc, t, "text.sizing").as_str(), Some("auto_height"));
    assert_eq!(get(&doc, t, "transform2d.sx").as_f64(), Some(1.));
    assert!((get(&doc, t, "size.w").as_f64().unwrap() - (r.width() - 60.)).abs() < 1e-3);
}

/// Pulling one side leaves the other where it is, whichever point the text
/// is placed by.
#[test]
fn a_text_placed_by_a_point_resizes_from_the_side_pulled() {
    for points in ["", r#"text.anchor="middle" text.baseline="middle""#, r#"text.anchor="end" text.baseline="alphabetic""#, r#"text.baseline="capitals""#] {
        let (mut doc, ids, v) = build(&format!(r#"<text id="$t" x="300" y="200" content="some words to wrap" font.size="20" {points}/>"#));
        let t = ids["$t"];
        let r = place(&doc, t);
        drag(&mut doc, &[t], &v, Point::new(r.x1, r.center().y), Point::new(r.x1 - 60., r.center().y), 0);
        let now = place(&doc, t);
        assert!((now.x0 - r.x0).abs() < 1e-3 && (now.y0 - r.y0).abs() < 1e-3 && (now.x1 - (r.x1 - 60.)).abs() < 1e-3, "{points}: {r:?} {now:?}");
    }
}

#[test]
fn an_ellipse_opens_into_a_pie_and_a_ring() {
    let (mut doc, ids, v) = build(r#"<ellipse id="$e" x="100" y="100" rx="100" ry="100"/>"#);
    let e = ids["$e"];
    let arc = |doc: &Store| ["arc.start", "arc.sweep", "arc.inner"].map(|k| doc.resolved(e, k.parse().unwrap()).unwrap().as_f64().unwrap());
    drag(&mut doc, &[e], &v, Point::new(186., 100.), Point::new(100., 190.), 1);
    assert!((arc(&doc)[1] - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    // The middle's dot, out to half the radius.
    drag(&mut doc, &[e], &v, Point::new(100., 100.), Point::new(150., 100.), 0);
    assert!((arc(&doc)[2] - 0.5).abs() < 1e-9);
}
