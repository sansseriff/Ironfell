//! Retained 2D display lists, frame preparation and Bevy composition.

mod backend;
mod composite;
mod composite_material;
mod display_list;
mod retained;
mod mesh;
#[cfg(all(feature = "mesh-bench", not(target_arch = "wasm32")))]
pub mod qualification;
mod series;
#[cfg(all(feature = "coax-probe", target_arch = "wasm32"))]
pub(crate) use retained::probe;
pub mod raster;
pub mod view_composite;

// Re-exported: what app drawing code needs. Backends reach into the submodules
// directly (`display_list::DrawCmd`, ...) rather than
// going through here, so this list stays scoped to the authoring side.
pub use backend::{Offscreen, Overlay, VectorLayer, VectorView, order};
pub use retained::ViewTarget2d;
pub use composite::VECTOR_LAYER;
pub use display_list::{TextureKind, Brush, DisplayList, DisplayListBuilder, DisplayListRebuild, Recorded, Shape};

use bevy::prelude::*;

pub struct VectorPlugin;
impl Plugin for VectorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            composite::CompositePlugin,
            view_composite::ViewCompositePlugin,
            composite_material::CompositeMaterialPlugin,
            retained::RetainedBackend,
        ));
    }
}

/// Minimal contiguous upload containing every changed element. A changed
/// length also changes the packed layout, so rewrite the live prefix.
fn changed_range<T: PartialEq>(old: &[T], next: &[T]) -> std::ops::Range<usize> {
    if old.len() != next.len() {
        return 0..next.len();
    }
    let Some(first) = old.iter().zip(next).position(|(a, b)| a != b) else {
        return 0..0;
    };
    let suffix = old[first..].iter().zip(&next[first..]).rev().take_while(|(a, b)| a == b).count();
    first..next.len() - suffix
}
