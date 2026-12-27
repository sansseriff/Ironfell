//! Programs whose answers a test writes itself (`programs.rs`).

use iron_document::query::{Action, live::Answer};
use iron_document::*;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What one program is told, with the number of its batch.
#[derive(Clone, Debug)]
pub struct Told {
    pub node: NodeId,
    pub run: u64,
    pub source: Option<Arc<str>>,
    /// The fields that are values, and those that are another program's output.
    pub input: serde_json::Map<String, serde_json::Value>,
    pub links: BTreeMap<String, (NodeId, &'static str)>,
    pub wants: Option<BTreeMap<&'static str, u8>>,
    pub undo: bool,
    pub dt: Option<f64>,
    pub actions: Vec<Action>,
}

/// The programs that have their turn at `now`.
pub fn told(store: &mut Store, now: f64) -> Vec<Told> {
    let Some(batch) = store.hand_out(now) else { return Vec::new() };
    let run = batch.run;
    let of = |t: programs::Turn| {
        let mut out = Told { node: t.node, run, source: t.source.map(|s| s.0), input: Default::default(), links: Default::default(), wants: t.wants, undo: t.undo, dt: t.dt, actions: t.actions };
        for (k, v) in t.fields {
            match v {
                Value::Away(a) => match &*a {
                    value::Away::There { node, output, .. } => drop(out.links.insert(k.into(), (*node, output))),
                    value::Away::Failed(why) => panic!("{k}: {why}"),
                },
                v => drop(out.input.insert(k.into(), query::to_plain(&v))),
            }
        }
        out
    };
    batch.turns.into_iter().map(of).collect()
}

/// They answer, each with all that it shows: `data`, `scene`, `size`.
pub fn answer(store: &mut Store, asks: &[Told], says: impl Fn(&Told) -> serde_json::Value) {
    let all = asks.iter().map(|a| Answer::whole(a.node, &says(a))).collect();
    assert!(store.take_turns(asks[0].run, all).unwrap());
}
