#![cfg(target_arch = "wasm32")]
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
#[allow(dead_code, unexpected_cfgs)]
#[path = "../core/render/mesh.rs"]
mod mesh;
mod pen;
mod photos;
mod picture;
mod projection;
#[path = "../core/render/retained_buffer.rs"]
mod retained_buffer;
mod shapes;
mod snap;
mod boxes;
mod select;
mod schematic;
mod drags;
mod motion;
mod text;
mod timeline;
mod tools;
mod transform;
mod wiring;
use forward::{Draw, Forward, Frame, Geometry};
use iron_document::{Interest, NodeId, Store, query};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;
use wgpu::*;

// Resolve indexed meshes directly after the JS queries settle. Coax has
// immutable topology, material class and finish while time advances.
fn draw_from_doc(doc: &Store, id: NodeId) -> Option<Draw> {
    use glam::Vec3;
    let get = |name: &str| doc.resolved(id, name.parse().unwrap());
    if get("mesh.asset").is_some_and(|v| v.as_str() == Some("cylinder")) {
        return Some(pulse());
    }
    let value = get("mesh.geometry")?;
    let field = |name: &str| {
        value
            .field(name)
            .and_then(|v| v.as_series().map(|(s, _)| s.clone()))
    };
    let positions = field("positions")?;
    let points: Vec<_> = positions
        .chunks_exact(3)
        .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
        .collect();
    let raw = field("indices")?;
    if positions.len() % 3 != 0
        || raw.is_empty()
        || raw.len() % 3 != 0
        || raw
            .iter()
            .any(|&i| !i.is_finite() || i < 0. || i.fract() != 0. || i >= points.len() as f64)
    {
        return None;
    }
    let indices: Vec<u32> = raw.iter().map(|&i| i as u32).collect();

    let normals = if let Some(values) = field("normals") {
        values
            .chunks_exact(3)
            .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
            .collect()
    } else {
        let mut normals = vec![Vec3::ZERO; points.len()];
        for t in indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
            let cross = (points[b] - points[a]).cross(points[c] - points[a]);
            for i in [a, b, c] {
                normals[i] += cross;
            }
        }
        normals
            .into_iter()
            .map(Vec3::normalize_or_zero)
            .collect::<Vec<_>>()
    };
    if normals.len() != points.len() {
        return None;
    }
    let colors = field("colors").filter(|c| c.len() == points.len() * 4);
    let vertices = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let n = normals[i];
            let mut v = [p.x, p.y, p.z, n.x, n.y, n.z, 1., 1., 1., 1.];
            if let Some(c) = &colors {
                for j in 0..4 {
                    v[6 + j] = c[i * 4 + j] as f32;
                }
            }
            v
        })
        .collect();
    let unlit = get("mesh.look").is_some_and(|v| v.as_str() == Some("unlit"));
    let finish = |k, default| {
        let v = get(k)
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(default);
        (v.clamp(0., 1.) * 1000.).round() as f32 / 1000.
    };
    let mut object = [0.; 40];
    object[36..].copy_from_slice(&[
        if unlit {
            0.5
        } else {
            finish("mesh.roughness", 0.7)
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
        geometry: std::rc::Rc::new(Geometry {
            vertices,
            indices,
            lines: false,
        }),
        object,
        double_sided: false,
    })
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=performance, js_name=now)]
    fn now_ms() -> f64;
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
// Unit cylinder along Y with separate cap normals. Coax pulse finish is matte.
fn pulse() -> Draw {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (y, cap) in [(-0.5, false), (0.5, false), (0.5, true), (-0.5, true)] {
        let base = vertices.len() as u32;
        for i in 0..if cap { 24 } else { 25 } {
            let (z, x) = (i as f32 * (std::f32::consts::TAU / 24.)).sin_cos();
            let [a, b, c] = if cap { [0., 2. * y, 0.] } else { [x, 0., z] };
            vertices.push([x * 0.5, y, z * 0.5, a, b, c, 1., 1., 1., 1.]);
        }
        if base == 0 {
            for i in 0..24 {
                indices.extend([i, i + 25, i + 1, i + 25, i + 26, i + 1]);
            }
        } else if cap {
            for i in base + 1..base + 23 {
                indices.extend(if y > 0. {
                    [base, i + 1, i]
                } else {
                    [base, i, i + 1]
                });
            }
        }
    }
    let mut object = [0.; 40];
    object[36..].copy_from_slice(&[0.7, 0., 0., 0.5]);
    Draw {
        object,
        double_sided: false,
        geometry: std::rc::Rc::new(Geometry {
            vertices,
            indices,
            lines: false,
        }),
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
            | TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

#[path = "../core/answers.rs"]
mod answers;
#[path = "../core/demo/demo.rs"]
mod demo;
mod document;
mod ops;
mod panels;
#[path = "../core/request.rs"]
mod request;
mod web_ffi;
use web_ffi::{Editor, View};

#[path = "../core/clock.rs"]
mod clock;

#[cfg(feature = "coax-probe")]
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
    projections: u64,
    placements: u64,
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
    row_inserts: u64,
    row_removals: u64,
    row_reuses: u64,
    leaf_patches: u64,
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
