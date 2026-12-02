//! Tests and benchmarks for the register bytecode VM and compiled Rust floor
//! (`plans/specs/formula-vm.md`).

use iron_document::expr::{Expr, Leaf};
use iron_document::facet::LeafPath;
use iron_document::units::Dim;
use iron_document::value::Value;
use iron_document::vm;
use std::sync::Arc;
use std::time::Instant;

fn ev(src: &str) -> Result<Value, String> {
    Expr::parse(src).map_err(|e| e.to_string())?.eval(&|_| None).map_err(|e| e.to_string())
}

fn num(src: &str) -> f64 {
    ev(src).unwrap_or_else(|e| panic!("{src}: {e}")).as_f64().unwrap_or_else(|| panic!("{src} not number"))
}

fn close(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps, "{a} != {b} (tol {eps})");
}

#[test]
fn value_size_stays_compact() {
    assert!(std::mem::size_of::<Value>() <= 32, "Value grew to {} bytes", std::mem::size_of::<Value>());
}

#[test]
fn every_floor_name_compiles_without_unknown_error() {
    for &name in iron_document::expr::floor::NAMES {
        let src = format!("{name}()");
        let e = Expr::parse(&src).unwrap_or_else(|err| panic!("{src}: {err}"));
        if let Err(err) = e.eval(&|_| None) {
            assert!(!matches!(err, iron_document::expr::EvalError::UnknownFunction(_)), "{name} was UnknownFunction: {err}");
        }
    }
}

#[test]
fn list_and_record_combinators() {
    assert_eq!(ev("min(list(5, 2, 9, 2))").unwrap(), Value::Number(2.0));
    assert_eq!(ev("max(list(5, 2, 9, 2))").unwrap(), Value::Number(9.0));
    assert_eq!(ev("min(list('pear', 'apple', 'fig'))").unwrap(), Value::Str("apple".into()));
    assert!(ev("min(list())").is_err());

    let recs = "list(record(id: 'a', v: 30), record(id: 'b', v: 10), record(id: 'c', v: 20))";
    assert_eq!(ev(&format!("min_by({recs}, r => r.v).id")).unwrap(), Value::Str("b".into()));
    assert_eq!(ev(&format!("max_by({recs}, r => r.v).id")).unwrap(), Value::Str("a".into()));
    assert_eq!(num(&format!("argmin({recs}, r => r.v)")), 1.0);
    assert_eq!(num(&format!("argmax({recs}, r => r.v)")), 0.0);
    assert_eq!(num("argmin(series(4, 1, 3, 1))"), 1.0);
    assert_eq!(num("argmax(series(4, 1, 9, 3))"), 2.0);

    // Short-circuiting predicates and find.
    assert_eq!(ev("any(series(1, 2, 3), x => x == 2)").unwrap(), Value::Bool(true));
    assert_eq!(ev("any(series(1, 2, 3), x => x > 5)").unwrap(), Value::Bool(false));
    assert_eq!(ev("all(series(2, 4, 6), x => x % 2 == 0)").unwrap(), Value::Bool(true));
    assert_eq!(ev("all(series(2, 3, 6), x => x % 2 == 0)").unwrap(), Value::Bool(false));
    assert_eq!(ev(&format!("find({recs}, r => r.v < 25).id")).unwrap(), Value::Str("b".into()));
    assert_eq!(ev(&format!("find({recs}, r => r.v > 99, 'none')")).unwrap(), Value::Str("none".into()));
    assert!(ev(&format!("find({recs}, r => r.v > 99)")).is_err());

    // Fold, flat_map, flatten.
    assert_eq!(num("fold(series(1, 2, 3, 4), 10, (acc, x) => acc + x)"), 20.0);
    assert_eq!(ev("flat_map(series(1, 2, 3), x => series(x, x * 10))").unwrap(), Value::series(vec![1.0, 10.0, 2.0, 20.0, 3.0, 30.0], Dim::NONE));
    assert_eq!(ev("flatten(list(list(1, 2), series(3, 4)))").unwrap(), Value::list(vec![Value::Number(1.0), Value::Number(2.0), Value::Number(3.0), Value::Number(4.0)]));

    // Slice (positive, negative, clamped) & reverse on both series and lists.
    assert_eq!(ev("slice(series(10, 20, 30, 40), 1)").unwrap(), Value::series(vec![20.0, 30.0, 40.0], Dim::NONE));
    assert_eq!(ev("slice(series(10, 20, 30, 40), 1, -1)").unwrap(), Value::series(vec![20.0, 30.0], Dim::NONE));
    assert_eq!(ev("slice(series(1 m, 2 m, 3 m), -2)").unwrap(), Value::series(vec![2.0, 3.0], Dim::LENGTH));
    assert_eq!(ev("reverse(series(1, 2, 3))").unwrap(), Value::series(vec![3.0, 2.0, 1.0], Dim::NONE));
    assert_eq!(ev("reverse(list('a', 'b', 'c'))").unwrap(), Value::list(vec![Value::Str("c".into()), Value::Str("b".into()), Value::Str("a".into())]));

    // Merge updates fields while keeping sorted canonical order.
    let m = ev("merge(record(x: 1, y: 2, label: 'old'), record(y: 9, clear: 5))").unwrap();
    assert_eq!(m.field("x"), Some(&Value::Number(1.0)));
    assert_eq!(m.field("y"), Some(&Value::Number(9.0)));
    assert_eq!(m.field("label"), Some(&Value::Str("old".into())));
    assert_eq!(m.field("clear"), Some(&Value::Number(5.0)));
}

#[test]
fn series_numeric_kernels() {
    assert_eq!(ev("fill(0, 4)").unwrap(), Value::series(vec![0.0; 4], Dim::NONE));
    assert_eq!(ev("fill(2 m, 3)").unwrap(), Value::series(vec![2.0; 3], Dim::LENGTH));
    assert_eq!(ev("fill('ok', 2)").unwrap(), Value::list(vec![Value::Str("ok".into()), Value::Str("ok".into())]));

    assert_eq!(ev("cumsum(series(1 m, 2 m, 3 m))").unwrap(), Value::series(vec![1.0, 3.0, 6.0], Dim::LENGTH));
    assert_eq!(ev("diff(series(1 m, 4 m, 9 m))").unwrap(), Value::series(vec![3.0, 5.0], Dim::LENGTH));
    assert_eq!(ev("diff(series(5))").unwrap(), Value::series(Vec::<f64>::new(), Dim::NONE));

    assert_eq!(ev("dot(series(1 m, 2 m, 3 m), series(4 N, 5 N, 6 N))").unwrap(), Value::quantity(32.0, Dim::LENGTH.mul(Dim([1, 1, -2, 0, 0, 0, 0]))));
    // Integral of sin(x) on [0, pi] ≈ 2.
    close(num("with(xs = range(0, pi, 401), integrate(xs, sin(xs)))"), 2.0, 1e-4);
    // Unit-checked integral: 3 m/s over 4 s = 12 m.
    let dist = ev("integrate(range(0 s, 4 s, 5), fill(3 m/s, 5))").unwrap();
    let (si, dim) = dist.as_quantity().unwrap();
    close(si, 12.0, 1e-12);
    assert_eq!(dim, Dim::LENGTH);
}

#[test]
fn solvers_minimize_maximize_and_solve_root() {
    let r = ev("minimize(x => (x - 3) * (x - 3) + 1, -10, 10)").unwrap();
    close(r.field("x").unwrap().as_f64().unwrap(), 3.0, 1e-6);
    close(r.field("value").unwrap().as_f64().unwrap(), 1.0, 1e-9);

    // Multi-modal: global max is at x = 7, local max at x = 1.
    let m = ev("maximize(x => exp(-(x - 1) * (x - 1)) + 2 * exp(-(x - 7) * (x - 7)), 0, 10)").unwrap();
    close(m.field("x").unwrap().as_f64().unwrap(), 7.0, 1e-6);
    close(m.field("value").unwrap().as_f64().unwrap(), 2.0, 1e-8);

    // Preserves physical units on input and output.
    let q = ev("minimize(x => (x - 5 mm) * (x - 5 mm), 0 mm, 10 mm)").unwrap();
    let (qx, dx) = q.field("x").unwrap().as_quantity().unwrap();
    close(qx, 5e-3, 1e-9);
    assert_eq!(dx, Dim::LENGTH);
    let (_, dy) = q.field("value").unwrap().as_quantity().unwrap();
    assert_eq!(dy, Dim::LENGTH.pow(2));

    // Kepler's equation: E - 0.5*sin(E) = 1.0.
    let root = num("solve_root(E => E - 0.5 * sin(E) - 1, 0, pi)");
    close(root - 0.5 * root.sin() - 1.0, 0.0, 1e-10);

    // No sign change -> NaN (not an error).
    assert!(num("solve_root(x => x * x + 1, -5, 5)").is_nan());
}

#[test]
fn geometry_and_pattern_helpers() {
    let g = ev("grid(3, 2, 10, 20, 0.5)").unwrap();
    assert_eq!(g.len(), Some(6));
    let Value::List(items) = g else { panic!("list") };
    assert_eq!(items[0].field("x"), Some(&Value::Number(0.0)));
    assert_eq!(items[0].field("y"), Some(&Value::Number(0.0)));
    assert_eq!(items[3].field("row"), Some(&Value::Number(1.0)));
    assert_eq!(items[3].field("x"), Some(&Value::Number(5.0)));
    assert_eq!(items[3].field("y"), Some(&Value::Number(20.0)));

    close(num("dist_seg(5, 3, 0, 0, 10, 0)"), 3.0, 1e-12);
    close(num("dist_seg(13, 4, 0, 0, 10, 0)"), 5.0, 1e-12);
    assert_eq!(ev("dist_seg(series(5, 13), series(3, 4), 0, 0, 10, 0)").unwrap(), Value::series(vec![3.0, 5.0], Dim::NONE));

    close(num("path_len(line(0, 0, 30, 40))"), 50.0, 1e-6);
    let mid = ev("path_at(line(0, 0, 30, 40), 0.5)").unwrap();
    close(mid.field("x").unwrap().as_f64().unwrap(), 15.0, 1e-6);
    close(mid.field("y").unwrap().as_f64().unwrap(), 20.0, 1e-6);
    close(num("path_tangent(line(0, 0, 10, 10), 0.5)"), std::f64::consts::FRAC_PI_4, 1e-6);
    // Semicircle of radius 10: length = 10 * pi.
    close(num("path_len(arc(0, 0, 10, 0, pi))"), 10.0 * std::f64::consts::PI, 0.05);
}

#[test]
fn nested_closures_shadowing_and_limits() {
    // 3-level nested capture & `with` shadowing.
    assert_eq!(num("with(a = 10, f = x => with(a = x + 1, g = y => a + y, g(5)), f(20) + a)"), 36.0);
    // Recursion hits MAX_DEPTH cleanly without stack overflow.
    assert!(ev("(f => f(f))(f => f(f))").unwrap_err().contains("nested more than"));
    // Excessive work hits MAX_WORK cleanly.
    assert!(ev("map(range(0, 1, 5000), x => range(0, 1, 5000))").unwrap_err().contains("too much work"));
}

#[test]
fn vias_clearance_solver_parity_and_speed() {
    // Build the exact lattice/signal/obstacle inputs from `vias-chat` (#5, #32, #6d, #6f).
    let leaf = |id: &str| Leaf { node: id.parse().unwrap(), path: LeafPath::new(iron_document::facet::FacetKind::Let, "value").unwrap() };
    let cells = ev("filter(map(range(0, 199, 200), i => with(j = round(i), record(id: j, c: j % 20 - 1, r: floor(j / 20) - 4))), p => (p.c + p.r + 10) % 2 == 0)").unwrap();
    let gnd = Expr::parse("map(#5.let.value, p => record(id: p.id, x: 80 + 68 * p.c, y: 672 + 118 * p.r, r: 36))")
        .unwrap()
        .eval(&|l| (l == leaf("#5")).then(|| cells.clone()))
        .unwrap();
    // 49 signals matching vias-chat's variant scale.
    let sigs = Expr::parse(
        "map(filter(#5.let.value, p => with(cm = (p.c + 6) % 6, (p.r + 10) % 2 == 0 ? cm == 0 : cm == 3)), p => with(k = floor(p.c / 3), rr = p.r - k % 2, x = 80 + 68 * p.c, y = 672 + 118 * p.r, record(id: p.id, x: x, y: y, isnew: 0 > rr, label: '', vx: x + 28, vy: y - 50, gx: x + 68, gy: y + 40)))",
    )
    .unwrap()
    .eval(&|l| (l == leaf("#5")).then(|| cells.clone()))
    .unwrap();
    let read = |l: Leaf| -> Option<Value> {
        if l == leaf("#32") { Some(sigs.clone()) }
        else if l == leaf("#60") { Some(gnd.clone()) }
        else if l == leaf("#61") { Some(Value::Number(200.0)) }
        else { None }
    };

    // 1. Original `#6e` style (sort_by + 181 samples + 10-field manual record copy).
    let orig_src = "map(#32.let.value, s => with(flat = s.y == #61.let.value, near = concat(filter(#60.let.value, o => abs(o.x - s.vx) < 170 && o.y > s.y - 300 && o.y < s.y + 80), filter(list(record(x: s.x + 136, y: s.y, r: 36), record(x: s.x + 68, y: s.y - 118, r: 36)), o => flat)), gap = (o, y) => hypot(s.vx - o.x, y - o.y) - o.r, pts = map(range(s.y - 120, s.y - 30, 181), y => record(y: y, c: gap(first(sort_by(near, o => gap(o, y))), y))), top = first(sort_by(pts, p => -p.c)), record(id: s.id, x: s.x, y: s.y, isnew: s.isnew, label: s.label, vx: s.vx, vy: top.y, gx: s.gx, gy: s.gy, clear: top.c - 13)))";
    // 2. Same 181-point search rewritten with `min_by`, `max_by`, and `merge`.
    let minby_src = "map(#32.let.value, s => with(flat = s.y == #61.let.value, near = concat(filter(#60.let.value, o => abs(o.x - s.vx) < 170 && o.y > s.y - 300 && o.y < s.y + 80), filter(list(record(x: s.x + 136, y: s.y, r: 36), record(x: s.x + 68, y: s.y - 118, r: 36)), o => flat)), gap = (o, y) => hypot(s.vx - o.x, y - o.y) - o.r, pts = map(range(s.y - 120, s.y - 30, 181), y => record(y: y, c: gap(min_by(near, o => gap(o, y)), y))), top = max_by(pts, p => p.c), merge(s, record(vy: top.y, clear: top.c - 13))))";
    // 3. Using `maximize` + `min_by` + `merge` (no 181-sample brute force).
    let opt_src = "map(#32.let.value, s => with(flat = s.y == #61.let.value, near = concat(filter(#60.let.value, o => abs(o.x - s.vx) < 170 && o.y > s.y - 300 && o.y < s.y + 80), filter(list(record(x: s.x + 136, y: s.y, r: 36), record(x: s.x + 68, y: s.y - 118, r: 36)), o => flat)), gap = (o, y) => hypot(s.vx - o.x, y - o.y) - o.r, top = maximize(y => gap(min_by(near, o => gap(o, y)), y), s.y - 120, s.y - 30), merge(s, record(vy: top.x, clear: top.value - 13))))";

    let p1 = Arc::new(vm::compile(&Expr::parse(orig_src).unwrap()));
    let p2 = Arc::new(vm::compile(&Expr::parse(minby_src).unwrap()));
    let p3 = Arc::new(vm::compile(&Expr::parse(opt_src).unwrap()));

    let t0 = Instant::now();
    let (v1, w1) = vm::eval_program_counted(&p1, &read, None).unwrap();
    let ms1 = t0.elapsed().as_secs_f64() * 1000.0;

    let t0 = Instant::now();
    let (v2, w2) = vm::eval_program_counted(&p2, &read, None).unwrap();
    let ms2 = t0.elapsed().as_secs_f64() * 1000.0;

    let t0 = Instant::now();
    let (v3, w3) = vm::eval_program_counted(&p3, &read, None).unwrap();
    let ms3 = t0.elapsed().as_secs_f64() * 1000.0;

    eprintln!("vias #6e (VM): orig={ms1:.2} ms ({w1} work), min_by={ms2:.2} ms ({w2} work), maximize={ms3:.2} ms ({w3} work)");
    assert_eq!(v1, v2, "min_by + merge must match original sort_by result exactly");

    let (Value::List(a), Value::List(b)) = (&v1, &v3) else { panic!("lists") };
    assert_eq!(a.len(), b.len());
    for (r1, r3) in a.iter().zip(b.iter()) {
        let c1 = r1.field("clear").unwrap().as_f64().unwrap();
        let c3 = r3.field("clear").unwrap().as_f64().unwrap();
        assert!(c3 >= c1 - 0.1, "maximize ({c3}) should match or beat 181-grid ({c1})");
    }
}
