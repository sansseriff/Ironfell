//! What a live model answers (plans/specs/one-graph.md §3.3): the shapes,
//! leaves and outputs that changed, as the bytes `src-ui/runtime/pack.ts`
//! writes (its head says how), and the picture they are applied to. Unlike
//! an answer to a query, one of these is never dropped: the next builds on
//! it.

use crate::drawn;
use crate::id::NodeId;
use crate::units::Dim;
use crate::value::{RecordShape, Value};
use crate::tables::HashMap;
use std::collections::BTreeMap;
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
    items: Vec<(u32, Told)>,
    order: Option<Moved>,
    outputs: Option<Value>,
    /// Outputs there are no more.
    gone: Vec<&'static str>,
    size: Option<[f64; 2]>,
    /// It has a clock that runs: it is to be given time.
    pub runs: bool,
}

/// Where the shapes stand otherwise: `gone` of them from the place `at` on
/// went, and these are there now.
#[derive(Debug)]
struct Moved {
    at: usize,
    gone: usize,
    came: Vec<u32>,
}

#[derive(Debug)]
enum Told {
    Gone,
    /// Its kind, its id, and what is said of it.
    Made(usize, String, Said),
    Said(Said),
}

/// Leaves of a shape by their number in its kind, and what each is: `None`
/// is that the program no longer says.
#[derive(Debug)]
struct Said {
    leaves: Vec<(u8, Option<Value>)>,
    about: Option<Value>,
}

/// In place of a leaf's number: what is known of a shape and not drawn.
pub(crate) const ABOUT: u8 = 30;

/// A shape as its program last said it.
#[derive(Clone)]
pub(crate) struct Item {
    pub(crate) id: String,
    pub(crate) kind: usize,
    /// By leaf (`drawn::Kind`).
    pub(crate) values: Vec<Option<Value>>,
    /// Its key, name, `meta` and `drag`.
    pub(crate) about: Value,
    /// Where it stands in the document (`drawn::Places`).
    pub(crate) places: Vec<u32>,
    element: Value,
}

/// What a live model shows: `query.value`, and each shape by its number.
#[derive(Clone, Default)]
pub struct Picture {
    items: HashMap<u32, Item>,
    order: Vec<u32>,
    value: Option<Value>,
    /// Numbers are given anew at each set up, from one: here they go on.
    base: u32,
    next: u32,
    /// What was said and is not written yet.
    said: Vec<(u32, u8)>,
    /// What could not be drawn as it was said.
    wrong: BTreeMap<(u32, u8), String>,
}

impl Picture {
    pub fn value(&self) -> Option<&Value> {
        self.value.as_ref()
    }
    pub(crate) fn item_mut(&mut self, n: u32) -> Option<&mut Item> {
        self.items.get_mut(&n)
    }
    pub(crate) fn take_said(&mut self) -> Vec<(u32, u8)> {
        std::mem::take(&mut self.said)
    }
    pub(crate) fn has_said(&self) -> bool {
        !self.said.is_empty()
    }
    /// What is wrong with a shape, which else shows what it last did.
    pub(crate) fn wrong(&self) -> Option<&String> {
        self.wrong.values().next()
    }

    /// Whether the numbers in an answer are ones that are here.
    fn fits(&self, a: &Answer) -> Result<(), String> {
        let (mut made, mut went) = (HashMap::default(), crate::tables::HashSet::default());
        for (n, t) in &a.items {
            let kind = match t {
                Told::Gone => {
                    made.remove(n);
                    went.insert(*n);
                    continue;
                }
                _ if went.contains(n) => return Err(format!("shape {n} had gone")),
                Told::Made(k, id, _) => {
                    if made.insert(*n, ()).is_some() || !a.fresh && self.items.contains_key(&(self.base + n)) {
                        return Err(format!("shape {n} was there"));
                    }
                    if *k >= drawn::kinds().len() {
                        return Err(format!("{id} is of no kind there is"));
                    }
                    *k
                }
                Told::Said(_) => self.items.get(&(self.base + n)).filter(|_| !a.fresh).ok_or_else(|| format!("shape {n} changed before it was there"))?.kind,
            };
            let (Told::Made(.., said) | Told::Said(said)) = t else { continue };
            if said.leaves.iter().any(|(l, _)| *l as usize >= drawn::kinds()[kind].leaves.len()) {
                return Err(format!("shape {n} has no such leaf"));
            }
        }
        // Every shape that is there stands somewhere, once, and no other does.
        let (at, gone, came) = a.order.as_ref().map_or((0, 0, &[][..]), |o| (o.at, o.gone, &o.came));
        let old: &[u32] = if a.fresh { &[] } else { &self.order };
        let left: crate::tables::HashSet<u32> = at.checked_add(gone).and_then(|end| old.get(at..end)).ok_or("the shapes do not stand as was said")?.iter().map(|n| n - self.base).collect();
        let mut new = crate::tables::HashSet::default();
        if let Some(n) = came.iter().find(|n| !new.insert(**n) || !made.contains_key(*n) && !left.contains(*n)) {
            return Err(format!("shape {n} was never sent, or stands twice"));
        }
        if made.keys().any(|n| !new.contains(n)) || went.iter().any(|n| new.contains(n)) || left.iter().filter(|n| !new.contains(*n)).count() != went.len() || went.iter().any(|n| !left.contains(n)) {
            return Err("a shape went and stands, or came and does not".into());
        }
        Ok(())
    }

    /// Apply an answer that did not fail, all of it or none. A shape, and an
    /// output, that did not change stays the same object, so what compares
    /// them sees it at once.
    pub fn apply(&mut self, a: &mut Answer, node: NodeId) -> Result<(), String> {
        self.fits(a)?;
        if a.fresh {
            *self = Picture { value: self.value.take(), base: self.next, next: self.next, ..Default::default() };
        }
        // The elements of `scene`, in order: those that change, by their place.
        let mut scene = self.value.as_ref().filter(|_| !a.fresh).and_then(|v| v.field("scene")).cloned().unwrap_or_else(|| Value::list(Vec::new()));
        for (n, told) in std::mem::take(&mut a.items) {
            let n = self.base + n;
            match told {
                Told::Gone => {
                    self.items.remove(&n);
                    self.wrong.retain(|(m, _), _| *m != n);
                }
                Told::Made(kind, id, said) => {
                    self.next = self.next.max(n + 1);
                    let about = said.about.clone().unwrap_or_else(|| Value::record("record", [("key", Value::Str(id.clone()))]));
                    let element = drawn::element(&id, &about, kind, node, n);
                    self.items.insert(n, Item { id, kind, values: vec![None; drawn::kinds()[kind].leaves.len()], about, places: Vec::new(), element });
                    self.say(n, said.leaves);
                }
                Told::Said(said) => {
                    self.say(n, said.leaves);
                    let item = self.items.get_mut(&n).expect("fits");
                    if let Some(about) = said.about {
                        if drawn::inert(&about) != drawn::inert(&item.about) {
                            item.element = drawn::element(&item.id, &about, item.kind, node, n);
                            if let (Some(at), Value::List(all)) = (self.order.iter().position(|m| *m == n), &mut scene) {
                                Arc::make_mut(all)[at] = item.element.clone();
                            }
                        }
                        item.about = about;
                        self.said.push((n, ABOUT));
                    }
                }
            }
        }
        if let (Some(Moved { at, gone, came }), Value::List(all)) = (a.order.take(), &scene) {
            let came: Vec<u32> = came.into_iter().map(|n| self.base + n).collect();
            let new = came.iter().map(|n| self.items.get(n).expect("fits").element.clone());
            scene = Value::list(all[..at].iter().cloned().chain(new).chain(all[at + gone..].iter().cloned()).collect::<Vec<_>>());
            self.order.splice(at..at + gone, came);
        }
        let old = self.value.take();
        let field = |k: &str| old.as_ref().and_then(|v| v.field(k)).cloned();
        let mut out: Vec<(&str, Value)> = vec![("scene", scene)];
        let data = field("data").filter(|_| !a.fresh);
        out.push(("data", match (data, a.outputs.take()) {
            (Some(old), Some(new)) => over(&old, new),
            (old, new) => new.or(old).unwrap_or_else(|| Value::record("record", [] as [(&str, Value); 0])),
        }));
        if !a.gone.is_empty() && let Value::Record { shape, vals } = &out[1].1 {
            let left: Vec<_> = shape.keys().iter().zip(vals.iter()).filter(|(k, _)| !a.gone.contains(k)).map(|(k, v)| (*k, v.clone())).collect();
            out[1].1 = Value::record("record", left);
        }
        let size = match a.size {
            Some([0., 0.]) => None,
            Some([w, h]) => Some(Value::record("record", [("w", Value::Number(w)), ("h", Value::Number(h))])),
            None => field("size").filter(|_| !a.fresh),
        };
        out.extend(size.map(|s| ("size", s)));
        self.value = Some(Value::record("record", out));
        Ok(())
    }

    /// Hold what is said of shape `n`, as its leaves have it.
    fn say(&mut self, n: u32, leaves: Vec<(u8, Option<Value>)>) {
        let item = self.items.get_mut(&n).expect("held");
        for (l, v) in leaves {
            let path = drawn::kinds()[item.kind].leaves[l as usize];
            let v = match v.map(|v| crate::graph::as_leaf_kind(path, v, item.values[l as usize].as_ref())).transpose() {
                Ok(v) => v,
                Err(why) => {
                    let key = item.about.field("key").map(|k| k.to_string()).unwrap_or_default();
                    self.wrong.insert((n, l), format!("{} {key}: {path}: {why}", drawn::kinds()[item.kind].name));
                    continue;
                }
            };
            self.wrong.remove(&(n, l));
            item.values[l as usize] = v;
            self.said.push((n, l));
        }
    }
}

/// `old` with the fields of `new`, some of which it may not have.
fn over(old: &Value, new: Value) -> Value {
    let (Value::Record { shape, vals }, Value::Record { shape: of, vals: news }) = (old, &new) else { return new };
    // The names stay when it only has new values.
    if let Some(at) = of.keys().iter().map(|k| shape.index(k)).collect::<Option<Vec<_>>>() {
        let mut vals = vals.clone();
        for (i, v) in at.into_iter().zip(news.iter()) {
            let now = kept(&vals[i], v.clone());
            Arc::make_mut(&mut vals)[i] = now;
        }
        return Value::Record { shape: shape.clone(), vals };
    }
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

/// A packet of one model's whole answer, kept without saying whose it is, as
/// the answer to `seq` of `node`: what a baked preview or a test answers with.
pub fn addressed(node: NodeId, seq: u64, kept: &[u8]) -> Vec<u8> {
    // 1, an empty text (a new one, of no length), and the number of the ask.
    let of = node.to_string();
    let mut out = vec![1, 0, 0, 0, 0];
    out.extend((of.len() as u32).to_le_bytes());
    out.extend(of.bytes());
    out.extend((seq as u32).to_le_bytes());
    out.extend(&kept[13..]);
    out
}

/// Bytes written as hexadecimal digits.
pub fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).filter_map(|i| u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()).collect()
}

/// Every model's part of a packet.
pub fn read(bytes: &[u8]) -> Result<Vec<Answer>, String> {
    let mut r = Reader { rest: bytes, texts: Vec::new(), shapes: Vec::new(), deep: 0 };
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
    /// How many values the one being read is in.
    deep: u32,
}
/// More than `data` in `model/live.ts` lets through.
const DEEPEST: u32 = 80;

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
        self.deep += 1;
        let v = (self.deep <= DEEPEST).then(|| self.value_in()).flatten();
        self.deep -= 1;
        v
    }
    fn value_in(&mut self) -> Option<Value> {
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
                let i = self.shape()?;
                let n = self.shapes[i].2;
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
    /// The place in `shapes` of a record's.
    fn shape(&mut self) -> Option<usize> {
        let known = self.int()?;
        if known > 0 {
            return (known <= self.shapes.len()).then(|| known - 1);
        }
        // Places of fields are 16 bits.
        let n = self.int().filter(|n| *n <= u16::MAX as usize)?;
        let keys = self.many(n, Self::text)?;
        let (shape, order) = RecordShape::from_names("record", &keys);
        self.shapes.push((shape, order, n));
        Some(self.shapes.len() - 1)
    }
    /// The outputs that changed, and those that are gone.
    fn outputs(&mut self) -> Option<(Value, Vec<&'static str>)> {
        if self.u8()? != 6 {
            return None;
        }
        let i = self.shape()?;
        let (mut there, mut gone) = (Vec::new(), Vec::new());
        // `order` has, for each name of the shape, its place as sent.
        let mut names = vec![""; self.shapes[i].2];
        let (shape, order, _) = &self.shapes[i];
        shape.keys().iter().zip(order).for_each(|(k, at)| names[*at as usize] = k);
        for name in names {
            if self.rest.first()? == &10 {
                self.rest = &self.rest[1..];
                gone.push(name);
            } else {
                there.push((name, self.value()?));
            }
        }
        Some((Value::record("record", there), gone))
    }
    fn said(&mut self) -> Option<Said> {
        let mask = self.int()?;
        let leaves = (0..ABOUT).filter(|l| mask & (1 << l) != 0).map(|l| {
            // Nothing in place of a value: the program no longer says it.
            if self.rest.first()? == &0 {
                self.rest = &self.rest[1..];
                return Some((l, None));
            }
            Some((l, Some(self.value()?)))
        }).collect::<Option<Vec<_>>>()?;
        Some(Said { leaves, about: if mask & (1 << ABOUT) != 0 { Some(self.value()?) } else { None } })
    }
    fn item(&mut self) -> Option<(u32, Told)> {
        let n = self.int().filter(|n| *n < 1 << 30)? as u32;
        Some((n, match self.u8()? {
            0 => Told::Gone,
            1 => Told::Made(self.u8()? as usize, self.text()?.to_owned(), self.said()?),
            2 => Told::Said(self.said()?),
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
            let (at, gone, n) = (self.int()?, self.int()?, self.int()?);
            a.order = Some(Moved { at, gone, came: self.many(n, |r| r.int().map(|n| n as u32))? });
        }
        if flags & OUTPUTS != 0 {
            let (there, gone) = self.outputs()?;
            (a.outputs, a.gone) = (Some(there), gone);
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
        let node = NodeId::from_raw(7);
        let mut p = Picture::default();
        let mut shown = Vec::new();
        for hex in &packets[..packets.len() - 1] {
            let raw = unhex(hex);
            for cut in 0..raw.len() {
                assert!(read(&raw[..cut]).is_ok() == (cut == 0), "cut at {cut} of {}", raw.len());
            }
            let mut all = read(&raw).unwrap();
            let order = all[0].order.is_some();
            let last = p.value().cloned();
            p.apply(&mut all[0], node).unwrap();
            assert_eq!(p.wrong(), None);
            // The list is the same object while no shape comes, goes or moves.
            if let (Some(Value::List(a)), Some(Value::List(b)), false) = (last.as_ref().and_then(|v| v.field("scene")), p.value().unwrap().field("scene"), order) {
                assert!(Arc::ptr_eq(a, b));
            }
            shown.push(p.clone());
        }
        let want: Vec<serde_json::Value> = serde_json::from_str(packets.last().unwrap()).unwrap();
        for (i, (a, b)) in shown.iter().zip(&want).enumerate() {
            let value = super::super::to_plain(a.value().unwrap());
            for part in ["data", "size"] {
                assert_eq!(value[part], super::super::to_plain(&super::super::from_plain(&b[part])), "{part} after packet {i}");
            }
            let scene = b["scene"].as_array().unwrap();
            assert_eq!(a.order.len(), scene.len());
            for (n, b) in a.order.iter().zip(scene) {
                let item = &a.items[n];
                assert_eq!(super::super::to_plain(&item.about), super::super::to_plain(&super::super::from_plain(&b["about"])));
                for (path, v) in drawn::kinds()[item.kind].leaves.iter().zip(&item.values) {
                    let want = b["leaves"].get(path.to_string()).map(|j| crate::graph::as_leaf_kind(*path, super::super::from_plain(j), None).unwrap());
                    assert_eq!(v, &want, "{path} of {} after packet {i}", item.id);
                }
            }
        }
        assert_eq!(shown.len(), want.len());
    }

    /// Whatever the bytes are, reading them ends in an answer or a refusal,
    /// and a refusal leaves the picture as it was.
    #[test]
    fn damaged_packets_are_refused_and_nothing_else_happens() {
        let packets: Vec<String> = serde_json::from_str(include_str!("../../../../tests/fixtures/live/packets.json")).unwrap();
        let good: Vec<Vec<u8>> = packets[..packets.len() - 1].iter().map(|h| unhex(h)).collect();
        let node = NodeId::from_raw(7);
        let mut dice = 0x9E37_79B9_7F4A_7C15u64;
        let mut roll = |n: usize| { dice ^= dice << 13; dice ^= dice >> 7; dice ^= dice << 17; (dice >> 33) as usize % n };
        let (mut read_well, mut applied) = (0, 0);
        for _ in 0..20_000 {
            let mut p = Picture::default();
            for raw in &good {
                let mut raw = raw.clone();
                for _ in 0..[0, 0, 1, 2, 4][roll(5)] {
                    let (at, n) = (roll(raw.len()), raw.len());
                    match roll(4) {
                        0 => raw[at] = roll(256) as u8,
                        // Numbers are mostly small: one a little off is one of something else.
                        1 => raw[at] = raw[at].wrapping_add(roll(5) as u8).wrapping_sub(2),
                        2 => { let to = at + roll((n - at).min(24)); let piece = raw[at..to].to_vec(); raw.splice(at..at, piece); }
                        _ => { raw.drain(at..(at + roll(24)).min(n)); }
                    }
                    if raw.is_empty() { break; }
                }
                let Ok(all) = read(&raw) else { continue };
                for mut a in all {
                    read_well += 1;
                    let before = (p.order.clone(), p.value.clone());
                    match p.apply(&mut a, node) {
                        Ok(()) => applied += 1,
                        Err(_) => assert!(p.order == before.0 && p.value == before.1),
                    }
                    let stand: crate::tables::HashSet<u32> = p.order.iter().copied().collect();
                    assert!(stand.len() == p.order.len() && stand.len() == p.items.len() && stand.iter().all(|n| p.items.contains_key(n)), "a shape stands that is not there, or twice, or is there and does not stand");
                }
            }
        }
        assert!(applied > 10_000 && read_well > applied, "{applied} of {read_well}");
    }
}
