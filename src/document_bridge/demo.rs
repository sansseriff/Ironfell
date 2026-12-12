//! The demo scene, as a transaction: a draggable rect, a circle, the
//! torus and the rest. It is document content like any
//! other: the engine starts empty, and the shell asks for it (`engine_api::
//! document_demo`) on a page that shows the demo, or a new scope is made
//! from it (`template_snapshot("demo")`).

use iron_document::Tree;
use bevy::prelude::*;
use iron_document::facet::{Composition, Constraint, Embed, Template, Fill, Mesh, Name as DocName, Radius, Size, Stroke, Transform2d, Transform3d};
use iron_document::facet::{Clip, Slider, Timing};
use iron_document::definition::{self, Placement};
use iron_document::{Actor, Expr, LeafPath, LeafStruct, NodeId, Op, OrderKey, RelKind, Relation, Slot, TypeId, Value};
use std::collections::BTreeMap;

/// An `in` port_spec's facet: a definition's input with its default
/// (component-model.md §4).
fn input_spec(default: Value) -> iron_document::facet::Port {
    let mut p = iron_document::facet::Port::default();
    p.kind = Slot::Const(Value::Str("value".into()));
    p.dir = Slot::Const(Value::Enum("in".into()));
    p.signal = Slot::Const(default);
    p
}

fn n(v: f64) -> Slot {
    Slot::Const(Value::Number(v))
}

/// A colour as the nearest theme token (palette.rs), so the demo reads in
/// light and dark: `@ink` for near-black, `@series-2` for an orange. A
/// translucent colour is that token mixed into the surface.
fn themed(c: [f32; 4]) -> Slot {
    let distance = |h: &str| {
        let t = iron_document::palette::hex(h);
        (0..3).map(|i| (t[i] - c[i]).powi(2)).sum::<f32>()
    };
    let (name, _, _) = iron_document::palette::BUILT_IN
        .iter()
        .filter(|(name, _, _)| !matches!(*name, "surface" | "accent"))
        .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
        .expect("tokens");
    let text = if c[3] < 1.0 { format!("mix(@surface, @{name}, {})", c[3]) } else { format!("@{name}") };
    Slot::bound(Expr::parse(&text).expect("a colour token"))
}

pub fn demo_scene(store: &iron_document::Store) -> iron_document::TransactionInput {
    let ty = |s: &str| TypeId::lookup(s).expect("registered type");
    let mut ids = store.authored().next_ids(61).into_iter();
    let rel_ids = store.authored().next_relation_ids(11);
    let mut next = move || ids.next().expect("reserved");
    let mut key = OrderKey::first();
    let mut order = move || {
        let k = key.clone();
        key = OrderKey::after(&key);
        k
    };
    let mut ops = Vec::new();

    // The 2D composition every 2D panel shows by default (ECM §5's
    // migration: the old root group "scene" becomes a `free` composition).
    let composition = |dims: &str| {
        let mut c = Composition::default();
        c.dims = Slot::Const(Value::Enum(dims.into()));
        c.wrap()
    };
    let scene = next();
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("scene".into()));
    ops.push(Op::Create { id: scene, ty: ty("composition"), parent: None, order: order(), facets: vec![name.wrap(), composition("2d")] });

    // Twenty ids that once held a field of random rects, still drawn so
    // every later node keeps the id the scripts know it by.
    for _ in 0..20 {
        next();
    }

    // The draggable square.
    let square = next();
    let mut t = Transform2d::default();
    t.x = n(500.0);
    t.y = n(420.0);
    let mut s = Size::default();
    s.w = n(80.0);
    s.h = n(80.0);
    let mut f = Fill::default();
    f.color = Slot::Const(Value::Color([0.2, 0.2, 0.2, 1.0]));
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("square".into()));
    ops.push(Op::Create {
        id: square,
        ty: ty("rect"),
        parent: Some(scene),
        order: order(),
        facets: vec![t.wrap(), s.wrap(), f.wrap(), name.wrap()],
    });

    // A circle with a stroke.
    let mut t = Transform2d::default();
    t.x = n(160.0);
    t.y = n(330.0);
    let mut r = Radius::default();
    let radius = n(40.0);
    r.rx = radius.clone();
    r.ry = radius;
    let mut f = Fill::default();
    f.color = Slot::Const(Value::Color([0.95, 0.6, 0.1, 1.0]));
    let mut st = Stroke::default();
    st.width = n(3.0);
    ops.push(Op::Create {
        id: next(),
        ty: ty("ellipse"),
        parent: Some(scene),
        order: order(),
        facets: vec![t.wrap(), r.wrap(), f.wrap(), st.wrap()],
    });

    // A slider; the bar that follows it is an instance of a definition,
    // created at the end once the library exists.
    let slider = next();
    let mut t = Transform2d::default();
    t.x = n(100.0);
    t.y = n(600.0);
    let mut s = Size::default();
    s.w = n(300.0);
    s.h = n(24.0);
    let mut sl = Slider::default();
    sl.value = n(0.4);
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("level".into()));
    ops.push(Op::Create {
        id: slider,
        ty: ty("slider"),
        parent: Some(scene),
        order: order(),
        facets: vec![t.wrap(), s.wrap(), sl.wrap(), name.wrap()],
    });
    // The torus, in a 3D composition of its own: the second panel.
    let assembly = next();
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("assembly".into()));
    ops.push(Op::Create { id: assembly, ty: ty("composition"), parent: None, order: order(), facets: vec![name.wrap(), composition("3d")] });
    let torus = next();
    let mut t = Transform3d::default();
    t.pos = Slot::Const(Value::Vec3([0.0, 1.5, 0.0]));
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("torus".into()));
    ops.push(Op::Create {
        id: torus,
        ty: ty("mesh"),
        parent: Some(assembly),
        order: order(),
        facets: vec![t.wrap(), Mesh::default().wrap(), name.wrap()],
    });

    // Two clips (doc 05: scripted time), each on its page's timeline
    // (`EN-20`): the square's slide on the scene's, the torus's spin on the
    // assembly's (made last, so the demo's ids stay as the scripts know
    // them; the spin moves there then). A clip names its target through an
    // `animates` relation, not a field.
    let timeline = next();
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("timeline".into()));
    ops.push(Op::Create { id: timeline, ty: ty("timeline"), parent: Some(scene), order: OrderKey::first(), facets: vec![name.wrap()] });
    // A clip is one property's keyframes (timeline.md §12.1): keys at times
    // after its start, each easing into the next.
    let mut clip_order = OrderKey::first();
    // The keys' creates go at the end of the scene, with ids drawn last, so
    // every other node of the demo keeps the id the scripts know it by.
    let mut deferred_keys: Vec<(NodeId, (f64, Value, &'static str), (f64, Value))> = Vec::new();
    let mut clip = |ops: &mut Vec<Op>, deferred: &mut Vec<(NodeId, (f64, Value, &'static str), (f64, Value))>, id: NodeId, label: &str, start: f64, prop: &str, from: (f64, Value, &'static str), to: (f64, Value)| {
        let mut timing = Timing::default();
        timing.start = n(start);
        let mut c = Clip::default();
        c.prop = Slot::Const(Value::Str(prop.into()));
        let mut name = DocName::default();
        name.text = Slot::Const(Value::Str(label.into()));
        ops.push(Op::Create { id, ty: ty("clip"), parent: Some(timeline), order: clip_order.clone(), facets: vec![timing.wrap(), c.wrap(), name.wrap()] });
        clip_order = OrderKey::after(&clip_order);
        deferred.push((id, from, to));
    };
    let spin = next();
    clip(&mut ops, &mut deferred_keys, spin, "spin", 1.0, "transform3d.rot", (0.0, Value::Vec3([0.0, 0.0, 0.0]), "ease_in_out"), (3.0, Value::Vec3([0.0, std::f64::consts::TAU, 0.0])));
    let slide = next();
    clip(&mut ops, &mut deferred_keys, slide, "slide", 0.5, "transform2d.x", (0.0, Value::Number(500.0), "linear"), (2.0, Value::Number(700.0)));
    ops.push(Op::Link { rel: Relation { id: rel_ids[0], from: spin, to: torus, rel: RelKind::Animates, data: BTreeMap::new() } });
    ops.push(Op::Link { rel: Relation { id: rel_ids[1], from: slide, to: square, rel: RelKind::Animates, data: BTreeMap::new() } });

    // A shadow of the square, bound to its position: it follows the square
    // during a drag (roadmap stage A), and dragging the shadow moves the
    // square through linear inversion of `x = #square.x + 100`.
    let shadow = next();
    let mut t = Transform2d::default();
    t.x = Slot::bound(Expr::parse(&format!("{square}.transform2d.x + 100")).expect("demo binding"));
    t.y = Slot::bound(Expr::parse(&format!("{square}.transform2d.y")).expect("demo binding"));
    let mut s = Size::default();
    s.w = n(80.0);
    s.h = n(80.0);
    let mut f = Fill::default();
    f.color = Slot::Const(Value::Color([0.2, 0.2, 0.2, 0.35]));
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("shadow".into()));
    ops.push(Op::Create {
        id: shadow,
        ty: ty("rect"),
        parent: Some(scene),
        order: order(),
        facets: vec![t.wrap(), s.wrap(), f.wrap(), name.wrap()],
    });

    // The inverse-kinematics pendulum (constraint-system.md §14 phase 3): a
    // fixed platform, three joints and a ball chained by `distance`
    // constraints whose value a slider drives, arms drawn between the
    // joints by bindings that read the solved positions, and a bar whose
    // height follows the ball. Grab the ball and the arms follow; move the
    // `fix` to the ball and the platform drives instead.
    let pendulum = next();
    let platform = next();
    let joints = [next(), next(), next()];
    let ball = next();
    let arms = [next(), next(), next()];
    let height_bar = next();
    let length = next();
    let fix = next();
    let hinge = next();
    let links = [next(), next(), next()];
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("pendulum".into()));
    ops.push(Op::Create { id: pendulum, ty: ty("group"), parent: Some(scene), order: order(), facets: vec![name.wrap(), Transform2d::default().wrap()] });
    let mut porder = OrderKey::first();
    let mut porder_next = move || {
        let k = porder.clone();
        porder = OrderKey::after(&porder);
        k
    };
    let named = |s: &str| {
        let mut n = DocName::default();
        n.text = Slot::Const(Value::Str(s.into()));
        n
    };
    let color = |c: [f32; 4]| {
        let mut f = Fill::default();
        f.color = Slot::Const(Value::Color(c));
        f
    };
    // The arms paint under the joints and the ball (so a grab at a joint
    // takes the joint, not the bound arm), which means earlier sibling keys;
    // they are still created after the joints their bindings read.
    let arm_keys = [porder_next(), porder_next(), porder_next()];
    let mut t = Transform2d::default();
    t.x = n(240.0);
    t.y = n(40.0);
    let mut s = Size::default();
    s.w = n(160.0);
    s.h = n(20.0);
    ops.push(Op::Create { id: platform, ty: ty("rect"), parent: Some(pendulum), order: porder_next(), facets: vec![t.wrap(), s.wrap(), color([0.25, 0.25, 0.28, 1.0]).wrap(), named("platform").wrap()] });
    let chain = [joints[0], joints[1], joints[2], ball];
    for (i, (x, y)) in [(320.0, 60.0), (320.0, 160.0), (320.0, 260.0)].into_iter().enumerate() {
        let mut t = Transform2d::default();
        t.x = n(x);
        t.y = n(y);
        let mut r = Radius::default();
        let radius = n(5.0);
        r.rx = radius.clone();
        r.ry = radius;
        ops.push(Op::Create { id: joints[i], ty: ty("ellipse"), parent: Some(pendulum), order: porder_next(), facets: vec![t.wrap(), r.wrap(), color([0.15, 0.15, 0.18, 1.0]).wrap(), named(&format!("j{i}")).wrap()] });
    }
    let mut t = Transform2d::default();
    t.x = n(320.0);
    t.y = n(360.0);
    let mut r = Radius::default();
    let radius = n(14.0);
    r.rx = radius.clone();
    r.ry = radius;
    ops.push(Op::Create { id: ball, ty: ty("ellipse"), parent: Some(pendulum), order: porder_next(), facets: vec![t.wrap(), r.wrap(), color([0.9, 0.35, 0.15, 1.0]).wrap(), named("ball").wrap()] });
    for i in 0..3 {
        let (a, b) = (chain[i], chain[i + 1]);
        let mut t = Transform2d::default();
        t.rot = Slot::bound(Expr::parse(&format!("atan2({b}.transform2d.y - {a}.transform2d.y, {b}.transform2d.x - {a}.transform2d.x) - pi / 2")).expect("demo binding"));
        t.x = Slot::bound(Expr::parse(&format!("{a}.transform2d.x - 5 * cos({}.transform2d.rot)", arms[i])).expect("demo binding"));
        t.y = Slot::bound(Expr::parse(&format!("{a}.transform2d.y - 5 * sin({}.transform2d.rot)", arms[i])).expect("demo binding"));
        let mut s = Size::default();
        s.w = n(10.0);
        s.h = Slot::bound(Expr::parse(&format!("hypot({b}.transform2d.x - {a}.transform2d.x, {b}.transform2d.y - {a}.transform2d.y)")).expect("demo binding"));
        ops.push(Op::Create { id: arms[i], ty: ty("rect"), parent: Some(pendulum), order: arm_keys[i].clone(), facets: vec![t.wrap(), s.wrap(), color([0.35, 0.5, 0.7, 1.0]).wrap(), named(&format!("arm{}", i + 1)).wrap()] });
    }
    // A bar whose height is bound to the ball's y.
    let mut t = Transform2d::default();
    t.x = n(700.0);
    t.y = n(60.0);
    let mut s = Size::default();
    s.w = n(24.0);
    s.h = Slot::bound(Expr::parse(&format!("{ball}.transform2d.y - 60")).expect("demo binding"));
    ops.push(Op::Create { id: height_bar, ty: ty("rect"), parent: Some(pendulum), order: porder_next(), facets: vec![t.wrap(), s.wrap(), color([0.3, 0.65, 0.4, 1.0]).wrap(), named("height").wrap()] });
    // The length slider: 0.5 to 1.5 times 100 px per link.
    let mut t = Transform2d::default();
    t.x = n(100.0);
    t.y = n(660.0);
    let mut s = Size::default();
    s.w = n(300.0);
    s.h = n(24.0);
    let mut sl = Slider::default();
    sl.min = n(0.5);
    sl.max = n(1.5);
    sl.value = n(1.0);
    ops.push(Op::Create { id: length, ty: ty("slider"), parent: Some(pendulum), order: porder_next(), facets: vec![t.wrap(), s.wrap(), sl.wrap(), named("length").wrap()] });
    // Constraints: the platform is fixed, its hinge coincides with the
    // first joint, and each link keeps its distance, driven by the slider.
    let constraint = |kind: &str, name: &str| {
        let mut c = Constraint::default();
        c.kind = Slot::Const(Value::Enum(kind.into()));
        vec![c.wrap(), named(name).wrap()]
    };
    let constrains = |rel, from, to, role: &str, anchor: [f64; 2]| {
        let mut data = BTreeMap::new();
        data.insert("role".to_owned(), Value::Str(role.into()));
        data.insert("anchor".to_owned(), Value::Vec2(anchor));
        Op::Link { rel: Relation { id: rel, from, to, rel: RelKind::Constrains, data } }
    };
    ops.push(Op::Create { id: fix, ty: ty("constraint"), parent: Some(pendulum), order: porder_next(), facets: constraint("fix", "fixed platform") });
    ops.push(constrains(rel_ids[2], fix, platform, "a", [0.0, 0.0]));
    ops.push(Op::Create { id: hinge, ty: ty("constraint"), parent: Some(pendulum), order: porder_next(), facets: constraint("coincident", "hinge") });
    ops.push(constrains(rel_ids[3], hinge, platform, "a", [80.0, 20.0]));
    ops.push(constrains(rel_ids[4], hinge, joints[0], "b", [0.0, 0.0]));
    for i in 0..3 {
        let mut comps = constraint("distance", &format!("link{}", i + 1));
        if let iron_document::Facet::Constraint(c) = &mut comps[0] {
            c.value = Slot::bound(Expr::parse(&format!("{length}.slider.value * 100")).expect("demo binding"));
        }
        ops.push(Op::Create { id: links[i], ty: ty("constraint"), parent: Some(pendulum), order: porder_next(), facets: comps });
        ops.push(constrains(rel_ids[5 + 2 * i], links[i], chain[i], "a", [0.0, 0.0]));
        ops.push(constrains(rel_ids[6 + 2 * i], links[i], chain[i + 1], "b", [0.0, 0.0]));
    }

    // The cartoon box: a 2D picture the torus can be linked to (ECM phase
    // 2's exit), and the model tree that entities live in.
    let cartoon_box = next();
    let mut t = Transform2d::default();
    t.x = n(520.0);
    t.y = n(590.0);
    let mut s = Size::default();
    s.w = n(110.0);
    s.h = n(70.0);
    let mut f = Fill::default();
    f.color = Slot::Const(Value::Color([0.55, 0.35, 0.75, 1.0]));
    let mut st = Stroke::default();
    st.width = n(2.0);
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("box".into()));
    ops.push(Op::Create { id: cartoon_box, ty: ty("rect"), parent: Some(scene), order: order(), facets: vec![t.wrap(), s.wrap(), f.wrap(), st.wrap(), name.wrap()] });
    let model = next();
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("model".into()));
    ops.push(Op::Create { id: model, ty: ty("model"), parent: None, order: order(), facets: vec![name.wrap()] });

    // The layout the viewer shows (ECM §7.4): `main` embeds the 2D scene
    // where it sits (so document coordinates read the same in the viewer)
    // and the 3D assembly as a camera view at the right, through the
    // derived default view that frames the torus.
    let main = next();
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("main".into()));
    ops.push(Op::Create { id: main, ty: ty("composition"), parent: None, order: order(), facets: vec![name.wrap(), composition("2d")] });
    let embed = |source: NodeId| {
        let mut e = Embed::default();
        e.source = Slot::Const(Value::Ref(source));
        e.wrap()
    };
    let scene_embed = next();
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("scene view".into()));
    ops.push(Op::Create { id: scene_embed, ty: ty("embed"), parent: Some(main), order: OrderKey::first(), facets: vec![embed(scene), Transform2d::default().wrap(), name.wrap()] });
    let assembly_embed = next();
    let mut t = Transform2d::default();
    t.x = n(815.0);
    t.y = n(10.0);
    let mut s = Size::default();
    s.w = n(200.0);
    s.h = n(350.0);
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("assembly view".into()));
    ops.push(Op::Create { id: assembly_embed, ty: ty("embed"), parent: Some(main), order: OrderKey::after(&OrderKey::first()), facets: vec![embed(assembly), t.wrap(), s.wrap(), name.wrap()] });

    // A 2D composition shown in the 3D assembly as a plane (ECM §7.4): a
    // small card beside the torus, 160×100 px, so 1.6×1 world units.
    let card = next();
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("card".into()));
    ops.push(Op::Create { id: card, ty: ty("composition"), parent: None, order: order(), facets: vec![name.wrap(), composition("2d")] });
    let card_shape = |id, ty_name: &str, x: f64, y: f64, w: f64, h: f64, c: [f32; 4], label: &str, key: OrderKey| {
        let mut t = Transform2d::default();
        t.x = n(x);
        t.y = n(y);
        let mut f = Fill::default();
        f.color = Slot::Const(Value::Color(c));
        let mut name = DocName::default();
        name.text = Slot::Const(Value::Str(label.into()));
        let geometry = if ty_name == "ellipse" {
            let mut r = Radius::default();
            let radius = n(w);
            r.rx = radius.clone();
            r.ry = radius;
            r.wrap()
        } else {
            let mut sz = Size::default();
            sz.w = n(w);
            sz.h = n(h);
            sz.wrap()
        };
        Op::Create { id, ty: ty(ty_name), parent: Some(card), order: key, facets: vec![t.wrap(), geometry, f.wrap(), name.wrap()] }
    };
    let k0 = OrderKey::first();
    let k1 = OrderKey::after(&k0);
    let k2 = OrderKey::after(&k1);
    ops.push(card_shape(next(), "rect", 0.0, 0.0, 160.0, 100.0, [0.16, 0.22, 0.42, 1.0], "card panel", k0));
    ops.push(card_shape(next(), "ellipse", 40.0, 50.0, 22.0, 0.0, [0.98, 0.78, 0.2, 1.0], "card dot", k1));
    ops.push(card_shape(next(), "rect", 75.0, 42.0, 70.0, 16.0, [0.92, 0.94, 0.98, 1.0], "card bar", k2));
    let card_plane = next();
    let mut t = Transform3d::default();
    t.pos = Slot::Const(Value::Vec3([1.3, 2.6, -0.6]));
    t.rot = Slot::Const(Value::Vec3([0.0, -0.5, 0.0]));
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("card plane".into()));
    ops.push(Op::Create { id: card_plane, ty: ty("embed"), parent: Some(assembly), order: order(), facets: vec![embed(card), t.wrap(), name.wrap()] });

    // The library: a `bar` definition with one input, `level`, and a
    // "free" template whose rect binds its top and height to that port.
    // `bar` is data, not a registry type (ECM §4.2).
    let library = next();
    let def = next();
    let level = next();
    let template = next();
    let template_rect = next();
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("library".into()));
    ops.push(Op::Create { id: library, ty: ty("library"), parent: None, order: order(), facets: vec![name.wrap()] });
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("bar".into()));
    ops.push(Op::Create { id: def, ty: ty("definition"), parent: Some(library), order: OrderKey::first(), facets: vec![name.wrap()] });
    let spec = input_spec(Value::Number(0.4));
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("level".into()));
    ops.push(Op::Create { id: level, ty: ty("port_spec"), parent: Some(def), order: OrderKey::first(), facets: vec![spec.wrap(), name.wrap()] });
    ops.push(Op::Create {
        id: template,
        ty: ty("template"),
        parent: Some(def),
        order: OrderKey::after(&OrderKey::first()),
        facets: vec![Template::default().wrap()],
    });
    let mut t = Transform2d::default();
    t.x = n(780.0);
    t.y = Slot::bound(Expr::parse(&format!("640 - {level}.port.signal * 300")).expect("demo binding"));
    let mut s = Size::default();
    s.w = n(60.0);
    s.h = Slot::bound(Expr::parse(&format!("{level}.port.signal * 300")).expect("demo binding"));
    let mut f = Fill::default();
    f.color = Slot::Const(Value::Color([0.2, 0.5, 0.9, 1.0]));
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("bar".into()));
    ops.push(Op::Create {
        id: template_rect,
        ty: ty("rect"),
        parent: Some(template),
        order: OrderKey::first(),
        facets: vec![t.wrap(), s.wrap(), f.wrap(), name.wrap()],
    });

    // Instantiate it into the scene. The ops so far are applied to a scratch
    // copy so the instantiation can read the definition and allocate ids
    // past everything above; all of it stays one transaction.
    let mut scratch = iron_document::Store::with_document(store.authored().clone());
    scratch
        .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: ops.clone(), exact: false })
        .expect("demo scene applies");
    let last_in_scene = scratch.tree().children(scene).last().and_then(|&c| scratch.tree().live(c)).map(|n| n.order.clone());
    let place = Placement { entity_parent: Some(model), entity_after: None, figure_parent: Some(scene), figure_after: last_in_scene.map(|k| OrderKey::after(&k)) };
    let (entity, inst) = definition::instantiate_static(scratch.tree(), def, "free", "bar", &place).expect("bar instantiates");
    scratch
        .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: inst.clone(), exact: false })
        .expect("instantiation applies");
    ops.extend(inst);

    // Semantic tabs (plans/specs/panels-and-session.md): the pendulum and the
    // level slider get compositions of their own, each a view in its own
    // tab, and `main` embeds them where they sat, so the everything-in-one
    // layout still reads as before. Their ids come after everything above,
    // so every earlier id stays put.
    let late = scratch.authored().next_ids(4);
    let (pendulum_comp, controls_comp, pendulum_embed, controls_embed) = (late[0], late[1], late[2], late[3]);
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("pendulum".into()));
    ops.push(Op::Create { id: pendulum_comp, ty: ty("composition"), parent: None, order: order(), facets: vec![name.wrap(), composition("2d")] });
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("controls".into()));
    ops.push(Op::Create { id: controls_comp, ty: ty("composition"), parent: None, order: order(), facets: vec![name.wrap(), composition("2d")] });
    ops.push(Op::Reparent { id: pendulum, parent: Some(pendulum_comp), order: OrderKey::first() });
    ops.push(Op::Reparent { id: slider, parent: Some(controls_comp), order: OrderKey::first() });
    let k_assembly = OrderKey::after(&OrderKey::first());
    let k_pendulum = OrderKey::after(&k_assembly);
    let k_controls = OrderKey::after(&k_pendulum);
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("pendulum view".into()));
    ops.push(Op::Create { id: pendulum_embed, ty: ty("embed"), parent: Some(main), order: k_pendulum, facets: vec![embed(pendulum_comp), Transform2d::default().wrap(), name.wrap()] });
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("controls view".into()));
    ops.push(Op::Create { id: controls_embed, ty: ty("embed"), parent: Some(main), order: k_controls, facets: vec![embed(controls_comp), Transform2d::default().wrap(), name.wrap()] });
    // The entity's argument follows the slider: the exit of ECM phase 1.
    let level_path: LeafPath = "args.level".parse().expect("argument path");
    ops.push(Op::Set { id: entity, path: level_path, slot: Slot::bound(Expr::parse(&format!("{slider}.slider.value")).expect("demo binding")) });

    // Stage F: laser → fiber → power meter, each a definition with ports,
    // drawn as a cartoon and as a schematic (ECM phase 3). Built last, from
    // a scratch store holding everything above, so every earlier id stays.
    ops.extend(optics(store, &ops, library, model));
    // Stage F step 3: a heater, a thermal link and an ambient sink, solved
    // as an across/through network (ECM §6.1).
    ops.extend(thermal(store, &ops, library, model));
    // Vision 10 phase 4: a gas in a cylinder, simulated by Bevy, read by
    // the document through a runtime signal.
    ops.extend(piston(store, &ops, library));
    // The component model (plans/specs/component-model.md): the optics
    // definitions placed again as linked instances, in a `components` tab.
    ops.extend(components(store, &ops, model));
    // The clips' keys, last: their ids follow every other node's. Then the
    // assembly's timeline, and the spin moved into it.
    let top = ops.iter().filter_map(|op| match op { Op::Create { id, .. } => Some(*id), _ => None }).max().expect("the demo creates nodes");
    let spin_clip = deferred_keys.first().map(|d| d.0).expect("the spin clip");
    let assembly_timeline = top.offset(2 * deferred_keys.len() as u64 + 1);
    let mut next_key = 1;
    for (clip, from, to) in deferred_keys {
        let key = |t: f64, v: Value, easing: &str| {
            let mut k = iron_document::facet::Key::default();
            k.t = n(t);
            k.value = Slot::Const(v);
            k.easing = Slot::Const(Value::Enum(easing.into()));
            k.wrap()
        };
        let k0 = OrderKey::first();
        ops.push(Op::Create { id: top.offset(next_key), ty: ty("key"), parent: Some(clip), order: k0.clone(), facets: vec![key(from.0, from.1, from.2)] });
        ops.push(Op::Create { id: top.offset(next_key + 1), ty: ty("key"), parent: Some(clip), order: OrderKey::after(&k0), facets: vec![key(to.0, to.1, "linear")] });
        next_key += 2;
    }
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("timeline".into()));
    ops.push(Op::Create { id: assembly_timeline, ty: ty("timeline"), parent: Some(assembly), order: OrderKey::first(), facets: vec![name.wrap()] });
    ops.push(Op::Reparent { id: spin_clip, parent: Some(assembly_timeline), order: OrderKey::first() });

    iron_document::TransactionInput { label: "open demo scene".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops, exact: false }
}

/// The piston demo (vision 10 §4, phase 4). A 3D composition `cylinder`:
/// a translucent `chamber` (a unit cylinder scaled to radius 0.6, length 3,
/// along X), a `piston` disc whose position is bound to the `stroke`
/// slider, a `rod` bound to the piston, and a `camera`. A 2D composition
/// `piston` shows it through an embed that looks through the camera, with
/// the slider and two gauges. The gas is
/// Bevy's (`document_bridge::gas`): particles with no document nodes,
/// bouncing in the chamber; the pressure they put on the piston face is
/// published onto the library's `pressure` input every frame, as a
/// runtime signal. The `pressure` bar reads it; the `P·V` bar multiplies it
/// by the gas length and stays put as the piston moves (the gas is
/// isothermal), which is the physics check. Nothing enters the history
/// until `__iron.producer('gas', 'freeze')`.
fn piston(base: &iron_document::Store, before: &[Op], library: NodeId) -> Vec<Op> {
    let ty = |s: &str| TypeId::lookup(s).expect("registered type");
    let mut scratch = iron_document::Store::with_document(base.authored().clone());
    scratch
        .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: before.to_vec(), exact: false })
        .expect("demo scene applies");
    let after = |s: &iron_document::Store, parent: Option<NodeId>| {
        let doc = s.tree();
        let kids = match parent {
            Some(p) => doc.children(p).to_vec(),
            None => doc.roots().to_vec(),
        };
        kids.last().and_then(|&k| doc.live(k)).map(|n| n.order.clone())
    };
    let next_key = |k: Option<OrderKey>| k.map_or_else(OrderKey::first, |k| OrderKey::after(&k));
    let named = |s: &str| {
        let mut n = DocName::default();
        n.text = Slot::Const(Value::Str(s.into()));
        n.wrap()
    };
    let fill = |c: [f32; 4]| {
        let mut f = Fill::default();
        f.color = Slot::Const(Value::Color(c));
        f.wrap()
    };
    let bound = |e: String| Slot::bound(Expr::parse(&e).expect("demo binding"));
    let v3 = |v: [f64; 3]| Slot::Const(Value::Vec3(v));
    // In creation order: ids must ascend with the ops that mint them.
    let ids = scratch.authored().next_ids(14);
    let (gas_def, pressure, cylinder, chamber, piston, rod, camera) = (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6]);
    let (comp, view, stroke, p_frame, p_bar, pv_frame, pv_bar) = (ids[7], ids[8], ids[9], ids[10], ids[11], ids[12], ids[13]);
    let mut ops = Vec::new();

    // The signal's host: an input of a `gas` definition in the library.
    // Not drawn; bindings read it, the producer publishes onto it.
    let spec = input_spec(Value::Number(0.0));
    ops.push(Op::Create { id: gas_def, ty: ty("definition"), parent: Some(library), order: next_key(after(&scratch, Some(library))), facets: vec![named("gas")] });
    ops.push(Op::Create { id: pressure, ty: ty("port_spec"), parent: Some(gas_def), order: OrderKey::first(), facets: vec![spec.wrap(), named("pressure")] });

    // The 3D composition.
    let root0 = next_key(after(&scratch, None));
    let root1 = OrderKey::after(&root0);
    let mut c = Composition::default();
    c.dims = Slot::Const(Value::Enum("3d".into()));
    ops.push(Op::Create { id: cylinder, ty: ty("composition"), parent: None, order: root0, facets: vec![named("cylinder"), c.wrap()] });
    let mesh = |asset: &str| {
        let mut m = Mesh::default();
        m.asset = Slot::Const(Value::Str(asset.into()));
        m.wrap()
    };
    let k0 = OrderKey::first();
    let k1 = OrderKey::after(&k0);
    let k2 = OrderKey::after(&k1);
    let k3 = OrderKey::after(&k2);
    // The chamber: axis along +X (a unit cylinder is along Y; rotated by
    // −90° about Z, so its local +Y is world +X and the closed end is at
    // x = −1.5), radius 0.6, length 3, centred at (0, 1.2, 0).
    let mut t = Transform3d::default();
    t.pos = v3([0.0, 1.2, 0.0]);
    t.rot = v3([0.0, 0.0, -std::f64::consts::FRAC_PI_2]);
    t.scale = v3([1.2, 3.0, 1.2]);
    ops.push(Op::Create { id: chamber, ty: ty("mesh"), parent: Some(cylinder), order: k0, facets: vec![t.wrap(), mesh("cylinder"), fill([0.55, 0.7, 0.9, 0.3]), named("chamber")] });
    // The piston: a disc at x = 1.3 − 2.2·stroke, so the gas fills the
    // chamber at stroke 0 and is compressed five-fold at stroke 1.
    let mut t = Transform3d::default();
    t.pos = bound(format!("[1, 0, 0] * (1.3 - {stroke}.slider.value * 2.2) + [0, 1.2, 0]"));
    t.rot = v3([0.0, 0.0, -std::f64::consts::FRAC_PI_2]);
    t.scale = v3([1.16, 0.12, 1.16]);
    ops.push(Op::Create { id: piston, ty: ty("mesh"), parent: Some(cylinder), order: k1, facets: vec![t.wrap(), mesh("cylinder"), fill([0.75, 0.45, 0.2, 1.0]), named("piston")] });
    let mut t = Transform3d::default();
    t.pos = bound(format!("{piston}.transform3d.pos + [0.9, 0, 0]"));
    t.scale = v3([1.7, 0.12, 0.12]);
    ops.push(Op::Create { id: rod, ty: ty("mesh"), parent: Some(cylinder), order: k2, facets: vec![t.wrap(), mesh("cube"), fill([0.5, 0.5, 0.55, 1.0]), named("rod")] });
    // The camera, fixed: the derived default view's direction (from above
    // and in front, pitched down 0.574 rad), aimed at (0.75, 1.2, 0), the
    // middle of the chamber's closed end (x = −1.5) and the rod's tip at
    // stroke 0 (x ≈ 3.05), and far enough back to hold both with margin.
    // Its aspect is the embed's (620 × 340), so the embed keeps its shape.
    let mut t = Transform3d::default();
    t.pos = v3([0.75, 3.59, 3.7]);
    t.rot = v3([-0.574, 0.0, 0.0]);
    let mut lens = iron_document::facet::Camera::default();
    lens.aspect = n(620.0 / 340.0);
    ops.push(Op::Create { id: camera, ty: ty("camera"), parent: Some(cylinder), order: k3, facets: vec![t.wrap(), lens.wrap(), named("camera")] });

    // The 2D composition: the view, the stroke slider and the gauges.
    let mut c = Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    ops.push(Op::Create { id: comp, ty: ty("composition"), parent: None, order: root1, facets: vec![named("piston"), c.wrap()] });
    let mut e = Embed::default();
    e.source = Slot::Const(Value::Ref(cylinder));
    let mut t = Transform2d::default();
    t.x = n(20.0);
    t.y = n(20.0);
    let mut s = Size::default();
    s.w = n(620.0);
    s.h = n(340.0);
    let mut key = OrderKey::first();
    let mut order = move || {
        let k = key.clone();
        key = OrderKey::after(&key);
        k
    };
    let mut through = iron_document::facet::EmbedCamera::default();
    through.camera = Slot::Const(Value::Ref(camera));
    ops.push(Op::Create { id: view, ty: ty("embed"), parent: Some(comp), order: order(), facets: vec![e.wrap(), t.wrap(), s.wrap(), through.wrap(), named("cylinder view")] });
    let mut sl = Slider::default();
    sl.value = n(0.2);
    let mut t = Transform2d::default();
    t.x = n(20.0);
    t.y = n(380.0);
    let mut s = Size::default();
    s.w = n(300.0);
    s.h = n(24.0);
    ops.push(Op::Create { id: stroke, ty: ty("slider"), parent: Some(comp), order: order(), facets: vec![t.wrap(), s.wrap(), sl.wrap(), named("stroke")] });
    let rect = |id: NodeId, order: OrderKey, y: f64, w: Slot, c: [f32; 4], name: &str| {
        let mut t = Transform2d::default();
        t.x = n(20.0);
        t.y = n(y);
        let mut s = Size::default();
        s.w = w;
        s.h = n(20.0);
        Op::Create { id, ty: ty("rect"), parent: Some(comp), order, facets: vec![t.wrap(), s.wrap(), fill(c), named(name)] }
    };
    // Pressure relative to the gas filling the whole chamber: 50 px per unit.
    ops.push(rect(p_frame, order(), 420.0, n(300.0), [0.9, 0.9, 0.92, 1.0], "pressure scale"));
    ops.push(rect(p_bar, order(), 420.0, bound(format!("clamp({pressure}.port.signal * 50, 0, 300)")), [0.9, 0.25, 0.15, 1.0], "pressure"));
    // P·V: the pressure times the gas length (2.74 − 2.2·stroke, in world
    // units), scaled so the whole chamber reads 100 px.
    ops.push(rect(pv_frame, order(), 450.0, n(300.0), [0.9, 0.9, 0.92, 1.0], "P·V scale"));
    ops.push(rect(pv_bar, order(), 450.0, bound(format!("clamp({pressure}.port.signal * (2.74 - 2.2 * {stroke}.slider.value) * 100 / 3, 0, 300)")), [0.2, 0.65, 0.3, 1.0], "P·V"));
    ops
}

/// The optics chain (ECM §6.1, phase 3's exit): definitions `laser`, `fiber`
/// and `meter` with `optical_power` ports and behaviours; one entity each;
/// figures in an `optics` (cartoon) and a `schematic` composition; two
/// connections. A slider sets the laser's power and one the fiber's length;
/// the meter's gauge in both compositions reads its in-port, and dragging a
/// gauge's edge sets the power slider back through the chain.
fn optics(base: &iron_document::Store, before: &[Op], library: NodeId, model: NodeId) -> Vec<Op> {
    use iron_document::facet::{Connection, Contour, Handles, PathShape, Port};
    let ty = |s: &str| TypeId::lookup(s).expect("registered type");
    let mut scratch = iron_document::Store::with_document(base.authored().clone());
    scratch
        .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: before.to_vec(), exact: false })
        .expect("demo scene applies");
    let mut out: Vec<Op> = Vec::new();
    // Apply a phase to the scratch store and keep its ops.
    let mut phase = |scratch: &mut iron_document::Store, ops: Vec<Op>| {
        scratch
            .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: ops.clone(), exact: false })
            .expect("optics demo applies");
        out.extend(ops);
    };
    let last = |s: &iron_document::Store, parent: Option<NodeId>| {
        let doc = s.tree();
        let kids = match parent {
            Some(p) => doc.children(p).to_vec(),
            None => doc.roots().to_vec(),
        };
        kids.last().and_then(|&k| doc.live(k)).map_or_else(OrderKey::first, |n| OrderKey::after(&n.order))
    };
    let named = |s: &str| {
        let mut n = DocName::default();
        n.text = Slot::Const(Value::Str(s.into()));
        n.wrap()
    };
    let at = |x: f64, y: f64| {
        let mut t = Transform2d::default();
        t.x = n(x);
        t.y = n(y);
        t.wrap()
    };
    let size = |w: f64, h: f64| {
        let mut s = Size::default();
        s.w = n(w);
        s.h = n(h);
        s.wrap()
    };
    let fill = |c: [f32; 4]| {
        let mut f = Fill::default();
        f.color = Slot::Const(Value::Color(c));
        f.wrap()
    };
    let stroke = |c: [f32; 4], w: f64| {
        let mut s = Stroke::default();
        s.color = Slot::Const(Value::Color(c));
        s.width = n(w);
        s.wrap()
    };
    let port = |kind: &str, dir: &str, signal: Option<String>| {
        let mut p = Port::default();
        p.kind = Slot::Const(Value::Str(kind.into()));
        p.dir = Slot::Const(Value::Enum(dir.into()));
        // In the kind's unit, so the template's own bindings evaluate.
        p.signal = match signal {
            Some(e) => Slot::bound(Expr::parse(&e).expect("demo behaviour")),
            None => Slot::Const(Value::parse_quantity("0 W").expect("quantity")),
        };
        p.wrap()
    };
    let template = |notation: &str| {
        let mut t = Template::default();
        t.notation = Slot::Const(Value::Str(notation.into()));
        t.wrap()
    };
    let composition = |dims: &str| {
        let mut c = Composition::default();
        c.dims = Slot::Const(Value::Enum(dims.into()));
        c.wrap()
    };
    let key = |i: u32| (0..i).fold(OrderKey::first(), |k, _| OrderKey::after(&k));
    let rect_op = |id: NodeId, parent: NodeId, order: OrderKey, comps: Vec<iron_document::Facet>| Op::Create { id, ty: ty("rect"), parent: Some(parent), order, facets: comps };

    // The two compositions.
    let ids = scratch.authored().next_ids(2);
    let (cartoon, schematic) = (ids[0], ids[1]);
    let k0 = last(&scratch, None);
    let k1 = OrderKey::after(&k0);
    phase(&mut scratch, vec![
        Op::Create { id: cartoon, ty: ty("composition"), parent: None, order: k0, facets: vec![named("optics"), composition("2d")] },
        Op::Create { id: schematic, ty: ty("composition"), parent: None, order: k1, facets: vec![named("schematic"), composition("2d")] },
    ]);

    // Definitions. Each template draws its part of the picture where it sits
    // in the layout, cartoon and schematic alike.
    let gauge = |id: NodeId, parent: NodeId, order: OrderKey, input: NodeId, x: f64, y: f64, scale: f64, c: [f32; 4]| {
        let mut s = Size::default();
        s.w = Slot::bound(Expr::parse(&format!("{input}.port.signal / 1 mW * {scale}")).expect("demo binding"));
        s.h = n(14.0);
        rect_op(id, parent, order, vec![at(x, y), s.wrap(), fill(c), named("reading")])
    };
    let ids = scratch.authored().next_ids(29);
    let mut it = ids.into_iter();
    let mut next = move || it.next().expect("reserved");
    let (laser, power, laser_out, laser_cartoon, laser_schematic) = (next(), next(), next(), next(), next());
    let (fiber, loss, length, fiber_in, fiber_out, fiber_cartoon, fiber_schematic) = (next(), next(), next(), next(), next(), next(), next());
    let (meter, meter_in, meter_cartoon, meter_schematic) = (next(), next(), next(), next());
    // In the order they are created below: ids must ascend.
    let (laser_body, laser_beam) = (next(), next());
    let (fiber_path, fiber_contour, fiber_a, fiber_b) = (next(), next(), next(), next());
    let (dial, track, reading) = (next(), next(), next());
    let (laser_block, fiber_block, meter_block, schematic_reading) = (next(), next(), next(), next());
    let def_key = last(&scratch, Some(library));
    let spec = |id: NodeId, parent: NodeId, order: OrderKey, name: &str, default: Value| {
        let p = input_spec(default);
        Op::Create { id, ty: ty("port_spec"), parent: Some(parent), order, facets: vec![p.wrap(), named(name)] }
    };
    let mut ops = vec![
        Op::Create { id: laser, ty: ty("definition"), parent: Some(library), order: def_key.clone(), facets: vec![named("laser")] },
        spec(power, laser, key(0), "power", Value::parse_quantity("10 mW").expect("quantity")),
        Op::Create { id: laser_out, ty: ty("port_spec"), parent: Some(laser), order: key(1), facets: vec![named("out"), port("optical_power", "out", Some(format!("{power}.port.signal")))] },
        Op::Create { id: laser_cartoon, ty: ty("template"), parent: Some(laser), order: key(2), facets: vec![template("cartoon")] },
        Op::Create { id: laser_schematic, ty: ty("template"), parent: Some(laser), order: key(3), facets: vec![template("schematic")] },
        Op::Create { id: fiber, ty: ty("definition"), parent: Some(library), order: OrderKey::after(&def_key), facets: vec![named("fiber")] },
        spec(loss, fiber, key(0), "loss_db_per_km", Value::Number(0.5)),
        spec(length, fiber, key(1), "length_km", Value::Number(2.0)),
        Op::Create { id: fiber_in, ty: ty("port_spec"), parent: Some(fiber), order: key(2), facets: vec![named("in"), port("optical_power", "in", None)] },
        Op::Create {
            id: fiber_out,
            ty: ty("port_spec"),
            parent: Some(fiber),
            order: key(3),
            facets: vec![named("out"), port("optical_power", "out", Some(format!("{fiber_in}.port.signal * pow(10, -{loss}.port.signal * {length}.port.signal / 10)")))],
        },
        Op::Create { id: fiber_cartoon, ty: ty("template"), parent: Some(fiber), order: key(4), facets: vec![template("cartoon")] },
        Op::Create { id: fiber_schematic, ty: ty("template"), parent: Some(fiber), order: key(5), facets: vec![template("schematic")] },
        Op::Create { id: meter, ty: ty("definition"), parent: Some(library), order: OrderKey::after(&OrderKey::after(&def_key)), facets: vec![named("meter")] },
        Op::Create { id: meter_in, ty: ty("port_spec"), parent: Some(meter), order: key(0), facets: vec![named("in"), port("optical_power", "in", None)] },
        Op::Create { id: meter_cartoon, ty: ty("template"), parent: Some(meter), order: key(1), facets: vec![template("cartoon")] },
        Op::Create { id: meter_schematic, ty: ty("template"), parent: Some(meter), order: key(2), facets: vec![template("schematic")] },
    ];
    // Cartoon: the laser's body and a beam whose opacity follows the power.
    ops.push(rect_op(laser_body, laser_cartoon, key(0), vec![at(60.0, 140.0), size(130.0, 70.0), fill([0.18, 0.2, 0.26, 1.0]), named("body")]));
    let mut beam = Fill::default();
    beam.color = Slot::Const(Value::Color([0.95, 0.15, 0.1, 1.0]));
    beam.opacity = Slot::bound(Expr::parse(&format!("clamp({power}.port.signal / 20 mW, 0.15, 1)")).expect("demo binding"));
    ops.push(rect_op(laser_beam, laser_cartoon, key(1), vec![at(190.0, 168.0), size(50.0, 14.0), beam.wrap(), named("beam")]));
    // The fiber: a curve from the laser to the meter.
    ops.push(Op::Create { id: fiber_path, ty: ty("path"), parent: Some(fiber_cartoon), order: key(0), facets: vec![at(240.0, 175.0), PathShape::default().wrap(), stroke([0.96, 0.7, 0.15, 1.0], 6.0), named("fiber")] });
    ops.push(Op::Create { id: fiber_contour, ty: ty("contour"), parent: Some(fiber_path), order: key(0), facets: vec![Contour::default().wrap()] });
    let point = |id: NodeId, order: OrderKey, x: f64, y: f64, ox: f64, oy: f64| {
        let mut h = Handles::default();
        h.ix = n(-ox);
        h.iy = n(-oy);
        h.ox = n(ox);
        h.oy = n(oy);
        Op::Create { id, ty: ty("point"), parent: Some(fiber_contour), order, facets: vec![at(x, y), h.wrap()] }
    };
    ops.push(point(fiber_a, key(0), 0.0, 0.0, 90.0, 120.0));
    ops.push(point(fiber_b, key(1), 270.0, 0.0, 90.0, -120.0));
    // The meter: a dial, a gauge track, and the reading.
    let mut dial_r = Radius::default();
    let radius = n(55.0);
    dial_r.rx = radius.clone();
    dial_r.ry = radius;
    ops.push(Op::Create { id: dial, ty: ty("ellipse"), parent: Some(meter_cartoon), order: key(0), facets: vec![at(600.0, 175.0), dial_r.wrap(), fill([0.88, 0.9, 0.94, 1.0]), stroke([0.3, 0.32, 0.38, 1.0], 3.0), named("dial")] });
    ops.push(rect_op(track, meter_cartoon, key(1), vec![at(540.0, 260.0), size(240.0, 14.0), fill([0.85, 0.86, 0.9, 1.0]), named("track")]));
    ops.push(gauge(reading, meter_cartoon, key(2), meter_in, 540.0, 260.0, 24.0, [0.15, 0.7, 0.35, 1.0]));
    // Schematic: blocks, and the meter's reading as a bar under its block.
    let block = |id: NodeId, parent: NodeId, x: f64, w: f64| rect_op(id, parent, key(0), vec![at(x, 100.0), size(w, 50.0), fill([1.0, 1.0, 1.0, 1.0]), stroke([0.1, 0.1, 0.12, 1.0], 2.0), named("block")]);
    ops.push(block(laser_block, laser_schematic, 60.0, 90.0));
    ops.push(block(fiber_block, fiber_schematic, 240.0, 120.0));
    ops.push(block(meter_block, meter_schematic, 450.0, 90.0));
    ops.push(gauge(schematic_reading, meter_schematic, key(1), meter_in, 450.0, 170.0, 9.0, [0.1, 0.45, 0.9, 1.0]));
    phase(&mut scratch, ops);

    // Entities: each instantiated in the cartoon, then drawn again in the
    // schematic.
    let mut entities = Vec::new();
    for (def, name) in [(laser, "laser"), (fiber, "fiber"), (meter, "meter")] {
        let doc = scratch.tree();
        let place = Placement {
            entity_parent: Some(model),
            entity_after: doc.children(model).last().and_then(|&c| doc.live(c)).map(|c| c.order.clone()),
            figure_parent: Some(cartoon),
            figure_after: doc.children(cartoon).last().and_then(|&c| doc.live(c)).map(|c| c.order.clone()),
        };
        let (e, ops) = definition::instantiate_static(scratch.tree(), def, "cartoon", name, &place).expect("optics instantiates");
        phase(&mut scratch, ops);
        let after = scratch.tree().children(schematic).last().and_then(|&c| scratch.tree().live(c)).map(|c| c.order.clone());
        let ops = definition::place_static_figures(scratch.tree(), e, "schematic", Some(schematic), after).expect("schematic figures");
        phase(&mut scratch, ops);
        entities.push(e);
    }
    let port_of = |s: &iron_document::Store, e: NodeId, name: &str| {
        let doc = s.tree();
        doc.children(e).iter().copied().find(|&p| doc.get::<DocName>(p).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(name)).expect("port")
    };

    // The connections, and their wires in the schematic.
    for (i, (from, to)) in [((entities[0], "out"), (entities[1], "in")), ((entities[1], "out"), (entities[2], "in"))].into_iter().enumerate() {
        let (a, b) = (port_of(&scratch, from.0, from.1), port_of(&scratch, to.0, to.1));
        let id = scratch.authored().next_ids(2);
        let rels = scratch.authored().next_relation_ids(3);
        let end = |e: &str| BTreeMap::from([("end".to_owned(), Value::Str(e.into()))]);
        let (x0, x1) = if i == 0 { (150.0, 240.0) } else { (360.0, 450.0) };
        let shape = PathShape::default();
        let wire_key = last(&scratch, Some(schematic));
        let model_key = last(&scratch, Some(model));
        let mut c = Connection::default();
        c.domain = Slot::Const(Value::Str("optical".into()));
        phase(&mut scratch, vec![
            Op::Create { id: id[0], ty: ty("connection"), parent: Some(model), order: model_key, facets: vec![c.wrap()] },
            Op::Link { rel: Relation { id: rels[0], from: id[0], to: a, rel: RelKind::Connects, data: end("a") } },
            Op::Link { rel: Relation { id: rels[1], from: id[0], to: b, rel: RelKind::Connects, data: end("b") } },
            Op::Create { id: id[1], ty: ty("path"), parent: Some(schematic), order: wire_key, facets: vec![at(x0, 125.0), shape.wrap(), stroke([0.1, 0.1, 0.12, 1.0], 2.0), named("wire")] },
            Op::Link { rel: Relation { id: rels[2], from: id[1], to: id[0], rel: RelKind::Figures, data: BTreeMap::new() } },
        ]);
        let pts = scratch.authored().next_ids(3);
        phase(&mut scratch, vec![
            Op::Create { id: pts[0], ty: ty("contour"), parent: Some(id[1]), order: key(0), facets: vec![Contour::default().wrap()] },
            Op::Create { id: pts[1], ty: ty("point"), parent: Some(pts[0]), order: key(0), facets: vec![at(0.0, 0.0), Handles::default().wrap()] },
            Op::Create { id: pts[2], ty: ty("point"), parent: Some(pts[0]), order: key(1), facets: vec![at(x1 - x0, 0.0), Handles::default().wrap()] },
        ]);
    }

    // The controls, in the cartoon: the laser's power (0–20 mW) and the
    // fiber's length (0–20 km) follow two sliders.
    let ids = scratch.authored().next_ids(2);
    let slider_op = |id: NodeId, y: f64, value: f64, name: &str, order: OrderKey| {
        let mut sl = Slider::default();
        sl.min = n(0.0);
        sl.max = n(20.0);
        sl.step = n(0.1);
        sl.value = n(value);
        Op::Create { id, ty: ty("slider"), parent: Some(cartoon), order, facets: vec![at(60.0, y), size(300.0, 24.0), sl.wrap(), named(name)] }
    };
    let k = last(&scratch, Some(cartoon));
    phase(&mut scratch, vec![slider_op(ids[0], 340.0, 10.0, "laser power", k.clone()), slider_op(ids[1], 390.0, 2.0, "fiber length", OrderKey::after(&k))]);
    phase(&mut scratch, vec![
        Op::Set { id: entities[0], path: "args.power".parse().expect("argument"), slot: Slot::bound(Expr::parse(&format!("{}.slider.value * 1 mW", ids[0])).expect("demo binding")) },
        Op::Set { id: entities[1], path: "args.length_km".parse().expect("argument"), slot: Slot::bound(Expr::parse(&format!("{}.slider.value", ids[1])).expect("demo binding")) },
    ]);
    out
}

/// A thermal network (ECM §6.1 step 3): a heater (a heat source), a thermal
/// link (ΔT = R·Q) and an ambient sink (a fixed temperature), each a
/// definition with `heat_flow` ports and behaviour equations, connected and
/// solved together. Sliders set the heater's power and the link's
/// resistance; gauges show the heater's temperature rise and the heat flow.
fn thermal(base: &iron_document::Store, before: &[Op], library: NodeId, model: NodeId) -> Vec<Op> {
    use iron_document::facet::{Equation, Port};
    let ty = |s: &str| TypeId::lookup(s).expect("registered type");
    let mut scratch = iron_document::Store::with_document(base.authored().clone());
    scratch
        .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: before.to_vec(), exact: false })
        .expect("demo scene applies");
    let mut out: Vec<Op> = Vec::new();
    let mut phase = |scratch: &mut iron_document::Store, ops: Vec<Op>| {
        scratch
            .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: ops.clone(), exact: false })
            .expect("thermal demo applies");
        out.extend(ops);
    };
    let after = |s: &iron_document::Store, parent: Option<NodeId>| {
        let doc = s.tree();
        let kids = match parent {
            Some(p) => doc.children(p).to_vec(),
            None => doc.roots().to_vec(),
        };
        kids.last().and_then(|&k| doc.live(k)).map(|n| n.order.clone())
    };
    let next_key = |k: Option<OrderKey>| k.map_or_else(OrderKey::first, |k| OrderKey::after(&k));
    let key = |i: u32| (0..i).fold(OrderKey::first(), |k, _| OrderKey::after(&k));
    let named = |s: &str| {
        let mut n = DocName::default();
        n.text = Slot::Const(Value::Str(s.into()));
        n.wrap()
    };
    let rect = |id: NodeId, parent: NodeId, order: OrderKey, x: f64, y: f64, w: Slot, h: f64, c: [f32; 4], name: &str| {
        let mut t = Transform2d::default();
        t.x = n(x);
        t.y = n(y);
        let mut sz = Size::default();
        sz.w = w;
        sz.h = n(h);
        let mut f = Fill::default();
        f.color = Slot::Const(Value::Color(c));
        Op::Create { id, ty: ty("rect"), parent: Some(parent), order, facets: vec![t.wrap(), sz.wrap(), f.wrap(), named(name)] }
    };
    let bound = |e: String| Slot::bound(Expr::parse(&e).expect("demo binding"));
    let port = |name: &str| {
        let mut p = Port::default();
        p.kind = Slot::Const(Value::Str("heat_flow".into()));
        p.dir = Slot::Const(Value::Enum("both".into()));
        // In the kind's units: the template's gauges read these, and an
        // instance's are solved (the physics layer reads over them).
        p.across = Slot::Const(Value::parse_quantity("293.15 K").expect("quantity"));
        p.through = Slot::Const(Value::parse_quantity("0 W").expect("quantity"));
        vec![named(name), p.wrap()]
    };
    let equation = |lhs: String, rhs: String| {
        let mut e = Equation::default();
        e.lhs = Slot::bound(Expr::parse(&lhs).expect("demo equation"));
        e.rhs = Slot::bound(Expr::parse(&rhs).expect("demo equation"));
        e.wrap()
    };
    let spec = |id: NodeId, parent: NodeId, order: OrderKey, name: &str, default: &str| {
        let p = input_spec(Value::parse_quantity(default).expect("quantity"));
        Op::Create { id, ty: ty("port_spec"), parent: Some(parent), order, facets: vec![p.wrap(), named(name)] }
    };
    let template = |id: NodeId, parent: NodeId, order: OrderKey| {
        let mut t = Template::default();
        t.notation = Slot::Const(Value::Str("cartoon".into()));
        Op::Create { id, ty: ty("template"), parent: Some(parent), order, facets: vec![t.wrap()] }
    };

    // The composition.
    let comp = scratch.authored().next_ids(1)[0];
    let mut c = Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    let root_key = next_key(after(&scratch, None));
    phase(&mut scratch, vec![Op::Create { id: comp, ty: ty("composition"), parent: None, order: root_key, facets: vec![named("thermal"), c.wrap()] }]);

    // Definitions, in creation order (ids ascend).
    let ids = scratch.authored().next_ids(23);
    let mut it = ids.into_iter();
    let mut next = move || it.next().expect("reserved");
    let (heater, power, h_out, h_eq, h_t, h_body, h_track, h_rise, h_flow) = (next(), next(), next(), next(), next(), next(), next(), next(), next());
    let (link, r, l_a, l_b, l_eq1, l_eq2, l_t, l_body) = (next(), next(), next(), next(), next(), next(), next(), next());
    let (ambient, t, a_p, a_eq, a_t, a_body) = (next(), next(), next(), next(), next(), next());
    let k0 = next_key(after(&scratch, Some(library)));
    let k1 = OrderKey::after(&k0);
    let k2 = OrderKey::after(&k1);
    phase(&mut scratch, vec![
        Op::Create { id: heater, ty: ty("definition"), parent: Some(library), order: k0, facets: vec![named("heater")] },
        spec(power, heater, key(0), "power", "5 W"),
        Op::Create { id: h_out, ty: ty("port_spec"), parent: Some(heater), order: key(1), facets: port("out") },
        Op::Create { id: h_eq, ty: ty("equation"), parent: Some(heater), order: key(2), facets: vec![equation(format!("{h_out}.port.through"), format!("-{power}.port.signal"))] },
        template(h_t, heater, key(3)),
        rect(h_body, h_t, key(0), 60.0, 110.0, n(120.0), 90.0, [0.86, 0.3, 0.15, 1.0], "heater"),
        rect(h_track, h_t, key(1), 60.0, 240.0, n(300.0), 14.0, [0.85, 0.86, 0.9, 1.0], "track"),
        // The temperature rise above 20 °C: 6 px per kelvin.
        rect(h_rise, h_t, key(2), 60.0, 240.0, bound(format!("clamp(({h_out}.port.across - 293.15 K) / 1 K * 6, 0, 300)")), 14.0, [0.9, 0.2, 0.1, 1.0], "temperature"),
        // The heat leaving the heater: 12 px per watt.
        rect(h_flow, h_t, key(3), 60.0, 266.0, bound(format!("clamp(-{h_out}.port.through / 1 W * 12, 0, 300)")), 10.0, [0.95, 0.65, 0.15, 1.0], "heat flow"),
        Op::Create { id: link, ty: ty("definition"), parent: Some(library), order: k1, facets: vec![named("thermal link")] },
        spec(r, link, key(0), "r", "2 K/W"),
        Op::Create { id: l_a, ty: ty("port_spec"), parent: Some(link), order: key(1), facets: port("a") },
        Op::Create { id: l_b, ty: ty("port_spec"), parent: Some(link), order: key(2), facets: port("b") },
        Op::Create { id: l_eq1, ty: ty("equation"), parent: Some(link), order: key(3), facets: vec![equation(format!("{l_a}.port.through + {l_b}.port.through"), "0 W".into())] },
        Op::Create { id: l_eq2, ty: ty("equation"), parent: Some(link), order: key(4), facets: vec![equation(format!("{l_a}.port.across - {l_b}.port.across"), format!("{r}.port.signal * {l_a}.port.through"))] },
        template(l_t, link, key(5)),
        rect(l_body, l_t, key(0), 180.0, 140.0, n(150.0), 30.0, [0.55, 0.57, 0.62, 1.0], "link"),
        Op::Create { id: ambient, ty: ty("definition"), parent: Some(library), order: k2, facets: vec![named("ambient")] },
        spec(t, ambient, key(0), "t", "293.15 K"),
        Op::Create { id: a_p, ty: ty("port_spec"), parent: Some(ambient), order: key(1), facets: port("p") },
        Op::Create { id: a_eq, ty: ty("equation"), parent: Some(ambient), order: key(2), facets: vec![equation(format!("{a_p}.port.across"), format!("{t}.port.signal"))] },
        template(a_t, ambient, key(3)),
        rect(a_body, a_t, key(0), 330.0, 95.0, n(140.0), 120.0, [0.55, 0.75, 0.95, 1.0], "sink"),
    ]);

    let mut entities = Vec::new();
    for (def, name) in [(heater, "heater"), (link, "thermal link"), (ambient, "ambient")] {
        let place = Placement { entity_parent: Some(model), entity_after: after(&scratch, Some(model)), figure_parent: Some(comp), figure_after: after(&scratch, Some(comp)) };
        let (e, ops) = definition::instantiate_static(scratch.tree(), def, "cartoon", name, &place).expect("thermal instantiates");
        phase(&mut scratch, ops);
        entities.push(e);
    }
    let port_of = |s: &iron_document::Store, e: NodeId, name: &str| {
        let doc = s.tree();
        doc.children(e).iter().copied().find(|&p| doc.get::<DocName>(p).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(name)).expect("port")
    };
    for (from, to) in [((entities[0], "out"), (entities[1], "a")), ((entities[1], "b"), (entities[2], "p"))] {
        let (a, b) = (port_of(&scratch, from.0, from.1), port_of(&scratch, to.0, to.1));
        let id = scratch.authored().next_ids(1)[0];
        let rels = scratch.authored().next_relation_ids(2);
        let end = |e: &str| BTreeMap::from([("end".to_owned(), Value::Str(e.into()))]);
        let order = next_key(after(&scratch, Some(model)));
        let mut c = iron_document::facet::Connection::default();
        c.domain = Slot::Const(Value::Str("thermal".into()));
        phase(&mut scratch, vec![
            Op::Create { id, ty: ty("connection"), parent: Some(model), order, facets: vec![c.wrap()] },
            Op::Link { rel: Relation { id: rels[0], from: id, to: a, rel: RelKind::Connects, data: end("a") } },
            Op::Link { rel: Relation { id: rels[1], from: id, to: b, rel: RelKind::Connects, data: end("b") } },
        ]);
    }
    // The controls: heater power 0–20 W, link resistance 0.5–5 K/W.
    let ids = scratch.authored().next_ids(2);
    let slider = |id: NodeId, y: f64, min: f64, max: f64, value: f64, name: &str, order: OrderKey| {
        let mut sl = Slider::default();
        sl.min = n(min);
        sl.max = n(max);
        sl.step = n(0.1);
        sl.value = n(value);
        let mut tr = Transform2d::default();
        tr.x = n(60.0);
        tr.y = n(y);
        let mut sz = Size::default();
        sz.w = n(300.0);
        sz.h = n(24.0);
        Op::Create { id, ty: ty("slider"), parent: Some(comp), order, facets: vec![tr.wrap(), sz.wrap(), sl.wrap(), named(name)] }
    };
    let k = next_key(after(&scratch, Some(comp)));
    phase(&mut scratch, vec![slider(ids[0], 320.0, 0.0, 20.0, 5.0, "heater power", k.clone()), slider(ids[1], 370.0, 0.5, 5.0, 2.0, "link resistance", OrderKey::after(&k))]);
    phase(&mut scratch, vec![
        Op::Set { id: entities[0], path: "args.power".parse().expect("argument"), slot: Slot::bound(Expr::parse(&format!("{}.slider.value * 1 W", ids[0])).expect("demo binding")) },
        Op::Set { id: entities[1], path: "args.r".parse().expect("argument"), slot: Slot::bound(Expr::parse(&format!("{}.slider.value * 1 K/W", ids[1])).expect("demo binding")) },
    ]);
    out
}

/// The component model's first example (plans/specs/component-model.md,
/// phase 2): the optics definitions placed as *linked* instances in a
/// `components` composition. A source laser, a fiber and a meter, wired
/// port to port, the laser's power following a slider; and a spare laser and
/// two loose fibers. In the model view each is one element with its ports;
/// their pictures and ports are expanded from the definitions, never stored.
fn components(base: &iron_document::Store, before: &[Op], model: NodeId) -> Vec<Op> {
    use iron_document::facet::{Connection, Name};
    let ty = |s: &str| TypeId::lookup(s).expect("registered type");
    let mut scratch = iron_document::Store::with_document(base.authored().clone());
    scratch
        .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: before.to_vec(), exact: false })
        .expect("demo scene applies");
    let mut out: Vec<Op> = Vec::new();
    let mut phase = |scratch: &mut iron_document::Store, ops: Vec<Op>| {
        scratch
            .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: ops.clone(), exact: false })
            .expect("components demo applies");
        out.extend(ops);
    };
    let name_of = |s: &iron_document::Store, id: NodeId| s.tree().get::<Name>(id).and_then(|n| n.text.constant()).and_then(|v| v.as_str()).map(str::to_owned);
    let last = |s: &iron_document::Store, parent: Option<NodeId>| {
        let doc = s.tree();
        let kids = match parent {
            Some(p) => doc.children(p).to_vec(),
            None => doc.roots().to_vec(),
        };
        kids.last().and_then(|&k| doc.live(k)).map(|n| n.order.clone())
    };
    // The tab's own definitions, whose pictures mark where their ports sit
    // with anchors (empties with an `anchor` facet). A fiber's anchors
    // follow what its ports are plugged into, and its curve runs between
    // them, so moving a laser or a meter carries the fiber along.
    let library = scratch.tree().roots().iter().copied().find(|&r| scratch.tree().live(r).is_some_and(|n| n.ty.name() == "library")).expect("library");
    let key = |i: u32| (0..i).fold(OrderKey::first(), |k, _| OrderKey::after(&k));
    let named = |t: &str| {
        let mut n = DocName::default();
        n.text = Slot::Const(Value::Str(t.into()));
        n.wrap()
    };
    let port = |kind: &str, dir: &str, signal: Slot| {
        let mut p = iron_document::facet::Port::default();
        p.kind = Slot::Const(Value::Str(kind.into()));
        p.dir = Slot::Const(Value::Enum(dir.into()));
        p.signal = signal;
        p.wrap()
    };
    let at = |x: f64, y: f64| {
        let mut t = Transform2d::default();
        t.x = n(x);
        t.y = n(y);
        t
    };
    let bound = |e: String| Slot::bound(Expr::parse(&e).expect("demo binding"));
    let cartoon = || {
        let mut t = Template::default();
        t.notation = Slot::Const(Value::Str("cartoon".into()));
        t.wrap()
    };
    let anchor = |port: NodeId, follow: bool| {
        let mut a = iron_document::facet::Anchor::default();
        a.port = Slot::Const(Value::Ref(port));
        a.follow = Slot::Const(Value::Bool(follow));
        a.wrap()
    };
    let paint = |c: [f32; 4]| {
        let mut f = Fill::default();
        f.color = Slot::Const(Value::Color(c));
        f.wrap()
    };
    let size = |w: f64, h: f64| {
        let mut sz = Size::default();
        sz.w = n(w);
        sz.h = n(h);
        sz.wrap()
    };
    let mut lib_key = last(&scratch, Some(library)).map_or_else(OrderKey::first, |k| OrderKey::after(&k));
    let mut next_def_key = || {
        let k = lib_key.clone();
        lib_key = OrderKey::after(&k);
        k
    };

    // A laser: its power in, its light out at the beam's end.
    let laser = {
        let ids = scratch.authored().next_ids(7);
        let (def, power, out, template, body, beam, out_at) = (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6]);
        let mut glow = Fill::default();
        glow.color = Slot::Const(Value::Color([0.95, 0.15, 0.1, 1.0]));
        glow.opacity = bound(format!("clamp({power}.port.signal / 20 mW, 0.15, 1)"));
        phase(&mut scratch, vec![
            Op::Create { id: def, ty: ty("definition"), parent: Some(library), order: next_def_key(), facets: vec![named("source laser")] },
            Op::Create { id: power, ty: ty("port_spec"), parent: Some(def), order: key(0), facets: vec![named("power"), port("value", "in", Slot::Const(Value::parse_quantity("10 mW").expect("quantity")))] },
            Op::Create { id: out, ty: ty("port_spec"), parent: Some(def), order: key(1), facets: vec![named("out"), port("optical_power", "out", bound(format!("{power}.port.signal")))] },
            Op::Create { id: template, ty: ty("template"), parent: Some(def), order: key(2), facets: vec![cartoon()] },
            Op::Create { id: body, ty: ty("rect"), parent: Some(template), order: key(0), facets: vec![at(60.0, 140.0).wrap(), size(130.0, 70.0), paint([0.18, 0.2, 0.26, 1.0]), named("body")] },
            Op::Create { id: beam, ty: ty("rect"), parent: Some(template), order: key(1), facets: vec![at(190.0, 168.0).wrap(), size(50.0, 14.0), glow.wrap(), named("beam")] },
            Op::Create { id: out_at, ty: ty("empty"), parent: Some(template), order: key(2), facets: vec![at(240.0, 175.0).wrap(), anchor(out, false), named("out")] },
        ]);
        def
    };

    // A fiber: its anchors follow what its ports plug into, and its curve
    // runs between them, leaving and arriving level.
    let fiber = {
        let ids = scratch.authored().next_ids(11);
        let (def, loss, length, input, output, template, in_at, out_at, curve, contour, a) = (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6], ids[7], ids[8], ids[9], ids[10]);
        let b = scratch.authored().next_ids(12)[11];
        let point = |id: NodeId, end: NodeId, order: OrderKey| {
            let mut t = Transform2d::default();
            t.x = bound(format!("{end}.transform2d.x"));
            t.y = bound(format!("{end}.transform2d.y"));
            let half = format!("({out_at}.transform2d.x - {in_at}.transform2d.x) / 2");
            let mut h = iron_document::facet::Handles::default();
            h.ix = bound(format!("-{half}"));
            h.iy = n(0.0);
            h.ox = bound(half);
            h.oy = n(0.0);
            Op::Create { id, ty: ty("point"), parent: Some(contour), order, facets: vec![t.wrap(), h.wrap()] }
        };
        let mut line = Stroke::default();
        line.color = Slot::Const(Value::Color([0.96, 0.7, 0.15, 1.0]));
        line.width = n(6.0);
        phase(&mut scratch, vec![
            Op::Create { id: def, ty: ty("definition"), parent: Some(library), order: next_def_key(), facets: vec![named("patch fiber")] },
            Op::Create { id: loss, ty: ty("port_spec"), parent: Some(def), order: key(0), facets: vec![named("loss_db_per_km"), port("value", "in", Slot::Const(Value::Number(0.5)))] },
            Op::Create { id: length, ty: ty("port_spec"), parent: Some(def), order: key(1), facets: vec![named("length_km"), port("value", "in", Slot::Const(Value::Number(2.0)))] },
            Op::Create { id: input, ty: ty("port_spec"), parent: Some(def), order: key(2), facets: vec![named("in"), port("optical_power", "in", Slot::Const(Value::parse_quantity("0 W").expect("quantity")))] },
            Op::Create { id: output, ty: ty("port_spec"), parent: Some(def), order: key(3), facets: vec![named("out"), port("optical_power", "out", bound(format!("{input}.port.signal * pow(10, -{loss}.port.signal * {length}.port.signal / 10)")))] },
            Op::Create { id: template, ty: ty("template"), parent: Some(def), order: key(4), facets: vec![cartoon()] },
            Op::Create { id: in_at, ty: ty("empty"), parent: Some(template), order: key(0), facets: vec![at(240.0, 175.0).wrap(), anchor(input, true), named("in")] },
            Op::Create { id: out_at, ty: ty("empty"), parent: Some(template), order: key(1), facets: vec![at(545.0, 175.0).wrap(), anchor(output, true), named("out")] },
            Op::Create { id: curve, ty: ty("path"), parent: Some(template), order: key(2), facets: vec![at(0.0, 0.0).wrap(), iron_document::facet::PathShape::default().wrap(), line.wrap(), named("fiber")] },
            Op::Create { id: contour, ty: ty("contour"), parent: Some(curve), order: key(0), facets: vec![iron_document::facet::Contour::default().wrap()] },
            point(a, in_at, key(0)),
            point(b, out_at, key(1)),
        ]);
        def
    };

    // A dial meter: the reading as a needle on a dial, and as text. The
    // needle hangs off a pivot (an empty at the dial's centre) that turns
    // with the reading; the angle is linear in the reading, so turning the
    // pivot inverts through the chain to whatever sets the power.
    let meter = {
        let ids = scratch.authored().next_ids(9);
        let (def, input, range, template, dial, in_at, pivot, needle, readout) = (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6], ids[7], ids[8]);
        let mut r = Radius::default();
        r.rx = n(55.0);
        r.ry = n(55.0);
        let mut rim = Stroke::default();
        rim.color = Slot::Const(Value::Color([0.3, 0.32, 0.38, 1.0]));
        rim.width = n(3.0);
        let mut turn = at(600.0, 175.0);
        turn.rot = bound(format!("-3.14159 + {input}.port.signal / {range}.port.signal * 3.14159"));
        let mut words = iron_document::facet::Text::default();
        words.content = bound(format!("fmt({input}.port.signal, \"mW\", 2)"));
        phase(&mut scratch, vec![
            Op::Create { id: def, ty: ty("definition"), parent: Some(library), order: next_def_key(), facets: vec![named("dial meter")] },
            Op::Create { id: input, ty: ty("port_spec"), parent: Some(def), order: key(0), facets: vec![named("in"), port("optical_power", "in", Slot::Const(Value::parse_quantity("0 W").expect("quantity")))] },
            Op::Create { id: range, ty: ty("port_spec"), parent: Some(def), order: key(1), facets: vec![named("range"), port("value", "in", Slot::Const(Value::parse_quantity("20 mW").expect("quantity")))] },
            Op::Create { id: template, ty: ty("template"), parent: Some(def), order: key(2), facets: vec![cartoon()] },
            Op::Create { id: dial, ty: ty("ellipse"), parent: Some(template), order: key(0), facets: vec![at(600.0, 175.0).wrap(), r.wrap(), paint([0.95, 0.96, 0.98, 1.0]), rim.wrap(), named("dial")] },
            // Its port faces left (an anchor's +x is the way it faces), so
            // plugged straight into a laser the meter sits upright.
            Op::Create { id: in_at, ty: ty("empty"), parent: Some(template), order: key(1), facets: vec![{
                let mut t = at(545.0, 175.0);
                t.rot = n(std::f64::consts::PI);
                t.wrap()
            }, anchor(input, false), named("in")] },
            Op::Create { id: pivot, ty: ty("empty"), parent: Some(template), order: key(2), facets: vec![turn.wrap(), named("pivot")] },
            Op::Create { id: needle, ty: ty("rect"), parent: Some(pivot), order: key(0), facets: vec![at(0.0, -2.0).wrap(), size(50.0, 4.0), paint([0.85, 0.2, 0.15, 1.0]), named("needle")] },
            Op::Create { id: readout, ty: ty("text"), parent: Some(template), order: key(3), facets: vec![at(560.0, 240.0).wrap(), words.wrap(), iron_document::facet::Font::default().wrap(), paint([0.1, 0.1, 0.12, 1.0]), named("readout")] },
        ]);
        def
    };
    let spec = |s: &iron_document::Store, def: NodeId, port: &str| {
        s.tree().children(def).iter().copied().find(|&c| name_of(s, c).as_deref() == Some(port)).expect("port_spec")
    };

    let comp = scratch.authored().next_id();
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("components".into()));
    let k = last(&scratch, None).map_or_else(OrderKey::first, |k| OrderKey::after(&k));
    phase(&mut scratch, vec![Op::Create { id: comp, ty: ty("composition"), parent: None, order: k, facets: vec![name.wrap(), {
        let mut c = Composition::default();
        c.dims = Slot::Const(Value::Enum("2d".into()));
        c.wrap()
    }] }]);

    // Each instance: an entity and a `use`, moved by `(dx, dy)`.
    let mut place = |scratch: &mut iron_document::Store, def: NodeId, name: &str, dx: f64, dy: f64| -> NodeId {
        let doc = scratch.tree();
        let at = Placement { entity_parent: Some(model), entity_after: last(scratch, Some(model)), figure_parent: Some(comp), figure_after: last(scratch, Some(comp)) };
        let (e, mut ops) = definition::instantiate(doc, def, "cartoon", name, &at).expect("components instantiate");
        if let Some(Op::Create { facets, .. }) = ops.iter_mut().find(|op| matches!(op, Op::Create { ty, .. } if ty.name() == "use")) {
            for f in facets.iter_mut() {
                if let iron_document::Facet::Transform2d(t) = f {
                    t.x = n(dx);
                    t.y = n(dy);
                }
            }
        }
        phase(scratch, ops);
        e
    };
    let source = place(&mut scratch, laser, "source", 0.0, 0.0);
    let line = place(&mut scratch, fiber, "fiber", 0.0, 0.0);
    let gauge = place(&mut scratch, meter, "meter", 0.0, 0.0);
    let spare = place(&mut scratch, laser, "spare laser", 0.0, 300.0);
    let short = place(&mut scratch, fiber, "short fiber", 300.0, 300.0);
    let long = place(&mut scratch, fiber, "long fiber", 300.0, 420.0);

    // Wired port to port: the expanded ports' ids name the instance and the
    // definition's port_spec, so they are known before the ports exist.
    for (i, (from, fd, to, td)) in [(source, laser, line, fiber), (line, fiber, gauge, meter)].into_iter().enumerate() {
        let a = NodeId::expanded(from, spec(&scratch, fd, "out")).expect("expanded id");
        let b = NodeId::expanded(to, spec(&scratch, td, "in")).expect("expanded id");
        let id = scratch.authored().next_id();
        let rels = scratch.authored().next_relation_ids(2);
        let end = |e: &str| BTreeMap::from([("end".to_owned(), Value::Str(e.into()))]);
        let mut c = Connection::default();
        c.domain = Slot::Const(Value::Str("optical".into()));
        let _ = i;
        let k = last(&scratch, Some(model)).map_or_else(OrderKey::first, |k| OrderKey::after(&k));
        phase(&mut scratch, vec![
            Op::Create { id, ty: ty("connection"), parent: Some(model), order: k, facets: vec![c.wrap()] },
            Op::Link { rel: Relation { id: rels[0], from: id, to: a, rel: RelKind::Connects, data: end("a") } },
            Op::Link { rel: Relation { id: rels[1], from: id, to: b, rel: RelKind::Connects, data: end("b") } },
        ]);
    }

    // The source's power (0–20 mW) follows a slider; the loose fibers are
    // set to other lengths.
    let slider = scratch.authored().next_id();
    let mut sl = Slider::default();
    sl.min = n(0.0);
    sl.max = n(20.0);
    sl.step = n(0.1);
    sl.value = n(10.0);
    let mut t = Transform2d::default();
    t.x = n(60.0);
    t.y = n(340.0);
    let mut sz = Size::default();
    sz.w = n(300.0);
    sz.h = n(24.0);
    let mut name = DocName::default();
    name.text = Slot::Const(Value::Str("source power".into()));
    let k = last(&scratch, Some(comp)).map_or_else(OrderKey::first, |k| OrderKey::after(&k));
    phase(&mut scratch, vec![Op::Create { id: slider, ty: ty("slider"), parent: Some(comp), order: k, facets: vec![t.wrap(), sz.wrap(), sl.wrap(), name.wrap()] }]);
    phase(&mut scratch, vec![
        Op::Set { id: source, path: "args.power".parse().expect("argument"), slot: Slot::bound(Expr::parse(&format!("{slider}.slider.value * 1 mW")).expect("demo binding")) },
        Op::Set { id: short, path: "args.length_km".parse().expect("argument"), slot: Slot::Const(Value::Number(0.5)) },
        Op::Set { id: long, path: "args.length_km".parse().expect("argument"), slot: Slot::Const(Value::Number(10.0)) },
    ]);
    let _ = spare;
    out
}

/// The contexts showcase (plans/specs/contexts.md): three compositions whose
/// behaviour comes from context data, in one transaction after the demo
/// scene (so the demo's ids stay put; `?showcase=0` leaves it out, as the
/// driver does). `outline`: a notation extending `std:free-2d` whose texts
/// edit on entering, so a table's cell takes words on the first
/// double-click; and a column stack to reorder (drag, Alt+arrows) whose items
/// glide. `pitch`: a notation with its own palette, keys and inspector
/// sections. `dials`: controls made only of inline `affords` facets.
/// The gallery's pages (plans/specs/demo.md), in tab order, each an edit
/// (plans/specs/markup.md); a page's clips go `in=` the page (its
/// timeline), `#MODEL` stands for the model root its connections go in. The
/// RC page comes after them.
const GALLERY: [&str; 10] = [
    include_str!("gallery/oscillator.xml"),
    include_str!("gallery/refraction.xml"),
    include_str!("gallery/interference.xml"),
    include_str!("gallery/wavepacket.xml"),
    include_str!("gallery/fourier.xml"),
    include_str!("gallery/kepler.xml"),
    include_str!("gallery/lorenz.xml"),
    include_str!("gallery/blackbody.xml"),
    include_str!("gallery/enzyme.xml"),
    include_str!("gallery/pulses.xml"),
];
/// The RC charging page, with the circuit it embeds.
const RC_PAGE: &str = include_str!("gallery/rc.xml");

pub fn showcase(store: &iron_document::Store) -> Result<iron_document::TransactionInput, String> {
    use iron_document::contexts;
    use iron_document::facet::{Affords, Font, Layout, Text};
    use iron_document::table;
    let ty = |s: &str| TypeId::lookup(s).expect("registered type");
    let mut scratch = iron_document::Store::with_document(store.authored().clone());
    let mut out: Vec<Op> = Vec::new();
    let mut phase = |scratch: &mut iron_document::Store, ops: Vec<Op>| -> Result<(), String> {
        scratch
            .apply(iron_document::TransactionInput { label: "scratch".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: ops.clone(), exact: false })
            .map_err(|e| e.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))?;
        out.extend(ops);
        Ok(())
    };
    let named = |t: &str| {
        let mut nm = DocName::default();
        nm.text = Slot::Const(Value::Str(t.into()));
        nm.wrap()
    };
    let at = |x: f64, y: f64| {
        let mut t = Transform2d::default();
        t.x = n(x);
        t.y = n(y);
        t
    };
    // Colours are the theme's tokens (palette.rs), so light and dark both read.
    let token = |name: &str| Slot::bound(Expr::parse(&format!("@{name}")).expect("a colour token"));
    // Text draws with its fill: the theme's ink unless a caption says otherwise.
    let words = |content: &str, size: f64| -> Vec<iron_document::Facet> {
        let mut t = Text::default();
        t.content = Slot::Const(Value::Str(content.into()));
        let mut f = Font::default();
        f.size = n(size);
        let mut ink = Fill::default();
        ink.color = token("ink");
        vec![t.wrap(), f.wrap(), ink.wrap()]
    };
    let affords = |style: &str| {
        let mut a = Affords::default();
        a.style = Slot::Const(Value::Str(style.into()));
        a.wrap()
    };
    let bound = |e: String| Slot::bound(Expr::parse(&e).expect("showcase binding"));
    let paint = |name: &str| {
        let mut f = Fill::default();
        f.color = token(name);
        f.wrap()
    };
    let after_roots = |s: &iron_document::Store| s.tree().roots().iter().filter_map(|&r| s.tree().live(r)).map(|n| n.order.clone()).max().map_or_else(OrderKey::first, |k| OrderKey::after(&k));
    let composition = |s: &iron_document::Store, id: NodeId, name: &str, notation: &str| {
        let mut c = Composition::default();
        c.notation = Slot::Const(Value::Str(notation.into()));
        Op::Create { id, ty: ty("composition"), parent: None, order: after_roots(s), facets: vec![named(name), c.wrap()] }
    };
    let key = |i: u32| (0..i).fold(OrderKey::first(), |k, _| OrderKey::after(&k));
    // The gallery's compositions go before every root the demo scene made,
    // so their tabs come first, each after the one before.
    let first_root = scratch.tree().roots().iter().filter_map(|&r| scratch.tree().live(r)).map(|n| n.order.clone()).min();
    let mut gallery_last: Option<OrderKey> = None;
    let mut gallery_key = move || {
        let k = match (&gallery_last, &first_root) {
            (None, Some(f)) => OrderKey::before(f),
            (Some(l), Some(f)) => OrderKey::between(Some(l), Some(f)).expect("ordered keys"),
            (Some(l), None) => OrderKey::after(l),
            (None, None) => OrderKey::first(),
        };
        gallery_last = Some(k.clone());
        k
    };
    let caption = |id: NodeId, parent: NodeId, i: u32, x: f64, y: f64, text: &str| {
        let mut f: Vec<iron_document::Facet> = words(text, 14.0).into_iter().filter(|f| f.kind() != iron_document::FacetKind::Fill).collect();
        f.push(at(x, y).wrap());
        f.push(paint("ink-2"));
        Op::Create { id, ty: ty("text"), parent: Some(parent), order: key(i), facets: f }
    };

    // The scene's colours become the theme's tokens, so it reads in light
    // and dark. Here rather than in the scene: a token joins the document
    // as nodes of its own, which would move the ids the scripts know.
    let mut recolour = Vec::new();
    {
        let doc = scratch.tree();
        for r in doc.roots().to_vec() {
            for id in doc.descendants(r) {
                if id.is_expanded() || !doc.is_live(id) {
                    continue;
                }
                for leaf in ["fill.color", "stroke.color"] {
                    let path: LeafPath = leaf.parse().expect("declared leaf");
                    if let Some(Slot::Const(Value::Color(c))) = doc.leaf(id, path) {
                        recolour.push(Op::Set { id, path, slot: themed(*c) });
                    }
                }
            }
        }
    }
    phase(&mut scratch, recolour)?;

    // Outline.
    let (ops, _) = contexts::put_ops(scratch.tree(), "<context name=\"outline\" extends=\"std:free-2d\">\n  <rule match=\"type:text\" affords.enter=\"edit\"/>\n  <rule match=\"view\" chrome.hover=\"off\" chrome.grip=\"14\" tolerance.hit=\"2\"/>\n</context>")?;
    phase(&mut scratch, ops)?;
    let outline = scratch.authored().next_id();
    let op = composition(&scratch, outline, "outline", "outline");
    phase(&mut scratch, vec![op])?;
    let ids = scratch.authored().next_ids(1);
    phase(&mut scratch, vec![caption(ids[0], outline, 0, 60.0, 24.0, "A notation whose texts edit on entering: double-click the table, then a cell, and type.\nArrows move between cells; Tab past the last adds a row; Esc goes back to the table.")])?;
    let rows: Vec<Vec<String>> = ["Polyimide (µm) | 75 | 100 | 125", "S (µm) | 85 | 113 | 140", "Gap W (µm) | 153 | 138 | 125"].iter().map(|r| r.split('|').map(|c| c.trim().to_owned()).collect()).collect();
    let spec = table::Spec { rows, preset: table::Preset::Light, header: 1, label_col: true, emphasis: Some(2), align: vec![] };
    let (ops, _) = table::create_ops(scratch.tree(), Some(outline), key(1), [60.0, 60.0], &spec)?;
    phase(&mut scratch, ops)?;
    let ids = scratch.authored().next_ids(6);
    let mut layout = Layout::default();
    layout.mode = Slot::Const(Value::Enum("stack_y".into()));
    layout.gap = n(8.0);
    for p in [&mut layout.pad_t, &mut layout.pad_r, &mut layout.pad_b, &mut layout.pad_l] {
        *p = n(12.0);
    }
    let item = |id: NodeId, i: u32, text: &str| {
        let mut f = words(text, 18.0);
        f.push(at(0.0, 0.0).wrap());
        Op::Create { id, ty: ty("text"), parent: Some(ids[1]), order: key(i), facets: f }
    };
    phase(&mut scratch, vec![
        caption(ids[0], outline, 2, 60.0, 250.0, "A column stack: double-click an item, drag it (the others glide aside), or press Alt+Up/Down."),
        Op::Create { id: ids[1], ty: ty("group"), parent: Some(outline), order: key(3), facets: vec![at(60.0, 280.0).wrap(), layout.wrap(), named("stack")] },
        item(ids[2], 0, "First point"),
        item(ids[3], 1, "Second point"),
        item(ids[4], 2, "Third point"),
        caption(ids[5], outline, 4, 60.0, 420.0, "Touch-like chrome, from the same context: nothing lights on hover, and grips are 14 px and reach twice as far."),
    ])?;

    // Data (affordances.md demo 4): one dataset, three sliders, shown as a
    // table of bound readouts and as bars bound to it. Drag a bar's top and
    // its cell follows; type a number in a cell and its bar moves (typed
    // words invert through their `fmt` binding onto the slider).
    let data = scratch.authored().next_id();
    let op = composition(&scratch, data, "data", "free");
    phase(&mut scratch, vec![op])?;
    let names = ["north", "east", "south"];
    let values = [0.4, 0.7, 0.55];
    let ids = scratch.authored().next_ids(4);
    let mut ops = vec![caption(ids[0], data, 0, 60.0, 16.0, "One dataset, two pictures: drag a bar's top and its cell follows; double-click the table,\nthen a cell, and type a number: its bar moves. The sliders are the data.")];
    for (i, (name, v)) in names.iter().zip(values).enumerate() {
        let mut s = Slider::default();
        s.value = n(v);
        let f = vec![at(60.0, 70.0 + 40.0 * i as f64).wrap(), s.wrap(), named(name)];
        ops.push(Op::Create { id: ids[1 + i], ty: ty("slider"), parent: Some(data), order: key(1 + i as u32), facets: f });
    }
    phase(&mut scratch, ops)?;
    let sliders = [ids[1], ids[2], ids[3]];
    let mut rows = vec![vec!["Region".to_owned(), "Value".to_owned()]];
    for (name, s) in names.iter().zip(sliders) {
        rows.push(vec![name.to_string(), format!("{{= fmt({s}.slider.value * 100, 0)}}")]);
    }
    let spec = table::Spec { rows, preset: table::Preset::Light, header: 1, label_col: true, emphasis: None, align: vec![] };
    let (ops, _) = table::create_ops(scratch.tree(), Some(data), key(4), [60.0, 220.0], &spec)?;
    phase(&mut scratch, ops)?;
    let ids = scratch.authored().next_ids(6);
    let mut ops = Vec::new();
    for (i, (name, s)) in names.iter().zip(sliders).enumerate() {
        let x = 420.0 + 70.0 * i as f64;
        let mut place = at(x, 0.0);
        place.y = bound(format!("380 - {s}.slider.value * 250"));
        let mut sz = Size::default();
        sz.w = n(44.0);
        sz.h = bound(format!("{s}.slider.value * 250"));
        ops.push(Op::Create { id: ids[i], ty: ty("rect"), parent: Some(data), order: key(5 + i as u32), facets: vec![place.wrap(), sz.wrap(), paint("series-1"), named(&format!("{name} bar")), affords("drag: track; axis: -y; drives: size.h")] });
    }
    for (i, name) in names.iter().enumerate() {
        ops.push(caption(ids[3 + i], data, 8 + i as u32, 424.0 + 70.0 * i as f64, 390.0, name));
    }
    phase(&mut scratch, ops)?;

    // The gallery: science pieces, one composition each, written as edits
    // (plans/specs/markup.md, demo.md); their tabs come first.
    let model = {
        let doc = scratch.tree();
        doc.nodes_of_type(ty("model")).find(|&n| doc.is_live(n)).ok_or("no model root for the gallery's connections")?
    };
    let page = |scratch: &iron_document::Store, src: &str, key: Option<OrderKey>| -> Result<Vec<Op>, String> {
        let src = src.replace("#MODEL", &model.to_string());
        let (tx, _) = iron_document::edit::transaction(scratch, &src, "gallery", Actor::System)?;
        let mut ops = tx.ops;
        // Its page among the gallery's tabs.
        if let Some(k) = key
            && let Some(Op::Create { order, .. }) = ops.iter_mut().find(|op| matches!(op, Op::Create { parent: None, ty, .. } if ty.name() == "composition"))
        {
            *order = k;
        }
        Ok(ops)
    };
    for src in GALLERY {
        let ops = page(&scratch, src, Some(gallery_key()))?;
        phase(&mut scratch, ops)?;
    }

    // Circuit (schematic.md): a divider in the schematic notation, its parts
    // from the parts library, wired pin to pin, solved live; a probe reads
    // its middle and a slider sets R2.
    let circuit = scratch.authored().next_id();
    let op = composition(&scratch, circuit, "circuit", "schematic");
    phase(&mut scratch, vec![op])?;
    let ids = scratch.authored().next_ids(1);
    phase(&mut scratch, vec![caption(ids[0], circuit, 0, 60.0, 16.0, "A schematic notation: W wires pin to pin (click a pin, click corners, click a pin; Space flips the elbow),\nR C L E I G P place parts (Space turns them), all on a 10 px grid. The probe reads the divider's middle\nfrom the network solve; drag the slider to change R2, or a part to see its wires follow.")])?;
    let mut placed = Vec::new();
    for (key, x, y, turns) in [("vsource", 120.0, 220.0, 0.0), ("resistor", 220.0, 160.0, 0.0), ("resistor", 300.0, 220.0, 1.0), ("ground", 120.0, 300.0, 0.0), ("probe", 250.0, 130.0, 0.0)] {
        let part = iron_document::parts::find(key).ok_or("no such part")?;
        let (ops, p) = iron_document::parts::place_ops(scratch.authored(), part, circuit, [x, y], turns * std::f64::consts::FRAC_PI_2, None)?;
        phase(&mut scratch, ops)?;
        placed.push(p);
    }
    let [v1, r1, r2, gnd, probe] = placed[..] else { unreachable!() };
    let pins = iron_document::parts::pins_on(&scratch, circuit);
    let end = |p: iron_document::parts::Placed, name: &str| -> Result<(iron_document::parts::End, [f64; 2]), String> {
        let pin = iron_document::parts::pin(scratch.tree(), p.entity, name).ok_or("no pin")?;
        pins.iter().find(|(e, _)| e.pin == pin).copied().ok_or_else(|| "pin not drawn".to_owned())
    };
    let wires = [(end(v1, "p")?, end(r1, "a")?, true), (end(r1, "b")?, end(r2, "a")?, false), (end(r2, "b")?, end(v1, "n")?, false), (end(v1, "n")?, end(gnd, "g")?, false), (end(r1, "b")?, end(probe, "t")?, false)];
    for ((a, pa), (b, pb), vertical_first) in wires {
        let mut pts = vec![pa];
        pts.extend(iron_document::parts::elbow(pa, pb, vertical_first));
        pts.push(pb);
        let (ops, _) = iron_document::parts::wire_ops(scratch.tree(), circuit, a, b, &pts)?;
        phase(&mut scratch, ops)?;
    }
    let s = scratch.authored().next_ids(2);
    let mut level = Slider::default();
    level.value = n(0.5);
    phase(&mut scratch, vec![
        Op::Create { id: s[0], ty: ty("slider"), parent: Some(circuit), order: key(20), facets: vec![at(420.0, 200.0).wrap(), level.wrap(), named("R2")] },
        caption(s[1], circuit, 21, 420.0, 230.0, "R2 = slider × 4 kΩ"),
        Op::Set { id: r2.entity, path: "args.R".parse().expect("argument"), slot: bound(format!("{}.slider.value * 4 kΩ", s[0])) },
        Op::Set { id: v1.entity, path: "args.V".parse().expect("argument"), slot: Slot::Const(Value::parse_quantity("9 V").expect("quantity")) },
    ])?;
    // The RC charging page and the circuit it embeds (schematic.md), a
    // schematic of its own whose R and C follow the page's sliders.
    let ops = page(&scratch, RC_PAGE, None)?;
    phase(&mut scratch, ops)?;
    // A narrative about the demo (narrative-panel.md): mentions, live values
    // and view blocks over the scene, the pendulum and the assembly.
    if let Some(md) = lesson_markdown(scratch.tree()) {
        let blocks = iron_document::narrative::parse_markdown(&md);
        let (_, ops) = iron_document::narrative::create_ops(scratch.tree(), "lesson", &blocks);
        phase(&mut scratch, ops)?;
    }
    // Titles, captions and labels for the demo scene's compositions, last
    // in each: the scene's own ids, which the scripts know, never move.
    for (name, src) in notes() {
        let doc = scratch.tree();
        let Some(comp) = iron_document::composition::compositions(doc).into_iter().find(|&c| doc.get::<DocName>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(name)) else {
            return Err(format!("notes for {name}: no such composition"));
        };
        let order = doc.children(comp).iter().filter_map(|&c| doc.live(c)).map(|n| n.order.clone()).max().map_or_else(OrderKey::first, |k| OrderKey::after(&k));
        let built = iron_document::markup::ops(src, Some(comp), order, doc.next_id()).map_err(|e| format!("notes for {name}: {e}"))?;
        phase(&mut scratch, built.ops)?;
    }
    Ok(iron_document::TransactionInput { label: "open showcase".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops: out, exact: false })
}

/// `gallery/notes.xml`: each `<notes for="composition">` and the node
/// markup inside it.
fn notes() -> Vec<(&'static str, &'static str)> {
    const NOTES: &str = include_str!("gallery/notes.xml");
    NOTES
        .split("<notes for=\"")
        .skip(1)
        .map(|part| {
            let (name, rest) = part.split_once("\">").expect("a notes element");
            (name, rest.split_once("</notes>").expect("closed notes").0)
        })
        .collect()
}

/// The demo's lesson, naming its nodes by id; `None` if the demo scene is
/// not there (a document without it gets no lesson).
fn lesson_markdown(doc: Tree<'_>) -> Option<String> {
    let named = |want: &str, ty: &str| -> Option<NodeId> {
        doc.nodes_of_type(TypeId::lookup(ty)?).find(|&id| doc.live(id).is_some() && doc.get::<DocName>(id).and_then(|n| n.text.constant().and_then(|v| v.as_str().map(str::to_owned))).as_deref() == Some(want))
    };
    let square = named("square", "rect")?;
    let shadow = named("shadow", "rect")?;
    let level = named("level", "slider")?;
    let torus = named("torus", "mesh")?;
    let lines = [
        "# A tour of the demo".to_owned(),
        String::new(),
        "This lesson is a **narrative**: text stored as blocks in the document, whose words can point at things in the scene. Hover a highlighted name to light up what it refers to; ⌘-click it to select it.".to_owned(),
        String::new(),
        "::view[The scene]{show=scene}".to_owned(),
        String::new(),
        format!("The :e[square]{{{square}}} sits at x = :val{{{square}.transform2d.x digits=0}}. Its :e[shadow]{{{shadow}}} is bound to it, so dragging either moves both, and the number here follows."),
        String::new(),
        format!("The :e[level]{{{level}}} slider reads :val{{{level}.slider.value digits=2}}; the bars beside it are bound to that value."),
        String::new(),
        "::view[The pendulum]{show=pendulum}".to_owned(),
        String::new(),
        "## In three dimensions".to_owned(),
        String::new(),
        "::view[The assembly]{show=assembly}".to_owned(),
        String::new(),
        format!("The :e[torus]{{{torus}}} spins on the timeline. Scroll a view block to the top of this panel, or click its header, to show its composition."),
        String::new(),
        "- Type anywhere: each pause is one undoable step.".to_owned(),
        "- Type `#` to mention something by name.".to_owned(),
        "- Ask the model to write at the cursor, below.".to_owned(),
    ];
    Some(lines.join("\n"))
}

/// A new scope's starting document as snapshot text (`engine_api::
/// scope_template`), built in a fresh store: `"empty"` is a `main` 2D
/// composition (what the Main view shows), a library and a model; `"demo"`
/// is the demo scene plus the contexts showcase, as a first visit gets.
pub fn template_snapshot(kind: &str) -> Result<String, String> {
    let mut store = iron_document::Store::new();
    let err = |e: Vec<iron_document::ApplyError>| e.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
    match kind {
        "empty" => {
            let ty = |s: &str| TypeId::lookup(s).expect("registered type");
            let ids = store.authored().next_ids(3);
            let named = |t: &str| {
                let mut nm = DocName::default();
                nm.text = Slot::Const(Value::Str(t.into()));
                nm.wrap()
            };
            let mut c = Composition::default();
            c.dims = Slot::Const(Value::Enum("2d".into()));
            let k0 = OrderKey::first();
            let k1 = OrderKey::after(&k0);
            let k2 = OrderKey::after(&k1);
            let ops = vec![
                Op::Create { id: ids[0], ty: ty("composition"), parent: None, order: k0, facets: vec![named("main"), c.wrap()] },
                Op::Create { id: ids[1], ty: ty("library"), parent: None, order: k1, facets: vec![named("library")] },
                Op::Create { id: ids[2], ty: ty("model"), parent: None, order: k2, facets: vec![named("model")] },
            ];
            store
                .apply(iron_document::TransactionInput { label: "new scope".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops, exact: false })
                .map_err(err)?;
        }
        "demo" => {
            let tx = demo_scene(&store);
            store.apply(tx).map_err(err)?;
            let tx = showcase(&store)?;
            store.apply(tx).map_err(err)?;
        }
        other => return Err(format!("unknown scope template {other:?} (empty, demo)")),
    }
    store.clear_history();
    Ok(store.save())
}

#[cfg(test)]
mod tests {
    /// PT-1's diagnosis (handoff-patches.md): with one page shown, the
    /// hidden Lorenz page's accumulators hold still.
    #[test]
    fn a_hidden_lorenz_page_holds_still() {
        use iron_document::{Interest, Store, composition, narrative};
        let text = super::template_snapshot("demo").unwrap();
        let mut store = Store::load(&text).unwrap();
        let (main, lorenz, x) = {
            let doc = store.tree();
            let comps = composition::compositions(doc);
            let named = |n: &str| comps.iter().copied().find(|&c| narrative::name(doc, c) == n).unwrap_or_else(|| panic!("no {n}: {:?}", comps.iter().map(|&c| narrative::name(doc, c)).collect::<Vec<_>>()));
            let lorenz = named("lorenz");
            let x = doc.descendants(lorenz).into_iter().find(|&n| narrative::name(doc, n) == "x state").unwrap();
            (comps.iter().copied().find(|&c| c != lorenz).unwrap(), lorenz, x)
        };
        store.set_observe_all(false);
        store.set_motion(true);
        store.observe(Interest::Region { composition: main, rect: [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0], zoom: 1.0 });
        let at = |s: &Store| s.resolved(x, "accumulate.value".parse::<iron_document::LeafPath>().unwrap()).unwrap().as_f64().unwrap();
        // The host's code worker answers what each frame asks (the plots'
        // kernels) before the next frame, as the web host's `query_result`
        // does.
        let out = store.advance(0.0);
        crate::document_bridge::host_reference::answer_code_models(&mut store, &out.queries);
        let start = at(&store);
        for i in 1..30 {
            let out = store.advance(i as f64 / 60.0);
            crate::document_bridge::host_reference::answer_code_models(&mut store, &out.queries);
            assert!(!out.wake.live.contains(&lorenz), "the hidden Lorenz page is reported moving at frame {i}");
        }
        println!("shown {}: x state {start} -> {}", narrative::name(store.tree(), main), at(&store));
        assert_eq!(at(&store), start, "the hidden Lorenz page stepped");
    }

    /// A scope of `kind` with a new composition holding one rect, observed
    /// alone (as a user working in a new tab sees it) or with every
    /// composition (`all`), run for a second. The store and the rect.
    fn new_composition_in(kind: &str, all: bool) -> (iron_document::Store, iron_document::NodeId) {
        use iron_document::facet::{self, Size, Transform2d};
        use iron_document::{Actor, Interest, LeafStruct, Op, OrderKey, Slot, Store, TransactionInput, TypeId, Value};
        // `DOC=<file>` measures a saved document (`__iron.save()`) instead
        // of the demo template.
        let text = match std::env::var("DOC") {
            Ok(path) if kind == "demo" => std::fs::read_to_string(path).unwrap(),
            _ => super::template_snapshot(kind).unwrap(),
        };
        let mut store = Store::load(&text).unwrap();
        let (comp, rect) = {
            let doc = store.authored();
            let ids = doc.next_ids(2);
            (ids[0], ids[1])
        };
        let order = {
            let doc = store.tree();
            doc.roots().iter().filter(|r| !r.is_session()).filter_map(|&r| doc.live(r)).map(|r| r.order.clone()).max().map_or_else(OrderKey::first, |k| OrderKey::after(&k))
        };
        let mut c = facet::Composition::default();
        c.dims = Slot::Const(Value::Enum("2d".into()));
        let mut t = Transform2d::default();
        t.x = Slot::Const(Value::Number(100.0));
        t.y = Slot::Const(Value::Number(100.0));
        let mut sz = Size::default();
        sz.w = Slot::Const(Value::Number(150.0));
        sz.h = Slot::Const(Value::Number(100.0));
        let ops = vec![
            Op::Create { id: comp, ty: TypeId::lookup("composition").unwrap(), parent: None, order, facets: vec![{ let mut n = facet::Name::default(); n.text = Slot::Const(Value::Str("perf".into())); n.wrap() }, c.wrap()] },
            Op::Create { id: rect, ty: TypeId::lookup("rect").unwrap(), parent: Some(comp), order: OrderKey::first(), facets: vec![t.wrap(), sz.wrap()] },
        ];
        store.apply(TransactionInput { label: "perf".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops, exact: false }).unwrap();
        store.set_observe_all(false);
        store.set_motion(true);
        let everything = [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0];
        let comps = if all { iron_document::composition::compositions(store.tree()) } else { vec![comp] };
        for c in comps {
            store.observe(Interest::Region { composition: c, rect: everything, zoom: 1.0 });
        }
        for i in 0..60 {
            store.advance(i as f64 / 60.0);
        }
        (store, rect)
    }

    /// A drag and the playhead moving in a new composition of the demo, the
    /// rest of the demo hidden: the gate decides once and then keeps its
    /// decision, frame after frame. Deciding walks every hidden composition
    /// and its readers (8 ms a frame natively on the demo, 2026-11-21), so a
    /// frame that changes nothing the gate reads must not decide.
    /// `drag_in_a_new_composition_time` measures the same frames.
    #[test]
    fn a_drag_and_playback_in_a_new_composition_keep_the_gate_s_decision() {
        use iron_document::Value;
        let (mut store, rect) = new_composition_in("demo", false);
        let page = iron_document::composition::composition_of(store.tree(), rect).unwrap();
        // The first `set_playhead` makes the page's clock: structure,
        // decided once.
        store.set_playhead(page, 0.0);
        store.advance(1.0);
        let decided = store.gate_decisions();
        store.begin_gesture(&[rect]);
        for k in 0..30 {
            store.preview(rect, "transform2d.x".parse().unwrap(), Value::Number(100.0 + k as f64));
            store.advance(1.0 + k as f64 / 60.0);
        }
        assert_eq!(store.gate_decisions(), decided, "a drag's frames decided again");
        for k in 0..30 {
            store.set_playhead(page, k as f64 / 60.0);
            store.advance(2.0 + k as f64 / 60.0);
        }
        assert_eq!(store.gate_decisions(), decided, "the playhead's frames decided again");
    }

    /// A drag in a new composition, in an empty scope and in the demo: the
    /// two compositions are the same, so the store's share of a frame should
    /// be too. Per frame: preview x and y, then `advance`; then the playhead
    /// moving (`set_playhead`, then `advance`). `ALL=1` observes
    /// every composition too, as if every tab were a view.
    ///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin drag_in_a_new_composition -- --ignored --nocapture
    #[test]
    #[ignore]
    fn drag_in_a_new_composition_time() {
        use iron_document::Value;
        let all = std::env::var_os("ALL").is_some();
        for kind in ["empty", "demo"] {
            let (mut store, rect) = new_composition_in(kind, all);
            let x: iron_document::LeafPath = "transform2d.x".parse().unwrap();
            let y: iron_document::LeafPath = "transform2d.y".parse().unwrap();
            store.begin_gesture(&[rect]);
            let (mut prev, mut adv) = (Vec::new(), Vec::new());
            for k in 0..600 {
                let now = 1.0 + k as f64 / 60.0;
                let s = std::time::Instant::now();
                store.preview(rect, x, Value::Number(100.0 + k as f64 * 0.5));
                store.preview(rect, y, Value::Number(100.0 + k as f64 * 0.25));
                prev.push(s.elapsed().as_secs_f64() * 1e3);
                let s = std::time::Instant::now();
                store.advance(now);
                adv.push(s.elapsed().as_secs_f64() * 1e3);
            }
            // The playhead moving, as playing does: `set_playhead` writes
            // the page's clock's `t` each frame.
            let page = iron_document::composition::composition_of(store.tree(), rect).unwrap();
            let mut play = Vec::new();
            for k in 0..600 {
                let now = 20.0 + k as f64 / 60.0;
                let s = std::time::Instant::now();
                store.set_playhead(page, k as f64 / 60.0);
                store.advance(now);
                play.push(s.elapsed().as_secs_f64() * 1e3);
            }
            // Playing, as the transport does: the playhead advanced inside
            // `advance`, looping over 0-4 s.
            crate::document_bridge::clock::set(&mut store, &[("loop_in", Value::Number(0.0)), ("loop_out", Value::Number(4.0)), ("playing", Value::Bool(true))]).unwrap();
            let mut looping = Vec::new();
            let frames = std::env::var("FRAMES").ok().and_then(|f| f.parse().ok()).unwrap_or(600);
            for k in 0..frames {
                let now = 40.0 + k as f64 / 60.0;
                let s = std::time::Instant::now();
                store.advance(now);
                looping.push(s.elapsed().as_secs_f64() * 1e3);
            }
            let q = |v: &mut Vec<f64>, f: f64| {
                v.sort_by(f64::total_cmp);
                v[((v.len() - 1) as f64 * f) as usize]
            };
            println!(
                "{kind}{}: {} live nodes; preview p50 {:.3} p95 {:.3} ms; advance p50 {:.3} p95 {:.3} ms",
                if all { " (all observed)" } else { "" },
                store.tree().live_nodes().count(),
                q(&mut prev, 0.5),
                q(&mut prev, 0.95),
                q(&mut adv, 0.5),
                q(&mut adv, 0.95)
            );
            println!("  set_playhead + advance p50 {:.3} p95 {:.3} ms", q(&mut play, 0.5), q(&mut play, 0.95));
            println!("  playing, looping: advance p50 {:.3} p95 {:.3} ms", q(&mut looping, 0.5), q(&mut looping, 0.95));
        }
    }

    /// The Lorenz page shown alone and running, frame by frame: the frames
    /// that cost most, and whether the gate decided in them.
    ///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin lorenz_frames -- --ignored --nocapture
    #[test]
    #[ignore]
    fn lorenz_frames_time() {
        use iron_document::{Interest, Store, composition, narrative};
        let mut store = Store::load(&super::template_snapshot("demo").unwrap()).unwrap();
        let lorenz = {
            let doc = store.tree();
            composition::compositions(doc).into_iter().find(|&c| narrative::name(doc, c) == "lorenz").unwrap()
        };
        store.set_observe_all(false);
        store.set_motion(true);
        store.observe(Interest::Region { composition: lorenz, rect: [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0], zoom: 1.0 });
        let mut frames = Vec::new();
        for k in 0..900 {
            let decided = store.gate_decisions();
            let nodes = store.tree().live_nodes().count();
            let s = std::time::Instant::now();
            store.advance(k as f64 / 60.0);
            let ms = s.elapsed().as_secs_f64() * 1e3;
            frames.push((ms, k, store.gate_decisions() - decided, store.tree().live_nodes().count() as i64 - nodes as i64));
        }
        let mut sorted: Vec<f64> = frames.iter().map(|f| f.0).collect();
        sorted.sort_by(f64::total_cmp);
        println!("p50 {:.3} ms, p95 {:.3} ms, max {:.3} ms", sorted[450], sorted[855], sorted[899]);
        for (ms, k, decided, dn) in frames.iter().filter(|f| f.0 > 3.0 * sorted[450] + 0.5) {
            println!("frame {k}: {ms:.3} ms, gate decided {decided}, live nodes {dn:+}");
        }
    }

    /// A tick change every frame: the Lorenz page shown alone, its ρ slider
    /// previewed between 28 and 40, which rescales the butterfly plot's axes
    /// so its tick labels come and go each frame (a structural change, as
    /// the "x against time" plot's scrolling axis makes every second or
    /// two). `FRAMES=n` keeps going, for a sampling profiler.
    ///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin tick_change -- --ignored --nocapture
    #[test]
    #[ignore]
    fn tick_change_time() {
        use iron_document::{Interest, Store, Value, composition, narrative};
        let mut store = Store::load(&super::template_snapshot("demo").unwrap()).unwrap();
        let (lorenz, rho) = {
            let doc = store.tree();
            let lorenz = composition::compositions(doc).into_iter().find(|&c| narrative::name(doc, c) == "lorenz").unwrap();
            let rho = doc.descendants(lorenz).into_iter().find(|&n| narrative::name(doc, n) == "rho").unwrap();
            (lorenz, rho)
        };
        store.set_observe_all(false);
        store.set_motion(true);
        store.observe(Interest::Region { composition: lorenz, rect: [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0], zoom: 1.0 });
        for k in 0..30 {
            store.advance(k as f64 / 60.0);
        }
        let frames: usize = std::env::var("FRAMES").ok().and_then(|f| f.parse().ok()).unwrap_or(300);
        let (mut still, mut ticking) = (Vec::new(), Vec::new());
        store.begin_gesture(&[rho]);
        for k in 0..frames {
            let now = 1.0 + k as f64 / 60.0;
            let s = std::time::Instant::now();
            store.advance(now);
            still.push(s.elapsed().as_secs_f64() * 1e3);
        }
        for k in 0..frames {
            let now = 10.0 + k as f64 / 60.0;
            let s = std::time::Instant::now();
            store.preview(rho, "slider.value".parse().unwrap(), Value::Number(if k % 2 == 0 { 40.0 } else { 28.0 }));
            store.advance(now);
            ticking.push(s.elapsed().as_secs_f64() * 1e3);
        }
        let p50 = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        println!("lorenz, ρ still: frame p50 {:.3} ms; ρ alternating 28/40 (ticks change every frame): p50 {:.3} ms", p50(&mut still), p50(&mut ticking));
    }

    /// What grows with the hidden document: the demo with `k` extra copies
    /// of the gallery's pages, all hidden, and one small shown
    /// composition where the work happens. Each operation's cost should not
    /// depend on `k`. `SIZES=1,2,4` (extra copies) and `FRAMES`.
    ///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin document_scaling -- --ignored --nocapture
    #[test]
    #[ignore]
    fn document_scaling_time() {
        use iron_document::{Actor, Interest, Op, Slot, Store, TransactionInput, Value};
        let sizes: Vec<usize> = std::env::var("SIZES").ok().map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or(vec![0, 1, 3]);
        let frames: usize = std::env::var("FRAMES").ok().and_then(|f| f.parse().ok()).unwrap_or(200);
        let tx = |label: &str, ops: Vec<Op>| TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false };
        for extra in sizes {
            let mut store = Store::load(&super::template_snapshot("demo").unwrap()).unwrap();
            // Another copy of the gallery's nine pages, as new pages.
            let whole = std::env::var_os("WHOLE").is_some();
            for _ in 0..extra {
                if whole {
                    // Every composition of the demo again (the scaling test's twins).
                    for c in iron_document::composition::compositions(store.tree()).into_iter().filter(|c| !c.is_session()) {
                        crate::document_bridge::scaling::twin(&mut store, c);
                    }
                    continue;
                }
                for src in super::GALLERY {
                    let model = {
                        let doc = store.tree();
                        doc.nodes_of_type(iron_document::TypeId::lookup("model").unwrap()).find(|&t| doc.is_live(t)).unwrap()
                    };
                    let (more, _) = iron_document::edit::transaction(&store, &src.replace("#MODEL", &model.to_string()), "gallery", Actor::System).unwrap();
                    store.apply(more).unwrap();
                }
            }
            let plan = iron_document::edit::plan(
                &store,
                r#"<edit><composition id="$c" name="perf" dims="2d"><let id="$n" name="n" value="3"/><rect id="$r" name="r" x="100" y="100" w="150" h="100"/><group id="$g" name="g" repeat.count="{= $n.let.value}"><rect name="cell" x="{= $g.repeat.index * 20}" y="300" w="10" h="10"/></group></composition></edit>"#,
                None,
            )
            .unwrap_or_else(|f| panic!("{}", f.message()));
            store.apply(tx("perf", plan.ops)).unwrap();
            let (c, n, r) = (plan.aliases["$c"], plan.aliases["$n"], plan.aliases["$r"]);
            store.clear_history();
            store.set_observe_all(false);
            store.set_motion(true);
            store.observe(Interest::Region { composition: c, rect: [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0], zoom: 1.0 });
            let mut now = 0.0;
            let mut tick = || {
                now += 1.0 / 60.0;
                now
            };
            for _ in 0..30 {
                let t = tick();
                store.advance(t);
            }
            let p50 = |mut v: Vec<f64>| {
                v.sort_by(f64::total_cmp);
                v[v.len() / 2]
            };
            // `ONLY=<operation>` times just that one, for a sampling profiler.
            let only = std::env::var("ONLY").ok();
            let time = |store: &mut Store, name: &str, f: &mut dyn FnMut(&mut Store, usize)| {
                if only.as_deref().is_some_and(|o| o != name) {
                    return 0.0;
                }
                let mut v = Vec::new();
                for k in 0..frames {
                    let s = std::time::Instant::now();
                    f(store, k);
                    v.push(s.elapsed().as_secs_f64() * 1e3);
                }
                p50(v)
            };
            let x: iron_document::LeafPath = "transform2d.x".parse().unwrap();
            let let_value: iron_document::LeafPath = "let.value".parse().unwrap();
            let idle = time(&mut store, "idle", &mut |s, _| { let t = tick(); s.advance(t); });
            s_begin(&mut store, r);
            let drag = time(&mut store, "drag", &mut |s, k| { s.preview(r, x, Value::Number(100.0 + k as f64)); let t = tick(); s.advance(t); });
            let structural = time(&mut store, "structural", &mut |s, k| { s.preview(n, let_value, Value::Number(if k % 2 == 0 { 4.0 } else { 3.0 })); let t = tick(); s.advance(t); });
            store.cancel_gesture();
            let edit = time(&mut store, "edit", &mut |s, k| { s.apply(tx("x", vec![Op::Set { id: r, path: x, slot: Slot::Const(Value::Number(200.0 + k as f64)) }])).unwrap(); let t = tick(); s.advance(t); });
            let structural_edit = time(&mut store, "structural_edit", &mut |s, k| { s.apply(tx("n", vec![Op::Set { id: n, path: let_value, slot: Slot::Const(Value::Number(if k % 2 == 0 { 4.0 } else { 3.0 })) }])).unwrap(); let t = tick(); s.advance(t); });
            // What still copies or scans the document per event (`EN-10`'s
            // accepted rows): an agent's edit plan, a placement, a theme switch.
            let edit_plan = time(&mut store, "edit plan", &mut |s, k| {
                let xml = format!(r#"<edit><set id="{r}" x="{}"/></edit>"#, 300 + k % 2);
                iron_document::edit::plan(s, &xml, None).unwrap_or_else(|f| panic!("{}", f.message()));
            });
            let theme = time(&mut store, "theme", &mut |s, k| { s.set_theme(k % 2 == 0); let t = tick(); s.advance(t); });
            crate::document_bridge::clock::set(&mut store, &[("loop_in", Value::Number(0.0)), ("loop_out", Value::Number(4.0)), ("playing", Value::Bool(true))]).unwrap();
            let playing = time(&mut store, "playing", &mut |s, _| { let t = tick(); s.advance(t); });
            println!(
                "+{extra} copies, {} live nodes: idle {idle:.3}  drag {drag:.3}  structural preview {structural:.3}  constant edit {edit:.3}  structural edit {structural_edit:.3}  playing {playing:.3}  edit plan {edit_plan:.3}  theme {theme:.3} ms (p50)",
                store.tree().live_nodes().count()
            );
        }
        fn s_begin(store: &mut iron_document::Store, r: iron_document::NodeId) {
            store.begin_gesture(&[r]);
        }
    }

    /// Baseline (reactive-engine handoff §4.1, task 1): loading the demo
    /// document, the demo scene and the showcase as a first visit gets.
    /// Ignored; run with
    ///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin load_demo -- --ignored --nocapture
    #[test]
    #[ignore]
    fn load_demo_time() {
        let text = super::template_snapshot("demo").unwrap();
        let mut times = Vec::new();
        let mut nodes = 0;
        for _ in 0..9 {
            let t = std::time::Instant::now();
            let store = iron_document::Store::load(&text).unwrap();
            times.push(t.elapsed().as_secs_f64() * 1e3);
            nodes = store.tree().live_nodes().count();
        }
        times.sort_by(f64::total_cmp);
        println!("load the demo document: p50 {:.2} ms, min {:.2} ms ({} bytes, {nodes} live nodes)", times[4], times[0], text.len());
    }

    /// The store's share of a playing frame: the demo document stepped at
    /// 60 Hz through the playheads (`Store::set_playhead`, what `clock::advance`
    /// calls), optionally with the Fourier page's `t` animated
    /// (`FOURIER_CLIP=1`). Ignored; run with
    ///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin playback_time -- --ignored --nocapture
    /// (`SECONDS=n` keeps stepping, for a sampling profiler).
    #[test]
    #[ignore]
    fn playback_time() {
        let text = super::template_snapshot("demo").unwrap();
        let mut store = iron_document::Store::load(&text).unwrap();
        if std::env::var_os("FOURIER_CLIP").is_some() {
            let v = store.view(&iron_document::ViewQuery { connections: Vec::new(), relation: iron_document::ViewRelation::Tree, scope: None, fidelity: iron_document::Fidelity::Full, depth: None, expand: vec![], omit_defaults: false }).unwrap();
            let find = |hay: &str, pat: &str| -> String {
                let at = hay.find(pat).unwrap_or_else(|| panic!("no {pat}"));
                let open = hay[..at].rfind('<').unwrap();
                let id = &hay[open..at];
                id[id.find("id=\"").unwrap() + 4..].split('"').next().unwrap().to_owned()
            };
            let fourier = &v[v.find("name=\"fourier\"").unwrap()..];
            let fc = v[..v.find("name=\"fourier\"").unwrap()].rfind("id=\"").map(|i| v[i + 4..].split('"').next().unwrap().to_owned()).unwrap();
            let sl = find(fourier, "name=\"t slider\"");
            let edit = format!("<edit><clip in=\"{fc}\" id=\"$fc\" name=\"fourier t\" start=\"0\" prop=\"slider.value\"><key t=\"0\" value=\"0\" easing=\"linear\"/><key t=\"2\" value=\"2\" easing=\"linear\"/></clip><link from=\"$fc\" to=\"{sl}\" rel=\"animates\"/></edit>");
            let (tx, _) = iron_document::edit::transaction(&store, &edit, "probe", iron_document::Actor::System).unwrap();
            store.apply(tx).unwrap();
        }
        if std::env::var_os("NO_WAVEPACKET").is_some() {
            let v = store.view(&iron_document::ViewQuery { connections: Vec::new(), relation: iron_document::ViewRelation::Tree, scope: None, fidelity: iron_document::Fidelity::Full, depth: None, expand: vec![], omit_defaults: false }).unwrap();
            let at = v.find("name=\"play t\"").expect("the wave packet's clip");
            let open = v[..at].rfind('<').unwrap();
            let id = v[open..at][v[open..at].find("id=\"").unwrap() + 4..].split('"').next().unwrap().to_owned();
            let (tx, _) = iron_document::edit::transaction(&store, &format!("<edit><delete id=\"{id}\"/></edit>"), "probe", iron_document::Actor::System).unwrap();
            store.apply(tx).unwrap();
        }
        let seconds: f64 = std::env::var("SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(4.0);
        // Every page with clips, its playhead moved together.
        let pages: Vec<iron_document::NodeId> = iron_document::composition::compositions(store.tree()).into_iter().filter(|&c| !store.clips_on(c).is_empty()).collect();
        let set = |store: &mut iron_document::Store, t: f64| {
            for &p in &pages {
                store.set_playhead(p, t);
            }
        };
        let mut times = Vec::new();
        let (start, mut t) = (std::time::Instant::now(), 0.0);
        while start.elapsed().as_secs_f64() < seconds {
            t = (t + 1.0 / 60.0) % 2.0;
            let s = std::time::Instant::now();
            set(&mut store, t);
            let _ = store.take_changes();
            times.push(s.elapsed().as_secs_f64() * 1e3);
        }
        // What one more step re-evaluates and changes, by composition.
        let before = store.reactive().evaluations;
        t = (t + 1.0 / 60.0) % 2.0;
        set(&mut store, t);
        let evaluated = store.reactive().evaluations - before;
        let mut by: std::collections::BTreeMap<String, usize> = Default::default();
        for l in store.take_changes().values {
            let doc = store.tree();
            let comp = iron_document::composition::composition_of(doc, l.node)
                .and_then(|c| doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str().map(str::to_owned)))
                .unwrap_or_else(|| "(none)".into());
            *by.entry(comp).or_default() += 1;
        }
        println!("one step: {evaluated} bindings evaluated; values changed by composition: {by:?}");
        let quarter = times.len() / 4;
        let q50 = |v: &[f64]| { let mut v = v.to_vec(); v.sort_by(f64::total_cmp); v[v.len() / 2] };
        println!("p50 by quarter of the run: {:?}", (0..4).map(|i| format!("{:.3}", q50(&times[i * quarter..(i + 1) * quarter]))).collect::<Vec<_>>());
        times.sort_by(f64::total_cmp);
        let p = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        println!(
            "set_playhead step ({} steps, {} live nodes): p50 {:.3} ms, p95 {:.3} ms, mean {:.3} ms, max {:.1} ms, {} over 5 ms",
            times.len(),
            store.tree().live_nodes().count(),
            p(0.5),
            p(0.95),
            mean,
            times[times.len() - 1],
            times.iter().filter(|&&t| t > 5.0).count()
        );
    }
}
