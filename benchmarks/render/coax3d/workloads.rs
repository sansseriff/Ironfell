// Fixed inputs for the two hosts. One shared indexed solid, 768 individually
// addressable occurrences. Coordinates are already in orthographic view space.
use super::forward::{CameraData, Draw, Frame, Geometry};
use std::rc::Rc;

pub fn sequence(name: &str) -> Vec<Frame> {
    assert!(matches!(name, "assembly" | "field"));
    let geometry = Rc::new(Geometry {
        vertices: (0..8)
            .map(|i| {
                let x = if i & 1 == 0 { -1. } else { 1. };
                let y = if i & 2 == 0 { -1. } else { 1. };
                let z = if i & 4 == 0 { -1. } else { 1. };
                [x, y, z, 0., 0., 1., 1., 1., 1., 1.]
            })
            .collect(),
        indices: vec![
            0, 1, 2, 2, 1, 3, 4, 6, 5, 5, 6, 7, 0, 4, 1, 1, 4, 5, 2, 3, 6, 6, 3, 7, 0, 2, 4, 4, 2,
            6, 1, 5, 3, 3, 5, 7,
        ],
        lines: false,
    });
    (0..60)
        .map(|tick| {
            let t = tick as f32 * std::f32::consts::TAU / 60.;
            let field = name == "field";
            let mut camera = CameraData::default();
            for i in [0, 5, 10, 15] {
                camera[i] = 1.;
            }
            // Common rigid parent translation folded into the view transform.
            if !field {
                camera[12] = 0.06 * t.sin();
            }
            let mut scalars = Vec::new();
            let draws = (0..768)
                .map(|i| {
                    let x = (i % 32) as f32 - 15.5;
                    let y = (i / 32) as f32 - 11.5;
                    let mut object = [0.; 40];
                    let height = (0.3 * x + 0.2 * y).cos();
                    object[0] = 0.023;
                    object[5] = 0.031;
                    object[10] = 0.07;
                    object[12] = x * 0.057;
                    object[13] = y * 0.079;
                    object[14] = 0.5 + 0.2 * height;
                    object[15] = 1.;
                    for j in [16, 21, 26, 31] {
                        object[j] = 1.;
                    }
                    object[32..36].copy_from_slice(&[0.35 + 0.2 * height, 0.6, 0.85, 1.]);
                    if field {
                        // Cell-centered scalar. Transfer function evaluated by the shader.
                        scalars.push(0.5 + 0.5 * (0.3 * x + 0.2 * y + t).cos());
                        object[38] = 2.;
                    } else {
                        if i % 96 == 0 {
                            object[13] += 0.025 * t.cos();
                        }
                        object[38] = 1.;
                    }
                    Draw {
                        geometry: geometry.clone(),
                        object,
                        double_sided: true,
                        picture: None,
                    }
                })
                .collect();
            Frame {
                scalars,
                camera,
                clear: wgpu::Color::BLACK,
                draws,
            }
        })
        .collect()
}
