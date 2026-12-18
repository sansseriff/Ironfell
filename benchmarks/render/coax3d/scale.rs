// Standalone main-thread comparison. No Iron document or compositor.
#![cfg(target_arch = "wasm32")]
mod forward;
#[path = "../../../src/surface.rs"]
mod surface;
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
pub struct Test(Engine);
#[wasm_bindgen]
impl Test {
    pub async fn init(canvas: web_sys::HtmlCanvasElement, bevy: bool) -> Test {
        console_error_panic_hook::set_once();
        if bevy {
            let mut app = App::new();
            let wrapper = WindowWrapper::new(app_surface::CanvasWrapper::new(
                app_surface::Canvas::new("screen", 1),
            ));
            let window = surface::spawn_external_window(
                &mut app,
                RawHandleWrapper::new(&wrapper).unwrap(),
                1600,
                1000,
                default(),
            );
            app.insert_non_send(wrapper);
            app.add_plugins(
                DefaultPlugins
                    .set(WindowPlugin {
                        primary_window: None,
                        ..default()
                    })
                    .set(bevy::pbr::PbrPlugin {
                        prepass_enabled: false,
                        add_default_deferred_lighting_plugin: false,
                        ..default()
                    }),
            );
            surface::announce_window(&mut app, window);
            return Test(Engine::Bevy(app));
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
        let mut camera = [0.; 28];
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
        Test(Engine::Direct(Direct {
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
        }))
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
            app.world_mut().spawn((
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: 0.8,
                    ..default()
                }),
                Transform::from_xyz(0., 0., 5.),
                Msaa::Off,
                bevy::core_pipeline::tonemapping::Tonemapping::None,
            ));
        }
        true
    }
    pub fn add(&mut self, v: &[f32], indices: Vec<u32>, rank: usize) {
        match &mut self.0 {
            Engine::Bevy(app) => {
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
                    object: [1.; 40],
                    double_sided: false,
                });
            }
        }
    }
    pub fn configure(&mut self, mode: u32) {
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
    pub fn draw(&mut self, t: f32, active: usize) -> usize {
        let rotation = Quat::from_rotation_y(t) * Quat::from_rotation_x(0.32);
        match &mut self.0 {
            Engine::Bevy(app) => {
                *app.world_mut().resource_mut::<Pose>() = Pose(rotation, active);
                app.update();
                0
            }
            Engine::Direct(g) => {
                let m = Mat4::from_quat(rotation).to_cols_array();
                for draw in g.frame.draws.iter_mut().take(active) {
                    draw.object[..16].copy_from_slice(&m);
                    draw.object[16..32].copy_from_slice(&m)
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
