//! Isolated benchmark only. The editor always enters through web_ffi.
use super::*;
mod live;
use wgpu::util::DeviceExt;
#[wasm_bindgen]
extern "C" {
    fn enqueue(json: &str);
    fn collect() -> String;
}
fn send(due: Vec<query::Request>) {
    if due.is_empty() {
        return;
    }
    let jobs:Vec<_>=due.into_iter().map(|r|{
        assert!(r.action.is_none() && r.model.starts_with("code:"));
        let links:Vec<_>=r.links.iter().map(|l|json!({"field":l.field,"node":l.node,"path":l.path})).collect();
        json!({"node":r.node,"seq":r.seq,"model":r.model,"source":r.source,"input":query::to_plain(&r.input),"links":links})
    }).collect();
    enqueue(&serde_json::to_string(&jobs).unwrap());
}

#[wasm_bindgen]
pub struct Viewer {
    doc: Store,
    live: live::Live,
    config: SurfaceConfiguration,
    ids: Vec<NodeId>,
    frame: Frame,
    renderer: Forward,
    d: Device,
    q: Queue,
    surface: Surface<'static>,
    target: TextureView,
    output: TextureView,
    surround: TextureView,
    rect: Buffer,
    convert: RenderPipeline,
    present: RenderPipeline,
    group: BindGroup,
    size: [u32; 2],
    pos: [u32; 2],
    extent: [u32; 2],
    stats: [f64; 11],
}
#[wasm_bindgen]
impl Viewer {
    pub async fn init(
        canvas: web_sys::OffscreenCanvas,
        document: &str,
        font: &[u8],
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    ) -> Viewer {
        console_error_panic_hook::set_once();
        iron_text::engine().register(font.to_vec());
        let mut doc = Store::load(document).unwrap();
        doc.set_observe_all(false);
        let page = *doc
            .tree()
            .roots()
            .iter()
            .find(|&&id| {
                iron_document::composition::dims(doc.tree(), id)
                    == Some(iron_document::composition::Dims::Two)
            })
            .unwrap();
        doc.observe(Interest::Region {
            composition: page,
            rect: [-1e6, -1e6, 2e6, 2e6],
            zoom: 1.,
        });
        doc.set_motion(true);
        let frame = Frame {
            camera: Default::default(),
            clear: Color::WHITE,
            draws: vec![],
            scalars: vec![],
        };
        let instance = Instance::default();
        let dims = (canvas.width(), canvas.height());
        let surface = instance
            .create_surface(SurfaceTarget::OffscreenCanvas(canvas))
            .unwrap();
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .unwrap();
        let (d, q) = adapter
            .request_device(&DeviceDescriptor::default())
            .await
            .unwrap();
        let mut config = surface
            .get_default_config(&adapter, dims.0, dims.1)
            .unwrap();
        config.alpha_mode = CompositeAlphaMode::PreMultiplied;
        surface.configure(&d, &config);
        let texture = |size, format| texture(&d, size, format);
        let target = texture([1, 1], TextureFormat::Rgba8UnormSrgb);
        let renderer = Forward::new(&d, &target, 1);
        let output = texture([w, h], TextureFormat::Rgba8Unorm).create_view(&Default::default());
        let bg = texture([w, h], TextureFormat::Rgba8Unorm);
        let rect = d.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: &[0; 16],
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        });
        let convert = pipeline(
            &d,
            include_str!("../../../../core/render/convert.wgsl").to_owned(),
            "scaled",
            TextureFormat::Rgba8Unorm,
            None,
        );
        let present = pipeline(
            &d,
            format!(
                "const offset=vec2i({},{});\n{}",
                x,
                y,
                include_str!("../../../../engine/render3d/present.wgsl")
            ),
            "fs",
            config.format,
            None,
        );
        let group = d.create_bind_group(&BindGroupDescriptor {
            layout: &present.get_bind_group_layout(0),
            label: None,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&output),
            }],
        });
        Viewer {
            doc,
            live: live::Live::new(page, &d),
            ids: vec![],
            config,
            frame,
            renderer,
            d,
            q,
            surface,
            target: target.create_view(&Default::default()),
            output,
            surround: bg.create_view(&Default::default()),
            rect,
            convert,
            present,
            group,
            size: [1, 1],
            pos: [x, y],
            extent: [w, h],
            stats: [0.; 11],
        }
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 || [w, h] == self.extent {
            return;
        }
        self.extent = [w, h];
        self.config.width = w + self.pos[0];
        self.config.height = h + self.pos[1];
        self.surface.configure(&self.d, &self.config);
        let view =
            || texture(&self.d, [w, h], TextureFormat::Rgba8Unorm).create_view(&Default::default());
        self.output = view();
        self.surround = view();
        self.group = self.d.create_bind_group(&BindGroupDescriptor {
            layout: &self.present.get_bind_group_layout(0),
            label: None,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&self.output),
            }],
        });
        self.live.dirty = true;
    }
    pub fn take(&mut self) -> Vec<f64> {
        std::mem::take(&mut self.stats).to_vec()
    }
    pub fn tick(&mut self, now: f64, mode: u32) {
        let start = now_ms();
        self.stats[0] += 1.;
        if mode == 0 {
            return;
        }
        if mode != 2 {
            let out = self.doc.advance(now);
            self.stats[1] += out.queries.len() as f64;
            send(out.queries);
            let change = self.doc.take_changes();
            let early = change.nodes();
            self.stats[2] += early.len() as f64;
            send(self.doc.ask_queries(now).0);
            if !self.doc.pending_queries().is_empty() {
                let answers: Vec<(NodeId, u64, bool, Value)> =
                    serde_json::from_str(&collect()).unwrap();
                for (id, seq, ok, mut value) in answers {
                    assert!(ok, "model failed {id}");
                    if let Some(map) = value.as_object_mut() {
                        map.remove("writes");
                        map.remove("action");
                    }
                    if self
                        .doc
                        .resolve_query(id, seq, Ok(query::from_plain(&value)))
                    {
                        self.stats[3] += 1.;
                    }
                }
                send(self.doc.ask_queries(now).0);
            }
            let next = self.doc.take_changes();
            let late = next.nodes();
            self.stats[4] += late.len() as f64;
            let structural = change.structural() || next.structural();
            let tree = self.doc.tree();
            let source = self.live.source;
            self.live.invalidate(&self.doc, &change);
            self.live.invalidate(&self.doc, &next);
            if self.live.refresh {
                self.live.project(&self.doc);
                self.stats[9] += 1.;
            }
            let fresh = source != self.live.source
                || structural
                || change
                    .values
                    .iter()
                    .chain(&next.values)
                    .chain(&change.slots)
                    .chain(&next.slots)
                    .any(|v| v.path.facet == iron_document::facet::FacetKind::Mesh);
            if fresh {
                self.ids.clear();
                self.frame.draws.clear();
                if let Some(root) = self.live.source {
                    let mut meshes: Vec<_> = tree
                        .descendants(root)
                        .into_iter()
                        .rev()
                        .filter(|&id| {
                            tree.live(id).is_some_and(|n| n.ty.name() == "mesh")
                                && !tree.parent_of(id).is_some_and(|p| {
                                    iron_document::expand::is_item_owner(tree, p)
                                        && id.item_of(p).is_none()
                                })
                        })
                        .filter_map(|id| draw_from_doc(&self.doc, id).map(|draw| (id, draw)))
                        .collect();
                    meshes.sort_by_key(|&(id, _)| {
                        self.doc
                            .resolved(id, "fill.color".parse().unwrap())
                            .and_then(|v| v.as_color())
                            .is_some_and(|c| c[3] < 1.)
                    });
                    (self.ids, self.frame.draws) = meshes.into_iter().unzip();
                }
            }
            for (&id, draw) in self.ids.iter().zip(&mut self.frame.draws) {
                if !fresh && !early.contains(&id) && !late.contains(&id) {
                    continue;
                }
                let c = self
                    .doc
                    .resolved(id, "fill.color".parse().unwrap())
                    .and_then(|v| v.as_color())
                    .unwrap_or([1.; 4]);
                let pose = self.doc.world_affine3(id).to_cols().map(|v| v as f32);
                let model = glam::Mat4::from(glam::Affine3A::from_cols_array(&pose));
                draw.object[..16].copy_from_slice(&model.to_cols_array());
                draw.object[16..32].copy_from_slice(&model.inverse().transpose().to_cols_array());
                for i in 0..3 {
                    let v = c[i];
                    draw.object[32 + i] = if v <= 0.04045 {
                        v / 12.92
                    } else {
                        ((v + 0.055) / 1.055).powf(2.4)
                    };
                }
                draw.object[35] = c[3];
                self.stats[5] += 1.;
            }
        }
        self.stats[6] += now_ms() - start;
        if mode == 1 {
            return;
        }
        let mut enc = self.d.create_command_encoder(&Default::default());
        if self.live.dirty {
            let rect = self.live.paint(&self.d, &self.q, &mut enc, &self.surround);
            self.stats[10] += 1.;
            self.q
                .write_buffer(&self.rect, 0, bytemuck::cast_slice(&rect));
            let dims = [rect[2] - rect[0], rect[3] - rect[1]];
            let factor = 4096. / dims[0].max(dims[1]).max(4096) as f64;
            let size = dims.map(|v| (v as f64 * factor).round().max(1.) as u32);
            if self.size != size {
                let target = texture(&self.d, size, TextureFormat::Rgba8UnormSrgb);
                self.renderer.resize(&self.d, &target);
                self.target = target.create_view(&Default::default());
                self.size = size;
            }
        }
        self.frame.camera = self
            .live
            .camera(&self.doc, self.size[0] as f32 / self.size[1] as f32);
        self.stats[7] += self.renderer.record(
            &self.d,
            &self.q,
            &mut enc,
            &self.target,
            self.size,
            &self.frame,
        ) as f64;
        if mode == 3 {
            self.q.submit([enc.finish()]);
            return;
        }
        let bind = self.d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.convert.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&self.target),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&self.surround),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: self.rect.as_entire_binding(),
                },
            ],
        });
        self.pass(&mut enc, &self.output, &self.convert, &bind, false);
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => panic!("surface lost"),
        };
        self.pass(
            &mut enc,
            &frame.texture.create_view(&Default::default()),
            &self.present,
            &self.group,
            true,
        );
        self.q.submit([enc.finish()]);
        self.q.present(frame);
        self.stats[8] += 1.;
    }
}
impl Viewer {
    fn pass(
        &self,
        enc: &mut CommandEncoder,
        dst: &TextureView,
        pipe: &RenderPipeline,
        group: &BindGroup,
        window: bool,
    ) {
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: dst,
                resolve_target: None,
                depth_slice: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if window {
            pass.set_scissor_rect(self.pos[0], self.pos[1], self.extent[0], self.extent[1]);
        }
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}
