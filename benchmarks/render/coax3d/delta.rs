// Benchmark-only. A settled output selects a set of slots, independent
// of the downstream consumer. The topology is fixed for one trial.
use super::{
    Engine, Test,
    display_list::{DisplayList, Recorded},
};
use bevy::{platform::time::Instant, prelude::*};
use iron_document::{
    Actor, Expr, Leaf, LeafStruct, Op, OrderKey, Slot, Store, TransactionInput, TypeId, Value,
    facet::{Composition, Name, Transform2d},
};
use std::{collections::BTreeMap, ops::Range, sync::Arc};
use wasm_bindgen::prelude::*;

fn commit(store: &mut Store, ops: Vec<Op>) {
    store
        .apply(TransactionInput {
            label: "drive".into(),
            actor: Actor::System,
            ts: 0,
            idempotency_key: None,
            ops,
            exact: false,
        })
        .unwrap();
}

// Disjoint runs in physical slot order. No changes means no consumer work.
// Fixture outputs select one, 1% scattered, all, or 1% contiguous.
struct Binding {
    output: Leaf,
    views: u32,
    runs: Vec<Range<usize>>,
    value: f32,
}
// Index only the edges leaving the graph. Dependencies *inside* the
// graph stay in Iron. All consumers read the same settled selection.
struct Projection(BTreeMap<Leaf, Binding>);
enum Work<'a> {
    Clean,
    Patch(&'a Binding),
    Rebuild,
}
impl Projection {
    fn select(&mut self, store: &Store, changes: &iron_document::Changes) -> Work<'_> {
        if changes.structural()
            || !changes.relations.is_empty()
            || !changes.marks.is_empty()
            || !changes.structure.is_empty()
        {
            return Work::Rebuild;
        }
        let mut outputs = changes.values.iter().filter(|k| self.0.contains_key(k));
        let Some(key) = outputs.next() else {
            return Work::Clean;
        };
        // The fixture has one driver at a time. Never silently pick a
        // winner if two output sets might overlap.
        if outputs.next().is_some() {
            return Work::Rebuild;
        }
        let b = self.0.get_mut(key).unwrap();
        let Some(Value::Number(value)) = store.resolved(key.node, key.path) else {
            return Work::Rebuild;
        };
        if b.value == value as f32 {
            return Work::Clean;
        }
        b.value = value as f32;
        Work::Patch(b)
    }
}
struct Source {
    store: Store,
    drivers: Vec<iron_document::NodeId>,
    projection: Projection,
}
impl Source {
    fn new(n: usize) -> Self {
        let mut store = Store::new();
        let page = store.authored().next_id();
        let mut comp = Composition::default();
        comp.dims = Slot::Const(Value::Enum("2d".into()));
        let mut name = Name::default();
        name.text = Slot::Const(Value::Str("page".into()));
        commit(
            &mut store,
            vec![Op::Create {
                id: page,
                ty: TypeId::lookup("composition").unwrap(),
                parent: None,
                order: OrderKey::first(),
                facets: vec![name.wrap(), comp.wrap()],
            }],
        );
        let mut order = OrderKey::first();
        let mut bindings = vec![];
        for runs in [
            vec![0..1],
            (0..n)
                .step_by(100)
                .map(|i| {
                    let j = i + i / 100 % 100;
                    j..j + 1
                })
                .collect(),
            vec![0..n],
            vec![0..n / 100],
        ] {
            let id = store.authored().next_id();
            let mut t = Transform2d::default();
            t.y = Slot::bound(Expr::parse(&format!("{id}.transform2d.x * 2")).unwrap());
            commit(
                &mut store,
                vec![Op::Create {
                    id,
                    ty: TypeId::lookup("group").unwrap(),
                    parent: Some(page),
                    order: order.clone(),
                    facets: vec![t.wrap()],
                }],
            );
            order = OrderKey::after(&order);
            let views = runs
                .iter()
                .cloned()
                .flatten()
                .fold(0, |mask, i| mask | (1 << (i % 16)));
            bindings.push(Binding {
                views,
                output: Leaf {
                    node: id,
                    path: "transform2d.y".parse().unwrap(),
                },
                runs,
                value: 0.,
            });
        }
        let drivers = bindings.iter().map(|b| b.output.node).collect();
        let mut projection = Projection(bindings.into_iter().map(|b| (b.output, b)).collect());
        let init = store.take_changes();
        assert!(matches!(projection.select(&store, &init), Work::Rebuild));
        Self {
            store,
            drivers,
            projection,
        }
    }
    fn drive(&mut self, mode: usize, x: f32) -> Option<&Binding> {
        if mode == 0 {
            return None;
        }
        let id = self.drivers[mode - 1];
        commit(
            &mut self.store,
            vec![Op::Set {
                id,
                path: "transform2d.x".parse().unwrap(),
                slot: Slot::Const(Value::Number(x as f64)),
            }],
        );
        let changes = self.store.take_changes();
        match self.projection.select(&self.store, &changes) {
            Work::Clean => None,
            Work::Patch(b) => {
                assert_eq!(b.value, x * 2.);
                Some(b)
            }
            Work::Rebuild => panic!("unexpected topology change in fixed trial"),
        }
    }
}

// A and B. Both consumers use the same projection. Compare against Bevy
// change ticks over the same world, without measuring document construction.
#[derive(Component)]
struct Index(usize);
#[wasm_bindgen]
pub fn discovery(n: usize, mode: usize, rounds: usize) -> String {
    console_error_panic_hook::set_once();
    let mut source = Source::new(n);
    let lists = [0., 1.].map(|x| {
        Arc::new(Recorded::record(|b| {
            b.fill(
                kurbo::Affine::IDENTITY,
                peniko::Color::WHITE,
                kurbo::Rect::new(x, 0., x + 1., 1.),
            )
        }))
    });
    let mut world = World::new();
    let ids: Vec<_> = (0..n)
        .map(|i| {
            world
                .spawn((
                    Index(i),
                    DisplayList::from(lists[0].clone()),
                    GlobalTransform::IDENTITY,
                    bevy::camera::visibility::RenderLayers::layer(i % 16),
                ))
                .id()
        })
        .collect();
    let mut layers = world.query::<(&Index, Ref<DisplayList>)>();
    let mut content = world.query::<(
        &bevy::camera::visibility::RenderLayers,
        Ref<GlobalTransform>,
    )>();
    let views: [_; 16] = std::array::from_fn(bevy::camera::visibility::RenderLayers::layer);
    let mut scan = vec![lists[0].clone(); n];
    let mut push = scan.clone();
    let mut rows = vec![];
    for frame in 0..rounds + 2 {
        world.clear_trackers();
        let side = (frame + 1) % 2;
        let start = Instant::now();
        let delta = source.drive(mode, side as f32);
        assert_eq!(delta.is_some(), mode != 0);
        let graph = start.elapsed().as_secs_f64();
        let runs = delta.map_or(&[][..], |b| b.runs.as_slice());
        let start = Instant::now();
        for i in runs.iter().cloned().flatten() {
            let mut entity = world.entity_mut(ids[i]);
            *entity.get_mut::<DisplayList>().unwrap() = lists[side].clone().into();
            *entity.get_mut::<GlobalTransform>().unwrap() =
                GlobalTransform::from_xyz(side as f32, 0., 0.);
        }
        let apply = start.elapsed().as_secs_f64();
        let mut us = [0.; 4];
        let mut masks = [0u32; 2];
        let mut visits = 0;
        // Repeat small queries to overcome the browser's coarse clock.
        let scans = (100000 / n).max(1);
        for j in 0..4 {
            let k = if side == 0 { j } else { 3 - j };
            let reps = if k == 1 || k == 3 {
                (5000 / runs.iter().map(Range::len).sum::<usize>().max(1)).max(1)
            } else {
                scans
            };
            let t = Instant::now();
            for _ in 0..reps {
                match k {
                    0 => {
                        for (index, list) in layers.iter(&world) {
                            if list.is_changed() {
                                scan[index.0] = list.shared();
                            }
                        }
                    }
                    1 => {
                        for i in runs.iter().cloned().flatten() {
                            push[i] = world.get::<DisplayList>(ids[i]).unwrap().shared();
                        }
                    }
                    2 => {
                        for (v, view) in views.iter().enumerate() {
                            if content.iter(&world).any(|(l, g)| {
                                visits += 1;
                                l.intersects(view) && g.is_changed()
                            }) {
                                masks[0] |= 1 << v;
                            }
                        }
                    }
                    _ => masks[1] = delta.map_or(0, |b| b.views),
                }
                std::hint::black_box(&masks);
            }
            us[k] = t.elapsed().as_secs_f64() * 1e6 / reps as f64;
        }
        assert_eq!(masks[0], masks[1]);
        assert!(scan.iter().zip(&push).all(|(a, b)| Arc::ptr_eq(a, b)));
        if frame >= 2 {
            rows.push(serde_json::json!({"graph":graph*1e6,"apply":apply*1e6,"us":us,"visits":visits/scans,"views":masks[0],"slots":runs.iter().map(Range::len).sum::<usize>()}));
        }
    }
    if mode != 0 {
        assert!(source.drive(mode, ((rounds + 2) % 2) as f32).is_none());
    }
    serde_json::to_string(&rows).unwrap()
}

// C and D. Bevy owns the shader, pipelines, bind groups, phase and depth.
// Packed dynamic vertex attributes are the only mutable data on replay.
use bevy::{
    asset::uuid_handle,
    core_pipeline::core_3d::Opaque3d,
    reflect::TypePath,
    render::{
        RenderApp,
        render_phase::{TrackedRenderPass, ViewBinnedRenderPhases},
        render_resource::{AsBindGroup, Buffer},
        renderer::{RenderDevice, RenderQueue},
        view::{ExtractedView, ExtractedWindow, ViewDepthStencilTexture, prepare_windows},
    },
    shader::ShaderRef,
};
const SHADER: Handle<Shader> = uuid_handle!("d010e211-7f5c-49d9-979a-5c3e56a38d0c");
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct Cells {
    #[storage(0, read_only, buffer, visibility(vertex))]
    records: Buffer,
}
impl Material for Cells {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(SHADER)
    }
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(SHADER)
    }
}
pub fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(include_str!("delta.wesl"), file!()),
        )
        .unwrap();
    app.add_plugins(MaterialPlugin::<Cells>::default());
}
fn replay(app: &mut App) {
    let w = app.sub_app_mut(RenderApp).world_mut();
    w.run_system_cached(prepare_windows).unwrap();
    let mut windows = w.query::<&mut ExtractedWindow>();
    let target = windows
        .single_mut(w)
        .unwrap()
        .swap_chain_texture_view
        .take()
        .unwrap();
    let (id, view, depth) = w
        .query::<(Entity, &ExtractedView, &ViewDepthStencilTexture)>()
        .single(w)
        .unwrap();
    let phase = w
        .resource::<ViewBinnedRenderPhases<Opaque3d>>()
        .get(&view.retained_view_entity)
        .unwrap();
    let device = w.resource::<RenderDevice>();
    let mut enc = device.create_command_encoder(&default());
    {
        let pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(depth.get_attachment(wgpu::StoreOp::Discard)),
            ..default()
        });
        phase
            .render(&mut TrackedRenderPass::new(device, pass), w, id)
            .unwrap();
    }
    let queue = w.resource::<RenderQueue>().clone();
    queue.submit([enc.finish()]);
    windows.single_mut(w).unwrap().present(&queue);
}

#[wasm_bindgen]
pub struct Trial {
    source: Source,
    records: Vec<[f32; 4]>,
    buffer: Buffer,
    pitch: f32,
    marker: Entity,
    mode: usize,
}
#[wasm_bindgen]
impl Trial {
    #[wasm_bindgen(constructor)]
    pub fn new(test: &mut Test, n: usize) -> Self {
        let Engine::Bevy(app) = &mut test.0 else {
            unreachable!()
        };
        let w = app.world_mut();
        w.remove_resource::<bevy::time::TimeReceiver>();
        let cols = (n as f32).sqrt().ceil() as usize;
        let pitch = 3.6 / cols as f32;
        let mut pos = Vec::with_capacity(4 * n);
        let mut uv = Vec::with_capacity(4 * n);
        let mut idx = Vec::with_capacity(6 * n);
        for i in 0..n {
            let base = pos.len() as u32;
            for [dx, dy] in [[0., 0.], [0.66, 0.], [0.66, 0.78], [0., 0.78]] {
                pos.push([
                    ((i % cols) as f32 + dx) * pitch - 2.2,
                    ((i / cols) as f32 + dy) * pitch - 1.8,
                    0.,
                ]);
                uv.push([i as f32, 0.]);
            }
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        let mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_indices(bevy::mesh::Indices::U32(idx));
        let records = vec![[0., 0.12, 0.42, 0.8]; n];
        let buffer = w
            .resource::<RenderDevice>()
            .create_buffer(&wgpu::BufferDescriptor {
                label: Some("graph outputs"),
                size: (16 * n) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        w.resource::<RenderQueue>()
            .write_buffer(&buffer, 0, bytemuck::cast_slice(&records));
        let cells = w.resource_mut::<Assets<Cells>>().add(Cells {
            records: buffer.clone(),
        });
        let mesh = w.resource_mut::<Assets<Mesh>>().add(mesh);
        w.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(cells),
            bevy::camera::visibility::NoFrustumCulling,
        ));
        // Stock lit PBR mesh in the same phase, used to check wake-up.
        let cube = w
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::from_length(0.75));
        let material = w
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.9, 0.45, 0.1),
                ..default()
            });
        let marker = w
            .spawn((
                Mesh3d(cube),
                MeshMaterial3d(material),
                Transform::from_xyz(2., 0., 0.),
            ))
            .id();
        w.spawn(DirectionalLight {
            illuminance: 4000.,
            ..default()
        });
        Self {
            source: Source::new(n),
            records,
            buffer,
            pitch,
            marker,
            mode: 0,
        }
    }
    // A mode switch is a topology change in the fixture. Rebind at rest.
    pub fn reset(&mut self, test: &mut Test, mode: usize) {
        let Engine::Bevy(app) = &mut test.0 else {
            unreachable!()
        };
        self.source.drive(self.mode, 0.);
        self.mode = mode;
        self.records.fill([0., 0.12, 0.42, 0.8]);
        app.world().resource::<RenderQueue>().write_buffer(
            &self.buffer,
            0,
            bytemuck::cast_slice(&self.records),
        );
        app.update();
    }
    pub fn wake(&self, test: &mut Test, y: f32) {
        let Engine::Bevy(app) = &mut test.0 else {
            unreachable!()
        };
        app.world_mut()
            .get_mut::<Transform>(self.marker)
            .unwrap()
            .translation
            .y = y;
        app.update();
    }
    // Adversarial invalidations. Use the normal app update exactly once.
    // No patches to PBR internals, even if the first frame is stale.
    pub fn invalidate(&self, test: &mut Test, event: &str) {
        let Engine::Bevy(app) = &mut test.0 else {
            unreachable!()
        };
        let w = app.world_mut();
        match event {
            "material" => {
                let id = w
                    .get::<MeshMaterial3d<StandardMaterial>>(self.marker)
                    .unwrap()
                    .0
                    .id();
                w.resource_mut::<Assets<StandardMaterial>>()
                    .get_mut(id)
                    .unwrap()
                    .base_color = Color::srgb(0.1, 0.85, 0.2);
            }
            "light" => {
                w.query::<&mut DirectionalLight>()
                    .single_mut(w)
                    .unwrap()
                    .illuminance = 900.
            }
            "camera" => {
                w.query_filtered::<&mut Transform, With<Camera3d>>()
                    .single_mut(w)
                    .unwrap()
                    .translation
                    .x = 0.25
            }
            "hide" => *w.get_mut::<Visibility>(self.marker).unwrap() = Visibility::Hidden,
            "show" => *w.get_mut::<Visibility>(self.marker).unwrap() = Visibility::Visible,
            "remove" => {
                w.despawn(self.marker);
            }
            _ => unreachable!(),
        }
        app.update();
    }
    pub fn frame(&mut self, test: &mut Test, x: f32, path: &str) -> usize {
        let Engine::Bevy(app) = &mut test.0 else {
            unreachable!()
        };
        let whole = path == "whole";
        let mut bytes = 0;
        if let Some(delta) = self.source.drive(self.mode, x) {
            let v = delta.value;
            let queue = app.world().resource::<RenderQueue>();
            for run in &delta.runs {
                let records = &mut self.records[run.clone()];
                records.fill([self.pitch * 0.15 * v, 0.12 + 0.4 * v, 0.42, 0.8 - 0.35 * v]);
                if !whole {
                    queue.write_buffer(
                        &self.buffer,
                        16 * run.start as u64,
                        bytemuck::cast_slice(records),
                    );
                    bytes += 16 * run.len();
                }
            }
            if whole {
                queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.records));
                bytes = 16 * self.records.len();
            }
        }
        match path {
            "full" => app.update(),
            "extract" | "render" => {
                let subs = app.sub_apps_mut();
                for sub in subs.sub_apps.values_mut() {
                    if path == "extract" {
                        sub.extract(subs.main.world_mut());
                    }
                    sub.update();
                }
                subs.main.world_mut().clear_trackers();
            }
            "whole" | "ranges" => replay(app),
            _ => unreachable!(),
        }
        bytes
    }
}
