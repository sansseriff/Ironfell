//! Series, function values, colours and SVG path data in expressions
//! (plans/specs/plot.md §1–§2).
//!
//! A series is numbers with one unit. Arithmetic and the floor's scalar
//! functions broadcast over it, element by element, as NumPy's do: a
//! number meets every element; two series must be the same length. A
//! function plot is a `ys` bound to an expression over `xs`, or a function
//! (`x => …`) sampled with `sample`.
//!
//! Paths are drawn from **SVG path data**: the writers here (`points`,
//! `smooth`, `circles`, `segments`, `bars`, `area`) return path-data text,
//! which a bound `path.d` turns into geometry (`geometry::from_svg_path`).
//! Coordinates are plain numbers (document pixels); a non-finite sample
//! breaks the line, as plotting libraries do with NaN.

use crate::expr::{BinOp, Closure, EvalError, MAX_SAMPLES, MAX_WORK};
use crate::units::Dim;
use crate::value::{RecordShape, Value};
use crate::vm::{FuncId, Vm};
use std::sync::{Arc, OnceLock};

fn check_work(work_so_far: u64, add: usize) -> Result<usize, EvalError> {
    if work_so_far.saturating_add(add as u64) > MAX_WORK {
        Err(EvalError::Type(format!("too much work: more than {MAX_WORK} elements or calls in one binding")))
    } else {
        Ok(add)
    }
}

fn err<T>(m: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::Type(m.into()))
}

fn arity<T>(func: &str, expected: usize, got: usize) -> Result<T, EvalError> {
    Err(EvalError::Arity { func: func.to_owned(), expected, got })
}

fn describe(d: Dim) -> String {
    if d.is_none() { "a plain number".to_owned() } else { d.canonical_unit() }
}

/// A numeric argument: a whole series, or one number or quantity that
/// stands for every element.
#[derive(Clone, Copy)]
enum Arg<'a> {
    Many(&'a [f64], Dim),
    One(f64, Dim),
}

impl Arg<'_> {
    fn of(v: &Value) -> Option<Arg<'_>> {
        match v {
            Value::Series { data, dim } => Some(Arg::Many(data, *dim)),
            v => v.as_quantity().map(|(x, d)| Arg::One(x, d)),
        }
    }
    fn dim(self) -> Dim {
        match self {
            Arg::Many(_, d) | Arg::One(_, d) => d,
        }
    }
    fn len(self) -> Option<usize> {
        match self {
            Arg::Many(d, _) => Some(d.len()),
            Arg::One(..) => None,
        }
    }
    fn at(self, i: usize) -> f64 {
        match self {
            Arg::Many(d, _) => d[i],
            Arg::One(x, _) => x,
        }
    }
}

/// The common length of `args`' series (1 when none is a series).
fn common_len(func: &str, args: &[Arg]) -> Result<usize, EvalError> {
    let mut n = None;
    for a in args {
        if let Some(l) = a.len() {
            match n {
                Some(m) if m != l => return err(format!("{func}: series of different lengths, {m} and {l}")),
                _ => n = Some(l),
            }
        }
    }
    Ok(n.unwrap_or(1))
}

fn numeric<'a>(func: &str, v: &'a Value) -> Result<Arg<'a>, EvalError> {
    Arg::of(v).ok_or_else(|| EvalError::Type(format!("{func} takes numbers or series, got {}", v.kind().name())))
}

fn series_of<'a>(func: &str, v: &'a Value) -> Result<(&'a [f64], Dim), EvalError> {
    match v {
        Value::Series { data, dim } => Ok((data, *dim)),
        v => err(format!("{func} takes a series, got {}", v.kind().name())),
    }
}

fn plain_number(func: &str, v: &Value) -> Result<f64, EvalError> {
    match v.as_quantity() {
        Some((x, d)) if d.is_none() => Ok(x),
        Some((_, d)) => err(format!("{func}: expected a plain number, got {}", describe(d))),
        None => err(format!("{func}: expected a number, got {}", v.kind().name())),
    }
}

fn count(func: &str, v: &Value, work_so_far: u64) -> Result<usize, EvalError> {
    let n = plain_number(func, v)?;
    if !n.is_finite() || n < 0.0 {
        return err(format!("{func}: a count must be a non-negative number, got {n}"));
    }
    let n = n.round() as usize;
    if n > MAX_SAMPLES {
        return err(format!("{func}: at most {MAX_SAMPLES} samples, asked for {n}"));
    }
    check_work(work_so_far, n)?;
    Ok(n)
}

fn function<'a>(func: &str, v: &'a Value, params: usize) -> Result<&'a Closure, EvalError> {
    match v {
        Value::Fn(c) if c.arity() == params => Ok(c),
        Value::Fn(c) => err(format!("{func}: the function takes {} arguments; {func} gives it {params}", c.arity())),
        v => err(format!("{func}: expected a function (x => …), got {}", v.kind().name())),
    }
}

/// Collect numeric results (one per element) into a series of one dimension.
fn collect(func: &str, results: impl Iterator<Item = Result<Value, EvalError>>) -> Result<Value, EvalError> {
    let mut data = Vec::new();
    let mut dim = None;
    for r in results {
        let v = r?;
        let (x, d) = v.as_quantity().ok_or_else(|| EvalError::Type(format!("{func}: each result must be a number, got {}", v.kind().name())))?;
        match dim {
            Some(e) if e != d => return err(format!("{func}: results in different units, {} and {}", describe(e), describe(d))),
            _ => dim = Some(d),
        }
        data.push(x);
    }
    Ok(Value::series(data, dim.unwrap_or(Dim::NONE)))
}

/// `a op b` when either is a series. `None` for operators that do not
/// broadcast (`==`, `!=`, `&&`, `||`), which then compare or refuse whole
/// values as before. Returns `(value, work_units)`.
pub(crate) fn binary_counted(op: BinOp, a: &Value, b: &Value, work_so_far: u64) -> Option<Result<(Value, usize), EvalError>> {
    if matches!(op, BinOp::Eq | BinOp::Ne | BinOp::And | BinOp::Or) {
        return None;
    }
    Some((|| {
        let (x, y) = (numeric("an operator", a)?, numeric("an operator", b)?);
        let n = common_len("an operator", &[x, y])?;
        check_work(work_so_far, n)?;
        let (dx, dy) = (x.dim(), y.dim());
        let same = || if dx == dy { Ok(()) } else { err(format!("cannot combine {} and {} element by element", describe(dx), describe(dy))) };
        let (dim, f): (Dim, fn(f64, f64) -> f64) = match op {
            BinOp::Add => (same().map(|_| dx)?, |p, q| p + q),
            BinOp::Sub => (same().map(|_| dx)?, |p, q| p - q),
            BinOp::Mod => (same().map(|_| dx)?, |p, q| p % q),
            BinOp::Mul => (dx.checked_mul(dy).ok_or_else(|| EvalError::Type("unit exponent out of range".into()))?, |p, q| p * q),
            BinOp::Div => (dx.checked_div(dy).ok_or_else(|| EvalError::Type("unit exponent out of range".into()))?, |p, q| p / q),
            // Comparisons give 1 or 0 per element, for `where`.
            BinOp::Lt => (same().map(|_| Dim::NONE)?, |p, q| f64::from(p < q)),
            BinOp::Le => (same().map(|_| Dim::NONE)?, |p, q| f64::from(p <= q)),
            BinOp::Gt => (same().map(|_| Dim::NONE)?, |p, q| f64::from(p > q)),
            BinOp::Ge => (same().map(|_| Dim::NONE)?, |p, q| f64::from(p >= q)),
            BinOp::Eq | BinOp::Ne | BinOp::And | BinOp::Or => unreachable!("not broadcast"),
        };
        Ok((Value::series((0..n).map(|i| f(x.at(i), y.at(i))).collect::<Vec<_>>(), dim), n))
    })())
}

fn is_elementwise(id: FuncId) -> bool {
    use FuncId::*;
    matches!(
        id,
        Abs | Floor | Ceil | Round | Min | Max | Clamp | Lerp | Scale | Sin | Cos | Tan | Asin | Acos | Atan | Atan2 | Sqrt | Pow | Hypot | Log10 | Ln | Exp | Sinc | Sig
    )
}

/// Pure series/colour/path floor dispatch by [`FuncId`], returning `(value, work_units)`.
pub(crate) fn call_pure(id: FuncId, args: &[Value], work_so_far: u64) -> Option<Result<(Value, usize), EvalError>> {
    use FuncId::*;
    let func = id.name();
    let any_series = args.iter().any(|a| matches!(a, Value::Series { .. }));
    Some(match id {
        Series => make(args).map(|v| (v, 0)),
        Range => range(args, work_so_far),
        Step => step(args, work_so_far),
        Len | First | Last | Sum | Mean => reduce(func, args, work_so_far),
        Min | Max if args.len() == 1 => reduce(func, args, work_so_far),
        At => at(args).map(|v| (v, 0)),
        Interp => interp(args, work_so_far),
        Ticks | NiceLo | NiceHi => ticks(func, args, work_so_far),
        Where => select(args, work_so_far),
        Rgb | Hsl | Mix | Spectrum => colour(func, args).map(|v| (v, 0)),
        Points | Polygon | Smooth | Circles | Segments | Line | Arc | Bars | Area | Bezier => path_data(func, args, work_so_far),
        Along | AlongBand => along(func, args, work_so_far),
        Blur => blur(args, work_so_far),
        Ease => ease(args, work_so_far),
        Window => window(args, work_so_far),
        IsNan => isnan(args).map(|v| (v, 0)),
        Kind => match args {
            [v] => Ok((Value::Str(v.kind().name().to_owned()), 0)),
            _ => arity(func, 1, args.len()),
        },
        Concat => concat(args, work_so_far),
        Fill => fill(args, work_so_far),
        CumSum => cumsum(args, work_so_far),
        Diff => diff(args, work_so_far),
        Dot => dot(args, work_so_far),
        Integrate => integrate(args, work_so_far),
        Grid => grid(args, work_so_far),
        DistSeg => dist_seg(args, work_so_far),
        PathLen => path_len(args, work_so_far),
        PathAt => path_at(args, work_so_far),
        PathTangent => path_tangent(args, work_so_far),
        UnitOf => unit_of(args, work_so_far),
        InUnit => in_unit(args, work_so_far),
        _ if any_series && is_elementwise(id) => broadcast_counted(func, args, work_so_far),
        _ => return None,
    })
}

/// A route's first contour as points evenly spaced by arc length, each
/// with its unit normal: the tangent turned a quarter towards −y on screen
/// (so a route running right has its normal pointing up). `n` points, the
/// first at the route's start, the last at its end.
fn stations(route: &kurbo::BezPath, n: usize) -> Vec<(kurbo::Point, kurbo::Vec2)> {
    use kurbo::{PathEl, Point};
    // The first contour, flattened finely enough for a smooth offset.
    let mut pts: Vec<Point> = Vec::new();
    let mut started = false;
    let first: Vec<PathEl> = route.elements().iter().copied().take_while(|e| {
        let more = !(started && matches!(e, PathEl::MoveTo(_)));
        started = true;
        more
    }).collect();
    kurbo::flatten(first, 0.02, |e| match e {
        PathEl::MoveTo(p) | PathEl::LineTo(p) => {
            if pts.last() != Some(&p) {
                pts.push(p);
            }
        }
        _ => {}
    });
    if pts.len() < 2 || n == 0 {
        return Vec::new();
    }
    let mut at = vec![0.0];
    for w in pts.windows(2) {
        at.push(at.last().unwrap() + (w[1] - w[0]).hypot());
    }
    let total = *at.last().unwrap();
    // The point at arc length `d`, clamped to the route.
    let point = |d: f64| -> Point {
        let d = d.clamp(0.0, total);
        let i = at.partition_point(|&x| x <= d).clamp(1, pts.len() - 1);
        let span = at[i] - at[i - 1];
        let t = if span > 0.0 { (d - at[i - 1]) / span } else { 0.0 };
        pts[i - 1].lerp(pts[i], t)
    };
    // The tangent from a short chord around each station: smooth across
    // the flattening's corners.
    let h = (total / (4.0 * n as f64)).max(1e-6);
    (0..n)
        .map(|k| {
            let d = if n == 1 { 0.0 } else { total * k as f64 / (n - 1) as f64 };
            let tan = point(d + h) - point(d - h);
            let len = tan.hypot();
            let normal = if len > 0.0 { kurbo::Vec2::new(tan.y / len, -tan.x / len) } else { kurbo::Vec2::new(0.0, -1.0) };
            (point(d), normal)
        })
        .collect()
}

/// `along(route, heights)`: a line drawn along a route, each height (px)
/// offset from it along its normal, the first at the route's start, evenly
/// spaced by arc length; `along_band(route, lo, hi)`: the region between
/// two such lines, closed, for a fill. A signal drawn on a curved fiber.
fn along(func: &str, args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    use kurbo::Point as P;
    let need = if func == "along" { 2 } else { 3 };
    if args.len() != need {
        return arity(func, need, args.len());
    }
    let route = args[0].as_geometry().ok_or_else(|| EvalError::Type(format!("{func}: the route is a path (a path function such as bezier(…), or a path's d), got {}", args[0].kind().name())))?;
    let heights: Vec<Vec<f64>> = args[1..]
        .iter()
        .map(|a| match numeric(func, a)? {
            Arg::Many(xs, d) if d.is_none() => Ok(xs.to_vec()),
            Arg::One(x, d) if d.is_none() => Ok(vec![x; 2]),
            a => err(format!("{func}: heights are plain numbers (pixels), got {}; divide by a unit first", describe(a.dim()))),
        })
        .collect::<Result<_, _>>()?;
    let many = args[1..].iter().any(|a| matches!(a, Value::Series { .. }));
    // Constant heights: enough stations to follow a curve.
    let n = if many { heights.iter().map(Vec::len).max().unwrap_or(0) } else { 64 };
    let heights: Vec<Vec<f64>> = heights.into_iter().map(|h| if many || h.is_empty() { h } else { vec![h[0]; 2] }).collect();
    if heights.iter().any(|h| h.len() != n && h.len() != 2) {
        return err(format!("{func}: the heights are series of one length"));
    }
    check_work(work_so_far, n)?;
    let at = |h: &Vec<f64>, k: usize| if h.len() == n { h[k] } else { h[0] };
    // Four stations a sample, heights straight between samples: the route
    // stays a curve, and the heights are drawn as they are, never past a
    // sample (a smooth curve through them overshot a square step).
    const PER: usize = 4;
    let m = if n > 1 { (n - 1) * PER + 1 } else { n };
    let st = stations(route.outline(), m);
    let height = |h: &Vec<f64>, j: usize| -> f64 {
        let (k, f) = (j / PER, (j % PER) as f64 / PER as f64);
        if k + 1 >= n { at(h, n - 1) } else { at(h, k) + (at(h, k + 1) - at(h, k)) * f }
    };
    let line = |h: &Vec<f64>| -> Vec<(f64, f64)> { st.iter().enumerate().map(|(j, (p, nv))| { let v = height(h, j); (p.x + nv.x * v, p.y + nv.y * v) }).collect() };
    let smooth = |path: &mut kurbo::BezPath, run: &[(f64, f64)], start: bool| {
        for (i, &(x, y)) in run.iter().enumerate() {
            if i == 0 && start {
                path.move_to(P::new(x, y));
            } else {
                path.line_to(P::new(x, y));
            }
        }
    };
    let mut path = kurbo::BezPath::new();
    if !st.is_empty() {
        if func == "along" {
            smooth(&mut path, &line(&heights[0]), true);
        } else {
            let (lo, hi) = (line(&heights[0]), line(&heights[1]));
            smooth(&mut path, &hi, true);
            let back: Vec<(f64, f64)> = lo.into_iter().rev().collect();
            smooth(&mut path, &back, false);
            path.close_path();
        }
    }
    Ok((Value::Geometry(std::sync::Arc::new(crate::geometry::Geometry::from_bez(&path))), n))
}

/// `blur(xs, r)`: a series smoothed over about `r` samples either side
/// (three box passes, near a Gaussian), its ends held: square pulses become
/// bells. Keeps the series' unit.
fn blur(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [xs, r] = args else { return arity("blur", 2, args.len()) };
    let (data, dim) = series_of("blur", xs)?;
    let r = plain_number("blur", r)?.max(0.0);
    check_work(work_so_far, data.len())?;
    let n = data.len();
    let w = ((r / 3f64.sqrt()).round() as usize).max(if r > 0.0 { 1 } else { 0 });
    let mut cur = data.to_vec();
    for _ in 0..3 {
        if w == 0 || n == 0 {
            break;
        }
        let mut next = vec![0.0; n];
        for (i, out) in next.iter_mut().enumerate() {
            let mut sum = 0.0;
            for k in -(w as isize)..=(w as isize) {
                sum += cur[(i as isize + k).clamp(0, n as isize - 1) as usize];
            }
            *out = sum / (2 * w + 1) as f64;
        }
        cur = next;
    }
    Ok((Value::series(cur, dim), n))
}

/// `ease(curve, t)`: progress t (clamped to 0..1) shaped by an easing curve,
/// a name (`easy_ease`) or `cubic-bezier(x1, y1, x2, y2)`; t may be a series.
fn ease(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [c, t] = args else { return arity("ease", 2, args.len()) };
    let name = c.as_str().ok_or_else(|| EvalError::Type(format!("ease: the curve is a name or 'cubic-bezier(…)', got {}", c.kind().name())))?;
    let curve = crate::time::curve(name).map_err(|e| EvalError::Type(format!("ease: {e}")))?;
    match numeric("ease", t)? {
        Arg::One(x, d) if d.is_none() => Ok((Value::Number(curve.at(x)), 0)),
        Arg::Many(xs, d) if d.is_none() => {
            check_work(work_so_far, xs.len())?;
            Ok((Value::series(xs.iter().map(|&x| curve.at(x)).collect::<Vec<_>>(), Dim::NONE), xs.len()))
        }
        a => err(format!("ease: progress is a plain number from 0 to 1, got {}", describe(a.dim()))),
    }
}

/// `window(t, a, b)`: the slice a..b of progress t mapped to 0..1, clamped:
/// a delay or a stagger.
fn window(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [t, a, b] = args else { return arity("window", 3, args.len()) };
    let (a, b) = (plain_number("window", a)?, plain_number("window", b)?);
    let one = |x: f64| if b == a { if x >= b { 1.0 } else { 0.0 } } else { ((x - a) / (b - a)).clamp(0.0, 1.0) };
    match numeric("window", t)? {
        Arg::One(x, d) if d.is_none() => Ok((Value::Number(one(x)), 0)),
        Arg::Many(xs, d) if d.is_none() => {
            check_work(work_so_far, xs.len())?;
            Ok((Value::series(xs.iter().map(|&x| one(x)).collect::<Vec<_>>(), Dim::NONE), xs.len()))
        }
        a => err(format!("window: progress is a plain number, got {}", describe(a.dim()))),
    }
}

/// `isnan(x)`: whether a number (or a quantity's magnitude) is NaN, the
/// value an input defaults to when it means "none" or "auto".
fn isnan(args: &[Value]) -> Result<Value, EvalError> {
    let [v] = args else { return arity("isnan", 1, args.len()) };
    Ok(Value::Bool(v.as_quantity().is_some_and(|(x, _)| x.is_nan())))
}

/// `concat(a, b, …)`: series (or lists of numbers) joined end to end;
/// empty ones are skipped whatever their unit.
fn concat(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let mut data = Vec::new();
    let mut dim = None;
    let mut cost = 0usize;
    for a in args {
        let packed;
        let a = match a {
            Value::List(items) => {
                packed = crate::list::gather(items.to_vec(), true);
                if !items.is_empty() && !matches!(packed, Value::Series { .. }) {
                    return err("concat: a list joins only if it holds numbers of one unit");
                }
                if items.is_empty() { continue } else { &packed }
            }
            a => a,
        };
        let (d, u) = series_of("concat", a)?;
        if d.is_empty() {
            continue;
        }
        match dim {
            Some(e) if e != u => return err(format!("concat: series in different units, {} and {}", describe(e), describe(u))),
            _ => dim = Some(u),
        }
        cost = cost.saturating_add(d.len());
        check_work(work_so_far, cost)?;
        data.extend_from_slice(d);
    }
    Ok((Value::series(data, dim.unwrap_or(Dim::NONE)), cost))
}

/// `unit_of(x)`: the unit a value shows in (a series: the one its largest
/// magnitude picks), `""` for a plain number. An axis titles itself with it.
fn unit_of(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [v] = args else { return arity("unit_of", 1, args.len()) };
    let (biggest, dim, cost) = match numeric("unit_of", v)? {
        Arg::Many(d, dim) => {
            check_work(work_so_far, d.len())?;
            (d.iter().copied().filter(|x| x.is_finite()).fold(0.0f64, |m, x| m.max(x.abs())), dim, d.len())
        }
        Arg::One(x, dim) => (x.abs(), dim, 0),
    };
    Ok((Value::Str(if dim.is_none() { String::new() } else { crate::units::display_unit(biggest, dim).0 }), cost))
}

/// `in_unit(x, 'nm')`: a value's magnitude in a unit, as plain numbers
/// (tick labels under an axis titled with the unit); `''` for a plain number.
fn in_unit(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [v, u] = args else { return arity("in_unit", 2, args.len()) };
    let name = u.as_str().ok_or_else(|| EvalError::Type(format!("in_unit: the unit must be text, got {}", u.kind().name())))?;
    let (factor, want) = if name.trim().is_empty() {
        (1.0, Dim::NONE)
    } else {
        let unit = crate::units::parse_unit(name.trim()).map_err(|e| EvalError::Type(format!("in_unit: {e}")))?;
        (unit.factor, unit.dim)
    };
    let x = numeric("in_unit", v)?;
    if x.dim() != want {
        return err(format!("in_unit: {} cannot be shown in {name:?}", describe(x.dim())));
    }
    Ok(match x {
        Arg::One(x, _) => (Value::Number(crate::units::round12(x / factor)), 0),
        Arg::Many(d, _) => {
            check_work(work_so_far, d.len())?;
            (Value::series(d.iter().map(|x| crate::units::round12(x / factor)).collect::<Vec<_>>(), Dim::NONE), d.len())
        }
    })
}

fn same_dim(func: &str, a: &[Arg], which: &[usize]) -> Result<Dim, EvalError> {
    let mut dim = None;
    for &i in which {
        // An untyped empty `series()` carries no unit and adapts to sibling bounds
        // (e.g. `std:plot`'s `scale(series(), y_lo, y_hi, 0, h)`).
        if matches!(a[i], Arg::Many(xs, d) if xs.is_empty() && d.is_none()) {
            continue;
        }
        let d = a[i].dim();
        match dim {
            Some(prev) if prev != d => return err(format!("{func}: arguments must share a dimension, got {} and {}", describe(prev), describe(d))),
            _ => dim = Some(d),
        }
    }
    Ok(dim.unwrap_or(Dim::NONE))
}

fn plain_arg(func: &str, a: &[Arg], which: &[usize]) -> Result<(), EvalError> {
    for &i in which {
        if !a[i].dim().is_none() {
            return err(format!("{func}: argument {} must be a plain number, got {}", i + 1, describe(a[i].dim())));
        }
    }
    Ok(())
}

/// Direct f64-slice broadcasting for all scalar math functions: 1 allocation
/// per call instead of 2 Vec allocations per element.
pub(crate) fn broadcast_counted(func: &str, args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let parts: Vec<Arg> = args.iter().map(|a| numeric(func, a)).collect::<Result<_, _>>()?;
    let n = common_len(func, &parts)?;
    check_work(work_so_far, n)?;
    let expect = |k: usize| {
        if parts.len() != k {
            Err(EvalError::Arity { func: func.to_owned(), expected: k, got: parts.len() })
        } else {
            Ok(())
        }
    };
    let mut out = Vec::with_capacity(n);
    let dim = match func {
        "abs" | "floor" | "ceil" | "round" => {
            expect(1)?;
            let a = parts[0];
            let f: fn(f64) -> f64 = match func {
                "abs" => f64::abs,
                "floor" => f64::floor,
                "ceil" => f64::ceil,
                _ => f64::round,
            };
            for i in 0..n {
                out.push(f(a.at(i)));
            }
            a.dim()
        }
        "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "log10" | "ln" | "exp" | "sinc" => {
            expect(1)?;
            plain_arg(func, &parts, &[0])?;
            let a = parts[0];
            let f: fn(f64) -> f64 = match func {
                "sin" => f64::sin,
                "cos" => f64::cos,
                "tan" => f64::tan,
                "asin" => f64::asin,
                "acos" => f64::acos,
                "atan" => f64::atan,
                "log10" => f64::log10,
                "ln" => f64::ln,
                "exp" => f64::exp,
                _ => |x| if x == 0.0 { 1.0 } else { x.sin() / x },
            };
            for i in 0..n {
                out.push(f(a.at(i)));
            }
            Dim::NONE
        }
        "sqrt" => {
            expect(1)?;
            let d = parts[0].dim().sqrt().ok_or_else(|| EvalError::Type(format!("sqrt of {} has no unit", describe(parts[0].dim()))))?;
            for i in 0..n {
                out.push(parts[0].at(i).sqrt());
            }
            d
        }
        "min" | "max" | "hypot" => {
            expect(2)?;
            let d = same_dim(func, &parts, &[0, 1])?;
            let (a, b) = (parts[0], parts[1]);
            let f: fn(f64, f64) -> f64 = match func {
                "min" => f64::min,
                "max" => f64::max,
                _ => f64::hypot,
            };
            for i in 0..n {
                out.push(f(a.at(i), b.at(i)));
            }
            d
        }
        "atan2" => {
            expect(2)?;
            same_dim(func, &parts, &[0, 1])?;
            let (a, b) = (parts[0], parts[1]);
            for i in 0..n {
                out.push(a.at(i).atan2(b.at(i)));
            }
            Dim::NONE
        }
        "pow" => {
            expect(2)?;
            plain_arg(func, &parts, &[1])?;
            let (a, b) = (parts[0], parts[1]);
            let checked_pow = |base: Dim, e: i8| base.checked_pow(e).ok_or_else(|| EvalError::Type("pow: unit exponent out of range".into()));
            let d = if a.dim().is_none() {
                Dim::NONE
            } else if n == 0 {
                match b {
                    Arg::One(e, _) => {
                        if e.fract() != 0.0 || e.abs() > 127.0 {
                            return err(format!("pow of {} needs an integer exponent, got {e}", describe(a.dim())));
                        }
                        checked_pow(a.dim(), e as i8)?
                    }
                    Arg::Many(_, _) => a.dim(),
                }
            } else {
                // Non-dimensionless base requires one uniform integer exponent.
                let mut e0 = None;
                for i in 0..n {
                    let e = b.at(i);
                    if e.fract() != 0.0 || e.abs() > 127.0 {
                        return err(format!("pow of {} needs an integer exponent, got {e}", describe(a.dim())));
                    }
                    let ei = e as i8;
                    if let Some(prev) = e0
                        && prev != ei
                    {
                        return err(format!("pow: results in different units, {} and {}", describe(checked_pow(a.dim(), prev)?), describe(checked_pow(a.dim(), ei)?)));
                    }
                    e0 = Some(ei);
                }
                match e0 {
                    Some(ei) => checked_pow(a.dim(), ei)?,
                    None => Dim::NONE,
                }
            };
            for i in 0..n {
                out.push(a.at(i).powf(b.at(i)));
            }
            d
        }
        "sig" => {
            expect(2)?;
            plain_arg(func, &parts, &[1])?;
            let (a, b) = (parts[0], parts[1]);
            for i in 0..n {
                let (x, digits) = (a.at(i), b.at(i).clamp(1.0, 15.0).round() as i32);
                let r = if x == 0.0 || !x.is_finite() {
                    x
                } else {
                    let k = 10f64.powi(digits - 1 - x.abs().log10().floor() as i32);
                    crate::units::round12((x * k).round() / k)
                };
                out.push(r);
            }
            a.dim()
        }
        "clamp" => {
            expect(3)?;
            let d = same_dim(func, &parts, &[0, 1, 2])?;
            let (a, b, c) = (parts[0], parts[1], parts[2]);
            for i in 0..n {
                let (lo, hi) = (b.at(i), c.at(i));
                out.push(a.at(i).clamp(lo.min(hi), hi.max(lo)));
            }
            d
        }
        "lerp" => {
            expect(3)?;
            let d = same_dim(func, &parts, &[0, 1])?;
            plain_arg(func, &parts, &[2])?;
            let (a, b, t) = (parts[0], parts[1], parts[2]);
            for i in 0..n {
                let p = a.at(i);
                out.push(p + (b.at(i) - p) * t.at(i));
            }
            d
        }
        "scale" => {
            expect(5)?;
            same_dim(func, &parts, &[0, 1, 2])?;
            let d = same_dim(func, &parts, &[3, 4])?;
            let (x, d0, d1, r0, r1) = (parts[0], parts[1], parts[2], parts[3], parts[4]);
            for i in 0..n {
                let (a0, a1) = (d0.at(i), d1.at(i));
                let t = if a1 == a0 { 0.0 } else { (x.at(i) - a0) / (a1 - a0) };
                let p0 = r0.at(i);
                out.push(p0 + (r1.at(i) - p0) * t);
            }
            d
        }
        _ => return Err(EvalError::UnknownFunction(func.to_owned())),
    };
    Ok((Value::series(out, dim), n))
}

/// `series(a, b, …)`: numbers or quantities of one dimension.
fn make(args: &[Value]) -> Result<Value, EvalError> {
    collect("series", args.iter().map(|v| match v.as_quantity() {
        Some(_) => Ok(v.clone()),
        None => err(format!("series takes numbers, got {}", v.kind().name())),
    }))
}

fn two_same(func: &str, a: &Value, b: &Value) -> Result<(f64, f64, Dim), EvalError> {
    let (x, dx) = a.as_quantity().ok_or_else(|| EvalError::Type(format!("{func} takes numbers, got {}", a.kind().name())))?;
    let (y, dy) = b.as_quantity().ok_or_else(|| EvalError::Type(format!("{func} takes numbers, got {}", b.kind().name())))?;
    if dx != dy {
        return err(format!("{func}: ends in different units, {} and {}", describe(dx), describe(dy)));
    }
    Ok((x, y, dx))
}

/// `range(a, b, n)`: n evenly spaced values from a to b, both included.
fn range(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [a, b, n] = args else { return arity("range", 3, args.len()) };
    let (a, b, dim) = two_same("range", a, b)?;
    let n = count("range", n, work_so_far)?;
    let data: Vec<f64> = match n {
        0 => Vec::new(),
        1 => vec![a],
        n => (0..n).map(|i| a + (b - a) * i as f64 / (n - 1) as f64).collect(),
    };
    Ok((Value::series(data, dim), n))
}

/// `step(a, b, d)`: a, a + d, … up to b.
fn step(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [a, b, d] = args else { return arity("step", 3, args.len()) };
    let (a, b, dim) = two_same("step", a, b)?;
    let (d, dd) = d.as_quantity().ok_or_else(|| EvalError::Type("step: the step must be a number".into()))?;
    if dd != dim {
        return err(format!("step: the step is {}, the ends {}", describe(dd), describe(dim)));
    }
    if !(d > 0.0) || !d.is_finite() {
        return err("step: the step must be positive");
    }
    let n = ((b - a) / d + 1e-9).floor() + 1.0;
    if !(n >= 0.0) {
        return Ok((Value::series(Vec::new(), dim), 0));
    }
    if n > MAX_SAMPLES as f64 {
        return err(format!("step: at most {MAX_SAMPLES} samples, asked for {n}"));
    }
    let n = n as usize;
    check_work(work_so_far, n)?;
    Ok((Value::series((0..n).map(|i| a + d * i as f64).collect::<Vec<_>>(), dim), n))
}

fn reduce(func: &str, args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [s] = args else { return arity(func, 1, args.len()) };
    let (data, dim) = series_of(func, s)?;
    if func == "len" {
        return Ok((Value::Number(data.len() as f64), 0));
    }
    if data.is_empty() {
        return match func {
            "sum" => Ok((Value::quantity(0.0, dim), 0)),
            _ => err(format!("{func} of an empty series")),
        };
    }
    let cost = match func {
        "first" | "last" => 0,
        _ => {
            check_work(work_so_far, data.len())?;
            data.len()
        }
    };
    let x = match func {
        "first" => data[0],
        "last" => data[data.len() - 1],
        "sum" => data.iter().sum(),
        "mean" => data.iter().sum::<f64>() / data.len() as f64,
        "min" => data[1..].iter().copied().fold(data[0], f64::min),
        _ => data[1..].iter().copied().fold(data[0], f64::max),
    };
    Ok((Value::quantity(x, dim), cost))
}

/// `at(s, i)`: element i, counting from 0; i is rounded and clamped.
fn at(args: &[Value]) -> Result<Value, EvalError> {
    let [s, i] = args else { return arity("at", 2, args.len()) };
    let (data, dim) = series_of("at", s)?;
    let i = plain_number("at", i)?;
    if data.is_empty() {
        return err("at: the series is empty");
    }
    let i = if i.is_finite() { i.round().clamp(0.0, (data.len() - 1) as f64) as usize } else { 0 };
    Ok(Value::quantity(data[i], dim))
}

/// `interp(xs, ys, x)`: y at x, straight between samples, held past the
/// ends (NumPy's `interp`). xs ascending or descending; x a number or a
/// series.
fn interp(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [xs, ys, x] = args else { return arity("interp", 3, args.len()) };
    let (xs, dx) = series_of("interp", xs)?;
    let (ys, dy) = series_of("interp", ys)?;
    if xs.len() != ys.len() || xs.is_empty() {
        return err(format!("interp: xs and ys must be the same, non-zero length, got {} and {}", xs.len(), ys.len()));
    }
    let at = numeric("interp", x)?;
    if at.dim() != dx {
        return err(format!("interp: x is {}, xs {}", describe(at.dim()), describe(dx)));
    }
    let rising = xs[0] <= xs[xs.len() - 1];
    let one = |x: f64| -> f64 {
        let key = |v: f64| if rising { v } else { -v };
        let k = key(x);
        let i = xs.partition_point(|&v| key(v) <= k);
        if i == 0 {
            return ys[0];
        }
        if i >= xs.len() {
            return ys[ys.len() - 1];
        }
        let (x0, x1, y0, y1) = (xs[i - 1], xs[i], ys[i - 1], ys[i]);
        if x1 == x0 { y1 } else { y0 + (y1 - y0) * (x - x0) / (x1 - x0) }
    };
    Ok(match at {
        Arg::One(x, _) => (Value::quantity(one(x), dy), 0),
        Arg::Many(data, _) => {
            check_work(work_so_far, data.len())?;
            (Value::series(data.iter().map(|&x| one(x)).collect::<Vec<_>>(), dy), data.len())
        }
    })
}

/// The "nice" step nearest `raw`: 1, 2 or 5 × 10ⁿ, choosing between them
/// at their geometric midpoints (d3's `tickIncrement`).
pub fn nice_step(raw: f64) -> Option<f64> {
    if !(raw > 0.0) || !raw.is_finite() {
        return None;
    }
    let e = 10f64.powf(raw.log10().floor());
    let f = raw / e;
    let m = if f >= 50f64.sqrt() { 10.0 } else if f >= 10f64.sqrt() { 5.0 } else if f >= 2f64.sqrt() { 2.0 } else { 1.0 };
    Some(m * e)
}

/// `ticks(lo, hi, n)`: about n nice values covering [lo, hi];
/// `nice_lo`/`nice_hi`: the nice values at or just past each end.
fn ticks(func: &str, args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [lo, hi, n] = args else { return arity(func, 3, args.len()) };
    let (lo, hi, dim) = two_same(func, lo, hi)?;
    let n = count(func, n, work_so_far)?.max(1);
    let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    let Some(step) = nice_step((hi - lo) / n as f64) else {
        return Ok((
            match func {
                "ticks" => Value::series(vec![lo], dim),
                "nice_lo" => Value::quantity(lo, dim),
                _ => Value::quantity(hi, dim),
            },
            n,
        ));
    };
    let first = (lo / step - 1e-9).ceil();
    let last = (hi / step + 1e-9).floor();
    Ok((
        match func {
            "nice_lo" => Value::quantity(crate::units::round12((lo / step + 1e-9).floor() * step), dim),
            "nice_hi" => Value::quantity(crate::units::round12((hi / step - 1e-9).ceil() * step), dim),
            _ => {
                let k = (last - first).max(-1.0) as i64 + 1;
                if k > 1000 {
                    return err("ticks: more than 1000 ticks");
                }
                Value::series((0..k).map(|i| crate::units::round12((first + i as f64) * step)).collect::<Vec<_>>(), dim)
            }
        },
        n,
    ))
}

/// `where(cond, a, b)`: per element, a where cond is non-zero (or true),
/// else b.
fn select(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [c, a, b] = args else { return arity("where", 3, args.len()) };
    if let Value::Bool(t) = c {
        return Ok((if *t { a.clone() } else { b.clone() }, 0));
    }
    let (c, a, b) = (numeric("where", c)?, numeric("where", a)?, numeric("where", b)?);
    if a.dim() != b.dim() {
        return err(format!("where: the two choices are {} and {}", describe(a.dim()), describe(b.dim())));
    }
    let n = common_len("where", &[c, a, b])?;
    check_work(work_so_far, n)?;
    Ok((Value::series((0..n).map(|i| if c.at(i) != 0.0 { a.at(i) } else { b.at(i) }).collect::<Vec<_>>(), a.dim()), n))
}

/// `sample(f, a, b, n)`: f at n evenly spaced points from a to b (direct VM re-entry).
pub(crate) fn sample_vm(f: &Value, a: &Value, b: &Value, n: &Value, vm: &mut Vm<'_>) -> Result<Value, EvalError> {
    let f = function("sample", f, 1)?;
    let (xs, cost) = range(&[a.clone(), b.clone(), n.clone()], vm.work())?;
    vm.charge(cost)?;
    let (data, dim) = xs.as_series().expect("range answers a series");
    collect("sample", data.iter().map(|&x| vm.call_closure_1(f, Value::quantity(x, dim))))
}

fn opt_shape() -> &'static Arc<RecordShape> {
    static SHAPE: OnceLock<Arc<RecordShape>> = OnceLock::new();
    SHAPE.get_or_init(|| RecordShape::sorted("record", &["value", "x"]))
}

fn grid_shape() -> &'static Arc<RecordShape> {
    static SHAPE: OnceLock<Arc<RecordShape>> = OnceLock::new();
    SHAPE.get_or_init(|| RecordShape::sorted("record", &["col", "id", "row", "x", "y"]))
}

fn pt_shape() -> &'static Arc<RecordShape> {
    static SHAPE: OnceLock<Arc<RecordShape>> = OnceLock::new();
    SHAPE.get_or_init(|| RecordShape::sorted("record", &["x", "y"]))
}

#[inline]
fn lerp_end(lo: f64, hi: f64, u: f64) -> f64 {
    if u <= 0.0 {
        lo
    } else if u >= 1.0 {
        hi
    } else {
        lo * (1.0 - u) + hi * u
    }
}

/// `minimize(f, lo, hi[, n])` / `maximize(f, lo, hi[, n])`: coarse `n`-point
/// scan (default 17) plus golden-section refinement on the best bracket in
/// normalized `[0, 1]` coordinates, returning `record(x, value)`.
pub(crate) fn optimize_vm(
    maximize: bool,
    f: &Value,
    lo: &Value,
    hi: &Value,
    samples: Option<&Value>,
    vm: &mut Vm<'_>,
) -> Result<Value, EvalError> {
    let func = if maximize { "maximize" } else { "minimize" };
    let f = function(func, f, 1)?;
    let (a0, b0, dx) = two_same(func, lo, hi)?;
    let coarse = match samples {
        Some(n) => {
            let n = count(func, n, vm.work())?;
            if n < 2 {
                return err(format!("{func}: sample count must be at least 2, got {n}"));
            }
            n
        }
        None => 17,
    };
    if !a0.is_finite() || !b0.is_finite() {
        return Ok(Value::record_with_shape(opt_shape().clone(), [Value::Number(f64::NAN), Value::quantity(f64::NAN, dx)]));
    }
    let (lo, hi) = if a0 <= b0 { (a0, b0) } else { (b0, a0) };
    let mut expected_dim: Option<Dim> = None;
    let mut eval_at = |x: f64, vm: &mut Vm<'_>| -> Result<f64, EvalError> {
        let v = vm.call_closure_1(f, Value::quantity(x, dx))?;
        let (y, d) = v.as_quantity().ok_or_else(|| EvalError::Type(format!("{func}: function must return a number, got {}", v.kind().name())))?;
        match expected_dim {
            Some(prev) if prev != d => err(format!("{func}: function returned different units, {} and {}", describe(prev), describe(d))),
            _ => {
                expected_dim = Some(d);
                Ok(y)
            }
        }
    };
    if lo == hi {
        let y = eval_at(lo, vm)?;
        let dy = expected_dim.unwrap_or(Dim::NONE);
        return Ok(Value::record_with_shape(opt_shape().clone(), [Value::quantity(y, dy), Value::quantity(lo, dx)]));
    }
    let x_of = |u: f64| lerp_end(lo, hi, u);
    let is_better = |y: f64, best_y: f64, has_best: bool| -> bool {
        if y.is_nan() {
            return false;
        }
        if !has_best {
            return true;
        }
        if maximize { y > best_y } else { y < best_y }
    };
    // Step 1: coarse bracket scan to avoid trapping in a poor local optimum.
    let mut best_i = 0usize;
    let mut has_best = false;
    let mut best_y = f64::NAN;
    let mut best_x = f64::NAN;
    for i in 0..coarse {
        let u = i as f64 / (coarse - 1) as f64;
        let x = x_of(u);
        let y = eval_at(x, vm)?;
        if is_better(y, best_y, has_best) {
            has_best = true;
            best_y = y;
            best_x = x;
            best_i = i;
        }
    }
    if !has_best {
        let dy = expected_dim.unwrap_or(Dim::NONE);
        return Ok(Value::record_with_shape(opt_shape().clone(), [Value::quantity(f64::NAN, dy), Value::quantity(f64::NAN, dx)]));
    }
    // Step 2: golden-section refinement in normalized `u ∈ [ua, ub]`.
    const INV_PHI: f64 = 0.618_033_988_749_894_9;
    let mut ua = if best_i == 0 { 0.0 } else { (best_i - 1) as f64 / (coarse - 1) as f64 };
    let mut ub = if best_i == coarse - 1 { 1.0 } else { (best_i + 1) as f64 / (coarse - 1) as f64 };
    let mut uc = ub - INV_PHI * (ub - ua);
    let mut ud = ua + INV_PHI * (ub - ua);
    let mut yc = eval_at(x_of(uc), vm)?;
    let mut yd = eval_at(x_of(ud), vm)?;
    if is_better(yc, best_y, has_best) {
        best_y = yc;
        best_x = x_of(uc);
    }
    if is_better(yd, best_y, has_best) {
        best_y = yd;
        best_x = x_of(ud);
    }
    for _ in 0..48 {
        if ub - ua <= 1e-9 || x_of(ub) == x_of(ua) {
            break;
        }
        let prefer_left = if yd.is_nan() {
            true
        } else if yc.is_nan() {
            false
        } else if maximize {
            yc >= yd
        } else {
            yc <= yd
        };
        if prefer_left {
            ub = ud;
            ud = uc;
            yd = yc;
            uc = ub - INV_PHI * (ub - ua);
            yc = eval_at(x_of(uc), vm)?;
            if is_better(yc, best_y, has_best) {
                best_y = yc;
                best_x = x_of(uc);
            }
        } else {
            ua = uc;
            uc = ud;
            yc = yd;
            ud = ua + INV_PHI * (ub - ua);
            yd = eval_at(x_of(ud), vm)?;
            if is_better(yd, best_y, has_best) {
                best_y = yd;
                best_x = x_of(ud);
            }
        }
    }
    let dy = expected_dim.unwrap_or(Dim::NONE);
    Ok(Value::record_with_shape(opt_shape().clone(), [Value::quantity(best_y, dy), Value::quantity(best_x, dx)]))
}

/// `solve_root(f, lo, hi)`: find a root of `f(x) == 0` in `[lo, hi]` via coarse
/// sign-change bracketing + Brent's method in normalized `[0, 1]` coordinates;
/// returns `NaN` if no finite bracket exists or the iteration does not converge.
pub(crate) fn solve_root_vm(f: &Value, lo: &Value, hi: &Value, vm: &mut Vm<'_>) -> Result<Value, EvalError> {
    let f = function("solve_root", f, 1)?;
    let (a0, b0, dx) = two_same("solve_root", lo, hi)?;
    if !a0.is_finite() || !b0.is_finite() {
        return Ok(Value::quantity(f64::NAN, dx));
    }
    let (lo, hi) = if a0 <= b0 { (a0, b0) } else { (b0, a0) };
    let mut expected_dim: Option<Dim> = None;
    let mut eval_at = |x: f64, vm: &mut Vm<'_>| -> Result<f64, EvalError> {
        let v = vm.call_closure_1(f, Value::quantity(x, dx))?;
        let (y, d) = v.as_quantity().ok_or_else(|| EvalError::Type(format!("solve_root: function must return a number, got {}", v.kind().name())))?;
        match expected_dim {
            Some(prev) if prev != d => err(format!("solve_root: function returned different units, {} and {}", describe(prev), describe(d))),
            _ => {
                expected_dim = Some(d);
                Ok(y)
            }
        }
    };
    if lo == hi {
        let fa = eval_at(lo, vm)?;
        return Ok(Value::quantity(if fa == 0.0 { lo } else { f64::NAN }, dx));
    }
    let span = hi - lo;
    let x_of = |u: f64| lerp_end(lo, hi, u);
    let opp_sign = |x: f64, y: f64| x.is_finite() && y.is_finite() && ((x < 0.0 && y > 0.0) || (x > 0.0 && y < 0.0));
    let same_sign = |x: f64, y: f64| x.is_finite() && y.is_finite() && ((x > 0.0 && y > 0.0) || (x < 0.0 && y < 0.0));

    let mut a = 0.0f64;
    let mut b = 1.0f64;
    let mut fa = eval_at(lo, vm)?;
    if fa == 0.0 {
        return Ok(Value::quantity(lo, dx));
    }
    let mut fb = eval_at(hi, vm)?;
    if fb == 0.0 {
        return Ok(Value::quantity(hi, dx));
    }
    // If endpoints do not form a finite opposite-sign bracket, scan 16 subintervals
    // keeping only finite samples so domain edges (NaN) are skipped cleanly.
    if !opp_sign(fa, fb) {
        const N: usize = 16;
        let mut prev = fa.is_finite().then_some((0.0f64, fa));
        let mut found = false;
        for i in 1..N {
            let u = i as f64 / N as f64;
            let fx = eval_at(x_of(u), vm)?;
            if fx == 0.0 {
                return Ok(Value::quantity(x_of(u), dx));
            }
            if fx.is_finite() {
                if let Some((pu, pf)) = prev
                    && opp_sign(pf, fx)
                {
                    a = pu;
                    fa = pf;
                    b = u;
                    fb = fx;
                    found = true;
                    break;
                }
                prev = Some((u, fx));
            }
        }
        if !found {
            if let Some((pu, pf)) = prev
                && opp_sign(pf, fb)
            {
                a = pu;
                fa = pf;
            } else {
                return Ok(Value::quantity(f64::NAN, dx));
            }
        }
    }
    // Brent's method in normalized `u ∈ [0, 1]` with relative root tolerance.
    let (mut c, mut fc) = (a, fa);
    let (mut d, mut e) = (b - a, b - a);
    let tol_for = |u: f64| -> f64 {
        let floor = 4.0 * f64::EPSILON * u.abs().max(f64::MIN_POSITIVE);
        if span.is_finite() && span > 0.0 {
            ((2.0 * f64::EPSILON * x_of(u).abs() + 1e-12 * span.min(1.0)) / span).clamp(floor, 1e-12)
        } else {
            floor.min(1e-12)
        }
    };
    for _ in 0..128 {
        if !fb.is_finite() {
            return Ok(Value::quantity(f64::NAN, dx));
        }
        if same_sign(fb, fc) {
            c = a;
            fc = fa;
            d = b - a;
            e = d;
        }
        if fc.abs() < fb.abs() {
            a = b;
            b = c;
            c = a;
            fa = fb;
            fb = fc;
            fc = fa;
        }
        let tol = tol_for(b);
        let xm = 0.5 * (c - b);
        if xm.abs() <= tol || fb == 0.0 || x_of(c) == x_of(b) {
            return Ok(Value::quantity(x_of(b), dx));
        }
        if e.abs() >= tol && fa.abs() > fb.abs() {
            let s = fb / fa;
            let (p, q) = if a == c {
                (2.0 * xm * s, 1.0 - s)
            } else {
                let q0 = fa / fc;
                let r = fb / fc;
                (s * (2.0 * xm * q0 * (q0 - r) - (b - a) * (r - 1.0)), (q0 - 1.0) * (r - 1.0) * (s - 1.0))
            };
            let (p, q) = if p > 0.0 { (p, -q) } else { (-p, q) };
            if 2.0 * p < (3.0 * xm * q - (tol * q).abs()).min((e * q).abs()) {
                e = d;
                d = p / q;
            } else {
                d = xm;
                e = d;
            }
        } else {
            d = xm;
            e = d;
        }
        a = b;
        fa = fb;
        b += if d.abs() > tol { d } else { tol.copysign(xm) };
        fb = eval_at(x_of(b), vm)?;
    }
    let other = if same_sign(fb, fc) { a } else { c };
    let tol = tol_for(b);
    if fb.is_finite() && (fb == 0.0 || (0.5 * (other - b)).abs() <= tol * 10.0 || x_of(other) == x_of(b)) {
        Ok(Value::quantity(x_of(b), dx))
    } else {
        Ok(Value::quantity(f64::NAN, dx))
    }
}

/// `fill(val, n)`: `n` copies of `val` (a `Series` when numeric, else a `List`).
fn fill(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [v, n] = args else { return arity("fill", 2, args.len()) };
    let n = count("fill", n, work_so_far)?;
    let out = match v.as_quantity() {
        Some((x, dim)) => Value::series(vec![x; n], dim),
        None => Value::list(vec![v.clone(); n]),
    };
    Ok((out, n))
}

/// `cumsum(s)`: prefix sums of a series, preserving its dimension.
fn cumsum(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [s] = args else { return arity("cumsum", 1, args.len()) };
    let (data, dim) = series_of("cumsum", s)?;
    check_work(work_so_far, data.len())?;
    let mut out = Vec::with_capacity(data.len());
    let mut acc = 0.0;
    for &x in data {
        acc += x;
        out.push(acc);
    }
    Ok((Value::series(out, dim), data.len()))
}

/// `diff(s)`: adjacent differences `s[i+1] - s[i]`, preserving dimension.
fn diff(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [s] = args else { return arity("diff", 1, args.len()) };
    let (data, dim) = series_of("diff", s)?;
    let n = data.len().saturating_sub(1);
    check_work(work_so_far, n)?;
    let out: Vec<f64> = data.windows(2).map(|w| w[1] - w[0]).collect();
    Ok((Value::series(out, dim), n))
}

/// `dot(a, b)`: inner product of two equal-length series, multiplying dimensions.
fn dot(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [a, b] = args else { return arity("dot", 2, args.len()) };
    let (da, ua) = series_of("dot", a)?;
    let (db, ub) = series_of("dot", b)?;
    if da.len() != db.len() {
        return err(format!("dot: series of different lengths, {} and {}", da.len(), db.len()));
    }
    check_work(work_so_far, da.len())?;
    let dim = ua.checked_mul(ub).ok_or_else(|| EvalError::Type("dot: unit exponent out of range".into()))?;
    let sum: f64 = da.iter().zip(db.iter()).map(|(&x, &y)| x * y).sum();
    Ok((Value::quantity(sum, dim), da.len()))
}

/// `integrate(xs, ys)`: trapezoidal integral of `ys` over `xs`, multiplying dimensions.
fn integrate(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [xs, ys] = args else { return arity("integrate", 2, args.len()) };
    let (dx, ux) = series_of("integrate", xs)?;
    let (dy, uy) = series_of("integrate", ys)?;
    if dx.len() != dy.len() {
        return err(format!("integrate: series of different lengths, {} and {}", dx.len(), dy.len()));
    }
    check_work(work_so_far, dx.len())?;
    let dim = ux.checked_mul(uy).ok_or_else(|| EvalError::Type("integrate: unit exponent out of range".into()))?;
    let mut sum = 0.0;
    for i in 0..dx.len().saturating_sub(1) {
        sum += 0.5 * (dy[i] + dy[i + 1]) * (dx[i + 1] - dx[i]);
    }
    Ok((Value::quantity(sum, dim), dx.len()))
}

/// `grid(cols, rows, dx, dy)` or `grid(cols, rows, dx, dy, stagger)`:
/// a list of `record(id, col, row, x, y)` sharing one `RecordShape`.
fn grid(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let (cols, rows, dx, dy, stagger) = match args {
        [c, r, dx, dy] => (c, r, dx, dy, 0.0),
        [c, r, dx, dy, s] => (c, r, dx, dy, plain_number("grid", s)?),
        _ => return arity("grid", 4, args.len()),
    };
    let cols = count("grid", cols, work_so_far)?;
    let rows = count("grid", rows, work_so_far)?;
    let total = cols.saturating_mul(rows);
    if total > MAX_SAMPLES {
        return err(format!("grid: at most {MAX_SAMPLES} points, asked for {total}"));
    }
    check_work(work_so_far, total)?;
    let (dx, dy, dim) = two_same("grid", dx, dy)?;
    if total == 0 {
        return Ok((Value::list(Vec::new()), 0));
    }
    let shape = grid_shape();
    let mut out = Vec::with_capacity(total);
    let mut id = 0usize;
    for r in 0..rows {
        let shift = if r % 2 == 1 { stagger } else { 0.0 };
        let y = Value::quantity(r as f64 * dy, dim);
        for c in 0..cols {
            let x = Value::quantity((c as f64 + shift) * dx, dim);
            // Sorted keys: col, id, row, x, y
            out.push(Value::record_with_shape(
                shape.clone(),
                [Value::Number(c as f64), Value::Number(id as f64), Value::Number(r as f64), x, y.clone()],
            ));
            id += 1;
        }
    }
    Ok((Value::list(out), total))
}

/// `dist_seg(px, py, x0, y0, x1, y1)`: shortest distance from `(px, py)` to
/// segment `(x0, y0)–(x1, y1)`. Supports units and series broadcasting.
fn dist_seg(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    if args.len() != 6 {
        return arity("dist_seg", 6, args.len());
    }
    let any_series = args.iter().any(|a| matches!(a, Value::Series { .. }));
    let parts: Vec<Arg> = args.iter().map(|a| numeric("dist_seg", a)).collect::<Result<_, _>>()?;
    let n = common_len("dist_seg", &parts)?;
    let dim = same_dim("dist_seg", &parts, &[0, 1, 2, 3, 4, 5])?;
    if any_series && n == 0 {
        return Ok((Value::series(Vec::new(), dim), 0));
    }
    let seg_dist = |px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64| -> f64 {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = dx.hypot(dy);
        if !len.is_finite() {
            return f64::NAN;
        }
        if len == 0.0 {
            return (px - x0).hypot(py - y0);
        }
        let (ux, uy) = (dx / len, dy / len);
        let proj = ((px - x0) * ux + (py - y0) * uy).clamp(0.0, len);
        (px - (x0 + proj * ux)).hypot(py - (y0 + proj * uy))
    };
    if !any_series {
        let d = seg_dist(parts[0].at(0), parts[1].at(0), parts[2].at(0), parts[3].at(0), parts[4].at(0), parts[5].at(0));
        return Ok((Value::quantity(d, dim), 0));
    }
    check_work(work_so_far, n)?;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        out.push(seg_dist(parts[0].at(i), parts[1].at(i), parts[2].at(i), parts[3].at(i), parts[4].at(i), parts[5].at(i)));
    }
    Ok((Value::series(out, dim), n))
}

fn as_geometry(func: &str, v: &Value, work_so_far: u64) -> Result<(Arc<crate::geometry::Geometry>, usize), EvalError> {
    match v {
        Value::Geometry(g) => Ok((g.clone(), 0)),
        Value::Str(t) | Value::Enum(t) => {
            let cost = t.len() / 8 + 1;
            check_work(work_so_far, cost)?;
            let g = crate::geometry::Geometry::from_svg_path(t).map(Arc::new).map_err(EvalError::Type)?;
            Ok((g, cost))
        }
        other => err(format!("{func} takes a path geometry, got {}", other.kind().name())),
    }
}

/// `path_len(geo)`: total arc length of a path's outline in document pixels (O(1) cached).
fn path_len(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [g] = args else { return arity("path_len", 1, args.len()) };
    let (geo, parse_cost) = as_geometry("path_len", g, work_so_far)?;
    let build_cost = if geo.has_arclen_table() { 0 } else { geo.anchor_count().max(1) };
    let cost = parse_cost.saturating_add(build_cost).max(1);
    check_work(work_so_far, cost)?;
    Ok((Value::Number(geo.arclen_table().total_len()), cost))
}

/// `path_at(geo, t)`: `record(x, y)` (or a list of them when `t` is a series)
/// at arc-length fraction `t` (`0..=1`) along `geo`, using a cached O(log S) table.
fn path_at(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [g, t] = args else { return arity("path_at", 2, args.len()) };
    let (geo, parse_cost) = as_geometry("path_at", g, work_so_far)?;
    let build_cost = if geo.has_arclen_table() { 0 } else { geo.anchor_count().max(1) };
    let shape = pt_shape();
    let sample_rec = |table: &crate::geometry::ArcLenTable, u: f64| {
        let (x, y) = match table.sample(u) {
            Some((p, _)) => (p.x, p.y),
            None => (f64::NAN, f64::NAN),
        };
        Value::record_with_shape(shape.clone(), [Value::Number(x), Value::Number(y)])
    };
    match numeric("path_at", t)? {
        Arg::One(u, d) if d.is_none() => {
            let cost = parse_cost.saturating_add(build_cost).max(1);
            check_work(work_so_far, cost)?;
            let table = geo.arclen_table();
            Ok((sample_rec(table, u), cost))
        }
        Arg::Many(us, d) if d.is_none() => {
            let cost = parse_cost.saturating_add(build_cost).saturating_add(us.len()).max(1);
            check_work(work_so_far, cost)?;
            let table = geo.arclen_table();
            let out: Vec<Value> = us.iter().map(|&u| sample_rec(table, u)).collect();
            Ok((Value::list(out), cost))
        }
        a => err(format!("path_at: fraction must be a plain number or series, got {}", describe(a.dim()))),
    }
}

/// `path_tangent(geo, t)`: tangent angle in radians (or a series of radians when
/// `t` is a series) at arc-length fraction `t` along `geo`, using a cached O(log S) table.
fn path_tangent(args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let [g, t] = args else { return arity("path_tangent", 2, args.len()) };
    let (geo, parse_cost) = as_geometry("path_tangent", g, work_so_far)?;
    let build_cost = if geo.has_arclen_table() { 0 } else { geo.anchor_count().max(1) };
    let sample_ang = |table: &crate::geometry::ArcLenTable, u: f64| match table.sample(u) {
        Some((_, v)) if v.hypot() > 0.0 => v.y.atan2(v.x),
        _ => f64::NAN,
    };
    match numeric("path_tangent", t)? {
        Arg::One(u, d) if d.is_none() => {
            let cost = parse_cost.saturating_add(build_cost).max(1);
            check_work(work_so_far, cost)?;
            let table = geo.arclen_table();
            Ok((Value::Number(sample_ang(table, u)), cost))
        }
        Arg::Many(us, d) if d.is_none() => {
            let cost = parse_cost.saturating_add(build_cost).saturating_add(us.len()).max(1);
            check_work(work_so_far, cost)?;
            let table = geo.arclen_table();
            let out: Vec<f64> = us.iter().map(|&u| sample_ang(table, u)).collect();
            Ok((Value::series(out, Dim::NONE), cost))
        }
        a => err(format!("path_tangent: fraction must be a plain number or series, got {}", describe(a.dim()))),
    }
}

// ---------------------------------------------------------------------------
// Colours
// ---------------------------------------------------------------------------

fn colour(func: &str, args: &[Value]) -> Result<Value, EvalError> {
    let num = |i: usize| plain_number(func, &args[i]);
    let rgba = |r: f64, g: f64, b: f64, a: f64| Value::Color([r, g, b, a].map(|c| c.clamp(0.0, 1.0) as f32));
    match func {
        // CSS's: channels 0–255, alpha 0–1.
        "rgb" => {
            if !(3..=4).contains(&args.len()) {
                return arity(func, 3, args.len());
            }
            let a = if args.len() == 4 { num(3)? } else { 1.0 };
            Ok(rgba(num(0)? / 255.0, num(1)? / 255.0, num(2)? / 255.0, a))
        }
        // CSS's: hue in degrees, saturation and lightness 0–100, alpha 0–1.
        "hsl" => {
            if !(3..=4).contains(&args.len()) {
                return arity(func, 3, args.len());
            }
            let (h, s, l) = (num(0)?.rem_euclid(360.0) / 360.0, (num(1)? / 100.0).clamp(0.0, 1.0), (num(2)? / 100.0).clamp(0.0, 1.0));
            let a = if args.len() == 4 { num(3)? } else { 1.0 };
            let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
            let p = 2.0 * l - q;
            let hue = |t: f64| {
                let t = t.rem_euclid(1.0);
                if t < 1.0 / 6.0 {
                    p + (q - p) * 6.0 * t
                } else if t < 0.5 {
                    q
                } else if t < 2.0 / 3.0 {
                    p + (q - p) * (2.0 / 3.0 - t) * 6.0
                } else {
                    p
                }
            };
            Ok(rgba(hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0), a))
        }
        "mix" => {
            let [c1, c2, t] = args else { return arity(func, 3, args.len()) };
            let (Some(c1), Some(c2)) = (c1.as_color(), c2.as_color()) else { return err("mix takes two colours and a fraction") };
            let t = plain_number(func, t)?.clamp(0.0, 1.0) as f32;
            Ok(Value::Color(std::array::from_fn(|i| c1[i] + (c2[i] - c1[i]) * t)))
        }
        // Visible light's colour for a wavelength (a length, or plain nm),
        // dimming toward the ends of the visible range.
        _ => {
            let [w] = args else { return arity(func, 1, args.len()) };
            let nm = match w.as_quantity() {
                Some((x, d)) if d.is_none() => x,
                Some((x, d)) if d == Dim::LENGTH => x * 1e9,
                _ => return err("spectrum takes a wavelength: a length (550 nm) or a plain number of nanometres"),
            };
            let (r, g, b) = match nm {
                w if (380.0..440.0).contains(&w) => (-(w - 440.0) / 60.0, 0.0, 1.0),
                w if (440.0..490.0).contains(&w) => (0.0, (w - 440.0) / 50.0, 1.0),
                w if (490.0..510.0).contains(&w) => (0.0, 1.0, -(w - 510.0) / 20.0),
                w if (510.0..580.0).contains(&w) => ((w - 510.0) / 70.0, 1.0, 0.0),
                w if (580.0..645.0).contains(&w) => (1.0, -(w - 645.0) / 65.0, 0.0),
                w if (645.0..=780.0).contains(&w) => (1.0, 0.0, 0.0),
                _ => (0.0, 0.0, 0.0),
            };
            let fade = match nm {
                w if (380.0..420.0).contains(&w) => 0.3 + 0.7 * (w - 380.0) / 40.0,
                w if (700.0..=780.0).contains(&w) => 0.3 + 0.7 * (780.0 - w) / 80.0,
                w if (420.0..700.0).contains(&w) => 1.0,
                _ => 0.0,
            };
            let a = if (380.0..=780.0).contains(&nm) { 1.0 } else { 0.0 };
            Ok(rgba(r * fade, g * fade, b * fade, a))
        }
    }
}

// ---------------------------------------------------------------------------
// Paths from numbers (plans/specs/plot.md §2.1)
// ---------------------------------------------------------------------------

/// An SVG arc from the pen to `to`, as the SVG parser draws it: cubics
/// within 0.1 px (kurbo's tolerance there), or a line when the arc is
/// degenerate.
fn svg_arc(path: &mut kurbo::BezPath, from: kurbo::Point, to: kurbo::Point, r: f64, large_arc: bool, sweep: bool) {
    let arc = kurbo::SvgArc { from, to, radii: kurbo::Vec2::new(r, r), x_rotation: 0.0, large_arc, sweep };
    match kurbo::Arc::from_svg_arc(&arc) {
        Some(arc) => arc.to_cubic_beziers(0.1, |p1, p2, p3| path.curve_to(p1, p2, p3)),
        None => path.line_to(to),
    }
}

/// Plain-number coordinate arguments, each a series or one number.
fn coords<'a>(func: &str, args: &'a [Value]) -> Result<(Vec<Arg<'a>>, usize), EvalError> {
    let parts: Vec<Arg> = args.iter().map(|a| numeric(func, a)).collect::<Result<_, _>>()?;
    for (i, p) in parts.iter().enumerate() {
        if !p.dim().is_none() {
            return err(format!("{func}: argument {} is {}; coordinates are plain numbers (pixels), so divide by a unit first", i + 1, describe(p.dim())));
        }
    }
    let n = common_len(func, &parts)?;
    Ok((parts, n))
}

/// The runs of finite points in `x`, `y`: a non-finite sample ends a run.
fn runs(x: Arg, y: Arg, n: usize) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur = Vec::new();
    for i in 0..n {
        let (px, py) = (x.at(i), y.at(i));
        if px.is_finite() && py.is_finite() {
            cur.push((px, py));
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn path_data(func: &str, args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let need = match func {
        "points" | "polygon" | "smooth" => 2,
        "circles" | "area" => 3,
        "arc" => 5,
        "bezier" => 8,
        _ => 4,
    };
    if args.len() != need {
        return arity(func, need, args.len());
    }
    let (p, n) = coords(func, args)?;
    check_work(work_so_far, n)?;
    use kurbo::Point as P;
    let mut path = kurbo::BezPath::new();
    match func {
        // Each run of finite points is a contour: a break starts a new one.
        "points" | "polygon" => {
            for run in runs(p[0], p[1], n) {
                path.move_to(P::new(run[0].0, run[0].1));
                for &(x, y) in &run[1..] {
                    path.line_to(P::new(x, y));
                }
                if func == "polygon" {
                    path.close_path();
                }
            }
        }
        // Catmull-Rom through the points, as cubic Béziers.
        "smooth" => {
            for run in runs(p[0], p[1], n) {
                path.move_to(P::new(run[0].0, run[0].1));
                for i in 0..run.len().saturating_sub(1) {
                    let at = |k: isize| run[k.clamp(0, run.len() as isize - 1) as usize];
                    let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
                    let c1 = P::new(p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
                    let c2 = P::new(p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
                    path.curve_to(c1, c2, P::new(p2.0, p2.1));
                }
            }
        }
        // Two half arcs from the leftmost point, as `a r,r 0 1,0 2r,0` drew.
        "circles" => {
            for i in 0..n {
                let (x, y, r) = (p[0].at(i), p[1].at(i), p[2].at(i).abs());
                if x.is_finite() && y.is_finite() && r.is_finite() && r > 0.0 {
                    let (left, right) = (P::new(x - r, y), P::new(x + r, y));
                    path.move_to(left);
                    svg_arc(&mut path, left, right, r, true, false);
                    svg_arc(&mut path, right, left, r, true, false);
                    path.close_path();
                }
            }
        }
        // segments(x0, y0, x1, y1): one line per element; line is its name
        // for one.
        "segments" | "line" => {
            for i in 0..n {
                let (x0, y0, x1, y1) = (p[0].at(i), p[1].at(i), p[2].at(i), p[3].at(i));
                if [x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
                    path.move_to(P::new(x0, y0));
                    path.line_to(P::new(x1, y1));
                }
            }
        }
        // arc(cx, cy, r, a0, a1): the circle's arc from angle a0 to a1
        // (radians, from +x towards +y, so clockwise on screen).
        "arc" => {
            for i in 0..n {
                let (cx, cy, r, a0, a1) = (p[0].at(i), p[1].at(i), p[2].at(i).abs(), p[3].at(i), p[4].at(i));
                if ![cx, cy, r, a0, a1].iter().all(|v| v.is_finite()) || r == 0.0 {
                    continue;
                }
                let at = |a: f64| P::new(cx + r * a.cos(), cy + r * a.sin());
                let sweep = a1 >= a0;
                let span = (a1 - a0).abs();
                path.move_to(at(a0));
                if span >= std::f64::consts::TAU - 1e-9 {
                    // A whole turn is two half arcs (SVG draws no arc to its own start).
                    let mid = a0 + (a1 - a0) / 2.0;
                    svg_arc(&mut path, at(a0), at(mid), r, false, sweep);
                    svg_arc(&mut path, at(mid), at(a0), r, false, sweep);
                } else {
                    svg_arc(&mut path, at(a0), at(a1), r, span > std::f64::consts::PI, sweep);
                }
            }
        }
        // bezier(x0, y0, c1x, c1y, c2x, c2y, x1, y1): one cubic per element,
        // a fiber's or a wire's route.
        "bezier" => {
            for i in 0..n {
                let v: Vec<f64> = (0..8).map(|k| p[k].at(i)).collect();
                if v.iter().all(|x| x.is_finite()) {
                    path.move_to(P::new(v[0], v[1]));
                    path.curve_to(P::new(v[2], v[3]), P::new(v[4], v[5]), P::new(v[6], v[7]));
                }
            }
        }
        // bars(xs, ys, base, w): one rectangle per point, centred on x.
        "bars" => {
            for i in 0..n {
                let (x, y, base, w) = (p[0].at(i), p[1].at(i), p[2].at(i), p[3].at(i).abs());
                if [x, y, base, w].iter().all(|v| v.is_finite()) {
                    let (l, r) = (x - w / 2.0, x + w / 2.0);
                    path.move_to(P::new(l, base));
                    path.line_to(P::new(l, y));
                    path.line_to(P::new(r, y));
                    path.line_to(P::new(r, base));
                    path.close_path();
                }
            }
        }
        // area(xs, ys, base): each run closed down to y = base.
        _ => {
            let b = if n == 0 { f64::NAN } else { p[2].at(0) };
            if b.is_finite() {
                for run in runs(p[0], p[1], n) {
                    let (first, last) = (run[0], run[run.len() - 1]);
                    path.move_to(P::new(first.0, b));
                    for &(x, y) in &run {
                        path.line_to(P::new(x, y));
                    }
                    path.line_to(P::new(last.0, b));
                    path.close_path();
                }
            }
        }
    }
    Ok((Value::Geometry(std::sync::Arc::new(crate::geometry::Geometry::from_bez(&path))), n))
}
