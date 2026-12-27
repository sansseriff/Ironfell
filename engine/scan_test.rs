//! One thing changes on a page of many, and every line that ran is counted
//! (`benchmarks/scan`). Run by its script, never by itself.
use super::*;
use iron_document::{Op, Slot, value::Value};
use std::io::{BufRead, BufReader, Read, Write};

#[cfg(iron_count)]
unsafe extern "C" {
    fn __llvm_profile_reset_counters();
    fn __llvm_profile_dump() -> i32;
}

/// Instructions this process has run so far (macOS counts them).
fn instructions() -> u64 {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    // `rusage_info_v4`: a 16-byte id, then numbers; the 30th is this.
    let mut info = [0u64; 64];
    assert_eq!(unsafe { proc_pid_rusage(std::process::id() as i32, 4, info.as_mut_ptr()) }, 0);
    info[2 + 29]
}

#[test]
#[ignore = "benchmarks/scan/run.sh runs it, built to count lines"]
fn one_change() {
    let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set"));
    iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../public/fonts/Inter.ttf")).unwrap());
    let adapter = pollster::block_on(Instance::default().request_adapter(&Default::default())).unwrap();
    let (d, q) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    // The programs run in the web app's own runtime, at the other end of a pipe.
    let mut js = std::process::Command::new("bun").arg(env("SCAN_MODELS")).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let (to, from) = (std::cell::RefCell::new(js.stdin.take().unwrap()), std::cell::RefCell::new(BufReader::new(js.stdout.take().unwrap())));
    let asked = Rc::new(std::cell::Cell::new(0));
    let count = asked.clone();
    let host = Host {
        emit: Rc::new(|e| assert_ne!(e["ty"], "commandFailed", "{e}")),
        ask: Rc::new(move |batch| {
            writeln!(to.borrow_mut(), "{}", batch.iter().map(|b| format!("{b:02x}")).collect::<String>()).unwrap();
            to.borrow_mut().flush().unwrap();
            count.set(count.get() + 1);
        }),
        live: Rc::new(move || {
            (0..asked.take())
                .map(|_| {
                    let mut size = String::new();
                    from.borrow_mut().read_line(&mut size).unwrap();
                    let mut bytes = vec![0; size.trim().parse().unwrap()];
                    from.borrow_mut().read_exact(&mut bytes).unwrap();
                    bytes
                })
                .filter(|b| !b.is_empty())
                .collect()
        }),
    };
    let (w, h) = (1200, 800);
    let format = TextureFormat::Bgra8Unorm;
    let mut editor = Editor::new(host.clone(), [w, h], 1.);
    editor.gpu = Some(Panels::with_output(host, d.clone(), q.clone(), Output::Offscreen(texture(&d, [w, h], format)), format));
    editor.dispatch("load", &[json!(std::fs::read_to_string(env("SCAN_DOC")).unwrap())]).unwrap();
    editor.message(Request::SetPanelViewport { id: "main".into(), kind: "composition".into(), composition: "main".into(), x: 0., y: 0., w: w as f32, h: h as f32 });
    let settle = |editor: &mut Editor| {
        for _ in 0..200 {
            editor.tick();
            if !editor.restless() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    };
    settle(&mut editor);
    let slider = env("SCAN_SLIDER");
    let read = |e: &mut Editor, name: &str, args: &[serde_json::Value]| -> serde_json::Value { serde_json::from_str(&e.dispatch(name, args).unwrap()).unwrap() };
    let value = |e: &mut Editor| read(e, "leaf_json", &[json!([slider]), json!("let.value")])[&slider].as_f64().unwrap();
    let view = read(&mut editor, "view_camera", &[json!("main")]);
    let at = |x: f64, y: f64| ((w as f64 / 2. + (x - view["x"].as_f64().unwrap()) * view["zoom"].as_f64().unwrap()) as f32, (h as f64 / 2. + (y - view["y"].as_f64().unwrap()) * view["zoom"].as_f64().unwrap()) as f32);
    let was = value(&mut editor);
    let (x, y) = at(100. + 600. * was, 30.);
    // What changes in a step: a handle is dragged, the mouse passes over the
    // shapes, or a node of the page's own is edited, added, or undone and redone.
    let act = std::env::var("SCAN_ACT").unwrap_or("drag".into());
    let page: iron_document::NodeId = "#1".parse().unwrap();
    let last = editor.doc.authored().children(page).last().copied().unwrap();
    let write = |editor: &mut Editor, ops| {
        editor.doc.apply(iron_document::TransactionInput { label: "scan".into(), actor: iron_document::Actor::Human, ts: 0, idempotency_key: None, exact: false, ops }).unwrap();
        editor.changed = true;
    };
    let y = if act == "hover" { at(0., 150.).1 } else { y };
    editor.message(Request::Mousemove { x, y });
    if act == "drag" {
        editor.message(Request::LeftBtDown { x: Some(x), y: Some(y) });
    }
    if act == "undo" {
        write(&mut editor, vec![Op::Delete { id: last }]);
    }
    // The card finishes each step before the next, outside what is timed.
    let (mut timed, spent) = (std::time::Duration::ZERO, std::cell::Cell::new(0));
    let mut step = |editor: &mut Editor, i: usize| {
        let (began, ran) = (std::time::Instant::now(), instructions());
        match act.as_str() {
            "drag" | "hover" => {
                editor.message(Request::Mousemove { x: x + 3. * i as f32, y });
            }
            "edit" => write(editor, vec![Op::Set { id: last, path: "transform2d.x".parse().unwrap(), slot: Slot::Const(Value::Number(20. + i as f64)) }]),
            "add" => {
                let doc = editor.doc.authored();
                let (id, end) = (doc.next_id(), *doc.children(page).last().unwrap());
                let (ty, order) = doc.live(end).map(|n| (n.ty, iron_document::OrderKey::after(&n.order))).unwrap();
                let facets = doc.facets_of(end).cloned().collect();
                write(editor, vec![Op::Create { id, ty, parent: Some(page), order, facets }]);
            }
            _ => {
                editor.dispatch(if i % 2 == 1 { "undo" } else { "redo" }, &[]).unwrap();
            }
        }
        editor.tick();
        timed += began.elapsed();
        spent.set(spent.get() + instructions() - ran);
        d.poll(PollType::wait_indefinitely()).unwrap();
    };
    (1..=10).for_each(|i| step(&mut editor, i));
    let before = value(&mut editor);
    assert!(act != "drag" || before > was, "the handle was not taken: {was} {before}");
    let stats = |e: &mut Editor| read(e, "frame_stats", &[])["work"].clone();
    let work = stats(&mut editor);
    // Lines are counted over ten steps; time is sampled over many, back and forth.
    let steps: usize = env("SCAN_STEPS").parse().unwrap();
    #[cfg(iron_count)]
    unsafe {
        __llvm_profile_reset_counters()
    };
    (0..steps).for_each(|i| step(&mut editor, 11 + if i / 50 % 2 == 0 { i % 50 } else { 49 - i % 50 }));
    let ms = timed.as_secs_f64() * 1000. / (steps + 10) as f64;
    #[cfg(iron_count)]
    unsafe {
        __llvm_profile_dump()
    };
    let done = stats(&mut editor);
    assert!(act != "drag" || value(&mut editor) > before);
    let of = |k: &str| (done[k].as_f64().unwrap_or(0.) - work[k].as_f64().unwrap_or(0.)) / steps as f64;
    println!("SCAN ms {ms:.2} thousand instructions {} presents {} shapes changed {} placed {} written over {} asks {}", spent.get() / 1000 / (steps as u64 + 10), of("presents"), of("leaf_patches"), of("placements"), of("overwritten"), of("asks"));
    // `dump` writes once: a second at the exit would be added to the first.
    std::process::exit(0);
}
