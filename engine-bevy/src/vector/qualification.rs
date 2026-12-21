//! Native benchmark access to the same display lists, tessellator and render
//! passes as live views. No Bevy schedule, atlas or alternate rasterizer.
pub use super::{DisplayListBuilder, Recorded};
use super::{display_list::DrawCmd, mesh};
use kurbo::Affine;
use std::sync::Arc;
use wgpu::{Device, Queue, TextureView};

pub struct Replay {
    renderer: mesh::Renderer,
    geometry: mesh::Geometry,
    scene: mesh::Scene,
}

impl Replay {
    pub fn new(device: &Device) -> Self {
        Self {
            renderer: mesh::Renderer::new(device),
            geometry: Default::default(),
            scene: Default::default(),
        }
    }

    pub fn gradient_widths(&self) -> Vec<u32> {
        self.geometry.gradient_widths()
    }

    pub fn draw<'a>(
        &mut self,
        device: &Device,
        queue: &Queue,
        target: &TextureView,
        items: impl Iterator<Item = (Affine, &'a Arc<Recorded>)>,
    ) {
        self.scene.reset();
        self.geometry.collect();
        for (transform, list) in items {
            let mut i = 0;
            while i < list.cmds().len() {
                match list.cmds()[i] {
                    DrawCmd::PushOpacity { opacity, .. } => {
                        self.scene.begin(mesh::Effect::Opacity(opacity));
                        i += 1;
                    }
                    DrawCmd::PopLayer => {
                        self.scene.pop();
                        i += 1;
                    }
                    DrawCmd::Fill { .. } | DrawCmd::Stroke { .. } | DrawCmd::PushClip { .. } => {
                        i = self
                            .geometry
                            .run(device, queue, &mut self.scene, list, i, transform);
                    }
                    _ => panic!("unsupported qualification command"),
                }
            }
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        self.renderer.render(
            &mut self.scene,
            device,
            queue,
            &mut encoder,
            target,
            &Default::default(),
        );
        queue.submit([encoder.finish()]);
    }
}
