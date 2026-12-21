// Coax proof only. The graph supplies one clock per batch of published answers.
// Each live camera consumes the latest instance data on its own draw.
use crate::document_bridge::EmbedImage;
use bevy::{
    prelude::*,
    render::{render_asset::RenderAssets, texture::GpuImage},
};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/../benchmarks/render/coax3d/stream.js")]
extern "C" {
    #[wasm_bindgen(js_name = makeStream)]
    fn make_stream(device: &JsValue, buffer: &JsValue, count: u32) -> js_sys::Function;
}
struct Batch {
    pipeline: wgpu::RenderPipeline,
    positions: wgpu::Buffer,
    produce: js_sys::Function,
}
impl Batch {
    fn new(d: &wgpu::Device, count: u32) -> Self {
        use wgpu::*;
        let positions = d.create_buffer(&BufferDescriptor {
            label: Some("Coax XY"),
            size: count as u64 * 8,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let produce = make_stream(
            d.as_webgpu().unwrap().as_ref(),
            positions.as_webgpu().unwrap().as_ref(),
            count,
        );
        let shader = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("Coax markers"),
            source: ShaderSource::Wgsl(
                r#"
@vertex fn vs(@location(0) xy:vec2f,@builtin(vertex_index) i:u32)->@builtin(position) vec4f {
    let offsets=array<vec2f,3>(vec2f(-.007,-.02),vec2f(.007,-.02),vec2f(0.,.02));
    return vec4f(xy+offsets[i],0.,1.);
}
@fragment fn fs()->@location(0) vec4f {return vec4f(1.,0.,1.,1.);}
"#
                .into(),
            ),
        });
        let pipeline = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Coax markers"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: 8,
                    step_mode: VertexStepMode::Instance,
                    attributes: &vertex_attr_array![0=>Float32x2],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(TextureFormat::Rgba8UnormSrgb.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            positions,
            produce,
        }
    }
}
#[derive(Default, serde::Serialize)]
struct Reader {
    draws: u64,
    last: u32,
    first_after_sleep: Option<(u32, u32)>,
    asleep: bool,
}
#[derive(Default, serde::Serialize)]
struct Trial {
    count: u32,
    force_tiles: bool,
    revision: u32,
    uploaded: u32,
    writes: u64,
    readers: BTreeMap<String, Reader>,
    #[serde(skip)]
    targets: Vec<(String, AssetId<Image>, UVec2)>,
    #[serde(skip)]
    batch: Option<Batch>,
}
thread_local! {static TRIAL:RefCell<Trial>=RefCell::default();}
pub fn force_tiles() -> bool {
    TRIAL.with_borrow(|t| t.count > 0 && t.force_tiles)
}

pub fn control(count: Option<&Value>, force_tiles: bool) -> String {
    TRIAL.with_borrow_mut(|t| {
        if let Some(n) = count {
            let Some(count) = n.as_u64().filter(|&x| x <= 100_000) else {
                return json!({"error":"invalid count"}).to_string();
            };
            *t = Trial {
                count: count as u32,
                force_tiles,
                ..default()
            };
        }
        let mut result = json!(t);
        result["graph"] = super::GRAPH.with_borrow(|g| json!(g));
        result.to_string()
    })
}
pub fn publish() {
    TRIAL.with_borrow_mut(|t| {
        if t.count > 0 {
            t.revision += 1
        }
    });
}
pub fn cameras(next: &BTreeMap<String, EmbedImage>, old: &BTreeMap<String, EmbedImage>) {
    TRIAL.with_borrow_mut(|t| {
        if t.count == 0 {
            return;
        }
        t.targets.clear();
        for (key, r) in &mut t.readers {
            if !next.contains_key(key) {
                r.asleep = true
            }
        }
        for (key, img) in next {
            if old.get(key) != Some(img)
                && (key.starts_with("viewer/") || key.starts_with("linked/"))
            {
                t.targets.push((key.clone(), img.image.id(), img.size));
            }
        }
    });
}
pub fn render(d: &wgpu::Device, enc: &mut wgpu::CommandEncoder, images: &RenderAssets<GpuImage>) {
    use wgpu::*;
    TRIAL.with_borrow_mut(|t| {
        if t.targets.is_empty() || t.revision == 0 {
            return;
        }
        let batch = t.batch.get_or_insert_with(|| Batch::new(d, t.count));
        if t.uploaded != t.revision {
            batch
                .produce
                .call1(&JsValue::UNDEFINED, &t.revision.into())
                .unwrap();
            t.uploaded = t.revision;
            t.writes += 1;
        }
        for (key, id, size) in t.targets.drain(..) {
            let Some(target) = images.get(id) else {
                continue;
            };
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("Coax markers"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &target.texture_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Load,
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_viewport(0., 0., size.x as f32, size.y as f32, 0., 1.);
            pass.set_pipeline(&batch.pipeline);
            pass.set_vertex_buffer(0, batch.positions.slice(..));
            pass.draw(0..3, 0..t.count);
            let r = t.readers.entry(key).or_default();
            if r.asleep {
                r.first_after_sleep = Some((t.uploaded, t.revision));
                r.asleep = false;
            }
            r.last = t.uploaded;
            r.draws += 1;
        }
    });
}
