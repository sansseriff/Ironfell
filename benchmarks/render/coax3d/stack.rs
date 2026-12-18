// One pipeline, no engine, no per-frame allocations for scene data.
use wasm_bindgen::prelude::*;
use wgpu::{util::DeviceExt, *};

#[wasm_bindgen]
pub struct Bare {
    surface: Surface<'static>,
    draw: Draw,
}
pub struct Draw {
    device: Device,
    queue: Queue,
    pipeline: RenderPipeline,
    camera: Buffer,
    group: BindGroup,
    depth: TextureView,
    color: Option<TextureView>,
    geometry: Option<(Buffer, Buffer, Vec<u32>)>,
}

#[wasm_bindgen]
impl Bare {
    pub async fn init(canvas: web_sys::HtmlCanvasElement, gl: bool, samples: u32) -> Bare {
        console_error_panic_hook::set_once();
        let (width, height) = (canvas.width(), canvas.height());
        let instance = Instance::new(InstanceDescriptor {
            backends: if gl {
                Backends::GL
            } else {
                Backends::BROWSER_WEBGPU
            },
            ..InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(SurfaceTarget::Canvas(canvas))
            .unwrap();
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .unwrap();
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                required_limits: Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .unwrap();
        let mut config = surface.get_default_config(&adapter, width, height).unwrap();
        config.format = config.format.remove_srgb_suffix();
        surface.configure(&device, &config);
        Bare {
            surface,
            draw: Draw::new(device, queue, width, height, config.format, samples),
        }
    }
    pub fn upload(&mut self, vertices: &[f32], indices: &[u32], ends: Vec<u32>) {
        self.draw.upload(vertices, indices, ends);
    }
    pub fn draw(&self, clip: &[f32]) {
        let output = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => panic!("surface lost"),
        };
        let target = output.texture.create_view(&Default::default());
        self.draw.record(clip, target);
        self.draw.queue.present(output);
    }
}
impl Draw {
    pub fn new(
        device: Device,
        queue: Queue,
        width: u32,
        height: u32,
        format: TextureFormat,
        samples: u32,
    ) -> Self {
        let attachment = |format| {
            device
                .create_texture(&TextureDescriptor {
                    label: None,
                    size: Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: TextureDimension::D2,
                    format,
                    usage: TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let depth = attachment(TextureFormat::Depth24Plus);
        let color = (samples > 1).then(|| attachment(format));
        let shader = device.create_shader_module(include_wgsl!("stack.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: 24,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3],
                })],
            },
            primitive: PrimitiveState {
                cull_mode: Some(Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            cache: None,
            multiview_mask: None,
        });
        let camera = device.create_buffer(&BufferDescriptor {
            label: None,
            size: 64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        Self {
            device,
            queue,
            pipeline,
            camera,
            group,
            depth,
            color,
            geometry: None,
        }
    }
    pub fn upload(&mut self, vertices: &[f32], indices: &[u32], ends: Vec<u32>) {
        let buf = |contents, usage| {
            self.device.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        self.geometry = Some((
            buf(bytemuck::cast_slice(vertices), BufferUsages::VERTEX),
            buf(bytemuck::cast_slice(indices), BufferUsages::INDEX),
            ends,
        ));
    }
    pub fn record(&self, clip: &[f32], target: TextureView) {
        let (v, i, ends) = self.geometry.as_ref().unwrap();
        self.queue
            .write_buffer(&self.camera, 0, bytemuck::cast_slice(clip));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: self.color.as_ref().unwrap_or(&target),
                    resolve_target: self.color.as_ref().map(|_| &target),
                    depth_slice: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::BLACK),
                        store: if self.color.is_some() {
                            StoreOp::Discard
                        } else {
                            StoreOp::Store
                        },
                    },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(0.),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_vertex_buffer(0, v.slice(..));
            pass.set_index_buffer(i.slice(..), IndexFormat::Uint32);
            let mut start = 0;
            for &end in ends {
                pass.draw_indexed(start..end, 0, 0..1);
                start = end;
            }
        }
        self.queue.submit([encoder.finish()]);
    }
}
