#[allow(dead_code)]
#[path = "../../core/clock.rs"]
mod clock;
#[path = "../boxes.rs"]
mod boxes;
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
    let mut snap = snap::Snap::begin(&doc, &Default::default(), &v, &[id], Point::new(15., 15.)).unwrap();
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
    let mut snap = snap::Snap::begin(&doc, &Default::default(), &v, &[id], Point::new(15., 15.)).unwrap();
    let p = Point::new(64., 42.);
    assert_eq!(snap.update(&v, p, 0), Point::new(65., 45.));
    assert!(snap.guides().is_empty());
    assert_eq!(snap.update(&v, p, 1), Point::new(65., 15.));
    assert_eq!(snap.update(&v, p, 8), p);
}
