//! What programs answer (plans/specs/crossing.md §6): the shapes, leaves and
//! outputs that changed, as the bytes `src-ui/runtime/pack.ts` writes (its
//! head says how), and the picture they are applied to. None is ever dropped:
//! the next builds on it.

use crate::drawn;
use crate::id::NodeId;
use crate::units::Dim;
use crate::array::{Array, KINDS, Place};
use crate::value::{Away, RecordShape, Value};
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
/// Beside how many actions are done.
const STEP: u32 = 1 << 31;

/// What the worker says.
#[derive(Debug)]
pub enum Packet {
    /// To batch `run`.
    Answered { run: u64, turns: Vec<Answer> },
    /// It is gone with all it had. The function of program `owner` ran, if
    /// that is known (else 0).
    Lost { owner: u32, why: String },
}

/// What is said of an output.
#[derive(Clone, Debug)]
pub enum Output {
    Value(Value),
    /// It has another value, which stays where the program runs.
    There,
    Gone,
    Failed(String),
}

/// One program's part of an answer.
#[derive(Clone, Debug)]
pub struct Answer {
    pub node: NodeId,
    /// How many of its actions are done, and why the last that failed did.
    pub acted: u32,
    pub refused: Option<String>,
    /// That was no action but its clock's step.
    pub step: bool,
    /// It has everything: what was held is forgotten. If it failed: it could
    /// not be made.
    pub fresh: bool,
    pub failed: Option<String>,
    /// The last of the actions that are done, and what it sets.
    pub action: Option<(String, serde_json::Value)>,
    items: Vec<(u32, Told)>,
    order: Option<Moved>,
    /// Those that are said.
    pub outputs: Vec<(&'static str, Output)>,
    /// If it is another: what it is, nothing by nothing for none.
    pub size: Option<[f64; 2]>,
    /// It has a clock that runs: it is to be given time.
    pub runs: bool,
}

impl Answer {
    /// That nothing is another.
    pub fn of(node: NodeId) -> Answer {
        Answer { node, acted: 0, refused: None, step: false, fresh: false, failed: None, action: None, items: Vec::new(), order: None, outputs: Vec::new(), size: None, runs: false }
    }
    pub(crate) fn says_nothing(&self) -> bool {
        self.items.is_empty() && self.order.is_none() && self.outputs.is_empty() && self.size.is_none()
    }
    /// A first picture given whole, as `{data, scene, size}`: what a test
    /// answers with. Its shapes, of the `kind` they name, are what is said
    /// about them, and no leaf of them.
    pub fn whole(node: NodeId, says: &serde_json::Value) -> Answer {
        let list = says["scene"].as_array().map_or(&[][..], |s| s);
        let shape = |(n, s): (usize, &serde_json::Value)| {
            let id = s["id"].as_str().map_or_else(|| n.to_string(), str::to_owned);
            let kind = drawn::kinds().iter().position(|k| Some(k.name) == s["kind"].as_str()).unwrap_or(0);
            (n as u32, Told::Made(kind, id, Said { leaves: Vec::new(), about: Some(super::from_plain(s)) }))
        };
        Answer {
            fresh: true,
            items: list.iter().enumerate().map(shape).collect(),
            order: Some(Moved { at: 0, gone: 0, came: (0..list.len() as u32).collect() }),
            outputs: says["data"].as_object().into_iter().flatten().map(|(k, v)| (crate::sym::intern(k), Output::Value(super::from_plain(v)))).collect(),
            size: says["size"]["w"].as_f64().zip(says["size"]["h"].as_f64()).map(|(w, h)| [w, h]),
            ..Answer::of(node)
        }
    }
}

/// Where the shapes stand otherwise: `gone` of them from the place `at` on
/// went, and these are there now.
#[derive(Clone, Debug)]
struct Moved {
    at: usize,
    gone: usize,
    came: Vec<u32>,
}

#[derive(Clone, Debug)]
enum Told {
    Gone,
    /// Its kind, its id, and what is said of it.
    Made(usize, String, Said),
    Said(Said),
}

/// Leaves of a shape by their number in its kind, and what each is: `None`
/// is that the program no longer says.
#[derive(Clone, Debug)]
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
    /// None yet, and its shapes will have numbers from `next` on.
    pub(crate) fn beginning(next: u32) -> Picture {
        Picture { next, ..Default::default() }
    }
    pub(crate) fn next(&self) -> u32 {
        self.next
    }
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
    pub(crate) fn fits(&self, a: &Answer) -> Result<(), String> {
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

    /// Its outputs, by name.
    pub fn data(&self) -> impl Iterator<Item = (&'static str, &Value)> {
        let data = match self.value.as_ref().and_then(|v| v.field("data")) {
            Some(Value::Record { shape, vals }) => Some((shape.keys(), vals)),
            _ => None,
        };
        data.into_iter().flat_map(|(keys, vals)| keys.iter().copied().zip(vals.iter()))
    }

    /// The worker is gone, and what was only there. The value now, if that is
    /// another.
    pub(crate) fn lose(&mut self, node: NodeId) -> Option<Value> {
        let there = |v: &Value| matches!(v, Value::Away(a) if matches!(**a, Away::There { .. }));
        let lost: Vec<_> = self.data().filter(|(_, v)| there(v)).map(|(k, _)| (k, Away::Failed(format!("output {k:?} of {node} went with the worker")))).collect();
        self.fail(lost).then(|| self.value.clone()).flatten()
    }

    /// These outputs cannot be had till they are said again. Whether there are any.
    pub(crate) fn fail(&mut self, which: Vec<(&'static str, Away)>) -> bool {
        let Some(Value::Record { shape, vals }) = self.value.as_ref().filter(|_| !which.is_empty()) else { return false };
        let mut data: BTreeMap<_, _> = self.data().map(|(k, v)| (k, v.clone())).collect();
        data.extend(which.into_iter().map(|(k, why)| (k, Value::Away(Arc::new(why)))));
        let mut now: BTreeMap<_, _> = shape.keys().iter().copied().zip(vals.iter().cloned()).collect();
        now.insert("data", Value::record("record", data));
        self.value = Some(Value::record("record", now));
        true
    }

    /// Apply an answer that `fits` and did not fail, with its outputs as they
    /// are now. A shape, and an output, that did not change stays the
    /// same object, so what compares them sees it at once.
    pub fn apply(&mut self, a: &mut Answer, data: Value) {
        let node = a.node;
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
        let mut out: Vec<(&str, Value)> = vec![("scene", scene), ("data", data)];
        let size = match a.size {
            Some([0., 0.]) => None,
            Some([w, h]) => Some(Value::record("record", [("w", Value::Number(w)), ("h", Value::Number(h))])),
            None => old.as_ref().filter(|_| !a.fresh).and_then(|v| v.field("size")).cloned(),
        };
        out.extend(size.map(|s| ("size", s)));
        self.value = Some(Value::record("record", out));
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

/// What programs once answered, `kept` by the `kind` each was told it is, as
/// answers to `batch`: what a baked preview or a test answers with. Those told
/// more later say nothing new.
pub fn kept(batch: &crate::programs::Batch, kept: &serde_json::Value) -> Vec<Answer> {
    batch.turns.iter().map(|t| {
        let kind = t.fields.iter().find(|f| f.0 == "kind").and_then(|f| f.1.as_str());
        let bytes = kind.filter(|_| t.source.is_some()).and_then(|k| kept.get(k)?.as_str()).map(unhex);
        let first = bytes.and_then(|b| match read(&b) { Ok(Packet::Answered { mut turns, .. }) => turns.pop(), _ => None });
        Answer { node: t.node, ..first.unwrap_or(Answer::of(t.node)) }
    }).collect()
}

/// What a host answers with when its worker is gone, and all it had.
pub fn lost(owner: u32, why: &str) -> Vec<u8> {
    let mut out = vec![1];
    for n in [0, owner, 0, why.len() as u32] {
        out.extend(n.to_le_bytes());
    }
    out.extend(why.bytes());
    out
}

/// Bytes written as hexadecimal digits.
pub fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).filter_map(|i| u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()).collect()
}

pub fn read(bytes: &[u8]) -> Result<Packet, String> {
    let mut r = Reader { rest: bytes, texts: Vec::new(), shapes: Vec::new(), deep: 0, place: None };
    r.packet().filter(|_| r.rest.is_empty()).ok_or_else(|| "what the worker answered is cut short or malformed".into())
}

/// One value by itself: what a feed gives (`feed_worker.ts`).
pub(crate) fn read_value(bytes: &[u8]) -> Result<Value, String> {
    let mut r = Reader { rest: bytes, texts: Vec::new(), shapes: Vec::new(), deep: 0, place: None };
    r.value().filter(|_| r.rest.is_empty()).ok_or_else(|| "the frame is cut short or malformed".into())
}

struct Reader<'a> {
    rest: &'a [u8],
    texts: Vec<&'a str>,
    /// A record's shape, and which of the fields as sent goes in each place.
    shapes: Vec<(Arc<RecordShape>, Box<[u16]>, usize)>,
    /// How many values the one being read is in.
    deep: u32,
    /// The output being read, and its next typed array.
    place: Option<Place>,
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
    fn list(&mut self) -> Option<Value> {
        let n = self.int()?;
        let raw = self.take(n.checked_mul(8)?)?;
        Some(Value::series(raw.as_chunks().0.iter().map(|b| f64::from_le_bytes(*b)).collect::<Arc<[f64]>>(), Dim::NONE))
    }
    fn array(&mut self) -> Option<Value> {
        let (kind, n) = (self.u8()?, self.int()?);
        let raw = self.take(n.checked_mul(KINDS.get(kind as usize)?.1)?)?;
        let a = Value::Array(Arc::new(Array::new(kind, raw, self.place)?));
        if let Some(p) = &mut self.place {
            p.at += 1;
        }
        Some(a)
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
            7 => self.list()?,
            8 => self.array()?,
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
    /// Whether the next byte is `tag`, which is then behind it.
    fn is(&mut self, tag: u8) -> Option<bool> {
        let is = *self.rest.first()? == tag;
        self.rest = &self.rest[is as usize..];
        Some(is)
    }
    fn outputs(&mut self, node: NodeId, nth: u64) -> Option<Vec<(&'static str, Output)>> {
        if self.u8()? != 6 {
            return None;
        }
        let i = self.shape()?;
        // `order` has, for each name of the shape, its place as sent.
        let (shape, order, n) = &self.shapes[i];
        let mut names = vec![""; *n];
        shape.keys().iter().zip(order).for_each(|(k, at)| names[*at as usize] = k);
        let all = names.into_iter().map(|name| {
            self.place = Some(Place { node, output: name, nth, at: 0 });
            Some((name, if self.is(10)? {
                Output::Gone
            } else if self.is(11)? {
                Output::There
            } else if self.is(12)? {
                Output::Failed(self.text()?.to_owned())
            } else {
                Output::Value(self.value()?)
            }))
        }).collect();
        self.place = None;
        all
    }
    fn said(&mut self) -> Option<Said> {
        let mask = self.int()?;
        let leaves = (0..ABOUT).filter(|l| mask & (1 << l) != 0).map(|l| {
            // Nothing in place of a value: the program no longer says it.
            Some((l, if self.is(0)? { None } else { Some(self.value()?) }))
        }).collect::<Option<Vec<_>>>()?;
        Some(Said { leaves, about: if mask & (1 << ABOUT) != 0 { Some(crate::array::listed(self.value()?)) } else { None } })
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
    fn packet(&mut self) -> Option<Packet> {
        let (kind, run) = (self.u8()?, self.int()? as u64);
        if kind == 1 {
            return Some(Packet::Lost { owner: self.int()? as u32, why: self.text()?.to_owned() });
        }
        let mut turns = Vec::new();
        while kind == 0 && !self.rest.is_empty() {
            turns.push(self.turn(run)?);
        }
        (kind == 0).then_some(Packet::Answered { run, turns })
    }
    fn turn(&mut self, run: u64) -> Option<Answer> {
        if self.u8()? != 1 {
            return None;
        }
        let node = self.text()?.parse().ok()?;
        let acted = self.int()? as u32;
        let mut a = Answer { acted: acted & !STEP, step: acted & STEP != 0, refused: Some(self.text()?.to_owned()).filter(|w| !w.is_empty()), ..Answer::of(node) };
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
            a.outputs = self.outputs(node, run)?;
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

    fn turns(raw: &[u8]) -> Result<Vec<Answer>, String> {
        match read(raw)? {
            Packet::Answered { turns, .. } => Ok(turns),
            Packet::Lost { why, .. } => Err(why),
        }
    }
    /// The outputs after `a`, as `programs.rs` has them.
    fn outputs(p: &Picture, a: &mut Answer, node: NodeId) -> Value {
        let mut all: BTreeMap<&'static str, Value> = p.data().filter(|_| !a.fresh).map(|(k, v)| (k, v.clone())).collect();
        for (k, o) in a.outputs.drain(..) {
            match o {
                Output::Value(v) => drop(all.insert(k, v)),
                Output::There => drop(all.insert(k, Value::Away(Arc::new(Away::There { node, output: k, nth: 1 })))),
                Output::Failed(why) => drop(all.insert(k, Value::Away(Arc::new(Away::Failed(why))))),
                Output::Gone => drop(all.remove(k)),
            }
        }
        Value::record("record", all)
    }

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
                assert!(read(&raw[..cut]).is_ok() == (cut == 5), "cut at {cut} of {}", raw.len());
            }
            let mut all = turns(&raw).unwrap();
            let order = all[0].order.is_some();
            let last = p.value().cloned();
            let data = outputs(&p, &mut all[0], node);
            p.fits(&all[0]).unwrap();
            p.apply(&mut all[0], data);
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
                    // JSON has no typed arrays, and a cloud is one.
                    let dots = |j: &serde_json::Value| j.get("dots").map(|d| {
                        let raw: Vec<u8> = d.as_array().unwrap().iter().flat_map(|x| (x.as_f64().unwrap() as f32).to_le_bytes()).collect();
                        Value::record("record", [("dots", Value::Array(Arc::new(Array::new(0, &raw, None).unwrap())))])
                    });
                    let want = b["leaves"].get(path.to_string()).map(|j| crate::graph::as_leaf_kind(*path, dots(j).unwrap_or_else(|| super::super::from_plain(j)), None).unwrap());
                    assert_eq!(v.clone().map(crate::array::listed), want, "{path} of {} after packet {i}", item.id);
                }
            }
        }
        assert_eq!(shown.len(), want.len());
    }

    /// Whatever the bytes are, reading them ends in an answer or a refusal,
    /// and what fits can be applied.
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
                let Ok(all) = turns(&raw) else { continue };
                for mut a in all {
                    read_well += 1;
                    if p.fits(&a).is_ok() {
                        let data = outputs(&p, &mut a, node);
                        p.apply(&mut a, data);
                        applied += 1;
                    }
                    let stand: crate::tables::HashSet<u32> = p.order.iter().copied().collect();
                    assert!(stand.len() == p.order.len() && stand.len() == p.items.len() && stand.iter().all(|n| p.items.contains_key(n)), "a shape stands that is not there, or twice, or is there and does not stand");
                }
            }
        }
        assert!(applied > 10_000 && read_well > applied, "{applied} of {read_well}");
    }
}
