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
    let host = Host(Rc::new(|e| assert_ne!(e["ty"], "commandFailed", "{e}")));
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
