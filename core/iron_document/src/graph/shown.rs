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

/// Three short stories of the graph alone, for the picture of its inside (`map/`): what it puts where, one thing after another.
/// `map/inside.json` is what it did last; `RECORD=1` writes it anew.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Actor, Interest};

    const CELLS: [&str; 9] = ["a", "b", "sum", "twice", "both", "big", "colour", "far", "further"];
    struct Told { s: StoreCore, said: Vec<Json>, page: NodeId, other: NodeId }
    impl Told {
        fn edit(&mut self, xml: &str) {
            self.try_edit(xml).unwrap();
        }
        fn try_edit(&mut self, xml: &str) -> Result<(), String> {
            let (tx, _) = crate::edit::transaction(&mut self.s, xml, "t", Actor::Human)?;
            self.s.apply(tx).map(drop).map_err(|e| format!("{e:?}"))
        }
        fn new() -> Told {
            let mut t = Told { s: StoreCore::new(), said: Vec::new(), page: NodeId::from_raw(0), other: NodeId::from_raw(0) };
            let r = |n: &str, w: &str| format!(r#"<rect name="{n}" id="${n}" x="0" y="0" w="{{= {w}}}" h="10"/>"#);
            t.edit(&format!(r#"<edit><composition id="$p" name="page" dims="2d"><let name="a" id="$a" value="2"/><let name="b" id="$b" value="3"/>{}{}{}{}{}</composition><composition name="another" dims="2d">{}{}</composition></edit>"#,
                r("sum", "$a + $b"), r("twice", "2 * $a"), r("both", "$sum.size.w + $twice.size.w"), r("big", "$a > 9 ? 1 : 0"), r("colour", "10 + $big.size.w"), r("far", "3 * $a"), r("further", "$far.size.w + 1")));
            (t.page, t.other) = (t.s.tree().roots_named("page")[0], t.s.tree().roots_named("another")[0]);
            t.s.set_observe_all(false);
            t.s.observe(Interest::Region { composition: t.page, rect: [0., 0., 900., 700.], zoom: 1. });
            t.s.advance(1.);
            t.s.reactive.said.clear();
            t.say("rest");
            t
        }
        fn name(&self, i: u32) -> Option<String> {
            let Body::Leaf(l) = &self.s.reactive.cells[i as usize].body else { return None };
            let n = Tree::of(&self.s.docs).get::<Name>(l.leaf.node)?.text.constant()?.as_str()?.to_owned();
            (CELLS.contains(&n.as_str()) && ["let.value", "size.w"].contains(&l.leaf.path.to_string().as_str())).then_some(n)
        }
        /// What it did since the last moment, and how it stands now.
        fn say(&mut self, at: &str) {
            let doc = Tree::of(&self.s.docs);
            let r = &self.s.reactive;
            let did: Vec<Json> = r.said.iter().filter_map(|(what, c, n)| Some(json!([what, self.name(*c)?, n]))).collect();
            let cells: serde_json::Map<String, Json> = (0..r.cells.len() as u32).filter_map(|i| {
                let (name, c, l) = (self.name(i)?, &r.cells[i as usize], r.leaf(i));
                let flags: Vec<&str> = [(QUEUED, "QUEUED"), (ASLEEP, "ASLEEP"), (super::super::CHANGED, "CHANGED"), (super::super::MAYBE, "MAYBE"), (super::super::FAILED, "FAILED")].into_iter().filter(|(f, _)| c.flags & f != 0).map(|(_, n)| n).collect();
                Some((name, json!({ "n": i, "height": c.height, "flags": flags, "value": r.shown(doc, i).map(|v| to_plain(&v)), "error": r.errors.get(&l.leaf), "readers": l.readers.iter().filter_map(|o| self.name(o.cell)).collect::<Vec<_>>() })))
            }).collect();
            self.said.push(json!({ "at": at, "did": did, "cells": cells }));
            self.s.reactive.said.clear();
        }
        fn node(&self, n: &str) -> NodeId { let doc = self.s.tree(); [self.page, self.other].iter().flat_map(|p| doc.children(*p).to_vec()).find(|c| doc.get::<Name>(*c).and_then(|x| x.text.constant()?.as_str().map(|s| s == n)) == Some(true)).unwrap() }
        fn drag(&mut self, v: f64) { let a = self.node("a"); self.s.preview(a, "let.value".parse().unwrap(), Value::Number(v)); self.say(&format!("preview(a, {v})")); }
        fn formula(&mut self, n: &str, f: &str) { let (id, says, f) = (self.node(n), f.replace(['$'], "").replace(".size.w", "").replace(".let.value", ""), self.ids(f)); let done = self.try_edit(&format!(r#"<edit><set id="{id}" w="{{= {f}}}"/></edit>"#)); self.say(&format!("{n} = {says}")); if let Err(e) = done { self.said.last_mut().unwrap()["refused"] = e.into(); } }
        /// `$name` in a formula as the node it means.
        fn ids(&self, f: &str) -> String { CELLS.iter().fold(f.to_owned(), |f, n| f.replace(&format!("${n}."), &format!("{}.", self.node(n)))) }
    }

    #[test]
    fn the_picture_of_the_graph_shows_what_it_does() {
        let mut all = serde_json::Map::new();
        for story in ["change", "unseen", "formula"] {
            let mut t = Told::new();
            match story {
                "change" => t.drag(3.),
                "unseen" => {
                    t.drag(3.); t.drag(4.); t.drag(5.);
                    let c = t.other;
                    t.s.observe(Interest::Region { composition: c, rect: [0., 0., 900., 700.], zoom: 1. });
                    t.s.advance(2.);
                    t.say("another page is shown");
                }
                _ => {
                    t.formula("sum", "$colour.size.w + $b.let.value");
                    t.formula("big", "$both.size.w > 9 ? 1 : 0");
                    t.drag(3.);
                }
            }
            all.insert(story.into(), t.said.into());
        }
        let (file, now) = (concat!(env!("CARGO_MANIFEST_DIR"), "/../../map/inside.json"), serde_json::to_string_pretty(&all).unwrap() + "\n");
        if std::env::var("RECORD").is_ok() { std::fs::write(file, now).unwrap() } else { assert!(std::fs::read_to_string(file).is_ok_and(|was| was == now), "the graph does something else now than its picture shows: RECORD=1 writes it anew") }
    }
}
