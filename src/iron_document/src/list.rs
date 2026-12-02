//! Lists and records in expressions (plans/specs/reactivity.md §7).
//!
//! A list is an ordered run of any values; a record is named fields. Both
//! are plain values: changing one element makes a new list, and a repeat's
//! per-item leaves give the fine-grained updates. A series (numbers with
//! one unit, packed) is accepted wherever a list is, and `map` and
//! `filter` over a series give a series back when every result is a number
//! in one unit.

use crate::expr::{Closure, EvalError, MAX_WORK};
use crate::units::Dim;
use crate::value::{RecordShape, Value};
use crate::vm::{FuncId, Vm};
use std::cmp::Ordering;
use std::sync::{Arc, OnceLock};

fn err<T>(m: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::Type(m.into()))
}

fn arity<T>(func: &str, expected: usize, got: usize) -> Result<T, EvalError> {
    Err(EvalError::Arity { func: func.to_owned(), expected, got })
}

fn check_work(work_so_far: u64, add: usize) -> Result<usize, EvalError> {
    if work_so_far.saturating_add(add as u64) > MAX_WORK {
        Err(EvalError::Type(format!("too much work: more than {MAX_WORK} elements or calls in one binding")))
    } else {
        Ok(add)
    }
}

/// Borrowed view over either a `List` or a `Series`, avoiding full-list clones.
#[derive(Clone, Copy)]
pub(crate) enum ListView<'a> {
    List(&'a [Value]),
    Series(&'a [f64], Dim),
}

impl<'a> ListView<'a> {
    pub(crate) fn of(func: &str, v: &'a Value) -> Result<ListView<'a>, EvalError> {
        match v {
            Value::List(items) => Ok(ListView::List(items)),
            Value::Series { data, dim } => Ok(ListView::Series(data, *dim)),
            _ => Err(EvalError::Type(format!("{func} takes a list or a series, got {}", v.kind().name()))),
        }
    }

    #[inline]
    pub(crate) fn len(self) -> usize {
        match self {
            ListView::List(items) => items.len(),
            ListView::Series(data, _) => data.len(),
        }
    }

    #[inline]
    pub(crate) fn is_list(self) -> bool {
        matches!(self, ListView::List(_))
    }

    #[inline]
    pub(crate) fn get(self, i: usize) -> Value {
        match self {
            ListView::List(items) => items[i].clone(),
            ListView::Series(data, dim) => Value::quantity(data[i], dim),
        }
    }
}

fn enum_shape() -> &'static Arc<RecordShape> {
    static SHAPE: OnceLock<Arc<RecordShape>> = OnceLock::new();
    SHAPE.get_or_init(|| RecordShape::sorted("record", &["index", "value"]))
}

pub(crate) fn function<'a>(func: &str, v: &'a Value, expected_arity: usize) -> Result<&'a Closure, EvalError> {
    match v {
        Value::Fn(c) if c.arity() == expected_arity => Ok(c),
        Value::Fn(c) => err(format!("{func}: the function takes {} arguments; {func} gives it {expected_arity}", c.arity())),
        v => err(format!("{func}: expected a function (x => …), got {}", v.kind().name())),
    }
}

/// A series when `packed` and every item is a number in one unit, else a list.
pub(crate) fn gather(items: Vec<Value>, packed: bool) -> Value {
    if packed && !items.is_empty() {
        let dim = items[0].as_quantity().map(|q| q.1);
        if let Some(dim) = dim
            && items.iter().all(|v| v.as_quantity().is_some_and(|q| q.1 == dim))
        {
            return Value::series(items.iter().map(|v| v.as_quantity().expect("checked").0).collect::<Vec<_>>(), dim);
        }
    }
    Value::list(items)
}

/// An order for sorting and a test for `unique`: numbers by magnitude,
/// text by its characters, anything else by how it prints.
pub(crate) fn compare(a: &Value, b: &Value) -> Ordering {
    match (a.as_quantity(), b.as_quantity()) {
        (Some((x, _)), Some((y, _))) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        _ => match (a.as_str(), b.as_str()) {
            (Some(x), Some(y)) => x.cmp(y),
            _ => a.to_string().cmp(&b.to_string()),
        },
    }
}

/// Higher-order list/series combinators with direct `&mut Vm` re-entry.
pub(crate) fn call_hof(id: FuncId, xs: &Value, f: &Value, vm: &mut Vm<'_>) -> Result<Value, EvalError> {
    let func = id.name();
    let f = function(func, f, 1)?;
    let view = ListView::of(func, xs)?;
    match id {
        FuncId::Map => {
            vm.charge(view.len())?;
            let mut out = Vec::with_capacity(view.len());
            match view {
                ListView::List(items) => {
                    for x in items {
                        out.push(vm.call_closure_1(f, x.clone())?);
                    }
                }
                ListView::Series(data, dim) => {
                    for &x in data {
                        out.push(vm.call_closure_1(f, Value::quantity(x, dim))?);
                    }
                }
            }
            Ok(gather(out, !view.is_list()))
        }
        FuncId::Filter => {
            vm.charge(view.len())?;
            match view {
                ListView::List(items) => {
                    let mut out = Vec::new();
                    for x in items {
                        match vm.call_closure_1(f, x.clone())? {
                            Value::Bool(true) => out.push(x.clone()),
                            Value::Bool(false) => {}
                            v => return err(format!("filter: the function must give true or false, got {}", v.kind().name())),
                        }
                    }
                    Ok(Value::list(out))
                }
                ListView::Series(data, dim) => {
                    let mut kept = Vec::new();
                    for &x in data {
                        match vm.call_closure_1(f, Value::quantity(x, dim))? {
                            Value::Bool(true) => kept.push(x),
                            Value::Bool(false) => {}
                            v => return err(format!("filter: the function must give true or false, got {}", v.kind().name())),
                        }
                    }
                    Ok(Value::series(kept, dim))
                }
            }
        }
        FuncId::FlatMap => {
            vm.charge(view.len())?;
            let mut out = Vec::new();
            let mut all_series = !view.is_list();
            for i in 0..view.len() {
                let piece = vm.call_closure_1(f, view.get(i))?;
                let pv = ListView::of("flat_map", &piece)?;
                vm.charge(pv.len())?;
                if pv.is_list() {
                    all_series = false;
                }
                match pv {
                    ListView::List(items) => out.extend(items.iter().cloned()),
                    ListView::Series(data, dim) => out.extend(data.iter().map(|&x| Value::quantity(x, dim))),
                }
            }
            Ok(gather(out, all_series))
        }
        FuncId::SortBy => {
            vm.charge(view.len())?;
            let mut keyed = Vec::with_capacity(view.len());
            match view {
                ListView::List(items) => {
                    for x in items {
                        keyed.push((vm.call_closure_1(f, x.clone())?, x.clone()));
                    }
                }
                ListView::Series(data, dim) => {
                    for &x in data {
                        let v = Value::quantity(x, dim);
                        keyed.push((vm.call_closure_1(f, v.clone())?, v));
                    }
                }
            }
            keyed.sort_by(|a, b| compare(&a.0, &b.0));
            Ok(gather(keyed.into_iter().map(|(_, x)| x).collect(), !view.is_list()))
        }
        FuncId::MinBy | FuncId::MaxBy | FuncId::ArgMin | FuncId::ArgMax => {
            if view.len() == 0 {
                return err(format!("{func}: the collection is empty"));
            }
            vm.charge(view.len())?;
            let want_max = matches!(id, FuncId::MaxBy | FuncId::ArgMax);
            let want_idx = matches!(id, FuncId::ArgMin | FuncId::ArgMax);
            let mut best_idx = 0usize;
            let mut best_key = vm.call_closure_1(f, view.get(0))?;
            for i in 1..view.len() {
                let k = vm.call_closure_1(f, view.get(i))?;
                let better = match (&k, &best_key) {
                    (Value::Number(a), Value::Number(b)) => if want_max { a > b } else { a < b },
                    _ => if want_max { compare(&k, &best_key) == Ordering::Greater } else { compare(&k, &best_key) == Ordering::Less },
                };
                if better {
                    best_idx = i;
                    best_key = k;
                }
            }
            Ok(if want_idx { Value::Number(best_idx as f64) } else { view.get(best_idx) })
        }
        FuncId::Any | FuncId::All => {
            let stop_on = id == FuncId::Any;
            for i in 0..view.len() {
                vm.charge(1)?;
                match vm.call_closure_1(f, view.get(i))? {
                    Value::Bool(b) if b == stop_on => return Ok(Value::Bool(stop_on)),
                    Value::Bool(_) => {}
                    v => return err(format!("{func}: the function must give true or false, got {}", v.kind().name())),
                }
            }
            Ok(Value::Bool(!stop_on))
        }
        _ => Err(EvalError::UnknownFunction(func.to_owned())),
    }
}

/// `find(xs, f)` or `find(xs, f, fallback)`: first element where `f(x)` is true.
pub(crate) fn find_vm(xs: &Value, f: &Value, fallback: Option<&Value>, vm: &mut Vm<'_>) -> Result<Value, EvalError> {
    let f = function("find", f, 1)?;
    let view = ListView::of("find", xs)?;
    for i in 0..view.len() {
        vm.charge(1)?;
        let x = view.get(i);
        match vm.call_closure_1(f, x.clone())? {
            Value::Bool(true) => return Ok(x),
            Value::Bool(false) => {}
            v => return err(format!("find: the function must give true or false, got {}", v.kind().name())),
        }
    }
    match fallback {
        Some(v) => Ok(v.clone()),
        None => err("find: no matching element"),
    }
}

/// `fold(xs, init, (acc, x) => …)`: left fold over a list or series.
pub(crate) fn fold_vm(xs: &Value, mut acc: Value, f: &Value, vm: &mut Vm<'_>) -> Result<Value, EvalError> {
    let f = function("fold", f, 2)?;
    let view = ListView::of("fold", xs)?;
    vm.charge(view.len())?;
    for i in 0..view.len() {
        acc = vm.call_closure_2(f, acc, view.get(i))?;
    }
    Ok(acc)
}

fn slice_bound(v: &Value, len: usize, func: &str) -> Result<usize, EvalError> {
    let Some(x) = v.as_f64() else {
        return err(format!("{func}: index must be a plain number, got {}", v.kind().name()));
    };
    if !x.is_finite() {
        return Ok(0);
    }
    let idx = x.round() as isize;
    let n = len as isize;
    let clamped = if idx < 0 { (n + idx).clamp(0, n) } else { idx.clamp(0, n) };
    Ok(clamped as usize)
}

fn merge_records(a: &Value, b: &Value) -> Result<Value, EvalError> {
    let (Value::Record { shape: sa, vals: va }, Value::Record { shape: sb, vals: vb }) = (a, b) else {
        return err(format!("merge takes two records, got {} and {}", a.kind().name(), b.kind().name()));
    };
    // Both shapes are canonically sorted and interned: merge in O(|a| + |b|) with zero mutex locks.
    let mut keys = Vec::with_capacity(sa.keys.len() + sb.keys.len());
    let mut vals = Vec::with_capacity(sa.keys.len() + sb.keys.len());
    let (mut i, mut j) = (0usize, 0usize);
    while i < sa.keys.len() && j < sb.keys.len() {
        match sa.keys[i].cmp(sb.keys[j]) {
            Ordering::Less => {
                keys.push(sa.keys[i]);
                vals.push(va[i].clone());
                i += 1;
            }
            Ordering::Greater => {
                keys.push(sb.keys[j]);
                vals.push(vb[j].clone());
                j += 1;
            }
            Ordering::Equal => {
                keys.push(sb.keys[j]);
                vals.push(vb[j].clone());
                i += 1;
                j += 1;
            }
        }
    }
    while i < sa.keys.len() {
        keys.push(sa.keys[i]);
        vals.push(va[i].clone());
        i += 1;
    }
    while j < sb.keys.len() {
        keys.push(sb.keys[j]);
        vals.push(vb[j].clone());
        j += 1;
    }
    Ok(Value::record_with_shape(
        Arc::new(RecordShape { kind: sa.kind, keys: keys.into_boxed_slice() }),
        vals,
    ))
}

/// Pure list and record built-ins, returning `(result, work_units)`.
pub(crate) fn call_pure(id: FuncId, args: &[Value], work_so_far: u64) -> Option<Result<(Value, usize), EvalError>> {
    let func = id.name();
    let first_is_list = matches!(args.first(), Some(Value::List(_)));
    Some(match id {
        FuncId::List => check_work(work_so_far, args.len()).map(|w| (Value::list(args.to_vec()), w)),
        FuncId::Record => {
            if args.len() % 2 != 0 {
                return Some(err("record takes name: value pairs, record(id: 3, label: 'a')"));
            }
            let mut fields = Vec::with_capacity(args.len() / 2);
            for pair in args.chunks(2) {
                let Some(name) = pair[0].as_str() else { return Some(err(format!("record: a field name must be text, got {}", pair[0].kind().name()))) };
                fields.push((name, pair[1].clone()));
            }
            Ok((Value::record("record", fields), 0))
        }
        FuncId::Get => match args {
            [r, name] | [r, name, _] => match (r, name.as_str()) {
                (Value::Record { shape, vals }, Some(name)) => match (shape.index(name), args.get(2)) {
                    (Some(i), _) => Ok((vals[i].clone(), 0)),
                    (None, Some(fallback)) => Ok((fallback.clone(), 0)),
                    (None, None) => err(format!("{} has no field {name:?}; fields: {}", shape.kind, shape.keys.join(", "))),
                },
                (Value::Record { .. }, None) => err("get: the field name must be text"),
                (v, _) => err(format!("get takes a record, got {}", v.kind().name())),
            },
            _ => arity(func, 2, args.len()),
        },
        FuncId::Merge => match args {
            [a, b] => merge_records(a, b).map(|v| (v, 0)),
            _ => arity(func, 2, args.len()),
        },
        FuncId::Min | FuncId::Max if first_is_list && args.len() == 1 => match args {
            [Value::List(items)] => {
                if items.is_empty() {
                    return Some(err(format!("{func}: the list is empty")));
                }
                let want_max = id == FuncId::Max;
                let mut best = &items[0];
                for x in &items[1..] {
                    let better = if want_max { compare(x, best) == Ordering::Greater } else { compare(x, best) == Ordering::Less };
                    if better {
                        best = x;
                    }
                }
                Ok((best.clone(), 0))
            }
            _ => arity(func, 1, args.len()),
        },
        FuncId::ArgMin | FuncId::ArgMax => match args {
            [xs] => (|| {
                let view = ListView::of(func, xs)?;
                if view.len() == 0 {
                    return err(format!("{func}: the collection is empty"));
                }
                let want_max = id == FuncId::ArgMax;
                let best_idx = match view {
                    ListView::Series(data, _) => {
                        let mut bi = 0usize;
                        let mut bv = data[0];
                        for (i, &x) in data.iter().enumerate().skip(1) {
                            if (want_max && x > bv) || (!want_max && x < bv) {
                                bi = i;
                                bv = x;
                            }
                        }
                        bi
                    }
                    ListView::List(items) => {
                        let mut bi = 0usize;
                        let mut bv = &items[0];
                        for (i, x) in items.iter().enumerate().skip(1) {
                            let better = if want_max { compare(x, bv) == Ordering::Greater } else { compare(x, bv) == Ordering::Less };
                            if better {
                                bi = i;
                                bv = x;
                            }
                        }
                        bi
                    }
                };
                Ok((Value::Number(best_idx as f64), 0))
            })(),
            _ => arity(func, 1, args.len()),
        },
        FuncId::Slice => match args {
            [xs, start] | [xs, start, _] => (|| {
                let view = ListView::of("slice", xs)?;
                let n = view.len();
                let lo = slice_bound(start, n, "slice")?;
                let hi = match args.get(2) {
                    Some(end) => slice_bound(end, n, "slice")?,
                    None => n,
                };
                let (lo, hi) = if lo <= hi { (lo, hi) } else { (lo, lo) };
                let cost = check_work(work_so_far, hi - lo)?;
                let out = match view {
                    ListView::List(items) => Value::list(items[lo..hi].to_vec()),
                    ListView::Series(data, dim) => Value::series(data[lo..hi].to_vec(), dim),
                };
                Ok((out, cost))
            })(),
            _ => arity(func, 2, args.len()),
        },
        FuncId::Reverse => match args {
            [xs] => (|| {
                let view = ListView::of("reverse", xs)?;
                let cost = check_work(work_so_far, view.len())?;
                let out = match view {
                    ListView::List(items) => Value::list(items.iter().rev().cloned().collect::<Vec<_>>()),
                    ListView::Series(data, dim) => Value::series(data.iter().rev().copied().collect::<Vec<_>>(), dim),
                };
                Ok((out, cost))
            })(),
            _ => arity(func, 1, args.len()),
        },
        FuncId::Flatten => match args {
            [xs] => (|| {
                let view = ListView::of("flatten", xs)?;
                let mut out = Vec::new();
                let mut cost = 0usize;
                for i in 0..view.len() {
                    let elem = view.get(i);
                    let pv = ListView::of("flatten", &elem)?;
                    cost = cost.saturating_add(pv.len());
                    check_work(work_so_far, cost)?;
                    match pv {
                        ListView::List(items) => out.extend(items.iter().cloned()),
                        ListView::Series(data, dim) => out.extend(data.iter().map(|&x| Value::quantity(x, dim))),
                    }
                }
                Ok((Value::list(out), cost))
            })(),
            _ => arity(func, 1, args.len()),
        },
        FuncId::Len if first_is_list => match args {
            [v] => Ok((Value::Number(v.len().unwrap_or(0) as f64), 0)),
            _ => arity(func, 1, args.len()),
        },
        FuncId::At if first_is_list => match args {
            [Value::List(items), i] => match i.as_f64() {
                _ if items.is_empty() => err("at: the list is empty"),
                Some(i) => Ok((items[if i.is_finite() { i.round().clamp(0.0, (items.len() - 1) as f64) as usize } else { 0 }].clone(), 0)),
                None => err(format!("at: the index must be a number, got {}", i.kind().name())),
            },
            _ => arity(func, 2, args.len()),
        },
        FuncId::First | FuncId::Last if first_is_list => match args {
            [Value::List(items)] => match if id == FuncId::First { items.first() } else { items.last() } {
                Some(v) => Ok((v.clone(), 0)),
                None => err(format!("{func}: the list is empty")),
            },
            _ => arity(func, 1, args.len()),
        },
        FuncId::Zip => (|| {
            if args.is_empty() {
                return arity(func, 2, 0);
            }
            let cols: Vec<ListView> = args.iter().map(|a| ListView::of(func, a)).collect::<Result<_, _>>()?;
            let mut cost = 0usize;
            for c in &cols {
                cost = cost.saturating_add(c.len());
                check_work(work_so_far, cost)?;
            }
            let n = cols.iter().map(|c| c.len()).min().unwrap_or(0);
            Ok((Value::list((0..n).map(|i| Value::list(cols.iter().map(|c| c.get(i)).collect::<Vec<_>>())).collect::<Vec<_>>()), cost))
        })(),
        FuncId::Enumerate => match args {
            [xs] => (|| {
                let view = ListView::of(func, xs)?;
                let cost = check_work(work_so_far, view.len())?;
                let shape = enum_shape();
                let mut out = Vec::with_capacity(view.len());
                for i in 0..view.len() {
                    out.push(Value::record_with_shape(shape.clone(), [Value::Number(i as f64), view.get(i)]));
                }
                Ok((Value::list(out), cost))
            })(),
            _ => arity(func, 1, args.len()),
        },
        FuncId::Unique => match args {
            [xs] => (|| {
                let view = ListView::of(func, xs)?;
                let cost = check_work(work_so_far, view.len())?;
                let mut out: Vec<Value> = Vec::new();
                for i in 0..view.len() {
                    let v = view.get(i);
                    if !out.contains(&v) {
                        out.push(v);
                    }
                }
                Ok((gather(out, !view.is_list()), cost))
            })(),
            _ => arity(func, 1, args.len()),
        },
        FuncId::Concat if args.iter().any(|a| matches!(a, Value::List(_))) => (|| {
            let mut out = Vec::new();
            let mut cost = 0usize;
            for a in args {
                let view = ListView::of(func, a)?;
                cost = cost.saturating_add(view.len());
                check_work(work_so_far, cost)?;
                match view {
                    ListView::List(items) => out.extend(items.iter().cloned()),
                    ListView::Series(data, dim) => out.extend(data.iter().map(|&x| Value::quantity(x, dim))),
                }
            }
            Ok((Value::list(out), cost))
        })(),
        _ => return None,
    })
}
