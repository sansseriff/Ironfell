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
    assert!(
        std::mem::size_of::<iron_document::geometry::Geometry>() <= 48,
        "Geometry grew to {} bytes",
        std::mem::size_of::<iron_document::geometry::Geometry>()
    );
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

    close(num("path_len(points(series(0, 30), series(0, 40)))"), 50.0, 1e-6);
    let mid = ev("path_at(points(series(0, 30), series(0, 40)), 0.5)").unwrap();
    close(mid.field("x").unwrap().as_f64().unwrap(), 15.0, 1e-6);
    close(mid.field("y").unwrap().as_f64().unwrap(), 20.0, 1e-6);
    close(num("path_tangent(points(series(0, 10), series(0, 10)), 0.5)"), std::f64::consts::FRAC_PI_4, 1e-6);
    // Semicircle of radius 10: length = 10 * pi.
    close(num("path_len('M 10 0 A 10 10 0 0 1 -10 0')"), 10.0 * std::f64::consts::PI, 0.05);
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

    let p1 = Arc::new(vm::compile(&Expr::parse(orig_src).unwrap()).unwrap());
    let p2 = Arc::new(vm::compile(&Expr::parse(minby_src).unwrap()).unwrap());
    let p3 = Arc::new(vm::compile(&Expr::parse(opt_src).unwrap()).unwrap());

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

#[test]
fn compiler_limits_return_error_not_panic() {
    // Wide call exceeding u16 argument/register limit returns Err cleanly.
    let args: Vec<Expr> = (0..66_000).map(|i| Expr::Lit(Value::Number(i as f64))).collect();
    let wide = Expr::Call("list".into(), args);
    let err = vm::compile(&wide).unwrap_err();
    assert!(err.to_string().contains("formula too large"), "unexpected error: {err}");
    // -0.0 and +0.0 stay distinct in constant pool.
    assert_eq!(num("with(a = 0.0, b = -0.0, 1 / a == 1 / b ? 1 : 0)"), 0.0);
}

#[test]
fn closures_are_strictly_closed_and_equality_is_exact_and_transitive() {
    // 1. Cross-binding `deref` inside a closure must NOT read the caller's resolver.
    let target: iron_document::id::NodeId = "#7".parse().unwrap();
    let target_w = Leaf { node: target, path: LeafPath::new(iron_document::facet::FacetKind::Size, "w").unwrap() };
    let fn_leaf = Leaf { node: "#8".parse().unwrap(), path: LeafPath::new(iron_document::facet::FacetKind::Let, "value").unwrap() };
    let maker = Expr::parse("n => deref(n, 'size.w', -1)").unwrap();
    let closure = maker.eval(&|_| None).unwrap();
    let caller = Expr::parse("#8.let.value(#7)").unwrap();
    let out = caller
        .eval(&|l| {
            if l == fn_leaf {
                Some(closure.clone())
            } else if l == target_w {
                Some(Value::Number(42.0))
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(out, Value::Number(-1.0), "closure deref must stay closed and use fallback");

    // 2. Transitivity across same-program and cross-program identical lambdas.
    assert_eq!(ev("with(f = x => x + 1, g = x => x + 1, f == g)").unwrap(), Value::Bool(true));
    let a = ev("x => x + 1").unwrap();
    let b = ev("x => x + 1").unwrap();
    assert_eq!(a, b);

    // 3. Structural equality distinguishes Str vs Enum and distinct Geometry captures.
    let p_str = Expr::parse("x => #8.let.value").unwrap();
    let c_str = p_str.eval(&|l| (l == fn_leaf).then(|| Value::Str("a".into()))).unwrap();
    let c_enum = p_str.eval(&|l| (l == fn_leaf).then(|| Value::Enum("a".into()))).unwrap();
    assert_ne!(c_str, c_enum);

    let g1 = ev("points(series(0, 10), series(0, 0))").unwrap();
    let g2 = ev("points(series(0, 0), series(0, 20))").unwrap();
    let cg1 = Expr::parse("x => #8.let.value").unwrap().eval(&|l| (l == fn_leaf).then(|| g1.clone())).unwrap();
    let cg2 = Expr::parse("x => #8.let.value").unwrap().eval(&|l| (l == fn_leaf).then(|| g2.clone())).unwrap();
    assert_ne!(cg1, cg2, "distinct Geometry captures must not compare equal");

    // 4. Multi-level leaf and token captures.
    let mut toks = std::collections::BTreeMap::new();
    toks.insert("k".to_owned(), target_w);
    let prog = Arc::new(vm::compile(&Expr::parse("with(f = a => b => c => a + b + c + #7.size.w + @k, f(1)(2)(3))").unwrap()).unwrap());
    let val = vm::eval_program(&prog, &|l| (l == target_w).then(|| Value::Number(10.0)), Some(&toks)).unwrap();
    assert_eq!(val, Value::Number(26.0));
}

#[test]
fn solver_edge_cases_nan_scales_and_units() {
    // NaN endpoints / domain edges return NaN, never a bogus finite root.
    assert!(num("solve_root(x => sqrt(x), -1, 4)").is_nan());
    assert!(num("solve_root(x => sqrt(x) - 1, -5, -1)").is_nan());
    assert!(num("solve_root(x => x * x - 2, 0, 0 / 0)").is_nan());
    // Domain edge where valid interior DOES cross zero still finds the root.
    close(num("solve_root(x => sqrt(x) - 1, -1, 4)"), 1.0, 1e-9);
    // Tiny residuals (below 1e-154) must not underflow sign checks.
    close(num("solve_root(x => pow(10, -200) * (x - 0.37), 0, 1)"), 0.37, 1e-10);
    // Picometer SI scale refines accurately instead of exiting on iteration 0.
    let (r_pm, d_pm) = ev("solve_root(x => x - 3.7 pm, 1 pm, 10 pm)").unwrap().as_quantity().unwrap();
    assert_eq!(d_pm, Dim::LENGTH);
    close(r_pm, 3.7e-12, 1e-21);
    let opt_pm = ev("minimize(x => (x - 4.2 pm) * (x - 4.2 pm), 1 pm, 10 pm)").unwrap();
    let (x_pm, dx_pm) = opt_pm.field("x").unwrap().as_quantity().unwrap();
    assert_eq!(dx_pm, Dim::LENGTH);
    close(x_pm, 4.2e-12, 1e-19);
    // Mixed output units are rejected by both solvers.
    assert!(ev("solve_root(x => x < 0.5 ? 1 m : 1 s, 0, 1)").is_err());
    assert!(ev("minimize(x => x < 0.5 ? 1 m : 1 s, 0, 1)").is_err());
    // Optional 4th arg `n` for denser coarse scan.
    let fine = ev("maximize(x => sin(x * 10) - (x - 0.8) * (x - 0.8), 0, 2, 65)").unwrap();
    assert!(fine.field("value").unwrap().as_f64().unwrap() > 0.98);
    // Non-finite bounds and all-NaN / all-+inf objectives.
    assert!(ev("minimize(x => x, 0 / 0, 1)").unwrap().field("x").unwrap().as_f64().unwrap().is_nan());
    assert!(ev("minimize(x => 0 / 0, 0, 1)").unwrap().field("value").unwrap().as_f64().unwrap().is_nan());
    assert_eq!(ev("minimize(x => 1 / 0, 0, 1)").unwrap().field("value").unwrap().as_f64().unwrap(), f64::INFINITY);

    // Wide bracket precision (`[0, 1e6]` and shifted `[1e16, 1e16+4]` exact midpoint),
    // high-dynamic-range Shockley diode bracket, and extreme overflow-safe bounds.
    close(num("solve_root(x => x * x - 2, 0, pow(10, 6))"), 2.0f64.sqrt(), 1e-11);
    assert_eq!(num("solve_root(x => x - 10000000000000002, 10000000000000000, 10000000000000004)"), 10000000000000002.0);
    let vd = num("solve_root(v => pow(10, -12) * (exp(v / 0.026) - 1) - 0.01, 0, 1.5)");
    assert!(vd.is_finite());
    close(1e-12 * ((vd / 0.026).exp() - 1.0) - 0.01, 0.0, 1e-9);
    close(num("solve_root(x => x, -pow(10, 308), pow(10, 308))"), 0.0, 1e-10);
    let min_wide = ev("minimize(x => abs(x), -pow(10, 308), pow(10, 308))").unwrap();
    assert!(min_wide.field("x").unwrap().as_f64().unwrap().is_finite());
    // Dimension exponent overflow (including -128i8 negation and unit parsing) returns Err, never panics.
    assert!(ev("pow(1 m * 1 m, 100)").is_err());
    assert!(ev("pow(series(1 m * 1 m), 100)").is_err());
    assert!(ev("unit_of(pow(1 m * 1 m, -64))").is_err());
    assert!(ev("in_unit(1, 'm127*m')").is_err());
    assert!(ev("in_unit(1, 'J^64')").is_err());
}

#[test]
fn geometry_list_and_work_edge_cases() {
    // Zero-length leading/middle/trailing segments are skipped by path_at / path_tangent.
    let mid = ev("path_at('M 0 0 L 0 0 L 100 0 L 100 0', 0.5)").unwrap();
    close(mid.field("x").unwrap().as_f64().unwrap(), 50.0, 1e-4);
    close(mid.field("y").unwrap().as_f64().unwrap(), 0.0, 1e-4);
    close(num("path_tangent('M 0 0 L 0 0 L 100 0 L 100 0', 1.0)"), 0.0, 1e-6);
    assert!(ev("path_at('M 0 0 L 100 0', 0 / 0)").unwrap().field("x").unwrap().as_f64().unwrap().is_nan());
    close(ev("path_at('M 0 0 L 100 0', 1 / 0)").unwrap().field("x").unwrap().as_f64().unwrap(), 100.0, 1e-4);

    // dist_seg handles extreme magnitudes without dx*dx overflow/underflow and NaN endpoints without panicking.
    close(num("dist_seg(0, 3 * pow(10, 200), 0, 0, 4 * pow(10, 200), 0)"), 3e200, 1e188);
    close(num("dist_seg(0, 3 * pow(10, -200), 0, 0, 4 * pow(10, -200), 0)"), 3e-200, 1e-212);
    assert!(num("dist_seg(0, 0, 0, 0, 0 / 0, 1)").is_nan());
    let Value::Series { data: nan_ds, .. } = ev("dist_seg(series(0, 1), 0, 0, 0, series(0 / 0, 1), 0)").unwrap() else { panic!("series") };
    assert!(nan_ds[0].is_nan());
    close(nan_ds[1], 0.0, 1e-12);

    // Cubic with collapsed endpoint handle still yields a finite limiting tangent;
    // tiny trailing segment after a huge segment still reaches the true endpoint at t = 1.
    close(num("path_tangent('M 0 0 C 0 0 10 0 10 10', 0)"), 0.0, 1e-6);
    close(num("path_tangent('M 0 0 C 0 10 10 10 10 10', 1)"), 0.0, 1e-6);
    close(ev("path_at('M0 0 H1e17 V1', 1)").unwrap().field("y").unwrap().as_f64().unwrap(), 1.0, 1e-6);

    // Leading NaN never wins in list/series extrema; all-NaN series returns NaN; mixed units error; mixed-type sort_by is transitive.
    assert_eq!(num("min(list(0 / 0, 5, 2))"), 2.0);
    assert_eq!(num("max(list(0 / 0, 5, 2))"), 5.0);
    assert!(num("min(series(0 / 0, 0 / 0))").is_nan());
    assert!(num("max(series(0 / 0, 0 / 0))").is_nan());
    assert_eq!(num("argmin(series(0 / 0, 5, 2))"), 2.0);
    assert_eq!(num("argmax(series(0 / 0, 5, 2))"), 1.0);
    assert_eq!(num("min_by(list(record(v: 0 / 0), record(v: 5), record(v: 2)), r => r.v).v"), 2.0);
    assert!(ev("min(list(5 m, 1 s))").is_err());
    assert!(ev("min_by(list(1 m, 2 s), x => x)").is_err());
    assert_eq!(ev("len(sort_by(list(3, 0 / 0, 1, 2), x => x))").unwrap(), Value::Number(4.0));
    assert_eq!(ev("sort_by(list('15', 10, 2, '2'), x => x)").unwrap(), Value::list(vec![Value::Number(2.0), Value::Number(10.0), Value::Str("15".into()), Value::Str("2".into())]));

    // O(n) unique on large Series handles 10k items cleanly; mixed List charges comparison work.
    assert_eq!(ev("len(unique(range(0, 1, 10000)))").unwrap(), Value::Number(10000.0));
    assert!(ev("unique(map(range(0, 1, 3500), x => record(v: x)))").unwrap_err().contains("too much work"));

    // slice bounds with ±inf and empty-series arity/unit validation.
    assert_eq!(ev("slice(series(1, 2, 3), 0, 1 / 0)").unwrap(), Value::series(vec![1.0, 2.0, 3.0], Dim::NONE));
    assert_eq!(ev("slice(series(1, 2, 3), -1 / 0, 2)").unwrap(), Value::series(vec![1.0, 2.0], Dim::NONE));
    assert!(ev("sin(series(), 1, 2)").is_err());
    assert!(ev("sin(range(0 m, 1 m, 0))").is_err());
    assert_eq!(ev("abs(range(0 m, 1 m, 0))").unwrap(), Value::series(Vec::<f64>::new(), Dim::LENGTH));
    assert_eq!(ev("len(grid(0, 100000, 10, 10))").unwrap(), Value::Number(0.0));

    // Vectorized path_at / path_tangent on series + cached O(log S) lookup on large paths.
    let pts = ev("path_at(points(series(0, 100), series(0, 0)), series(0, 0.25, 0.5, 1))").unwrap();
    assert_eq!(pts.len(), Some(4));
    let Value::List(p_items) = pts else { panic!("list") };
    close(p_items[1].field("x").unwrap().as_f64().unwrap(), 25.0, 1e-4);
    close(p_items[2].field("x").unwrap().as_f64().unwrap(), 50.0, 1e-4);
    let angs = ev("path_tangent(points(series(0, 10), series(0, 10)), series(0, 0.5, 1))").unwrap();
    let Value::Series { data, dim } = angs else { panic!("series") };
    assert_eq!(dim, Dim::NONE);
    assert_eq!(data.len(), 3);
    close(data[1], std::f64::consts::FRAC_PI_4, 1e-6);

    // Cached path_at over a 5,000-segment path stays fast and bounded (builds ArcLenTable once).
    let sampled = ev("with(p = points(range(0, 100, 5000), range(0, 100, 5000)), path_at(p, range(0, 1, 2000)))").unwrap();
    assert_eq!(sampled.len(), Some(2000));

    // Work charging on uncached path_at rebuilds, series reducers, flatten(empty), Op::Neg on series (MAX_WORK = 5_000_000).
    assert!(ev("map(range(0, 1, 3000), t => path_at(points(range(0, 1, 2000), range(0, 1, 2000)), t))").unwrap_err().contains("too much work"));
    assert!(ev("with(s = range(0, 1, 100000), map(range(0, 1, 60), i => max(s)))").unwrap_err().contains("too much work"));
    assert!(ev("with(s = range(0, 1, 100000), map(range(0, 1, 60), i => sum(s)))").unwrap_err().contains("too much work"));
    assert!(ev("with(e = fill(list(), 20000), map(range(0, 1, 300), i => flatten(e)))").unwrap_err().contains("too much work"));
    assert!(ev("with(s = range(0, 1, 20000), map(range(0, 1, 300), i => -s))").unwrap_err().contains("too much work"));
}

#[test]
fn iferror_falls_back_on_any_failure_and_only_then() {
    assert_eq!(num("iferror(1 + 2, 9)"), 3.0);
    assert_eq!(num("iferror(1 m + 2 s, 9)"), 9.0);
    assert_eq!(num("iferror(nope(1), 9)"), 9.0);
    // A failed read: the leaf has no value.
    let e = Expr::parse("iferror(#4.let.value * 2, -1) + 1").unwrap();
    assert_eq!(e.eval(&|_| None).unwrap(), Value::Number(0.0));
    assert_eq!(e.eval(&|_| Some(Value::Number(5.0))).unwrap(), Value::Number(11.0));
    // Inside a function, and nested.
    assert_eq!(num("sum(map(series(1, 2), x => iferror(x + 1 m, x * 10)))"), 30.0);
    assert_eq!(num("iferror(iferror(1 m + 1 s, 2 m + 2 s), 7)"), 7.0);
    assert!(ev("iferror(1)").is_err());
}
