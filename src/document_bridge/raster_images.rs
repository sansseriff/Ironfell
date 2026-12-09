//! `raster` nodes' images (bitter-lesson BL-6): each one's cells coloured
//! (`iron_document::raster::rgba`) into a Bevy image, one texel a cell,
//! which the 2D layer draws as a texture, nearest-sampled. An image is
//! rewritten only when its texels change.

use super::DocumentStore;
use bevy::asset::RenderAssetUsages;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use iron_document::NodeId;
use std::hash::{Hash, Hasher};

pub struct RasterImage {
    pub image: Handle<Image>,
    /// Cells across and down: the texels drawn.
    pub size: UVec2,
    pub version: u32,
    hash: u64,
}

/// Every live raster's image, by node. Written by `sync_raster_images`,
/// read by the 2D layer (`render::Draw`).
#[derive(Resource, Default)]
pub struct RasterImages(pub HashMap<NodeId, RasterImage>);

pub fn sync_raster_images(store: Res<DocumentStore>, mut images: ResMut<Assets<Image>>, mut rasters: ResMut<RasterImages>) {
    if !store.is_changed() {
        return;
    }
    let doc = store.0.tree();
    let Some(ty) = iron_document::TypeId::lookup("raster") else { return };
    let live: Vec<NodeId> = doc.nodes_of_type(ty).filter(|&n| doc.is_live(n)).collect();
    let mut changed = false;
    let rasters_now = rasters.bypass_change_detection();
    let before = rasters_now.0.len();
    rasters_now.0.retain(|id, _| live.contains(id));
    changed |= rasters_now.0.len() != before;
    for id in live {
        let Some((cols, rows, texels)) = iron_document::raster::rgba(&store.0, id) else {
            changed |= rasters_now.0.remove(&id).is_some();
            continue;
        };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (cols, rows, &texels).hash(&mut h);
        let hash = h.finish();
        let size = UVec2::new(cols, rows);
        match rasters_now.0.get_mut(&id) {
            Some(r) if r.hash == hash => {}
            Some(r) if r.size == size && images.get(&r.image).is_some() => {
                if let Some(mut img) = images.get_mut(&r.image) {
                    img.data = Some(texels);
                }
                r.hash = hash;
                r.version = r.version.wrapping_add(1);
                changed = true;
            }
            _ => {
                let image = Image::new(
                    Extent3d { width: cols, height: rows, depth_or_array_layers: 1 },
                    TextureDimension::D2,
                    texels,
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
                );
                let version = rasters_now.0.get(&id).map_or(0, |r| r.version.wrapping_add(1));
                rasters_now.0.insert(id, RasterImage { image: images.add(image), size, version, hash });
                changed = true;
            }
        }
    }
    if changed {
        rasters.set_changed();
    }
}
