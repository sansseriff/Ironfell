#[allow(dead_code)]
#[path = "../../core/clock.rs"]
mod clock;
#[path = "../boxes.rs"]
mod boxes;
#[allow(dead_code)]
#[path = "../shapes.rs"]
mod shapes;
#[allow(dead_code)]
#[path = "../select.rs"]
mod select;
#[path = "../snap.rs"]
mod snap;
use iron_document::{Actor, NodeId, Store, TransactionInput};
use kurbo::{Affine, Point};

struct View {
    page: NodeId,
    policy: iron_document::contexts::Values,
    rect: [u32; 4],
    transform: Affine,
    dpr: f64,
}

fn scene(grid: &str) -> (Store, View, NodeId) {
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(
        &doc,
        &format!(
            r#"<edit>
      <composition id="$page" name="page" dims="2d" grid="{grid}">
        <rect id="$m" x="10" y="10" w="20" h="20"/>
        <rect x="80" y="100" w="30" h="30"/>
        <rect x="79" y="150" w="30" h="30" affords.style="snap.target: no"/>
        <rect x="{{= $m.transform2d.x + 69}}" y="135" w="10" h="10"/>
        <rect x="79" y="800" w="30" h="30"/>
      </composition>
    </edit>"#
        ),
        None,
    )
    .unwrap_or_else(|e| panic!("{}", e.message()));
    let id = plan.aliases["$m"];
    let v = View {
        policy: Default::default(),
        page: plan.aliases["$page"],
        rect: [50, 30, 800, 800],
        transform: Affine::scale(4.),
        dpr: 2.,
    };
    doc.apply(TransactionInput {
        label: "test".into(),
        actor: Actor::Human,
        ts: 0,
        exact: false,
        idempotency_key: None,
        ops: plan.ops,
    })
    .unwrap();
    (doc, v, id)
}

#[test]
fn sibling_guides_in_panel_pixels() {
    let (doc, v, id) = scene("off");
    let mut snap = snap::Snap::begin(&doc, &Default::default(), &v, Affine::IDENTITY, &[id], Point::new(15., 15.), true).unwrap();
    let p = Point::new(64., 42.);
    assert_eq!(snap.update(&v, p, 0), Point::new(65., 42.));
    assert_eq!(
        snap.guides().elements()[0],
        kurbo::PathEl::MoveTo(Point::new(320., 148.))
    );
    assert_eq!(snap.update(&v, p, 1), Point::new(65., 15.));
    for bypass in [2, 8] {
        assert_eq!(snap.update(&v, p, bypass), p);
        assert!(snap.guides().is_empty());
    }
    assert_eq!(snap.update(&v, Point::new(62., 42.), 0), Point::new(62., 42.));
}

#[test]
fn grid_snaps_box_origin_and_suppresses_guides() {
    let (doc, v, id) = scene("lines");
    let mut snap = snap::Snap::begin(&doc, &Default::default(), &v, Affine::IDENTITY, &[id], Point::new(15., 15.), true).unwrap();
    let p = Point::new(64., 42.);
    assert_eq!(snap.update(&v, p, 0), Point::new(65., 45.));
    assert!(snap.guides().is_empty());
    assert_eq!(snap.update(&v, p, 1), Point::new(65., 15.));
    assert_eq!(snap.update(&v, p, 8), p);
}

#[test]
fn a_resized_edge_meets_a_siblings_and_the_grid() {
    // The mover is (10, 10) to (30, 30); a sibling starts at x 80.
    let frame = Affine::new([20., 0., 0., 20., 10., 10.]);
    let (corner, held) = (Point::new(1., 1.), Point::ORIGIN);
    let (doc, v, id) = scene("off");
    let at = Point::new(30., 30.);
    let begin = |doc: &Store, v: &View, id| snap::Snap::begin(doc, &Default::default(), v, Affine::IDENTITY, &[id], at, true).unwrap();
    let mut s = begin(&doc, &v, id);
    let p = Point::new(78., 45.);
    assert_eq!(s.resize(&v, frame, corner, held, p, 0), Point::new(80., 45.));
    assert!(!s.guides().is_empty());
    // About the centre, the left edge at -38 moves the other way.
    let middle = Point::new(0.5, 0.5);
    assert_eq!(s.resize(&v, frame, corner, middle, p, 4), Point::new(80., 45.));
    assert_eq!(s.resize(&v, frame, corner, held, p, 2), p);
    assert_eq!(s.resize(&v, frame * Affine::rotate(0.2), corner, held, p, 0), p);
    let (doc, v, id) = scene("lines");
    let mut s = begin(&doc, &v, id);
    assert_eq!(s.resize(&v, frame, corner, held, Point::new(72., 45.), 0), Point::new(80., 40.));
    assert!(s.guides().is_empty());
}

#[test]
fn shapes_in_an_artboard_meet_each_other_and_its_edges() {
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(
        &doc,
        r#"<edit>
      <composition id="$in" name="in" dims="2d"><rect id="$m" x="10" y="10" w="20" h="20"/><rect x="60" y="50" w="30" h="30"/></composition>
      <composition id="$page" name="page" dims="2d"><embed id="$e" source="$in" x="100" y="0" sx="2" sy="2"/></composition>
    </edit>"#,
        None,
    )
    .unwrap_or_else(|e| panic!("{}", e.message()));
    let (id, page) = (plan.aliases["$m"], plan.aliases["$page"]);
    let input = TransactionInput {
        label: "test".into(),
        actor: Actor::Human,
        ts: 0,
        exact: false,
        idempotency_key: None,
        ops: plan.ops,
    };
    doc.apply(input).unwrap();
    let v = View {
        page,
        policy: Default::default(),
        rect: [0, 0, 800, 800],
        transform: Affine::IDENTITY,
        dpr: 1.,
    };
    let source = iron_document::composition::composition_of(doc.tree(), id).unwrap();
    let space = select::space(&doc, source, page).unwrap();
    assert_eq!(space * Point::new(10., 10.), Point::new(120., 20.));
    // On the page the shape starts at x 120 and the other at 220.
    let mut s = snap::Snap::begin(&doc, &Default::default(), &v, space, &[id], Point::new(130., 30.), true).unwrap();
    assert_eq!(s.update(&v, Point::new(227., 45.), 0).x, 230.);
}
