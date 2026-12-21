//! The demo's gallery (plans/specs/demo.md): each page is an edit
//! (plans/specs/markup.md), seeded by `document_bridge::demo`. Every page
//! must plan and apply in one transaction on a fresh store, and a node that
//! reads a placed plot's ports (`$plot.x_lo`) must see them.

use iron_document::facet::Name;
use iron_document::*;

const PAGES: [(&str, &str); 11] = [
    ("oscillator", include_str!("../../demo/gallery/oscillator.xml")),
    ("refraction", include_str!("../../demo/gallery/refraction.xml")),
    ("interference", include_str!("../../demo/gallery/interference.xml")),
    ("wave packet", include_str!("../../demo/gallery/wavepacket.xml")),
    ("fourier", include_str!("../../demo/gallery/fourier.xml")),
    ("kepler", include_str!("../../demo/gallery/kepler.xml")),
    ("lorenz", include_str!("../../demo/gallery/lorenz.xml")),
    ("blackbody", include_str!("../../demo/gallery/blackbody.xml")),
    ("enzyme", include_str!("../../demo/gallery/enzyme.xml")),
    ("RC charging", include_str!("../../demo/gallery/rc.xml")),
    ("pulses", include_str!("../../demo/gallery/pulses.xml")),
];

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::System, ts: 0, idempotency_key: None, ops, exact: false }
}

fn ty(n: &str) -> TypeId {
    TypeId::lookup(n).unwrap()
}

fn named(t: &str) -> facet::Facet {
    let mut n = Name::default();
    n.text = Slot::Const(Value::Str(t.into()));
    n.wrap()
}

fn find(store: &Store, name: &str) -> NodeId {
    let doc = store.tree();
    doc.roots().iter().flat_map(|&r| doc.descendants(r)).collect::<Vec<_>>().into_iter().find(|&n| !n.is_expanded() && doc.is_live(n) && doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name)).unwrap_or_else(|| panic!("no node {name}"))
}

/// A store with a model root. A page's clips go in its own timeline,
/// which its edit makes (`<clip in="$page">`, `EN-20`).
fn desk() -> Store {
    let mut store = Store::new();
    let ids = store.authored().next_ids(1);
    store
        .apply(tx("desk", vec![Op::Create { id: ids[0], ty: ty("model"), parent: None, order: OrderKey::first(), facets: vec![named("model")] }]))
        .unwrap();
    store
}

/// Plan page `src` and apply it.
fn page(store: &mut Store, name: &str, src: &str) {
    let model = store.tree().roots().iter().copied().find(|&r| store.tree().live(r).is_some_and(|n| n.ty.name() == "model")).expect("a model root");
    let src = src.replace("#MODEL", &model.to_string());
    let (t, _) = edit::transaction(store, &src, name, Actor::System).unwrap_or_else(|e| panic!("{name}: {e}"));
    store.apply(t).unwrap_or_else(|e| panic!("{name}: {e:?}"));
}

#[test]
fn every_page_builds_in_one_transaction() {
    let mut store = desk();
    for (name, src) in PAGES {
        page(&mut store, name, src);
        let doc = store.tree();
        let comps = composition::compositions(doc);
        assert!(comps.iter().any(|&c| doc.get::<Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(name)), "{name}: no composition");
    }
}

/// The oscillator's phase marker reads the phase-portrait plot's axis
/// ports and its place: it sits inside the plot's box.
#[test]
fn a_node_reads_a_placed_plots_ports() {
    let mut store = desk();
    page(&mut store, "oscillator", PAGES[0].1);
    let marker = find(&store, "phase marker");
    let x = store.resolved(marker, "transform2d.x".parse().unwrap()).and_then(|v| v.as_f64()).unwrap();
    let y = store.resolved(marker, "transform2d.y".parse().unwrap()).and_then(|v| v.as_f64()).unwrap();
    // The phase portrait is placed at (540, 340), 460 × 320.
    assert!((540.0..1000.0).contains(&x) && (340.0..660.0).contains(&y), "marker at ({x}, {y})");
    let opacity = store.resolved(marker, "appearance.opacity".parse().unwrap()).and_then(|v| v.as_f64()).unwrap();
    assert_eq!(opacity, 1.0);
    // Written after the plots, it paints over them: siblings keep markup order.
    let doc = store.tree();
    let kids: Vec<NodeId> = doc.children(doc.live(marker).unwrap().parent.unwrap()).to_vec();
    let at = |id: NodeId| kids.iter().position(|&k| k == id).unwrap();
    let last_use = kids.iter().copied().filter(|&k| doc.live(k).is_some_and(|n| n.ty.name() == "use")).map(at).max().unwrap();
    assert!(at(marker) > last_use, "the marker sits above the plots");
}

/// Past the critical angle the refraction plot's curve is NaN (the line
/// ends there), and so is its value at the cursor. The cursor's dot and
/// readout must then hide, not sit at a NaN position: a NaN transform
/// panicked the spatial index.
#[test]
fn a_plot_cursor_past_the_end_of_its_curve_stays_finite() {
    let mut store = desk();
    page(&mut store, "refraction", PAGES[1].1);
    let set = |id: NodeId, v: f64| Op::Set { id, path: "slider.value".parse().unwrap(), slot: Slot::Const(Value::Number(v)) };
    let (n1, n2, theta1) = (find(&store, "n1"), find(&store, "n2"), find(&store, "theta1"));
    // n₁ = 2 over n₂ = 1: the critical angle is 30°; θ₁ = 60° is past it.
    store.apply(tx("tir", vec![set(n1, 2.0), set(n2, 1.0), set(theta1, 60.0)])).unwrap();
    let doc = store.tree();
    let mut checked = 0;
    for id in doc.expanded_ids().collect::<Vec<_>>() {
        for leaf in ["transform2d.x", "transform2d.y"] {
            if let Some(v) = store.resolved(id, leaf.parse().unwrap()).and_then(|v| v.as_f64()) {
                assert!(v.is_finite(), "{id} ({:?}): {leaf} = {v}", doc.get::<Name>(id).and_then(|n| n.text.constant()));
                checked += 1;
            }
        }
        if let Some(d) = store.resolved(id, "path.d".parse().unwrap()) {
            let d = format!("{d:?}");
            assert!(!d.contains("NaN"), "{id}: path {d}");
        }
    }
    assert!(checked > 0);
}

/// The wave packet's clip and the RC page's circuit are in their markup:
/// relations (`<link>`) and the circuit verb (`<circuit>`) are written in
/// an edit like nodes.
#[test]
fn a_page_writes_its_relations_and_its_circuit() {
    let mut store = desk();
    page(&mut store, "wave packet", PAGES[3].1);
    page(&mut store, "RC charging", PAGES[9].1);
    let doc = store.tree();
    let clip = find(&store, "play t");
    let t = find(&store, "t");
    assert!(doc.relations_from(clip).any(|r| r.rel == document::RelKind::Animates && r.to == t), "the clip animates t ({t}): {:?}", doc.relations_from(clip).collect::<Vec<_>>());
    // On the wave packet page's own timeline (`EN-20`).
    let home = composition::composition_of(doc, clip).expect("the clip's page");
    assert_eq!(doc.get::<Name>(home).and_then(|n| n.text.constant()).and_then(|v| v.as_str()), Some("wave packet"));
    assert_eq!(doc.live(clip).and_then(|n| n.parent), timeline_view::timeline_of(doc, home));
    // The circuit: five parts wired, R bound to the page's slider.
    let r = doc.nodes_of_type(TypeId::lookup("entity").unwrap()).find(|&e| doc.is_live(e) && doc.get::<Name>(e).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some("R")).expect("R");
    let r_slider = find(&store, "R slider");
    let arg = doc.get::<facet::Args>(r).and_then(|a| a.get("R").cloned()).expect("R's argument");
    assert!(arg.expr().is_some_and(|e| e.to_string().contains(&r_slider.to_string())), "R reads the slider: {arg:?}");
    let wires = doc.nodes_of_type(TypeId::lookup("connection").unwrap()).filter(|&c| doc.is_live(c)).count();
    assert_eq!(wires, 5);
    // Its probe reads the steady state.
    let embed = find(&store, "circuit view");
    let rc = doc.get::<facet::Embed>(embed).and_then(|e| e.source.constant().cloned());
    assert!(matches!(rc, Some(Value::Ref(_))), "the page embeds the circuit");
}

/// The pulses page (`EN-21`): its placed parts are wired by port name
/// (`$fiber.out`), the fiber delays the laser's pulses, and the energy
/// meter adds up what arrives, an accumulator Reset starts over.
#[test]
fn the_pulses_page_wires_by_port_name_and_integrates() {
    let mut store = desk();
    page(&mut store, "pulses", PAGES[10].1);
    let meter = find(&store, "energy meter");
    let laser = find(&store, "pulsed laser");
    assert_eq!(store.state_nodes(laser).len(), 1);
    assert_eq!(store.state_nodes(find(&store, "signal fiber")).len(), 1);
    let (energy, _) = store.state_nodes(meter)[0];
    let joules = |s: &Store| match s.resolved(energy, "accumulate.value".parse().unwrap()) { Some(Value::Quantity { si, .. }) => si, other => panic!("{other:?}") };
    // Three seconds: the first pulse, two seconds down the fiber, arrives
    // and the meter counts it.
    for i in 0..=120 {
        store.advance_steps(i as f64 * 0.025);
    }
    assert!(joules(&store) > 0.0, "{}", joules(&store));
    assert_eq!(store.reset_state(meter), 1);
    assert_eq!(joules(&store), 0.0);
}

/// The Inspector's entity edits (`EN-21`) on the pulses page: the ports a
/// port could connect to, another picture on a page, and deleting an entity
/// with its pictures and wires in one transaction.
#[test]
fn entity_edits_picture_connect_and_delete_whole() {
    let mut store = desk();
    page(&mut store, "pulses", PAGES[10].1);
    let port = |s: &Store, e: NodeId, name: &str| s.tree().children(e).iter().copied().find(|&p| s.tree().get::<Name>(p).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(name)).unwrap();
    let (laser, fiber, dial) = (find(&store, "pulsed laser"), find(&store, "signal fiber"), find(&store, "dial"));
    let (laser_out, fiber_out) = (port(&store, laser, "out"), port(&store, fiber, "out"));
    let doc = store.tree();
    let read = |l: Leaf| store.resolved(l.node, l.path);
    // The laser's out may feed nothing more: every optical in is fed.
    assert!(author::port_candidates(doc, &read, laser_out).is_empty());
    // The fiber's out feeds the dial and the meter; it could feed nothing else here.
    assert!(author::port_candidates(doc, &read, fiber_out).is_empty());
    // A second picture of the dial on the same page.
    let page_id = composition::composition_of(doc, composition::figures_of(doc, dial)[0]).unwrap();
    let (ops, picture) = compose::picture_ops(doc, dial, page_id, [700.0, 400.0]).unwrap();
    store.apply(tx("picture", ops)).unwrap();
    assert_eq!(composition::figures_of(store.tree(), dial).len(), 2);
    assert_eq!(store.resolved(picture, "transform2d.x".parse().unwrap()), Some(Value::Number(700.0)));
    // Deleting the fiber takes its picture and both of its wires' connections.
    let connections = |s: &Store| s.tree().nodes_of_type(ty("connection")).filter(|&c| s.tree().is_live(c)).count();
    let before = connections(&store);
    let ops = author::delete_entity_ops(store.tree(), fiber).unwrap();
    store.apply(tx("delete", ops)).unwrap();
    assert_eq!(connections(&store), before - 3);
    assert!(!store.tree().is_live(fiber));
    // Now the laser's out has the dial and the meter to feed.
    let doc = store.tree();
    let read = |l: Leaf| store.resolved(l.node, l.path);
    assert_eq!(author::port_candidates(doc, &read, laser_out).len(), 2);
}

/// The signal fiber (2026-12-02): what enters it travels along it, drawn on
/// the fiber's outer side whatever its curve, newest at the input end.
#[test]
fn a_signal_fiber_draws_what_travels_in_it_along_its_curve() {
    let mut store = desk();
    let src = r##"<edit><composition name="sf" dims="2d">
      <place def="std:laser" id="$l" name="L" x="0" y="0" power="10 mW" pulse_hz="1" duty="0.3"/>
      <place def="std:signal_fiber" id="$f" name="F" x="200" y="35" delay_s="2"/>
      <place def="std:meter" id="$m" name="M" x="600" y="-35"/>
      <let name="ring" value="{= along('M 100 0 A 100 100 0 0 1 0 100', 10)}"/>
      <let name="band" value="{= along_band(points(series(0, 100), series(0, 0)), 2, 12)}"/>
    </composition>
    <connection in="#MODEL" id="$w1"/><link from="$w1" to="$l.out" rel="connects" end="a"/><link from="$w1" to="$f.in" rel="connects" end="b"/>
    <connection in="#MODEL" id="$w2"/><link from="$w2" to="$f.out" rel="connects" end="a"/><link from="$w2" to="$m.in" rel="connects" end="b"/></edit>"##;
    page(&mut store, "sf", src);
    let fiber = find(&store, "F");
    for i in 0..=100 {
        store.advance_steps(i as f64 * 0.03);
    }
    let (travel, _) = store.state_nodes(fiber)[0];
    let profile = store.resolved(travel, "trace.profile".parse().unwrap()).unwrap();
    let Value::Series { data, .. } = &profile else { panic!("{profile:?}") };
    assert_eq!(data.len(), step::PROFILE_SAMPLES);
    assert!(data.iter().any(|&x| x > 0.009) && data.iter().any(|&x| x == 0.0), "pulses and gaps along it: {data:?}");
    // The picture's signal line follows the curve: its bounds reach past
    // the fiber's, outward, and nothing failed.
    let doc = store.tree();
    let picture = composition::figures_of(doc, fiber)[0];
    let named = |n: &str| doc.descendants(picture).into_iter().find(|&c| doc.get::<Name>(c).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(n)).unwrap();
    let bounds = |n: NodeId| store.resolved(n, "path.d".parse().unwrap()).and_then(|v| v.as_geometry().map(|g| g.bounds())).unwrap();
    let (route, signal) = (bounds(named("fiber")), bounds(named("signal")));
    // A straight route (the laser's out and the meter's in at one height):
    // a crest stands 65 px above it (5 off the fiber, 60 at full scale),
    // and the line never goes past a sample: no overshoot at a square edge.
    assert!((route.y1 - route.y0).abs() < 1e-6, "{route:?}");
    assert!((signal.y0 - (route.y0 - 65.0)).abs() < 1e-6, "{signal:?} vs {route:?}");
    assert!((signal.y1 - (route.y0 - 5.0)).abs() < 1.0, "{signal:?}");
    // On a curve, every point stands off along the normal: a quarter
    // circle of radius 100 offset by 10 is the circle of radius 110.
    let let_geo = |name: &str| store.resolved(find(&store, name), "let.value".parse().unwrap()).and_then(|v| v.as_geometry().cloned()).unwrap();
    let ring = let_geo("ring");
    for c in ring.contours() {
        for a in &c.anchors {
            assert!((a.at.to_vec2().hypot() - 110.0).abs() < 0.05, "{:?} at radius {}", a.at, a.at.to_vec2().hypot());
        }
    }
    // A band is closed, between its two offsets (up, for a route running right).
    let band = let_geo("band");
    assert!(band.contours()[0].closed);
    let b = band.bounds();
    assert!((b.y0 + 12.0).abs() < 1e-6 && (b.y1 + 2.0).abs() < 1e-6, "{b:?}");
    assert!(store.reactive().errors.is_empty(), "{:?}", store.reactive().errors);
}

/// A pulse moves along a signal fiber smoothly at 60 frames a second: each
/// sample of the profile averages its slice of time, so the pulse's
/// centre advances every frame by about the same step (not a sample's
/// worth on four frames of five and none on the fifth).
#[test]
fn a_signal_fibers_pulse_moves_every_frame_by_an_even_step() {
    let mut store = desk();
    let src = r##"<edit><composition name="sf" dims="2d">
      <place def="std:laser" id="$l" name="L" x="0" y="0" power="10 mW" pulse_hz="0.25" duty="0.1"/>
      <place def="std:signal_fiber" id="$f" name="F" x="200" y="35" delay_s="2"/>
    </composition>
    <connection in="#MODEL" id="$w1"/><link from="$w1" to="$l.out" rel="connects" end="a"/><link from="$w1" to="$f.in" rel="connects" end="b"/></edit>"##;
    page(&mut store, "sf", src);
    let (travel, _) = store.state_nodes(find(&store, "F"))[0];
    // The laser was on before the trace began, so the fiber starts lit and
    // the pulse's tail is what moves: its place is the dark behind it, in
    // samples (fractional, since a sample averages its slice).
    let centre = |s: &Store| {
        let Some(Value::Series { data, .. }) = s.resolved(travel, "trace.profile".parse().unwrap()) else { panic!() };
        Some(data.iter().map(|&x| 1.0 - x / 0.01).sum::<f64>())
    };
    // Frames at 60 Hz; the laser goes off at 0.4 s.
    let mut steps = Vec::new();
    let mut last = None;
    for i in 0..=90 {
        store.advance_steps(i as f64 / 60.0);
        let c = centre(&store);
        if i >= 40 && let (Some(a), Some(b)) = (last, c) {
            steps.push(b - a);
        }
        last = c;
    }
    // PROFILE_SAMPLES over 2 s, so (n − 1) / 120 samples a frame.
    let expect = (step::PROFILE_SAMPLES - 1) as f64 / 2.0 / 60.0;
    assert!(steps.iter().all(|d| (d - expect).abs() < 0.05 * expect), "steps per frame: {steps:?}");
}

/// The binding errors standing in a store, as `leaf: why` lines.
fn binding_errors(store: &Store) -> Vec<String> {
    store.problems().into_iter().filter(|p| p.kind == "binding").map(|p| format!("{}: {}", p.node, p.message)).collect()
}

/// Every page settles with no binding error, whether it is shown or not:
/// a hidden page is paused, so an error it holds is never re-evaluated and
/// stands for good (handoff-render.md §11). Each page is built on a fresh
/// desk and checked unshown, after a few frames, then shown.
#[test]
fn every_page_settles_with_no_binding_errors_shown_or_hidden() {
    let mut failures = Vec::new();
    for (name, src) in PAGES {
        let mut store = desk();
        store.set_observe_all(false);
        page(&mut store, name, src);
        for i in 0..=8 {
            store.advance(i as f64 / 60.0);
        }
        let hidden = binding_errors(&store);
        let comp = composition::compositions(store.tree()).into_iter().find(|&c| store.tree().get::<Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some(name)).expect("its composition");
        store.observe(Interest::Region { composition: comp, rect: [-1e6, -1e6, 1e6, 1e6], zoom: 1.0 });
        for i in 9..=20 {
            store.advance(i as f64 / 60.0);
        }
        let shown = binding_errors(&store);
        if !hidden.is_empty() || !shown.is_empty() {
            failures.push(format!("{name}: hidden {hidden:?}; shown {shown:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A failure that propagates is one cause in `problem_causes`, with what
/// fails because of it as its readers, and `problems_revision` moves when it
/// appears and when it clears.
#[test]
fn a_propagated_failure_is_one_cause_with_its_readers() {
    let mut store = desk();
    page(&mut store, "lorenz", PAGES[6].1);
    store.advance(0.0);
    assert!(store.problem_causes().is_empty(), "{:?}", store.problem_causes());
    let before = store.problems_revision();
    let plot = find(&store, "x vs time");
    let (t, _) = edit::transaction(&store, &format!("<edit><set id=\"{plot}\" xs=\"{{= 1 + 2}}\"/></edit>"), "break", Actor::System).unwrap();
    store.apply(t).unwrap();
    let broken = store.problems_revision();
    assert_ne!(before, broken);
    let causes = store.problem_causes();
    let cause = causes.iter().find(|c| c.node == plot).unwrap_or_else(|| panic!("{causes:?}"));
    assert_eq!(cause.leaf.as_deref(), Some("args.xs"), "{cause:?}");
    assert!(cause.message.contains("expects series"), "{cause:?}");
    assert!(cause.readers.len() > 5, "{cause:?}");
    assert!(causes.iter().all(|c| !c.message.starts_with("depends on")), "{causes:?}");
    assert!(store.undo(0).is_some());
    store.advance(1.0 / 60.0);
    assert_ne!(store.problems_revision(), broken);
    assert!(store.problem_causes().is_empty(), "{:?}", store.problem_causes());
}


#[test]
fn plot_overlays_move_without_requesting_javascript() {
    for (name, slider, overlay, next) in [
        ("fourier", "t slider", "cursor dot", 0.715),
        ("refraction", "theta1", "mark", 28.0),
    ] {
        let mut store = desk();
        page(&mut store, name, PAGES.iter().find(|p| p.0 == name).unwrap().1);
        crate::kernels::settle(&mut store);
        let control = find(&store, slider);
        let x = |s: &Store| {
            let doc = s.tree();
            doc.expanded_ids()
                .filter(|id| overlay != "mark" || id.to_string().contains("/~"))
                .find(|&id| doc.get::<Name>(id).and_then(|n| n.text.constant()).and_then(Value::as_str) == Some(overlay))
                .and_then(|id| s.resolved(id, "transform2d.x".parse().unwrap()))
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| panic!("missing {overlay} on {name}"))
        };
        if name == "fourier" {
            let doc = store.tree();
            let copy = |name| doc.expanded_ids().find(|&id| {
                id.to_string().contains("/~0/") && doc.get::<Name>(id).and_then(|n| n.text.constant()).and_then(Value::as_str) == Some(name)
            }).unwrap_or_else(|| panic!("missing {name}"));
            let (label, mark) = (copy("mark label"), copy("mark"));
            assert_eq!(store.resolved(label, "text.content".parse().unwrap()).unwrap().as_str(), Some("Gibbs +9.0 %"));
            for (field, offset) in [("transform2d.x", 8.0), ("transform2d.y", -19.0)] {
                let coord = |id| store.resolved(id, field.parse().unwrap()).unwrap().as_f64().unwrap();
                assert!((coord(label) - coord(mark) - offset).abs() < 0.1, "{field}");
            }
        }
        let before = x(&store);
        store.apply(tx("move", vec![Op::Set { id: control, path: "slider.value".parse().unwrap(), slot: Slot::Const(Value::Number(next)) }])).unwrap();
        assert!((before - x(&store)).abs() > 1.0, "{name} must move synchronously");
        for now in [1e6, 2e6] {
            assert!(!store.advance_queries(now).iter().any(|r| query::is_code(&r.model)), "{name} requested JS");
        }
    }
}
