//! Retained 2D display lists, frame preparation and Bevy composition.

mod backend;
mod composite;
mod composite_material;
mod display_list;
mod retained;
#[path = "../../../core/render/mesh.rs"]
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

use crate::retained_buffer::changed_range;
