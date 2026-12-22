//! How close drawn edges come to exact area coverage, which Vello computes.
#![allow(dead_code, unexpected_cfgs)]
type ImageRef = u64;
use glam::UVec2;
#[path = "../../core/render/recording.rs"]
mod display_list;
#[path = "../../core/render/mesh.rs"]
mod mesh;
#[path = "../../core/render/retained_buffer.rs"]
mod retained_buffer;
use display_list::Recorded;
use kurbo::{Affine, BezPath, Circle, Rect, Shape, Stroke};
use peniko::Color;
use std::sync::Arc;
use wgpu::*;

const SIZE: [u32; 2] = [401, 303];

enum Ink {
    Fill(BezPath),
    Line(BezPath, f64),
}
type Picture = Vec<(Affine, Ink)>;

fn line(a: (f64, f64), b: (f64, f64)) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}
fn thin() -> Picture {
    let fan = |k: usize| {
        let a = k as f64 * 0.1;
        let at = (20. + (k % 8) as f64 * 47.3, 20. + (k / 8) as f64 * 71.7);
        (Affine::IDENTITY, Ink::Line(line(at, (at.0 + 60. * a.cos(), at.1 + 60. * a.sin())), [0.25, 0.5, 1., 1.5][k % 4]))
    };
    (0..24).map(fan).collect()
}
fn shapes() -> Picture {
    let mut out = vec![];
    for k in 0..12 {
        let at = Affine::translate((40.3 + (k % 4) as f64 * 97.1, 45.7 + (k / 4) as f64 * 95.3));
        let turn = Affine::rotate(k as f64 * 0.23 + 0.05);
        let shape = match k % 3 {
            0 => Circle::new((0., 0.), 11. + 2.3 * k as f64).to_path(0.01),
            1 => Rect::new(-31., -20., 33., 21.).to_path(0.01),
            _ => {
                let star = (0..10).map(|i| {
                    let (a, r) = (i as f64 * 0.628, if i % 2 == 0 { 38. } else { 15. });
                    kurbo::Point::new(r * a.cos(), r * a.sin())
                });
                let mut p = BezPath::new();
                star.enumerate().for_each(|(i, q)| if i == 0 { p.move_to(q) } else { p.line_to(q) });
                p.close_path();
                p
            }
        };
        out.push((at * turn, Ink::Fill(shape)));
    }
    out
}
fn words() -> Picture {
    iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../public/fonts/Inter.ttf")).unwrap());
    let row = |(k, size): (usize, f64)| {
        let style = iron_text::TextStyle { size: size as f32, ..Default::default() };
        let l = iron_text::engine().layout("Handgloves, 0.25 px & quick waves", &style, &[], None);
        (Affine::translate((8.3, 12.4 + k as f64 * 40.)), Ink::Fill((*l.outline).clone()))
    };
    [9., 11., 13., 16., 20.].into_iter().enumerate().map(row).collect()
}

/// Vello itself bends curves up to a quarter pixel, which is not its area.
fn fine(p: &BezPath) -> BezPath {
    let mut out = BezPath::new();
    kurbo::flatten(p, 0.002, |el| out.push(el));
    out
}
fn vello(picture: &Picture) -> Vec<u8> {
    use vello_cpu::{Pixmap, RenderContext, Resources};
    let [w, h] = SIZE.map(|n| n as u16);
    let mut c = RenderContext::new(w, h);
    c.set_paint(Color::BLACK);
    for (m, ink) in picture {
        c.set_transform(*m);
        match ink {
            Ink::Fill(p) => c.fill_path(&fine(p)),
            Ink::Line(p, width) => {
                c.fill_path(&fine(&kurbo::stroke(p, &Stroke::new(*width), &Default::default(), 0.002)));
            }
        }
    }
    let mut out = Pixmap::new(w, h);
    c.flush();
    c.render(&mut out, &mut Resources::new());
    out.data().iter().map(|p| p.a).collect()
}

struct Gpu(Device, Queue);
fn gpu() -> Option<Gpu> {
    let made = Instance::default().request_adapter(&Default::default());
    let adapter = pollster::block_on(made).ok()?;
    let (d, q) = pollster::block_on(adapter.request_device(&Default::default())).ok()?;
    Some(Gpu(d, q))
}
fn target(d: &Device) -> TextureView {
    d.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d { width: SIZE[0], height: SIZE[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    })
    .create_view(&Default::default())
}
fn scene(d: &Device, q: &Queue, list: Recorded) -> mesh::Scene {
    let (mut scene, mut geometry) = (mesh::Scene::default(), mesh::Geometry::default());
    let list = Arc::new(list);
    let mut i = 0;
    while i < list.cmds().len() {
        use display_list::DrawCmd;
        match &list.cmds()[i] {
            DrawCmd::PopLayer => scene.pop(),
            DrawCmd::PushOpacity { opacity, .. } => scene.begin(mesh::Effect::Opacity(*opacity)),
            DrawCmd::PushBlur { std_dev, .. } => scene.begin(mesh::Effect::Blur(*std_dev as f32)),
            DrawCmd::PushShadow { offset, color, std_dev, .. } => {
                scene.begin(mesh::Effect::Shadow(*std_dev as f32, [offset.x as f32, offset.y as f32], *color))
            }
            _ => {
                i = geometry.run(d, q, &mut scene, &list, i, Affine::IDENTITY);
                continue;
            }
        }
        i += 1;
    }
    scene.pack(d, Default::default());
    scene
}
/// Every pixel, four bytes each.
fn draw(Gpu(d, q): &Gpu, list: Recorded, fine: u32, kept: bool) -> Vec<u8> {
    let mut scene = scene(d, q, list);
    if kept {
        scene.retain(d, q, Affine::IDENTITY);
    }
    let mut renderer = mesh::Renderer::new(d);
    let view = target(d);
    let mut enc = d.create_command_encoder(&Default::default());
    if kept {
        // The kept list is recorded by a plain frame and replayed finely.
        renderer.render(&mut scene, d, q, &mut enc, &view, &Default::default());
    }
    renderer.fine = fine;
    if kept {
        // As a panel does, a tile a frame.
        for i in 0..mesh::tiles(d, SIZE, fine) {
            renderer.only = Some(i);
            let before = std::mem::replace(&mut enc, d.create_command_encoder(&Default::default()));
            q.submit([before.finish()]);
            renderer.render(&mut scene, d, q, &mut enc, &view, &Default::default());
        }
    } else {
        renderer.render(&mut scene, d, q, &mut enc, &view, &Default::default());
    }
    read(d, q, enc, &view)
}
fn read(d: &Device, q: &Queue, mut enc: CommandEncoder, view: &TextureView) -> Vec<u8> {
    let stride = (SIZE[0] * 4).next_multiple_of(256);
    let back = d.create_buffer(&BufferDescriptor {
        label: None,
        size: (stride * SIZE[1]) as u64,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(
        view.texture().as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &back,
            layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
        },
        view.texture().size(),
    );
    q.submit([enc.finish()]);
    back.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    d.poll(PollType::wait_indefinitely()).unwrap();
    let data = back.slice(..).get_mapped_range().unwrap();
    data.chunks(stride as usize).flat_map(|row| row[..SIZE[0] as usize * 4].to_vec()).collect()
}
fn fill(b: &mut display_list::DisplayListBuilder<'_>, picture: &Picture) {
    for (m, ink) in picture {
        match ink {
            Ink::Fill(p) => b.fill(*m, Color::BLACK, p.clone()),
            Ink::Line(p, w) => b.stroke(*m, Stroke::new(*w), Color::BLACK, p.clone()),
        }
    }
}
fn list(picture: &Picture) -> Recorded {
    Recorded::record(|b| fill(b, picture))
}
/// Root mean square and worst difference, over pixels an edge crosses.
fn apart(ours: &[u8], exact: &[u8]) -> (f64, u8) {
    let edges = ours.chunks(4).zip(exact).filter(|(a, b)| (a[3], **b) != (0, 0) && (a[3], **b) != (255, 255));
    let d: Vec<_> = edges.map(|(a, &b)| a[3].abs_diff(b)).collect();
    let sum: f64 = d.iter().map(|&n| (n as f64).powi(2)).sum();
    ((sum / d.len() as f64).sqrt(), d.into_iter().max().unwrap())
}

/// A picture in a half see-through layer, over nothing.
fn faded(picture: &Picture) -> Recorded {
    let all = Rect::new(0., 0., SIZE[0] as f64, SIZE[1] as f64);
    Recorded::record(|b| b.opacity(0.5, all, |b| fill(b, picture)))
}

#[test]
fn finer_drawing_approaches_exact_area() {
    let Some(g) = gpu() else { return };
    // How far 4 and 36 samples may be from Vello, of 255.
    for (name, picture, plain, finer) in [
        ("thin lines", thin(), 32., 7.),
        ("shapes", shapes(), 27., 7.),
        ("text", words(), 28., 8.),
    ] {
        let exact = vello(&picture);
        let (once, worst) = apart(&draw(&g, list(&picture), 1, false), &exact);
        println!("{name}: 4 samples {once:.1}, worst {worst}");
        let fine = draw(&g, list(&picture), 3, false);
        let (thrice, worst) = apart(&fine, &exact);
        println!("{name}: 36 samples {thrice:.1}, worst {worst}");
        assert!(once < plain && thrice < finer);
        // A kept list, and one drawn a tile at a time, are the same picture.
        assert!(draw(&g, list(&picture), 3, true) == fine, "{name}: kept");
        // Layers are drawn as finely as the page.
        let half: Vec<_> = exact.iter().map(|&a| (a as f64 / 2.).round() as u8).collect();
        let layer = draw(&g, faded(&picture), 3, false);
        assert!(apart(&layer, &half).0 < finer, "{name}: in a layer");
        assert!(draw(&g, faded(&picture), 3, true) == layer, "{name}: a kept layer");
    }
}

#[test]
fn what_is_aligned_to_pixels_is_untouched() {
    let Some(g) = gpu() else { return };
    let boxes = || {
        Recorded::record(|b| {
            for k in 0..20 {
                let r = Rect::from_origin_size((3. + 17. * k as f64, 5. + 13. * k as f64), (1. + k as f64, 9.));
                b.fill(Affine::IDENTITY, Color::from_rgba8(200, 13, 77, 255), r);
            }
        })
    };
    let once = draw(&g, boxes(), 1, false);
    assert!((2..=4).all(|n| draw(&g, boxes(), n, false) == once));
}

/// Shapes under every effect, all `by` to the right but the still ones.
fn busy(by: f64) -> Recorded {
    let all = Rect::new(0., 0., SIZE[0] as f64, SIZE[1] as f64);
    let star = shapes().swap_remove(2).1;
    let Ink::Fill(star) = star else { unreachable!() };
    let red = Color::from_rgba8(210, 30, 60, 255);
    Recorded::record(|b| {
        b.fill(Affine::IDENTITY, Color::WHITE, all);
        fill(b, &shapes());
        let at = |x: f64, y: f64| Affine::translate((x + by, y)) * Affine::scale(0.5);
        b.opacity(0.4, all, |b| {
            b.fill(at(60., 60.), red, star.clone());
            b.fill(at(75., 66.), Color::BLACK, star.clone());
        });
        b.blurred(Affine::IDENTITY, 3., |b| b.fill(at(70., 100.), red, star.clone()));
        b.shadowed(Affine::IDENTITY, Color::BLACK, (4., 7.).into(), 2.5, all, |b| b.fill(at(60., 140.), red, star.clone()));
        b.clipped(Affine::IDENTITY, Circle::new((75., 180.), 18.).to_path(0.1), |b| b.fill(at(70., 180.), red, star.clone()));
        fill(b, &thin());
    })
}

#[test]
fn a_box_drawn_again_is_what_drawing_it_all_gives() {
    let Some(g) = gpu() else { return };
    let Gpu(d, q) = &g;
    // What moved from 0 to 9, and as far as the effects carry it. Not on any
    // tile's or layer's edge.
    let boxes = [[23, 29, 91, 176]];
    for fine in [1, 2, 3] {
        let (mut was, mut now) = (scene(d, q, busy(0.)), scene(d, q, busy(9.3)));
        let view = target(d);
        let mut renderer = mesh::Renderer::new(d);
        renderer.fine = fine;
        let mut enc = d.create_command_encoder(&Default::default());
        renderer.render(&mut was, d, q, &mut enc, &view, &Default::default());
        q.submit([enc.finish()]);
        let whole = draw(&g, busy(9.3), fine, false);
        assert!(draw(&g, busy(0.), fine, false) != whole);
        for kept in [false, true] {
            if kept {
                now.retain(d, q, Affine::IDENTITY);
            }
            let mut enc = d.create_command_encoder(&Default::default());
            renderer.render_parts(&mut now, d, q, &mut enc, &view, &Default::default(), &boxes, fine);
            let got = read(d, q, enc, &view);
            let off = got.chunks(4).zip(whole.chunks(4)).enumerate().filter(|(_, (a, b))| a != b);
            let off: Vec<_> = off.map(|(i, (a, b))| (i % SIZE[0] as usize, i / SIZE[0] as usize, a.to_vec(), b.to_vec())).collect();
            assert!(off.is_empty(), "{fine}: {} pixels, {:?}", off.len(), &off[..off.len().min(6)]);
        }
    }
}
