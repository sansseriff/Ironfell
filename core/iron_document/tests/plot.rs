//! `std:plot` (plans/specs/plot.md §4): placed by the model's `<place>`,
//! drawn from series or a function, labelled by its data's units, and
//! reflowing when its box is resized. Its kernel (plot.js, bitter-lesson
//! BL-3) runs as the web host would run it, through bun (`settle`).

use iron_document::facet::{Composition, Name};
use iron_document::*;
use crate::kernels::settle;

fn ty(n: &str) -> TypeId {
    TypeId::lookup(n).unwrap()
}

fn named(t: &str) -> facet::Facet {
    let mut n = Name::default();
    n.text = Slot::Const(Value::Str(t.into()));
    n.wrap()
}

fn path(s: &str) -> LeafPath {
    s.parse().unwrap()
}

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops, exact: false }
}

/// A 2D composition and a model root.
fn desk() -> (Store, NodeId) {
    let mut store = Store::new();
    let ids = store.authored().next_ids(2);
    let mut c = Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    store
        .apply(tx(
            "desk",
            vec![
                Op::Create { id: ids[0], ty: ty("composition"), parent: None, order: OrderKey::first(), facets: vec![named("bench"), c.wrap()] },
                Op::Create { id: ids[1], ty: ty("model"), parent: None, order: OrderKey::after(&OrderKey::first()), facets: vec![] },
            ],
        ))
        .unwrap();
    (store, ids[0])
}

/// Apply `ops`, then let the kernel answer.
fn apply(store: &mut Store, label: &str, ops: Vec<Op>) {
    store.apply(tx(label, ops)).unwrap();
    settle(store);
}

/// The drawn copies of the plot's part `name` (a repeat's copies), in order.
fn copies(store: &Store, u: NodeId, name: &str) -> Vec<NodeId> {
    let doc = store.tree();
    let mut out: Vec<(usize, NodeId)> = doc
        .descendants(u)
        .into_iter()
        .filter(|&n| doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name))
        .filter_map(|n| n.to_string().split("/~").nth(1).and_then(|k| k.split('/').next()?.parse().ok()).map(|k| (k, n)))
        .collect();
    out.sort();
    out.into_iter().map(|(_, n)| n).collect()
}

/// The first series' path: drawn last, over the others.
fn series_1(store: &Store, u: NodeId) -> NodeId {
    *copies(store, u, "series").last().expect("a series is drawn")
}

/// Place a plot; answer (entity, use).
fn place(store: &mut Store, attrs: &str) -> (NodeId, NodeId) {
    let markup = format!(r#"<place def="std:plot" in="bench" x="20" y="20" {attrs}/>"#);
    let (ops, summary) = place_ops(store, &markup).unwrap_or_else(|e| panic!("{e}"));
    store.apply(tx("place", ops)).unwrap_or_else(|e| panic!("{e:?}"));
    settle(store);
    let line = summary.lines().find(|l| l.contains("<placed")).unwrap();
    let get = |a: &str| -> NodeId {
        let start = line.find(&format!("{a}=\"")).unwrap() + a.len() + 2;
        line[start..start + line[start..].find('"').unwrap()].parse().unwrap()
    };
    (get("entity"), get("use"))
}

/// The plot's part named `name`.
fn part(store: &Store, u: NodeId, name: &str) -> NodeId {
    let doc = store.tree();
    doc.descendants(u).into_iter().find(|&n| doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name)).unwrap_or_else(|| panic!("no part {name}"))
}

/// Every binding error inside the plot (its picture or its entity's ports).
fn errors(store: &Store, e: NodeId, u: NodeId) -> Vec<String> {
    store.reactive().errors.iter().filter(|(l, _)| l.node == u || l.node == e || l.node.expanded_parts().is_some_and(|(o, _)| o == u || o == e)).map(|(l, m)| format!("{l}: {m}")).collect()
}

/// The texts of the copies of the plot's tick label `name` (a repeat's
/// copies, `#use/labels/~k/label`), in order.
fn labels(store: &Store, u: NodeId, name: &str) -> Vec<String> {
    copies(store, u, name).into_iter().map(|n| text(store, n)).collect()
}

fn text(store: &Store, id: NodeId) -> String {
    store.resolved(id, path("text.content")).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

fn anchors(store: &Store, id: NodeId) -> usize {
    contour::geometry(store, id).anchor_count()
}

#[test]
fn a_default_plot_draws_its_sample_with_ticks_and_no_errors() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, "");
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    assert_eq!(copies(&store, u, "series").len(), 1, "no more series");
    assert_eq!(anchors(&store, series_1(&store, u)), 41);
    assert!(anchors(&store, part(&store, u, "grid")) > 4);
    // One label per tick, from the repeat: no empty slots.
    let xs = labels(&store, u, "x tick");
    assert_eq!(xs.first().map(String::as_str), Some("0"));
    assert!(xs.len() >= 2 && xs.iter().all(|t| !t.is_empty()), "{xs:?}");
    assert_eq!(store.resolved(e, path("args.style")), Some(Value::Enum("line".into())));
}

#[test]
fn units_title_the_axes_and_a_resize_reflows() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"w="480" h="300" title="Intensity" xs="{= range(400 nm, 700 nm, 61)}" ys="{= pow(sin(pi * ($self.xs - 400 nm) / 100 nm), 2) * 1 mW}" style="area""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    assert_eq!(text(&store, part(&store, u, "x title")), "nm");
    assert_eq!(text(&store, part(&store, u, "y title")), "mW");
    assert_eq!(labels(&store, u, "x tick").first().map(String::as_str), Some("400"));
    let width = |s: &Store| contour::geometry(s, series_1(s, u)).bounds().width();
    let before = width(&store);
    apply(&mut store, "wider", vec![Op::Set { id: u, path: path("size.w"), slot: Slot::Const(Value::Number(680.0)) }]);
    assert!((width(&store) - before - 200.0).abs() < 0.5, "{before} → {}", width(&store));
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
}

#[test]
fn a_function_is_sampled_at_the_plot_s_width_and_read_at_the_cursor() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"f="{= x => x * x}" x_min="-2" x_max="2" cursor="1.5" style="smooth""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    // 360 px wide, at one sample per 2 px, across three views' widths (a pan
    // shows curve before the kernel answers).
    assert_eq!(anchors(&store, series_1(&store, u)), 3 * 180 - 2);
    let port = |name: &str| {
        let doc = store.tree();
        let p = doc.children(e).iter().copied().find(|&c| doc.get::<Name>(c).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name)).unwrap();
        store.resolved(p, path("port.signal")).unwrap()
    };
    assert_eq!(port("y_at_cursor"), Value::Number(2.25));
    // Auto pads the data's range by a twentieth each way.
    let (lo, hi) = (port("y_lo").as_f64().unwrap(), port("y_hi").as_f64().unwrap());
    assert!((lo + 0.2).abs() < 1e-3 && (hi - 4.2).abs() < 1e-3, "{lo} {hi}");
    assert_eq!(text(&store, part(&store, u, "cursor value")), "2.25");
    // Widening resamples.
    apply(&mut store, "wider", vec![Op::Set { id: u, path: path("size.w"), slot: Slot::Const(Value::Number(560.0)) }]);
    assert_eq!(anchors(&store, series_1(&store, u)), 3 * 280 - 2);
}

/// The plot's vis machine (plans/specs/machines.md): disappear takes it
/// away; appear draws it on in order, axes before the curve.
#[test]
fn the_plot_appears_and_disappears_in_order() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, "");
    let at = |s: &Store, name: &str, leaf: &str| s.resolved(if name == "series 1" { series_1(s, u) } else { part(s, u, name) }, path(leaf)).unwrap().as_f64().unwrap();
    store.advance_machines(0.0);
    assert_eq!(at(&store, "axis lines", "trim.end"), 1.0);
    // As an edit writes it: text, for an enum input.
    let vis = |s: &mut Store, v: &str| s.apply(tx("vis", vec![Op::Set { id: e, path: path("args.vis"), slot: Slot::Const(Value::Str(v.into())) }])).unwrap();
    vis(&mut store, "hidden");
    store.advance_machines(1.0);
    store.advance_machines(1.5);
    assert_eq!(at(&store, "axis lines", "trim.end"), 0.0);
    assert_eq!(at(&store, "series 1", "trim.end"), 0.0);
    assert_eq!(at(&store, "frame", "appearance.opacity"), 0.0);
    // Appear, 0.4 s in: the frame is in, the axes half drawn (Easy Ease is
    // symmetric), the curve not started.
    vis(&mut store, "shown");
    store.advance_machines(2.0);
    store.advance_machines(2.4);
    assert_eq!(at(&store, "frame", "appearance.opacity"), 1.0);
    assert!((at(&store, "axis lines", "trim.end") - 0.5).abs() < 1e-6, "{}", at(&store, "axis lines", "trim.end"));
    assert_eq!(at(&store, "series 1", "trim.end"), 0.0);
    store.advance_machines(3.5);
    assert_eq!(at(&store, "series 1", "trim.end"), 1.0);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
}

/// A placed plot's unset inputs (NaN until `auto`, types-and-units.md)
/// survive a save and load.
#[test]
fn a_document_with_a_plot_saves_and_loads() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, "");
    let text = store.save();
    let mut again = Store::load(&text).unwrap_or_else(|err| panic!("{err:?}"));
    assert_eq!(again.save(), text);
    assert!(errors(&again, e, u).is_empty(), "{:#?}", errors(&again, e, u));
    assert!(again.resolved(e, path("args.cursor")).unwrap().as_f64().unwrap().is_nan());
    again.advance_machines(0.0);
}

/// The model's view leaves out leaves at their default, and keeps bound
/// ones.
#[test]
fn the_model_view_omits_defaults() {
    let (mut store, bench) = desk();
    let (_, u) = place(&mut store, r#"title="Intensity""#);
    let q = |omit: bool| ViewQuery { connections: Vec::new(), omit_defaults: omit, relation: Default::default(), scope: Some(bench), fidelity: Fidelity::Full, depth: None, expand: vec![u] };
    let (full, brief) = (store.view(&q(false)).unwrap(), store.view(&q(true)).unwrap());
    assert!(full.contains(r#" rot="0""#) && !brief.contains(r#" rot="0""#), "{brief}");
    assert!(brief.contains("Intensity") && brief.contains(".bind="));
    assert!(brief.len() * 10 < full.len() * 9, "{} vs {}", brief.len(), full.len());
}

/// Council findings: every tick gets a label on a wide plot, bars stand on
/// zero, and empty data draws an empty frame without errors.
#[test]
fn wide_plots_label_every_tick_bars_stand_on_zero_and_empty_data_is_fine() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"w="900""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    let marks = anchors(&store, part(&store, u, "x tick marks")) + anchors(&store, part(&store, u, "y tick marks"));
    let (labelled, y_labelled) = (labels(&store, u, "x tick"), labels(&store, u, "y tick"));
    assert!(labelled.iter().chain(&y_labelled).all(|t| !t.is_empty()));
    assert_eq!(marks, 2 * (labelled.len() + y_labelled.len()), "a label for every tick mark");

    let (e, u) = place(&mut store, r#"xs="{= series(1, 2, 3)}" ys="{= series(-1, 2, -3)}" style="bars""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    let g = contour::geometry(&store, series_1(&store, u));
    assert_eq!(g.contours().len(), 3, "three bars");
    let zero_line = |s: &Store| {
        // Every bar shares one edge: the y = 0 line, inside the area.
        let ys: Vec<f64> = contour::geometry(s, series_1(s, u)).contours().iter().flat_map(|c| c.anchors.iter().map(|a| a.at.y)).collect();
        ys
    };
    let ys = zero_line(&store);
    let common = ys.iter().filter(|y| ys.iter().filter(|z| (*z - *y).abs() < 1e-6).count() >= 6).count();
    assert!(common >= 6, "bars share a baseline: {ys:?}");
    assert!(g.contours().iter().all(|c| { let h: Vec<f64> = c.anchors.iter().map(|a| a.at.y).collect(); h.iter().cloned().fold(f64::MIN, f64::max) - h.iter().cloned().fold(f64::MAX, f64::min) > 1.0 }), "no zero-height bar");

    let (e, u) = place(&mut store, r#"xs="{= series()}" ys="{= series()}""#);
    let errs = errors(&store, e, u);
    assert!(errs.is_empty(), "{errs:#?}");
}

/// The plot's colours are theme tokens (palette.rs): placing one brings the
/// theme, and its frame and series follow light and dark; a series may have
/// its own style.
#[test]
fn the_plot_follows_the_theme_and_styles_each_series() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"series="{= list(record(ys: range(0, 1, 41), style: 'scatter'))}""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    assert!(palette::tokens(store.tree()).contains_key("series-1"));
    let colour = |s: &Store, part_name: &str, leaf: &str| {
        let n = match part_name { "series 1" => series_1(s, u), "series" => copies(s, u, "series")[0], other => part(s, u, other) };
        s.resolved(n, path(leaf))
    };
    let light = (colour(&store, "frame", "fill.color"), colour(&store, "series 1", "stroke.color"));
    store.set_theme(true);
    let dark = (colour(&store, "frame", "fill.color"), colour(&store, "series 1", "stroke.color"));
    assert_ne!(light.0, dark.0, "the frame's surface");
    assert_ne!(light.1, dark.1, "the series' colour");
    assert!(errors(&store, e, u).is_empty());
    // The second series is scatter: dots, no line.
    assert_eq!(colour(&store, "series", "stroke.color"), Some(Value::Color([0.0, 0.0, 0.0, 0.0])));
    assert_ne!(colour(&store, "series 1", "stroke.color"), Some(Value::Color([0.0, 0.0, 0.0, 0.0])));
}

/// Marks in the data's coordinates (plot.md §4.2): points with labels and
/// reference lines, each a record in a list (bitter-lesson BL-2), drawn in
/// the clipped area and counted in the auto range; a series may be dashed.
#[test]
fn marks_label_points_and_reference_lines_in_data_coordinates() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"xs="0 1 2 3 4" ys="0 1 4 9 16" style="dashed" marks="{= list(record(x: 2, y: 4, label: 'peak'), record(x: 3, y: 9, label: 'next'))}" lines="{= list(record(axis: 'y', at: 20, label: 'limit'), record(axis: 'x', at: 1))}""#);
    assert!(errors(&store, e, u).is_empty(), "{:?}", errors(&store, e, u));
    let doc = store.tree();
    let named = |name: &str| doc.descendants(u).into_iter().filter(|n| n.to_string().contains("/~")).filter(|&n| doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name)).count();
    assert_eq!(named("mark"), 2, "a ring per mark");
    assert_eq!(named("line"), 2, "one h, one v");
    let dash = store.resolved(series_1(&store, u), path("stroke.dash")).unwrap();
    assert_eq!(dash.as_str(), Some("7 5"));
    // The reference line at 20 is in view: the y range reaches it.
    let y_hi = store.resolved(store.tree().children(e).iter().copied().find(|&p| store.tree().get::<Name>(p).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) == Some("y_hi")).unwrap(), path("port.signal")).unwrap();
    assert!(y_hi.as_f64().unwrap() >= 20.0, "{y_hi:?}");
    assert_eq!(labels(&store, u, "mark label"), vec!["peak", "next"]);
    assert_eq!(labels(&store, u, "line label"), vec!["limit", ""]);
}

/// The plot's list ports are typed (BL-2): a style the series type does
/// not list is an error on the port, naming it.
#[test]
fn a_plot_refuses_a_series_its_type_does_not_take() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"series="{= list(record(ys: range(0, 1, 41), style: 'wiggly'))}""#);
    let errs = errors(&store, e, u).join("\n");
    assert!(errs.contains("series") && errs.contains("wiggly"), "{errs}");
}

/// Component verbs as an edit (edit.rs): its ops and its summary lines.
fn place_ops(store: &iron_document::Store, markup: &str) -> Result<(Vec<iron_document::Op>, String), String> {
    let plan = iron_document::edit::plan(store, &format!("<edit>{markup}</edit>"), None).map_err(|f| f.message())?;
    Ok((plan.ops, plan.summary.join("\n")))
}

/// A plot on a hidden page (handoff-patches.md PT-1.2): its vis transition
/// stands still while no view shows the page, is not reported running, and
/// goes on from where it stood when the page is shown again. A store that
/// always shows the plot, stepped through the page's own time, sees the same.
#[test]
fn a_hidden_plot_s_transition_holds_part_way() {
    let build = || {
        let (mut store, bench) = desk();
        let other = store.authored().next_id();
        let mut c = Composition::default();
        c.dims = Slot::Const(Value::Enum("2d".into()));
        store.apply(tx("other", vec![Op::Create { id: other, ty: ty("composition"), parent: None, order: OrderKey::after(&OrderKey::after(&OrderKey::first())), facets: vec![named("other"), c.wrap()] }])).unwrap();
        let (e, u) = place(&mut store, "");
        (store, bench, other, e, u)
    };
    let (mut store, bench, other, e, u) = build();
    let (mut reference, ..) = build();
    let parts = ["axis lines", "series 1", "frame"];
    let pose = |s: &Store| -> Vec<Option<Value>> { parts.iter().flat_map(|p| ["trim.end", "appearance.opacity"].map(|l| s.resolved(if *p == "series 1" { series_1(s, u) } else { part(s, u, p) }, path(l)))).collect() };
    let vis = |s: &mut Store, v: &str| s.apply(tx("vis", vec![Op::Set { id: e, path: path("args.vis"), slot: Slot::Const(Value::Str(v.into())) }])).unwrap();
    let region = |c: NodeId| Interest::Region { composition: c, rect: [0.0, 0.0, 100.0, 100.0], zoom: 1.0 };
    store.set_observe_all(false);
    let id = store.observe(region(bench));
    for s in [&mut store, &mut reference] {
        s.advance(0.0);
        vis(s, "hidden");
        s.advance(1.0);
        s.advance(1.1);
    }
    let mid = pose(&store);
    assert_eq!(mid, pose(&reference));
    store.reobserve(id, region(other));
    // Hidden from 1.2 s: nothing is reported moving, and hidden pictures stay
    // resting (no idle sweep, EN-8a) until the page is shown again.
    for k in 0..20 {
        let out = store.advance(1.2 + k as f64 * 0.1);
        assert!(out.wake.live.is_empty(), "the hidden plot is reported moving at {}", 1.2 + k as f64 * 0.1);
    }
    assert_eq!(pose(&store), mid, "hidden pictures stayed resting while unobserved");
    reference.advance(1.2);
    store.reobserve(id, region(bench));
    assert_eq!(pose(&store), pose(&reference), "held at 1.2 s when shown again");
    assert_ne!(pose(&store), mid, "it moved before its clock paused at 1.2 s");
    assert_ne!(pose(&store)[2], Some(Value::Number(0.0)), "part-way");
    for (wall, local) in [(4.0, 1.2), (4.05, 1.25), (4.15, 1.35), (5.0, 2.2)] {
        store.advance(wall);
        reference.advance(local);
        let close = pose(&store).iter().zip(pose(&reference)).all(|(a, b)| match (a, &b) {
            (Some(a), Some(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-9,
            _ => *a == b,
        });
        assert!(close, "{wall} s, {local} s on the page's clock: {:?} against {:?}", pose(&store), pose(&reference));
    }
}

/// BL-3 follow-up 1: one bad input does not blank the plot. A cursor in
/// another unit than xs fails `y_at_cursor`, which says why; the kernel
/// still gets the rest and draws the curve, without the cursor.
#[test]
fn a_cursor_in_the_wrong_unit_loses_only_the_cursor() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"xs="{= series(1, 2, 3)}" ys="{= series(1, 4, 9)}" cursor="{= 2 m}""#);
    let errs = errors(&store, e, u);
    assert!(errs.iter().any(|m| m.contains("interp: x is m")), "the failure shows on the port: {errs:#?}");
    assert_eq!(anchors(&store, series_1(&store, u)), 3, "the curve is still drawn");
    assert_eq!(text(&store, part(&store, u, "cursor value")), "");
    // Fixing the cursor brings it back.
    let fixed = place(&mut store, r#"xs="{= series(1, 2, 3)}" ys="{= series(1, 4, 9)}" cursor="2""#);
    assert_eq!(text(&store, part(&store, fixed.1, "cursor value")), "4");
}

/// BL-21: Recharts-style open plot children (`std:plot_area`, `std:plot_line`,
/// `std:plot_axis`, `std:plot_grid`, `std:plot_legend`) project into the plot's
/// `layers` slot, read its live `frame` (data columns, scales, pan/zoom), and
/// draw a fill-between range band and curves in exact plot-area px.
#[test]
fn open_plot_children_draw_area_band_lines_axis_grid_and_legend() {
    let (mut store, c) = desk();
    let plan = edit::plan_intents(
        &store,
        &serde_json::json!([
            { "op": "place", "def": "std:plot", "in": c.to_string(), "id": "$p", "props": {
                "name": "bode", "x": 40, "y": 40, "w": 520, "h": 320, "x_scale": "log",
                "data": { "bind": "record(f: series(10, 100, 1000, 10000), a: series(0, -1, -10, -30), b: series(0, -3, -18, -40))" },
                "xKey": "f", "columns": { "bind": "list('a', 'b')" },
            } },
            { "op": "place", "def": "std:plot_area", "in": "$p", "id": "$band", "props": { "name": "delta", "frame": { "bind": "$p.frame" }, "low": "b", "high": "a", "fill": "#1c7ed6", "opacity": 0.2, "layout_item.column": 1, "layout_item.row": 1, "layout_item.w": "fill", "layout_item.h": "fill" } },
            { "op": "place", "def": "std:plot_line", "in": "$p", "id": "$la", "props": { "name": "a", "frame": { "bind": "$p.frame" }, "dataKey": "a", "stroke": "#1c7ed6", "layout_item.column": 1, "layout_item.row": 1, "layout_item.w": "fill", "layout_item.h": "fill" } },
            { "op": "place", "def": "std:plot_axis", "in": "$p", "id": "$ax", "props": { "name": "cut", "frame": { "bind": "$p.frame" }, "axis": "y", "at": -3, "label": "-3 dB", "layout_item.column": 1, "layout_item.row": 1, "layout_item.w": "fill", "layout_item.h": "fill" } },
            { "op": "place", "def": "std:plot_legend", "in": "$p", "id": "$lg", "props": { "name": "leg", "frame": { "bind": "$p.frame" }, "entries": { "bind": "list(record(label: 'A', color: '#1c7ed6'), record(label: 'B', color: '#e8590c', style: 'dashed'))" }, "layout_item.column": 1, "layout_item.row": 1, "layout_item.w": "fill", "layout_item.h": "fill" } },
        ]),
    )
    .unwrap_or_else(|e| panic!("{}", e.message()));
    store.apply(tx("open plot", plan.ops)).unwrap();
    crate::kernels::settle(&mut store);
    let (p, band, la, ax, lg) = (plan.aliases["$p"], plan.aliases["$band"], plan.aliases["$la"], plan.aliases["$ax"], plan.aliases["$lg"]);
    let errs: Vec<String> = store.reactive().errors.iter().map(|(l, m)| format!("{l}: {m}")).collect();
    assert!(errs.is_empty(), "{errs:#?}");
    // Plot area width propagated through the 1x1 grid layers slot into the band.
    let aw = store.resolved(part(&store, p, "plot area"), path("size.w")).and_then(|v| v.as_f64()).unwrap();
    let bw = store.resolved(band, path("size.w")).and_then(|v| v.as_f64()).unwrap();
    assert!((aw - bw).abs() < 0.5 && bw > 400.0, "band matches plot area width: {bw} vs {aw}");
    let band_g = contour::geometry(&store, part(&store, band, "band"));
    assert_eq!(band_g.anchor_count(), 7, "closed 4-point range band polygon (shared f=10 origin)");
    assert!(band_g.contours().first().is_some_and(|c| c.closed), "band contour is closed");
    assert_eq!(anchors(&store, part(&store, la, "line")), 4, "4-point line series");
    assert_eq!(anchors(&store, part(&store, ax, "line")), 2, "horizontal -3 dB reference axis");
    assert_eq!(labels(&store, lg, "label"), vec!["A", "B"]);
}

/// BL-3 follow-up 5: the library's plot preview draws its curve from a kept
/// kernel answer (`std/plot.preview.json`), which must be the kernel's
/// answer for the preview's inputs. `IRON_WRITE_PREVIEW=1` rewrites it.
fn preview_answer(key: &str) -> (StoreCore, serde_json::Value) {
    use std::io::Write;
    let (mut store, u, mut due) = standard::preview_store(key).expect("the plot places");
    let inside = store.tree().descendants(u);
    let mut answer = serde_json::json!({});
    for round in 1..=2 {
        let mine: Vec<_> = due.iter().filter(|r| inside.contains(&r.node)).collect();
        let jobs: Vec<_> = mine.iter().map(|r| serde_json::json!({ "source": &*r.source, "input": query::to_plain(&r.input) })).collect();
        let runner = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/run-kernels.ts");
        let mut child = std::process::Command::new("bun").arg(runner).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().expect("bun runs the kernel");
        child.stdin.take().unwrap().write_all(&serde_json::to_vec(&jobs).unwrap()).unwrap();
        let out: Vec<serde_json::Value> = serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
        for (r, result) in mine.into_iter().zip(out) {
            assert_eq!(result["ok"], true, "{result}");
            let kind = r.input.field("kind").unwrap().as_str().unwrap();
            answer[kind] = result["payload"].clone();
            for told in store.live_asks(&mut vec![r.clone()], round as f64) {
                store.take_live(&query::live::addressed(told.node, told.seq, &query::live::unhex(answer[kind].as_str().unwrap()))).unwrap();
            }
        }
        due = store.advance_queries(round as f64);
    }
    let kept: serde_json::Value = serde_json::from_str(standard::kernel_preview(key).unwrap()).unwrap();
    if std::env::var_os("IRON_WRITE_PREVIEW").is_some() {
        let file = format!("{}/src/std/{key}.preview.json", env!("CARGO_MANIFEST_DIR"));
        std::fs::write(file, serde_json::to_string(&answer).unwrap() + "\n").unwrap();
    } else {
        assert_eq!(kept, answer, "{key}.preview.json is stale: rerun this test with IRON_WRITE_PREVIEW=1");
    }
    (store, answer)
}

#[test]
fn the_panel_preview_draws_the_sample_series() {
    let (store, _) = preview_answer("plot_panel");
    let doc = store.tree();
    let last = doc.live_nodes().map(|n| n.id).filter(|n| n.is_item_scope()).last().unwrap();
    assert_eq!(store.resolved(last, path("item.value")).unwrap().field("key").and_then(Value::as_str), Some("samples"));
    assert_eq!(contour::geometry(&store, doc.children(last)[0]).anchor_count(), 5);
}

#[test]
fn the_library_preview_keeps_the_kernel_s_current_answer() {
    let (_, answer) = preview_answer("plot");
    assert!(answer["series"].is_string() && answer["axes"].is_string());
    if std::env::var_os("IRON_WRITE_PREVIEW").is_some() { return; }
    // The library's card draws the curve.
    let mut lib = Store::new();
    let first = lib.authored().next_session_ids(1)[0];
    lib.apply_session(standard::library_ops(first, OrderKey::first())).unwrap();
    let doc = lib.tree();
    let curve = doc.live_nodes().map(|n| n.id).find(|&n| doc.get::<facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some("series") && doc.ty_of(n).is_some_and(|t| t.name() == "path"));
    let curve = curve.expect("a series path in the library");
    assert!(contour::geometry(&lib, curve).anchor_count() > 10, "the preview's curve is drawn");
}

/// A port's value (an entity's out or in port), by name.
fn port_value(store: &Store, e: NodeId, name: &str) -> Value {
    let doc = store.tree();
    let p = doc.children(e).iter().copied().find(|&c| doc.get::<Name>(c).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name)).unwrap();
    store.resolved(p, path("port.signal")).unwrap()
}

/// The x positions (plot-area px) of the first series' anchors.
fn xs_drawn(store: &Store, u: NodeId) -> Vec<f64> {
    let mut xs = Vec::new();
    contour::geometry(store, series_1(store, u)).map_anchors(|a| {
        xs.push(a.at.x);
        a
    });
    xs
}

/// BL-3 follow-up 2: a log axis spaces decades evenly and ticks them; the
/// view zooms in the scale's space, so its ends stay powers of ten apart.
#[test]
fn a_log_axis_spaces_decades_evenly_and_zooms_in_log_space() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"xs="{= series(1, 10, 100, 1000)}" ys="{= series(1, 2, 3, 4)}" x_scale="log""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    assert_eq!(labels(&store, u, "x tick"), ["1", "10", "100", "1k"]);
    let xs = xs_drawn(&store, u);
    assert_eq!(xs.len(), 4, "{xs:?}");
    assert!(xs.windows(2).all(|w| ((w[1] - w[0]) - (xs[1] - xs[0])).abs() < 0.2), "even: {xs:?}");
    assert_eq!((port_value(&store, e, "x_lo"), port_value(&store, e, "x_hi")), (Value::Number(1.0), Value::Number(1000.0)));
    // Zoomed 2× about the middle: 10^0.75 to 10^2.25.
    let doc = store.tree();
    let zoom = doc.descendants(e).into_iter().find(|&n| doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some("zoom") && doc.get::<facet::Let>(n).is_some()).expect("the view's zoom");
    apply(&mut store, "zoom", vec![Op::Set { id: zoom, path: path("let.value"), slot: Slot::Const(Value::Number(2.0)) }]);
    let lo = port_value(&store, e, "x_lo").as_f64().unwrap();
    let hi = port_value(&store, e, "x_hi").as_f64().unwrap();
    assert!((lo - 10f64.powf(0.75)).abs() < 1e-9 && (hi - 10f64.powf(2.25)).abs() < 1e-9, "{lo} {hi}");
    // A decade and a half: 2 and 5 between the decades.
    assert_eq!(labels(&store, u, "x tick"), ["10", "20", "50", "100"]);
}

/// Log y drops what it cannot show (a zero is a gap, not an error); symlog
/// takes both signs and ticks zero.
#[test]
fn log_y_skips_non_positive_values_and_symlog_takes_both_signs() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"xs="{= series(0, 1, 2, 3)}" ys="{= series(0.01, 0, 10, 1000)}" y_scale="log""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    assert_eq!(xs_drawn(&store, u).len(), 3, "the zero is a gap");
    let ys = labels(&store, u, "y tick");
    assert!(ys.contains(&"1".to_owned()) && ys.iter().all(|t| t.starts_with('1') || t.starts_with("0.")), "{ys:?}");
    let (e, u) = place(&mut store, r#"xs="{= series(0, 1, 2, 3)}" ys="{= series(-500, -1, 3, 800)}" y_scale="symlog""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    let ys = labels(&store, u, "y tick");
    assert!(ys.contains(&"0".to_owned()) && ys.contains(&"-100".to_owned()) && ys.contains(&"100".to_owned()), "{ys:?}");
}

/// Time reads x as seconds since 1970 and ticks on the calendar; category
/// stands each name at a whole number, bars as wide as its slot allows.
#[test]
fn time_ticks_on_the_calendar_and_categories_label_their_slots() {
    let (mut store, _) = desk();
    // 2026-01-01T00:00Z to 2026-01-02T00:00Z.
    let (e, u) = place(&mut store, r#"xs="{= range(1767225600, 1767312000, 25)}" ys="{= range(0, 1, 25)}" x_scale="time""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    assert_eq!(labels(&store, u, "x tick"), ["Jan 1", "06:00", "12:00", "18:00", "Jan 2"]);
    assert_eq!(text(&store, part(&store, u, "x title")), "", "no unit title for time");
    let (e, u) = place(&mut store, r#"xs="{= list()}" ys="{= series(3, 5, 2)}" categories="{= list('north', 'east', 'south')}" x_scale="category" style="bars""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    assert_eq!(labels(&store, u, "x tick"), ["north", "east", "south"]);
    assert_eq!((port_value(&store, e, "x_lo"), port_value(&store, e, "x_hi")), (Value::Number(-0.5), Value::Number(2.5)));
}

/// The let named `name` among the plot entity's (its view, its overrides).
fn let_of(store: &Store, e: NodeId, name: &str) -> NodeId {
    let doc = store.tree();
    doc.descendants(e).into_iter().find(|&n| doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name) && doc.get::<facet::Let>(n).is_some()).unwrap_or_else(|| panic!("no let {name}"))
}

fn at(store: &Store, n: NodeId, p: &str) -> f64 {
    store.resolved(n, path(p)).and_then(|v| v.as_f64()).unwrap()
}

/// BL-3 follow-up 4: what the kernel draws is keyed, and a person moves it
/// through the plot's overrides record (Handle::Entry): the legend stays
/// where it is put, a mark's label keeps its offset, a series takes a width.
/// Each drag is one undo step.
#[test]
fn a_person_drags_the_kernel_s_legend_and_labels_through_the_overrides() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"xs="0 1 2 3 4" ys="0 1 4 9 16" series="{= list(record(ys: series(16, 9, 4, 1, 0), label: 'falling'))}" marks="{= list(record(x: 2, y: 4, label: 'peak'))}""#);
    assert!(errors(&store, e, u).is_empty(), "{:#?}", errors(&store, e, u));
    let ov = let_of(&store, e, "overrides");
    let label = copies(&store, u, "legend label")[0];
    let (x0, y0) = (at(&store, label, "transform2d.x"), at(&store, label, "transform2d.y"));
    assert!(matches!(store.handle(label, path("transform2d.x")), Handle::Entry(_)), "{:?}", store.handle(label, path("transform2d.x")));
    store.begin_gesture(&[label]);
    store.preview_target(label, path("transform2d.x"), Value::Number(x0 - 40.0)).unwrap();
    store.preview_target(label, path("transform2d.y"), Value::Number(y0 + 30.0)).unwrap();
    let rec = store.resolved(ov, path("let.value")).unwrap();
    let legend = rec.field("legend").unwrap_or_else(|| panic!("the legend's entry: {rec:?}"));
    let (lx, ly) = (legend.field("x").and_then(Value::as_f64).unwrap(), legend.field("y").and_then(Value::as_f64).unwrap());
    let before = store.history().past().len();
    store.commit_gesture("move legend", Actor::Human, 0).unwrap().unwrap();
    assert!(store.advance_queries(1e6).is_empty());
    settle(&mut store);
    assert_eq!(store.history().past().len(), before + 1, "one undo step");
    // The kernel draws it there: the label 24 px right of the legend's corner.
    let label = copies(&store, u, "legend label")[0];
    assert_eq!((at(&store, label, "transform2d.x"), at(&store, label, "transform2d.y")), (lx + 24.0, ly + 3.0));
    assert!((at(&store, label, "transform2d.x") - (x0 - 40.0)).abs() < 0.2, "moved with the pointer");
    // A mark's label keeps its offset from the mark.
    let ml = copies(&store, u, "mark label")[0];
    let mx = at(&store, ml, "transform2d.x");
    store.begin_gesture(&[ml]);
    store.preview_target(ml, path("transform2d.x"), Value::Number(mx + 12.0)).unwrap();
    store.commit_gesture("move label", Actor::Human, 0).unwrap().unwrap();
    assert!(store.advance_queries(1e6).is_empty());
    settle(&mut store);
    let rec = store.resolved(ov, path("let.value")).unwrap();
    assert_eq!(rec.field("m0").and_then(|m| m.field("dx")), Some(&Value::Number(20.0)));
    assert!(rec.field("legend").is_some(), "the legend's entry stays");
    assert!((at(&store, copies(&store, u, "mark label")[0], "transform2d.x") - (mx + 12.0)).abs() < 0.2);
    // Restyled through the record: the first series twice as wide.
    store.apply(tx("width", vec![Op::Set { id: ov, path: path("let.value"), slot: Slot::Const(Value::record("record", vec![("s0", Value::record("record", vec![("width", Value::Number(4.0))]))])) }])).unwrap();
    assert!(store.advance_queries(1e6).is_empty());
    assert_eq!(at(&store, series_1(&store, u), "stroke.width"), 4.0);
    // Undo takes back each step.
    store.undo(0).unwrap().unwrap();
    store.undo(0).unwrap().unwrap();
    store.undo(0).unwrap().unwrap();
    settle(&mut store);
    assert_eq!(store.resolved(ov, path("let.value")).unwrap().field("legend"), None);
}

/// BL-17: `std:plot`'s kernel measures its tick labels and returns the left
/// and right gutters instead of hard-coded 54/16 margins.
#[test]
fn gutters_size_to_their_tick_labels() {
    let (mut store, _) = desk();
    let (_, narrow) = place(&mut store, r#"xs="0 1" ys="0 1""#);
    let (_, wide) = place(&mut store, r#"xs="0 100000" ys="-123456 123456" y_label="Amplitude""#);
    let ml = |u: NodeId| store.resolved(part(&store, u, "area"), path("transform2d.x")).and_then(|v| v.as_f64()).unwrap();
    let aw = |u: NodeId| store.resolved(part(&store, u, "plot area"), path("size.w")).and_then(|v| v.as_f64()).unwrap();
    assert!(ml(narrow) < 50.0, "narrow ticks shrink the left gutter: {}", ml(narrow));
    assert!(ml(wide) > 56.0, "wide ticks + y_label widen the left gutter: {}", ml(wide));
    let mr_wide = 360.0 - ml(wide) - aw(wide);
    assert!(mr_wide >= 16.0, "rightmost x tick fits inside the right margin: {mr_wide}");
}

/// BL-18: every axis gets at least three ticks, log axes format with SI
/// suffixes (1k, 10k, 1M) and never emit raw `1e+6`.
#[test]
fn plots_get_at_least_three_ticks_and_formatted_log_labels() {
    let (mut store, _) = desk();
    // Short plot with an awkward range (-0.1..0.6) still gets ≥ 3 y ticks.
    let (_, short) = place(&mut store, r#"w="240" h="120" xs="0 1" ys="-0.1 0.6""#);
    assert!(labels(&store, short, "x tick").len() >= 3, "{:?}", labels(&store, short, "x tick"));
    assert!(labels(&store, short, "y tick").len() >= 3, "{:?}", labels(&store, short, "y tick"));
    // Wide log range formats cleanly with k / M and never emits 1e+6.
    let (_, log) = place(&mut store, r#"w="520" h="240" xs="10 1000000" ys="0.00001 0.01" x_scale="log" y_scale="log""#);
    let xs = labels(&store, log, "x tick");
    let ys = labels(&store, log, "y tick");
    assert_eq!(xs, ["10", "100", "1k", "10k", "100k", "1M"]);
    assert!(ys.iter().all(|t| !t.contains("e+") && !t.contains("e-")), "no raw scientific notation: {ys:?}");
    assert!(ys.contains(&"10µ".to_owned()) && ys.contains(&"100µ".to_owned()), "{ys:?}");
}

#[test]
fn retained_line_reads_named_columns() {
    let (mut store, c) = desk();
    let plan = edit::plan_intents(&store, &serde_json::json!([
        { "op": "place", "def": "std:plot", "in": c.to_string(), "id": "$p", "props": {
            "w": 520, "h": 320, "data": { "bind": "record(f: series(1, 2, 3, 4), a: series(0, 1, 0, 2))" },
            "xKey": "f", "columns": { "bind": "list('a')" }
        } },
        { "op": "place", "def": "std:plot_line", "in": "$p", "id": "$line", "props": {
            "frame": { "bind": "$p.frame" }, "dataKey": "a"
        } },
        { "op": "place", "def": "std:plot_line", "in": "$p", "id": "$smooth", "props": {
            "frame": { "bind": "$p.frame" }, "dataKey": "a", "smooth": true
        } },
        { "op": "place", "def": "std:plot_line", "in": "$p", "id": "$dash", "props": {
            "frame": { "bind": "$p.frame" }, "dataKey": "a", "strokeDasharray": "3 2"
        } }
    ])).unwrap_or_else(|e| panic!("{}", e.message()));
    apply(&mut store, "plot", plan.ops);
    assert!(store.reactive().errors.is_empty(), "{:?}", store.reactive().errors);
    let id = part(&store, plan.aliases["$line"], "line");
    let g = contour::geometry(&store, id);
    let s = g.series().expect("retained stroke");
    assert_eq!(&*s.y, &[0., 1., 0., 2.]);
    for key in ["$dash", "$smooth"] {
        let fallback = contour::geometry(&store, part(&store, plan.aliases[key], "line"));
        assert!(fallback.series().is_none() && fallback.anchor_count() == 4);
    }
    assert_eq!(s.pick(s.sample(1).unwrap(), 0.1), Some(1));
    let tree = store.agent_tree(&agent_api::TreeQuery {
        scope: Some(plan.aliases["$p"].to_string()), depth: Some(0), ..Default::default()
    }).unwrap();
    let entity = tree.nodes[0].entity.as_ref().unwrap().parse().unwrap();
    let centre = let_of(&store, entity, "centre x");
    apply(&mut store, "pan", vec![Op::Set { id: centre, path: path("let.value"), slot: Slot::Const(Value::Number(0.6)) }]);
    let moved = contour::geometry(&store, id);
    let t = moved.series().unwrap();
    assert_ne!(s.placement, t.placement);
    assert!(std::sync::Arc::ptr_eq(&s.x, &t.x) && std::sync::Arc::ptr_eq(&s.y, &t.y));
    assert_eq!(t.pick(t.sample(1).unwrap(), 0.1), Some(1));
}

#[test]
fn retained_line_keeps_gaps_and_isolated_samples() {
    let (mut store, c) = desk();
    let plan = edit::plan_intents(&store, &serde_json::json!([
        { "op": "create", "type": "let", "in": c.to_string(), "id": "$samples", "props": { "value": 0 } },
        { "op": "create", "type": "path", "in": c.to_string(), "id": "$trace", "props": {
            "d": { "bind": "record(series: record(xs: series(0, 1, 2, 3, 4, 5), ys: $samples, x0: 0, x1: 5, y0: 0, y1: 1, w: 500, h: 100))" }
        } }
    ])).unwrap_or_else(|e| panic!("{}", e.message()));
    let mut ops = plan.ops;
    ops.push(Op::Set {
        id: plan.aliases["$samples"], path: path("let.value"),
        slot: Slot::Const(Value::series(vec![0., 1., f64::NAN, 1., f64::NAN, 0.], Dim::NONE))
    });
    apply(&mut store, "gaps", ops);
    let g = contour::geometry(&store, plan.aliases["$trace"]);
    let s = g.series().unwrap();
    assert_eq!(s.edges().collect::<Vec<_>>(), vec![(0, 1), (3, 3), (5, 5)]);
    assert_eq!(s.pick((200., 0.).into(), 5.), None);
    assert_eq!(s.pick((300., 0.).into(), 5.), Some(3));
    assert_eq!(g.contours().len(), 3);
}

#[test]
fn fixed_domain_style_requests_paths_and_grid_visibility_is_local() {
    for (field, value, kind) in [
        ("args.style", Value::Enum("smooth".into()), "series"),
        ("args.grid", Value::Bool(false), ""),
    ] {
        let (mut store, _) = desk();
        let (e, u) = place(&mut store, r#"y_min="-1" y_max="1""#);
        store.apply(tx(field, vec![Op::Set { id: e, path: path(field), slot: Slot::Const(value) }])).unwrap();
        let due = store.advance_queries(1e6);
        let inside = store.tree().descendants(u);
        let jobs: Vec<_> = due.iter().filter(|r| inside.contains(&r.node)).map(|r| r.input.field("kind").unwrap().as_str().unwrap()).collect();
        if kind.is_empty() {
            assert!(jobs.is_empty(), "{jobs:?}");
            assert_eq!(anchors(&store, part(&store, u, "grid")), 0);
        } else {
            assert_eq!(jobs, [kind]);
        }
    }
}

#[test]
fn plot_overlays_share_units_and_filter_nonpositive_log_marks() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"xs="{= series(1 ms, 10 ms, 100 ms)}" ys="{= series(1 mW, 2 mW, 3 mW)}" x_scale="log" cursor="{= 10 ms}" marks="{= list(record(x: 0 ms, y: 1 mW, label: 'hidden'), record(x: 10 ms, y: 2 mW, label: 'middle'))}""#);
    assert!(errors(&store, e, u).is_empty(), "{:?}", errors(&store, e, u));
    assert_eq!(labels(&store, u, "mark label"), ["middle"]);
    assert_eq!(text(&store, part(&store, u, "cursor value")), "2 mW");
    let dot = part(&store, u, "cursor dot");
    let mark = copies(&store, u, "mark")[0];
    for field in ["transform2d.x", "transform2d.y"] {
        assert_eq!(at(&store, mark, field), at(&store, dot, field));
    }
    assert!((at(&store, dot, "transform2d.x") - xs_drawn(&store, u)[1]).abs() < 0.1);
}

#[test]
fn open_layers_transfer_only_the_columns_they_draw() {
    for (key, expected) in [("unused", vec![]), ("b", vec!["area"]), ("a", vec!["area", "line"])] {
        let (mut store, c) = desk();
        let plan = edit::plan_intents(&store, &serde_json::json!([
            {"op":"place","in":c.to_string(),"id":"$p","def":"std:plot","props":{
                "x_min":0,"x_max":2,"y_min":0,"y_max":10,"xKey":"t","columns":{"bind":"list('a','b')"},
                "data":{"bind":"record(t: series(0,1,2), a: series(1,2,3), b: series(1,2,3), unused: series(1,2,3))"}
            }},
            {"op":"place","in":"$p","def":"std:plot_area","props":{"frame":{"bind":"$p.frame"},"high":"a","low":"b"}},
            {"op":"place","in":"$p","def":"std:plot_line","props":{"frame":{"bind":"$p.frame"},"dataKey":"a","smooth":true}},
            {"op":"place","in":"$p","def":"std:plot_grid","props":{"frame":{"bind":"$p.frame"}}},
            {"op":"place","in":"$p","def":"std:plot_axis","props":{"frame":{"bind":"$p.frame"}}},
            {"op":"place","in":"$p","def":"std:plot_legend","props":{"frame":{"bind":"$p.frame"}}}
        ])).unwrap_or_else(|e| panic!("{}", e.message()));
        apply(&mut store, "layers", plan.ops);
        let entity = expand::use_entity(store.tree(), plan.aliases["$p"]).unwrap();
        let column = |k| Value::series(vec![1., if k == key { 5. } else { 2. }, 3.], Dim::NONE);
        let data = Value::record("record", vec![("t", Value::series(vec![0.,1.,2.], Dim::NONE)),
            ("a", column("a")), ("b", column("b")), ("unused", column("unused"))]);
        store.apply(tx("column", vec![Op::Set { id: entity, path: path("args.data"), slot: Slot::Const(data) }])).unwrap();
        let jobs = store.advance_queries(1e6);
        let mut kinds = vec![];
        for job in &jobs {
            assert!(job.input.field("frame").unwrap().field("data").is_none());
            kinds.push(job.input.field("kind").unwrap().as_str().unwrap());
        }
        kinds.sort();
        assert_eq!(kinds, expected, "{key}");
    }
}

#[test]
fn fixed_plot_repaints_curves_swatches_and_moves_references_without_jobs() {
    let (mut store, _) = desk();
    let (e, u) = place(&mut store, r#"xs="0 1" ys="1 0" x_min="0" x_max="1" y_min="0" y_max="1" series="{= list(record(ys: series(0, 1), label: 'up', color: rgb(1, 0, 0)))}" lines="{= list(record(axis: 'x', at: 0.25))}""#);
    let line = copies(&store, u, "line")[0];
    let x = at(&store, line, "transform2d.x");
    assert!(x > 0.);
    let green = Value::Color([0., 1., 0., 1.]);
    let set = |field, value| Op::Set { id: e, path: path(field), slot: Slot::Const(value) };
    store.apply(tx("repaint", vec![
        set("args.color", green.clone()),
        set("args.series", Value::list(vec![Value::record("record", [
            ("ys", Value::series(vec![0., 1.], Dim::NONE)), ("label", Value::Str("up".into())), ("color", green.clone())
        ])])),
        set("args.lines", Value::list(vec![Value::record("record", [
            ("axis", Value::Str("x".into())), ("at", Value::Number(0.75))
        ])])),
    ])).unwrap();
    assert!(errors(&store, e, u).is_empty(), "{:?}", errors(&store, e, u));
    assert!((at(&store, line, "transform2d.x") - 3. * x).abs() < 0.3);
    for curve in copies(&store, u, "series") {
        assert_eq!(store.resolved(curve, path("stroke.color")), Some(green.clone()));
    }
    let chip = copies(&store, u, "legend swatch")[0];
    assert_eq!(store.resolved(chip, path("fill.color")), Some(green));
    assert!(store.advance_queries(1e6).is_empty());
}
