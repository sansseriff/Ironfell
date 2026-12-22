//! What is wrong in the document, as state (plans/handoff-render.md §11).
//!
//! A broken binding is a fact about the document until it is fixed, not an
//! event: the store keeps it (`Store::problems`, grouped by cause in
//! `problem_causes`). The shell shows it where it is (the layers row, the
//! inspector, a mark on the composition's tab) and lists them all in
//! Settings → Developer → Problems, read on request. The engine log gets one
//! line when a cause appears; nothing while it stands. Before, the sync wrote
//! every standing error to the console on every pass, twice a frame while
//! anything moved: 66 of them cost 2.9 ms a pass in the demo.

use super::DocumentStore;
use crate::host_events::{EngineEvent, HostEvents};
use bevy::prelude::*;
use iron_document::ProblemCause;
use std::collections::BTreeSet;

/// One line for a cause: where, what, and how much fails with it.
pub fn describe(c: &ProblemCause) -> String {
    let at = match &c.leaf {
        Some(leaf) => format!("{}.{leaf}", c.node),
        None => format!("{} ({})", c.node, c.kind),
    };
    match c.readers.len() {
        0 => format!("{at}: {}", c.message),
        n => format!("{at}: {} ({n} more failing because they read it)", c.message),
    }
}

/// Where a problem on `n` is seen: `n`'s composition and `n` itself, or, for
/// an entity (a placed component keeps its arguments on one, in the model),
/// the first composition one of its pictures is in, and that picture.
pub fn seen_at(doc: iron_document::Tree<'_>, n: iron_document::NodeId) -> (Option<iron_document::NodeId>, iron_document::NodeId) {
    use iron_document::composition::{composition_of, figures_of};
    if let Some(c) = composition_of(doc, n) {
        return (Some(c), n);
    }
    figures_of(doc, n).into_iter().find_map(|f| composition_of(doc, f).map(|c| (Some(c), f))).unwrap_or((None, n))
}

/// Each frame, at O(1): whether the problems moved (`problems_revision`).
/// When they did, tell the shell how many causes there are and which
/// compositions hold them, and log each cause not seen before, once.
pub(crate) fn report_problems(store: Res<DocumentStore>, events: Res<HostEvents>, mut seen: Local<Option<u64>>, mut known: Local<BTreeSet<String>>) {
    let revision = store.0.problems_revision();
    if *seen == Some(revision) {
        return;
    }
    *seen = Some(revision);
    let causes = store.0.problem_causes();
    let doc = store.0.tree();
    let mut keys = BTreeSet::new();
    let mut compositions = BTreeSet::new();
    for c in &causes {
        let key = format!("{}|{}|{}", c.node, c.leaf.as_deref().unwrap_or(c.kind), c.message);
        if !known.contains(&key) {
            warn!(target: "iron::problems", "{}", describe(c));
        }
        keys.insert(key);
        if let (Some(comp), _) = seen_at(doc, c.shown) {
            compositions.insert(comp.to_string());
        }
    }
    *known = keys;
    events.push(EngineEvent::Problems { causes: causes.len() as u32, compositions: compositions.into_iter().collect() });
}
