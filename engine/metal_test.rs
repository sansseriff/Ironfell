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
    let host = Host { emit: Rc::new(|e| assert_ne!(e["ty"], "commandFailed", "{e}")), ask: Rc::new(|_| {}), live: Rc::new(Vec::new) };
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
    settled_pixels(editor)
}

fn settled_pixels(editor: &mut Editor) -> Vec<u8> {
    // Sharpening is scheduled by elapsed time, even in a headless host.
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 20 {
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
fn metal_keeps_the_selection_until_its_outline_changes() {
    let k = Kept::page(r##"<rect id="$a" x="20" y="20" w="40" h="30" color="#3366aa"/>
                           <rect id="$b" x="80" y="20" w="150" h="100" color="#998833"/>"##);
    let a = k.names["$a"];
    let select = |e: &mut Editor| {
        e.dispatch("select", &[json!(json!([{"node": a.to_string()}]).to_string()), json!("replace")]).unwrap();
    };
    let painted = |e: &mut Editor| {
        let stats: serde_json::Value = serde_json::from_str(&e.dispatch("frame_stats", &[]).unwrap()).unwrap();
        stats["work"]["overlay_pixels"].as_u64().unwrap()
    };
    for scale in [1, 2] {
        let mut e = open(&k.d, &k.q, scale, &k.editor.doc.save());
        select(&mut e);
        settled_pixels(&mut e);
        let mut previous = painted(&mut e);
        assert!(previous > 0);
        for (id, change, redraw) in [
            (k.names["$b"], r##"color="#33aa66""##, false),
            (a, r##"color="#cc2244""##, false),
            (a, r#"x="20.25""#, true),
            // Reuse the same size of scratch while the panel still shows
            // the previous corner, then move the outline into a new one.
            (a, r##"color="#227733""##, false),
            (a, r#"x="22.125""#, true),
        ] {
            let xml = format!(r#"<edit><set id="{id}" {change}/></edit>"#);
            let (tx, _) = iron_document::edit::transaction(&e.doc, &xml, "test", Actor::Human).unwrap();
            e.doc.apply(tx).unwrap();
            let kept = settled_pixels(&mut e);
            let mut fresh = open(&k.d, &k.q, scale, &e.doc.save());
            select(&mut fresh);
            assert!(kept == settled_pixels(&mut fresh), "{scale}x: {xml}");
            if redraw {
                let panel = &e.gpu.as_ref().unwrap().panels["main"];
                assert!(panel.chrome.as_ref().unwrap().at.is_some(), "no shared corner at {scale}x");
            }
            let next = painted(&mut e);
            assert_eq!(next > previous, redraw, "{scale}x: {xml}");
            previous = next;
        }
    }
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

/// A page kept through its edits, to hold against one opened afresh.
struct Kept {
    d: Device,
    q: Queue,
    editor: Editor,
    names: std::collections::BTreeMap<String, NodeId>,
}
impl Kept {
    fn new(xml: &str) -> Self {
        iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../public/fonts/Inter.ttf")).unwrap());
        let adapter = pollster::block_on(Instance::default().request_adapter(&Default::default())).unwrap();
        let (d, q) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let mut doc = Store::new();
        let plan = iron_document::edit::plan(&doc, &format!("<edit>{xml}</edit>"), None).unwrap_or_else(|e| panic!("{}", e.message()));
        let input = TransactionInput { label: "fixture".into(), actor: Actor::Human, ts: 0, idempotency_key: None, exact: plan.exact, ops: plan.ops };
        doc.apply(input).unwrap();
        let mut editor = open(&d, &q, 1, &doc.save());
        pixels(&mut editor);
        Self { d, q, editor, names: plan.aliases.into_iter().collect() }
    }
    fn page(shapes: &str) -> Self {
        Self::new(&format!(r##"<composition id="$page" name="page" dims="2d"><rect name="paper" x="-60" y="-60" w="400" h="300" color="#ffffff"/>{shapes}</composition>"##))
    }
    /// The page as it is saved, opened anew and seen from where this one is.
    fn afresh(&self, scale: u32, saved: &str) -> Editor {
        let mut fresh = open(&self.d, &self.q, scale, saved);
        (fresh.views[0].transform, fresh.views[0].fit) = (self.editor.views[0].transform, crate::editor::Fit::No);
        fresh
    }
    /// Make one edit, `$name` for a shape of the page, and give how many
    /// pixels are then further than `far` from a page opened with it.
    fn edit(&mut self, xml: &str, far: u8) -> usize {
        let mut xml = format!("<edit>{xml}</edit>");
        for (name, id) in self.names.iter().rev() {
            xml = xml.replace(&format!("\"{name}\""), &format!("\"{id}\""));
        }
        let (tx, _) = iron_document::edit::transaction(&self.editor.doc, &xml, "test", Actor::Human).unwrap_or_else(|e| panic!("{e}"));
        self.editor.doc.apply(tx).unwrap();
        let kept = pixels(&mut self.editor);
        let saved = self.editor.dispatch("save", &[]).unwrap();
        let fresh = pixels(&mut self.afresh(1, &saved));
        kept.chunks(4).zip(fresh.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > far)).count()
    }
}
fn boxes(count: usize, across: usize, step: usize, side: usize) -> String {
    (0..count).map(|i| format!(r##"<rect id="$n{i}" x="{}" y="{}" w="{side}" h="{side}" color="#3366aa"/>"##, i % across * step, i / across * step)).collect()
}

#[test]
fn metal_uploads_only_the_shapes_that_moved() {
    let k = Kept::page(&boxes(6, 6, 30, 12));
    let bytes = |e: &mut Editor| {
        let stats: serde_json::Value = serde_json::from_str(&e.dispatch("frame_stats", &[]).unwrap()).unwrap();
        stats["work"]["batch_bytes"].as_u64().unwrap()
    };
    for scale in [1, 2] {
        let mut e = open(&k.d, &k.q, scale, &k.editor.doc.save());
        pixels(&mut e);
        let mut unit = 0;
        // One edit, then two adjacent edits, then two separated by a gap.
        for (y, items) in [(10, &[1][..]), (20, &[1, 2]), (30, &[1, 4])] {
            let before = bytes(&mut e);
            let edits: String = items.iter().map(|i| format!(
                r#"<set id="{}" y="{y}"/>"#, k.names[&format!("$n{i}")],
            )).collect();
            let (tx, _) = iron_document::edit::transaction(&e.doc, &format!("<edit>{edits}</edit>"), "test", Actor::Human).unwrap();
            e.doc.apply(tx).unwrap();
            let kept = pixels(&mut e);
            let sent = bytes(&mut e) - before;
            if items.len() == 1 {
                assert!(sent > 0);
                unit = sent;
            }
            assert_eq!(sent, unit * items.len() as u64, "{scale}x {items:?}");
            assert!(kept == pixels(&mut open(&k.d, &k.q, scale, &e.doc.save())));
        }
    }
}

#[test]
fn metal_fills_and_outlines_fade_together_on_a_sheet() {
    let shape = |i: usize, x: f64, y: f64| format!(
        r##"<ellipse id="$e{i}" x="{x}" y="{y}" rx="{}" ry="{}" color="#f59e0b" stroke.color="#92400e" stroke.width="3" opacity="0.4"/>"##,
        8 + i % 9, 7 + i % 8,
    );
    // Compare each attachment to an isolated render at the same position.
    // The other circles overlap and extend offscreen.
    let separate = std::array::from_fn::<_, 4, _>(|i| shape(i, 30.125 + i as f64 / 7., 20.25 + 40. * i as f64));
    let mut all = separate.concat();
    for i in 4..60 {
        all.push_str(&shape(i, 83.5 + (i * 47 % 180) as f64, (i * 31 % 160) as f64));
    }
    let k = Kept::page(&all);
    for scale in [1, 2] {
        let open_page = |s: &str| open(&k.d, &k.q, scale, s);
        let mut e = open_page(&k.editor.doc.save());
        let shared = pixels(&mut e);
        for (i, shape) in separate.iter().enumerate() {
            let alone = Kept::page(shape);
            let rows = 40 * scale as usize;
            let crop = |bytes: &[u8]| bytes.chunks_exact(256 * scale as usize * 4)
                .skip(rows * i).take(rows)
                .flat_map(|row| row[..60 * scale as usize * 4].iter().copied()).collect::<Vec<_>>();
            assert!(crop(&shared) == crop(&pixels(&mut open_page(&alone.editor.doc.save()))), "attachment {i} at {scale}×");
        }
        for count in [60, 1, 9] {
            let edits: String = (0..count).map(|i| format!(
                r#"<set id="{}" x="{}" opacity="{}"/>"#,
                k.names[&format!("$e{i}")], 2.25 + ((i * 73 + count) % 250) as f64, 0.15 + i as f64 / 100.,
            )).collect();
            let (tx, _) = iron_document::edit::transaction(&e.doc, &format!("<edit>{edits}</edit>"), "test", Actor::Human).unwrap();
            e.doc.apply(tx).unwrap();
            let kept = pixels(&mut e);
            let fresh = pixels(&mut open_page(&e.doc.save()));
            let off = kept.iter().zip(&fresh).filter(|(a, b)| a != b).count();
            assert_eq!(off, 0, "{scale}x after changing {count} fades");
        }
    }
}

/// A group large enough to be carried whole starts to move in the edit that
/// changes its first shape, whose segment its start is in.
#[test]
fn metal_a_group_starts_to_move_as_a_shape_of_it_changes() {
    for child in [0, 1, 127] {
        let mut kept = Kept::page(&format!(r#"<group id="$g" x="0" y="0">{}</group>"#, boxes(128, 16, 13, 6)));
        assert_eq!(kept.edit(&format!(r#"<set id="$g" x="5"/><set id="$n{child}" w="8"/>"#), 64), 0, "shape {child}");
    }
}

/// A group in a group: both go, in either order, as one or with shapes of the
/// outer group's own beside the inner one.
#[test]
fn metal_a_group_goes_in_a_group_that_goes() {
    // One first, the other first, both at once; the outer one has all its shapes from the inner one, or one more.
    let firsts = [[r#"<set id="$i" x="16"/>"#, r#"<set id="$g" x="32"/>"#], [r#"<set id="$g" x="32"/>"#, r#"<set id="$i" x="16"/>"#], [r#"<set id="$g" x="32"/><set id="$i" x="16"/>"#, r#"<set id="$g" x="31"/>"#]];
    for (own, first) in ["", r##"<rect id="$own" x="0" y="100" w="9" h="9" color="#aa2200"/>"##].into_iter().flat_map(|own| firsts.map(|f| (own, f))) {
        let mut kept = Kept::page(&format!(r#"<group id="$g" x="0" y="0"><group id="$i" x="3" y="3">{}</group>{own}</group>"#, boxes(70, 16, 9, 6)));
        for xml in first.into_iter().chain([r#"<set id="$i" x="48"/><set id="$n0" x="3"/>"#, r#"<set id="$g" y="16"/><set id="$i" x="0"/>"#, r#"<set id="$n69" x="9"/>"#]) {
            assert_eq!(kept.edit(xml, 64), 0, "{xml} after {first:?}, beside it: {own}");
        }
    }
}

/// What is drawn again of a group or after one, once another moves, is in its own frame, whatever stands before it.
#[test]
fn metal_a_group_goes_after_its_middle_changed() {
    let first = boxes(70, 16, 9, 6);
    let many = |n: usize| boxes(n, 32, 5, 4).replace("$n", "$i").replace("3366aa", "aa6633").replacen(r#"<rect id="$i50""#, r##"<path id="$l" x="60" y="80" d="M 0 0 L 9 9 L 9 0 Z" color="#118811"/><rect id="$i50""##, 1);
    for (count, change) in [(70, r#"<set id="$i69" opacity="0"/>"#), (200, r#"<set id="$i150" opacity="0"/>"#), (200, r#"<set id="$l" d="M 0 0 L 9 9 L 9 0 L 5 0 Z"/>"#)] {
        let mut kept = Kept::page(&format!(r#"<group id="$g0" x="0" y="100">{first}</group><group id="$g1" x="2" y="1">{}</group>"#, many(count)));
        for xml in [r#"<set id="$g0" x="16"/>"#, change, r#"<set id="$g1" x="66" y="20"/>"#] {
            assert_eq!(kept.edit(xml, 64), 0, "{xml}, {count} shapes, after {change}");
        }
    }
    // What stood between the group and what comes after it goes.
    let mut kept = Kept::page(&format!(r#"<group id="$g0" x="0" y="100">{first}</group>{}"#, many(200)));
    let gone: String = (0..57).map(|i| format!(r#"<delete id="$i{i}"/>"#)).collect();
    for xml in [r#"<set id="$g0" x="16"/>"#, &gone, r#"<set id="$g0" x="48"/>"#] {
        assert_eq!(kept.edit(xml, 64), 0, "{xml}");
    }
}

/// All of a group goes with it, however far: also what is in none of the
/// segments that were drawn again when it started.
#[test]
fn metal_a_group_goes_far() {
    for count in [100, 250, 500] {
        let mut kept = Kept::page(&format!(r#"<group id="$g" x="0" y="0">{}</group>"#, boxes(count, 30, 2, 1)));
        for x in [60, 120, 180, 100] {
            assert_eq!(kept.edit(&format!(r#"<set id="$g" x="{x}"/>"#), 0), 0, "{count} shapes at {x}");
        }
    }
}

/// What an edit asks of a shape follows it when others leave in the same edit.
#[test]
fn metal_shapes_change_as_others_leave() {
    let mut kept = Kept::page(&boxes(160, 16, 13, 6));
    assert_eq!(kept.edit(r#"<delete id="$n0"/><set id="$n127" x="15"/><set id="$n128" w="10"/>"#, 0), 0);
    let mut kept = Kept::page(&boxes(400, 25, 9, 6));
    let moves: String = (99..300).map(|i| format!(r#"<set id="$n{i}" x="{}"/>"#, i % 25 * 9 + 2)).collect();
    assert_eq!(kept.edit(&format!(r##"<delete id="$n3"/><set id="$n200" color="#ee2211"/>{moves}"##), 0), 0);
}

/// Boxes side by side in one sheet, one of them nearer the picture's corner
/// than it is to the sheet's.
#[test]
fn metal_boxes_packed_beyond_the_corner() {
    let at = [(120, 40, 45, 17), (80, 100, 16, 16), (21, 22, 11, 15)];
    let shapes: String = at.iter().enumerate().map(|(i, (x, y, w, h))| format!(r##"<rect id="$n{i}" x="{x}" y="{y}" w="{w}" h="{h}" color="#3366aa"/>"##)).collect();
    let recolour: String = (0..3).map(|i| format!(r##"<set id="$n{i}" color="#22cc44"/>"##)).collect();
    assert_eq!(Kept::page(&shapes).edit(&recolour, 0), 0);
}

/// A copy exactly on another has triangles of its own, and leaves with them.
#[test]
fn metal_a_copy_leaves_the_place_of_another() {
    let mut kept = Kept::new(r##"<composition id="$page" name="page" dims="2d"><rect name="paper" x="-60" y="-60" w="400" h="300" color="#eeeeee"/></composition>
        <library name="library"><definition id="$cell" name="cell"><template notation="free"><rect name="box" x="0" y="0" w="30" h="20" color="#cc2211"/><ellipse name="e" x="30" y="0" rx="6" ry="6" color="#2211cc"/></template></definition></library>"##);
    let page = kept.names["$page"];
    let copy = r#"<use in="$page" name="u" instance.def="$cell" instance.mode="linked" notation="free" x="20" y="20"/>"#;
    assert_eq!(kept.edit(copy, 0), 0);
    let before = kept.editor.doc.tree().children(page).to_vec();
    assert_eq!(kept.edit(copy, 0), 0);
    let new = kept.editor.doc.tree().children(page).iter().copied().find(|n| !before.contains(n) && !n.is_expanded()).unwrap();
    for x in [60, 120] {
        assert_eq!(kept.edit(&format!(r#"<set id="{new}" transform2d.x="{x}"/>"#), 0), 0, "at {x}");
    }
}

/// Every kind of edit at once, in any order: shapes that join and leave, go,
/// are recoloured, turned and faded, on the page and in groups that go too.
#[test]
fn metal_any_edits_match_a_fresh_editor() {
    let steps: usize = std::env::var("STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
    let first: u64 = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    for seed in first..first + 4 {
        let mut s = seed.wrapping_mul(0x9E3779B97F4A7C15) | 1;
        let mut random = move |n: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 33) as usize % n
        };
        let shape = |i: usize, home: &str, random: &mut dyn FnMut(usize) -> usize| {
            let at = format!(r#"{home}name="n{i}" x="{}" y="{}""#, random(240), random(140));
            match i % 6 {
                0 | 1 => format!(r##"<rect {at} w="{}" h="7" color="#3366aa"/>"##, 3 + random(12)),
                2 => format!(r##"<ellipse {at} rx="5" ry="4" color="#aa6633" stroke.color="#113355" stroke.width="1" opacity="{}"/>"##, [1.0, 0.5][random(2)]),
                3 => format!(r##"<text {at} content="{i}" font.size="9" color="#222222"/>"##),
                4 => format!(r##"<path {at} d="M 0 0 L 12 3 L 5 11 Z" color="#33aa66"/>"##),
                _ => format!(r##"<rect {at} w="9" h="9" gradient.start="#ff0000" gradient.end="#0000ff"/>"##),
            }
        };
        let mut xml = String::new();
        for g in 0..5 {
            let inside: String = (0..70).map(|i| shape(g * 70 + i, "", &mut random)).collect();
            xml += &match g {
                1 => format!(r#"<group name="g{g}" opacity="0.7" x="0" y="0">{inside}</group>"#),
                3 => inside,
                4 => format!(r#"<group name="g{g}" x="0" y="0"><group name="in" x="3" y="3"><group name="deep" x="1" y="1">{inside}</group></group></group>"#),
                _ => format!(r#"<group name="g{g}" x="0" y="0">{inside}</group>"#),
            };
        }
        let mut kept = Kept::page(&xml);
        let page = kept.names["$page"];
        let mut next = 1000;
        for step in 0..steps {
            let tree = kept.editor.doc.tree();
            let (mut groups, mut all, mut rest) = (vec![], vec![], tree.children(page)[1..].to_vec());
            while let Some(n) = rest.pop() {
                let group = tree.ty_of(n).unwrap().name() == "group";
                if group { rest.extend(tree.children(n).iter().copied()) }
                if group { &mut groups } else { &mut all }.push(n);
            }
            let mut gone = std::collections::HashSet::new();
            let mut xml = String::new();
            for _ in 0..random(2) * (1 + random(3)) {
                next += 1;
                let home = [page, groups[random(groups.len())]][random(2)];
                xml += &shape(next, &format!(r#"in="{home}" "#), &mut random);
            }
            for _ in 0..random(2) * (1 + random(3)) {
                let n = all[random(all.len())];
                if gone.insert(n) {
                    xml += &format!(r#"<delete id="{n}"/>"#);
                }
            }
            let run = if random(3) == 0 { 90 } else { random(12) };
            for n in all.iter().skip(random(all.len())).take(run).filter(|n| !gone.contains(n)) {
                xml += &format!(r#"<set id="{n}" transform2d.x="{}"/>"#, random(240));
            }
            for _ in 0..random(6) {
                let n = all[random(all.len())];
                if !gone.contains(&n) {
                    xml += &match random(3) {
                        0 => format!(r##"<set id="{n}" fill.color="#{:06x}"/>"##, random(1 << 24)),
                        1 => format!(r#"<set id="{n}" transform2d.rot="{}"/>"#, random(7)),
                        _ => format!(r#"<set id="{n}" appearance.opacity="{}"/>"#, [1.0, 0.5, 0.0][random(3)]),
                    };
                }
            }
            let mut moved = std::collections::HashSet::new();
            for _ in 0..[0, 0, 1, 3][random(4)] {
                let g = groups[random(groups.len())];
                if moved.insert(g) {
                    xml += &format!(r#"<set id="{g}" x="{}" y="{}"/>"#, random(6) * 16, random(6) * 16);
                }
            }
            // The edge of a carried letter may cross a sample of a pixel.
            let far = kept.edit(&xml, 70);
            assert!(far <= 3, "seed {seed}, step {step}: {far} pixels far off after {xml}");
        }
    }
}
