//! Typed arrays (plans/specs/crossing.md §6): many numbers that a program
//! gives, of the kind it gave them (`Float32Array`), beside the lists that
//! formulas work with. A formula passes one on whole, or asks how long it is,
//! for one number, the least or the greatest: what works on all of them is a
//! program. Neither ever becomes the other unless `series(…)`, a program's
//! `Array.from(…)` or a port that asks for a list says so. None is in a file: an action cannot write one.

use crate::expr::EvalError;
use crate::id::NodeId;
use crate::units::Dim;
use crate::value::Value;
use crate::vm::FuncId;
use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

/// By their number in a packet (`src-ui/runtime/pack.ts`).
pub const KINDS: [(&str, usize); 9] = [
    ("Float32Array", 4), ("Float64Array", 8), ("Int8Array", 1), ("Uint8Array", 1), ("Uint8ClampedArray", 1),
    ("Int16Array", 2), ("Uint16Array", 2), ("Int32Array", 4), ("Uint32Array", 4),
];

#[derive(Debug)]
pub struct Array {
    kind: u8,
    /// The numbers as JavaScript has them, the lowest byte first.
    raw: Box<[u8]>,
    /// Which it is of those in an output, where its program runs: another
    /// program is told this, and not the numbers.
    pub(crate) of: Option<Place>,
    /// Its numbers as a list has them, once someone draws or reads them.
    list: OnceLock<Arc<[f64]>>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub node: NodeId,
    pub output: &'static str,
    /// The batch that brought it, as `Reactive::given` has it.
    pub nth: u64,
    /// The how-manieth typed array in the output, as it was sent.
    pub at: u32,
}

/// The same numbers of the same kind, wherever they are: as `same` in
/// `live.ts` has it, 0 is -0 and a gap is a gap.
impl PartialEq for Array {
    fn eq(&self, o: &Array) -> bool {
        fn alike<const N: usize>(a: &[u8], b: &[u8], of: impl Fn([u8; N]) -> f64) -> bool {
            a.as_chunks().0.iter().zip(b.as_chunks().0).all(|(a, b)| a == b || { let (a, b) = (of(*a), of(*b)); a == b || a.is_nan() && b.is_nan() })
        }
        self.kind == o.kind && self.raw.len() == o.raw.len() && match self.kind {
            0 => alike(&self.raw, &o.raw, |b| f32::from_le_bytes(b) as f64),
            1 => alike(&self.raw, &o.raw, f64::from_le_bytes),
            _ => self.raw == o.raw,
        }
    }
}

impl Array {
    /// `None` when there is no such kind, or half a number.
    pub(crate) fn new(kind: u8, raw: &[u8], of: Option<Place>) -> Option<Array> {
        let size = KINDS.get(kind as usize)?.1;
        raw.len().is_multiple_of(size).then(|| Array { kind, raw: raw.into(), of, list: OnceLock::new() })
    }
    pub fn kind(&self) -> u8 {
        self.kind
    }
    pub fn name(&self) -> &'static str {
        KINDS[self.kind as usize].0
    }
    pub fn raw(&self) -> &[u8] {
        &self.raw
    }
    /// Those of a `Float32Array` as they are.
    pub fn f32s(&self) -> Cow<'_, [f32]> {
        // Memory that is shared is aligned well enough, though its type does not say so.
        match bytemuck::try_cast_slice(&self.raw) {
            Ok(all) if self.kind == 0 => Cow::Borrowed(all),
            _ => self.numbers().iter().map(|x| *x as f32).collect(),
        }
    }
    pub fn len(&self) -> usize {
        self.raw.len() / KINDS[self.kind as usize].1
    }
    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }
    /// Its numbers one after the other.
    pub fn numbers(&self) -> &Arc<[f64]> {
        self.list.get_or_init(|| self.read(&self.raw))
    }
    fn read(&self, raw: &[u8]) -> Arc<[f64]> {
        fn all<const N: usize>(raw: &[u8], of: impl Fn([u8; N]) -> f64) -> Arc<[f64]> {
            raw.as_chunks().0.iter().map(|b| of(*b)).collect()
        }
        match self.kind {
            0 => all(raw, |b| f32::from_le_bytes(b) as f64),
            1 => all(raw, f64::from_le_bytes),
            2 => all(raw, |b| i8::from_le_bytes(b) as f64),
            3 | 4 => all(raw, |b: [u8; 1]| b[0] as f64),
            5 => all(raw, |b| i16::from_le_bytes(b) as f64),
            6 => all(raw, |b| u16::from_le_bytes(b) as f64),
            7 => all(raw, |b| i32::from_le_bytes(b) as f64),
            _ => all(raw, |b| u32::from_le_bytes(b) as f64),
        }
    }
    fn at(&self, i: usize) -> f64 {
        let size = KINDS[self.kind as usize].1;
        self.read(&self.raw[i * size..(i + 1) * size])[0]
    }
}
impl std::fmt::Display for Array {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}({})", self.name(), self.len())
    }
}

/// `v` for who draws it, its typed arrays as lists of numbers.
pub(crate) fn listed(v: Value) -> Value {
    match v {
        Value::Array(a) => Value::series(a.numbers().clone(), Dim::NONE),
        Value::Record { shape, vals } if vals.iter().any(holds) => Value::Record { shape, vals: vals.iter().cloned().map(listed).collect() },
        Value::List(items) if items.iter().any(holds) => Value::List(items.iter().cloned().map(listed).collect()),
        v => v,
    }
}
pub(crate) fn holds(v: &Value) -> bool {
    match v {
        Value::Array(_) => true,
        Value::Record { vals, .. } => vals.iter().any(holds),
        Value::List(items) => items.iter().any(holds),
        _ => false,
    }
}

/// What a formula's function makes of its arguments when one is a typed array.
/// `None`: what it makes of any value.
pub(crate) fn call(id: FuncId, args: &[Value], work: u64) -> Option<Result<(Value, usize), EvalError>> {
    let a = args.iter().find_map(|v| match v { Value::Array(a) => Some(a), _ => None })?;
    let fail = |m: String| Some(Err(EvalError::Type(m)));
    let end = |i: Option<usize>| match i {
        Some(i) => Some(Ok((Value::Number(a.at(i)), 1))),
        None => fail(format!("{}: the typed array is empty", id.name())),
    };
    let all = || if work.saturating_add(a.len() as u64) > crate::expr::MAX_WORK { Err(EvalError::Type("too much work in one binding".into())) } else { Ok(a.numbers().clone()) };
    match (id, args) {
        (FuncId::List | FuncId::Record | FuncId::Get | FuncId::Merge | FuncId::Kind, _) => None,
        (FuncId::Len, [_]) => Some(Ok((Value::Number(a.len() as f64), 0))),
        (FuncId::First, [_]) => end((!a.is_empty()).then_some(0)),
        (FuncId::Last, [_]) => end(a.len().checked_sub(1)),
        // Rounded and held in it, as in a list.
        (FuncId::At, [Value::Array(_), Value::Number(i)]) => end(a.len().checked_sub(1).map(|last| if i.is_finite() { i.round().clamp(0., last as f64) as usize } else { 0 })),
        (FuncId::Min | FuncId::Max, [_]) => {
            let up = id == FuncId::Max;
            Some(all().and_then(|xs| {
                let best = xs.iter().copied().filter(|x| !x.is_nan()).reduce(if up { f64::max } else { f64::min });
                if xs.is_empty() { Err(EvalError::Type(format!("{}: the typed array is empty", id.name()))) } else { Ok((Value::Number(best.unwrap_or(f64::NAN)), xs.len())) }
            }))
        }
        (FuncId::Series, [_]) => Some(all().map(|xs| { let n = xs.len(); (Value::series(xs, Dim::NONE), n) })),
        _ => fail(refused(id.name(), a)),
    }
}
/// Why `what` is not done to all of a typed array.
pub(crate) fn refused(what: &str, a: &Array) -> String {
    format!("{what} does not work on a typed array ({a}): a formula passes one on, or reads its len, min, max, first, last or at(…). Work on all of it in the program, or make it a list with series(…)")
}
