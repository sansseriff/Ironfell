//! Series values, lambdas and paths drawn from SVG path data
//! (plans/specs/plot.md §1–§2).

use iron_document::facet::{PathShape, Slider, Transform2d};
use iron_document::geometry::Geometry;
use iron_document::units::Dim;
use iron_document::*;

fn ty(name: &str) -> TypeId {
    TypeId::lookup(name).unwrap()
}

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops, exact: false }
}

fn path(s: &str) -> LeafPath {
    s.parse().unwrap()
}

/// Evaluate `text` with no document.
fn eval(text: &str) -> Result<Value, String> {
    Expr::parse(text).map_err(|e| e.to_string())?.eval(&|_| None).map_err(|e| e.to_string())
}

fn nums(v: &Value) -> Vec<f64> {
    v.as_series().unwrap_or_else(|| panic!("{v:?} is not a series")).0.to_vec()
}

#[test]
fn series_are_made_and_broadcast_with_units() {
    assert_eq!(nums(&eval("range(0, 1, 5)").unwrap()), vec![0.0, 0.25, 0.5, 0.75, 1.0]);
    assert_eq!(nums(&eval("step(0, 1, 0.5)").unwrap()), vec![0.0, 0.5, 1.0]);
    assert_eq!(nums(&eval("series(1, 2, 3) * 2 + 1").unwrap()), vec![3.0, 5.0, 7.0]);
    assert_eq!(nums(&eval("series(1, 2) + series(10, 20)").unwrap()), vec![11.0, 22.0]);
    assert_eq!(nums(&eval("-series(1, 2)").unwrap()), vec![-1.0, -2.0]);
    // Floor functions apply per element.
    let sq = nums(&eval("pow(series(1, 2, 3), 2)").unwrap());
    assert_eq!(sq, vec![1.0, 4.0, 9.0]);
    let s = nums(&eval("sinc(series(0, pi))").unwrap());
    assert!((s[0] - 1.0).abs() < 1e-12 && s[1].abs() < 1e-12);
    // Units ride along; dividing by one gives plain numbers.
    let nm = eval("range(400 nm, 700 nm, 4)").unwrap();
    assert_eq!(nm.as_series().unwrap().1, Dim::LENGTH);
    assert_eq!(nm.to_string(), "400 500 600 700 nm");
    assert_eq!(eval("range(400 nm, 700 nm, 4) / 1 nm").unwrap().as_series().unwrap().1, Dim::NONE);
    assert!(eval("range(400 nm, 700 nm, 4) + 1 mW").unwrap_err().contains("element by element"));
    assert!(eval("series(1, 2) + series(1, 2, 3)").unwrap_err().contains("different lengths"));
    // Reductions and reading.
    assert_eq!(eval("len(range(0, 1, 7))").unwrap(), Value::Number(7.0));
    assert_eq!(eval("max(series(3, 9, 4))").unwrap(), Value::Number(9.0));
    assert_eq!(eval("min(2, 5)").unwrap(), Value::Number(2.0), "two arguments still compare");
    assert_eq!(eval("sum(series(1, 2, 3))").unwrap(), Value::Number(6.0));
    assert_eq!(eval("at(series(5, 6, 7), 1)").unwrap(), Value::Number(6.0));
    assert_eq!(eval("at(series(5, 6, 7), 99)").unwrap(), Value::Number(7.0));
    assert_eq!(eval("interp(series(0, 10), series(0, 100), 2.5)").unwrap(), Value::Number(25.0));
    assert_eq!(nums(&eval("where(series(1, 2, 3) > 1.5, 1, 0)").unwrap()), vec![0.0, 1.0, 1.0]);
    // Nice ticks.
    assert_eq!(nums(&eval("ticks(0, 10, 5)").unwrap()), vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
    assert_eq!(nums(&eval("ticks(-0.13, 0.92, 5)").unwrap()), vec![0.0, 0.2, 0.4, 0.6, 0.8]);
    assert_eq!(eval("nice_hi(-0.13, 0.92, 5)").unwrap(), Value::Number(1.0));
    assert_eq!(eval("sig(0.211933828883, 3)").unwrap(), Value::Number(0.212));
    assert_eq!(eval("sig(123456, 2)").unwrap(), Value::Number(120000.0));
    assert_eq!(eval("nice_lo(-0.13, 0.92, 5)").unwrap(), Value::Number(-0.2));
    // A series condition is not one bool.
    assert!(eval("series(1, 2) > 1 ? 1 : 0").unwrap_err().contains("where"));
    // Literal round trip: a frozen series prints as an expression that parses back.
    let e = Expr::Lit(eval("range(1 mm, 3 mm, 3)").unwrap());
    assert_eq!(Expr::parse(&e.to_string()).unwrap().eval(&|_| None).unwrap(), eval("range(1 mm, 3 mm, 3)").unwrap());
}

#[test]
fn lambdas_parse_print_and_close_over_their_references() {
    // Parameters are locals; unknown bare names are still refused.
    assert!(Expr::parse("tau * 2").is_err());
    for text in ["x => x * 2", "(x, y) => hypot(x, y)", "map(series(1, 2), x => x + 1)", "f => f(2)"] {
        let e = Expr::parse(text).unwrap();
        assert_eq!(Expr::parse(&e.to_string()).unwrap(), e, "{text} → {e}");
    }
    assert_eq!(nums(&eval("map(series(1, 2, 3), x => x * x)").unwrap()), vec![1.0, 4.0, 9.0]);
    assert_eq!(nums(&eval("sample(x => 2 * x, 0, 1, 3)").unwrap()), vec![0.0, 1.0, 2.0]);
    assert_eq!(eval("((x, y) => x - y)(5, 2)").unwrap(), Value::Number(3.0));
    assert!(eval("map(series(1), (a, b) => a)").unwrap_err().contains("takes 2 arguments"));
    // A reference inside a lambda is a dependency of the binding that holds it.
    let slider: NodeId = "#3".parse().unwrap();
    let e = Expr::parse("x => x * #3.slider.value").unwrap();
    assert!(e.deps().contains(&expr::Leaf { node: slider, path: path("slider.value") }));
    // Evaluating closes it over the value then: a new value, a new function.
    let at = |v: f64| e.eval(&|_| Some(Value::Number(v))).unwrap();
    assert_ne!(at(2.0), at(3.0));
    let Value::Fn(f) = at(2.0) else { panic!("a function") };
    assert_eq!(f.apply(&[Value::Number(5.0)]).unwrap(), Value::Number(10.0));
    assert_eq!(f.to_string(), "x => x * 2");
    // An unresolved reference fails the lambda, not later calls.
    assert!(e.eval(&|_| None).is_err());
    // A function cannot be loaded as a constant.
    assert!(Value::from_json(&serde_json::json!({"fn": "x => x"})).is_err());
}

/// A helper's geometry (plot.md §2.1).
fn geom(text: &str) -> std::sync::Arc<Geometry> {
    match eval(text).unwrap() {
        Value::Geometry(g) => g,
        other => panic!("{text} gave {other:?}, not geometry"),
    }
}

/// The same contours as `svg` parses to, anchors within a hair: the path
/// helpers build what the path data they used to write gave.
fn same_as_svg(text: &str, svg: &str) {
    let (got, want) = (geom(text), Geometry::from_svg_path(svg).unwrap());
    assert_eq!(got.contours().len(), want.contours().len(), "{text} against {svg}");
    for (c, d) in got.contours().iter().zip(want.contours()) {
        assert_eq!((c.closed, c.anchors.len()), (d.closed, d.anchors.len()), "{text} against {svg}");
        for (x, y) in c.anchors.iter().zip(&d.anchors) {
            let near = |p: kurbo::Point, q: kurbo::Point| (p - q).hypot() < 1e-4;
            assert!(near(x.at, y.at) && near(x.at + x.inn, y.at + y.inn) && near(x.at + x.out, y.at + y.out), "{text} against {svg}: {x:?} {y:?}");
        }
    }
}

#[test]
fn path_helpers_build_geometry() {
    same_as_svg("points(series(0, 10, 20), series(0, 5, 0))", "M 0,0 10,5 20,0");
    // A non-finite sample breaks the line.
    same_as_svg("points(series(0, 1, 2, 3), series(0, 1 / 0, 2, 3))", "M 0,0 M 2,2 3,3");
    same_as_svg("polygon(series(0, 10, 10), series(0, 0, 10))", "M 0,0 L 10,0 L 10,10 Z");
    same_as_svg("segments(series(0, 10), 0, series(0, 10), 4)", "M 0,0 L 0,4 M 10,0 L 10,4");
    same_as_svg("line(0, 0, 10, 5)", "M 0,0 L 10,5");
    same_as_svg("smooth(series(0, 10, 20), series(0, 10, 0))", "M 0,0 C 1.6667,1.6667 6.6667,10 10,10 C 13.3333,10 18.3333,1.6667 20,0");
    same_as_svg("circles(series(5), series(5), 5)", "M 0,5 a 5,5 0 1,0 10,0 a 5,5 0 1,0 -10,0 Z");
    same_as_svg("bars(series(10), series(2), 8, 4)", "M 8,8 L 8,2 L 12,2 L 12,8 Z");
    same_as_svg("area(series(0, 10), series(2, 4), 10)", "M 0,10 L 0,2 L 10,4 L 10,10 Z");
    same_as_svg("arc(0, 0, 10, 0, pi / 2)", "M 10,0 A 10,10 0 0,1 0,10");
    same_as_svg("arc(0, 0, 10, pi / 2, 0)", "M 0,10 A 10,10 0 0,0 10,0");
    same_as_svg("arc(5, 5, 5, 0, 2 * pi)", "M 10,5 A 5,5 0 0,1 0,5 A 5,5 0 0,1 10,5");
    assert!(eval("points(range(1 mm, 2 mm, 2), series(0, 1))").unwrap_err().contains("plain numbers"));
    assert_eq!(eval("kind(line(0, 0, 1, 1))").unwrap(), Value::Str("geometry".into()));
    // Coordinates are not rounded.
    assert!((geom("line(0, 0.123456789, 1, 1)").contours()[0].anchors[0].at.y - 0.123456789).abs() < 1e-12);
    assert!(Geometry::from_svg_path("M 0 0 Q").is_err());
}

#[test]
fn plus_joins_paths() {
    same_as_svg("line(0, 0, 1, 1) + circles(series(5), series(5), 5)", "M 0,0 L 1,1 M 0,5 a 5,5 0 1,0 10,0 a 5,5 0 1,0 -10,0 Z");
    // Text beside a path is path data: '' is the empty path.
    same_as_svg("'' + line(0, 0, 1, 1) + ' '", "M 0,0 L 1,1");
    same_as_svg("'M 5 5 L 6 6' + line(0, 0, 1, 1)", "M 5 5 L 6 6 M 0,0 L 1,1");
    // A branch that picks '' gives text, which path.d parses as the empty path.
    assert_eq!(eval("true ? '' : line(0, 0, 1, 1)").unwrap(), Value::Str(String::new()));
    // Text that is not path data on its own is an error naming it.
    assert!(eval("'M ' + points(series(0, 1), series(0, 1))").unwrap_err().contains("not SVG path data"));
    assert!(eval("line(0, 0, 1, 1) + 3").unwrap_err().contains("joins only"));
    // Text joined to text is still text.
    assert_eq!(eval("'M 0 0' + ' L 1 1'").unwrap(), Value::Str("M 0 0 L 1 1".into()));
}

#[test]
fn colours_from_expressions() {
    assert_eq!(eval("rgb(255, 0, 0)").unwrap(), Value::Color([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(eval("hsl(120, 100, 50)").unwrap(), Value::Color([0.0, 1.0, 0.0, 1.0]));
    assert_eq!(eval("mix(rgb(0, 0, 0), rgb(255, 255, 255), 0.5)").unwrap(), Value::Color([0.5, 0.5, 0.5, 1.0]));
    let Value::Color(c) = eval("spectrum(650 nm)").unwrap() else { panic!() };
    assert!(c[0] > 0.9 && c[1] < 0.1 && c[2] < 0.1, "{c:?}");
    // A quoted word in either style joins as text.
    assert_eq!(eval("'λ = ' + fmt(550 nm, 'nm', 0)").unwrap(), Value::Str("λ = 550 nm".into()));
}

/// A slider, and a path whose `d` is bound to a curve over it: moving the
/// slider redraws the path; a constant `d` written as path data parses; a
/// bound path refuses contour children.
#[test]
fn a_path_bound_to_path_data_follows_its_inputs() {
    let mut store = Store::new();
    let page = crate::page::page(&mut store);
    let ids = store.authored().next_ids(2);
    let (slider, curve) = (ids[0], ids[1]);
    let mut sl = Slider::default();
    sl.value = Slot::Const(Value::Number(1.0));
    let mut d = PathShape::default();
    d.d = Slot::Bound(Expr::parse(&format!("points(range(0, 100, 11), {slider}.slider.value * 10 * sin(range(0, 100, 11) / 10))")).unwrap());
    let k0 = OrderKey::first();
    let k1 = OrderKey::after(&k0);
    store
        .apply(tx(
            "draw",
            vec![
                Op::Create { id: slider, ty: ty("slider"), parent: Some(page), order: k0, facets: vec![Transform2d::default().wrap(), sl.wrap()] },
                Op::Create { id: curve, ty: ty("path"), parent: Some(page), order: k1.clone(), facets: vec![Transform2d::default().wrap(), d.wrap()] },
            ],
        ))
        .unwrap();
    assert!(contour::bound(store.tree(), curve));
    let height = |store: &Store| contour::geometry(store, curve).bounds().height();
    let h1 = height(&store);
    assert_eq!(contour::geometry(&store, curve).anchor_count(), 11);
    store.apply(tx("taller", vec![Op::Set { id: slider, path: path("slider.value"), slot: Slot::Const(Value::Number(2.0)) }])).unwrap();
    let h2 = height(&store);
    assert!((h2 - 2.0 * h1).abs() < 1e-3, "{h1} → {h2}");
    // Path data that does not parse is a binding error, not a crash.
    store.apply(tx("bad", vec![Op::Set { id: curve, path: path("path.d"), slot: Slot::Bound(Expr::parse("'M 0 0 Q'").unwrap()) }])).unwrap();
    assert!(store.reactive().errors.keys().any(|l| l.node == curve), "{:?}", store.reactive().errors);
    // A constant `d` written as text is parsed into geometry.
    let mut text = serde_json::Map::new();
    text.insert("d".into(), serde_json::json!("M 0 0 L 30 0 L 30 30 Z"));
    let facet = Facet::from_json(FacetKind::PathShape, &serde_json::Value::Object(text)).unwrap();
    let fixed = store.authored().next_id();
    store.apply(tx("fixed", vec![Op::Create { id: fixed, ty: ty("path"), parent: Some(page), order: OrderKey::after(&k1), facets: vec![Transform2d::default().wrap(), facet] }])).unwrap();
    let g = contour::packed(store.tree(), fixed).unwrap();
    assert_eq!((g.anchor_count(), g.contours()[0].closed), (3, true));
    // A bound path cannot also hold contour children.
    let contour = store.authored().next_id();
    let err = store.apply(tx("mixed", vec![Op::Create { id: contour, ty: ty("contour"), parent: Some(curve), order: OrderKey::first(), facets: vec![] }]));
    assert!(err.is_err());
}

/// What no binding may do to the engine: recurse without end, or do
/// unbounded work through nested functions.
#[test]
fn runaway_functions_fail_instead_of_hanging() {
    assert!(eval("(f => f(f))(f => f(f))").unwrap_err().contains("deep"));
    let e = eval("sum(map(range(0, 1, 100000), x => sum(range(0, x, 3000))))").unwrap_err();
    assert!(e.contains("too much work"), "{e}");
    // An ordinary nested map is well inside the budget.
    assert_eq!(nums(&eval("map(range(1, 3, 3), x => sum(range(0, x, 10)))").unwrap()).len(), 3);
    // And each binding starts a fresh budget.
    for _ in 0..3 {
        assert!(eval("sum(range(0, 1, 100000)) + sum(range(0, 1, 100000))").is_ok());
    }
}

#[test]
fn an_empty_area_draws_nothing() {
    assert!(geom("area(range(0, 1, 0), range(0, 1, 0), range(0, 1, 0))").is_empty());
}

/// `Z` then `M`: the pen left at the first subpath's start is not a contour.
#[test]
fn closed_subpaths_leave_no_stray_points() {
    let g = Geometry::from_svg_path("M0 0 L10 0 L10 10 Z M20 20 L30 20 L30 30 Z").unwrap();
    assert_eq!(g.contours().iter().map(|c| (c.closed, c.anchors.len())).collect::<Vec<_>>(), vec![(true, 3), (true, 3)]);
    let open_after = Geometry::from_svg_path("M0 0 L10 0 L10 10 Z L5 5").unwrap();
    assert_eq!(open_after.contours().len(), 2, "a segment after Z starts from the pen");
}

/// NaN (a break in a line, an unset input) and infinities survive a save.
#[test]
fn non_finite_numbers_round_trip_through_json() {
    for v in [Value::Number(f64::NAN), Value::Number(f64::INFINITY), Value::series(vec![1.0, f64::NAN, f64::NEG_INFINITY], Dim::LENGTH)] {
        let text = serde_json::to_string(&v).unwrap();
        let back = Value::from_json(&serde_json::from_str(&text).unwrap()).unwrap();
        assert_eq!(format!("{back:?}"), format!("{v:?}"), "{text}");
    }
}
