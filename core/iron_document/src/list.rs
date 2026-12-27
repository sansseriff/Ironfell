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
            Value::Array(a) => err(crate::array::refused(func, a)),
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

/// Strict weak order for sorting: ranked by kind (numbers < text < other),
/// numbers by `total_cmp`, text by characters, anything else by how it prints.
pub(crate) fn compare(a: &Value, b: &Value) -> Ordering {
    let rank = |v: &Value| -> u8 {
        if v.as_quantity().is_some() { 0 } else if v.as_str().is_some() { 1 } else { 2 }
    };
    rank(a).cmp(&rank(b)).then_with(|| match (a.as_quantity(), b.as_quantity()) {
        (Some((x, _)), Some((y, _))) => x.total_cmp(&y),
        _ => match (a.as_str(), b.as_str()) {
            (Some(x), Some(y)) => x.cmp(y),
            _ => a.to_string().cmp(&b.to_string()),
        },
    })
}

/// Compare candidate key against current best for `min`/`max`/`min_by`/`max_by`/`argmin`/`argmax`:
/// rejects mixed numeric dimensions and treats `NaN` as worse than any non-NaN number.
fn is_better_key(cand: &Value, best: &Value, want_max: bool, func: &str) -> Result<bool, EvalError> {
    match (cand.as_quantity(), best.as_quantity()) {
        (Some((x, dx)), Some((y, dy))) => {
            if dx != dy {
                return err(format!("{func}: cannot compare {} and {}", cand.describe(), best.describe()));
            }
            if x.is_nan() {
                return Ok(false);
            }
            if y.is_nan() {
                return Ok(true);
            }
            Ok(if want_max { x > y } else { x < y })
        }
        _ => {
            let ord = compare(cand, best);
            Ok(if want_max { ord == Ordering::Greater } else { ord == Ordering::Less })
        }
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
                if is_better_key(&k, &best_key, want_max, func)? {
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
    if x.is_nan() || x == f64::NEG_INFINITY {
        return Ok(0);
    }
    if x == f64::INFINITY {
        return Ok(len);
    }
    let idx = x.round() as isize;
    let n = len as isize;
    let clamped = if idx < 0 { (n + idx).clamp(0, n) } else { idx.clamp(0, n) };
    Ok(clamped as usize)
}

fn merge_records(a: &Value, b: &Value, work_so_far: u64) -> Result<(Value, usize), EvalError> {
    let (Value::Record { shape: sa, vals: va }, Value::Record { shape: sb, vals: vb }) = (a, b) else {
        return err(format!("merge takes two records, got {} and {}", a.kind().name(), b.kind().name()));
    };
    let (ka, kb) = (sa.keys(), sb.keys());
    let cost = check_work(work_so_far, ka.len() + kb.len())?;
    // Both shapes are canonically sorted and interned: merge in O(|a| + |b|) with zero mutex locks.
    let mut keys = Vec::with_capacity(ka.len() + kb.len());
    let mut vals = Vec::with_capacity(ka.len() + kb.len());
    let (mut i, mut j) = (0usize, 0usize);
    while i < ka.len() && j < kb.len() {
        match ka[i].cmp(kb[j]) {
            Ordering::Less => {
                keys.push(ka[i]);
                vals.push(va[i].clone());
                i += 1;
            }
            Ordering::Greater => {
                keys.push(kb[j]);
                vals.push(vb[j].clone());
                j += 1;
            }
            Ordering::Equal => {
                keys.push(kb[j]);
                vals.push(vb[j].clone());
                i += 1;
                j += 1;
            }
        }
    }
    while i < ka.len() {
        keys.push(ka[i]);
        vals.push(va[i].clone());
        i += 1;
    }
    while j < kb.len() {
        keys.push(kb[j]);
        vals.push(vb[j].clone());
        j += 1;
    }
    Ok((
        Value::record_with_shape(RecordShape::from_sorted_interned(sa.kind(), keys.into_boxed_slice()), vals),
        cost,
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
                    (Some(i), _) => crate::vm::here(&vals[i]).map(|v| (v, 0)),
                    (None, Some(fallback)) => Ok((fallback.clone(), 0)),
                    (None, None) => err(format!("{} has no field {name:?}; fields: {}", shape.kind(), shape.keys().join(", "))),
                },
                (Value::Record { .. }, None) => err("get: the field name must be text"),
                (v, _) => crate::vm::here(v).and_then(|v| err(format!("get takes a record, got {}", v.kind().name()))),
            },
            _ => arity(func, 2, args.len()),
        },
        FuncId::Merge => match args {
            [a, b] => merge_records(a, b, work_so_far),
            _ => arity(func, 2, args.len()),
        },
        FuncId::Min | FuncId::Max if first_is_list && args.len() == 1 => match args {
            [Value::List(items)] => (|| {
                if items.is_empty() {
                    return err(format!("{func}: the list is empty"));
                }
                let cost = check_work(work_so_far, items.len())?;
                let want_max = id == FuncId::Max;
                let mut best = &items[0];
                for x in &items[1..] {
                    if is_better_key(x, best, want_max, func)? {
                        best = x;
                    }
                }
                Ok((best.clone(), cost))
            })(),
            _ => arity(func, 1, args.len()),
        },
        FuncId::ArgMin | FuncId::ArgMax => match args {
            [xs] => (|| {
                let view = ListView::of(func, xs)?;
                if view.len() == 0 {
                    return err(format!("{func}: the collection is empty"));
                }
                let cost = check_work(work_so_far, view.len())?;
                let want_max = id == FuncId::ArgMax;
                let best_idx = match view {
                    ListView::Series(data, _) => {
                        let mut bi = 0usize;
                        let mut bv = data[0];
                        for (i, &x) in data.iter().enumerate().skip(1) {
                            if !x.is_nan() && (bv.is_nan() || (want_max && x > bv) || (!want_max && x < bv)) {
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
                            if is_better_key(x, bv, want_max, func)? {
                                bi = i;
                                bv = x;
                            }
                        }
                        bi
                    }
                };
                Ok((Value::Number(best_idx as f64), cost))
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
                let mut cost = check_work(work_so_far, view.len())?;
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
                match view {
                    ListView::Series(data, dim) => {
                        let cost = check_work(work_so_far, data.len())?;
                        let mut seen = crate::tables::HashSet::with_capacity_and_hasher(data.len().min(1024), Default::default());
                        let mut out = Vec::new();
                        for &x in data {
                            let bits = if x.is_nan() {
                                f64::NAN.to_bits()
                            } else if x == 0.0 {
                                0.0f64.to_bits()
                            } else {
                                x.to_bits()
                            };
                            if seen.insert(bits) {
                                out.push(x);
                            }
                        }
                        Ok((Value::series(out, dim), cost))
                    }
                    ListView::List(items) => {
                        let mut out: Vec<Value> = Vec::new();
                        let mut cost = 0usize;
                        for v in items {
                            cost = cost.saturating_add(out.len().max(1));
                            check_work(work_so_far, cost)?;
                            if !out.contains(v) {
                                out.push(v.clone());
                            }
                        }
                        Ok((Value::list(out), cost))
                    }
                }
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
