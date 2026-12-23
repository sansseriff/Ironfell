//! The editor watches just the value atoms in the viewport. Like other
//! host reads these do not start a hidden clock. A sleeping formula can
//! become stale without publishing a delta, so check its graph stamps too.
use iron_document::{Expr, Leaf, Store, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;

type Reads = BTreeMap<Leaf, Option<Value>>;

#[derive(Default)]
pub(super) struct Marks(BTreeMap<String, Reads>);

impl Marks {
    pub fn subscribe(&mut self, expressions: Vec<String>) {
        self.0 = expressions
            .into_iter()
            .map(|key| {
                let reads = self.0.remove(&key).unwrap_or_default();
                (key, reads)
            })
            .collect();
    }

    pub fn value(&mut self, store: &mut Store, key: &str) -> String {
        let reads = RefCell::new(Reads::new());
        let result = Expr::parse(key)
            .map_err(|e| e.to_string())
            .and_then(|expr| {
                let evaluate = |s: &Store| {
                    reads.borrow_mut().clear();
                    expr.eval(&|leaf| {
                        let value = s.resolved(leaf.node, leaf.path);
                        reads.borrow_mut().insert(leaf, value.clone());
                        value
                    })
                    .map_err(|e| e.to_string())
                };
                let mut result = evaluate(store);
                // A changed condition may switch branches. Trace again only
                // when a pull changed something, including a missing item.
                for _ in 0..iron_document::CATCH_UP_ROUNDS {
                    let leaves: Vec<_> = reads.borrow().keys().copied().collect();
                    if !store.pull_reads(&leaves) {
                        break;
                    }
                    result = evaluate(store);
                    if reads.borrow().keys().copied().eq(leaves) {
                        break;
                    }
                }
                result
            });
        if let Some(watched) = self.0.get_mut(key) {
            *watched = reads.into_inner();
        }
        match result {
            Ok(v) => v
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string()),
            Err(e) => format!("⚠ {e}"),
        }
    }

    pub fn catch_up(&self, store: &mut Store) {
        if self.0.is_empty() || !store.changes_pending() {
            return;
        }
        // A read of an out-of-date derived node must settle its inputs
        // before comparison. This also covers missing repeat items.
        let leaves: Vec<_> = self.0.values().flat_map(|r| r.keys().copied()).collect();
        store.pull_reads(&leaves);
    }

    /// `delta: None` compares every read: some deltas went by unseen.
    pub fn changed(&mut self, store: &Store, delta: Option<&iron_document::Changes>) -> Vec<String> {
        let mut changed = vec![];
        let touched = |l: &Leaf| {
            delta.is_none_or(|d| {
                d.values.contains(l) || d.slots.contains(l) || d.marks.contains(l) || d.structural()
            })
        };
        for (key, reads) in &mut self.0 {
            if reads
                .iter()
                .any(|(l, old)| touched(l) && store.resolved(l.node, l.path) != *old)
            {
                changed.push(key.clone());
                // The replacement read is in flight. It samples the latest
                // values and installs the new dependencies in one call.
                reads.clear();
            }
        }
        changed
    }
}
