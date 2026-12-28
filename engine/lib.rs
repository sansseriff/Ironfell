type ImageRef = u64;
use glam::UVec2;
mod crop;
#[allow(dead_code)]
#[path = "../core/render/recording.rs"]
mod display_list;
#[path = "render3d/forward.rs"]
mod forward;
mod heap;
mod interaction;
#[allow(dead_code)]
#[path = "../core/render/mesh.rs"]
mod mesh;
#[cfg(all(feature = "mesh-bench", not(target_arch = "wasm32")))]
pub mod qualification;
mod pen;
mod photos;
mod picture;
mod projection;
#[path = "../core/render/pool.rs"]
mod pool;
#[path = "../core/render/target.rs"]
mod target;
#[path = "../core/render/retained_buffer.rs"]
mod retained_buffer;
mod shapes;
mod snap;
mod boxes;
mod select;
mod schematic;
mod drags;
mod motion;
mod damage;
mod text;
mod timeline;
mod tools;
mod transform;
mod wiring;
mod gizmo;
mod solids;
mod stage;
mod sight;
#[cfg(feature = "coax-probe")]
use forward::{Draw, Forward, Frame};
use iron_document::{Interest, NodeId, Store, query, tell::tell_value};
use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
use wgpu::*;

// Resolve indexed meshes directly after the JS queries settle. Coax has
// immutable topology, material class and finish while time advances.
#[cfg(all(target_arch = "wasm32", feature = "coax-probe"))]
fn draw_from_doc(doc: &Store, id: NodeId) -> Option<Draw> {
    let get = |name: &str| doc.resolved(id, name.parse().unwrap());
    if get("mesh.asset").is_some_and(|v| v.as_str() == Some("cylinder")) {
        return Some(pulse());
    }
    let geometry = solids::indexed(&get("mesh.geometry")?, None).ok()?;
    let unlit = get("mesh.look").is_some_and(|v| v.as_str() == Some("unlit"));
    let finish = |k, default| {
        let v = get(k)
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(default);
        (v.clamp(0., 1.) * 1000.).round() as f32 / 1000.
    };
    let mut object = [0.; 28];
    object[24..].copy_from_slice(&[
        if unlit {
            0.5
        } else {
            finish("mesh.roughness", 0.6)
        },
        if unlit {
            0.
        } else {
            finish("mesh.metallic", 0.)
        },
        unlit as u8 as f32,
        0.5,
    ]);
    Some(Draw {
        geometry: std::rc::Rc::new(geometry),
        object,
        double_sided: false,
        picture: None,
    })
}

fn pipeline(
    d: &Device,
    src: String,
    entry: &str,
    format: TextureFormat,
    blend: Option<BlendState>,
) -> RenderPipeline {
    let shader = d.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(src.into()),
    });
    d.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module: &shader,
            entry_point: Some(entry),
            targets: &[Some(ColorTargetState {
                format,
                blend,
                write_mask: ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}
#[cfg(all(target_arch = "wasm32", feature = "coax-probe"))]
// The coax pulse is a matte cylinder.
fn pulse() -> Draw {
    let mut object = [0.; 28];
    object[24..].copy_from_slice(&[0.6, 0., 0., 0.5]);
    Draw {
        object,
        double_sided: false,
        picture: None,
        geometry: std::rc::Rc::new(solids::cylinder()),
    }
}

fn texture(d: &Device, [width, height]: [u32; 2], format: TextureFormat) -> Texture {
    d.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        dimension: TextureDimension::D2,
        format,
        mip_level_count: 1,
        sample_count: 1,
        usage: TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC
            | TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

mod protocol;
#[cfg(any(test, debug_assertions))]
mod document_replies;
#[cfg(any(test, debug_assertions))]
mod ui_replies;
#[cfg(any(test, debug_assertions))]
mod host_events;
#[cfg(any(test, debug_assertions))]
#[path = "reply_checks.generated.rs"]
mod reply_checks;
mod document;
mod ops;
mod panels;
#[path = "../core/request.rs"]
mod request;
mod narrative;
mod editor;
use editor::View;
pub use editor::Editor;
pub use request::Request;
#[cfg(target_arch = "wasm32")]
mod web_ffi;
#[cfg(target_arch = "wasm32")]
use web_ffi as host;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
use native as host;
use host::{Host, now_ms};

#[path = "../core/clock.rs"]
mod clock;

#[cfg(all(target_arch = "wasm32", feature = "coax-probe"))]
#[path = "../benchmarks/render/coax3d/standalone/viewer.rs"]
mod probe;

#[derive(Default, serde::Serialize, Clone)]
struct Work {
    #[serde(skip)]
    trace: Option<Vec<String>>,
    raster_bytes: u64,
    instances_3d: u64,
    live_panels: u64,
    live_worlds: u64,
    compose_ms: f64,
    point_bytes: u64,
    point_writes: u64,
    point_allocations: u64,
    point_revisions: u64,
    point_draws: u64,
    point_instances: u64,
    model_collect_ms: f64,
    camera_ms: f64,
    layout_ms: f64,
    graph_ms: f64,
    project_ms: f64,
    spatial_ms: f64,
    submit_ms: f64,
    asks: u64,
    recordings: u64,
    object_rows: u64,
    shadow_passes: u64,
    shadow_draws: u64,
    shadow_maps: u64,
    light_writes: u64,
    pose_rows: u64,
    material_rows: u64,
    geometry_bytes: u64,
    projections: u64,
    placements: u64,
    /// Shapes whose triangles were written over in place.
    overwritten: u64,
    pan_replays: u64,
    zoom_replays: u64,
    prepared_draws: u64,
    batch_bytes: u64,
    overlay_updates: u64,
    overlay_pixels: u64,
    compositions: u64,
    cameras: u64,
    rebuilds: u64,
    patches: u64,
    /// Children of a changed parent that were made, deleted, and left alone.
    inserted: u64,
    removed: u64,
    kept: u64,
    leaf_patches: u64,
    /// Parts of a page projected again without the rest.
    parts: u64,
    /// Boxes drawn over a picture that was kept.
    boxes: u64,
    /// Runs of shapes passed over because they were out of what was drawn.
    passed: u64,
    bytes: u64,
    presents: u64,
}

impl Work {
    fn note(&mut self, describe: impl FnOnce() -> String) {
        if let Some(rows) = &mut self.trace
            && rows.len() < 32
        {
            rows.push(describe());
        }
    }
}
