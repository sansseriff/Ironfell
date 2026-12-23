//! Binary input is deliberately avoided. Every engine consumes the same
//! resolved, ordered JSON paths. Parsing and readbacks are outside timing.
mod field {
    pub const W: u32 = 512;
    pub const H: u32 = 384;
}
#[allow(dead_code)]
mod gpu;
use field::*;
use gpu::Gpu;
use iron_engine::qualification::{Recorded, Replay};
use kurbo::{Affine, BezPath, Cap, Join, Stroke};
use peniko::{Color, Fill};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc, time::Instant};
use vello_gpu as v;

#[derive(PartialEq)]
struct Shape {
    path: BezPath,
    clip: Option<BezPath>,
    color: Color,
    rule: Fill,
    stroke: Option<Stroke>,
}
type Frame = Vec<(Affine, Shape)>;
fn path(v: &Value) -> BezPath {
    let mut p = BezPath::new();
    for op in v.as_array().unwrap() {
        let pt = |i: usize| (op[i].as_f64().unwrap(), op[i + 1].as_f64().unwrap());
        match op[0].as_str().unwrap() {
            "M" => p.move_to(pt(1)),
            "L" => p.line_to(pt(1)),
            "C" => p.curve_to(pt(1), pt(3), pt(5)),
            "Z" => p.close_path(),
            _ => panic!("unknown verb"),
        }
    }
    p
}
fn frame(v: &Value) -> Frame {
    v.as_array()
        .unwrap()
        .iter()
        .map(|o| {
            let [r, g, b, a] = serde_json::from_value::<[u8; 4]>(o["color"].clone()).unwrap();
            (
                Affine::new(serde_json::from_value(o["matrix"].clone()).unwrap()),
                Shape {
                    path: path(&o["path"]),
                    clip: o.get("clip").map(path),
                    color: Color::from_rgba8(r, g, b, a),
                    rule: if o["even"] == true {
                        Fill::EvenOdd
                    } else {
                        Fill::NonZero
                    },
                    stroke: o["width"]
                        .as_f64()
                        .map(|w| Stroke::new(w).with_caps(Cap::Round).with_join(Join::Round)),
                },
            )
        })
        .collect()
}

type Draw<'a> = Box<dyn FnMut(&'a Frame) + 'a>;
fn backend<'a>(name: &str, g: &'a Gpu) -> Draw<'a> {
    let (d, q) = (&g.device, &g.queue);
    match name {
        "iron" | "fresh" => {
            let fresh = name == "fresh";
            let mut renderer = Replay::new(d);
            let mut lists = Vec::<Arc<Recorded>>::new();
            let mut last: Option<&Frame> = None;
            Box::new(move |items| {
                if fresh {
                    renderer = Replay::new(d);
                    lists.clear();
                    last = None;
                }
                lists.truncate(items.len());
                for (i, (_, s)) in items.iter().enumerate() {
                    if last
                        .and_then(|prev| prev.get(i))
                        .is_some_and(|(_, old)| old == s)
                    {
                        continue;
                    }
                    let list = Arc::new(Recorded::record(|b| {
                        let paint = |b: &mut iron_engine::qualification::DisplayListBuilder<'_>| {
                            if let Some(st) = &s.stroke {
                                b.stroke(Affine::IDENTITY, st.clone(), s.color, s.path.clone());
                            } else {
                                b.fill_with_rule(Affine::IDENTITY, s.color, s.rule, s.path.clone());
                            }
                        };
                        if let Some(c) = &s.clip {
                            b.clipped(Affine::IDENTITY, c.clone(), paint);
                        } else {
                            paint(b);
                        }
                    }));
                    if i == lists.len() {
                        lists.push(list);
                    } else {
                        lists[i] = list;
                    }
                }
                last = Some(items);
                renderer.draw(
                    d,
                    q,
                    &g.view,
                    items.iter().zip(&lists).map(|((m, _), list)| (*m, list)),
                );
            })
        }
        "gpu" => {
            let (mut renderer, mut resources) = v::Renderer::new(
                d,
                &v::RenderTargetConfig {
                    width: W as u16,
                    height: H as u16,
                    format: gpu::FORMAT,
                },
            );
            let mut scene = v::Scene::new(W as u16, H as u16);
            let mut last = None;
            Box::new(move |items| {
                if last != Some(items) {
                    scene.reset();
                    for (m, s) in items {
                        scene.set_transform(*m);
                        scene.set_fill_rule(Fill::NonZero);
                        if let Some(c) = &s.clip {
                            scene.push_clip_path(c);
                        }
                        scene.set_fill_rule(s.rule);
                        scene.set_paint(s.color);
                        if let Some(st) = &s.stroke {
                            scene.set_stroke(st.clone());
                            scene.stroke_path(&s.path);
                        } else {
                            scene.fill_path(&s.path);
                        }
                        if s.clip.is_some() {
                            scene.pop_clip();
                        }
                    }
                    last = Some(items);
                }
                let mut e = d.create_command_encoder(&Default::default());
                renderer
                    .render(
                        &scene,
                        &mut resources,
                        d,
                        q,
                        &mut e,
                        &v::RenderSize {
                            width: W as u16,
                            height: H as u16,
                        },
                        &g.view,
                        None,
                        &v::TextureBindings::new(),
                        v::TargetInit::Clear(v::ClearSettings::default()),
                    )
                    .unwrap();
                q.submit([e.finish()]);
            })
        }
        "classic" => {
            let mut renderer = vello::Renderer::new(
                d,
                vello::RendererOptions {
                    antialiasing_support: vello::AaSupport::area_only(),
                    ..Default::default()
                },
            )
            .unwrap();
            let mut scene = vello::Scene::new();
            let mut last = None;
            Box::new(move |items| {
                if last != Some(items) {
                    scene.reset();
                    for (m, s) in items {
                        if let Some(c) = &s.clip {
                            scene.push_clip_layer(Fill::NonZero, *m, c);
                        }
                        if let Some(st) = &s.stroke {
                            scene.stroke(st, *m, s.color, None, &s.path);
                        } else {
                            scene.fill(s.rule, *m, s.color, None, &s.path);
                        }
                        if s.clip.is_some() {
                            scene.pop_layer();
                        }
                    }
                    last = Some(items);
                }
                renderer
                    .render_to_texture(
                        d,
                        q,
                        &scene,
                        &g.view,
                        &vello::RenderParams {
                            width: W,
                            height: H,
                            base_color: Color::TRANSPARENT,
                            antialiasing_method: vello::AaConfig::Area,
                        },
                    )
                    .unwrap();
            })
        }
        _ => panic!("unknown backend {name}"),
    }
}
fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap());
    let name = args.next().unwrap();
    let samples: usize = args.next().unwrap().parse().unwrap();
    let scenes: Value =
        serde_json::from_slice(&std::fs::read(out.join("scenes.json")).unwrap()).unwrap();
    let g = futures_lite::future::block_on(Gpu::with_usage(wgpu::TextureUsages::STORAGE_BINDING));
    let mut report = json!({"adapter":format!("{:?}",g.info),"backend":name,"cases":{}});
    for (case, frames) in scenes.as_object().unwrap() {
        let frames: Vec<_> = frames.as_array().unwrap().iter().map(frame).collect();
        let start = Instant::now();
        let mut render = backend(&name, &g);
        let setup = start.elapsed().as_secs_f64() * 1000.;
        let mut host = vec![];
        let mut drained = vec![];
        let mut first = 0.;
        // Untimed readback synchronizes every correctness frame. Run another
        // whole number of cycles before measuring to warm pipeline caches.
        let warmup = if samples == 0 {
            0
        } else {
            12usize.div_ceil(frames.len()) * frames.len()
        };
        for (i, items) in frames
            .iter()
            .cycle()
            .take(frames.len() + warmup + samples)
            .enumerate()
        {
            let t = Instant::now();
            render(items);
            let submit = t.elapsed().as_secs_f64() * 1000.;
            g.wait(None);
            let done = t.elapsed().as_secs_f64() * 1000.;
            if i == 0 {
                first = done;
            }
            if i < frames.len() {
                std::fs::write(out.join(format!("{name}-{case}-{i}.rgba")), g.pixels()).unwrap();
            } else if i >= frames.len() + warmup {
                host.push(submit);
                drained.push(done);
            }
        }
        report["cases"][case] =
            json!({"setup_ms":setup,"first_ms":first,"submit_ms":host,"drained_ms":drained});
    }
    println!("{report}");
}

#[test]
#[ignore = "requires a GPU"]
fn shared_ramps_and_bounded_group_opacity() {
    use kurbo::Rect;
    use peniko::Gradient;
    let g = futures_lite::future::block_on(Gpu::new());
    let mut replay = Replay::new(&g.device);
    let red = Color::from_rgba8(255, 0, 0, 255);
    let blue = Color::from_rgba8(0, 0, 255, 255);
    let r = Rect::new(0., 0., 100., 20.);
    let list = Arc::new(Recorded::record(|b| {
        b.opacity(0.5, r, |b| {
            b.fill(Affine::IDENTITY, red, r);
            b.fill(Affine::IDENTITY, blue, Rect::new(50., 0., 100., 20.));
        });
        for y in [30., 60.] {
            b.fill(
                Affine::translate((0., y)),
                Gradient::new_linear((0., 0.), (100., 0.)).with_stops([red, blue]),
                r,
            );
        }
        b.fill(
            Affine::translate((0., 90.)),
            Gradient::new_linear((0., 0.), (100., 0.)).with_stops([red, blue, red]),
            r,
        );
    }));
    for x in [40, 76, 40] {
        replay.draw(
            &g.device,
            &g.queue,
            &g.view,
            [(Affine::translate((x as f64, 25.)), &list)].into_iter(),
        );
        assert_eq!(replay.gradient_widths(), [2, 1024]);
        let pixels = g.pixels();
        let check = |dx: u32, y: u32, expected: [u8; 4]| {
            let i = (((25 + y) * W + x + dx) * 4) as usize;
            let actual = &pixels[i..i + 4];
            assert!(
                actual
                    .iter()
                    .zip(expected)
                    .all(|(&a, b)| a.abs_diff(b) <= 2),
                "{dx},{y}: {actual:?}"
            );
        };
        check(20, 10, [128, 0, 0, 128]);
        check(75, 10, [0, 0, 128, 128]);
        check(100, 10, [0; 4]);
        for y in [40, 70] {
            check(49, y, [129, 0, 126, 255]);
        }
        check(49, 100, [3, 0, 252, 255]);
    }
    drop(list);
    replay.draw(&g.device, &g.queue, &g.view, std::iter::empty());
    assert!(replay.gradient_widths().is_empty());
}
