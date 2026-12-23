//! Optional per-host-tick diagnostics. No value copies or extra comparisons.
use super::{CellId, Reactive};
use crate::{Leaf, NodeId, StoreCore, Tree, facet::Name};

const LIMIT: usize = 48;

#[derive(Clone, Debug, Default)]
pub(crate) struct FrameTrace {
    rows: Vec<(bool, String, &'static str)>,
}

fn label(doc: Tree<'_>, id: NodeId) -> String {
    match doc.get::<Name>(id).and_then(|n| n.text.constant()).and_then(|v| v.as_str()) {
        Some(name) if !name.is_empty() => format!("{} {id}", name.escape_debug().take(32).collect::<String>()),
        _ => id.to_string(),
    }
}

impl FrameTrace {
    pub(crate) fn model(&mut self, doc: Tree<'_>, node: NodeId, event: &str, seq: u64, outcome: &'static str) {
        if self.rows.len() == LIMIT {
            let Some(i) = self.rows.iter().rposition(|(model, ..)| !model) else { return };
            self.rows.remove(i);
        }
        self.rows.push((true, format!("{event} {} [{seq}]", label(doc, node)), outcome));
    }
}

impl Reactive {
    pub(super) fn tracing(&self) -> bool {
        self.frame_trace.as_ref().is_some_and(|t| t.rows.len() < LIMIT)
    }

    // Record before any early return. A provisional run has no equality outcome.
    pub(super) fn trace_run(&mut self, doc: Tree<'_>, c: u32, reads: &[Leaf]) {
        let target = match self.name(c) {
            CellId::Leaf(l) => format!("{}.{}", label(doc, l.node), l.path),
            CellId::Native(k) => format!("{k:?}"),
        };
        let ran = self.cells[c as usize].ran;
        let mut input = String::new();
        for &l in reads {
            let newer = self.find(l).is_some_and(|i| self.leaf(i).moved > ran);
            if newer || input.is_empty() {
                input = format!(" · read {}.{}{}", label(doc, l.node), l.path, if newer { " (newer)" } else { "" });
            }
            if newer { break; }
        }
        self.frame_trace.as_mut().unwrap().rows.push((false, format!("{target}{input} →"), "deferred"));
    }

    pub(super) fn trace_result(&mut self, result: &'static str, failed: bool) {
        let (_, row, outcome) = self.frame_trace.as_mut().unwrap().rows.last_mut().unwrap();
        if failed { row.push_str(" error ·"); }
        *outcome = result;
    }
}

impl StoreCore {
    /// Collect up to 48 evaluation and query rows between drains. Disabling clears the buffer.
    pub fn set_frame_trace(&mut self, enabled: bool) {
        if enabled {
            self.reactive.frame_trace.get_or_insert_with(Default::default);
        } else {
            self.reactive.frame_trace = None;
        }
    }

    /// Drain in execution order. Model events displace ordinary evaluations when full.
    pub fn take_frame_trace(&mut self) -> Vec<String> {
        self.reactive.frame_trace.iter_mut().flat_map(|t| t.rows.drain(..).map(|(_, row, outcome)| format!("{row} {outcome}"))).collect()
    }
}
