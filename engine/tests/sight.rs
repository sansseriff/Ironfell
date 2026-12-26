use glam::{DAffine3, DQuat, DVec3, Vec3};
use iron_document::{Actor, Dim, NodeId, Op, Slot, Store, TransactionInput, Value};
use serde_json::{Value as Json, json};
#[allow(dead_code)]
mod forward {
    pub struct Geometry {
        pub vertices: Vec<[f32; 10]>,
        pub indices: Vec<u32>,
        pub lines: bool,
    }
}
#[allow(dead_code)]
#[path = "../sight.rs"]
mod sight;
#[allow(dead_code)]
#[path = "../solids.rs"]
mod solids;
#[allow(dead_code)]
#[path = "../stage.rs"]
mod stage;

fn apply(doc: &mut Store, ops: Vec<Op>) {
    let input = TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false, ops };
    doc.apply(input).unwrap();
}
fn scene(markup: &str) -> (Store, impl Fn(&str) -> NodeId) {
    let mut doc = Store::new();
    let markup = format!(r#"<edit><composition id="$c" name="world" dims="3d">{markup}</composition></edit>"#);
    let plan = iron_document::edit::plan(&doc, &markup, None).unwrap_or_else(|e| panic!("{}", e.message()));
    apply(&mut doc, plan.ops);
    let ids = plan.aliases;
    (doc, move |n: &str| ids[n])
}
fn ask(doc: &Store, page: NodeId, q: Json) -> Result<Json, String> {
    sight::Solids::default().ask(doc, page, &q, None)
}
fn near(v: &Json, to: &[f64]) -> bool {
    let v: Vec<f64> = serde_json::from_value(v.clone()).unwrap();
    v.len() == to.len() && v.iter().zip(to).all(|(a, b)| (a - b).abs() < 1e-6)
}
fn sheet(positions: Vec<f64>, indices: Vec<f64>) -> Value {
    let s = |v| Value::series(v, Dim::NONE);
    Value::record("indexed", [("positions", s(positions)), ("indices", s(indices))])
}

#[test]
fn rays_meet_the_nearest_triangle_from_either_side() {
    let (mut doc, id) = scene(r#"<mesh id="$m" asset="indexed" x="10" y="0" z="0"/>"#);
    let at = |z: f64| [1., 0., z, 3., 0., z, 1., 2., z];
    let geometry = sheet([at(0.), at(1.), at(-1.)].concat(), (0..9).map(f64::from).collect());
    apply(&mut doc, vec![Op::Set { id: id("$m"), path: "mesh.geometry".parse().unwrap(), slot: Slot::Const(geometry) }]);
    let all = ask(&doc, id("$c"), json!({})).unwrap();
    assert!(near(&all[0]["min"], &[11., 0., -1.]) && near(&all[0]["max"], &[13., 2., 1.]));
    for (z, way, triangle) in [(5., -1., 1), (-5., 1., 2)] {
        let hit = ask(&doc, id("$c"), json!({"ray":{"origin":[11.5, 0.5, z],"direction":[0, 0, way * 3.]}})).unwrap();
        assert_eq!((&hit[0]["triangle"], &hit[0]["distance"]), (&json!(triangle), &json!(4.)));
        assert!(near(&hit[0]["point"], &[11.5, 0.5, z + way * 4.]));
    }
    assert_eq!(ask(&doc, id("$c"), json!({"ray":{"origin":[0, 0, 5],"direction":[0, 0, -1]}})).unwrap(), json!([]));
    assert!(ask(&doc, id("$c"), json!({"ray":{"origin":[0, 0, 5],"direction":[0, 0, 0]}})).is_err());
}

#[test]
fn a_camera_projects_picks_and_says_what_hides_what() {
    let (doc, id) = scene(
        r#"<camera id="$cam" x="0" y="0" z="6"/><mesh id="$back" asset="cube"/><mesh id="$front" asset="cube" x="0.5" y="0" z="2"/>
           <mesh id="$away" asset="cube" x="100" y="0" z="0"/><mesh id="$behind" asset="cube" x="0" y="0" z="20"/><mesh id="$photo" asset="image"/>"#,
    );
    let look = |more: Json| {
        let mut q = json!({"camera": id("$cam"), "viewport": [600, 400]});
        q.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        ask(&doc, id("$c"), q)
    };
    let p = look(json!({"project": [1, -1, 0]})).unwrap();
    assert!(p[0].as_f64().unwrap() > 300. && p[1].as_f64().unwrap() > 200. && p[2] == json!(6.));
    let back = look(json!({"pixel": [p[0], p[1]], "depth": p[2]})).unwrap();
    assert!(near(&back, &[1., -1., 0.]));
    assert!(look(json!({"project": [0, 0, 7]})).is_err());
    // Distances are from the eye.
    let hits = look(json!({"pixel": [300, 200]})).unwrap();
    assert_eq!((&hits[0]["id"], &hits[1]["id"]), (&json!(id("$front")), &json!(id("$back"))));
    assert!((hits[0]["distance"].as_f64().unwrap() - 3.5).abs() < 1e-9);
    let sees = |name: &str| look(json!({"visibility": id(name)})).unwrap();
    let seen = sees("$back");
    assert_eq!((&seen["status"], &seen["occluders"][0]["id"]), (&json!("nearest"), &json!(id("$front"))));
    assert!(seen["counts"]["occluded"].as_u64().unwrap() > 0);
    assert_eq!(sees("$front")["occluders"], json!([]));
    assert_eq!(sees("$away")["reason"], json!("off-screen"));
    assert_eq!(sees("$behind")["reason"], json!("behind-near-plane"));
    let why = look(json!({"visibility": id("$photo")})).unwrap_err();
    assert!(why.contains("image size"), "{why}");
}

/// 400 by 200 px is 2 by 1 units, and a crop keeps the scale.
#[test]
fn an_image_plane_is_as_large_as_its_crop() {
    let hash = "ab".repeat(32);
    let markup = format!(
        r#"<mesh id="$p" asset="image" image="{hash}" image_width="400" image_height="200" crop_left="0.5" crop_top="0.5"/>"#
    );
    let (doc, id) = scene(&markup);
    let all = ask(&doc, id("$c"), json!({})).unwrap();
    assert!(near(&all[0]["min"], &[-0.5, -0.25, 0.]) && near(&all[0]["max"], &[0.5, 0.25, 0.]));
    for z in [3., -3.] {
        let hits = |x: f64| ask(&doc, id("$c"), json!({"ray":{"origin":[x, 0.2, z],"direction":[0, 0, -z]}})).unwrap();
        assert_eq!(hits(0.49)[0]["id"], json!(id("$p")));
        assert_eq!(hits(0.51), json!([]));
    }
}

#[test]
fn geometry_that_is_not_one_is_left_out_and_says_why() {
    let (mut doc, id) = scene(r#"<camera id="$cam" x="0" y="0" z="6"/><mesh id="$m" asset="indexed"/><mesh id="$ok" asset="cube"/>"#);
    apply(&mut doc, vec![Op::Set { id: id("$m"), path: "mesh.geometry".parse().unwrap(), slot: Slot::Const(sheet(vec![0.; 9], vec![0., 1., 3.])) }]);
    assert_eq!(ask(&doc, id("$c"), json!({})).unwrap().as_array().unwrap().len(), 1);
    let why = ask(&doc, id("$c"), json!({"camera": id("$cam"), "viewport": [400, 300], "visibility": id("$m")})).unwrap_err();
    assert!(why.contains("vertex index 3 out of range"), "{why}");
}

/// The tree against trying every triangle, over solids turned and squashed.
#[test]
fn the_tree_finds_what_trying_every_triangle_does() {
    let mut n = 7u64;
    let mut random = || {
        n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (n >> 40) as f64 / (1u64 << 24) as f64 * 2. - 1.
    };
    let mut vertices = Vec::new();
    for _ in 0..3000 {
        let at = [random(), random(), random()];
        for _ in 0..3 {
            let p = at.map(|x| (x + 0.08 * random()) as f32);
            vertices.push([p[0], p[1], p[2], 0., 0., 1., 1., 1., 1., 1.]);
        }
    }
    let every = vertices.clone();
    let count = vertices.len() as u32;
    let shape = solids::Shape::new(forward::Geometry { vertices, indices: (0..count).collect(), lines: false }).unwrap();
    let mut found = 0;
    for _ in 0..400 {
        let turn = DQuat::from_scaled_axis(DVec3::new(random(), random(), random()) * 3.);
        let pose = DAffine3::from_scale_rotation_translation(DVec3::new(2., -0.3, 1.), turn, DVec3::new(random(), 0., 4.));
        let origin = pose.transform_point3(DVec3::new(random(), random(), random()) * 3.);
        let to = pose.transform_point3(DVec3::new(random(), random(), random()));
        let ray = solids::Ray { origin, direction: (to - origin).normalize() };
        // One triangle alone has no tree to go wrong.
        let alone = every.chunks_exact(3).enumerate().filter_map(|(i, t)| {
            let one = forward::Geometry { vertices: t.to_vec(), indices: vec![0, 1, 2], lines: false };
            Some((solids::Shape::new(one).unwrap().hit(&pose, &ray)?.distance, i))
        });
        let best = alone.min_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(shape.hit(&pose, &ray).map(|h| (h.distance, h.triangle)), best);
        found += usize::from(best.is_some());
        let (lo, hi) = shape.fills(&pose);
        let out = shape.around(&pose).unwrap();
        assert!(lo.cmpge(out.0 - 1e-6).all() && hi.cmple(out.1 + 1e-6).all());
    }
    assert!(found > 200, "{found}");
    assert!(shape.half().cmpgt(Vec3::ZERO).all());
}

#[test]
fn a_section_discards_only_the_removed_hits_and_picks_the_cap_as_its_owner() {
    let (mut doc, id) = scene(r#"<mesh id="$m" asset="indexed" x="10" y="0" z="0" sx="1" sy="1" sz="2"/>"#);
    let at = |z: f64| [1., 0., z, 3., 0., z, 1., 2., z];
    let surface = sheet([at(1.), at(-1.)].concat(), (0..6).map(f64::from).collect());
    let ray = json!({"ray":{"origin":[11.5,0.5,5],"direction":[0,0,-1]}});
    let mut solids = sight::Solids::default();
    for (cap, z, triangle) in [(false, -2., 1), (true, 0., 2)] {
        let mut fields = vec![("plane", Value::series(vec![0.,0.,-1.,0.], Dim::NONE))];
        if cap { fields.push(("cap", sheet(at(0.).to_vec(), vec![0.,1.,2.]))); }
        let value = Value::record("record", [("surface", surface.clone()), ("clip", Value::record("record", fields))]);
        apply(&mut doc, vec![Op::Set { id: id("$m"), path: "mesh.geometry".parse().unwrap(), slot: Slot::Const(value) }]);
        let hits = solids.ask(&doc, id("$c"), &ray, None).unwrap();
        assert_eq!(hits[0]["id"], json!(id("$m")));
        assert_eq!(hits[0]["triangle"], json!(triangle));
        assert!(near(&hits[0]["point"], &[11.5,0.5,z]));
    }
}

#[test]
fn out_of_order_sections_hold_the_last_matched_revision() {
    let (mut doc, id) = scene(r#"<mesh id="$m" asset="indexed"/>"#);
    let mut shapes = iron_document::tables::HashMap::default();
    let mut model: Option<solids::Model> = None;
    for (body, cut, expected) in [(1,1,1), (1,2,1), (2,2,2), (3,2,2), (3,3,3)] {
        let data = iron_document::query::from_plain(&json!({
            "surface":{"revision":body,"positions":[0,0,0, 1,0,0, 0,1,0], "indices":[0,1,2]},
            "clip":{"revision":cut,"plane":[1,0,0,cut]}
        }));
        apply(&mut doc, vec![Op::Set { id: id("$m"), path: "mesh.geometry".parse().unwrap(), slot: Slot::Const(data) }]);
        let prior = model.as_ref().map(|m| m.shape.geometry.clone());
        let next = solids::Model::read(&doc, id("$m"), "mesh", model, &mut shapes, &mut Default::default()).unwrap();
        assert_eq!(next.shape.plane.unwrap().w, expected as f32);
        if let Some(old) = prior { assert!(std::rc::Rc::ptr_eq(&old, &next.shape.geometry)); }
        model = Some(next);
    }
}

#[test]
fn shared_columns_keep_distinct_picks_and_one_geometry() {
    let (mut doc,id) = scene(r#"<mesh id="$a" asset="indexed"/><mesh id="$b" asset="indexed" x="3" y="0" z="0"/>"#);
    let triangle = sheet(vec![0.,0.,0., 1.,0.,0., 0.,1.,0.],vec![0.,1.,2.]);
    apply(&mut doc, ["$a","$b"].map(|name| Op::Set {
        id: id(name), path: "mesh.geometry".parse().unwrap(), slot: Slot::Const(triangle.clone())
    }).to_vec());
    let mut copies = solids::Copies::default();
    let mut read = |name| solids::Model::read(&doc,id(name),"mesh",None,&mut Default::default(), &mut copies).unwrap();
    assert!(std::rc::Rc::ptr_eq(&read("$a").shape,&read("$b").shape));
    for (x,name) in [(0.2,"$a"),(3.2,"$b")] {
        let hits = ask(&doc,id("$c"),json!({"ray":{"origin":[x,0.2,1],"direction":[0,0,-1]}})).unwrap();
        assert_eq!(hits[0]["id"],json!(id(name)));
    }
}
