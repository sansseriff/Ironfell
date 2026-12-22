//! The host reference (reactive-engine handoff §4.1, task 6; spec §16.1).
//! The store's differential harness shows whether the store is right; this
//! shows whether the host followed it. A headless Bevy `World` (no window,
//! no GPU) runs the document bridge's own systems, `sync_document` and
//! `prepare_spatial`, step by step through a script, keeping its derived
//! state incrementally as the app does. After every step the same state is
//! rebuilt from scratch from the store (`materialize::reconcile` over every
//! live node, a new spatial scene), and the two must be
//! equal: the drawables, which nodes have entities and what those carry,
//! and the spatial index. Compared by document `NodeId`,
//! geometry and content, never by entity or asset handle.
//!
//!   cargo test -p ironfell --lib --features native --target aarch64-apple-darwin host_reference

use super::materialize::{self, Doc2d, Drawables, MeshAssets, MeshColor, Modes};
use super::*;
use bevy::ecs::system::{RunSystemOnce, SystemId};
use iron_document::{Actor, Value};

/// A headless host: the bridge's resources and systems, nothing drawn.
struct Host {
    world: World,
    systems: Vec<SystemId>,
    steps: usize,
}

fn mesh_world() -> World {
    let mut world = World::new();
    world.init_resource::<Assets<Mesh>>();
    world.init_resource::<Assets<Image>>();
    world.init_resource::<Assets<StandardMaterial>>();
    world.run_system_once(materialize::setup_mesh_assets).expect("mesh assets");
    world
}

/// What the host derives from the store, by node.
#[derive(Debug, PartialEq)]
struct Derived {
    drawables: BTreeMap<NodeId, Doc2d>,
    /// Each node with an entity, and what the entity carries.
    entities: BTreeMap<NodeId, Carried>,
}

/// An entity's document-derived components. Render layers are left out:
/// a composition's layer number is assigned on first use, so a host built
/// in another order numbers them differently, and the composition is
/// compared instead (`InComposition`).
#[derive(Debug, PartialEq)]
struct Carried {
    name: Option<String>,
    composition: Option<Option<NodeId>>,
    doc2d: Option<Doc2d>,
    transform: Option<Transform>,
    global: Option<GlobalTransform>,
    color: Option<MeshColor>,
    visibility: Option<Visibility>,
    mesh_3d: bool,
}

fn derived(world: &World) -> Derived {
    let map = world.resource::<NodeMap>();
    let mut entities = BTreeMap::new();
    for id in map.ids() {
        let e = map.entity(id).expect("mapped");
        let Ok(r) = world.get_entity(e) else {
            entities.insert(id, Carried { name: Some("<despawned>".into()), composition: None, doc2d: None, transform: None, global: None, color: None, visibility: None, mesh_3d: false });
            continue;
        };
        assert_eq!(r.get::<Provenance>().map(|p| p.0), Some(id), "an entity names its node");
        entities.insert(
            id,
            Carried {
                name: r.get::<Name>().map(|n| n.as_str().to_owned()),
                composition: r.get::<InComposition>().map(|c| c.0),
                doc2d: r.get::<Doc2d>().cloned(),
                transform: r.get::<Transform>().copied(),
                global: r.get::<GlobalTransform>().copied(),
                color: r.get::<MeshColor>().copied(),
                visibility: r.get::<Visibility>().copied(),
                mesh_3d: r.contains::<Mesh3d>(),
            },
        );
    }
    Derived {
        drawables: world.resource::<Drawables>().0.iter().map(|(k, v)| (*k, v.clone())).collect(),
        entities,
    }
}

/// The first difference between two `Derived`, named.
fn first_difference(a: &Derived, b: &Derived) -> Option<String> {
    fn map<V: PartialEq + std::fmt::Debug>(what: &str, a: &BTreeMap<NodeId, V>, b: &BTreeMap<NodeId, V>) -> Option<String> {
        for (k, x) in a {
            match b.get(k) {
                None => return Some(format!("{what} {k}: only the incremental host has {x:?}")),
                Some(y) if x != y => return Some(format!("{what} {k}:\n  incremental: {x:?}\n  rebuilt:     {y:?}")),
                _ => {}
            }
        }
        b.iter().find(|(k, _)| !a.contains_key(k)).map(|(k, y)| format!("{what} {k}: only the rebuilt host has {y:?}"))
    }
    map("drawable", &a.drawables, &b.drawables).or_else(|| map("entity", &a.entities, &b.entities))
}

/// The host's state rebuilt from scratch from `store`, in a world of its own.
fn rebuild(store: Store, modes: &Modes) -> (Store, Derived, iron_spatial::Scene) {
    let mut world = mesh_world();
    world.insert_resource(DocumentStore(store));
    world.init_resource::<NodeMap>();
    world.init_resource::<CompositionLayers>();
    world.init_resource::<Drawables>();
    world.insert_resource(Modes { live: modes.live.clone(), shown_3d: modes.shown_3d.clone() });
    world
        .run_system_once(|store: Res<DocumentStore>, mut map: ResMut<NodeMap>, mut layers: ResMut<CompositionLayers>, mut commands: Commands, assets: Res<MeshAssets>, mut drawables: ResMut<Drawables>, modes: Res<Modes>| {
            let all: BTreeSet<NodeId> = store.0.tree().live_nodes().map(|n| n.id).collect();
            materialize::reconcile(&store.0, &all, &all, &mut map, &mut layers, &mut commands, &assets, &mut drawables, &modes);
        })
        .expect("rebuild");
    world.flush();
    let derived = derived(&world);
    let store = world.remove_resource::<DocumentStore>().expect("store").0;
    // A new scene builds from the store alone.
    let mut scene = iron_spatial::Scene::default();
    scene.update(&store, Default::default());
    (store, derived, scene)
}

/// A headless host's world holding `store`: the bridge's resources and its
/// two systems, nothing drawn (also the scaling probe's host, `EN-10`).
/// The bridge's per-frame systems in a world of their own, in the order the
/// app runs them: panel views resolved, the document synced, the spatial
/// scene prepared.
pub(super) fn headless(store: Store) -> (World, Vec<SystemId>) {
    let mut world = mesh_world();
    world.insert_resource(DocumentStore(store));
    world.init_resource::<crate::host_events::HostEvents>();
    world.init_resource::<PendingTransactions>();
    world.init_resource::<HistoryRequests>();
    world.init_resource::<PendingLoad>();
    world.init_resource::<GestureRequests>();
    world.init_resource::<SyncedVersion>();
    world.init_resource::<NodeMap>();
    world.init_resource::<DocumentChanges>();
    world.init_resource::<GeometryRevision>();
    world.init_resource::<CompositionLayers>();
    world.init_resource::<Time>();
    world.init_resource::<DocumentOrigin>();
    world.init_resource::<Drawables>();
    world.init_resource::<Modes>();
    world.init_resource::<ui::UiChanges>();
    world.insert_resource(ClearColor(crate::bevy_app::CANVAS_LIGHT));
    world.init_resource::<LatencyRequested>();
    world.init_resource::<SpatialScene>();
    world.init_resource::<ChangeInbox>();
    world.init_resource::<crate::panels::Panels>();
    world.init_resource::<super::ViewCameras>();
    world.init_resource::<super::PanelViews>();
    world.insert_resource(crate::Dpr(1.0));
    world.init_resource::<crate::SelectionState>();
    world.init_resource::<super::Highlights>();
    let views = world.register_system(super::panel_views::resolve_panel_views);
    let sync = world.register_system(sync_document);
    let spatial = world.register_system(spatial::prepare_spatial);
    let lit = world.register_system(super::highlight::update_highlights);
    (world, vec![views, sync, spatial, lit])
}

/// The web host's code worker, for native tests: runs each code model
/// request in `due` (a `std:plot` kernel, say) through bun
/// (`tests/run-kernels.ts`, as iron_document's tests run them) and answers
/// it the way `engine_api::query_result` does (`motion::take_answer`).
/// Requests to a Model named by a URL are left unanswered. The kernels run on
/// a thread of their own, as the worker runs off the engine's, so what
/// they cost is not counted with the engine's work (`scaling`). Whether an
/// answer was taken.
pub(super) fn answer_code_models(store: &mut Store, due: &[iron_document::query::Request]) -> bool {
    use iron_document::query;
    use std::io::Write;
    let jobs: Vec<(NodeId, u64, String, Value)> = due.iter().filter(|r| query::is_code(&r.model)).map(|r| (r.node, r.seq, r.source.clone(), r.input.clone())).collect();
    if jobs.is_empty() {
        return false;
    }
    let answers: Vec<(NodeId, u64, bool, serde_json::Value)> = std::thread::scope(|s| {
        s.spawn(move || {
            let batch = serde_json::Value::Array(jobs.iter().map(|(_, _, source, input)| serde_json::json!({ "source": source, "input": query::to_plain(input) })).collect());
            let runner = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/run-kernels.ts");
            let mut child = std::process::Command::new("bun").arg(runner).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().expect("bun runs the kernels");
            child.stdin.take().expect("kernel stdin").write_all(batch.to_string().as_bytes()).expect("kernel requests written");
            let out = child.wait_with_output().expect("kernels ran");
            let answers: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
            assert_eq!(answers.len(), jobs.len(), "an answer for every kernel request");
            jobs.into_iter().zip(answers).map(|((node, seq, _, _), mut a)| (node, seq, a["ok"] == true, a["payload"].take())).collect()
        })
        .join()
        .expect("the kernel worker")
    });
    let mut taken = false;
    for (node, seq, ok, payload) in answers {
        taken |= super::motion::take_answer(store, node, seq, ok, payload);
    }
    taken
}

/// One frame of [`headless`]'s systems.
pub(super) fn run_frame(world: &mut World, systems: &[SystemId]) {
    for &s in systems {
        world.run_system(s).expect("a bridge system");
        world.flush();
    }
}

impl Host {
    fn new() -> Host {
        let (world, systems) = headless(Store::new());
        let mut host = Host { world, systems, steps: 0 };
        host.frame("start");
        host
    }

    fn store(&mut self) -> Mut<'_, DocumentStore> {
        self.world.resource_mut::<DocumentStore>()
    }

    fn doc_named(&self, name: &str) -> NodeId {
        let doc = self.world.resource::<DocumentStore>().0.tree();
        doc.live_nodes()
            .find(|n| !n.id.is_expanded() && doc.get::<iron_document::facet::Name>(n.id).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name))
            .unwrap_or_else(|| panic!("no node named {name}"))
            .id
    }

    /// One frame of the bridge, then the comparison with a rebuilt host.
    fn frame(&mut self, step: &str) {
        run_frame(&mut self.world, &self.systems);
        self.steps += 1;
        let incremental = derived(&self.world);
        let store = std::mem::replace(&mut self.store().0, Store::new());
        let modes = { let m = self.world.resource::<Modes>(); Modes { live: m.live.clone(), shown_3d: m.shown_3d.clone() } };
        let (store, rebuilt, scene) = rebuild(store, &modes);
        self.store().0 = store;
        if let Some(d) = first_difference(&incremental, &rebuilt) {
            panic!("host reference: after `{step}` the incremental host differs from a rebuilt one at {d}");
        }
        if let Some(d) = self.world.resource::<SpatialScene>().diff(&scene) {
            panic!("host reference: after `{step}` the spatial scene differs from a rebuilt one at {d}");
        }
    }

    fn apply(&mut self, step: &str, xml: &str) {
        let plan = iron_document::edit::plan(&self.store().0, &format!("<edit>{xml}</edit>"), None).unwrap_or_else(|f| panic!("{step}: {}", f.message()));
        self.world.resource_mut::<PendingTransactions>().push(step, Actor::Human, plan.ops);
        self.frame(step);
    }
}

fn path(s: &str) -> iron_document::LeafPath {
    s.parse().unwrap()
}

/// The fast smoke's document operations as store calls (smoke.txt): the
/// demo loaded, the square dragged in previews and committed, undo, redo,
/// an edit refused whole, the saved text loaded back.
#[test]
fn host_reference_follows_the_smoke() {
    let mut host = Host::new();
    let text = template_snapshot("demo").unwrap();
    host.world.resource_mut::<PendingLoad>().0 = Some(Store::load(&text).unwrap());
    host.frame("load the demo");
    let square = host.doc_named("square");
    let x0 = host.store().0.resolved(square, path("transform2d.x")).and_then(|v| v.as_f64()).unwrap();
    host.store().0.begin_gesture(&[square]);
    for k in 1..=6 {
        let x = x0 + 20.0 * k as f64;
        host.store().0.preview(square, path("transform2d.x"), Value::Number(x));
        host.store().0.preview(square, path("transform2d.y"), Value::Number(420.0 - 13.0 * k as f64));
        host.frame("drag the square");
    }
    host.world.resource_mut::<GestureRequests>().0.push(GestureRequest::Commit("move square".into()));
    host.frame("release");
    host.world.resource_mut::<HistoryRequests>().0.push(HistoryOp::Undo);
    host.frame("undo");
    host.world.resource_mut::<HistoryRequests>().0.push(HistoryOp::Redo);
    host.frame("redo");
    let before = host.store().0.save();
    let refused = iron_document::edit::plan(&host.store().0, r##"<edit><set id="#zz" x="1"/></edit>"##, None);
    if let Ok(plan) = refused {
        host.world.resource_mut::<PendingTransactions>().push("bad", Actor::Human, plan.ops);
    }
    host.frame("a refused edit");
    assert_eq!(host.store().0.save(), before, "nothing applied");
    host.world.resource_mut::<PendingLoad>().0 = Some(Store::load(&before).unwrap());
    host.frame("reload");
    assert_eq!(host.store().0.save(), before);
}

/// Structure that values drive, and structure that ops drive: repeats
/// growing, shrinking and re-keying, a conditional, instances placed and
/// deleted, a plot panned so its ticks come and go, a preview cancelled.
#[test]
fn host_reference_follows_derived_structure() {
    let mut host = Host::new();
    host.apply("sheet", r#"<model name="model"/><composition id="$c" name="sheet" dims="2d"/>"#);
    let c = host.doc_named("sheet");
    host.apply(
        "pieces",
        &format!(
            r#"<let in="{c}" id="$lo" name="lo" value="0"/>
            <group in="{c}" id="$t" name="ticks" repeat.each="{{= range($lo, $lo + 20, 4)}}" repeat.key="{{= t => t}}"><text name="tick" x="{{= $t.repeat.item * 3}}" y="0" content="{{= fmt($t.repeat.item)}}"/></group>
            <let in="{c}" id="$names" name="names" value="{{= list('a', 'b', 'c')}}"/>
            <group in="{c}" id="$rows" name="rows" y="40" repeat.each="{{= $names}}"><rect name="row" x="0" y="{{= $rows.repeat.index * 12}}" w="10" h="10"/></group>
            <let in="{c}" id="$open" name="open" value="false"/>
            <group in="{c}" name="body" when="{{= $open}}"><rect name="panel" w="10" h="10"/></group>
            <place def="std:plot" in="{c}" id="$plot" x="300" y="0" w="300" h="200" xs="0 1 2" ys="{{= $self.xs * 2}}" x_min="0" x_max="2"/>"#
        ),
    );
    let (lo, names, open) = (host.doc_named("lo"), host.doc_named("names"), host.doc_named("open"));
    let set = |host: &mut Host, step: &str, id: NodeId, leaf: &str, slot: iron_document::Slot| {
        host.world.resource_mut::<PendingTransactions>().push(step, Actor::Human, vec![Op::Set { id, path: path(leaf), slot }]);
        host.frame(step);
    };
    let bound = |e: &str| iron_document::Slot::bound(iron_document::Expr::parse(e).unwrap());
    for v in [3.0, 7.5, 12.0, 0.0] {
        set(&mut host, "slide the ticks", lo, "let.value", iron_document::Slot::Const(Value::Number(v)));
    }
    for e in ["list('b', 'c', 'd')", "list('d')", "list(1, 2, 3)", "list()", "list('a', 'b')"] {
        set(&mut host, "change the rows", names, "let.value", bound(e));
    }
    // The same items in another order: copies move, none made or removed.
    set(&mut host, "three rows", names, "let.value", bound("list('a', 'b', 'c')"));
    let rows = host.doc_named("rows");
    let items = |host: &Host| host.world.resource::<DocumentStore>().0.tree().children(rows).to_vec();
    for e in ["list('c', 'a', 'b')", "list('b', 'c', 'a')"] {
        let was = items(&host);
        set(&mut host, "reorder the rows", names, "let.value", bound(e));
        let now = items(&host);
        let sorted = |v: &[NodeId]| {
            let mut v = v.to_vec();
            v.sort();
            v
        };
        assert_eq!(sorted(&was), sorted(&now), "{e}: a reorder makes and removes no copy");
        assert_ne!(was, now, "{e}: the copies move");
    }
    for op in [HistoryOp::Undo, HistoryOp::Undo, HistoryOp::Redo] {
        host.world.resource_mut::<HistoryRequests>().0.push(op);
        host.frame("rows history");
    }
    set(&mut host, "open", open, "let.value", iron_document::Slot::Const(Value::Bool(true)));
    set(&mut host, "close", open, "let.value", iron_document::Slot::Const(Value::Bool(false)));
    // Pan the plot: its ticks come and go outside any transaction.
    let area = {
        let doc = host.world.resource::<DocumentStore>().0.tree();
        let plot = doc.roots().iter().flat_map(|&r| doc.descendants(r)).find(|&d| doc.live(d).is_some_and(|n| n.ty.name() == "use")).unwrap();
        doc.descendants(plot)
            .into_iter()
            .find(|&d| doc.is_live(d) && !iron_document::expand::in_repeat_template(doc, d) && doc.get::<iron_document::facet::Name>(d).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some("plot area"))
            .unwrap()
    };
    for k in 0..12 {
        host.store().0.pointer_action(area, "drag", [-35.0, 0.0, 100.0 - 35.0 * k as f64, 50.0, 0.0]).unwrap();
        host.frame("pan the plot");
    }
    host.world.resource_mut::<GestureRequests>().0.push(GestureRequest::Commit("pan".into()));
    host.frame("commit the pan");
    // A preview, cancelled.
    host.store().0.begin_gesture(&[lo]);
    host.store().0.preview(lo, path("let.value"), Value::Number(9.0));
    host.frame("preview");
    host.world.resource_mut::<GestureRequests>().0.push(GestureRequest::Cancel);
    host.frame("cancel");
    // Instances placed and deleted, and undone.
    host.apply("place", &format!(r#"<place def="std:meter" in="{c}" x="0" y="300"/><place def="std:laser" in="{c}" x="200" y="300"/>"#));
    let plot = host.world.resource::<DocumentStore>().0.tree().children(c).iter().copied().find(|&n| host.world.resource::<DocumentStore>().0.tree().live(n).is_some_and(|x| x.ty.name() == "use")).unwrap();
    // An instance moved to the front of its siblings, its copies with it.
    let front = {
        let doc = host.world.resource::<DocumentStore>().0.tree();
        let first = doc.children(c).iter().filter_map(|&k| doc.live(k)).map(|n| n.order.clone()).min().unwrap();
        iron_document::OrderKey::before(&first)
    };
    host.world.resource_mut::<PendingTransactions>().push("raise the plot", Actor::Human, vec![Op::Reorder { id: plot, order: front }]);
    host.frame("raise the plot");
    host.world.resource_mut::<HistoryRequests>().0.push(HistoryOp::Undo);
    host.frame("undo the raise");
    host.world.resource_mut::<PendingTransactions>().push("delete the plot", Actor::Human, vec![Op::Delete { id: plot }]);
    host.frame("delete the plot");
    for op in [HistoryOp::Undo, HistoryOp::Undo, HistoryOp::Redo] {
        host.world.resource_mut::<HistoryRequests>().0.push(op);
        host.frame("history");
    }
    // A template's structure edited, where another template references it
    // and an instance shows both: only the templates involved and what
    // shows them are indexed again (`EN-10`).
    host.apply(
        "nested definitions",
        &format!(
            r#"<library name="probe library">
              <definition id="$inner" name="inner"><template notation="free"><rect name="inner rect" w="5" h="5"/></template></definition>
              <definition id="$outer" name="outer"><template notation="free"><rect name="outer rect" w="8" h="8"/><use name="ref" instance.def="$inner" instance.mode="linked" notation="free" x="30" y="0"/></template></definition>
            </library>
            <place def="$outer" in="{c}" x="0" y="500"/>"#
        ),
    );
    let inner = {
        let doc = host.world.resource::<DocumentStore>().0.tree();
        let rect = doc.roots().iter().flat_map(|&r| doc.descendants(r)).find(|&d| !d.is_expanded() && doc.get::<iron_document::facet::Name>(d).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some("inner rect")).unwrap();
        doc.live(rect).and_then(|n| n.parent).unwrap()
    };
    let added = host.world.resource::<DocumentStore>().0.authored().next_id();
    let mut size = iron_document::facet::Size::default();
    size.w = iron_document::Slot::Const(Value::Number(40.0));
    size.h = iron_document::Slot::Const(Value::Number(40.0));
    let mut at = iron_document::facet::Transform2d::default();
    at.x = iron_document::Slot::Const(Value::Number(-20.0));
    use iron_document::LeafStruct;
    host.world.resource_mut::<PendingTransactions>().push("grow the inner template", Actor::Human, vec![Op::Create { id: added, ty: iron_document::TypeId::lookup("rect").unwrap(), parent: Some(inner), order: iron_document::OrderKey::first(), facets: vec![at.wrap(), size.wrap()] }]);
    host.frame("grow the inner template");
    host.world.resource_mut::<PendingTransactions>().push("move the added rect", Actor::Human, vec![Op::Set { id: added, path: path("transform2d.x"), slot: iron_document::Slot::Const(Value::Number(60.0)) }]);
    host.frame("move the added rect");
    host.world.resource_mut::<PendingTransactions>().push("shrink the inner template", Actor::Human, vec![Op::Delete { id: added }]);
    host.frame("shrink the inner template");
    for op in [HistoryOp::Undo, HistoryOp::Undo, HistoryOp::Redo] {
        host.world.resource_mut::<HistoryRequests>().0.push(op);
        host.frame("template history");
    }
    assert!(host.steps > 30, "{} steps", host.steps);
}

/// A node changing every frame in a chunk within `CHUNK_MAX` is not cut
/// apart: the cut would regroup its view's tiles, a rebake of everything
/// visible, where drawing the chunk live where it changed costs little.
#[test]
fn a_node_changing_every_frame_in_a_small_chunk_is_left_in_it() {
    use super::chunks::Chunks;
    use super::nest::Home;
    let mut host = Host::new();
    host.apply("sheet", r#"<model name="model"/><composition id="$c" name="sheet" dims="2d"/>"#);
    let c = host.doc_named("sheet");
    host.apply("pieces", &format!(r#"<rect in="{c}" name="back" w="200" h="100"/><rect in="{c}" name="cursor" x="10" w="2" h="100"/><rect in="{c}" name="note" y="200" w="20" h="10"/>"#));
    let cursor = host.doc_named("cursor");
    let home = Home::Composition(c);
    let mut chunks = Chunks::default();
    chunks.partition(&host.world.resource::<DocumentStore>().0, host.world.resource::<Drawables>(), home);
    let only = BTreeSet::from([cursor]);
    host.store().0.begin_gesture(&[cursor]);
    for k in 1..=8 {
        host.store().0.preview(cursor, path("transform2d.x"), Value::Number(10.0 + 5.0 * k as f64));
        host.frame("move the cursor");
        let doc = host.world.resource::<DocumentStore>().0.tree();
        let warmed = chunks.heat(doc, host.world.resource::<Drawables>(), k as f64 * 0.016, &only, &|_| None);
        assert!(warmed.is_empty(), "frame {k}: nothing to cut again");
    }
    assert!(chunks.hot.is_empty(), "the cursor stays in its small chunk");
    assert_eq!(chunks.homes[&home].chunks.len(), 1);
}

/// A node that changes frame after frame (`Chunks::heat`) is cut into a
/// chunk of its own, even inside a clipped group, the still nodes around it
/// keep their recordings across the cut, and once it has been still a while
/// the group is drawn whole again.
#[test]
fn a_node_changing_every_frame_is_cut_apart_from_still_ones() {
    use super::chunks::{Chunks, Place};
    use crate::vector::Recorded;
    use std::sync::Arc;
    use super::nest::Home;
    let mut host = Host::new();
    host.apply("sheet", r#"<model name="model"/><composition id="$c" name="sheet" dims="2d"/>"#);
    let c = host.doc_named("sheet");
    host.apply(
        "pieces",
        &format!(
            r#"<text in="{c}" name="title" x="0" y="0" content="title"/>
            <group in="{c}" id="$a" name="area" x="20" y="40" group_clip.w="200" group_clip.h="100">
              <rect name="back" w="200" h="100"/>
              <path name="curve" d="M0 0 L50 50 L100 0"/>
              <rect name="cursor" x="10" w="2" h="100"/>
              <group name="dots" repeat.count="300"><rect w="1" h="1"/></group>
            </group>
            <rect in="{c}" name="note" x="0" y="200" w="20" h="10"/>
            <place def="std:meter" in="$a" x="120" y="10"/>
            <place def="std:meter" in="{c}" x="300" y="200"/>"#
        ),
    );
    let (area, back, curve, cursor) = (host.doc_named("area"), host.doc_named("back"), host.doc_named("curve"), host.doc_named("cursor"));
    let home = Home::Composition(c);
    let mut chunks = Chunks::default();
    let cut = |host: &Host, chunks: &mut Chunks| chunks.partition(&host.world.resource::<DocumentStore>().0, host.world.resource::<Drawables>(), home);
    cut(&host, &mut chunks);
    // Clipped, the group is drawn whole however large: one chunk, over
    // CHUNK_MAX with its dots, so a hot child is worth cutting apart.
    assert!(matches!(chunks.chunk_of(home, area), Some(Place::Chunk(_))), "cold, the clipped group is one chunk");
    let only = BTreeSet::from([cursor]);
    let mut warmed = BTreeSet::new();
    host.store().0.begin_gesture(&[cursor]);
    for k in 1..=4 {
        let x = 10.0 + 5.0 * k as f64;
        host.store().0.preview(cursor, path("transform2d.x"), Value::Number(x));
        host.frame("move the cursor");
        let doc = host.world.resource::<DocumentStore>().0.tree();
        warmed = chunks.heat(doc, host.world.resource::<Drawables>(), k as f64 * 0.016, &only, &|_| None);
    }
    assert_eq!(warmed, BTreeSet::from([home]), "the cursor's home is cut again once it is hot");
    assert!(chunks.hot.contains(&cursor));
    cut(&host, &mut chunks);
    let part = &chunks.homes[&home];
    assert!(matches!(chunks.chunk_of(home, area), Some(Place::Split(_))), "the clipped group splits round its hot child");
    let Some(Place::Chunk(i)) = chunks.chunk_of(home, cursor) else { panic!("the cursor is in one chunk") };
    assert_eq!(part.chunks[i].roots, vec![cursor], "the cursor has a chunk of its own");
    let Some(Place::Chunk(j)) = chunks.chunk_of(home, back) else { panic!("back is in one chunk") };
    assert!(matches!(chunks.chunk_of(home, curve), Some(Place::Chunk(k)) if k == j), "the still children share a chunk");
    // Every piece is recorded under the group's clip, and an instance under
    // it draws as an ordinary chunk: its shared runs could not carry it.
    let Some(Place::Split(range)) = chunks.chunk_of(home, area) else { unreachable!() };
    assert!(part.chunks[range.clone()].iter().all(|c| c.clips == vec![area] && c.runs.is_empty()), "pieces under the clip, no instance runs");
    assert!(part.chunks.iter().any(|c| !c.runs.is_empty() && c.clips.is_empty()), "the meter outside the clip keeps its runs");
    // Recordings carry over a cut that gives the same roots.
    let dummy = Arc::new(Recorded::record(|_| {}));
    for chunk in &mut chunks.homes.get_mut(&home).unwrap().chunks {
        chunk.recorded = Some(dummy.clone());
    }
    cut(&host, &mut chunks);
    assert!(chunks.homes[&home].chunks.iter().all(|c| c.recorded.as_ref().is_some_and(|r| Arc::ptr_eq(r, &dummy))), "the same cut keeps every recording");
    // Still for a while: cold again, and the group whole.
    let doc = host.world.resource::<DocumentStore>().0.tree();
    let cooled = chunks.heat(doc, host.world.resource::<Drawables>(), 10.0, &BTreeSet::new(), &|_| None);
    assert_eq!(cooled, BTreeSet::from([home]));
    assert!(chunks.hot.is_empty());
    cut(&host, &mut chunks);
    assert!(matches!(chunks.chunk_of(home, area), Some(Place::Chunk(_))), "cold again, the group is whole");
}

/// A move or a recolour keeps an indexed mesh's handle, and writes its
/// whole pose (the `Transform`, which `CurrentVolume` follows); a change to
/// its geometry, an undo included, builds a new mesh.
#[test]
fn an_indexed_mesh_is_rebuilt_only_when_its_geometry_changes() {
    use iron_document::{Dim, Slot};
    let mut host = Host::new();
    host.apply("space", r#"<model name="model"/><composition id="$c" name="space" dims="3d"><mesh name="m"/></composition>"#);
    let m = host.doc_named("m");
    let set = |host: &mut Host, leaf: &str, value: Value| {
        host.world.resource_mut::<PendingTransactions>().push(leaf, Actor::Human, vec![Op::Set { id: m, path: path(leaf), slot: Slot::Const(value) }]);
        host.frame(leaf);
    };
    let triangle = |z: f64| {
        let series = |data: Vec<f64>| Value::series(data, Dim::NONE);
        Value::record("geometry", [("positions", series(vec![0.0, 0.0, z, 1.0, 0.0, z, 0.0, 1.0, z])), ("indices", series(vec![0.0, 1.0, 2.0]))])
    };
    let mesh = |host: &Host| {
        let e = host.world.resource::<NodeMap>().entity(m).expect("a mesh entity");
        let handle = host.world.get::<Mesh3d>(e).expect("a mesh").0.clone();
        let z = match host.world.resource::<Assets<Mesh>>().get(&handle).and_then(|mesh| mesh.attribute(Mesh::ATTRIBUTE_POSITION)) {
            Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) => p[0][2],
            _ => f32::NAN,
        };
        (handle, z, host.world.get::<Transform>(e).expect("a pose").translation)
    };
    set(&mut host, "mesh.asset", Value::Str("indexed".into()));
    set(&mut host, "mesh.geometry", triangle(0.0));
    let (first, z, _) = mesh(&host);
    assert_eq!(z, 0.0, "the indexed mesh is built");
    set(&mut host, "fill.color", Value::Color([1.0, 0.0, 0.0, 1.0]));
    set(&mut host, "transform3d.pos", Value::Vec3([2.0, 0.0, 0.0]));
    let (handle, _, at) = mesh(&host);
    assert_eq!(handle, first, "a recolour or a move keeps the mesh");
    assert_eq!(at, Vec3::new(2.0, 0.0, 0.0), "the move reaches the Transform");
    set(&mut host, "mesh.geometry", triangle(1.0));
    let (second, z, _) = mesh(&host);
    assert!(second != first && z == 1.0, "new geometry builds a new mesh");
    host.world.resource_mut::<HistoryRequests>().0.push(HistoryOp::Undo);
    host.frame("undo");
    let (third, z, _) = mesh(&host);
    assert!(third != second && z == 0.0, "undo builds the old geometry again");
}
