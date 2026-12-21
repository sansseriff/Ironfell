/// PT-1's diagnosis (handoff-patches.md): with one page shown, the
/// hidden Lorenz page's accumulators hold still.
#[test]
fn a_hidden_lorenz_page_holds_still() {
    use iron_document::{Interest, Store, composition, narrative};
    let text = super::demo::template_snapshot("demo").unwrap();
    let mut store = Store::load(&text).unwrap();
    let (main, lorenz, x) = {
        let doc = store.tree();
        let comps = composition::compositions(doc);
        let named = |n: &str| comps.iter().copied().find(|&c| narrative::name(doc, c) == n).unwrap_or_else(|| panic!("no {n}: {:?}", comps.iter().map(|&c| narrative::name(doc, c)).collect::<Vec<_>>()));
        let lorenz = named("lorenz");
        let x = doc.descendants(lorenz).into_iter().find(|&n| narrative::name(doc, n) == "x state").unwrap();
        (comps.iter().copied().find(|&c| c != lorenz).unwrap(), lorenz, x)
    };
    store.set_observe_all(false);
    store.set_motion(true);
    store.observe(Interest::Region { composition: main, rect: [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0], zoom: 1.0 });
    let at = |s: &Store| s.resolved(x, "accumulate.value".parse::<iron_document::LeafPath>().unwrap()).unwrap().as_f64().unwrap();
    // The host's code worker answers what each frame asks (the plots'
    // kernels) before the next frame, as the web host's `query_result`
    // does.
    let out = store.advance(0.0);
    crate::document_bridge::host_reference::answer_code_models(&mut store, &out.queries);
    let start = at(&store);
    for i in 1..30 {
        let out = store.advance(i as f64 / 60.0);
        crate::document_bridge::host_reference::answer_code_models(&mut store, &out.queries);
        assert!(!out.wake.live.contains(&lorenz), "the hidden Lorenz page is reported moving at frame {i}");
    }
    println!("shown {}: x state {start} -> {}", narrative::name(store.tree(), main), at(&store));
    assert_eq!(at(&store), start, "the hidden Lorenz page stepped");
}

/// A scope of `kind` with a new composition holding one rect, observed
/// alone (as a user working in a new tab sees it) or with every
/// composition (`all`), run for a second. The store and the rect.
fn new_composition_in(kind: &str, all: bool) -> (iron_document::Store, iron_document::NodeId) {
    use iron_document::facet::{self, Size, Transform2d};
    use iron_document::{Actor, Interest, LeafStruct, Op, OrderKey, Slot, Store, TransactionInput, TypeId, Value};
    // `DOC=<file>` measures a saved document (`__iron.save()`) instead
    // of the demo template.
    let text = match std::env::var("DOC") {
        Ok(path) if kind == "demo" => std::fs::read_to_string(path).unwrap(),
        _ => super::demo::template_snapshot(kind).unwrap(),
    };
    let mut store = Store::load(&text).unwrap();
    let (comp, rect) = {
        let doc = store.authored();
        let ids = doc.next_ids(2);
        (ids[0], ids[1])
    };
    let order = {
        let doc = store.tree();
        doc.roots().iter().filter(|r| !r.is_session()).filter_map(|&r| doc.live(r)).map(|r| r.order.clone()).max().map_or_else(OrderKey::first, |k| OrderKey::after(&k))
    };
    let mut c = facet::Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    let mut t = Transform2d::default();
    t.x = Slot::Const(Value::Number(100.0));
    t.y = Slot::Const(Value::Number(100.0));
    let mut sz = Size::default();
    sz.w = Slot::Const(Value::Number(150.0));
    sz.h = Slot::Const(Value::Number(100.0));
    let ops = vec![
        Op::Create { id: comp, ty: TypeId::lookup("composition").unwrap(), parent: None, order, facets: vec![{ let mut n = facet::Name::default(); n.text = Slot::Const(Value::Str("perf".into())); n.wrap() }, c.wrap()] },
        Op::Create { id: rect, ty: TypeId::lookup("rect").unwrap(), parent: Some(comp), order: OrderKey::first(), facets: vec![t.wrap(), sz.wrap()] },
    ];
    store.apply(TransactionInput { label: "perf".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops, exact: false }).unwrap();
    store.set_observe_all(false);
    store.set_motion(true);
    let everything = [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0];
    let comps = if all { iron_document::composition::compositions(store.tree()) } else { vec![comp] };
    for c in comps {
        store.observe(Interest::Region { composition: c, rect: everything, zoom: 1.0 });
    }
    for i in 0..60 {
        store.advance(i as f64 / 60.0);
    }
    (store, rect)
}

/// A drag and the playhead moving in a new composition of the demo, the
/// rest of the demo hidden: the gate decides once and then keeps its
/// decision, frame after frame. Deciding walks every hidden composition
/// and its readers (8 ms a frame natively on the demo, 2026-11-21), so a
/// frame that changes nothing the gate reads must not decide.
/// `drag_in_a_new_composition_time` measures the same frames.
#[test]
fn a_drag_and_playback_in_a_new_composition_keep_the_gate_s_decision() {
    use iron_document::Value;
    let (mut store, rect) = new_composition_in("demo", false);
    let page = iron_document::composition::composition_of(store.tree(), rect).unwrap();
    // The first `set_playhead` makes the page's clock: structure,
    // decided once.
    store.set_playhead(page, 0.0);
    store.advance(1.0);
    let decided = store.gate_decisions();
    store.begin_gesture(&[rect]);
    for k in 0..30 {
        store.preview(rect, "transform2d.x".parse().unwrap(), Value::Number(100.0 + k as f64));
        store.advance(1.0 + k as f64 / 60.0);
    }
    assert_eq!(store.gate_decisions(), decided, "a drag's frames decided again");
    for k in 0..30 {
        store.set_playhead(page, k as f64 / 60.0);
        store.advance(2.0 + k as f64 / 60.0);
    }
    assert_eq!(store.gate_decisions(), decided, "the playhead's frames decided again");
}

/// A drag in a new composition, in an empty scope and in the demo: the
/// two compositions are the same, so the store's share of a frame should
/// be too. Per frame: preview x and y, then `advance`; then the playhead
/// moving (`set_playhead`, then `advance`). `ALL=1` observes
/// every composition too, as if every tab were a view.
///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin drag_in_a_new_composition -- --ignored --nocapture
#[test]
#[ignore]
fn drag_in_a_new_composition_time() {
    use iron_document::Value;
    let all = std::env::var_os("ALL").is_some();
    for kind in ["empty", "demo"] {
        let (mut store, rect) = new_composition_in(kind, all);
        let x: iron_document::LeafPath = "transform2d.x".parse().unwrap();
        let y: iron_document::LeafPath = "transform2d.y".parse().unwrap();
        store.begin_gesture(&[rect]);
        let (mut prev, mut adv) = (Vec::new(), Vec::new());
        for k in 0..600 {
            let now = 1.0 + k as f64 / 60.0;
            let s = std::time::Instant::now();
            store.preview(rect, x, Value::Number(100.0 + k as f64 * 0.5));
            store.preview(rect, y, Value::Number(100.0 + k as f64 * 0.25));
            prev.push(s.elapsed().as_secs_f64() * 1e3);
            let s = std::time::Instant::now();
            store.advance(now);
            adv.push(s.elapsed().as_secs_f64() * 1e3);
        }
        // The playhead moving, as playing does: `set_playhead` writes
        // the page's clock's `t` each frame.
        let page = iron_document::composition::composition_of(store.tree(), rect).unwrap();
        let mut play = Vec::new();
        for k in 0..600 {
            let now = 20.0 + k as f64 / 60.0;
            let s = std::time::Instant::now();
            store.set_playhead(page, k as f64 / 60.0);
            store.advance(now);
            play.push(s.elapsed().as_secs_f64() * 1e3);
        }
        // Playing, as the transport does: the playhead advanced inside
        // `advance`, looping over 0-4 s.
        crate::document_bridge::clock::set(&mut store, &[("loop_in", Value::Number(0.0)), ("loop_out", Value::Number(4.0)), ("playing", Value::Bool(true))]).unwrap();
        let mut looping = Vec::new();
        let frames = std::env::var("FRAMES").ok().and_then(|f| f.parse().ok()).unwrap_or(600);
        for k in 0..frames {
            let now = 40.0 + k as f64 / 60.0;
            let s = std::time::Instant::now();
            store.advance(now);
            looping.push(s.elapsed().as_secs_f64() * 1e3);
        }
        let q = |v: &mut Vec<f64>, f: f64| {
            v.sort_by(f64::total_cmp);
            v[((v.len() - 1) as f64 * f) as usize]
        };
        println!(
            "{kind}{}: {} live nodes; preview p50 {:.3} p95 {:.3} ms; advance p50 {:.3} p95 {:.3} ms",
            if all { " (all observed)" } else { "" },
            store.tree().live_nodes().count(),
            q(&mut prev, 0.5),
            q(&mut prev, 0.95),
            q(&mut adv, 0.5),
            q(&mut adv, 0.95)
        );
        println!("  set_playhead + advance p50 {:.3} p95 {:.3} ms", q(&mut play, 0.5), q(&mut play, 0.95));
        println!("  playing, looping: advance p50 {:.3} p95 {:.3} ms", q(&mut looping, 0.5), q(&mut looping, 0.95));
    }
}

/// The Lorenz page shown alone and running, frame by frame: the frames
/// that cost most, and whether the gate decided in them.
///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin lorenz_frames -- --ignored --nocapture
#[test]
#[ignore]
fn lorenz_frames_time() {
    use iron_document::{Interest, Store, composition, narrative};
    let mut store = Store::load(&super::demo::template_snapshot("demo").unwrap()).unwrap();
    let lorenz = {
        let doc = store.tree();
        composition::compositions(doc).into_iter().find(|&c| narrative::name(doc, c) == "lorenz").unwrap()
    };
    store.set_observe_all(false);
    store.set_motion(true);
    store.observe(Interest::Region { composition: lorenz, rect: [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0], zoom: 1.0 });
    let mut frames = Vec::new();
    for k in 0..900 {
        let decided = store.gate_decisions();
        let nodes = store.tree().live_nodes().count();
        let s = std::time::Instant::now();
        store.advance(k as f64 / 60.0);
        let ms = s.elapsed().as_secs_f64() * 1e3;
        frames.push((ms, k, store.gate_decisions() - decided, store.tree().live_nodes().count() as i64 - nodes as i64));
    }
    let mut sorted: Vec<f64> = frames.iter().map(|f| f.0).collect();
    sorted.sort_by(f64::total_cmp);
    println!("p50 {:.3} ms, p95 {:.3} ms, max {:.3} ms", sorted[450], sorted[855], sorted[899]);
    for (ms, k, decided, dn) in frames.iter().filter(|f| f.0 > 3.0 * sorted[450] + 0.5) {
        println!("frame {k}: {ms:.3} ms, gate decided {decided}, live nodes {dn:+}");
    }
}

/// A tick change every frame: the Lorenz page shown alone, its ρ slider
/// previewed between 28 and 40, which rescales the butterfly plot's axes
/// so its tick labels come and go each frame (a structural change, as
/// the "x against time" plot's scrolling axis makes every second or
/// two). `FRAMES=n` keeps going, for a sampling profiler.
///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin tick_change -- --ignored --nocapture
#[test]
#[ignore]
fn tick_change_time() {
    use iron_document::{Interest, Store, Value, composition, narrative};
    let mut store = Store::load(&super::demo::template_snapshot("demo").unwrap()).unwrap();
    let (lorenz, rho) = {
        let doc = store.tree();
        let lorenz = composition::compositions(doc).into_iter().find(|&c| narrative::name(doc, c) == "lorenz").unwrap();
        let rho = doc.descendants(lorenz).into_iter().find(|&n| narrative::name(doc, n) == "rho").unwrap();
        (lorenz, rho)
    };
    store.set_observe_all(false);
    store.set_motion(true);
    store.observe(Interest::Region { composition: lorenz, rect: [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0], zoom: 1.0 });
    for k in 0..30 {
        store.advance(k as f64 / 60.0);
    }
    let frames: usize = std::env::var("FRAMES").ok().and_then(|f| f.parse().ok()).unwrap_or(300);
    let (mut still, mut ticking) = (Vec::new(), Vec::new());
    store.begin_gesture(&[rho]);
    for k in 0..frames {
        let now = 1.0 + k as f64 / 60.0;
        let s = std::time::Instant::now();
        store.advance(now);
        still.push(s.elapsed().as_secs_f64() * 1e3);
    }
    for k in 0..frames {
        let now = 10.0 + k as f64 / 60.0;
        let s = std::time::Instant::now();
        store.preview(rho, "slider.value".parse().unwrap(), Value::Number(if k % 2 == 0 { 40.0 } else { 28.0 }));
        store.advance(now);
        ticking.push(s.elapsed().as_secs_f64() * 1e3);
    }
    let p50 = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    println!("lorenz, ρ still: frame p50 {:.3} ms; ρ alternating 28/40 (ticks change every frame): p50 {:.3} ms", p50(&mut still), p50(&mut ticking));
}

/// What grows with the hidden document: the demo with `k` extra copies
/// of the gallery's pages, all hidden, and one small shown
/// composition where the work happens. Each operation's cost should not
/// depend on `k`. `SIZES=1,2,4` (extra copies) and `FRAMES`.
///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin document_scaling -- --ignored --nocapture
#[test]
#[ignore]
fn document_scaling_time() {
    use iron_document::{Actor, Interest, Op, Slot, Store, TransactionInput, Value};
    let sizes: Vec<usize> = std::env::var("SIZES").ok().map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or(vec![0, 1, 3]);
    let frames: usize = std::env::var("FRAMES").ok().and_then(|f| f.parse().ok()).unwrap_or(200);
    let tx = |label: &str, ops: Vec<Op>| TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false };
    for extra in sizes {
        let mut store = Store::load(&super::demo::template_snapshot("demo").unwrap()).unwrap();
        // Another copy of the gallery's nine pages, as new pages.
        let whole = std::env::var_os("WHOLE").is_some();
        for _ in 0..extra {
            if whole {
                // Every composition of the demo again (the scaling test's twins).
                for c in iron_document::composition::compositions(store.tree()).into_iter().filter(|c| !c.is_session()) {
                    crate::document_bridge::scaling::twin(&mut store, c);
                }
                continue;
            }
            for src in super::demo::GALLERY {
                let model = {
                    let doc = store.tree();
                    doc.nodes_of_type(iron_document::TypeId::lookup("model").unwrap()).find(|&t| doc.is_live(t)).unwrap()
                };
                let (more, _) = iron_document::edit::transaction(&store, &src.replace("#MODEL", &model.to_string()), "gallery", Actor::System).unwrap();
                store.apply(more).unwrap();
            }
        }
        let plan = iron_document::edit::plan(
            &store,
            r#"<edit><composition id="$c" name="perf" dims="2d"><let id="$n" name="n" value="3"/><rect id="$r" name="r" x="100" y="100" w="150" h="100"/><group id="$g" name="g" repeat.count="{= $n.let.value}"><rect name="cell" x="{= $g.repeat.index * 20}" y="300" w="10" h="10"/></group></composition></edit>"#,
            None,
        )
        .unwrap_or_else(|f| panic!("{}", f.message()));
        store.apply(tx("perf", plan.ops)).unwrap();
        let (c, n, r) = (plan.aliases["$c"], plan.aliases["$n"], plan.aliases["$r"]);
        store.clear_history();
        store.set_observe_all(false);
        store.set_motion(true);
        store.observe(Interest::Region { composition: c, rect: [f64::MIN / 4.0, f64::MIN / 4.0, f64::MAX / 2.0, f64::MAX / 2.0], zoom: 1.0 });
        let mut now = 0.0;
        let mut tick = || {
            now += 1.0 / 60.0;
            now
        };
        for _ in 0..30 {
            let t = tick();
            store.advance(t);
        }
        let p50 = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        // `ONLY=<operation>` times just that one, for a sampling profiler.
        let only = std::env::var("ONLY").ok();
        let time = |store: &mut Store, name: &str, f: &mut dyn FnMut(&mut Store, usize)| {
            if only.as_deref().is_some_and(|o| o != name) {
                return 0.0;
            }
            let mut v = Vec::new();
            for k in 0..frames {
                let s = std::time::Instant::now();
                f(store, k);
                v.push(s.elapsed().as_secs_f64() * 1e3);
            }
            p50(v)
        };
        let x: iron_document::LeafPath = "transform2d.x".parse().unwrap();
        let let_value: iron_document::LeafPath = "let.value".parse().unwrap();
        let idle = time(&mut store, "idle", &mut |s, _| { let t = tick(); s.advance(t); });
        s_begin(&mut store, r);
        let drag = time(&mut store, "drag", &mut |s, k| { s.preview(r, x, Value::Number(100.0 + k as f64)); let t = tick(); s.advance(t); });
        let structural = time(&mut store, "structural", &mut |s, k| { s.preview(n, let_value, Value::Number(if k % 2 == 0 { 4.0 } else { 3.0 })); let t = tick(); s.advance(t); });
        store.cancel_gesture();
        let edit = time(&mut store, "edit", &mut |s, k| { s.apply(tx("x", vec![Op::Set { id: r, path: x, slot: Slot::Const(Value::Number(200.0 + k as f64)) }])).unwrap(); let t = tick(); s.advance(t); });
        let structural_edit = time(&mut store, "structural_edit", &mut |s, k| { s.apply(tx("n", vec![Op::Set { id: n, path: let_value, slot: Slot::Const(Value::Number(if k % 2 == 0 { 4.0 } else { 3.0 })) }])).unwrap(); let t = tick(); s.advance(t); });
        // What still copies or scans the document per event (`EN-10`'s
        // accepted rows): an agent's edit plan, a placement, a theme switch.
        let edit_plan = time(&mut store, "edit plan", &mut |s, k| {
            let xml = format!(r#"<edit><set id="{r}" x="{}"/></edit>"#, 300 + k % 2);
            iron_document::edit::plan(s, &xml, None).unwrap_or_else(|f| panic!("{}", f.message()));
        });
        let theme = time(&mut store, "theme", &mut |s, k| { s.set_theme(k % 2 == 0); let t = tick(); s.advance(t); });
        crate::document_bridge::clock::set(&mut store, &[("loop_in", Value::Number(0.0)), ("loop_out", Value::Number(4.0)), ("playing", Value::Bool(true))]).unwrap();
        let playing = time(&mut store, "playing", &mut |s, _| { let t = tick(); s.advance(t); });
        println!(
            "+{extra} copies, {} live nodes: idle {idle:.3}  drag {drag:.3}  structural preview {structural:.3}  constant edit {edit:.3}  structural edit {structural_edit:.3}  playing {playing:.3}  edit plan {edit_plan:.3}  theme {theme:.3} ms (p50)",
            store.tree().live_nodes().count()
        );
    }
    fn s_begin(store: &mut iron_document::Store, r: iron_document::NodeId) {
        store.begin_gesture(&[r]);
    }
}

/// Baseline (reactive-engine handoff §4.1, task 1): loading the demo
/// document, the demo scene and the showcase as a first visit gets.
/// Ignored; run with
///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin load_demo -- --ignored --nocapture
#[test]
#[ignore]
fn load_demo_time() {
    let text = super::demo::template_snapshot("demo").unwrap();
    let mut times = Vec::new();
    let mut nodes = 0;
    for _ in 0..9 {
        let t = std::time::Instant::now();
        let store = iron_document::Store::load(&text).unwrap();
        times.push(t.elapsed().as_secs_f64() * 1e3);
        nodes = store.tree().live_nodes().count();
    }
    times.sort_by(f64::total_cmp);
    println!("load the demo document: p50 {:.2} ms, min {:.2} ms ({} bytes, {nodes} live nodes)", times[4], times[0], text.len());
}

/// The store's share of a playing frame: the demo document stepped at
/// 60 Hz through the playheads (`Store::set_playhead`, what `clock::advance`
/// calls), optionally with the Fourier page's `t` animated
/// (`FOURIER_CLIP=1`). Ignored; run with
///   cargo test -p ironfell --lib --features native --release --target aarch64-apple-darwin playback_time -- --ignored --nocapture
/// (`SECONDS=n` keeps stepping, for a sampling profiler).
#[test]
#[ignore]
fn playback_time() {
    let text = super::demo::template_snapshot("demo").unwrap();
    let mut store = iron_document::Store::load(&text).unwrap();
    if std::env::var_os("FOURIER_CLIP").is_some() {
        let v = store.view(&iron_document::ViewQuery { connections: Vec::new(), relation: iron_document::ViewRelation::Tree, scope: None, fidelity: iron_document::Fidelity::Full, depth: None, expand: vec![], omit_defaults: false }).unwrap();
        let find = |hay: &str, pat: &str| -> String {
            let at = hay.find(pat).unwrap_or_else(|| panic!("no {pat}"));
            let open = hay[..at].rfind('<').unwrap();
            let id = &hay[open..at];
            id[id.find("id=\"").unwrap() + 4..].split('"').next().unwrap().to_owned()
        };
        let fourier = &v[v.find("name=\"fourier\"").unwrap()..];
        let fc = v[..v.find("name=\"fourier\"").unwrap()].rfind("id=\"").map(|i| v[i + 4..].split('"').next().unwrap().to_owned()).unwrap();
        let sl = find(fourier, "name=\"t slider\"");
        let edit = format!("<edit><clip in=\"{fc}\" id=\"$fc\" name=\"fourier t\" start=\"0\" prop=\"slider.value\"><key t=\"0\" value=\"0\" easing=\"linear\"/><key t=\"2\" value=\"2\" easing=\"linear\"/></clip><link from=\"$fc\" to=\"{sl}\" rel=\"animates\"/></edit>");
        let (tx, _) = iron_document::edit::transaction(&store, &edit, "probe", iron_document::Actor::System).unwrap();
        store.apply(tx).unwrap();
    }
    if std::env::var_os("NO_WAVEPACKET").is_some() {
        let v = store.view(&iron_document::ViewQuery { connections: Vec::new(), relation: iron_document::ViewRelation::Tree, scope: None, fidelity: iron_document::Fidelity::Full, depth: None, expand: vec![], omit_defaults: false }).unwrap();
        let at = v.find("name=\"play t\"").expect("the wave packet's clip");
        let open = v[..at].rfind('<').unwrap();
        let id = v[open..at][v[open..at].find("id=\"").unwrap() + 4..].split('"').next().unwrap().to_owned();
        let (tx, _) = iron_document::edit::transaction(&store, &format!("<edit><delete id=\"{id}\"/></edit>"), "probe", iron_document::Actor::System).unwrap();
        store.apply(tx).unwrap();
    }
    let seconds: f64 = std::env::var("SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(4.0);
    // Every page with clips, its playhead moved together.
    let pages: Vec<iron_document::NodeId> = iron_document::composition::compositions(store.tree()).into_iter().filter(|&c| !store.clips_on(c).is_empty()).collect();
    let set = |store: &mut iron_document::Store, t: f64| {
        for &p in &pages {
            store.set_playhead(p, t);
        }
    };
    let mut times = Vec::new();
    let (start, mut t) = (std::time::Instant::now(), 0.0);
    while start.elapsed().as_secs_f64() < seconds {
        t = (t + 1.0 / 60.0) % 2.0;
        let s = std::time::Instant::now();
        set(&mut store, t);
        let _ = store.take_changes();
        times.push(s.elapsed().as_secs_f64() * 1e3);
    }
    // What one more step re-evaluates and changes, by composition.
    let before = store.reactive().evaluations;
    t = (t + 1.0 / 60.0) % 2.0;
    set(&mut store, t);
    let evaluated = store.reactive().evaluations - before;
    let mut by: std::collections::BTreeMap<String, usize> = Default::default();
    for l in store.take_changes().values {
        let doc = store.tree();
        let comp = iron_document::composition::composition_of(doc, l.node)
            .and_then(|c| doc.get::<iron_document::facet::Name>(c).and_then(|n| n.text.constant()).and_then(|v| v.as_str().map(str::to_owned)))
            .unwrap_or_else(|| "(none)".into());
        *by.entry(comp).or_default() += 1;
    }
    println!("one step: {evaluated} bindings evaluated; values changed by composition: {by:?}");
    let quarter = times.len() / 4;
    let q50 = |v: &[f64]| { let mut v = v.to_vec(); v.sort_by(f64::total_cmp); v[v.len() / 2] };
    println!("p50 by quarter of the run: {:?}", (0..4).map(|i| format!("{:.3}", q50(&times[i * quarter..(i + 1) * quarter]))).collect::<Vec<_>>());
    times.sort_by(f64::total_cmp);
    let p = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    println!(
        "set_playhead step ({} steps, {} live nodes): p50 {:.3} ms, p95 {:.3} ms, mean {:.3} ms, max {:.1} ms, {} over 5 ms",
        times.len(),
        store.tree().live_nodes().count(),
        p(0.5),
        p(0.95),
        mean,
        times[times.len() - 1],
        times.iter().filter(|&&t| t > 5.0).count()
    );
}
