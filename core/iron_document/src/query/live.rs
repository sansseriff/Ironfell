//! What a live model answers (plans/specs/one-graph.md §3.3): the items,
//! fields and outputs that changed, as the bytes `src-ui/runtime/pack.ts`
//! writes (its head says how), and the picture they are applied to. Unlike
//! an answer to a query, one of these is never dropped: the next builds on
//! it.

use crate::units::Dim;
use crate::value::{RecordShape, Value};
use std::collections::HashMap;
use std::sync::Arc;

const FRESH: u8 = 1;
const FAILED: u8 = 2;
const WRITES: u8 = 4;
const ITEMS: u8 = 8;
const ORDER: u8 = 16;
const OUTPUTS: u8 = 32;
const SIZE: u8 = 64;
const RUNS: u8 = 128;

/// One model's part of an answer.
#[derive(Debug, Default)]
pub struct Answer {
    pub node: String,
    /// The ask it answers; 0 when none did, its upstream having changed.
    pub seq: u64,
    /// It has everything: what was held is forgotten.
    pub fresh: bool,
    pub failed: Option<String>,
    /// The action it ran and what that set.
    pub action: Option<(String, serde_json::Value)>,
    items: Vec<(String, Item)>,
    order: Option<Vec<String>>,
    outputs: Option<Value>,
    size: Option<[f64; 2]>,
    /// It has a clock that runs: it is to be given time.
    pub runs: bool,
}

#[derive(Debug)]
enum Item {
    Gone,
    /// The list it is in, and all of it.
    Whole(usize, Value),
    Fields(Value),
}

/// The lists a model's items are in, as `query.value` names them.
const LISTS: [&str; 3] = ["scene", "rasters", "lines"];

/// What a live model shows: `query.value`, and where each item is in it.
#[derive(Clone, Default)]
pub struct Picture {
    lists: [Vec<Value>; 3],
    at: HashMap<String, (usize, usize)>,
    value: Option<Value>,
}

impl Picture {
    pub fn value(&self) -> Option<&Value> {
        self.value.as_ref()
    }

    /// Apply an answer that did not fail. Items and fields that did not
    /// change stay the same objects, so what compares them sees it at once.
    pub fn apply(&mut self, a: &mut Answer) -> Result<(), String> {
        if a.fresh {
            *self = Picture { value: self.value.take(), ..Default::default() };
        }
        let mut touched = [a.fresh; 3];
        let mut whole: HashMap<String, (usize, Value)> = HashMap::new();
        for (id, item) in std::mem::take(&mut a.items) {
            match (item, self.at.get(&id).copied()) {
                (Item::Fields(new), Some((l, i))) => {
                    self.lists[l][i] = with(&self.lists[l][i], new)?;
                    touched[l] = true;
                }
                (Item::Whole(l, new), Some((was, i))) if was == l => {
                    self.lists[l][i] = kept(&self.lists[l][i], new);
                    touched[l] = true;
                }
                (Item::Whole(l, new), _) => {
                    whole.insert(id, (l, new));
                }
                (Item::Gone, _) => {}
                (Item::Fields(_), None) => return Err(format!("item {id} changed before it was there")),
            }
        }
        if let Some(order) = a.order.take() {
            let mut lists: [Vec<Value>; 3] = Default::default();
            let mut at = HashMap::with_capacity(order.len());
            for id in order {
                let (l, v) = match (whole.remove(&id), self.at.get(&id)) {
                    (Some(new), _) => new,
                    (None, Some(&(l, i))) => (l, self.lists[l][i].clone()),
                    (None, None) => return Err(format!("item {id} was never sent")),
                };
                lists[l].push(v);
                at.insert(id, (l, lists[l].len() - 1));
            }
            for l in 0..3 {
                touched[l] |= lists[l] != self.lists[l];
            }
            (self.lists, self.at) = (lists, at);
        } else if let Some(id) = whole.keys().next() {
            return Err(format!("item {id} came without its place"));
        }
        let old = self.value.take();
        let field = |k: &str| old.as_ref().and_then(|v| v.field(k)).cloned();
        let mut out: Vec<(&str, Value)> = LISTS.iter().enumerate().map(|(l, k)| (*k, if touched[l] { None } else { field(k) }.unwrap_or_else(|| Value::list(self.lists[l].clone())))).collect();
        let data = field("data").filter(|_| !a.fresh);
        out.push(("data", match (data, a.outputs.take()) {
            (Some(old), Some(new)) => over(&old, new),
            (old, new) => new.or(old).unwrap_or_else(|| Value::record("record", [] as [(&str, Value); 0])),
        }));
        let size = a.size.map(|[w, h]| Value::record("record", [("w", Value::Number(w)), ("h", Value::Number(h))])).or_else(|| field("size"));
        out.extend(size.map(|s| ("size", s)));
        self.value = Some(Value::record("record", out));
        Ok(())
    }
}

/// `old` with the fields of `new`, all of which it has.
fn with(old: &Value, new: Value) -> Result<Value, String> {
    let (Value::Record { shape, vals }, Value::Record { shape: of, vals: new }) = (old, new) else { return Err("an item is a record".into()) };
    let mut vals = vals.clone();
    let slots = Arc::make_mut(&mut vals);
    for (k, v) in of.keys().iter().zip(new.iter()) {
        let i = shape.index(k).ok_or_else(|| format!("an item has no field {k}"))?;
        slots[i] = kept(&slots[i], v.clone());
    }
    Ok(Value::Record { shape: shape.clone(), vals })
}

/// `old` with the fields of `new`, some of which it may not have.
fn over(old: &Value, new: Value) -> Value {
    let (Value::Record { shape, vals }, Value::Record { shape: of, vals: news }) = (old, &new) else { return new };
    let all = shape.keys().iter().zip(vals.iter()).filter(|(k, _)| of.index(k).is_none()).map(|(k, v)| (*k, v.clone()));
    Value::record("record", all.chain(of.keys().iter().zip(news.iter()).map(|(k, v)| (*k, old.field(k).map_or_else(|| v.clone(), |o| kept(o, v.clone()))))))
}

/// `new`, or as much of `old` as is equal to it.
fn kept(old: &Value, new: Value) -> Value {
    match (old, new) {
        (Value::Record { shape: a, vals: was }, Value::Record { shape: b, vals }) if a == &b => {
            let vals: Vec<Value> = was.iter().zip(vals.iter()).map(|(o, n)| kept(o, n.clone())).collect();
            Value::Record { shape: a.clone(), vals: vals.into() }
        }
        (old, new) if *old == new => old.clone(),
        (_, new) => new,
    }
}

/// Every model's part of a packet.
pub fn read(bytes: &[u8]) -> Result<Vec<Answer>, String> {
    let mut r = Reader { rest: bytes, texts: Vec::new(), shapes: Vec::new() };
    let mut out = Vec::new();
    while !r.rest.is_empty() {
        out.push(r.model().ok_or("a live model's answer is cut short or malformed")?);
    }
    Ok(out)
}

struct Reader<'a> {
    rest: &'a [u8],
    texts: Vec<&'a str>,
    /// A record's shape, and which of the fields as sent goes in each place.
    shapes: Vec<(Arc<RecordShape>, Box<[u16]>, usize)>,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.rest.split_at_checked(n)?;
        self.rest = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn int(&mut self) -> Option<usize> {
        self.take(4).map(|b| u32::from_le_bytes(b.try_into().expect("four")) as usize)
    }
    fn float(&mut self) -> Option<f64> {
        self.take(8).map(|b| f64::from_le_bytes(b.try_into().expect("eight")))
    }
    fn text(&mut self) -> Option<&'a str> {
        let known = self.int()?;
        if known > 0 {
            return self.texts.get(known - 1).copied();
        }
        let n = self.int()?;
        let s = std::str::from_utf8(self.take(n)?).ok()?;
        self.texts.push(s);
        Some(s)
    }
    /// `n` things, no more of which are made room for than the bytes can hold.
    fn many<T>(&mut self, n: usize, mut f: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let mut out = Vec::with_capacity(n.min(self.rest.len()));
        for _ in 0..n {
            out.push(f(self)?);
        }
        Some(out)
    }
    fn numbers<const N: usize>(&mut self, of: impl Fn([u8; N]) -> f64) -> Option<Value> {
        let n = self.int()?;
        let raw = self.take(n.checked_mul(N)?)?;
        Some(Value::series(raw.chunks_exact(N).map(|b| of(b.try_into().expect("N"))).collect::<Arc<[f64]>>(), Dim::NONE))
    }
    fn value(&mut self) -> Option<Value> {
        Some(match self.u8()? {
            // As `query::from_plain` has it.
            0 => Value::Number(f64::NAN),
            1 => Value::Bool(false),
            2 => Value::Bool(true),
            3 => Value::Number(self.float()?),
            4 => Value::Str(self.text()?.to_owned()),
            5 => {
                let n = self.int()?;
                Value::list(self.many(n, Self::value)?)
            }
            6 => {
                let known = self.int()?;
                let i = if known > 0 {
                    known - 1
                } else {
                    let n = self.int()?;
                    let keys = self.many(n, Self::text)?;
                    let (shape, order) = RecordShape::from_names("record", &keys);
                    self.shapes.push((shape, order, n));
                    self.shapes.len() - 1
                };
                let n = self.shapes.get(i)?.2;
                let sent = self.many(n, Self::value)?;
                let (shape, order, _) = &self.shapes[i];
                let vals = if order.iter().enumerate().all(|(a, b)| a == *b as usize) { sent } else { order.iter().map(|&k| sent[k as usize].clone()).collect() };
                Value::Record { shape: shape.clone(), vals: vals.into() }
            }
            7 => self.numbers::<8>(f64::from_le_bytes)?,
            8 => self.numbers::<4>(|b| f32::from_le_bytes(b) as f64)?,
            9 => self.numbers::<4>(|b| u32::from_le_bytes(b) as f64)?,
            _ => return None,
        })
    }
    fn item(&mut self) -> Option<(String, Item)> {
        let id = self.text()?.to_owned();
        Some((id, match self.u8()? {
            0 => Item::Gone,
            l @ 1..=3 => Item::Whole(l as usize - 1, self.value()?),
            4 => Item::Fields(self.value()?),
            _ => return None,
        }))
    }
    fn model(&mut self) -> Option<Answer> {
        if self.u8()? != 1 {
            return None;
        }
        let mut a = Answer { node: self.text()?.to_owned(), seq: self.int()? as u64, ..Default::default() };
        let flags = self.u8()?;
        a.fresh = flags & FRESH != 0;
        if flags & FAILED != 0 {
            a.failed = Some(self.text()?.to_owned());
        }
        if flags & WRITES != 0 {
            a.action = Some((self.text()?.to_owned(), serde_json::from_str(self.text()?).ok()?));
        }
        if flags & ITEMS != 0 {
            let n = self.int()?;
            a.items = self.many(n, Self::item)?;
        }
        if flags & ORDER != 0 {
            let n = self.int()?;
            a.order = Some(self.many(n, |r| r.text().map(str::to_owned))?);
        }
        if flags & OUTPUTS != 0 {
            a.outputs = Some(self.value()?);
        }
        a.runs = flags & RUNS != 0;
        if flags & SIZE != 0 {
            a.size = Some([self.float()?, self.float()?]);
        }
        Some(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written by `tests/live-pack.test.ts`, which also says what it holds.
    #[test]
    fn it_reads_what_the_worker_writes_and_applies_it() {
        let packets: Vec<String> = serde_json::from_str(include_str!("../../../../tests/fixtures/live/packets.json")).unwrap();
        let bytes = |hex: &str| (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let mut p = Picture::default();
        let mut shown = Vec::new();
        for hex in &packets[..packets.len() - 1] {
            let raw = bytes(hex);
            for cut in 0..raw.len() {
                assert!(read(&raw[..cut]).is_ok() == (cut == 0), "cut at {cut} of {}", raw.len());
            }
            let mut all = read(&raw).unwrap();
            let last = p.value().cloned();
            p.apply(&mut all[0]).unwrap();
            // What did not change is the same object.
            if let (Some(Value::List(a)), Some(Value::List(b))) = (last.as_ref().and_then(|v| v.field("scene")), p.value().unwrap().field("scene")) {
                for (x, y) in a.iter().zip(b.iter()).filter(|(x, y)| x == y) {
                    let (Value::Record { vals: x, .. }, Value::Record { vals: y, .. }) = (x, y) else { panic!() };
                    assert!(Arc::ptr_eq(x, y));
                }
            }
            shown.push(super::super::to_plain(p.value().unwrap()));
        }
        let want: Vec<serde_json::Value> = serde_json::from_str(packets.last().unwrap()).unwrap();
        for (i, (a, b)) in shown.iter().zip(&want).enumerate() {
            let b = super::super::to_plain(&super::super::from_plain(b));
            for list in ["data", "size", "rasters", "lines", "scene"] {
                assert_eq!(a[list], b[list], "{list} after packet {i}");
            }
        }
        assert_eq!(shown.len(), want.len());
    }
}
