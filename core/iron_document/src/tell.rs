//! What programs are told, as the bytes `src-ui/runtime/unpack.ts` reads (its
//! head says how): the values of `pack.ts`, the other way.

use crate::StoreCore;
use crate::array::Place;
use crate::programs::{Batch, Turn};
use crate::tables::HashMap;
use crate::value::{Away, Value};
use std::collections::HashMap as Map;

/// The batch that brought each output which is held where programs run.
pub type Given = HashMap<(crate::NodeId, &'static str), u64>;

struct Writer<'a> {
    out: Vec<u8>,
    texts: Map<String, u32>,
    shapes: Map<Vec<&'static str>, u32>,
    given: &'a Given,
}

impl StoreCore {
    /// `batch`, for the worker it goes to.
    pub fn tell(&self, batch: &Batch) -> Vec<u8> {
        batch.tell(&self.reactive.given)
    }
}
/// `v` by itself, whole: the inputs of a feed.
pub fn tell_value(v: &Value) -> Vec<u8> {
    let given = Given::default();
    let mut w = Writer { out: Vec::new(), texts: Map::new(), shapes: Map::new(), given: &given };
    w.value(v);
    w.out
}
impl Batch {
    pub fn tell(&self, given: &Given) -> Vec<u8> {
        let mut w = Writer { out: Vec::new(), texts: Map::new(), shapes: Map::new(), given };
        w.int(self.run as usize);
        w.int(self.gone.len());
        self.gone.iter().for_each(|n| w.text(&n.to_string()));
        w.int(self.turns.len());
        self.turns.iter().for_each(|t| w.turn(t));
        w.out
    }
}

impl Writer<'_> {
    fn int(&mut self, n: usize) {
        self.out.extend((n as u32).to_le_bytes());
    }
    fn float(&mut self, x: f64) {
        self.out.extend(x.to_le_bytes());
    }
    fn text(&mut self, s: &str) {
        if let Some(&at) = self.texts.get(s) {
            return self.int(at as usize);
        }
        self.texts.insert(s.to_owned(), self.texts.len() as u32 + 1);
        self.int(0);
        self.int(s.len());
        self.out.extend(s.as_bytes());
    }
    fn turn(&mut self, t: &Turn) {
        self.text(&t.node.to_string());
        self.out.extend([t.undo, t.source.is_some() as u8 | (t.wants.is_some() as u8) << 1 | (t.dt.is_some() as u8) << 2]);
        if let Some((source, owner)) = &t.source {
            self.text(source);
            self.int(*owner as usize);
        }
        if let Some(wants) = &t.wants {
            self.int(wants.len());
            for (k, how) in wants {
                self.text(k);
                self.out.push(*how);
            }
        }
        if let Some(dt) = t.dt {
            self.float(dt);
        }
        self.int(t.fields.len());
        for (k, v) in &t.fields {
            self.text(k);
            self.value(v);
        }
        self.int(t.actions.len());
        for a in &t.actions {
            self.text(&a.name);
            self.text(&a.args.to_string());
        }
    }
    fn number(&mut self, x: f64) {
        // Iron has no other word for nothing.
        if x.is_nan() {
            return self.out.push(0);
        }
        self.out.push(3);
        self.float(x);
    }
    fn word(&mut self, s: &str) {
        self.out.push(4);
        self.text(s);
    }
    fn numbers(&mut self, all: &[f64]) {
        self.out.push(7);
        self.int(all.len());
        let at = self.out.len();
        self.out.resize(at + 8 * all.len(), 0);
        self.out[at..].as_chunks_mut().0.iter_mut().zip(all).for_each(|(to, x)| *to = x.to_le_bytes());
    }
    /// Which it is of what a program gave, 0 for all of an output.
    fn there(&mut self, node: crate::NodeId, output: &str, which: usize) {
        self.out.push(11);
        self.text(&node.to_string());
        self.text(output);
        self.int(which);
    }
    fn value(&mut self, v: &Value) {
        match v {
            Value::Number(x) | Value::Quantity { si: x, .. } => self.number(*x),
            Value::Bool(b) => self.out.push(1 + *b as u8),
            Value::Str(s) | Value::Enum(s) => self.word(s),
            Value::Ref(id) => self.word(&id.to_string()),
            Value::Asset(a) => match a.hash() {
                Some(h) => self.word(h),
                None => self.out.push(0),
            },
            Value::Color(c) => self.numbers(&c.map(|x| x as f64)),
            Value::Vec2(a) => self.numbers(a),
            Value::Vec3(a) => self.numbers(a),
            Value::Series { data, .. } => self.numbers(data),
            Value::Array(a) => match a.of {
                Some(Place { node, output, nth, at }) if self.given.get(&(node, output)).is_some_and(|n| *n as u32 == nth as u32) => self.there(node, output, at as usize + 1),
                _ => {
                    self.out.extend([8, a.kind()]);
                    self.int(a.len());
                    self.out.extend(a.raw());
                }
            },
            Value::List(items) => {
                // Numbers in different units are a list of numbers all the same.
                self.out.push(5);
                self.int(items.len());
                items.iter().for_each(|v| self.value(v));
            }
            Value::Record { shape, vals } => {
                self.out.push(6);
                match self.shapes.get(shape.keys()) {
                    Some(&at) => self.int(at as usize),
                    None => {
                        self.shapes.insert(shape.keys().to_vec(), self.shapes.len() as u32 + 1);
                        self.int(0);
                        self.int(shape.keys().len());
                        shape.keys().iter().for_each(|k| self.text(k));
                    }
                }
                vals.iter().for_each(|v| self.value(v));
            }
            Value::Away(a) if let Away::There { node, output, .. } = &**a => self.there(*node, output, 0),
            Value::Geometry(_) | Value::Fn(_) | Value::Away(_) => self.out.push(0),
        }
    }
}
