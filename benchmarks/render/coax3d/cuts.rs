// Benchmark-only cuts for one opaque view. No global Bevy or editor changes.
use bevy::{
    app::{MainScheduleOrder, RunFixedMainLoop},
    core_pipeline::core_3d::Opaque3d,
    ecs::schedule::ScheduleLabel,
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        batching::gpu_preprocessing::{GpuPreprocessingMode, GpuPreprocessingSupport},
        camera::CameraRenderGraph,
        init_gpu_resource,
        render_phase::ViewBinnedRenderPhases,
        renderer::{RenderContext, ViewQuery},
        view::{ExtractedView, ViewDepthStencilTexture, ViewTarget},
    },
};

#[derive(Resource)]
pub struct Cut {
    pub direct: bool,
}

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct OpaqueOnly;

fn cpu() -> GpuPreprocessingSupport {
    GpuPreprocessingSupport {
        max_supported_mode: GpuPreprocessingMode::None,
    }
}

pub fn install(app: &mut App, mode: &str) {
    if mode == "cut-default" {
        return;
    }
    app.world_mut()
        .resource_mut::<MainScheduleOrder>()
        .labels
        .retain(|v| *v != RunFixedMainLoop.intern());
    let direct = matches!(mode, "cut-direct" | "cut-delta");
    if mode == "cut-delta" {
        super::delta::install(app);
    }
    app.insert_resource(Cut { direct });
    let render = app.sub_app_mut(RenderApp);
    if matches!(mode, "cut-cpu" | "cut-direct" | "cut-delta") {
        // MeshRenderPlugin decides in finish. RenderStartup refreshes the
        // capability before the first frame, so both decisions must agree.
        render.insert_resource(cpu()).add_systems(
            RenderStartup,
            (|mut support: ResMut<GpuPreprocessingSupport>| *support = cpu())
                .after(init_gpu_resource::<GpuPreprocessingSupport>),
        );
    }
    if direct {
        render
            .add_systems(
                Render,
                output_format
                    .after(RenderSystems::ExtractCommands)
                    .before(RenderSystems::PrepareAssets),
            )
            .add_systems(OpaqueOnly, opaque);
    }
}

pub fn select(camera: &mut EntityWorldMut) {
    camera.insert(CameraRenderGraph::new(OpaqueOnly));
}

// WebGPU on the test Mac presents BGRA. Bevy ordinarily normalizes
// window pipelines to RGBA and converts during the final fullscreen pass.
fn output_format(mut views: Query<&mut ExtractedView>) {
    for mut v in &mut views {
        v.target_format = wgpu::TextureFormat::Bgra8UnormSrgb;
    }
}
fn opaque(
    world: &World,
    view: ViewQuery<(&ExtractedView, &ViewTarget, &ViewDepthStencilTexture)>,
    phases: Res<ViewBinnedRenderPhases<Opaque3d>>,
    mut ctx: RenderContext,
) {
    let id = view.entity();
    let (camera, target, depth) = view.into_inner();
    let Some(phase) = phases.get(&camera.retained_view_entity) else {
        return;
    };
    let Some(mut color) = target.out_texture_color_attachment(Some(LinearRgba::BLACK)) else {
        return;
    };
    assert_eq!(target.out_texture_view_format(), Some(camera.target_format));
    if let Some(msaa) = target.sampled_main_texture_view() {
        color.resolve_target = Some(color.view);
        color.view = msaa;
        color.ops.store = wgpu::StoreOp::Discard;
    }
    let mut pass = ctx.begin_tracked_render_pass(wgpu::RenderPassDescriptor {
        label: Some("opaque to canvas"),
        color_attachments: &[Some(color)],
        depth_stencil_attachment: Some(depth.get_attachment(wgpu::StoreOp::Discard)),
        ..default()
    });
    phase.render(&mut pass, world, id).unwrap();
}

// The same device, window and shader as the reference controls. Only valid
// while one rigid batch and the surface configuration remain unchanged.
use bevy::render::{
    renderer::{RenderDevice, RenderQueue},
    view::{ExtractedWindow, prepare_windows},
};
use wasm_bindgen::prelude::*;
#[wasm_bindgen]
pub struct Hot {
    draw: super::stack::Draw,
    main: bool,
    light: Option<Entity>,
}
#[wasm_bindgen]
impl Hot {
    #[wasm_bindgen(constructor)]
    pub fn new(
        test: &mut super::Test,
        main: bool,
        samples: u32,
        vertices: &[f32],
        indices: &[u32],
        ends: Vec<u32>,
    ) -> Self {
        let super::Engine::Bevy(app) = &mut test.0 else {
            unreachable!()
        };
        app.update();
        let world = app.sub_app_mut(RenderApp).world_mut();
        let window = world.query::<&ExtractedWindow>().single(world).unwrap();
        let mut draw = super::stack::Draw::new(
            world.resource::<RenderDevice>().wgpu_device().clone(),
            (**world.resource::<RenderQueue>()).clone(),
            window.physical_width,
            window.physical_height,
            window
                .swap_chain_texture_format
                .unwrap()
                .remove_srgb_suffix(),
            samples,
        );
        draw.upload(vertices, indices, ends);
        Self {
            draw,
            main,
            light: None,
        }
    }
    pub fn lighting(&mut self, test: &mut super::Test, on: bool) {
        let super::Engine::Bevy(app) = &mut test.0 else {
            unreachable!()
        };
        let w = app.world_mut();
        let material = w.resource::<super::Shared>().0.clone();
        w.resource_mut::<Assets<StandardMaterial>>()
            .get_mut(&material)
            .unwrap()
            .unlit = !on;
        if let Some(id) = self.light.take() {
            w.despawn(id);
        }
        if on {
            self.light = Some(
                w.spawn(DirectionalLight {
                    illuminance: 1200.,
                    ..default()
                })
                .id(),
            );
        }
    }
    pub fn frame(&self, test: &mut super::Test, clip: &[f32], angle: f32) {
        if self.light.is_some() {
            test.spin(angle);
            return;
        }
        let super::Engine::Bevy(app) = &mut test.0 else {
            unreachable!()
        };
        if self.main {
            *app.world_mut().resource_mut::<super::Pose>() =
                super::Pose(Quat::from_rotation_z(angle), usize::MAX);
            let main = &mut app.sub_apps_mut().main;
            main.run_default_schedule();
            main.world_mut().clear_trackers();
        }
        let world = app.sub_app_mut(RenderApp).world_mut();
        world.run_system_cached(prepare_windows).unwrap();
        let queue = world.resource::<RenderQueue>().clone();
        let mut window = world
            .query::<&mut ExtractedWindow>()
            .single_mut(world)
            .unwrap();
        let texture = &window.swap_chain_texture.as_ref().unwrap().texture;
        self.draw.record(clip, texture.create_view(&default()));
        window.swap_chain_texture_view.take();
        window.present(&queue);
        if self.main {
            world
                .resource::<bevy::time::TimeSender>()
                .0
                .try_send(bevy::platform::time::Instant::now())
                .unwrap();
        }
    }
}
