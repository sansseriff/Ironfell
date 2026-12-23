//! The camera a 3D page is seen by, and the handles drawn over it.
use glam::{DAffine3, DMat4, DVec3};
use iron_document::{Actor, NodeId, Op, Store, TransactionInput};
use kurbo::{Affine, Point};
#[allow(dead_code)]
#[path = "../gizmo.rs"]
mod gizmo;
#[allow(dead_code)]
#[path = "../stage.rs"]
mod stage;
use gizmo::{Drag, Gizmo, Part};
use stage::Stage;

fn apply(doc: &mut Store, ops: Vec<Op>) {
    let input = TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, exact: false, ops };
    doc.apply(input).unwrap();
}
fn scene(markup: &str) -> (Store, impl Fn(&str) -> NodeId + use<>) {
    let mut doc = Store::new();
    let markup = format!(r#"<edit><composition id="$c" name="world" dims="3d">{markup}</composition></edit>"#);
    let plan = iron_document::edit::plan(&doc, &markup, None).unwrap_or_else(|e| panic!("{}", e.message()));
    apply(&mut doc, plan.ops);
    let ids = plan.aliases;
    (doc, move |n: &str| ids[n])
}
/// Ten away along `from`, looking at the origin, 800 by 600.
fn look(page: NodeId, from: DVec3, to_camera: Affine) -> Stage {
    let eye = DAffine3::from_mat4(DMat4::look_at_rh(from.normalize() * 10., DVec3::ZERO, DVec3::Y).inverse());
    let clip = DMat4::perspective_infinite_reverse_rh(1., 800. / 600., 0.01) * DMat4::from(eye.inverse());
    Stage::new("v".into(), page, None, eye, clip, [800, 600], to_camera).unwrap()
}
fn vec3(doc: &Store, id: NodeId, key: &str) -> DVec3 {
    DVec3::from_array(["x","y","z"].map(|a| doc.resolved(id, format!("transform3d.{key}{a}").parse().unwrap()).unwrap().as_f64().unwrap()))
}
/// Hold `part` at `from` and let go at `to`.
fn pull(doc: &mut Store, s: &Stage, ids: &[NodeId], from: Point, to: Point, shift: bool) -> Part {
    let part = Gizmo::on(doc, s, ids, 1.).unwrap().hit(from).expect("a handle there");
    let mut d = Drag::part(doc, s, ids, part, from, 1.).unwrap();
    doc.begin_gesture(ids);
    let by = to - from;
    (1..=10).for_each(|i| d.update(doc, from + by * (i as f64 / 10.), shift));
    doc.commit_gesture("t", Actor::Human, 0).unwrap().unwrap();
    part
}
const ISO: DVec3 = DVec3::new(1., 0.8, 1.4);
fn close(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} is not {b}");
}

#[test]
fn a_point_shows_where_its_ray_leaves_from() {
    let (_, id) = scene("");
    for m in [Affine::IDENTITY, Affine::new([1.5, 0.2, -0.1, 2., 30., -40.])] {
        let s = look(id("$c"), ISO, m);
        for p in [DVec3::ZERO, DVec3::new(1., -2., 0.5), DVec3::new(-3., 1., 2.)] {
            let at = s.project(p).unwrap();
            let r = s.ray(at);
            assert!((p - r.origin).normalize().dot(r.direction) > 1. - 1e-12);
        }
        let step = s.pixel(DVec3::ZERO).unwrap();
        let right = s.eye.matrix3.x_axis;
        let px = s.project(right * step).unwrap().distance(s.project(DVec3::ZERO).unwrap());
        assert!((px - 1.).abs() < 1e-3, "{px}");
        assert!(s.project(s.eye.translation + s.eye.matrix3.z_axis).is_none(), "behind");
    }
}

#[test]
fn a_page_standing_there_is_pointed_at_through_the_camera() {
    let (_, id) = scene("");
    let s = look(id("$c"), ISO, Affine::translate((-20., 10.)));
    let pose = DAffine3::from_scale_rotation_translation(
        DVec3::new(1.5, 1., 1.),
        glam::DQuat::from_euler(glam::EulerRot::XYZ, 0.3, -0.4, 0.2),
        DVec3::new(0.5, 0.2, -1.),
    );
    let on = s.onto(&pose, Point::new(10., 20.)).unwrap();
    for p in [Point::new(10., 20.), Point::new(250., -30.), Point::new(60., 300.)] {
        let world = pose.transform_point3(DVec3::new((p.x - 10.) / 100., -(p.y - 20.) / 100., 0.));
        let at = s.project(world).unwrap();
        let q = on * DVec3::new(at.x, at.y, 1.);
        assert!(q.z > 0. && Point::new(q.x / q.z, q.y / q.z).distance(p) < 1e-6);
    }
}

#[test]
fn each_handle_changes_its_own_number() {
    let (mut doc, id) = scene(r#"<mesh id="$m" asset="cube"/>"#);
    let (page, m) = (id("$c"), id("$m"));
    let s = look(page, ISO, Affine::IDENTITY);
    let unit = s.pixel(DVec3::ZERO).unwrap();
    let on = |v: DVec3| s.project(v * unit).unwrap();
    for i in 0..3 {
        let axis = DVec3::AXES[i];
        let part = pull(&mut doc, &s, &[m], on(axis * 112.), on(axis * 170.), false);
        assert_eq!(part, Part::Move(i));
        close(vec3(&doc, m, ""), axis * 58. * unit);
        doc.undo(0).unwrap();
        let part = pull(&mut doc, &s, &[m], on(axis * 52.), on(axis * 104.), false);
        assert_eq!(part, Part::Scale(i));
        close(vec3(&doc, m, "s"), DVec3::ONE + axis);
        doc.undo(0).unwrap();
        let across = (DVec3::ONE - axis) * 27.;
        let part = pull(&mut doc, &s, &[m], on(across), on(across * 2.), false);
        assert_eq!(part, Part::Slide(i));
        close(vec3(&doc, m, ""), across * unit);
        doc.undo(0).unwrap();
        // The near half of a ring: from between the other axes, a little on.
        let (u, v) = (DVec3::AXES[(i + 1) % 3], DVec3::AXES[(i + 2) % 3]);
        let at = |a: f64| on((u * a.cos() + v * a.sin()) * 75.);
        let part = pull(&mut doc, &s, &[m], at(0.6), at(1.0), false);
        assert_eq!(part, Part::Turn(i));
        close(vec3(&doc, m, "r"), axis * 0.4);
        doc.undo(0).unwrap();
        pull(&mut doc, &s, &[m], at(0.6), at(1.0), true);
        close(vec3(&doc, m, "r"), axis * (30f64).to_radians());
        doc.undo(0).unwrap();
    }
    let middle = on(DVec3::ZERO);
    for a in [0.1, 1.2, 2.2, 5.] {
        let at = middle + kurbo::Vec2::from_angle(a) * 90.;
        assert_eq!(Gizmo::on(&doc, &s, &[m], 1.).unwrap().hit(at), Some(Part::Roll), "at {a}");
    }
    assert_eq!(Gizmo::on(&doc, &s, &[m], 1.).unwrap().hit(middle + kurbo::Vec2::new(0., 140.)), None);
    // Straight on, where the X ring is a line.
    let s = look(page, DVec3::new(0., 0.5743f64.sin(), 0.5743f64.cos()), Affine::IDENTITY);
    let at = middle + kurbo::Vec2::new(90., -90.) / 2f64.sqrt();
    assert_eq!(Gizmo::on(&doc, &s, &[m], 1.).unwrap().hit(at), Some(Part::Roll));
}

#[test]
fn an_edge_on_ring_and_several_nodes_still_turn() {
    let (mut doc, id) = scene(r#"<mesh id="$a" asset="cube" x="-1" y="0" z="0"/><mesh id="$b" asset="cube" x="1" y="0" z="0"/>"#);
    let (page, ids) = (id("$c"), [id("$a"), id("$b")]);
    let s = look(page, DVec3::Z, Affine::IDENTITY);
    let middle = s.project(DVec3::ZERO).unwrap();
    // The Z ring faces the camera: a quarter turn swaps the two onto y.
    let at = |a: f64| middle + kurbo::Vec2::from_angle(a) * 75.;
    let mut d = Drag::part(&doc, &s, &ids, Part::Turn(2), at(-0.7), 1.).unwrap();
    doc.begin_gesture(&ids);
    for k in 1..=9 {
        d.update(&mut doc, at(-0.7 - k as f64 * std::f64::consts::PI / 18.), false);
    }
    doc.commit_gesture("t", Actor::Human, 0).unwrap().unwrap();
    close(vec3(&doc, ids[1], ""), DVec3::Y);
    close(vec3(&doc, ids[0], ""), -DVec3::Y);
    doc.undo(0).unwrap();
    // The Y ring is a line across: a radius along it is a radian.
    let mut d = Drag::part(&doc, &s, &ids[1..], Part::Turn(1), middle, 1.).unwrap();
    doc.begin_gesture(&ids);
    d.update(&mut doc, middle + kurbo::Vec2::new(75., 0.), false);
    doc.commit_gesture("t", Actor::Human, 0).unwrap().unwrap();
    assert!(vec3(&doc, ids[1], "r").distance(DVec3::Y) < 0.02);
}

#[test]
fn a_held_body_stays_under_the_pointer() {
    let (mut doc, id) = scene(
        r#"<mesh id="$m" asset="cube" x="1" y="0.2" z="0" rx="0" ry="0.7" rz="0" sx="2" sy="2" sz="2"/>"#,
    );
    let m = id("$m");
    let s = look(id("$c"), ISO, Affine::IDENTITY);
    let on = stage::pose(&doc, m).transform_point3(DVec3::new(0.2, 0.3, 0.5));
    let from = s.project(on).unwrap();
    for ground in [false, true] {
        let mut d = Drag::body(&doc, &s, &[m], on, ground);
        doc.begin_gesture(&[m]);
        let to = from + kurbo::Vec2::new(60., 25.);
        d.update(&mut doc, to, false);
        doc.commit_gesture("t", Actor::Human, 0).unwrap().unwrap();
        let now = stage::pose(&doc, m).transform_point3(DVec3::new(0.2, 0.3, 0.5));
        assert!(s.project(now).unwrap().distance(to) < 1e-6);
        assert!(!ground || (now.y - on.y).abs() < 1e-9, "over the ground");
        doc.undo(0).unwrap();
    }
}

#[test]
fn a_box_is_twelve_edges_and_a_sheet_four() {
    let (_, id) = scene("");
    let s = look(id("$c"), ISO, Affine::IDENTITY);
    let count = |half| stage::edges(&s, &DAffine3::IDENTITY, DVec3::ZERO, half).segments().count();
    assert_eq!(count(DVec3::ONE), 12);
    assert_eq!(count(DVec3::new(1., 1., 0.)), 4);
}

#[test]
fn world_y_arrow_drives_the_local_x_input_under_a_quarter_turn() {
    let (mut doc, id) = scene(r#"<let id="$d" value="0"/><group rz="1.5707963267948966">
        <mesh id="$m" asset="cube" x="{= $d}" y="{= $d * $d}"/>
    </group>"#);
    let (m, d) = (id("$m"), id("$d"));
    let s = look(id("$c"), ISO, Affine::IDENTITY);
    assert!(Gizmo::on(&doc, &s, &[], 1.).is_none());
    let unit = s.pixel(DVec3::ZERO).unwrap();
    let on = |px| s.project(DVec3::Y * unit * px).unwrap();
    assert_eq!(pull(&mut doc, &s, &[m], on(112.), on(170.), false), Part::Move(1));
    let read = |doc: &Store| doc.resolved(d, "let.value".parse().unwrap()).unwrap().as_f64().unwrap();
    assert!((read(&doc) - 58. * unit).abs() < 1e-8);
    doc.undo(0).unwrap().unwrap();
    assert_eq!(read(&doc), 0.);
}

#[test]
fn coupled_axes_follow_the_arrow_or_largest_body_motion() {
    for factor in [1., 2.] {
        let (mut doc, id) = scene(&format!(r#"<let id="$d" value="0"/><mesh id="$m" asset="cube" x="{{= $d}}" y="{{= $d * {factor}}}"/>"#));
        let m = id("$m");
        let s = look(id("$c"), DVec3::Z, Affine::IDENTITY);
        let point = |x, y| s.project(DVec3::new(x,y,0.)).unwrap();
        let rail = |d| DVec3::new(d, d*factor, 0.);
        let mut drag = Drag::part(&doc, &s, &[m], Part::Move(0), point(1.,0.), 1.).unwrap();
        doc.begin_gesture(&[m]);
        for i in 1..=5 {
            let d = i as f64 / 5.;
            drag.update(&mut doc, point(1.+d,0.), false);
            close(vec3(&doc,m,""),rail(d));
        }
        drag.update(&mut doc, point(1.,0.), false);
        close(vec3(&doc,m,""),DVec3::ZERO);
        drag.update(&mut doc, point(2.,0.), false);
        doc.cancel_gesture();
        close(vec3(&doc,m,""), DVec3::ZERO);
        let mut drag = Drag::body(&doc, &s, &[m], DVec3::ZERO, false);
        doc.begin_gesture(&[m]);
        for (x,y,d) in [(1.,0.5,1.),(0.1,-1.,-1./factor),(0.,0.,0.),(1.,0.,1.)] {
            drag.update(&mut doc, point(x,y), false);
            close(vec3(&doc,m,""),rail(d));
        }
        doc.commit_gesture("rail", Actor::Human, 0).unwrap().unwrap();
        close(vec3(&doc,m,""),rail(1.));
        doc.undo(0).unwrap().unwrap();
        close(vec3(&doc,m,""), DVec3::ZERO);
    }
}

#[test]
fn coupled_turn_and_scale_do_not_reset_their_driver() {
    let (mut doc, id) = scene(r#"<let id="$a" value="0"/><let id="$b" value="1"/>
        <mesh id="$m" asset="cube" rx="{= $a}" ry="{= 2 * $a}" sx="{= $b}" sy="{= $b}"/>"#);
    let m = id("$m");
    let s = look(id("$c"), ISO, Affine::IDENTITY);
    let on = |p| s.project(p).unwrap();
    let ring = |a: f64| on(DVec3::new(0.,a.cos(),a.sin()));
    for (part, from, to, key, expected) in [
        (Part::Turn(0),ring(0.6),ring(1.),"r",DVec3::new(0.4,0.8,0.)),
        (Part::Scale(0),on(DVec3::X),on(DVec3::X*2.),"s",DVec3::new(2.,2.,1.)),
    ] {
        let start = vec3(&doc,m,key);
        let mut drag = Drag::part(&doc, &s, &[m], part, from, 1.).unwrap();
        doc.begin_gesture(&[m]);
        for _ in 0..3 { drag.update(&mut doc, to, false); close(vec3(&doc,m,key),expected); }
        drag.update(&mut doc, from, false);
        close(vec3(&doc,m,key),start);
        doc.cancel_gesture();
    }
}
