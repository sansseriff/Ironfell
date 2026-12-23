use crate::{Gpu, H, W, forward::*};
use std::rc::Rc;

#[test]
#[ignore = "requires a GPU"]
fn forward_matte_in_page_space() {
    // Linear target. The same face, view and key should agree far from the origin.
    let g = futures_lite::future::block_on(Gpu::new());
    let mut pass = Forward::new(&g.device, g.view.texture(), 1);
    let mut camera = CameraData::default();
    let mut object = [0.; 28];
    for i in [0, 5, 10, 15] {
        camera[i] = 1.;
        object[i] = 1.;
    }
    camera[18] = 5.;
    object[20..].copy_from_slice(&[1., 1., 1., 1., 0.6, 0., 0., 0.5]);
    let geometry = Rc::new(Geometry {
        vertices: [(-0.5, -0.5), (0.5, -0.5), (0., 0.5)]
            .map(|(x, y)| [x, y, 0., -0.36, 0.8, 0.48, 1., 1., 1., 1.])
            .to_vec(),
        indices: vec![0, 1, 2],
        lines: false,
    });
    let mut frame = Frame {
        camera,
        clear: wgpu::Color::BLACK,
        draws: vec![Draw { geometry, object, double_sided: false, picture: None }],
    };
    let mut sample = |f: &Frame| {
        let mut e = g.device.create_command_encoder(&Default::default());
        pass.record(&g.device, &g.queue, &mut e, &g.view, [W, H], f);
        g.queue.submit([e.finish()]);
        let i = ((H / 2 * W + W / 2) * 4) as usize;
        g.pixels()[i..i + 3].to_vec()
    };
    let white = sample(&frame);
    assert!(white.iter().all(|c| (248..255).contains(c)), "{white:?}");
    frame.draws[0].object[20..23].copy_from_slice(&[1., 0.5, 0.25]);
    let tint = sample(&frame);
    assert!(tint[0] == white[0] && tint[0] > tint[1] && tint[1] > tint[2]);
    frame.camera[12] = -256.;
    frame.camera[16] = 256.;
    frame.draws[0].object[12] = 256.;
    assert_eq!(sample(&frame), tint);
    frame.draws[0].object[26] = 1.;
    assert_eq!(sample(&frame), [255, 128, 64]);
    println!("iron_engine linear RGB: white {white:?}, tint {tint:?}");
}

#[test]
#[ignore = "requires a GPU"]
fn forward_reuses_geometry_and_respects_depth() {
    let g = futures_lite::future::block_on(Gpu::new());
    let mut camera = CameraData::default();
    let mut object = [0.; 28];
    for i in [0, 5, 10, 15] {
        camera[i] = 1.;
        object[i] = 1.;
    }
    object[23] = 1.;
    object[26] = 1.; // unlit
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
        instance[20 + channel] = 1.;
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
        assert_eq!(bytes, 80 + 480 + 2 * 96 + 3 * 40 + 3 * 4);
        assert_eq!(color, [255, 0, 0]);
        let (bytes, _, again) = run(&frame);
        assert_eq!(bytes, 0);
        assert!(pixels == again);
        frame.draws[0].object[12] = 1.;
        let (bytes, color, _) = run(&frame);
        assert_eq!(bytes, 48);
        assert_eq!(color, [0, 255, 0]);
        frame.draws[1].object[21] = 0.;
        frame.draws[1].object[22] = 1.;
        let (bytes, color, _) = run(&frame);
        assert_eq!(bytes, 48);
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
        camera: Default::default(),
        clear: wgpu::Color::BLACK,
        draws: (0..6)
            .map(|_| Draw {
                geometry: geo.clone(),
                object: [1.; 28],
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
    assert_eq!(update(&[]).0, 2);
    assert_eq!(update(&[]), (0, 0));
    assert_eq!(update(&[0, 1, 3, 5]), (3, 192));
    assert_eq!(update(&[1, 2, 3, 4, 5]), (1, 240));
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
        let mut object = [0.; 28];
        for i in [0, 5, 10, 15] {
            object[i] = 1.;
        }
        object[14] = z;
        object[20 + channel] = 1.;
        object[23] = alpha;
        object[26] = 1.;
        Draw {
            geometry: geo.clone(),
            object,
            double_sided: false,
            picture: None,
        }
    };
    for samples in [1, 4] {
        let mut camera = CameraData::default();
        for i in [0, 5, 10, 15] {
            camera[i] = 1.;
        }
        let mut frame = Frame {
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
        frame.draws[1].object[23] = 1.;
        check(&frame, [W / 2, H], false);
        frame.draws.swap(0, 1);
        frame.draws[0].object[23] = 0.5;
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
                        768 * 48
                    } else {
                        8 * 48 + 4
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

#[test]
#[ignore = "requires a GPU"]
fn forward_grazing_plate_and_orbit() {
    let g = futures_lite::future::block_on(Gpu::new());
    let mut pass = CameraPass::new(&g.device, g.view.texture(), 1);
    let mut buffers = Buffers::default();
    // A zero-thickness upright sheet occupies x=-.5, z>=0. At a 1:6
    // grazing slope its shadow ends at x=.4, with a side edge at z=0.
    let y = 1. / 37f32.sqrt();
    let x = -6. * y;
    buffers.lights.clip = [
        [0., y, -x/2., 0.], [0., -x, -y/2., 0.], [1., 0., 0., 0.], [0., 0., 0.5, 1.],
    ];
    buffers.lights.count = 1.;
    buffers.lights.caster = 1.;
    buffers.lights.sources[0].axis_cone = [x,y,0.,-1.];
    buffers.lights.sources[0].color_power = [1., 1., 1., 2.];
    let plate = |p: [[f32;3];4]| {
        let geometry = Rc::new(Geometry {
            vertices: p.map(|[x,y,z]| [x,y,z,0.,1.,0.,1.,1.,1.,1.]).to_vec(),
            indices: vec![0,1,2,2,3,0], lines:false,
        });
        let mut object = [0.;28];
        for i in [0,5,10,15,19,20,21,22,23,24] { object[i] = 1.; }
        Draw { geometry, object, double_sided: true, picture: None }
    };
    let mut frame = Frame { camera: [0.;20], clear: wgpu::Color::BLACK, draws: vec![
        plate([[-0.9,0.,-0.9],[-0.9,0.,0.9],[0.9,0.,0.9],[0.9,0.,-0.9]]),
        plate([[-0.5,0.,0.],[-0.5,0.15,0.],[-0.5,0.15,0.6],[-0.5,0.,0.6]]),
    ]};
    // A non-casting annotation still receives the sheet's shadow.
    frame.draws[0].object[27] = -0.0001;
    buffers.order = vec![0,1];
    buffers.dirty = buffers.order.clone();
    let mut samples = vec![];
    // Orbit the eye around the point on the shadow edge. Keep it on
    // the exact same pixel centre. No specular on this diffuse plate.
    for i in 0..60 {
        let (s,c) = (i as f32 * std::f32::consts::TAU / 60.).sin_cos();
        frame.camera = [c,-s,0.,0., 0.,0.5,0.25,0., -s,-c,0.,0.,
            1./W as f32,-1./H as f32,0.5,1., s,2.,c,1.];
        let mut enc = g.device.create_command_encoder(&Default::default());
        pass.record(&g.device, &g.queue, &mut enc, &g.view, [W,H], &frame, &mut buffers);
        g.queue.submit([enc.finish()]);
        assert_eq!(pass.upload.shadow_passes, usize::from(i==0));
        let data = g.pixels();
        let red = |col, row| data[((row*W + col)*4) as usize];
        samples.push(red(W/2,H/2));
        if i == 0 {
            let row = H*5/8;
            let shadow = red(W/2,row);
            let lit = red(W/2,H/4);
            println!("iron_engine Metal grazing: shadow {shadow}, lit {lit}, edge {}", samples[0]);
            assert!(shadow+40 < lit && shadow < samples[0] && samples[0] < lit);
            // The softened contact runs across two projected map texels.
            // It must darken immediately, without a bright gap or stripes.
            let ramp: Vec<_> = (W/4..W/4+11).map(|x| red(x,row)).collect();
            assert!(ramp[1] < lit && ramp.windows(2).all(|pair| pair[0] >= pair[1]), "{ramp:?}");
            for col in W/10..9*W/10 {
                assert!(lit.abs_diff(red(col,H/4)) <= 1, "band at {col}");
                if (W/4+10..W*69/100).contains(&col) {
                    assert!(shadow.abs_diff(red(col,row)) <= 1, "gap at {col}");
                }
            }
        }
    }
    println!("iron_engine Metal 60-frame orbit range {:?}..{:?}",samples.iter().min(),samples.iter().max());
    assert!(samples.iter().all(|c| c.abs_diff(samples[0]) <= 1));

    // A new geometry record with only the colour stream changed
    // must keep the caster and the same shadow.
    let old = &frame.draws[1].geometry;
    let mut vertices = old.vertices.clone();
    for v in &mut vertices { v[6] = 0.; }
    frame.draws[1].geometry = Rc::new(Geometry { vertices, indices: old.indices.clone(), lines: false });
    buffers.dirty.push(1);
    let render = |buf: &mut Buffers, camera: &mut CameraPass| {
        let mut enc = g.device.create_command_encoder(&Default::default());
        camera.record(&g.device, &g.queue, &mut enc, &g.view, [W,H], &frame, buf);
        g.queue.submit([enc.finish()]);
        g.pixels()
    };
    let retained = render(&mut buffers, &mut pass);
    assert_eq!(pass.upload.shadow_passes, 0);
    assert_eq!(pass.upload.geometry_bytes, 4 * 16);
    let mut fresh = Buffers::default();
    fresh.lights = buffers.lights;
    fresh.order = vec![0,1];
    fresh.dirty = fresh.order.clone();
    assert!(retained == render(&mut fresh, &mut pass));
    assert_eq!(pass.upload.shadow_passes, 1);
}
