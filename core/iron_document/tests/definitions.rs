//! Definitions as data (roadmap stage B, ECM §4; component-model.md §4): a
//! library definition with two `in` ports and a template, instantiated into
//! an entity, its ports and a figure whose bindings read the ports; an
//! argument bound to a slider; validation against the definition.

use iron_document::facet::{Template, Fill, Name, Port, Size, Slider, Transform2d};
use iron_document::definition::{self, Placement};
use iron_document::*;

fn ty(name: &str) -> TypeId {
    TypeId::lookup(name).unwrap()
}

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops, exact: false }
}

fn num(n: f64) -> Slot {
    Slot::Const(Value::Number(n))
}

fn named(text: &str) -> Name {
    let mut n = Name::default();
    n.text = Slot::Const(Value::Str(text.into()));
    n
}

fn path(s: &str) -> LeafPath {
    s.parse().unwrap()
}

/// An `in` port_spec's facet with its default.
fn input(default: Value) -> Port {
    let mut p = Port::default();
    p.kind = Slot::Const(Value::Str("value".into()));
    p.dir = Slot::Const(Value::Enum("in".into()));
    p.signal = Slot::Const(default);
    p
}

/// The entity's port named `name`.
fn port_named(store: &Store, entity: NodeId, name: &str) -> NodeId {
    let doc = store.tree();
    doc.children(entity).iter().copied().find(|&c| doc.get::<Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(name)).unwrap()
}

fn resolved(store: &Store, id: NodeId, p: &str) -> Value {
    store.resolved(id, path(p)).unwrap_or_else(|| panic!("{id}.{p} unresolved"))
}

struct Lib {
    store: Store,
    scene: NodeId,
    slider: NodeId,
    def: NodeId,
    level: NodeId,
    power: NodeId,
}

/// scene { slider }, library { definition "bar" { in port level (0.4), in
/// port power (1 mW), template "free" { rect "bar" with y and h bound to
/// level's port } } }.
fn library() -> Lib {
    let mut store = Store::new();
    let ids = store.authored().next_ids(9);
    let (page, scene, slider, library, def, level, power, template, bar) = (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6], ids[7], ids[8]);
    let mut sl = Slider::default();
    sl.value = num(0.4);
    let level_spec = input(Value::Number(0.4));
    let power_spec = input(Value::parse_quantity("1 mW").unwrap());
    let mut t = Transform2d::default();
    t.x = num(780.0);
    t.y = Slot::bound(Expr::parse(&format!("640 - {level}.port.signal * 300")).unwrap());
    let mut s = Size::default();
    s.w = num(60.0);
    s.h = Slot::bound(Expr::parse(&format!("{level}.port.signal * 300")).unwrap());
    let k0 = OrderKey::first();
    let k1 = OrderKey::after(&k0);
    let k2 = OrderKey::after(&k1);
    store
        .apply(tx(
            "library",
            vec![
                crate::page::page_op(page, k0.clone()),
                Op::Create { id: scene, ty: ty("group"), parent: Some(page), order: k0.clone(), facets: vec![named("scene").wrap()] },
                Op::Create { id: slider, ty: ty("slider"), parent: Some(scene), order: k0.clone(), facets: vec![Transform2d::default().wrap(), sl.wrap(), named("level").wrap()] },
                Op::Create { id: library, ty: ty("library"), parent: None, order: k1.clone(), facets: vec![] },
                Op::Create { id: def, ty: ty("definition"), parent: Some(library), order: k0.clone(), facets: vec![named("bar").wrap()] },
                Op::Create { id: level, ty: ty("port_spec"), parent: Some(def), order: k0.clone(), facets: vec![level_spec.wrap(), named("level").wrap()] },
                Op::Create { id: power, ty: ty("port_spec"), parent: Some(def), order: k1.clone(), facets: vec![power_spec.wrap(), named("power").wrap()] },
                Op::Create { id: template, ty: ty("template"), parent: Some(def), order: k2, facets: vec![Template::default().wrap()] },
                Op::Create { id: bar, ty: ty("rect"), parent: Some(template), order: k0, facets: vec![t.wrap(), s.wrap(), Fill::default().wrap(), named("bar").wrap()] },
            ],
        ))
        .unwrap();
    Lib { store, scene, slider, def, level, power }
}

fn place(scene: NodeId) -> Placement {
    Placement { entity_parent: Some(scene), entity_after: Some(OrderKey::first()), figure_parent: Some(scene), figure_after: Some(OrderKey::after(&OrderKey::first())) }
}

#[test]
fn a_definition_instantiates_into_an_entity_and_a_figure() {
    let Lib { mut store, scene, def, level, .. } = library();
    let _ = level;
    let specs = definition::inputs_of(store.tree(), def).unwrap();
    assert_eq!(specs.iter().map(|s| s.name).collect::<Vec<_>>(), vec!["level", "power"]);
    assert_eq!(specs[0].kind, ValueKind::Number);
    assert_eq!(specs[1].kind, ValueKind::Quantity);
    // The template itself evaluates with the defaults.
    let template_rect = store.tree().children(definition::template_of(store.tree(), def, "free", iron_document::composition::Dims::Two).unwrap())[0];
    assert_eq!(resolved(&store, template_rect, "size.h"), Value::Number(120.0));

    let (entity, ops) = definition::instantiate(store.tree(), def, "free", "bar", &place(scene)).unwrap();
    store.apply(tx("instantiate bar", ops)).unwrap();
    store.authored().check_invariants().unwrap();
    let e = store.tree().live(entity).unwrap();
    assert_eq!((e.ty.name(), e.parent), ("entity", Some(scene)));
    assert_eq!(resolved(&store, entity, "args.level"), Value::Number(0.4));
    assert_eq!(resolved(&store, entity, "args.power"), Value::parse_quantity("1 mW").unwrap());
    // The instance is linked (component-model.md §5): its ports and its
    // picture are expanded from the definition, with ids naming the
    // instance and the definition node they copy.
    let level_port = NodeId::expanded(entity, level).unwrap();
    assert_eq!(port_named(&store, entity, "level"), level_port);
    let signal = store.tree().leaf(level_port, path("port.signal")).unwrap().expr().unwrap().to_string();
    assert_eq!(signal, format!("{entity}.args.level"));
    assert_eq!(resolved(&store, level_port, "port.signal"), Value::Number(0.4));
    // The picture is a `use` under the scene, figuring the entity; its
    // child is the template's rect, expanded, its bindings reading the
    // entity's port.
    let u = store.tree().children(scene).iter().copied().find(|&c| store.tree().live(c).unwrap().ty.name() == "use").unwrap();
    let copy = NodeId::expanded(u, template_rect).unwrap();
    assert_eq!(*store.tree().children(u), [copy]);
    assert_eq!(copy.to_string(), format!("{u}/{}", &template_rect.to_string()[1..]));
    let h = store.tree().leaf(copy, path("size.h")).unwrap().expr().unwrap().to_string();
    assert_eq!(h, format!("{level_port}.port.signal * 300"));
    assert_eq!(resolved(&store, copy, "size.h"), Value::Number(120.0));
    assert_eq!(resolved(&store, copy, "transform2d.y"), Value::Number(520.0));
    let rels: Vec<_> = store.tree().relations_to(entity).collect();
    assert_eq!(rels.len(), 1);
    assert_eq!((rels[0].from, rels[0].rel), (u, RelKind::Figures));
    // The model view shows one element for the entity, with its port; the
    // tree view shows the `use` without its derived insides unless asked.
    let tree = |expand: Vec<NodeId>| store.view(&ViewQuery { connections: Vec::new(), omit_defaults: false, expand, relation: Default::default(), scope: Some(scene), fidelity: Fidelity::Full, depth: None }).unwrap();
    assert!(!tree(vec![]).contains(&copy.to_string()), "{}", tree(vec![]));
    assert!(tree(vec![u]).contains(&format!(r#"<rect id="{copy}" derived="true""#)) || tree(vec![u]).contains(&format!(r#"id="{copy}""#)), "{}", tree(vec![u]));
    // Editing the definition reaches the instance in the same transaction.
    store.apply(tx("wider", vec![Op::Set { id: template_rect, path: path("size.w"), slot: num(80.0) }])).unwrap();
    assert_eq!(resolved(&store, copy, "size.w"), Value::Number(80.0));
    // Setting a constant on what the instance derives makes an override on
    // the instance (component-model.md §5.3, §7); it survives later edits to
    // the definition, and undo removes it.
    store.apply(tx("narrow", vec![Op::Set { id: copy, path: path("size.w"), slot: num(5.0) }])).unwrap();
    assert_eq!(resolved(&store, copy, "size.w"), Value::Number(5.0));
    let o = store.tree().children(u).iter().copied().find(|c| !c.is_expanded()).unwrap();
    assert_eq!(store.tree().live(o).unwrap().ty.name(), "override");
    store.apply(tx("wider still", vec![Op::Set { id: template_rect, path: path("size.w"), slot: num(90.0) }])).unwrap();
    assert_eq!(resolved(&store, copy, "size.w"), Value::Number(5.0));
    // A second edit to the same leaf updates that override.
    store.apply(tx("narrower", vec![Op::Set { id: copy, path: path("size.w"), slot: num(4.0) }])).unwrap();
    assert_eq!(store.tree().children(u).iter().filter(|c| !c.is_expanded()).count(), 1);
    assert_eq!(resolved(&store, copy, "size.w"), Value::Number(4.0));
    store.undo(1).unwrap().unwrap();
    store.undo(1).unwrap().unwrap();
    store.undo(1).unwrap().unwrap();
    assert_eq!(resolved(&store, copy, "size.w"), Value::Number(80.0));
    assert!(store.tree().live(o).is_none());
    // A bound leaf inverts onto what it reads: the picture's top is
    // `640 - level · 300`, so setting it sets the argument.
    store.apply(tx("raise", vec![Op::Set { id: copy, path: path("transform2d.y"), slot: num(490.0) }])).unwrap();
    assert_eq!(resolved(&store, entity, "args.level"), Value::Number(0.5));
    store.undo(1).unwrap().unwrap();
    // A binding may not reach inside an instance, in either direction.
    let errs = store.apply(tx("bind inside", vec![Op::Set { id: copy, path: path("size.w"), slot: Slot::bound(Expr::parse("#3.slider.value").unwrap()) }])).unwrap_err();
    assert!(errs[0].message.contains("cannot reach it"), "{}", errs[0].message);
    let reader = store.authored().next_id();
    let mut t = Transform2d::default();
    t.x = Slot::bound(Expr::parse(&format!("{copy}.size.w")).unwrap());
    let errs = store.apply(tx("read inside", vec![Op::Create { id: reader, ty: ty("rect"), parent: Some(scene), order: OrderKey::first(), facets: vec![t.clone().wrap(), Size::default().wrap()] }])).unwrap_err();
    assert_eq!(errs[0].kind, ErrorKind::OutOfScope, "{}", errs[0].message);
    // Reading its ports is how outside sees inside.
    t.x = Slot::bound(Expr::parse(&format!("{level_port}.port.signal * 100")).unwrap());
    store.apply(tx("read port", vec![Op::Create { id: reader, ty: ty("rect"), parent: Some(scene), order: OrderKey::first(), facets: vec![t.wrap(), Size::default().wrap()] }])).unwrap();
    assert_eq!(resolved(&store, reader, "transform2d.x"), Value::Number(40.0));
    store.undo(1).unwrap().unwrap();
    // The file holds the instance, not what it derives; loading derives it.
    let text = store.save();
    assert!(!text.contains(&format!("\"{copy}\"")) && !text.contains(&format!("\"{level_port}\"")), "{text}");
    let loaded = Store::load(&text).unwrap();
    assert_eq!(resolved(&loaded, copy, "size.w"), Value::Number(80.0));
    assert_eq!(resolved(&loaded, copy, "size.h"), Value::Number(120.0));
    assert_eq!(loaded.save(), text);
    // Undo removes the whole instance and what it derived; redo restores it.
    store.undo(1).unwrap().unwrap();
    store.undo(1).unwrap().unwrap();
    assert!(store.tree().live(entity).is_none() && store.tree().live(copy).is_none() && store.tree().live(level_port).is_none());
    store.redo(2).unwrap().unwrap();
    assert_eq!(resolved(&store, copy, "size.h"), Value::Number(120.0));
}

#[test]
fn an_entity_parameter_bound_to_a_slider_drives_the_figure() {
    let Lib { mut store, scene, slider, def, .. } = library();
    let (entity, ops) = definition::instantiate(store.tree(), def, "free", "bar", &place(scene)).unwrap();
    store.apply(tx("instantiate bar", ops)).unwrap();
    store
        .apply(tx("bind level", vec![Op::Set { id: entity, path: path("args.level"), slot: Slot::bound(Expr::parse(&format!("{slider}.slider.value")).unwrap()) }]))
        .unwrap();
    let u = store.tree().children(scene).iter().copied().find(|&c| store.tree().live(c).unwrap().ty.name() == "use").unwrap();
    let copy = store.tree().children(u)[0];
    store.take_changes();
    store.preview(slider, path("slider.value"), Value::Number(0.9));
    assert_eq!(resolved(&store, entity, "args.level"), Value::Number(0.9));
    assert_eq!(resolved(&store, copy, "size.h"), Value::Number(270.0));
    assert_eq!(resolved(&store, copy, "transform2d.y"), Value::Number(370.0));
    // Dragging the figure's y inverts through the port and the argument
    // onto the slider.
    assert!(matches!(store.handle(copy, path("transform2d.y")), Handle::Linear { source, .. } if source == Leaf { node: slider, path: path("slider.value") }));
    // The slider is bounded (0–1): dragging the figure far past its top
    // stops the slider at 1, and the figure with it.
    store.preview_target(copy, path("transform2d.y"), Value::Number(-5000.0)).unwrap();
    assert_eq!(resolved(&store, slider, "slider.value"), Value::Number(1.0));
    assert_eq!(resolved(&store, copy, "transform2d.y"), Value::Number(340.0));
    store.preview_target(copy, path("transform2d.y"), Value::Number(370.0)).unwrap();
    store.commit_gesture("set slider", Actor::Human, 1).unwrap().unwrap();
    // The view names the definition and shows the argument and its binding.
    let v = store.view(&ViewQuery { connections: Vec::new(), omit_defaults: false, expand: Vec::new(), relation: Default::default(), scope: Some(entity), fidelity: Fidelity::Full, depth: None }).unwrap();
    assert!(v.contains(&format!(r#"<entity id="{entity}" name="bar" def="{def}" mode="linked" level="0.9" level.bind="{slider}.slider.value" power="1 mW""#)), "{v}");
    assert!(v.contains(&format!(r#"<driven-by ref="{u}" rel="figures"/>"#)), "{v}");
    // Everything round-trips through the file.
    let text = store.save();
    assert!(text.contains(&format!(r#""schema": {}"#, iron_document::serial::SCHEMA)), "{text}");
    let loaded = Store::load(&text).unwrap();
    assert_eq!(loaded.save(), text);
    assert_eq!(resolved(&loaded, copy, "size.h"), Value::Number(270.0));
}

#[test]
fn entities_are_validated_against_their_definition() {
    let Lib { mut store, scene, slider, def, power, .. } = library();
    let (entity, ops) = definition::instantiate(store.tree(), def, "free", "bar", &place(scene)).unwrap();
    store.apply(tx("instantiate bar", ops)).unwrap();
    let bad = |store: &mut Store, label: &str, ops: Vec<Op>| -> String {
        let errs = store.apply(tx(label, ops)).unwrap_err();
        assert_eq!(errs[0].kind, ErrorKind::BadInstance, "{label}: {}", errs[0].message);
        errs[0].message.clone()
    };
    // Wrong kind for an argument.
    let m = bad(&mut store, "kind", vec![Op::Set { id: entity, path: path("args.level"), slot: Slot::Const(Value::Str("high".into())) }]);
    assert!(m.contains("expects number"), "{m}");
    // Wrong dimension for a quantity argument; the right one is fine.
    let m = bad(&mut store, "dim", vec![Op::Set { id: entity, path: path("args.power"), slot: Slot::Const(Value::parse_quantity("3 V").unwrap()) }]);
    assert!(m.contains("expects W"), "{m}");
    store.apply(tx("ok", vec![Op::Set { id: entity, path: path("args.power"), slot: Slot::Const(Value::parse_quantity("2 W").unwrap()) }])).unwrap();
    // An unknown argument is not a field at all (Set), and an args facet
    // with an extra or missing argument is rejected (Create).
    let errs = store.apply(tx("unknown", vec![Op::Set { id: entity, path: path("args.gain"), slot: num(1.0) }])).unwrap_err();
    assert_eq!(errs[0].kind, ErrorKind::TypeMismatch, "{}", errs[0].message);
    assert!(errs[0].message.contains("no argument"), "{}", errs[0].message);
    let id = store.authored().next_id();
    let mut inst = iron_document::facet::Instance::default();
    inst.def = Slot::Const(Value::Ref(def));
    let mut params = iron_document::facet::Args::default();
    params.insert("level", num(1.0));
    let m = bad(&mut store, "missing", vec![Op::Create { id, ty: ty("entity"), parent: Some(scene), order: OrderKey::first(), facets: vec![inst.clone().wrap(), params.clone().wrap()] }]);
    assert!(m.contains("missing argument \"power\""), "{m}");
    params.insert("power", Slot::Const(Value::parse_quantity("1 W").unwrap()));
    params.insert("gain", num(2.0));
    let m = bad(&mut store, "extra", vec![Op::Create { id, ty: ty("entity"), parent: Some(scene), order: OrderKey::first(), facets: vec![inst.clone().wrap(), params.clone().wrap()] }]);
    assert!(m.contains("declares no in port \"gain\""), "{m}");
    // The instance must name a definition.
    let m = bad(&mut store, "not a def", vec![Op::Set { id: entity, path: path("instance.def"), slot: Slot::Const(Value::Ref(slider)) }]);
    assert!(m.contains("not a definition"), "{m}");
    // No template for a notation; a definition with a bad spec.
    assert!(definition::instantiate(store.tree(), def, "schematic", "bar3", &place(scene)).unwrap_err().contains("no template"));
    // A definition reads only itself.
    let errs = store.apply(tx("reach out", vec![Op::Set { id: power, path: path("port.signal"), slot: Slot::bound(Expr::parse(&format!("{slider}.slider.value")).unwrap()) }])).unwrap_err();
    assert_eq!(errs[0].kind, ErrorKind::OutOfScope, "{}", errs[0].message);
    let level = store.tree().children(def)[0];
    store.apply(tx("break spec", vec![Op::Set { id: power, path: path("port.signal"), slot: Slot::bound(Expr::parse(&format!("{level}.port.signal * 1 W")).unwrap()) }])).unwrap();
    let e = definition::instantiate(store.tree(), def, "free", "bar2", &place(scene)).unwrap_err();
    assert!(e.contains("default must be a constant"), "{e}");
    store.authored().check_invariants().unwrap();
}

/// An override whose target leaves the definition is kept, applies nothing,
/// and is listed as stale (component-model.md §5.3); restoring the target
/// makes it apply again.
#[test]
fn an_override_outlives_its_target_as_a_stale_override() {
    let Lib { mut store, scene, def, .. } = library();
    let (_, ops) = definition::instantiate(store.tree(), def, "free", "bar", &place(scene)).unwrap();
    store.apply(tx("instantiate bar", ops)).unwrap();
    let u = store.tree().children(scene).iter().copied().find(|&c| store.tree().live(c).unwrap().ty.name() == "use").unwrap();
    let copy = store.tree().children(u)[0];
    let (_, template_rect) = copy.expanded_parts().unwrap();
    store.apply(tx("recolour", vec![Op::Set { id: copy, path: path("fill.color"), slot: Slot::Const(Value::Color([1.0, 0.0, 0.0, 1.0])) }])).unwrap();
    assert!(store.stale_overrides().is_empty());
    store.apply(tx("drop the bar", vec![Op::Delete { id: template_rect }])).unwrap();
    assert!(store.tree().live(copy).is_none());
    let stale = store.stale_overrides();
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert!(stale[0].1.contains(&format!("no {template_rect}")), "{stale:?}");
    store.undo(1).unwrap().unwrap();
    assert!(store.stale_overrides().is_empty());
    assert_eq!(resolved(&store, copy, "fill.color"), Value::Color([1.0, 0.0, 0.0, 1.0]));
}

/// A gesture that gives a part inside an instance a facet it lacks (a
/// rect's stroke, an ellipse's arc) commits as overrides of that facet's
/// fields, one undo step; undo takes it off again.
#[test]
fn adding_a_facet_inside_an_instance_is_an_undoable_override() {
    let Lib { mut store, scene, def, .. } = library();
    let (_, ops) = definition::instantiate(store.tree(), def, "free", "bar", &place(scene)).unwrap();
    store.apply(tx("instantiate bar", ops)).unwrap();
    let u = store.tree().children(scene).iter().copied().find(|&c| store.tree().live(c).unwrap().ty.name() == "use").unwrap();
    let copy = store.tree().children(u)[0];
    assert!(store.tree().facet(copy, FacetKind::Stroke).is_none());
    store.begin_gesture(&[copy]);
    store.preview(copy, path("stroke.width"), Value::Number(7.0));
    store.commit_gesture("outline", Actor::Human, 1).unwrap().unwrap();
    assert_eq!(resolved(&store, copy, "stroke.width"), Value::Number(7.0));
    assert!(store.tree().children(u).iter().any(|&c| store.tree().live(c).unwrap().ty.name() == "override"));
    store.undo(1).unwrap().unwrap();
    assert!(store.tree().facet(copy, FacetKind::Stroke).is_none());
    assert!(!store.tree().children(u).iter().any(|&c| store.tree().live(c).unwrap().ty.name() == "override"));
}

/// An in port created on a definition with a plain `create` (as the model
/// does) gives every existing instance the argument at its default, in the
/// same transaction; undo takes both back.
#[test]
fn creating_an_input_gives_existing_instances_the_argument() {
    let Lib { mut store, scene, def, .. } = library();
    let (entity, ops) = definition::instantiate(store.tree(), def, "free", "bar", &place(scene)).unwrap();
    store.apply(tx("instantiate bar", ops)).unwrap();
    let phase = store.authored().next_id();
    let last = store.tree().children(def).iter().map(|&c| store.tree().live(c).unwrap().order.clone()).max().unwrap();
    let create = Op::Create { id: phase, ty: ty("port_spec"), parent: Some(def), order: OrderKey::after(&last), facets: vec![input(Value::Number(2.0)).wrap(), named("phase").wrap()] };
    store.apply(tx("new input", vec![create])).unwrap();
    store.authored().check_invariants().unwrap();
    assert_eq!(resolved(&store, entity, "args.phase"), Value::Number(2.0));
    assert_eq!(resolved(&store, port_named(&store, entity, "phase"), "port.signal"), Value::Number(2.0));
    store.apply(tx("set phase", vec![Op::Set { id: entity, path: path("args.phase"), slot: num(1.5) }])).unwrap();
    assert_eq!(resolved(&store, entity, "args.phase"), Value::Number(1.5));
    store.undo(1).unwrap().unwrap();
    store.undo(1).unwrap().unwrap();
    assert!(store.tree().get::<iron_document::facet::Args>(entity).unwrap().slots.get("phase").is_none());
    assert!(store.tree().live(phase).is_none());
}

/// A document saved before that (an entity missing an argument its
/// definition declares): setting the argument catches the entity up rather
/// than being refused, and undo sets it back to the default.
#[test]
fn setting_a_missing_declared_argument_catches_the_entity_up() {
    let Lib { mut store, scene, def, .. } = library();
    let (entity, ops) = definition::instantiate(store.tree(), def, "free", "bar", &place(scene)).unwrap();
    store.apply(tx("instantiate bar", ops)).unwrap();
    // Drop `power` from the saved entity's args, as an older file has it.
    let text = iron_document::serial::save(store.authored());
    let power = r#","power":{"q":[0.001,"W"]}"#;
    assert!(text.contains(power), "{text}");
    let mut store = Store::load(&text.replace(power, "")).unwrap();
    assert!(store.tree().get::<iron_document::facet::Args>(entity).unwrap().slots.get("power").is_none());
    store.apply(tx("set power", vec![Op::Set { id: entity, path: path("args.power"), slot: Slot::Const(Value::parse_quantity("3 mW").unwrap()) }])).unwrap();
    assert_eq!(resolved(&store, entity, "args.power"), Value::parse_quantity("3 mW").unwrap());
    // An argument the definition does not declare is still refused.
    assert!(store.apply(tx("bogus", vec![Op::Set { id: entity, path: path("args.nope"), slot: num(1.0) }])).is_err());
    store.undo(1).unwrap().unwrap();
    assert_eq!(resolved(&store, entity, "args.power"), Value::parse_quantity("1 mW").unwrap());
}

/// What refers to a definition is indexed (`EN-18`, the reverse-reference
/// index): its instances and main are found without a pass over every
/// entity, and the index follows a retarget, a delete, a refused
/// transaction and undo.
#[test]
fn what_refers_to_a_definition_is_indexed() {
    let mut store = Store::new();
    let plan = edit::plan(&store, r#"<edit><library id="$lib"><definition id="$d" name="d"><template notation="free"><rect w="4" h="4"/></template></definition><definition id="$e" name="e"><template notation="free"><rect w="6" h="6"/></template></definition></library><composition id="$c" name="c" dims="2d"/></edit>"#, None).unwrap_or_else(|f| panic!("{}", f.message()));
    store.apply(tx("defs", plan.ops)).unwrap();
    let (d, e, c) = (plan.aliases["$d"], plan.aliases["$e"], plan.aliases["$c"]);
    let placed = edit::plan(&store, &format!(r#"<edit><place def="{d}" in="{c}" id="$p"/></edit>"#), None).unwrap_or_else(|f| panic!("{}", f.message()));
    store.apply(tx("place", placed.ops)).unwrap();
    let entity = |s: &Store, def: NodeId| expand::holders_of(s.tree(), def).into_iter().filter(|&n| s.tree().live(n).is_some_and(|x| x.ty == ty("entity"))).collect::<Vec<_>>();
    let ents = entity(&store, d);
    assert_eq!(ents.len(), 1, "the placed instance refers to d");
    assert!(entity(&store, e).is_empty());
    let it = ents[0];
    store.tree().check_invariants().unwrap();

    store.apply(tx("retarget", vec![Op::Set { id: it, path: path("instance.def"), slot: Slot::Const(Value::Ref(e)) }])).unwrap();
    assert!(entity(&store, d).is_empty() && entity(&store, e) == vec![it], "a retarget moves it");
    store.tree().check_invariants().unwrap();

    let refused = store.apply(tx("bad", vec![Op::Set { id: it, path: path("instance.def"), slot: Slot::Const(Value::Ref(d)) }, Op::Delete { id: it }, Op::Delete { id: it }]));
    assert!(refused.is_err());
    assert_eq!(entity(&store, e), vec![it], "a refused transaction leaves it");
    store.tree().check_invariants().unwrap();

    store.apply(tx("delete", vec![Op::Delete { id: it }])).unwrap();
    assert!(entity(&store, e).is_empty(), "a deleted instance refers to nothing");
    store.tree().check_invariants().unwrap();
    assert!(store.undo(0).is_some_and(|r| r.is_ok()));
    assert_eq!(entity(&store, e), vec![it], "undo brings it back");
    store.tree().check_invariants().unwrap();
}
