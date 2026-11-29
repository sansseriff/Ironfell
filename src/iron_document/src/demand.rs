//! Units of demand (`EN-18`, engine.md §4.1): what sleeps and wakes.
//!
//! The rules, for everything in the document:
//! 1. **Units are pages (compositions) and entities.** Every entity is one,
//!    pictured or not. Everything else outside a page (the palette, the
//!    library, the timeline, document variables, narratives, the model's
//!    wires) is **shared**: always evaluated, and never what keeps a unit
//!    awake. A shared read of a sleeping unit pulls that value only.
//! 2. **A unit is awake** if a shown page shows it (the page on screen, an
//!    entity a shown page pictures) or an awake computation reads from it.
//! 3. **A computation is awake if any unit it writes into is awake**; one
//!    that writes nothing of its own (a constraint cluster's watcher)
//!    counts the units it reads, so a cluster spanning pages holds them
//!    together. An edit wakes what it changes and the units whose
//!    computations it reaches, then everything rests again.

use crate::id::NodeId;

/// The unit a live node belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Unit {
    /// A page (composition) and everything under it.
    Composition(NodeId),
    /// An entity outside every page and everything under it.
    Entity(NodeId),
    /// Outside every page and entity: shared, not a unit.
    Shared,
}

impl Unit {
    /// The clock key for this unit, if it has a pausable clock (shared
    /// nodes always read presentation time).
    pub(crate) fn clock_key(self) -> Option<NodeId> {
        match self {
            Unit::Composition(c) | Unit::Entity(c) => Some(c),
            Unit::Shared => None,
        }
    }
}
