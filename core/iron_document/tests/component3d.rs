//! TD-1. Author, expand, manipulate and persist in the same document as 2D.
use iron_document::*;
use std::collections::BTreeMap;

fn go(s: &mut Store, ops: Vec<Op>) {
    s.apply(TransactionInput {
        label: "3D".into(),
        actor: Actor::Human,
        ts: 0,
        idempotency_key: None,
        ops,
        exact: false,
    })
    .unwrap();
}
fn edit(s: &mut Store, xml: &str) -> BTreeMap<String, NodeId> {
    let p = edit::plan(s, &format!("<edit>{xml}</edit>"), None)
        .unwrap_or_else(|e| panic!("{}", e.message()));
    go(s, p.ops);
    p.aliases
}
fn at(s: &Store, n: NodeId, p: [f64; 3]) {
    let q = s.world_affine3(n).translation();
    assert!(
        s.tree().is_live(n) && p.iter().zip(q).all(|(x, y)| (x - y).abs() < 1e-9),
        "{n} {q:?} != {p:?}"
    );
}
fn copy(u: NodeId, n: NodeId) -> NodeId {
    NodeId::expanded(u, n).unwrap()
}
fn drag(s: &mut Store, n: NodeId, path: &str, value: Value) {
    s.begin_gesture(&[n]);
    s.preview_target(n, path.parse().unwrap(), value).unwrap();
    s.commit_gesture("drag", Actor::Human, 0).unwrap().unwrap();
}

const PAIR: &str = r##"
    <composition id="$flat" name="flat"/>
    <composition id="$room" name="room" dims="3d"/>
    <model name="model"/>
    <library id="$lib" name="parts"><definition id="$d" name="joint">
      <port_spec id="$dist" name="dist" kind="value" dir="in" signal="4" datatype="number"/>
      <port_spec id="$paint" name="paint" kind="value" dir="in" signal="#ff0000" datatype="color"/>
      <template><rect id="$r" x="{= $dist}"/></template>
      <template dims="3d" id="$t">
        <group y="1"><mesh id="$m" name="body" asset="cube" z="2" color="{= $paint}"/></group>
        <mesh id="$b" asset="cube" x="{= $dist}" color="#006699"/>
        <group id="$slot" slot.name="tip" z="5"/>
      </template>
    </definition></library>
    <place def="$d" in="$room" position="10,0,0" name="left" id="$a"/>
    <place entity="$a" in="$flat" id="$f"/>
    <place def="$d" in="$room" position="20,0,0" name="right" id="$c"/>
    <mesh in="$a" id="$tip" asset="cube" z="1" slot.name="tip"/>
"##;

#[test]
fn both_pictures_one_edit_inputs_overrides_slots_and_detach() {
    let mut s = Store::new();
    let ids = edit(&mut s, PAIR);
    assert_eq!(s.history().past().len(), 1);
    let (a, c, f) = (ids["$a"], ids["$c"], ids["$f"]);
    let entity = expand::use_entity(s.tree(), a).unwrap();
    assert_eq!(expand::use_entity(s.tree(), f), Some(entity));
    let (m, b, r, tip) = (ids["$m"], ids["$b"], ids["$r"], ids["$tip"]);
    assert!(!s.tree().is_live(copy(f, m)) && !s.tree().is_live(copy(a, r)));
    at(&s, copy(a, m), [10., 1., 2.]);
    at(&s, copy(c, m), [20., 1., 2.]);
    assert_eq!(s.tree().parent_of(tip), Some(copy(a, ids["$slot"])));
    at(&s, tip, [10., 0., 6.]);
    drag(&mut s, copy(a, b), "transform3d.x", Value::Number(6.));
    at(&s, copy(a, b), [16., 0., 0.]);
    at(&s, copy(c, b), [24., 0., 0.]);
    assert_eq!(
        s.resolved(copy(f, r), "transform2d.x".parse().unwrap()),
        Some(Value::Number(6.))
    );
    let green = Value::Color([0., 1., 0., 1.]);
    drag(&mut s, copy(a, m), "fill.color", green.clone());
    assert_eq!(
        s.resolved(entity, "args.paint".parse().unwrap()),
        Some(green)
    );
    edit(
        &mut s,
        &format!(
            r##"<set id="{}" z="9"/><set id="{}" color="#ffffff"/>"##,
            copy(a, m),
            copy(a, b)
        ),
    );
    at(&s, copy(a, m), [10., 1., 9.]);
    at(&s, copy(c, m), [20., 1., 2.]);
    let color = |id| s.resolved(id, "fill.color".parse().unwrap());
    assert_ne!(color(copy(a, m)), color(copy(c, m)));
    assert_ne!(color(copy(a, b)), color(copy(c, b)));
    edit(&mut s, &format!(r#"<set id="{m}" x="3"/>"#));
    at(&s, copy(a, m), [13., 1., 9.]);
    at(&s, copy(c, m), [23., 1., 2.]);
    let saved = s.save();
    let mut s = Store::load(&saved).unwrap();
    assert_eq!(saved, s.save());
    assert!(
        Store::load(&saved.replacen("\"schema\": 30", "\"schema\": 29", 1))
            .err()
            .unwrap()
            .to_string()
            .contains("schema 29 is not supported (this build reads only 30)")
    );
    let ops = definition::detach_ops(s.tree(), entity).unwrap();
    go(&mut s, ops);
    assert!(!s.tree().is_live(copy(a, m)));
    at(&s, tip, [10., 0., 6.]);
    assert!(!s.tree().parent_of(tip).unwrap().is_expanded());
    s.undo(0).unwrap().unwrap();
    at(&s, copy(a, m), [13., 1., 9.]);
    at(&s, tip, [10., 0., 6.]);
}

#[test]
fn nested_xyz_and_drag_in_a_turned_frame() {
    let mut s = Store::new();
    let ids = edit(&mut s, PAIR);
    let d = ids["$d"];
    let more = edit(
        &mut s,
        &format!(
            r##"
      <definition id="$frame" in="{}" name="frame">
        <entity id="$inner" instance.def="{d}" instance.mode="linked" args.dist="1" args.paint="#0000ff"/>
        <template dims="3d"><use id="$u" ry="1.5707963267948966" z="3"/></template>
      </definition>
      <link from="$u" to="$inner" rel="figures"/>
      <place def="$frame" in="room" position="100,0,0" rotation="1.5707963267948966,0,0" id="$outer"/>
      <group in="room" rz="1.5707963267948966"><mesh id="$z" x="1"/></group>
      <place def="{d}" in="room" name="mirror" scale="-2,1,3" id="$mirror"/>
    "##,
            ids["$lib"]
        ),
    );
    at(&s, more["$z"], [0., 1., 0.]);
    at(&s, copy(more["$mirror"], ids["$b"]), [-8., 0., 0.]);
    let part = NodeId::from_path(&[more["$outer"], more["$u"], ids["$b"]]).unwrap();
    at(&s, part, [100., -2., 0.]);
    drag(&mut s, part, "transform3d.x", Value::Number(6.));
    at(&s, part, [100., 3., 0.]);
    at(&s, copy(ids["$a"], ids["$b"]), [14., 0., 0.]);
    s.undo(0).unwrap().unwrap();
    at(&s, part, [100., -2., 0.]);
}

#[test]
fn make_and_undo_preserve_the_world_pose() {
    let mut s = Store::new();
    let ids = edit(
        &mut s,
        r#"<composition name="room" dims="3d"><group x="10" ry="0.5"><mesh id="$a" x="4" z="6"/><mesh id="$b" y="2" sx="-1"/></group></composition>"#,
    );
    let roots = [ids["$a"], ids["$b"]];
    let poses = roots.map(|n| s.world_affine3(n));
    let (made, tx) = s.make_component(&roots, "pair", Actor::Human).unwrap();
    s.apply(tx).unwrap();
    for (key, x) in [("x", 2.), ("y", 1.), ("z", 3.)] {
        assert_eq!(
            s.resolved(made.picture, format!("transform3d.{key}").parse().unwrap()),
            Some(Value::Number(x))
        );
    }
    for (n, pose) in roots.into_iter().zip(&poses) {
        assert!(pose.max_diff(&s.world_affine3(copy(made.picture, n))) < 1e-9);
    }
    s.undo(0).unwrap().unwrap();
    for (n, pose) in roots.into_iter().zip(&poses) {
        assert!(pose.max_diff(&s.world_affine3(n)) < 1e-9);
    }
}

#[test]
fn placement_space_cannot_be_bypassed_by_moving_a_group() {
    let mut s = Store::new();
    let ids = edit(
        &mut s,
        r#"<composition id="$a" name="flat"/><composition id="$b" name="room" dims="3d"><group id="$g"><mesh/></group></composition>"#,
    );
    for xml in [
        r#"<mesh in="flat"/>"#,
        r#"<rect in="room"/>"#,
        r#"<group in="room" transform2d.x="1"/>"#,
        r#"<camera in="flat"/>"#,
        r#"<line3 in="flat"/>"#,
    ] {
        assert!(
            edit::plan(&s, &format!("<edit>{xml}</edit>"), None).is_err(),
            "{xml}"
        );
    }
    let before = s.save();
    for op in [
        Op::Reparent {
            id: ids["$g"],
            parent: Some(ids["$a"]),
            order: OrderKey::first(),
        },
        Op::Set {
            id: ids["$b"],
            path: "composition.dims".parse().unwrap(),
            slot: Slot::Const(Value::Enum("2d".into())),
        },
    ] {
        assert!(
            s.apply(TransactionInput {
                label: "invalid".into(),
                actor: Actor::Human,
                ts: 0,
                idempotency_key: None,
                ops: vec![op],
                exact: false
            })
            .is_err()
        );
        assert_eq!(before, s.save());
    }
}

#[test]
fn published_axes_notify_readers_and_leave_overrides_alone() {
    let mut s = Store::new();
    let ids = edit(
        &mut s,
        r#"<composition name="room" dims="3d">
        <let id="$n" value="1"/>
        <group id="$rows" repeat.each="{= list(record(a: $n, b: $n * 2))}">
          <mesh id="$m" x="{= $rows.repeat.item.a}" y="{= $rows.repeat.item.b}" z="{= $m.transform3d.x + $m.transform3d.y}"/>
        </group></composition>"#,
    );
    let m = s
        .tree()
        .descendants(ids["$rows"])
        .into_iter()
        .find(|&n| n.is_expanded() && s.tree().has(n, FacetKind::Mesh))
        .unwrap();
    at(&s, m, [1., 2., 3.]);
    edit(&mut s, &format!(r#"<set id="{}" value="3"/>"#, ids["$n"]));
    at(&s, m, [3., 6., 9.]);
    go(
        &mut s,
        vec![Op::Set {
            id: m,
            path: "transform3d.sx".parse().unwrap(),
            slot: Slot::Const(Value::Number(10.)),
        }],
    );
    edit(&mut s, &format!(r#"<set id="{}" value="4"/>"#, ids["$n"]));
    at(&s, m, [4., 8., 12.]);
    assert_eq!(
        s.resolved(m, "transform3d.sx".parse().unwrap()),
        Some(Value::Number(10.))
    );
    assert!(s.reactive().errors.is_empty());
}

#[test]
fn show_on_page_and_turn_a_single_pose_about_all_three_axes() {
    let mut s = Store::new();
    let ids = edit(&mut s, PAIR);
    let entity = expand::use_entity(s.tree(), ids["$f"]).unwrap();
    let (ops, picture) = compose::picture_ops(s.tree(), entity, ids["$room"], [1., 2.]).unwrap();
    go(&mut s, ops);
    at(&s, copy(picture, ids["$m"]), [1., 3., 2.]);
    let q = std::f64::consts::FRAC_PI_2;
    edit(
        &mut s,
        &format!(r#"<set id="{picture}" rx="{q}" ry="{q}" rz="{q}"/>"#),
    );
    // (0,1,2) -> (-1,0,2) -> (2,0,1) -> (2,-1,0) before translation.
    at(&s, copy(picture, ids["$m"]), [3., 1., 0.]);
    let mut invalid: serde_json::Value = serde_json::from_str(&s.save()).unwrap();
    invalid["facets"]["composition"][ids["$room"].to_string()]["dims"]["enum"] = "2d".into();
    assert!(Store::load(&invalid.to_string()).is_err());
}

#[test]
fn parts_fixture_has_two_racks_each_with_a_nested_pin() {
    let s = Store::load(include_str!("../../../tests/fixtures/parts3d.json")).unwrap();
    let doc = s.tree();
    let page = composition::compositions(doc)
        .into_iter()
        .find(|&p| composition::dims(doc, p) == Some(composition::Dims::Three))
        .unwrap();
    let children = doc.children(page);
    assert_eq!(
        children
            .iter()
            .filter(|&&n| doc.has(n, FacetKind::Mesh))
            .count(),
        1024 + 2
    );
    let racks: Vec<_> = children
        .iter()
        .copied()
        .filter(|&n| doc.has(n, FacetKind::Use))
        .collect();
    assert_eq!(racks.len(), 2);
    for rack in racks {
        let meshes: Vec<_> = doc
            .descendants(rack)
            .into_iter()
            .filter(|&n| doc.has(n, FacetKind::Mesh))
            .collect();
        assert_eq!(meshes.len(), 128);
        assert_eq!(meshes.iter().filter(|n| n.path().len() == 3).count(), 1);
    }
}

#[test]
fn lights_in_components_share_the_page_limits_in_document_order() {
    let mut s = Store::new();
    let ids = edit(&mut s, &PAIR.replace("<group y=\"1\">", "<group y=\"1\"><light id=\"$lamp\" name=\"lamp\" shadow=\"true\"/>"));
    let room = ids["$room"];
    let first = copy(ids["$a"], ids["$lamp"]);
    let second = copy(ids["$c"], ids["$lamp"]);
    at(&s, first, [10., 1., 0.]);
    let extra = (3..=9).map(|i| format!(r#"<light id="$l{i}" in="{room}" name="lamp{i}" kind="point"/>"#)).collect::<String>();
    let ninth = edit(&mut s, &extra)["$l9"];
    let lights = |s: &Store| composition::lights(s, room, |_,_| {}).unwrap();
    let problems = |s: &Store| s.problems().into_iter().filter(|p| p.kind == "light").collect::<Vec<_>>();
    assert_eq!(lights(&s).len(), 8);
    assert_eq!(lights(&s)[..2], [(first,true), (second,false)]);
    let ps = problems(&s);
    assert_eq!(ps.len(), 2);
    assert!(ps[0].node == second && ps[0].message.contains("shadow"));
    assert!(ps[1].node == ninth && ps[1].message.contains("lamp9"));
    edit(&mut s, &format!(r#"<set id="{first}" visible="false"/>"#));
    assert_eq!(lights(&s)[0], (second, true));
    assert_eq!(lights(&s)[7], (ninth, false));
    assert!(problems(&s).is_empty());
    assert_eq!(lights(&Store::load(&s.save()).unwrap()), lights(&s));
}

#[test]
fn hidden_lamps_suppress_defaults_but_uninstantiated_templates_do_not() {
    let mut s = Store::new();
    let ids = edit(&mut s, r#"
        <composition id="$room" name="room" dims="3d">
          <group id="$switch" when="false"><light visible="false"/></group>
          <group id="$row" repeat.count="0"><light visible="false"/></group>
        </composition>"#);
    let lights = |s: &Store| composition::lights(s, ids["$room"], |_, _| {});
    assert_eq!(lights(&s), None);
    for (name, field, on, off) in [
        ("$switch", "when.is", "true", "false"),
        ("$row", "repeat.count", "2", "0"),
    ] {
        let id = ids[name];
        edit(&mut s, &format!(r#"<set id="{id}" {field}="{on}"/>"#));
        assert_eq!(lights(&s), Some(vec![]));
        edit(&mut s, &format!(r#"<set id="{id}" {field}="{off}"/>"#));
        assert_eq!(lights(&s), None);
    }
}
