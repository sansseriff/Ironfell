// Disposable single-view experiment. Replay allows four moving pulses and
// optional scale updates on the fixed grid. Other edits need full preparation.
use super::{EmbedCam, RetainedRenderer, ScreenRect, ViewImage};
use bevy::{
    app::SubApps,
    camera::visibility::RenderLayers,
    core_pipeline::{
        core_2d::prepare_core_2d_depth_textures,
        core_3d::{Transparent3d, TransparentSortingInfo3d, prepare_core_3d_depth_textures},
    },
    math::{Affine3, Affine3Ext},
    pbr::MeshUniform,
    prelude::*,
    render::{
        batching::no_gpu_preprocessing::BatchedInstanceBuffer,
        mesh::RenderMesh,
        render_asset::RenderAssets,
        render_phase::ViewSortedRenderPhases,
        render_resource::ShaderType,
        renderer::{RenderQueue, render_system},
        texture::TextureCache,
        view::{
            ExtractedView, clear_view_attachments, prepare_view_attachments, prepare_view_targets,
            prepare_windows,
        },
    },
};
use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
};
use wasm_bindgen::prelude::*;
#[wasm_bindgen(module = "/../benchmarks/render/coax3d/retained.js")]
extern "C" {
    pub fn cpu_builder() -> bool;
    fn timer(cmd: &str) -> String;
}
#[derive(Default)]
struct Test {
    active: bool,
    pin: bool,
    inactive: usize,
    arm: bool,
    frozen: bool,
    reference: bool,
    references: usize,
    tiles: usize,
    dynamic: bool,
    tick: usize,
    tile_writes: usize,
    view: Option<Mat4>,
    original: Option<GlobalTransform>,
    replay: bool,
    grid: bool,
    force: bool,
    offset: bool,
    key: Option<u64>,
    full: usize,
    hits: usize,
    writes: usize,
    sorted: usize,
    objects: usize,
    missing: usize,
    camera: usize,
}
thread_local! { static STATE:RefCell<Test>=RefCell::default(); }
pub fn control(cmd: Option<&str>) -> String {
    STATE.with_borrow_mut(|s| {
        match cmd {
            Some("grid" | "dynamic") => {
                s.grid = true;
                s.dynamic = cmd == Some("dynamic");
            }
            Some("pin") => s.pin = true,
            Some("full") => s.replay = false,
            Some("reuse") => {
                assert!(cpu_builder());
                s.replay = true;
            }
            Some("camera") => s.offset = !s.offset,
            Some("freeze") => s.arm = true,
            Some("reference") => {
                assert!(s.frozen);
                s.reference = true;
            }
            Some("resume") => s.frozen = false,
            Some("start" | "stop") => return timer(cmd.unwrap()),
            None => {
                return serde_json::json!({
                    "tileWrites": s.tile_writes, "full": s.full, "hits": s.hits,
                    "writes": s.writes, "sorted": s.sorted, "objects": s.objects,
                    "missing": s.missing, "camera": s.camera, "frozen": s.frozen,
                    "cpuBuilder": cpu_builder(), "references": s.references, "inactive": s.inactive
                })
                .to_string();
            }
            _ => panic!("unknown probe action"),
        }
        s.active = true;
        s.force = true;
        "true".into()
    })
}
// Wake before culling and layer versioning for the pinned comparison.
pub fn pinned() -> bool {
    STATE.with_borrow(|s| s.pin)
}
pub fn wake(w: &mut World) {
    STATE.with_borrow_mut(|s| {
        if std::mem::take(&mut s.force) {
            w.resource_mut::<crate::RedrawNeeded>().now = true;
        }
    })
}
#[derive(Component)]
struct Tile {
    index: usize,
    size: f32,
}

fn grid(w: &mut World, pose: Mat4, clip: Mat4, layers: RenderLayers, dynamic: bool) {
    let mesh = w
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::new(1., 1., 1.));
    let mat = w
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.13, 0.52, 0.74),
            alpha_mode: if dynamic {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            unlit: true,
            ..default()
        });
    let inv = pose * clip.inverse();
    let at = |x, y| inv.project_point3(Vec3::new(x, y, 0.5));
    let size = at(0., 0.).distance(at(0.013, 0.));
    for i in 0..2048 {
        let x = ((i % 128) as f32 + 0.5) / 64. - 1.;
        let y = ((i / 128) as f32 + 0.5) * 0.024 - 0.96;
        w.spawn((
            Tile { index: i, size },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            layers.clone(),
            Transform::from_translation(at(x, y))
                .with_rotation(Quat::from_rotation_y(i as f32 * 0.1))
                .with_scale(Vec3::splat(size)),
        ));
    }
}
pub fn live(subs: &mut SubApps) -> bool {
    STATE.with_borrow_mut(|s| {
        if !s.active {
            return false;
        }
        let w = subs.main.world_mut();
        let (camera, cam, pose, layers, img, rect) = w
            .query_filtered::<(
                Entity,
                &Camera,
                &GlobalTransform,
                &RenderLayers,
                &ViewImage,
                &ScreenRect,
            ), With<EmbedCam>>()
            .single(w)
            .unwrap();
        let (mut pose, clip, layers) = (pose.to_matrix(), cam.clip_from_view(), layers.clone());
        let active = cam.is_active;
        let mut h = DefaultHasher::new();
        (
            camera,
            img.image.id(),
            rect.size,
            rect.pos,
            active,
            clip.to_cols_array().map(f32::to_bits),
        )
            .hash(&mut h);
        if !active {
            s.key = None;
            s.full += 1;
            s.inactive += 1;
            return false;
        }
        if std::mem::take(&mut s.grid) {
            grid(w, pose, clip, layers.clone(), s.dynamic);
            s.tiles = 2048;
        }
        if s.offset {
            let base = *s
                .original
                .get_or_insert(*w.get::<GlobalTransform>(camera).unwrap());
            pose = base.to_matrix() * Mat4::from_rotation_y(0.045);
            *w.get_mut::<GlobalTransform>(camera).unwrap() = GlobalTransform::from(pose);
        } else if let Some(base) = s.original.take() {
            *w.get_mut::<GlobalTransform>(camera).unwrap() = base;
            pose = base.to_matrix();
        }
        // Each synthetic instance has an independent scale. Cycle through
        // 32 scattered instances per frame. Centers and sort keys stay fixed.
        // Drive the identical main-world transforms on every path.
        if s.dynamic {
            s.tick += 1;
            for (tile, mut x) in w.query::<(&Tile, &mut GlobalTransform)>().iter_mut(w) {
                if tile.index % 64 == s.tick % 64 {
                    let mut t = x.compute_transform();
                    t.scale = Vec3::splat(
                        tile.size
                            * (0.72 + 0.25 * (s.tick as f32 * 0.024 + tile.index as f32).sin()),
                    );
                    *x = GlobalTransform::from(t);
                }
            }
        }
        if !s.replay {
            s.key = None;
            s.full += 1;
            s.objects = 11 + s.tiles;
            return false;
        }
        pose.to_cols_array().map(f32::to_bits).hash(&mut h);
        for (light, x) in w.query::<(&PointLight, &GlobalTransform)>().iter(w) {
            (
                light.intensity.to_bits(),
                x.to_matrix().to_cols_array().map(f32::to_bits),
            )
                .hash(&mut h);
        }
        let mut moving = Vec::new();
        s.objects = s.tiles;
        for (e, m, a, x, l, v) in w
            .query_filtered::<(
                Entity,
                &Mesh3d,
                &MeshMaterial3d<StandardMaterial>,
                &GlobalTransform,
                &RenderLayers,
                &InheritedVisibility,
            ), Without<Tile>>()
            .iter(w)
        {
            if !v.get() || !l.intersects(&layers) {
                continue;
            }
            s.objects += 1;
            (e, m.id(), a.id()).hash(&mut h);
            if matches!(
                w.resource::<Assets<StandardMaterial>>()
                    .get(a.id())
                    .unwrap()
                    .alpha_mode,
                AlphaMode::Blend
            ) {
                moving.push((e, m.id(), Affine3::from(x.affine())));
            } else {
                x.to_matrix().to_cols_array().map(f32::to_bits).hash(&mut h);
            }
        }
        let key = h.finish();
        let changed = s.key.replace(key) != Some(key);
        let assets = w
            .resource::<Messages<AssetEvent<Mesh>>>()
            .iter_current_update_messages()
            .next()
            .is_some()
            || w.resource::<Messages<AssetEvent<StandardMaterial>>>()
                .iter_current_update_messages()
                .next()
                .is_some();
        if !changed && !assets && moving.len() == 4 {
            let r = subs.sub_apps.values_mut().next().unwrap().world_mut();
            let start = bevy::platform::time::Instant::now();
            if patch(w, r, camera, &moving, s) {
                draw(r);
                s.hits += 1;
                s.frozen = std::mem::take(&mut s.arm);
                crate::perf::schedule_named("render: update", start);
                return true;
            }
            s.missing += 1;
        }
        if s.view.replace(pose) != Some(pose) {
            s.camera += 1;
        }
        s.full += 1;
        false
    })
}
fn patch(
    main: &World,
    r: &mut World,
    camera: Entity,
    moving: &[(Entity, AssetId<Mesh>, Affine3)],
    s: &mut Test,
) -> bool {
    let mut query = r.query::<&ExtractedView>();
    r.resource_scope(
        |r, mut phases: Mut<ViewSortedRenderPhases<Transparent3d>>| {
            let Some(view) = query
                .iter(r)
                .find(|v| v.retained_view_entity.main_entity.id() == camera)
            else {
                return false;
            };
            let Some(phase) = phases.get_mut(&view.retained_view_entity) else {
                return false;
            };
            if phase
                .items
                .values()
                .filter(|i| main.get::<Tile>(i.entity.1.id()).is_none())
                .count()
                != 4
                || phase.items.values().any(|i| {
                    main.get::<Tile>(i.entity.1.id()).is_none()
                        && (i.batch_range.len() != 1
                            || !moving.iter().any(|m| m.0 == i.entity.1.id()))
                })
            {
                return false;
            }
            let buffer = r.resource::<BatchedInstanceBuffer<MeshUniform>>();
            let Some(wgpu::BindingResource::Buffer(b)) = buffer.instance_data_binding() else {
                return false;
            };
            let q = r.resource::<RenderQueue>();
            let mut before = Vec::new();
            for i in phase.items.values_mut() {
                // In Bevy 0.20 CPU batching each sorted item keeps its
                // original start even when the first range expands over it.
                let e = i.entity.1.id();
                before.push(e);
                let offset = b.offset + MeshUniform::min_size().get() * i.batch_range.start as u64;
                if let Some(tile) = main.get::<Tile>(e) {
                    if tile.index % 64 == s.tick % 64 {
                        let t = Affine3::from(main.get::<GlobalTransform>(e).unwrap().affine());
                        write(q, b.buffer, offset, t);
                        s.tile_writes += 1;
                    }
                    continue;
                }
                let &(_, id, t) = moving.iter().find(|m| m.0 == e).unwrap();
                let TransparentSortingInfo3d::Sorted {
                    ref mut mesh_center,
                    ..
                } = i.sorting_info
                else {
                    unreachable!()
                };
                *mesh_center = t.transform_point3(
                    r.resource::<RenderAssets<RenderMesh>>()
                        .get(id)
                        .unwrap()
                        .aabb_center,
                );
                write(q, b.buffer, offset, t);
                s.writes += 1;
            }
            phase.recalculate_sort_keys(view);
            phase.sort();
            s.sorted += usize::from(phase.items.values().map(|i| i.entity.1.id()).ne(before));
            true
        },
    )
}
fn draw(w: &mut World) {
    w.run_system_cached(clear_view_attachments).unwrap();
    w.run_system_cached(prepare_windows).unwrap();
    w.run_system_cached(prepare_view_attachments).unwrap();
    w.run_system_cached(prepare_view_targets).unwrap();
    w.run_system_cached(prepare_core_3d_depth_textures).unwrap();
    w.run_system_cached(prepare_core_2d_depth_textures).unwrap();
    for t in w
        .resource::<RetainedRenderer>()
        .0
        .lock()
        .unwrap()
        .targets
        .values_mut()
    {
        if t.surround.is_some() {
            t.rendered = false;
        }
    }
    w.run_system_cached(render_system).unwrap();
    w.resource_mut::<TextureCache>().update();
}
pub fn install(app: &mut App) {
    use bevy::render::{
        RenderApp, RenderStartup,
        batching::gpu_preprocessing::{GpuPreprocessingMode, GpuPreprocessingSupport},
        init_gpu_resource,
    };
    if !cpu_builder() {
        return;
    }
    let cpu = || GpuPreprocessingSupport {
        max_supported_mode: GpuPreprocessingMode::None,
    };
    app.sub_app_mut(RenderApp)
        .insert_resource(cpu())
        .add_systems(
            RenderStartup,
            (move |mut v: ResMut<GpuPreprocessingSupport>| *v = cpu())
                .after(init_gpu_resource::<GpuPreprocessingSupport>),
        );
}

// Freeze immediately after a moving replay, then render the very same
// main world through full extraction without advancing the animation.
pub fn frozen(app: &mut crate::WorkerApp) -> bool {
    STATE.with_borrow_mut(|s| {
        if !s.frozen {
            return false;
        }
        if std::mem::take(&mut s.reference) {
            s.references += 1;
            let subs = app.sub_apps_mut();
            for sub in subs.sub_apps.values_mut() {
                sub.extract(subs.main.world_mut());
                sub.update();
            }
        }
        true
    })
}

// The first 132 bytes of Bevy 0.20 MeshUniform. This fixture uses no
// velocity pass, skinning or negative scale transitions.
fn write(q: &RenderQueue, buffer: &wgpu::Buffer, offset: u64, t: Affine3) {
    let matrix = t.to_transpose();
    let (a, z) = t.inverse_transpose_3x3();
    let mut data = [0f32; 33];
    data[..12].copy_from_slice(bytemuck::cast_slice(&matrix));
    data[12..24].copy_from_slice(bytemuck::cast_slice(&matrix));
    data[24..32].copy_from_slice(bytemuck::cast_slice(&a));
    data[32] = z;
    q.write_buffer(buffer, offset, bytemuck::cast_slice(&data));
}
