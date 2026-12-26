//! Exercise the editor and final compositor without a browser or an NSWindow.
use super::*;
use iron_document::{Actor, TransactionInput};

fn document() -> String {
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(
        &doc,
        r##"<edit>
        <composition id="$page" name="page" dims="2d">
            <rect id="$box" x="30" y="40" w="64" h="60" color="#ff2200"/>
        </composition>
    </edit>"##,
        None,
    )
    .unwrap_or_else(|e| panic!("{}", e.message()));
    doc.apply(TransactionInput {
        label: "fixture".into(),
        actor: Actor::Human,
        ts: 0,
        idempotency_key: None,
        exact: plan.exact,
        ops: plan.ops,
    })
    .unwrap();
    doc.save()
}

fn open(d: &Device, q: &Queue, scale: u32, snapshot: &str) -> Editor {
    let host = Host { emit: Rc::new(|e| assert_ne!(e["ty"], "commandFailed", "{e}")), live: Rc::new(Vec::new) };
    let size = [256 * scale, 160 * scale];
    let format = TextureFormat::Bgra8Unorm;
    let output = Output::Offscreen(texture(d, size, format));
    let mut editor = Editor::new(host.clone(), size, scale as f64);
    editor.gpu = Some(Panels::with_output(
        host,
        d.clone(),
        q.clone(),
        output,
        format,
    ));
    editor.dispatch("load", &[json!(snapshot)]).unwrap();
    editor.message(Request::SetPanelViewport {
        id: "main".into(),
        kind: "composition".into(),
        composition: "page".into(),
        x: 0.,
        y: 0.,
        w: size[0] as f32,
        h: size[1] as f32,
    });
    editor.tick();
    editor
}

fn pixels(editor: &mut Editor) -> Vec<u8> {
    editor.motion(240., 140.);
    editor
        .dispatch("select", &[json!("[]"), json!("replace")])
        .unwrap();
    // Sharpening is scheduled by elapsed time, even in a headless host.
    for _ in 0..120 {
        editor.tick();
        if !editor.restless() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    assert!(!editor.restless());
    let gpu = editor.gpu.as_ref().unwrap();
    let Output::Offscreen(image) = &gpu.output else {
        unreachable!()
    };
    let stride = image.width() * 4;
    let back = gpu.d.create_buffer(&BufferDescriptor {
        label: None,
        size: (stride * image.height()) as u64,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu.d.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        image.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &back,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        image.size(),
    );
    gpu.q.submit([enc.finish()]);
    back.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    gpu.d.poll(PollType::wait_indefinitely()).unwrap();
    back.slice(..).get_mapped_range().unwrap().to_vec()
}

#[test]
fn metal_drag_and_undo_match_fresh_editor() {
    let adapter =
        pollster::block_on(Instance::default().request_adapter(&Default::default())).unwrap();
    assert_eq!(adapter.get_info().backend, Backend::Metal);
    let (d, q) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    for scale in [1, 2] {
        let mut editor = open(&d, &q, scale, &document());
        let before = pixels(&mut editor);
        let red = |bytes: &[u8], x: u32| {
            let i = ((70 * scale * 256 * scale + x * scale) * 4) as usize;
            bytes[i + 2] > 240 && bytes[i + 1] < 60 && bytes[i] < 20
        };
        assert!(red(&before, 60) && !red(&before, 160));
        editor.message(Request::LeftBtDown {
            x: Some(60.),
            y: Some(70.),
        });
        editor.message(Request::Mousemove { x: 160., y: 70. });
        editor.tick();
        editor.message(Request::LeftBtUp);
        let moved = pixels(&mut editor);
        assert!(!red(&moved, 60) && red(&moved, 160));
        let saved = editor.dispatch("save", &[]).unwrap();
        assert!(
            moved == pixels(&mut open(&d, &q, scale, &saved)),
            "drag at {scale}x"
        );
        let reply = editor.message(Request::DocumentCall {
            request_id: 1,
            r#fn: "undo".into(),
            args: vec![],
        });
        assert_eq!(reply["ok"], true);
        assert!(pixels(&mut editor) == before, "undo at {scale}x");
        let stats = editor.dispatch("frame_stats", &[]).unwrap();
        eprintln!("iron_engine Metal {scale}x {stats}");
    }
}

/// New pixels go into the image that is there, whatever its size becomes, and
/// the rest of the page is not read again.
#[test]
fn metal_an_image_with_new_pixels_matches_a_fresh_editor() {
    use iron_document::{Op, Slot, Value};
    let adapter =
        pollster::block_on(Instance::default().request_adapter(&Default::default())).unwrap();
    let (d, q) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(
        &doc,
        r##"<edit><composition id="$page" name="page" dims="2d">
            <rect x="10" y="10" w="90" h="90" color="#2266ff"/>
            <raster id="$image" x="40" y="30" w="120" h="80" raster.cols="4" raster.rows="3" raster.lo="0" raster.hi="1"/>
            <rect x="130" y="80" w="60" h="50" color="#ff8800"/>
        </composition></edit>"##,
        None,
    )
    .unwrap_or_else(|e| panic!("{}", e.message()));
    let image = plan.aliases["$image"];
    let write = |ops| TransactionInput {
        label: "test".into(),
        actor: Actor::Human,
        ts: 0,
        idempotency_key: None,
        exact: false,
        ops,
    };
    doc.apply(write(plan.ops)).unwrap();
    let mut editor = open(&d, &q, 1, &doc.save());
    pixels(&mut editor);
    let mut last = vec![];
    // More rows, fewer, none, and some again.
    for (step, rows) in [3, 3, 5, 2, 0, 3].into_iter().enumerate() {
        let cells = (0..4 * rows).map(|i| Value::Number(((i * 7 + step * 3) % 11) as f64 / 10.)).collect();
        let set = |path: &str, value| Op::Set { id: image, path: path.parse().unwrap(), slot: Slot::Const(value) };
        let stats = |e: &mut Editor| e.dispatch("frame_stats", &[]).unwrap();
        let count = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap()["work"]["projections"].as_u64().unwrap();
        let before = count(&stats(&mut editor));
        let ops = vec![set("raster.values", Value::List(cells)), set("raster.rows", Value::Number(rows as f64))];
        editor.doc.apply(write(ops)).unwrap();
        let now = pixels(&mut editor);
        assert_eq!(count(&stats(&mut editor)), before, "step {step}: the page was read again");
        assert!(now != last, "step {step}: nothing changed");
        let saved = editor.dispatch("save", &[]).unwrap();
        assert!(now == pixels(&mut open(&d, &q, 1, &saved)), "step {step}, {rows} rows");
        last = now;
    }
}

/// A list whose items come, go, move and change in one edit is drawn as if
/// the page were opened with it.
#[test]
fn metal_a_list_that_changes_anyhow_matches_a_fresh_editor() {
    iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../public/fonts/Inter.ttf")).unwrap());
    let adapter = pollster::block_on(Instance::default().request_adapter(&Default::default())).unwrap();
    let (d, q) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut s = 11u64;
    let mut random = move |n: usize| {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) as usize % n
    };
    let list = |held: &[(usize, usize, usize, usize)]| {
        let one = |h: &(usize, usize, usize, usize)| format!("record(id: {}, x: {}, y: {}, w: {})", h.0, h.1, h.2, h.3);
        format!("{{= list({})}}", held.iter().map(one).collect::<Vec<_>>().join(", "))
    };
    let mut next = 0;
    let mut item = |random: &mut dyn FnMut(usize) -> usize| {
        next += 1;
        (next, random(240), random(140), 4 + random(20))
    };
    let mut held: Vec<_> = (0..400).map(|_| item(&mut random)).collect();
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(&doc, &format!(r##"<edit><composition id="$page" name="page" dims="2d">
        <rect name="paper" x="-60" y="-60" w="400" h="300" color="#ffffff"/>
        <let id="$l" name="items" value="{}"/>
        <group id="$g" name="scene" repeat.each="{{= $l.let.value}}">
            <rect name="r" x="{{= $g.repeat.item.x}}" y="{{= $g.repeat.item.y}}" w="{{= $g.repeat.item.w}}" h="6" color="{{= $g.repeat.item.id % 2 == 0 ? '#cc3311' : '#1155cc'}}"/>
            <ellipse name="e" x="{{= $g.repeat.item.x}}" y="{{= $g.repeat.item.y}}" w="5" h="5" color="#118833"/>
            <text name="t" x="{{= $g.repeat.item.x}}" y="{{= $g.repeat.item.y + 6}}" content="{{= $g.repeat.item.w * 37}}" font.size="7" color="#222222"/>
        </group></composition></edit>"##, list(&held)), None).unwrap_or_else(|e| panic!("{}", e.message()));
    let id = plan.aliases["$l"];
    doc.apply(TransactionInput { label: "fixture".into(), actor: Actor::Human, ts: 0, idempotency_key: None, exact: plan.exact, ops: plan.ops }).unwrap();
    let mut editor = open(&d, &q, 1, &doc.save());
    pixels(&mut editor);
    for step in 0..16 {
        held.retain(|_| random(30) != 0);
        for _ in 0..random(6) {
            let new = item(&mut random);
            held.insert(random(held.len() + 1), new);
        }
        for h in &mut held {
            if random(4) == 0 {
                (h.1, h.2) = (random(240), random(140));
            }
            if random(6) == 0 {
                h.3 = 4 + random(20);
            }
        }
        if random(4) == 0 {
            let (a, b) = (random(held.len()), random(held.len()));
            held.swap(a, b);
        }
        let (tx, _) = iron_document::edit::transaction(&editor.doc, &format!(r#"<edit><set id="{id}" value="{}"/></edit>"#, list(&held)), "test", Actor::Human).unwrap();
        editor.doc.apply(tx).unwrap();
        let kept = pixels(&mut editor);
        let saved = editor.dispatch("save", &[]).unwrap();
        assert!(kept == pixels(&mut open(&d, &q, 1, &saved)), "step {step}");
    }
}

/// Shapes that change are written over in place, and drawn as if the page
/// were opened with them: whatever changed, and whether or not they still have
/// as many triangles.
#[test]
fn metal_shapes_written_over_match_a_fresh_editor() {
    use iron_document::{Op, Slot, Value};
    iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../public/fonts/Inter.ttf")).unwrap());
    let adapter = pollster::block_on(Instance::default().request_adapter(&Default::default())).unwrap();
    let (d, q) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut s = 5u64;
    let mut random = move |n: usize| {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) as usize % n
    };
    let shapes: String = (0..320)
        .map(|i| {
            let (x, y) = (i * 37 % 240, i * 53 % 140);
            match i % 5 {
                4 => format!(r##"<text id="$n{i}" x="{x}" y="{y}" content="{i}" font.size="11" color="#222222"/>"##),
                0 | 1 => format!(r##"<rect id="$n{i}" x="{x}" y="{y}" w="14" h="9" color="#3366aa"/>"##),
                // Now and then one that lets through what is under both its fill and its line.
                2 if i % 7 == 0 => format!(r##"<ellipse id="$n{i}" x="{x}" y="{y}" rx="9" ry="7" color="#aa6633" stroke.color="#113355" stroke.width="2" opacity="0.6"/>"##),
                2 => format!(r##"<ellipse id="$n{i}" x="{x}" y="{y}" rx="5" ry="4" color="#aa6633"/>"##),
                _ => format!(r##"<path id="$n{i}" x="{x}" y="{y}" d="M 0 0 L 12 3 L 5 11 Z" color="#33aa66"/>"##),
            }
        })
        .collect();
    let mut doc = Store::new();
    let plan = iron_document::edit::plan(&doc, &format!(r##"<edit><composition id="$page" name="page" dims="2d"><rect name="paper" x="-60" y="-60" w="400" h="300" color="#ffffff"/><group id="$g" x="0" y="0">{shapes}</group></composition></edit>"##), None).unwrap_or_else(|e| panic!("{}", e.message()));
    let ids: Vec<_> = (0..320).map(|i| plan.aliases[&format!("$n{i}")]).collect();
    let group = plan.aliases["$g"];
    let write = |ops| TransactionInput { label: "test".into(), actor: Actor::Human, ts: 0, idempotency_key: None, exact: false, ops };
    doc.apply(write(plan.ops)).unwrap();
    // By itself a shape is drawn exactly. The card moves a group, where a
    // letter's edge may cross one of the four samples of a pixel.
    for grouped in [false, true] {
        let mut editor = open(&d, &q, 1, &doc.save());
        pixels(&mut editor);
        let mut over = 0;
        for step in 0..24 {
            let mut ops = vec![];
            for _ in 0..1 + random(12) {
                let i = random(ids.len());
                let number = |path: &str, v: usize| Op::Set { id: ids[i], path: path.parse().unwrap(), slot: Slot::Const(Value::Number(v as f64)) };
                ops.push(match (random(7), i % 5) {
                    (2 | 3 | 6, 4) => Op::Set { id: ids[i], path: "text.content".parse().unwrap(), slot: Slot::Const(Value::Str(random(100_000).to_string())) },
                    (0, _) => number("transform2d.x", random(240)),
                    (1, _) => number("transform2d.y", random(140)),
                    (2, 0 | 1) => number("size.w", 1 + random(30)),
                    (3, 0 | 1) => number("size.h", 1 + random(20)),
                    (2, 2) if i % 7 == 0 => Op::Set { id: ids[i], path: "appearance.opacity".parse().unwrap(), slot: Slot::Const(Value::Number(random(5) as f64 / 4.)) },
                    (2 | 3, 2) => number("radius.rx", 1 + random(12)),
                    (4, _) => Op::Set { id: ids[i], path: "fill.color".parse().unwrap(), slot: Slot::Const(Value::Color([random(9) as f32 / 8., 0.4, 0.6, if random(3) == 0 { 0. } else { 1. }])) },
                    (5, _) => number("transform2d.rot", random(90)),
                    _ if !grouped => number("transform2d.x", random(240)),
                    _ => Op::Set { id: group, path: "transform2d.x".parse().unwrap(), slot: Slot::Const(Value::Number(random(9) as f64)) },
                });
            }
            let said = format!("{ops:?}");
            editor.doc.apply(write(ops)).unwrap();
            let kept = pixels(&mut editor);
            let stats: serde_json::Value = serde_json::from_str(&editor.dispatch("frame_stats", &[]).unwrap()).unwrap();
            over = stats["work"]["overwritten"].as_u64().unwrap();
            let saved = editor.dispatch("save", &[]).unwrap();
            let fresh = pixels(&mut open(&d, &q, 1, &saved));
            let off: Vec<_> = kept.iter().zip(&fresh).filter(|(a, b)| a != b).map(|(a, b)| a.abs_diff(*b)).collect();
            assert!(off.is_empty() || grouped && off.len() <= 16 && off.iter().all(|d| *d <= 64), "grouped {grouped}, step {step}: {} bytes differ, {:?}, after {said}", off.len(), off.iter().max());
        }
        assert!(over > 90, "few were written over: {over}");
    }
}
