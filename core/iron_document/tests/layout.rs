//! Layout on groups (plans/specs/layout-and-tables.md §7, phase 1): a stack
//! reflows when content grows, its placements are published and never
//! stored, undo restores, and a laid-out position cannot be dragged.

use iron_document::facet::{Font, Layout, LayoutItem, Size, Text, Transform2d};
use iron_document::*;
use std::sync::OnceLock;

fn ty(name: &str) -> TypeId {
    TypeId::lookup(name).unwrap()
}

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

fn path(s: &str) -> LeafPath {
    s.parse().unwrap()
}

fn n(v: f64) -> Slot {
    Slot::Const(Value::Number(v))
}

fn e(s: &str) -> Slot {
    Slot::Const(Value::Enum(s.into()))
}

fn inter() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/fonts/Inter.ttf")).unwrap();
        iron_text::engine().register(bytes);
    });
}

fn at(x: f64, y: f64) -> Facet {
    let mut t = Transform2d::default();
    t.x = n(x);
    t.y = n(y);
    t.wrap()
}

fn words(s: &str) -> Facet {
    let mut t = Text::default();
    t.content = Slot::Const(Value::Str(s.into()));
    t.wrap()
}

fn num(store: &Store, id: NodeId, leaf: &str) -> f64 {
    store.resolved(id, path(leaf)).and_then(|v| v.as_f64()).unwrap()
}

/// A group at (100, 50) laid out by `layout`, holding `kids` (type, facets).
fn group(store: &mut Store, layout: Layout, kids: Vec<(&str, Vec<Facet>)>) -> (NodeId, Vec<NodeId>) {
    let page = crate::page::page_of(store);
    let ids = store.authored().next_ids(1 + kids.len());
    let mut ops = vec![Op::Create { id: ids[0], ty: ty("group"), parent: Some(page), order: OrderKey::first(), facets: vec![at(100.0, 50.0), layout.wrap()] }];
    let mut order = OrderKey::first();
    for (i, (t, facets)) in kids.into_iter().enumerate() {
        ops.push(Op::Create { id: ids[i + 1], ty: ty(t), parent: Some(ids[0]), order: order.clone(), facets });
        order = OrderKey::after(&order);
    }
    store.apply(tx("group", ops)).unwrap();
    (ids[0], ids[1..].to_vec())
}

fn stack(gap: f64, pad: f64) -> Layout {
    Layout { mode: e("stack_y"), gap: n(gap), pad_t: n(pad), pad_r: n(pad), pad_b: n(pad), pad_l: n(pad), ..Layout::default() }
}

fn text(s: &str) -> (&'static str, Vec<Facet>) {
    ("text", vec![at(0.0, 0.0), words(s), Font::default().wrap()])
}

#[test]
fn a_stack_reflows_when_content_grows_and_stores_nothing() {
    inter();
    let mut store = Store::new();
    let (g, kids) = group(&mut store, stack(10.0, 20.0), vec![text("Title"), text("Body"), text("Footer")]);
    let line = store.local_bounds(kids[0]).unwrap().geometry.height();
    // Padding, then each line and the gap.
    assert_eq!(num(&store, kids[0], "transform2d.y"), 20.0);
    assert_eq!(num(&store, kids[1], "transform2d.y"), 20.0 + line + 10.0);
    let footer = num(&store, kids[2], "transform2d.y");
    assert!((footer - (20.0 + 2.0 * (line + 10.0))).abs() < 1e-6);
    assert_eq!(num(&store, kids[2], "transform2d.x"), 20.0);
    // The group hugs: padding on both sides around three lines and two gaps.
    assert!((num(&store, g, "size.h") - (40.0 + 3.0 * line + 20.0)).abs() < 1e-6);

    // The body grows to two lines: the footer moves down one line, with no
    // authored change to it.
    store.apply(tx("grow", vec![Op::Set { id: kids[1], path: path("text.content"), slot: Slot::Const(Value::Str("Body\nmore".into())) }])).unwrap();
    let grown = num(&store, kids[2], "transform2d.y");
    assert!((grown - footer - line).abs() < 0.5, "{footer} -> {grown}");
    assert_eq!(store.tree().leaf(kids[2], path("transform2d.y")).and_then(|s| s.constant()).cloned(), Some(Value::Number(0.0)));

    // Undo restores the footer's place.
    store.undo(0).unwrap().unwrap();
    assert!((num(&store, kids[2], "transform2d.y") - footer).abs() < 1e-6);

    // Saving writes the authored positions only, and no published size.
    let saved = store.save();
    let reloaded = Store::load(&saved).unwrap();
    assert_eq!(reloaded.tree().leaf(kids[2], path("transform2d.y")).and_then(|s| s.constant()).cloned(), Some(Value::Number(0.0)));
    assert!(reloaded.tree().facet(g, FacetKind::Size).is_none());
    // And the reloaded store lays out again.
    assert!((num(&reloaded, kids[2], "transform2d.y") - footer).abs() < 1e-6);
}

#[test]
fn a_laid_out_position_is_locked() {
    inter();
    let mut store = Store::new();
    let (_, kids) = group(&mut store, stack(0.0, 0.0), vec![text("A"), text("B")]);
    match store.handle(kids[1], path("transform2d.y")) {
        Handle::Locked(why) => assert!(why.contains("layout"), "{why}"),
        h => panic!("expected locked, got {h:?}"),
    }
    // An absolute child keeps its own position and leaves the flow.
    let mut abs = LayoutItem::default();
    abs.absolute = Slot::Const(Value::Bool(true));
    store.apply(tx("absolute", vec![Op::AddFacet { id: kids[0], facet: abs.wrap() }])).unwrap();
    assert_eq!(num(&store, kids[1], "transform2d.y"), 0.0);
    assert!(!store.handle(kids[0], path("transform2d.y")).is_locked());
}

#[test]
fn a_grid_places_rects_and_fill_takes_the_cell() {
    let mut store = Store::new();
    let rect = |w: f64, h: f64, extra: Option<Facet>| {
        let mut s = Size::default();
        s.w = n(w);
        s.h = n(h);
        let mut f = vec![at(0.0, 0.0), s.wrap()];
        f.extend(extra);
        ("rect", f)
    };
    let mut fill = LayoutItem::default();
    fill.w = e("fill");
    let grid = Layout { mode: e("grid"), columns: Slot::Const(Value::Str("auto 50".into())), gap: n(4.0), row_gap: n(6.0), ..Layout::default() };
    let (g, kids) = group(&mut store, grid, vec![rect(30.0, 10.0, None), rect(20.0, 20.0, None), rect(10.0, 10.0, Some(fill.wrap())), rect(10.0, 10.0, None)]);
    // Column 1 is as wide as its widest rect (30); column 2 is 50, after a gap of 4.
    assert_eq!(num(&store, kids[1], "transform2d.x"), 34.0);
    // Row 1 is 20 high (the second rect); row 2 starts after the row gap.
    assert_eq!(num(&store, kids[2], "transform2d.y"), 26.0);
    // The fill rect takes its column's width; the fixed one keeps its own.
    assert_eq!(num(&store, kids[2], "size.w"), 30.0);
    assert_eq!(num(&store, kids[3], "size.w"), 10.0);
    assert_eq!((num(&store, g, "size.w"), num(&store, g, "size.h")), (84.0, 36.0));
}

#[test]
fn text_in_a_fixed_width_stack_wraps() {
    inter();
    let mut store = Store::new();
    let page = crate::page::page(&mut store);
    let mut layout = stack(0.0, 0.0);
    layout.sizing_w = e("fixed");
    let ids = store.authored().next_ids(2);
    let mut size = Size::default();
    size.w = n(80.0);
    let mut fill = LayoutItem::default();
    fill.w = e("fill");
    store
        .apply(tx(
            "card",
            vec![
                Op::Create { id: ids[0], ty: ty("group"), parent: Some(page), order: OrderKey::first(), facets: vec![at(0.0, 0.0), layout.wrap(), size.wrap()] },
                Op::Create { id: ids[1], ty: ty("text"), parent: Some(ids[0]), order: OrderKey::first(), facets: vec![at(0.0, 0.0), words("several words that cannot fit on one line"), Font::default().wrap(), fill.wrap()] },
            ],
        ))
        .unwrap();
    assert_eq!(num(&store, ids[1], "size.w"), 80.0);
    assert_eq!(store.resolved(ids[1], path("text.sizing")), Some(Value::Enum("auto_height".into())));
    let b = store.local_bounds(ids[1]).unwrap().geometry;
    assert_eq!(b.width(), 80.0);
    assert!(b.height() > 60.0, "wrapped: {b:?}");
}

/// A layout gives a text its box, whichever point of it is its place.
#[test]
fn a_text_placed_by_a_point_fills_the_same_box() {
    inter();
    let boxes = |points: &str| {
        let mut store = Store::new();
        let (tx, _) = iron_document::edit::transaction(
            &store,
            &format!(r##"<edit><composition id="$c" name="C" dims="2d"/>
              <group in="$c" x="0" y="0" layout.mode="stack_y" layout.gap="5" layout.sizing_w="fixed" size.w="80">
                <text content="a" {points}/><text content="several words that cannot fit" layout_item.w="fill" {points}/><text content="last" {points}/>
              </group></edit>"##),
            "test",
            Actor::Human,
        )
        .unwrap();
        let ids: Vec<NodeId> = tx.ops.iter().filter_map(|o| match o { Op::Create { id, ty, .. } if ty.name() == "text" => Some(*id), _ => None }).collect();
        store.apply(tx).unwrap();
        ids.iter().map(|&id| kurbo::Affine::new(store.local_affine(id).0).transform_rect_bbox(store.local_bounds(id).unwrap().geometry)).collect::<Vec<_>>()
    };
    let plain = boxes("");
    assert!(plain[1].height() > plain[0].height() * 2.0, "wrapped: {plain:?}");
    for points in [r#"text.anchor="middle" text.baseline="middle""#, r#"text.anchor="end" text.baseline="alphabetic""#, r#"text.baseline="bottom""#] {
        for (a, b) in plain.iter().zip(boxes(points)) {
            assert!((a.origin() - b.origin()).hypot() < 1e-6 && (a.size() - b.size()).to_vec2().hypot() < 1e-6, "{points}: {a:?} {b:?}");
        }
    }
}

/// A text a layout makes taller is placed by where its line then stands.
#[test]
fn a_text_placed_by_its_line_fills_the_box_it_is_given() {
    iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/fonts/Inter.ttf")).unwrap());
    for valign in ["top", "middle", "bottom"] {
        for point in ["top", "middle", "bottom", "alphabetic", "capitals"] {
            let mut store = Store::new();
            let xml = format!(r#"<edit><composition id="$c" name="C" dims="2d"/><group in="$c" x="0" y="0" layout.mode="stack_y" layout.sizing_w="fixed" layout.sizing_h="fixed" size.w="160" size.h="120">
                <text id="$r" content="A" font.valign="{valign}" layout_item.h="fill" text.baseline="{point}"/></group></edit>"#);
            let plan = iron_document::edit::plan(&store, &xml, None).unwrap_or_else(|f| panic!("{}", f.message()));
            let id = plan.aliases["$r"];
            store.apply(tx("text", plan.ops)).unwrap();
            let r = store.extent(id).unwrap();
            assert!(r.y0.abs() < 1e-6 && (r.y1 - 120.0).abs() < 1e-6, "{valign} {point}: {r:?}");
        }
    }
}

#[test]
fn add_auto_layout_keeps_the_arrangement_it_was_given() {
    let mut store = Store::new();
    let page = crate::page::page(&mut store);
    let ids = store.authored().next_ids(4);
    let comp = ids[0];
    let mut ops = vec![Op::Create { id: comp, ty: ty("group"), parent: Some(page), order: OrderKey::first(), facets: vec![] }];
    // Three 40-wide rects, 10 apart, top-aligned at y = 30, created out of
    // their left-to-right order.
    let mut order = OrderKey::first();
    for (i, x) in [(1, 150.0), (2, 50.0), (3, 100.0)] {
        let mut s = Size::default();
        s.w = n(40.0);
        s.h = n(20.0);
        ops.push(Op::Create { id: ids[i], ty: ty("rect"), parent: Some(comp), order: order.clone(), facets: vec![at(x, 30.0), s.wrap()] });
        order = OrderKey::after(&order);
    }
    store.apply(tx("rects", ops)).unwrap();
    let world = |store: &Store, id: NodeId| store.world_affine(id).translation();
    let before: Vec<[f64; 2]> = ids[1..].iter().map(|&r| world(&store, r)).collect();
    let extent = |n: NodeId| store.extent(n);
    let (ops, g) = iron_document::layout::add_ops(store.tree(), &extent, &ids[1..]).unwrap();
    store.apply(tx("add auto layout", ops)).unwrap();
    assert_eq!(store.resolved(g, path("layout.mode")), Some(Value::Enum("stack_x".into())));
    assert_eq!(num(&store, g, "layout.gap"), 10.0);
    // Ordered as they sit, and nothing moved.
    assert_eq!(*store.tree().children(g), [ids[2], ids[3], ids[1]]);
    for (r, b) in ids[1..].iter().zip(&before) {
        assert_eq!(&world(&store, *r), b);
    }
}

/// A repeat whose count reads a width that layout decides follows it at
/// once: at load, after a transaction and on each drag frame, not one step
/// behind (reactive-engine.md §17's phase 5 exit; handoff §4.10, RE-5.4).
#[test]
fn a_repeat_counting_a_laid_out_width_follows_it_at_once() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$row" name="row" x="0" y="0" size.w="300" size.h="40" layout.mode="stack_x" layout.sizing_w="fixed" layout.sizing_h="fixed">
        <rect id="$slot" name="slot" w="10" h="10" layout_item.w="fill"/>
      </group>
      <group id="$many" name="many" y="100" repeat.count="{= floor($slot.size.w / 50)}"><rect x="{= $many.repeat.index * 20}" w="5" h="5"/></group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (row, slot, many) = (plan.aliases["$row"], plan.aliases["$slot"], plan.aliases["$many"]);
    store.apply(tx("probe", plan.ops)).unwrap();
    let items = |s: &Store| s.tree().children(many).iter().filter(|c| c.is_item_scope() && s.tree().is_live(**c)).count();
    let want = |s: &Store| (num(s, slot, "size.w") / 50.0).floor() as usize;
    assert_eq!((num(&store, slot, "size.w"), items(&store)), (300.0, 6), "at load");
    store.advance(0.1);
    assert_eq!(items(&store), 6);
    store.apply(tx("wider", vec![Op::Set { id: row, path: path("size.w"), slot: n(500.0) }])).unwrap();
    assert_eq!(items(&store), want(&store), "after a transaction");
    for w in [200.0, 400.0, 250.0] {
        store.preview(row, path("size.w"), Value::Number(w));
        assert_eq!(items(&store), want(&store), "on a drag frame at {w}");
    }
    assert!(store.problems().iter().all(|p| p.kind != "feedback"), "{:?}", store.problems());
}

/// A count that reads its own items' layout never rests: it is a problem on
/// the repeat, and the store goes on (decision D6).
#[test]
fn a_count_that_reads_its_own_items_layout_is_a_problem() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$many" name="many" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_x" repeat.count="{= floor($many.size.w / 10) + 1}"><rect w="10" h="5"/></group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let many = plan.aliases["$many"];
    store.apply(tx("feedback", plan.ops)).unwrap();
    assert!(store.problems().iter().any(|p| p.kind == "feedback" && p.node == many), "{:?}", store.problems());
    // Layout runs in the settle's passes (handoff §4.10, RE-5.6): it stops
    // after a few changes in each derivation (a pipeline derives at most
    // six times), not at repeat.max.
    let items = store.tree().children(many).iter().filter(|c| c.is_item_scope() && store.tree().is_live(**c)).count();
    assert!(items <= 2 + 6 * 5, "{items} items");
}

/// A container inside a plain group inside another: the outer run reads the
/// inner one's placements through the group's bounds, in the same call
/// (reactive-engine handoff §4.10, RE-5.4 step 2).
#[test]
fn an_outer_layout_reads_a_nested_one_through_a_plain_group_at_once() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$outer" name="outer" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_x">
        <rect name="first" w="10" h="10"/>
        <group id="$plain" name="plain">
          <group id="$inner" name="inner" size.w="10" size.h="10" layout.mode="stack_x">
            <rect id="$grow" name="grow" w="10" h="10"/><rect name="second" w="10" h="10"/>
          </group>
        </group>
        <rect id="$after" name="after" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (grow, after) = (plan.aliases["$grow"], plan.aliases["$after"]);
    store.apply(tx("nested", plan.ops)).unwrap();
    assert_eq!(num(&store, after, "transform2d.x"), 30.0, "first 10, then the inner pair's 20");
    store.apply(tx("wider", vec![Op::Set { id: grow, path: path("size.w"), slot: n(50.0) }])).unwrap();
    assert_eq!(num(&store, after, "transform2d.x"), 70.0, "the inner pair is 60 wide now");
}

/// A container's gap bound to another's laid-out width follows it in the same
/// call, not the next (reactive-engine handoff §4.10, RE-5.4 step 2).
#[test]
fn a_layout_reading_a_binding_over_another_layout_follows_it_at_once() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$a" name="a" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_x">
        <rect id="$grow" name="grow" w="10" h="10"/>
      </group>
      <group id="$b" name="b" x="0" y="100" size.w="10" size.h="10" layout.mode="stack_x" layout.gap="{= $a.size.w}">
        <rect name="one" w="10" h="10"/><rect id="$two" name="two" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (grow, two) = (plan.aliases["$grow"], plan.aliases["$two"]);
    store.apply(tx("chain", plan.ops)).unwrap();
    assert_eq!(num(&store, two, "transform2d.x"), 20.0, "one's 10, then a gap of a's 10");
    store.apply(tx("wider", vec![Op::Set { id: grow, path: path("size.w"), slot: n(40.0) }])).unwrap();
    assert_eq!(num(&store, two, "transform2d.x"), 50.0, "a gap of a's 40 now");
}

/// Each structural root is a layout native (reactive-engine handoff §4.10,
/// RE-5.4): an edit in one container lays out that one, and no other.
#[test]
fn an_edit_in_one_container_lays_out_no_other() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$a" name="a" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_x">
        <rect id="$grow" name="grow" w="10" h="10"/><rect id="$next" name="next" w="10" h="10"/>
      </group>
      <group id="$b" name="b" x="0" y="100" size.w="10" size.h="10" layout.mode="stack_x">
        <rect name="one" w="10" h="10"/><rect id="$two" name="two" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (grow, next, two) = (plan.aliases["$grow"], plan.aliases["$next"], plan.aliases["$two"]);
    store.apply(tx("two rows", plan.ops)).unwrap();
    let runs = |s: &Store, n: NodeId| s.reactive().native_runs(Leaf { node: n, path: path("transform2d.x") }).expect("laid out by a native");
    let (a0, b0) = (runs(&store, next), runs(&store, two));
    store.apply(tx("wider", vec![Op::Set { id: grow, path: path("size.w"), slot: n(40.0) }])).unwrap();
    assert_eq!(num(&store, next, "transform2d.x"), 40.0);
    assert!(runs(&store, next) > a0, "the edited container laid out");
    assert_eq!(runs(&store, two), b0, "the other did not");
}

/// A contained box (`layout.contain = both`, reactive-engine.md §9.2) takes
/// no size from what is in it, so a repeat inside it may count by its
/// width: it follows the box as its row is resized, and is no feedback.
#[test]
fn a_repeat_inside_a_contained_box_counts_by_its_width() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$row" name="row" x="0" y="0" size.w="300" size.h="40" layout.mode="stack_x" layout.sizing_w="fixed" layout.sizing_h="fixed">
        <group id="$box" name="box" size.w="10" size.h="40" layout.mode="stack_x" layout.contain="both" layout_item.w="fill">
          <group id="$many" name="many" repeat.count="{= floor($box.size.w / 50)}"><rect x="{= $many.repeat.index * 50}" w="40" h="10"/></group>
        </group>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (row, boxed, many) = (plan.aliases["$row"], plan.aliases["$box"], plan.aliases["$many"]);
    store.apply(tx("contained", plan.ops)).unwrap();
    let items = |s: &Store| s.tree().children(many).iter().filter(|c| c.is_item_scope() && s.tree().is_live(**c)).count();
    assert_eq!((num(&store, boxed, "size.w"), items(&store)), (300.0, 6));
    for w in [500.0, 200.0, 420.0] {
        store.apply(tx("resize", vec![Op::Set { id: row, path: path("size.w"), slot: n(w) }])).unwrap();
        assert_eq!(num(&store, boxed, "size.w"), w, "the box takes the row's width, not its content's");
        assert_eq!(items(&store), (w / 50.0).floor() as usize);
    }
    assert!(store.problems().iter().all(|p| p.kind != "feedback"), "{:?}", store.problems());
}

/// A contained group that hugs is sized as if empty: its padding.
#[test]
fn a_contained_hugging_group_is_sized_as_if_empty() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$row" name="row" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_x">
        <group id="$box" name="box" size.w="10" size.h="10" layout.mode="stack_x" layout.contain="both" layout.pad_l="4" layout.pad_r="6">
          <rect w="100" h="20"/>
        </group>
        <rect id="$after" name="after" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (boxed, after) = (plan.aliases["$box"], plan.aliases["$after"]);
    store.apply(tx("contained", plan.ops)).unwrap();
    assert_eq!(num(&store, boxed, "size.w"), 10.0);
    assert_eq!(num(&store, after, "transform2d.x"), 10.0);
}

/// A leaf a layout may write but does not (a fixed width) is no edge to it:
/// a stack's gap bound to its own fixed width is no cycle.
#[test]
fn a_fixed_stacks_gap_may_read_its_own_width() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$g" name="g" x="0" y="0" size.w="300" size.h="10" layout.mode="stack_x" layout.sizing_w="fixed" layout.gap="{= $g.size.w / 10}">
        <rect name="a" w="10" h="10"/><rect id="$b" name="b" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let b = plan.aliases["$b"];
    store.apply(tx("gap", plan.ops)).unwrap();
    assert!(store.problems().is_empty(), "{:?}", store.problems());
    assert_eq!(num(&store, b, "transform2d.x"), 40.0, "a's 10, then a gap of 300 / 10");
}

/// A repeat whose items' values (not their number) follow a layout reaches
/// a second layout reading them in the same call.
#[test]
fn a_layout_reading_a_repeats_value_over_another_layout_follows_it_at_once() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$a" name="a" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_x"><rect id="$r" name="r" w="10" h="10"/></group>
      <group id="$many" name="many" y="50" repeat.each="{= list($a.size.w)}"><rect w="1" h="1"/></group>
      <group id="$b" name="b" x="0" y="100" size.w="10" size.h="10" layout.mode="stack_x" layout.gap="{= $many.repeat.item}">
        <rect name="one" w="10" h="10"/><rect id="$two" name="two" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (r, two) = (plan.aliases["$r"], plan.aliases["$two"]);
    store.apply(tx("chain", plan.ops)).unwrap();
    assert_eq!(num(&store, two, "transform2d.x"), 20.0);
    store.preview(r, path("size.w"), Value::Number(40.0));
    assert_eq!(num(&store, two, "transform2d.x"), 50.0, "a gap of a's 40, before the preview returns");
}

/// A contained box that is fixed and fills lays out its interior at the
/// size its parent gave it.
#[test]
fn a_contained_box_that_fills_lays_out_its_interior_at_its_allocation() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$row" name="row" x="0" y="0" size.w="300" size.h="40" layout.mode="stack_x" layout.sizing_w="fixed" layout.sizing_h="fixed">
        <group id="$box" name="box" size.w="40" size.h="40" layout.mode="stack_x" layout.sizing_w="fixed" layout.contain="both" layout_item.w="fill">
          <rect id="$inner" name="inner" w="10" h="10" layout_item.w="fill"/>
        </group>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (boxed, inner) = (plan.aliases["$box"], plan.aliases["$inner"]);
    store.apply(tx("contained", plan.ops)).unwrap();
    assert_eq!(num(&store, boxed, "size.w"), 300.0);
    assert_eq!(num(&store, inner, "size.w"), 300.0, "the interior fills the box as allocated");
}

/// Motion turned off mid-glide puts what is in flight at its target.
#[test]
fn turning_motion_off_mid_glide_lands_the_items() {
    let mut store = Store::new();
    store.set_motion(true);
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$g" name="g" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_y">
        <rect id="$a" name="a" w="10" h="10"/><rect id="$b" name="b" w="10" h="10"/><rect id="$c" name="c" w="10" h="10"/>
      </group>
      <rect id="$lone" name="lone" x="100" y="0" w="10" h="10"/>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (a, c, lone) = (plan.aliases["$a"], plan.aliases["$c"], plan.aliases["$lone"]);
    store.apply(tx("stack", plan.ops)).unwrap();
    store.advance_motion(0.0);
    let first = store.tree().live(a).unwrap().order.clone();
    store.apply(tx("reorder", vec![Op::Reorder { id: c, order: OrderKey::before(&first) }])).unwrap();
    store.advance_motion(0.08);
    store.set_motion(false);
    // At the next layout, they land.
    store.apply(tx("unrelated", vec![Op::Set { id: lone, path: path("size.w"), slot: n(20.0) }])).unwrap();
    assert_eq!((num(&store, a, "transform2d.y"), num(&store, c, "transform2d.y")), (10.0, 0.0));
}

/// A transaction refused mid-drag sets the drag's previews aside and puts
/// them back: a sibling gliding to where the drag puts it goes on as it was,
/// not from where it is drawn (handoff §4.10, RE-5.6's council).
#[test]
fn a_refused_edit_mid_drag_does_not_restart_a_glide() {
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$g" name="g" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_x">
        <rect id="$a" name="a" w="10" h="10"/><rect id="$b" name="b" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let run = |refuse: bool| {
        let mut s = Store::new();
        s.set_motion(true);
        let plan = iron_document::edit::plan(&s, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
        let (a, b) = (plan.aliases["$a"], plan.aliases["$b"]);
        s.apply(tx("stack", plan.ops)).unwrap();
        s.advance_motion(0.0);
        s.begin_gesture(&[a]);
        s.preview(a, path("size.w"), Value::Number(50.0));
        s.advance_motion(0.08);
        if refuse {
            assert!(s.apply(tx("refused", vec![Op::Set { id: b, path: path("size.w"), slot: Slot::Const(Value::Str("wide".into())) }])).is_err());
        }
        s.advance_motion(0.12);
        num(&s, b, "transform2d.x")
    };
    let (alone, refused) = (run(false), run(true));
    assert!(alone > 10.0 && alone < 50.0, "in flight at 120 ms: {alone}");
    assert_eq!(refused, alone, "the refusal changed nothing drawn");
}

/// A sibling reorder in a stack lays it out again: what its layout read of
/// the stack's children changed, and nothing primes it by hand
/// (structure-in-the-graph.md DS-9). The canary silences it (§3.5).
#[test]
fn a_reorder_in_a_stack_lays_it_out_again() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$g" name="g" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_y">
        <rect id="$a" name="a" w="10" h="10"/><rect id="$b" name="b" w="10" h="10"/><rect id="$c" name="c" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (a, c) = (plan.aliases["$a"], plan.aliases["$c"]);
    store.apply(tx("stack", plan.ops)).unwrap();
    assert_eq!((num(&store, a, "transform2d.y"), num(&store, c, "transform2d.y")), (0.0, 20.0));
    let first = store.tree().live(a).unwrap().order.clone();
    store.apply(tx("reorder", vec![Op::Reorder { id: c, order: OrderKey::before(&first) }])).unwrap();
    assert_eq!((num(&store, a, "transform2d.y"), num(&store, c, "transform2d.y")), (10.0, 0.0));
}

/// A stack, its three rects and the store, for the canary.
fn three_in_a_stack(store: &mut Store) -> (NodeId, NodeId, NodeId) {
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$g" name="g" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_y">
        <rect id="$a" name="a" w="10" h="10"/><rect id="$b" name="b" w="10" h="10"/><rect id="$c" name="c" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&*store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let ids = (plan.aliases["$a"], plan.aliases["$b"], plan.aliases["$c"]);
    store.apply(tx("stack", plan.ops)).unwrap();
    ids
}

/// The canary (structure-in-the-graph.md §3.5): with `set_order` silenced,
/// a reorder touches no key, its layout stays as it was, and the structure
/// oracle must say so.
#[cfg(feature = "structure-oracle")]
#[test]
#[should_panic(expected = "structure oracle")]
fn canary_a_silenced_reorder_fails_the_oracle() {
    let mut store = Store::new();
    let (a, _, c) = three_in_a_stack(&mut store);
    let first = store.tree().live(a).unwrap().order.clone();
    iron_document::silence_for_canary(Some("set_order"));
    store.apply(tx("reorder", vec![Op::Reorder { id: c, order: OrderKey::before(&first) }])).unwrap();
}

/// New words in a text lay its stack out again.
#[test]
fn new_words_lay_a_stack_out_again() {
    inter();
    let mut store = Store::new();
    let mut row = stack(10.0, 0.0);
    row.mode = e("stack_x");
    let (_, kids) = group(&mut store, row, vec![text("Hi"), text("There")]);
    let before = num(&store, kids[1], "transform2d.x");
    store.apply(tx("words", vec![Op::Set { id: kids[0], path: path("text.content"), slot: Slot::Const(Value::Str("Hello, wide world".into())) }])).unwrap();
    assert!(num(&store, kids[1], "transform2d.x") > before + 20.0);
}

/// Taking a child out of a stack lays the stack out again.
#[test]
fn a_child_taken_out_of_a_stack_lays_it_out_again() {
    let mut store = Store::new();
    let (_, b, c) = three_in_a_stack(&mut store);
    let mut item = LayoutItem::default();
    item.absolute = Slot::Const(Value::Bool(true));
    store.apply(tx("absolute", vec![Op::AddFacet { id: b, facet: item.wrap() }])).unwrap();
    assert_eq!(num(&store, c, "transform2d.y"), 10.0);
}

/// A plain group made a stack takes over the stack inside it, which stops
/// being a root; taken back (and by undo and redo), the inner stack lays
/// out on its own again (council review of DS-9, Opus and Sol).
#[test]
fn a_layout_given_to_and_taken_from_a_parent_moves_the_root() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$g" name="g" x="0" y="0">
        <group id="$r" name="r" x="0" y="0" size.w="10" size.h="10" layout.mode="stack_x">
          <rect id="$a" name="a" w="10" h="10"/><rect id="$b" name="b" w="10" h="10"/>
        </group>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (g, b) = (plan.aliases["$g"], plan.aliases["$b"]);
    store.apply(tx("nested", plan.ops)).unwrap();
    assert_eq!(num(&store, b, "transform2d.x"), 10.0);
    store.apply(tx("outer stack", vec![Op::AddFacet { id: g, facet: Layout { mode: e("stack_y"), ..Layout::default() }.wrap() }])).unwrap();
    assert_eq!(num(&store, b, "transform2d.x"), 10.0, "laid out inside the outer stack's run");
    store.apply(tx("no outer stack", vec![Op::RemoveFacet { id: g, kind: FacetKind::Layout }])).unwrap();
    assert_eq!(num(&store, b, "transform2d.x"), 10.0, "a root again");
    store.undo(0).unwrap().unwrap();
    assert_eq!(num(&store, b, "transform2d.x"), 10.0);
    store.undo(0).unwrap().unwrap();
    assert_eq!(num(&store, b, "transform2d.x"), 10.0);
    store.redo(0).unwrap().unwrap();
    store.redo(0).unwrap().unwrap();
    assert_eq!(num(&store, b, "transform2d.x"), 10.0);
}

/// A stack that repeats its child, its gap read from its own item: settling
/// makes the copies and publishes the item, and the stack's layout runs
/// with its new children reserved (council review of DS-9, Sol).
#[test]
fn a_stack_whose_gap_reads_its_own_item_settles() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$g" name="g" x="0" y="0" layout.mode="stack_x" repeat.each="{= list(5, 7)}" layout.gap="{= $g.repeat.item}">
        <rect name="r" w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let g = plan.aliases["$g"];
    store.apply(tx("repeat", plan.ops)).unwrap();
    // Its template child and the two items, laid out side by side.
    let xs: Vec<f64> = store.tree().children(g).iter().map(|&c| num(&store, c, "transform2d.x")).collect();
    assert!(xs.len() == 3 && xs.windows(2).all(|w| w[1] > w[0]), "{xs:?}");
}

/// EN-2a: layout makers are per top-level root and keyed by structure.
/// Structural edits in composition A run only A's maker; value edits run no
/// layout maker at all.
#[test]
fn layout_maker_is_per_root_and_ignores_value_edits() {
    let mut store = Store::new();
    let src = r#"<edit>
      <composition id="$ca" name="a" dims="2d">
        <group id="$ga" name="ga" x="0" y="0" layout.mode="stack_x">
          <rect id="$ra0" w="10" h="10"/><rect id="$ra1" w="10" h="10"/>
        </group>
        <group id="$plain" name="plain" x="0" y="40">
          <rect w="10" h="10"/>
        </group>
      </composition>
      <composition id="$cb" name="b" dims="2d">
        <group id="$gb" name="gb" x="0" y="0" layout.mode="stack_x">
          <rect id="$rb0" w="10" h="10"/><rect id="$rb1" w="10" h="10"/>
        </group>
      </composition>
    </edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let (ca, cb, ga, gb, ra0, plain) = (plan.aliases["$ca"], plan.aliases["$cb"], plan.aliases["$ga"], plan.aliases["$gb"], plan.aliases["$ra0"], plan.aliases["$plain"]);
    store.apply(tx("two comps", plan.ops)).unwrap();

    let (ma0, mb0) = (store.layout_maker_runs(ca), store.layout_maker_runs(cb));
    let (la0, lb0) = (store.reactive().runs_of(graph::NativeKey::Layout(ga)).unwrap(), store.reactive().runs_of(graph::NativeKey::Layout(gb)).unwrap());

    // Value edit in A: no layout maker runs in A or B, only A's layout native runs.
    store.apply(tx("widen", vec![Op::Set { id: ra0, path: path("size.w"), slot: n(40.0) }])).unwrap();
    assert_eq!(store.layout_maker_runs(ca), ma0, "value edit must not rerun A's layout maker");
    assert_eq!(store.layout_maker_runs(cb), mb0, "value edit must not rerun B's layout maker");
    assert!(store.reactive().runs_of(graph::NativeKey::Layout(ga)).unwrap() > la0);
    assert_eq!(store.reactive().runs_of(graph::NativeKey::Layout(gb)).unwrap(), lb0, "B's layout native must stay idle");

    // Structural edit in A (add a child to ga): A's maker runs, B's does not.
    let extra = store.authored().next_id();
    let last_order = store.tree().live(plan.aliases["$ra1"]).unwrap().order.clone();
    store
        .apply(tx("add child", vec![Op::Create { id: extra, ty: ty("rect"), parent: Some(ga), order: OrderKey::after(&last_order), facets: vec![at(0.0, 0.0), Size { w: n(10.0), h: n(10.0) }.wrap()] }]))
        .unwrap();
    let ma1 = store.layout_maker_runs(ca);
    assert!(ma1 > ma0, "structural edit in A must run A's layout maker");
    assert_eq!(store.layout_maker_runs(cb), mb0, "structural edit in A must not run B's layout maker");
    assert_eq!(store.reactive().runs_of(graph::NativeKey::Layout(gb)).unwrap(), lb0);

    // Adding and removing a `layout` facet in A only touches A's maker.
    store.apply(tx("add layout", vec![Op::AddFacet { id: plain, facet: Layout { mode: e("stack_y"), ..Layout::default() }.wrap() }])).unwrap();
    let ma2 = store.layout_maker_runs(ca);
    assert!(ma2 > ma1);
    assert_eq!(store.layout_maker_runs(cb), mb0);
    assert!(store.reactive().runs_of(graph::NativeKey::Layout(plain)).is_some());

    store.apply(tx("rm layout", vec![Op::RemoveFacet { id: plain, kind: FacetKind::Layout }])).unwrap();
    assert!(store.layout_maker_runs(ca) > ma2);
    assert_eq!(store.layout_maker_runs(cb), mb0);
    assert!(store.reactive().runs_of(graph::NativeKey::Layout(plain)).is_none());
}

/// EN-2a maker canary: silencing `insert_facet` stops `Key::With(root, Layout)`
/// from waking the layout maker when a group gains a `layout` facet, and the
/// structure oracle catches the missing `LayoutNative`.
#[cfg(feature = "structure-oracle")]
#[test]
#[should_panic(expected = "structure oracle")]
fn canary_a_silenced_layout_facet_fails_the_oracle() {
    let mut store = Store::new();
    let src = r#"<edit><composition name="scene" dims="2d">
      <group id="$g" name="g" x="0" y="0">
        <rect w="10" h="10"/><rect w="10" h="10"/>
      </group>
    </composition></edit>"#;
    let plan = iron_document::edit::plan(&store, src, None).unwrap_or_else(|f| panic!("{}", f.message()));
    let g = plan.aliases["$g"];
    store.apply(tx("plain group", plan.ops)).unwrap();
    iron_document::silence_for_canary(Some("insert_facet"));
    store.apply(tx("add layout", vec![Op::AddFacet { id: g, facet: Layout { mode: e("stack_y"), ..Layout::default() }.wrap() }])).unwrap();
}
