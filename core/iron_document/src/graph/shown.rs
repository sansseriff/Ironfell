//! The graph and its programs as they stand, for the pictures of Iron itself
//! (`map/`). It changes nothing and is read by no part of Iron.
use super::{ASLEEP, Body, QUEUED, Reactive};
use crate::{NodeId, StoreCore, Tree, Value, facet::Name, query::to_plain, value::Away};
use serde_json::{Value as Json, json};

fn plain(v: &Value, name: &dyn Fn(NodeId) -> String) -> Json {
    match v {
        Value::Away(a) => match &**a {
            Away::There { node, output, nth } => json!({ "there": [name(*node), output, nth] }),
            Away::Coming { node, output } => json!({ "coming": [name(*node), output] }),
            Away::Failed(why) => json!({ "failed": why }),
        },
        Value::Record { shape, vals } => shape.keys().iter().zip(vals.iter()).map(|(k, v)| ((*k).to_owned(), plain(v, name))).collect::<serde_json::Map<_, _>>().into(),
        v => to_plain(v),
    }
}

impl Reactive {
    /// Every cell: what it is, who reads it, how high it stands and when it last ran.
    fn shown_cells(&self, doc: Tree<'_>, name: &dyn Fn(NodeId) -> String) -> Vec<Json> {
        let of = |i: usize, c: &super::Cell| {
            let what = match &c.body {
                Body::Free => return None,
                Body::Leaf(l) => json!({ "leaf": format!("{}.{}", name(l.leaf.node), l.leaf.path), "formula": l.formula.is_some(), "value": self.shown(doc, i as u32).map(|v| plain(&v, name)),
                    "readers": l.readers.iter().map(|r| r.cell).collect::<Vec<_>>(), "moved": l.moved, "program": (l.program != super::NONE).then_some(l.program),
                    "fields": l.formula.as_ref().and_then(|f| f.program.as_ref()).map(|p| p.fields.iter().map(|f| (f.name.to_owned(), json!({ "value": f.value.as_ref().map(|v| plain(v, name)), "batch": f.batch, "error": f.error }))).collect::<serde_json::Map<_, _>>()) }),
                Body::Rule(r) => json!({ "rule": format!("{:?}", r.key), "outs": r.outs, "reads": r.reads.iter().map(|x| x.cell).collect::<Vec<_>>() }),
            };
            let mut out = json!({ "n": i, "height": c.height, "stage": c.stage, "ran": c.ran, "queued": c.is(QUEUED), "asleep": c.is(ASLEEP) });
            out.as_object_mut().unwrap().extend(what.as_object().unwrap().clone());
            Some(out)
        };
        self.cells.iter().enumerate().filter_map(|(i, c)| of(i, c)).collect()
    }
}

impl StoreCore {
    /// The cells of the graph, and what `Programs` and `Reactive` say of programs, now.
    pub fn shown(&self) -> Json {
        let doc = Tree::of(&self.docs);
        let name = |n: NodeId| doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()).map_or(n.to_string(), str::to_owned);
        let r = &self.reactive;
        json!({ "clock": r.clock, "cells": r.shown_cells(doc, &name), "batch": r.batch,
            "gesture_preview": r.gesture_preview.iter().map(|(l, v)| (format!("{}.{}", name(l.node), l.path), plain(v, &name))).collect::<serde_json::Map<_, _>>(), "due": r.due.iter().map(|(n, at)| (name(*n), json!(at))).collect::<serde_json::Map<_, _>>(),
            "given": r.given.iter().map(|((n, k), nth)| (format!("{}.{k}", name(*n)), json!(nth))).collect::<serde_json::Map<_, _>>(), "programs": self.programs.shown(&name) })
    }
}
