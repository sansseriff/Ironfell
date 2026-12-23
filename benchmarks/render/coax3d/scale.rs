// Standalone main-thread comparison. No editor compositor. The delta trial embeds an Iron store.
#![cfg(target_arch = "wasm32")]
mod cuts;
mod delta;
#[allow(dead_code)]
#[path = "../../../engine-bevy/src/vector/display_list.rs"]
mod display_list;
#[path = "../../../core/render/retained_buffer.rs"]
mod retained_buffer;
#[path = "../../../engine/render3d/forward.rs"]
mod forward;
#[allow(dead_code)]
#[path = "../../../engine-bevy/src/perf.rs"]
mod perf;
mod phase;
mod stack;
#[path = "../../../engine-bevy/src/surface.rs"]
mod surface;
mod tiles;
use bevy::camera::CameraProjection;
use bevy::{
    prelude::*,
    window::{RawHandleWrapper, WindowPlugin, WindowWrapper},
};
use forward::*;
use wasm_bindgen::prelude::*;

#[derive(Resource)]
struct Shared(Handle<StandardMaterial>);
#[derive(Resource)]
struct Pose(Quat, usize);
#[derive(Component)]
struct Rank(usize);
fn animate(pose: Res<Pose>, mut meshes: Query<(&Rank, &mut Transform)>) {
    for (rank, mut tr) in &mut meshes {
        if rank.0 >= pose.1 {
            continue;
        }
        tr.rotation = pose.0;
    }
}
struct Direct {
    surface: wgpu::Surface<'static>,
    d: wgpu::Device,
    q: wgpu::Queue,
    frame: Frame,
    pass: Option<Forward>,
    mode: u32,
}
enum Engine {
    Direct(Direct),
    Bevy(App),
}
#[wasm_bindgen]
pub struct Test(Engine, bool, bool);
#[wasm_bindgen]
impl Test {
    pub async fn init(canvas: web_sys::HtmlCanvasElement, backend: &str, profile: bool) -> Test {
        console_error_panic_hook::set_once();
        let cut = backend.starts_with("cut-");
        if backend.starts_with("bevy") || cut {
            let mut app = App::new();
            let wrapper = WindowWrapper::new(app_surface::CanvasWrapper::new(
                app_surface::Canvas::new("screen", 1),
            ));
            let window = surface::spawn_external_window(
                &mut app,
                RawHandleWrapper::new(&wrapper).unwrap(),
                canvas.width(),
                canvas.height(),
                default(),
            );
            app.insert_non_send(wrapper);
            let plugins = DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    ..default()
                })
                .set(bevy::pbr::PbrPlugin {
                    use_gpu_instance_buffer_builder: !matches!(
                        backend,
                        "cut-cpu" | "cut-direct" | "cut-delta"
                    ),
                    prepass_enabled: false,
                    add_default_deferred_lighting_plugin: false,
                    ..default()
                });
            let plugins = if cut && backend != "cut-default" {
                #[cfg(feature = "mesh-aa")]
                let plugins = plugins.disable::<bevy::anti_alias::AntiAliasPlugin>();
                plugins
                    .disable::<bevy::input::InputPlugin>()
                    .disable::<bevy::sprite_render::SpriteRenderPlugin>()
                    .disable::<bevy::sprite::SpritePlugin>()
            } else {
                plugins
            };
            app.add_plugins(plugins);
            if cut {
                cuts::install(&mut app, backend);
            }
            if !cut && !matches!(backend, "bevy" | "bevy-iron") {
                tiles::install(&mut app, backend);
            }
            surface::announce_window(&mut app, window);
            if profile {
                app.add_plugins(perf::PerfPlugin);
            }
            return Test(Engine::Bevy(app), profile, backend != "bevy");
        }
        let i = wgpu::Instance::default();
        let surface = i
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .unwrap();
        let a = i
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..default()
            })
            .await
            .unwrap();
        let (d, q) = a.request_device(&default()).await.unwrap();
        surface.configure(&d, &surface.get_default_config(&a, 1600, 1000).unwrap());
        let mut camera = CameraData::default();
        camera[..16].copy_from_slice(
            &(PerspectiveProjection {
                fov: 0.8,
                aspect_ratio: 1.6,
                near: 0.1,
                ..default()
            }
            .get_clip_from_view()
                * Mat4::from_translation(Vec3::NEG_Z * 5.))
            .to_cols_array(),
        );
        Test(
            Engine::Direct(Direct {
                surface,
                d,
                q,
                pass: None,
                mode: 0,
                frame: Frame {
                    camera,
                    clear: wgpu::Color::BLACK,
                    draws: vec![],
                },
            }),
            false,
            false,
        )
    }
    #[cfg(feature = "mesh-aa")]
    pub fn post(&mut self, mode: &str) {
        use bevy::anti_alias::{fxaa::Fxaa, smaa::Smaa};
        let Engine::Bevy(app) = &mut self.0 else {
            unreachable!()
        };
        let world = app.world_mut();
        let entity = world
            .query_filtered::<Entity, With<Camera3d>>()
            .single(world)
            .unwrap();
        let mut camera = world.entity_mut(entity);
        match mode {
            "fxaa" => {
                camera.insert(Fxaa::default());
            }
            "smaa" => {
                camera.insert(Smaa::default());
            }
            _ => panic!("unknown AA mode"),
        }
    }
    pub fn aa(&mut self, samples: u32, aspect: f32) {
        let Engine::Bevy(app) = &mut self.0 else {
            unreachable!()
        };
        let world = app.world_mut();
        for (mut msaa, mut projection) in world
            .query::<(&mut Msaa, &mut Projection)>()
            .iter_mut(world)
        {
            *msaa = match samples {
                1 => Msaa::Off,
                4 => Msaa::Sample4,
                _ => panic!("unsupported samples"),
            };
            if let Projection::Perspective(ref mut p) = *projection {
                p.aspect_ratio = aspect;
            }
        }
    }
    pub fn ready(&mut self) -> bool {
        if let Engine::Bevy(app) = &mut self.0 {
            if app.plugins_state() != bevy::app::PluginsState::Ready {
                return false;
            }
            app.finish();
            app.cleanup();
            let h = app
                .world_mut()
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial {
                    unlit: true,
                    ..default()
                });
            app.insert_resource(Shared(h))
                .insert_resource(Pose(Quat::IDENTITY, 0))
                .add_systems(Update, animate);
            app.insert_resource(ClearColor(Color::BLACK));
            if self.2 {
                app.world_mut()
                    .resource_mut::<bevy::light::cluster::GlobalClusterSettings>()
                    .gpu_clustering = None;
            }
            let direct = app
                .world()
                .get_resource::<cuts::Cut>()
                .is_some_and(|c| c.direct);
            let mut camera = app.world_mut().spawn((
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: 0.8,
                    ..default()
                }),
                Transform::from_xyz(0., 0., 5.),
                Msaa::Off,
                bevy::core_pipeline::tonemapping::Tonemapping::None,
            ));
            if self.2 {
                if direct {
                    cuts::select(&mut camera);
                }
                camera.insert(bevy::light::cluster::ClusterConfig::Single);
            }
        }
        true
    }
    pub fn reset_scene(&mut self) {
        let Engine::Bevy(app) = &mut self.0 else {
            unreachable!()
        };
        let w = app.world_mut();
        let ids = w
            .query_filtered::<Entity, With<Rank>>()
            .iter(w)
            .collect::<Vec<_>>();
        for id in ids {
            w.despawn(id);
        }
        for mut projection in w.query::<&mut Projection>().iter_mut(w) {
            if let Projection::Perspective(ref mut p) = *projection {
                p.fov = 40f32.to_radians();
                p.near = 1.;
            }
        }
    }
    pub fn spin(&mut self, t: f32) {
        let Engine::Bevy(app) = &mut self.0 else {
            unreachable!()
        };
        *app.world_mut().resource_mut::<Pose>() = Pose(Quat::from_rotation_z(t), usize::MAX);
        app.update();
    }
    pub fn add(&mut self, v: &[f32], indices: Vec<u32>, rank: usize) {
        match &mut self.0 {
            Engine::Bevy(app) => {
                if let Some(mut b) = app.world_mut().get_resource_mut::<tiles::Builder>() {
                    return b.add(v, &indices, rank);
                }
                let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default());
                mesh.insert_attribute(
                    Mesh::ATTRIBUTE_POSITION,
                    v.chunks_exact(6)
                        .map(|p| [p[0], p[1], p[2]])
                        .collect::<Vec<_>>(),
                );
                mesh.insert_attribute(
                    Mesh::ATTRIBUTE_COLOR,
                    v.chunks_exact(6)
                        .map(|p| [p[3], p[4], p[5], 1.])
                        .collect::<Vec<_>>(),
                );
                mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; v.len() / 6]);
                mesh.insert_indices(bevy::mesh::Indices::U32(indices));
                let world = app.world_mut();
                let h = world.resource_mut::<Assets<Mesh>>().add(mesh);
                let mat = world.resource::<Shared>().0.clone();
                world.spawn((Mesh3d(h), MeshMaterial3d(mat), Rank(rank)));
            }
            Engine::Direct(g) => {
                // The browser swapchain is unorm. The probe normally relies on
                // Iron's sRGB target. Encode these static vertex colors once.
                let encode = |c: f32| 1.055 * c.powf(1. / 2.4) - 0.055;
                let vertices = v
                    .chunks_exact(6)
                    .map(|p| {
                        [
                            p[0],
                            p[1],
                            p[2],
                            0.,
                            0.,
                            1.,
                            encode(p[3]),
                            encode(p[4]),
                            encode(p[5]),
                            1.,
                        ]
                    })
                    .collect();
                g.frame.draws.push(Draw {
                    geometry: Geometry {
                        vertices,
                        indices,
                        lines: false,
                    }
                    .into(),
                    object: [1.; 28],
                    picture: None,
                    double_sided: false,
                });
            }
        }
    }
    pub fn configure(&mut self, mode: u32) {
        if let Engine::Bevy(app) = &mut self.0 {
            if app.world().contains_resource::<tiles::Builder>() {
                tiles::finish(app);
            }
        }
        let Engine::Direct(g) = &mut self.0 else {
            return;
        };
        g.mode = mode;
        if mode == 2 {
            // Pack once. Keep the same object table and per-tile transform indices.
            let mut packed = Geometry {
                vertices: vec![],
                indices: vec![],
                lines: false,
            };
            for draw in &g.frame.draws {
                let geo = &draw.geometry;
                assert_eq!(geo.vertices.len(), 561);
                let offset = packed.vertices.len() as u32;
                packed.vertices.extend_from_slice(&geo.vertices);
                packed
                    .indices
                    .extend(geo.indices.iter().map(|i| i + offset));
            }
            g.frame.draws[0].geometry = packed.into();
        }
    }
    pub fn report(&mut self) -> String {
        if let Engine::Bevy(app) = &mut self.0 {
            perf::count_systems(app);
        }
        perf::report(true).to_string()
    }
    pub fn draw(&mut self, t: f32, active: usize) -> usize {
        let rotation = Quat::from_rotation_y(t) * Quat::from_rotation_x(0.32);
        match &mut self.0 {
            Engine::Bevy(app) => {
                *app.world_mut().resource_mut::<Pose>() = Pose(rotation, active);
                if self.1 {
                    // Mirror SubApps::update in Bevy 0.20, including tracker resets.
                    use bevy::platform::time::Instant;
                    let subs = app.sub_apps_mut();
                    let start = Instant::now();
                    subs.main.run_default_schedule();
                    perf::schedule_named("main", start);
                    for sub in subs.sub_apps.values_mut() {
                        let start = Instant::now();
                        sub.extract(subs.main.world_mut());
                        perf::schedule_named("extract", start);
                        let start = Instant::now();
                        sub.update();
                        perf::schedule_named("update", start);
                    }
                    subs.main.world_mut().clear_trackers();
                } else {
                    app.update();
                }
                0
            }
            Engine::Direct(g) => {
                let m = Mat4::from_quat(rotation).to_cols_array();
                for draw in g.frame.draws.iter_mut().take(active) {
                    draw.object[..16].copy_from_slice(&m);
                    draw.object[16..20].copy_from_slice(&[0.,0.,0.,1.]);
                }
                let output = match g.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(f)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
                    _ => panic!("surface lost"),
                };
                let pass = g.pass.get_or_insert_with(|| {
                    if g.mode == 2 {
                        Forward::with_vertex(&g.d, &output.texture, 1, "vs_tiles")
                    } else {
                        Forward::new(&g.d, &output.texture, 1)
                    }
                });
                pass.coalesce = g.mode != 0;
                let mut enc = g.d.create_command_encoder(&default());
                pass.record(
                    &g.d,
                    &g.q,
                    &mut enc,
                    &output.texture.create_view(&default()),
                    [1600, 1000],
                    &g.frame,
                );
                g.q.submit([enc.finish()]);
                g.q.present(output);
                pass.writes
            }
        }
    }
}
