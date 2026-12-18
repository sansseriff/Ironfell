use crate::{Gpu, H, W, forward::*};
use std::rc::Rc;

#[test]
#[ignore = "requires a GPU"]
fn forward_reuses_geometry_and_respects_depth() {
    let g = futures_lite::future::block_on(Gpu::new());
    let mut camera = [0.; 28];
    let mut object = [0.; 40];
    for i in [0, 5, 10, 15] {
        camera[i] = 1.;
        object[i] = 1.;
        object[i + 16] = 1.;
    }
    object[35] = 1.;
    object[38] = 1.; // unlit
    let triangle = Rc::new(Geometry {
        vertices: vec![
            [-0.5, -0.5, 0., 0., 0., 1., 1., 1., 1., 1.],
            [0.5, -0.5, 0., 0., 0., 1., 1., 1., 1., 1.],
            [0., 0.5, 0., 0., 0., 1., 1., 1., 1., 1.],
        ],
        indices: vec![0, 1, 2],
        lines: false,
    });
    let make = |z, channel: usize| {
        let mut instance = object;
        instance[14] = z;
        instance[32 + channel] = 1.;
        Draw {
            geometry: triangle.clone(),
            object: instance,
            double_sided: false,
        }
    };
    for samples in [1, 4] {
        let mut pass = Forward::new(&g.device, g.view.texture(), samples);
        let mut frame = Frame {
            camera,
            clear: wgpu::Color::BLACK,
            draws: vec![make(0.8, 0), make(0.2, 1)],
        };
        let mut run = |frame: &Frame| {
            let mut e = g.device.create_command_encoder(&Default::default());
            let bytes = pass.record(&g.device, &g.queue, &mut e, &g.view, [W, H], frame);
            g.queue.submit([e.finish()]);
            let pixels = g.pixels();
            let center = ((H / 2 * W + W / 2) * 4) as usize;
            (bytes, pixels[center..center + 3].to_vec(), pixels)
        };
        let (bytes, color, pixels) = run(&frame);
        assert_eq!(bytes, 112 + 2 * (160 + 3 * 40 + 3 * 4));
        assert_eq!(color, [255, 0, 0]);
        let (bytes, _, again) = run(&frame);
        assert_eq!(bytes, 0);
        assert!(pixels == again);
        frame.draws[0].object[12] = 1.;
        let (bytes, color, _) = run(&frame);
        assert_eq!(bytes, 160);
        assert_eq!(color, [0, 255, 0]);
        frame.draws[1].object[33] = 0.;
        frame.draws[1].object[34] = 1.;
        let (bytes, color, _) = run(&frame);
        assert_eq!(bytes, 160);
        assert_eq!(color, [0, 0, 255]);
        frame.camera[12] = -1.;
        let (bytes, color, _) = run(&frame);
        assert_eq!(bytes, 112);
        assert_eq!(color, [255, 0, 0]);
    }
}

#[test]
#[ignore = "requires a GPU"]
fn forward_coalesces_only_adjacent_records() {
    let g = futures_lite::future::block_on(Gpu::new());
    let mut pass = Forward::new(&g.device, g.view.texture(), 1);
    pass.coalesce = true;
    let geo = Rc::new(Geometry {
        vertices: vec![[0.; 10]; 3],
        indices: vec![0, 1, 2],
        lines: false,
    });
    let mut frame = Frame {
        camera: [0.; 28],
        clear: wgpu::Color::BLACK,
        draws: (0..6)
            .map(|_| Draw {
                geometry: geo.clone(),
                object: [1.; 40],
                double_sided: false,
            })
            .collect(),
    };
    let mut update = |ids: &[usize]| {
        for &i in ids {
            frame.draws[i].object[12] += 1.;
        }
        let mut e = g.device.create_command_encoder(&Default::default());
        let bytes = pass.record(&g.device, &g.queue, &mut e, &g.view, [W, H], &frame);
        g.queue.submit([e.finish()]);
        (pass.writes, bytes)
    };
    assert_eq!(update(&[]).0, 1);
    assert_eq!(update(&[]), (0, 0));
    assert_eq!(update(&[0, 1, 3, 5]), (3, 640));
    assert_eq!(update(&[1, 2, 3, 4, 5]), (1, 800));
    assert_eq!(update(&[]), (0, 0));
}
