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
            picture: None,
        }
    };
    for samples in [1, 4] {
        let mut pass = Forward::new(&g.device, g.view.texture(), samples);
        let mut frame = Frame {
            scalars: vec![],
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
        assert_eq!(bytes, 112 + 2 * 160 + 3 * 40 + 3 * 4);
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
        assert_eq!(bytes, 4);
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
        scalars: vec![],
        camera: [0.; 28],
        clear: wgpu::Color::BLACK,
        draws: (0..6)
            .map(|_| Draw {
                geometry: geo.clone(),
                object: [1.; 40],
                double_sided: false,
                picture: None,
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

#[test]
#[ignore = "requires a GPU"]
fn forward_restores_color_and_depth_and_invalidates() {
    let g = futures_lite::future::block_on(Gpu::with_usage(wgpu::TextureUsages::COPY_DST));
    let geo = Rc::new(Geometry {
        vertices: vec![
            [-0.5, -0.5, 0., 0., 0., 1., 1., 1., 1., 1.],
            [0.5, -0.5, 0., 0., 0., 1., 1., 1., 1., 1.],
            [0., 0.5, 0., 0., 0., 1., 1., 1., 1., 1.],
        ],
        indices: vec![0, 1, 2],
        lines: false,
    });
    let make = |channel: usize, z, alpha| {
        let mut object = [0.; 40];
        for i in [0, 5, 10, 15] {
            object[i] = 1.;
            object[i + 16] = 1.;
        }
        object[14] = z;
        object[32 + channel] = 1.;
        object[35] = alpha;
        object[38] = 1.;
        Draw {
            geometry: geo.clone(),
            object,
            double_sided: false,
            picture: None,
        }
    };
    for samples in [1, 4] {
        let mut camera = [0.; 28];
        for i in [0, 5, 10, 15] {
            camera[i] = 1.;
        }
        let mut frame = Frame {
            scalars: vec![],
            camera,
            clear: wgpu::Color::BLACK,
            draws: vec![make(0, 0.5, 1.), make(1, 0.2, 0.5), make(2, 0.8, 0.5)],
        };
        let mut cached = Forward::new(&g.device, g.view.texture(), samples);
        let mut full = Forward::new(&g.device, g.view.texture(), samples);
        cached.cache_opaque = true;
        let mut check = |f: &Frame, size, hit| {
            let before = cached.hits;
            let render = |p: &mut Forward| {
                let mut e = g.device.create_command_encoder(&Default::default());
                p.record(&g.device, &g.queue, &mut e, &g.view, size, f);
                g.queue.submit([e.finish()]);
                g.pixels()
            };
            let a = render(&mut cached);
            assert!(a == render(&mut full));
            assert_eq!(cached.hits - before, usize::from(hit && samples == 1));
            let i = ((H / 2 * W + W / 2) * 4) as usize;
            a[i..i + 3].to_vec()
        };
        let size = [W, H];
        let center = check(&frame, size, false);
        assert!(center[0] > 120 && center[1] == 0 && center[2] > 120);
        check(&frame, size, true);
        frame.draws[1].object[14] = 0.9;
        frame.draws.swap(1, 2);
        check(&frame, size, true);
        frame.draws[1].object[12] = 0.4;
        check(&frame, size, true);
        frame.draws.pop();
        check(&frame, size, true);
        frame.draws[0].object[12] = 0.3;
        check(&frame, size, false);
        frame.draws[0].double_sided = true;
        check(&frame, size, false);
        frame.draws[0].geometry = Rc::new(Geometry {
            vertices: geo.vertices.clone(),
            indices: vec![0, 2, 1],
            lines: false,
        });
        check(&frame, size, false);
        frame.camera[12] = 0.1;
        check(&frame, size, false);
        frame.clear = wgpu::Color::WHITE;
        check(&frame, size, false);
        check(&frame, [W / 2, H], false);
        frame.draws[1].object[35] = 1.;
        check(&frame, [W / 2, H], false);
        frame.draws.swap(0, 1);
        frame.draws[0].object[35] = 0.5;
        check(&frame, [W / 2, H], false);
        frame.draws.clear();
        check(&frame, size, false);
        assert_eq!(cached.builds, if samples == 1 { 8 } else { 0 });
    }
}

#[test]
#[ignore = "requires a GPU"]
fn forward_independent_bindings_and_shared_instances() {
    let g = futures_lite::future::block_on(Gpu::with_usage(wgpu::TextureUsages::COPY_DST));
    let mut slot = crate::retained_buffer::Words::default();
    let usage = wgpu::BufferUsages::VERTEX;
    let first = slot.allocate(&g.device, usage, 4, "test").clone();
    for (mut data, expected) in [
        (vec![0.; 4], 16),
        (vec![0.; 4], 0),
        (vec![0., 1., 0., 0.], 4),
        (vec![1.; 4], 16),
    ] {
        assert_eq!(slot.write(&g.queue, &mut data), expected);
        assert_eq!(slot.buffer(), &first);
    }
    assert_ne!(slot.allocate(&g.device, usage, 8, "test"), &first);
    assert_eq!(slot.write(&g.queue, &mut vec![1.; 4]), 16);
    for name in ["assembly", "field"] {
        let frames = crate::workloads::sequence(name);
        let mut cached = Forward::new(&g.device, g.view.texture(), 1);
        cached.cache_opaque = true;
        let mut prev = None;
        for i in [0, 1, 17, 0] {
            let render = |pass: &mut Forward| {
                let mut e = g.device.create_command_encoder(&Default::default());
                let bytes = pass.record(&g.device, &g.queue, &mut e, &g.view, [W, H], &frames[i]);
                g.queue.submit([e.finish()]);
                (bytes, g.pixels())
            };
            let (bytes, pixels) = render(&mut cached);
            if let Some(old) = prev {
                assert!(pixels != old);
                assert_eq!(
                    bytes,
                    if name == "field" {
                        768 * 4
                    } else {
                        8 * 160 + 4
                    }
                );
            }
            prev = Some(pixels);
            let mut full = Forward::new(&g.device, g.view.texture(), 1);
            assert!(prev.as_ref().unwrap() == &render(&mut full).1);
        }
        assert_eq!((cached.hits, cached.builds), (0, 4));
    }
}

#[test]
#[ignore = "requires a GPU"]
fn forward_pages_rebind_patch_and_retire() {
    let g = futures_lite::future::block_on(Gpu::new());
    check_forward_pages(&g.device, &g.queue, &g.view, [W, H], || g.pixels());
}
