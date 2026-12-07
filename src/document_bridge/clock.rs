//! The playheads (plans/specs/timeline.md §4.1, `EN-20`), as the panels read
//! and set them: one per page, and the transport works on the timeline's
//! page (the focused one). The players that move them while they play are
//! the store's (`Store::advance`).

use iron_document::facet::{FacetKind, LeafPath};
use iron_document::{NodeId, Op, Slot, Store, Value};

/// The page the transport and timeline work on.
pub fn page(store: &Store) -> Option<NodeId> {
    iron_document::timeline_view::page(store)
}

/// A field of `page`'s clock as read (a gesture's preview counts).
pub fn read_on(store: &Store, page: NodeId, field: &str) -> Option<Value> {
    let clock = store.clock_of(page)?;
    let path = LeafPath::new(FacetKind::Clock, field).ok()?;
    store.resolved(clock, path)
}

/// A field of the timeline page's clock.
pub fn read(store: &Store, field: &str) -> Option<Value> {
    read_on(store, page(store)?, field)
}

/// Whether the timeline page's playhead plays.
pub fn playing(store: &Store) -> bool {
    read(store, "playing") == Some(Value::Bool(true))
}

/// Whether `page`'s playhead plays.
pub fn playing_on(store: &Store, page: NodeId) -> bool {
    read_on(store, page, "playing") == Some(Value::Bool(true))
}

/// Where the timeline page's last clip ends: the default stop for a clock
/// with no loop.
pub fn end_of_clips(store: &Store) -> f64 {
    // Keyed states run their transitions past their keys.
    page(store).map_or(0.0, |p| iron_document::timeline_view::clips_end(store, p))
}

/// Set fields of the timeline page's clock as one session op batch
/// (creating the clock if needed).
pub fn set(store: &mut Store, fields: &[(&str, Value)]) -> Result<(), String> {
    let page = page(store).ok_or("there is no page to play")?;
    set_on(store, page, fields)
}

/// Set fields of `page`'s clock, and of the pages it shows through embeds:
/// until an embed maps time of its own (`EN-16`), what a page shows plays
/// in step with it (`EN-20`).
pub fn set_on(store: &mut Store, page: NodeId, fields: &[(&str, Value)]) -> Result<(), String> {
    for p in store.pages_shown_from(page) {
        set_one(store, p, fields)?;
    }
    Ok(())
}

fn set_one(store: &mut Store, page: NodeId, fields: &[(&str, Value)]) -> Result<(), String> {
    let clock = store.ensure_clock(page).map_err(|e| e.message)?;
    // `t` goes through `set_playhead`, which resamples once.
    let mut ops = Vec::new();
    for (field, value) in fields {
        if *field == "t" {
            continue;
        }
        let path = LeafPath::new(FacetKind::Clock, field).map_err(|e| e.to_string())?;
        ops.push(Op::Set { id: clock, path, slot: Slot::Const(value.clone()) });
    }
    if !ops.is_empty() {
        store.apply_session(ops).map_err(|e| e.message)?;
    }
    if let Some((_, v)) = fields.iter().find(|(f, _)| *f == "t") {
        // Time starts at 0.
        let t = v.as_f64().ok_or("clock.t is a number")?.max(0.0);
        store.set_playhead(page, t);
    }
    Ok(())
}
