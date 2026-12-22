use crop::Crop;
use iron_document::{Actor, AssetRef, NodeId, Op, Slot, Store, TransactionInput, Value};
use kurbo::{Affine, Point};

struct View {
    transform: Affine,
}
impl View {
    fn reach(&self) -> f64 {
        2.
    }
}
mod tools {
    #[derive(Default)]
    pub struct Overlay {
        pub outline: kurbo::BezPath,
        pub anchors: Vec<kurbo::Point>,
    }
}
#[path = "../crop.rs"]
mod crop;

fn scene() -> (Store, NodeId, View) {
    let mut doc = Store::new();
    let mut plan = iron_document::edit::plan(
        &doc,
        r#"<edit><composition name="page" dims="2d">
        <group transform2d.rot="0.3" transform2d.sx="1.5">
        <raster id="$photo" x="10" y="20" w="100" h="60" transform2d.rot="0.6"
            transform2d.sx="-2" raster.cols="500" raster.rows="240"/>
        </group></composition></edit>"#,
        None,
    )
    .unwrap_or_else(|f| panic!("{}", f.message()));
    let id = plan.aliases["$photo"];
    plan.ops.push(Op::Set {
        id,
        path: "raster.values".parse().unwrap(),
        slot: Slot::Const(Value::Asset(AssetRef::parse(&"e".repeat(64)).unwrap())),
    });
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
            transform: Affine::scale(2.),
        },
    )
}

fn check(doc: &Store, id: NodeId, expected: [f64; 6]) {
    for (key, value) in ["frame.x0", "frame.y0", "frame.x1", "frame.y1", "size.w", "size.h"]
        .into_iter()
        .zip(expected)
    {
        let n = doc.resolved(id, key.parse().unwrap()).unwrap().as_f64().unwrap();
        assert!((n - value).abs() < 1e-7, "{key} = {n}, expected {value}");
    }
}

#[test]
fn trim_pan_restore_and_undo() {
    let (mut doc, id, v) = scene();
    let m = Affine::new(doc.world_affine(id).0);
    let at = |x, y| m * Point::new(x, y);
    let mut crop = Crop::begin(&mut doc, id).unwrap();
    assert_eq!(crop.id(), id);
    let o = crop.overlay(&doc, &v);
    assert_eq!(o.anchors.len(), 8);
    assert_eq!(o.anchors[0], v.transform * at(0., 0.));
    assert!(crop.press(&doc, at(0., 0.), &v));
    crop.motion(&mut doc, at(20., 10.));
    crop.release();
    check(&doc, id, [100., 40., 500., 240., 80., 50.]);
    let after = Affine::new(doc.world_affine(id).0);
    assert!((after * Point::new(80., 50.)).distance(at(100., 60.)) < 1e-8);
    assert!(crop.press(&doc, at(50., 30.), &v));
    crop.motion(&mut doc, at(60., 100.));
    crop.release();
    check(&doc, id, [50., 0., 450., 200., 80., 50.]);
    assert_eq!(after, Affine::new(doc.world_affine(id).0));
    assert!(crop.press(&doc, at(20., 30.), &v));
    crop.motion(&mut doc, at(-100., 30.));
    crop.release();
    check(&doc, id, [0., 0., 450., 200., 90., 50.]);
    assert!(!crop.press(&doc, at(-50., -50.), &v));
    crop.finish(&mut doc, false, 1);
    check(&doc, id, [0., 0., 450., 200., 90., 50.]);
    doc.undo(2).unwrap().unwrap();
    assert_eq!(m, Affine::new(doc.world_affine(id).0));
    assert!(doc.resolved(id, "frame.x1".parse().unwrap()).is_none());
}

#[test]
fn zoom_clamp_cancel_and_stale_session() {
    let (mut doc, id, v) = scene();
    let m = Affine::new(doc.world_affine(id).0);
    let mut crop = Crop::begin(&mut doc, id).unwrap();
    let at = m * Point::new(25., 30.);
    crop.zoom(&mut doc, at, 0.5_f64.ln() / 0.002);
    check(&doc, id, [62.5, 60., 312.5, 180., 100., 60.]);
    crop.zoom(&mut doc, at, 1e5);
    assert!(doc.resolved(id, "frame.x1".parse().unwrap()).is_none());
    assert!(crop.press(&doc, m * Point::new(100., 60.), &v));
    crop.motion(&mut doc, m * Point::new(-20., -20.));
    check(&doc, id, [0., 0., 1., 1., 0.2, 0.25]);
    crop.finish(&mut doc, true, 1);
    assert!(doc.resolved(id, "frame.x1".parse().unwrap()).is_none());
    let mut crop = Crop::begin(&mut doc, id).unwrap();
    let next = doc.begin_gesture(&[id]);
    crop.zoom(&mut doc, at, -100.);
    crop.finish(&mut doc, false, 2);
    assert_eq!(doc.active_gesture(), Some(next));
}

#[test]
fn reopening_reads_committed_edges_and_escape_restores_them() {
    let (mut doc, id, v) = scene();
    let m = Affine::new(doc.world_affine(id).0);
    let mut crop = Crop::begin(&mut doc, id).unwrap();
    let right = m * Point::new(100., 30.);
    let middle = m * Point::new(50., 30.);
    assert!(crop.press(&doc, right, &v));
    crop.motion(&mut doc, middle);
    crop.finish(&mut doc, false, 1);
    check(&doc, id, [0., 0., 250., 240., 50., 60.]);
    let mut crop = Crop::begin(&mut doc, id).unwrap();
    assert!(crop.press(&doc, middle, &v));
    crop.motion(&mut doc, right);
    check(&doc, id, [0., 0., 500., 240., 100., 60.]);
    crop.finish(&mut doc, true, 2);
    check(&doc, id, [0., 0., 250., 240., 50., 60.]);
}
