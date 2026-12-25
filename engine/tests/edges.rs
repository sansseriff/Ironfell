//! How close drawn edges come to exact area coverage, which Vello computes.
#![allow(dead_code, unexpected_cfgs)]
type ImageRef = u64;
use glam::UVec2;
#[path = "../../core/render/recording.rs"]
mod display_list;
#[path = "../../core/render/mesh.rs"]
mod mesh;
#[path = "../../core/render/target.rs"]
mod target;
#[path = "../../core/render/pool.rs"]
mod pool;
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
    cut_scene(d, q, list, None, false)
}
/// The same, if `cut` in segments, where nothing is open. What follows command `moving`
/// is in a group of its own.
fn cut_scene(d: &Device, q: &Queue, list: Recorded, moving: Option<usize>, cut: bool) -> mesh::Scene {
    let mut scene = mesh::Scene::default();
    record(&mut scene, d, q, list, moving, cut);
    scene
}
fn record(scene: &mut mesh::Scene, d: &Device, q: &Queue, list: Recorded, moving: Option<usize>, cut: bool) {
    let mut geometry = mesh::Geometry::default();
    let list = Arc::new(list);
    let (mut i, mut items) = (0, 0);
    if moving.is_some() {
        scene.carry([Affine::IDENTITY].into_iter());
    }
    while i < list.cmds().len() {
        if let Some(from) = moving {
            if cut && scene.closed() {
                items += mesh::SEGMENT_ITEMS;
                scene.cut(items, false);
            }
            if i > 0 {
                scene.frame(if i < from { mesh::PAGE } else { mesh::GROUPS });
            }
        }
        use display_list::DrawCmd;
        match &list.cmds()[i] {
            DrawCmd::PopLayer => scene.pop(),
            DrawCmd::PushOpacity { opacity, .. } => scene.begin(mesh::Effect::Opacity(*opacity)),
            DrawCmd::PushBlur { std_dev, .. } => scene.begin(mesh::Effect::Blur(*std_dev as f32)),
            DrawCmd::PushShadow { offset, color, std_dev, .. } => {
                scene.begin(mesh::Effect::Shadow(*std_dev as f32, [offset.x as f32, offset.y as f32], *color))
            }
            _ => {
                i = geometry.run(d, q, scene, &list, i, Affine::IDENTITY);
                continue;
            }
        }
        i += 1;
    }
    scene.pack((d, q, &geometry.pool), Default::default());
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

/// Letters are cut once, in font units, and placed. The text is to look as if
/// it were cut whole, tight or turned, and where a colour lets some through.
#[test]
fn a_text_drawn_from_its_letters_is_the_text_cut_whole() {
    let Some(g) = gpu() else { return };
    iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../public/fonts/Inter.ttf")).unwrap());
    let page = |by_letter: bool, alpha: f32| {
        Recorded::record(|b| {
            b.fill(Affine::IDENTITY, Color::WHITE, Rect::new(0., 0., SIZE[0] as f64, SIZE[1] as f64));
            for (k, (size, spacing)) in [(9., 0.), (12.4, 0.), (17., -9.), (26., 0.), (30., -14.)].into_iter().enumerate() {
                let style = iron_text::TextStyle { size, letter_spacing: spacing, italic: k == 1, ..Default::default() };
                let l = iron_text::engine().layout("AVATAR 15.9 \u{b5}m Type & fjord \u{2212}230.8", &style, &[], None);
                for p in l.paints.iter() {
                    let iron_text::TextPaint::Fill { path, letters, .. } = p else { panic!("only letters") };
                    assert!(letters.as_ref().is_some_and(|l| l.len() > 20));
                    let at = Affine::translate((9.3, 8.6 + k as f64 * 48.)) * Affine::rotate(k as f64 * 0.03);
                    b.fill(at, Color::BLACK.with_alpha(alpha), display_list::Shape::Path(display_list::SharedPath(path.clone(), letters.clone().filter(|_| by_letter))));
                }
            }
        })
    };
    let mut all = vec![];
    for fine in [1, 3] {
        for alpha in [1., 0.5] {
            let (a, b) = (draw(&g, page(true, alpha), fine, false), draw(&g, page(false, alpha), fine, false));
            let off: Vec<_> = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).filter(|d| *d > 0).collect();
            eprintln!("fine {fine}, alpha {alpha}: {} bytes differ, at most {:?}", off.len(), off.iter().max());
            all.push(off.len());
        }
    }
    // Rounding may move an edge across a sample of a pixel.
    assert!(all.iter().all(|n| *n <= 3), "{all:?}");
}

/// Lines are made into triangles along their length. They are to look as their
/// outlines do: as near to the exact picture, also where a colour lets some
/// through.
#[test]
fn a_line_drawn_along_its_length_is_its_outline_filled() {
    let Some(g) = gpu() else { return };
    let line = |points: &[(f64, f64)]| {
        let mut p = BezPath::new();
        points.iter().enumerate().for_each(|(i, q)| if i == 0 { p.move_to(*q) } else { p.line_to(*q) });
        p
    };
    let wave: Vec<_> = (0..240).map(|i| (i as f64 * 1.5, 24. * (i as f64 * 0.07).sin() + 9. * (i as f64 * 0.31).cos())).collect();
    let noise: Vec<_> = (0..120).map(|i| (i as f64 * 3., (i * i * 37 % 41) as f64)).collect();
    let mut ring = line(&(0..9).map(|i| ((i as f64 * 0.7).cos() * 30., (i as f64 * 0.7).sin() * 30.)).collect::<Vec<_>>());
    ring.close_path();
    let style = |w: f64| kurbo::Stroke::new(w);
    let lines = [
        (line(&wave), style(1.6), (12.2, 40.3)),
        (line(&wave), style(5.).with_join(kurbo::Join::Miter), (12.2, 100.3)),
        (line(&noise), style(1.2), (12.2, 140.7)),
        (line(&[(0., 0.), (350., 31.)]), style(1.), (12.2, 190.1)),
        (line(&[(0., 0.), (350., 0.)]), style(1.), (12., 230.5)),
        (line(&[(0., 0.), (350., 17.)]), style(2.).with_caps(kurbo::Cap::Butt).with_dashes(1., [6., 4.]), (12.2, 235.1)),
        (ring, style(4.).with_join(kurbo::Join::Bevel), (330.2, 245.1)),
    ];
    for (k, (path, style, at)) in lines.iter().enumerate() {
        let (at, outline) = (Affine::translate(*at), kurbo::stroke(path.iter(), style, &Default::default(), 0.001));
        let exact = vello(&vec![(at, Ink::Fill(outline.clone()))]);
        for (samples, alpha) in [(1, 1.), (1, 0.5), (3, 1.), (3, 0.5)] {
            let color = Color::BLACK.with_alpha(alpha);
            let along = draw(&g, Recorded::record(|b| b.stroke(at, style.clone(), color, path.clone())), samples, false);
            let filled = draw(&g, Recorded::record(|b| b.fill(at, color, outline.clone())), samples, false);
            let exact: Vec<_> = exact.iter().map(|&a| (a as f32 * alpha).round() as u8).collect();
            let (along, filled) = (apart(&along, &exact), apart(&filled, &exact));
            println!("line {k}, {samples} samples, alpha {alpha}: {along:?} from exact, its outline {filled:?}");
            assert!(along.0 < filled.0 + 0.2 && along.1 <= filled.1 + 2);
        }
    }
}

/// A buffer is written again only when no draw that has yet to be submitted
/// can be reading it.
#[test]
fn a_buffer_given_back_waits_for_what_was_drawn_with_it() {
    let Some(Gpu(d, _)) = gpu() else { return };
    let pool = pool::Pool::default();
    let first = pool.take(&d, 1000);
    let (was, copy) = ((*first).clone(), first.clone());
    drop(first);
    pool.turn();
    assert!(*pool.take(&d, 1000) != was, "a copy is still drawn");
    drop(copy);
    assert!(*pool.take(&d, 1000) != was, "nothing was submitted since");
    pool.turn();
    let small = pool.take(&d, 200);
    assert!(*small != was && small.size() < was.size());
    // Of three that came back, one of them again, and then no longer.
    let again = [(); 3].map(|_| pool.take(&d, 1000));
    assert!(again.iter().any(|b| **b == was));
    drop(again);
    (0..200).for_each(|_| pool.turn());
    assert!((0..9).all(|_| *pool.take(&d, 1000) != was), "long unused");
}

/// A page drawn finely a tile a frame may be made anew before its last tile.
#[test]
fn a_page_made_anew_between_two_tiles_forgets_the_layers_kept_for_them() {
    let Some(g) = gpu() else { return };
    let Gpu(d, q) = &g;
    let all = Rect::new(0., 0., SIZE[0] as f64, SIZE[1] as f64);
    // Its first layer, where it always was, holds `k` shapes fewer.
    let page = |k: usize| {
        Recorded::record(|b| {
            b.fill(Affine::IDENTITY, Color::WHITE, all);
            b.opacity(0.5, all, |b| fill(b, &shapes()[k..].iter().map(|(m, i)| (*m, match i { Ink::Fill(p) => Ink::Fill(p.clone()), Ink::Line(p, w) => Ink::Line(p.clone(), *w) })).collect()));
            b.opacity(0.4, all, |b| b.fill(Affine::translate((90., 9.)), Color::BLACK, Circle::new((60., 60.), 50.)));
        })
    };
    let mut scene = scene(d, q, page(0));
    scene.retain(d, q, Affine::IDENTITY);
    let (mut renderer, view) = (mesh::Renderer::new(d), target(d));
    let mut enc = d.create_command_encoder(&Default::default());
    (renderer.fine, renderer.only) = (3, Some(0));
    assert!(mesh::tiles(d, SIZE, 3) > 1);
    renderer.render(&mut scene, d, q, &mut enc, &view, &Default::default());
    scene.reset();
    record(&mut scene, d, q, page(5), None, false);
    scene.retain(d, q, Affine::IDENTITY);
    renderer.render_parts(&mut scene, d, q, &mut enc, &view, &Default::default(), &[[0, 0, SIZE[0], SIZE[1]]], 3);
    let (got, want) = (read(d, q, enc, &view), draw(&g, page(5), 3, false));
    assert_eq!(got.iter().zip(&want).filter(|(a, b)| a != b).count(), 0);
}

/// Cells far past the view on every side, some faded, blurred or clipped.
/// Native wgpu does not pass a clip's depth on to a bundle, which a page without
/// layers is drawn from (Chrome does), so what is not to be one has a layer far
/// away.
fn wide(layers: bool, whole: bool) -> (Recorded, usize) {
    let all = Rect::new(-2000., -2000., 3000., 3000.);
    let star = shapes().swap_remove(2).1;
    let Ink::Fill(star) = star else { unreachable!() };
    let mut half = 0;
    let list = Recorded::record(|b| {
        b.fill(Affine::IDENTITY, Color::WHITE, Rect::new(0., 0., SIZE[0] as f64, SIZE[1] as f64));
        for i in 0..400 {
            let (x, y) = ((i % 25) as f64 * 53.3 - 420., (i / 25) as f64 * 61.7 - 350.);
            let m = Affine::translate((x, y)) * Affine::scale(0.6);
            let ink = Color::from_rgba8((i * 37 % 255) as u8, (i * 91 % 255) as u8, 90, 255);
            match i % 9 {
                2 if layers => b.opacity(0.5, all, |b| b.fill(m, ink, star.clone())),
                5 if layers => b.blurred(Affine::IDENTITY, 4., |b| b.fill(m, ink, star.clone())),
                7 => b.clipped(m, Circle::new((20., 20.), 18.).to_path(0.1), |b| b.fill(m, ink, star.clone())),
                _ => b.fill(m, ink, star.clone()),
            }
            if whole && i == 399 {
                b.opacity(0.5, all, |b| b.fill(Affine::translate((-1900., 0.)), ink, star.clone()));
            }
            if i == 200 {
                half = b.out.len();
            }
        }
    });
    (list, half)
}

#[test]
fn what_is_out_of_view_is_passed_over_and_changes_nothing() {
    let Some(g) = gpu() else { return };
    let Gpu(d, q) = &g;
    for layers in [false, true] {
        let mut pictures = vec![];
        for cut in [false, true] {
            let (list, half) = wide(layers, !cut);
            let mut scene = cut_scene(d, q, list, Some(half), cut);
            scene.retain(d, q, Affine::IDENTITY);
            let mut renderer = mesh::Renderer::new(d);
            let mut draw = |scene: &mut mesh::Scene, boxes: Option<&[[u32; 4]]>, view: &TextureView| {
                let mut enc = d.create_command_encoder(&Default::default());
                match boxes {
                    Some(b) => renderer.render_parts(scene, d, q, &mut enc, view, &Default::default(), b, 3),
                    None => renderer.render(scene, d, q, &mut enc, view, &Default::default()),
                }
                (read(d, q, enc, view), std::mem::take(&mut renderer.passed))
            };
            let view = target(d);
            for (at, group) in [((0., 0.), (0., 0.)), ((-310., 120.), (0., 0.)), ((300., -250.), (64., -80.))] {
                scene.carry([Affine::translate(group)].into_iter());
                assert!(scene.place(q, Affine::translate(at), false).is_some());
                for boxes in [None, Some(&[[20, 30, 90, 60], [200, 150, 40, 40]][..])] {
                    let (picture, passed) = draw(&mut scene, boxes, &view);
                    assert_eq!(passed > 0, cut, "{passed} passed over");
                    pictures.push(picture);
                }
            }
        }
        let (whole, cut) = pictures.split_at(6);
        for (i, (a, b)) in whole.iter().zip(cut).enumerate() {
            assert_ne!(a, &whole[(i + 2) % 6]);
            let by = |(a, b): (&[u8], &[u8])| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            let off: Vec<_> = a.chunks(4).zip(b.chunks(4)).map(by).enumerate().filter(|v| v.1 > 0).collect();
            let at = |&(i, by): &(usize, u8)| (i % SIZE[0] as usize, i / SIZE[0] as usize, by);
            assert!(off.is_empty(), "layers {layers}, picture {i}: {} pixels, {:?}", off.len(), off.iter().step_by(1 + off.len() / 12).map(at).collect::<Vec<_>>());
        }
    }
}
