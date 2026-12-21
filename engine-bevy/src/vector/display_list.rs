use bevy::prelude::*;
use kurbo::Rect;
use std::sync::Arc;
type ImageRef = Handle<Image>;
#[path = "../../../core/render/recording.rs"]
mod recording;
pub use recording::*;

/// An ordered list of drawing commands for one layer.
///
/// Held as a component and rewritten by app systems through
/// [`DisplayListRebuild::rebuild`], which only marks the component changed when
/// the content actually differs. That single behaviour is what keeps an idle
/// frame from re-encoding anything — the cheapest large win available, and the
/// reason this type owns a scratch buffer.
///
/// The recording is shared ([`DisplayList::shared`]): the backend's mirror
/// holds the same one rather than a copy, and a chunk's layers in several
/// views hold one recording between them ([`DisplayList::set`]).
#[derive(Component, Default, Debug)]
pub struct DisplayList {
    recorded: Arc<Recorded>,
    /// What the next rebuild records into, compared with `recorded`.
    scratch: Vec<DrawCmd>,
}

impl From<Arc<Recorded>> for DisplayList {
    fn from(recorded: Arc<Recorded>) -> Self {
        DisplayList { recorded, scratch: Vec::new() }
    }
}

impl DisplayList {
    pub fn cmds(&self) -> &[DrawCmd] {
        &self.recorded.cmds
    }

    /// The recording, shared rather than copied.
    pub fn shared(&self) -> Arc<Recorded> {
        self.recorded.clone()
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.recorded.bounds()
    }
}

/// Rewrites a [`DisplayList`] without triggering change detection unless the
/// content actually changed.
pub trait DisplayListRebuild {
    /// Rebuild the list, returning whether it differs from the previous frame.
    ///
    /// Call sites can rebuild unconditionally every frame and still get an
    /// unchanged component when the output is identical, so backends downstream
    /// can skip the work with an ordinary `Changed<DisplayList>` filter.
    fn rebuild(&mut self, f: impl FnOnce(&mut DisplayListBuilder<'_>)) -> bool;

    /// Show a recording made elsewhere (a chunk's), marking the component
    /// changed only when it is a different one.
    fn set(&mut self, recorded: Arc<Recorded>) -> bool;
}

impl DisplayListRebuild for Mut<'_, DisplayList> {
    fn rebuild(&mut self, f: impl FnOnce(&mut DisplayListBuilder<'_>)) -> bool {
        let changed = {
            // Deliberately bypassed: taking `&mut` the normal way would mark the
            // component changed before we know whether anything differs.
            let list = self.bypass_change_detection();
            list.scratch.clear();
            let mut builder = DisplayListBuilder {
                out: &mut list.scratch,
                depth: 0,
            };
            f(&mut builder);
            debug_assert_eq!(
                builder.depth, 0,
                "unbalanced clip scope in display list build"
            );

            if list.scratch == list.recorded.cmds {
                false
            } else {
                list.recorded = Arc::new(Recorded::of(std::mem::take(&mut list.scratch)));
                true
            }
        };
        if changed {
            self.set_changed();
        }
        changed
    }

    fn set(&mut self, recorded: Arc<Recorded>) -> bool {
        if Arc::ptr_eq(&self.recorded, &recorded) {
            return false;
        }
        self.recorded = recorded;
        true
    }
}
