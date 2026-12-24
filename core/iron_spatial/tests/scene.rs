//! The hierarchical scene against a brute-force reference: every query must
//! agree with "transform every leaf by its world affine and test", and a
//! group's motion must touch a bounded number of entries.

use iron_document::facet::{Composition, Embed, Frame, LeafStruct, Name, Size, Transform2d};
use iron_document::*;
use iron_spatial::Scene;
use kurbo::{Affine, Point, Rect};
use std::collections::BTreeSet;

fn ty(name: &str) -> TypeId {
    TypeId::lookup(name).unwrap()
}

fn tx(label: &str, ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: label.into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

fn n(v: f64) -> Slot {
    Slot::Const(Value::Number(v))
}

fn at(x: f64, y: f64, rot: f64) -> Facet {
    let mut t = Transform2d::default();
    t.x = n(x);
    t.y = n(y);
    t.rot = n(rot);
    t.wrap()
}

fn size(w: f64, h: f64) -> Facet {
    let mut s = Size::default();
    s.w = n(w);
    s.h = n(h);
    s.wrap()
}

fn comp2d() -> Facet {
    let mut c = Composition::default();
    c.dims = Slot::Const(Value::Enum("2d".into()));
    c.wrap()
}

fn named(text: &str) -> Facet {
    let mut c = Name::default();
    c.text = Slot::Const(Value::Str(text.into()));
    c.wrap()
}

fn set(id: NodeId, leaf: &str, v: f64) -> Op {
    Op::Set { id, path: leaf.parse().unwrap(), slot: n(v) }
}

/// A composition holding `field` (a group at (100, 100)) of `cells` cell
/// groups, each `per` 10×10 rects spaced 20 px apart, plus one rect beside the field.
struct Fixture {
    store: Store,
    composition: NodeId,
    field: NodeId,
    cells: Vec<NodeId>,
    rects: Vec<NodeId>,
    loose: NodeId,
}

fn fixture(cells: usize, per: usize) -> Fixture {
    let mut store = Store::new();
    let ids = store.authored().next_ids(3 + cells + cells * per);
    let (composition, field, loose) = (ids[0], ids[1], ids[2]);
    let mut ops = vec![
        Op::Create { id: composition, ty: ty("composition"), parent: None, order: OrderKey::first(), facets: vec![comp2d(), named("scene")] },
        Op::Create { id: field, ty: ty("group"), parent: Some(composition), order: OrderKey::first(), facets: vec![at(100.0, 100.0, 0.0)] },
        Op::Create { id: loose, ty: ty("rect"), parent: Some(composition), order: OrderKey::after(&OrderKey::first()), facets: vec![at(-50.0, -50.0, 0.0), size(10.0, 10.0)] },
    ];
    let mut cell_ids = Vec::new();
    let mut rect_ids = Vec::new();
    let mut next = 3;
    let mut key = OrderKey::first();
    for c in 0..cells {
        let cell = ids[next];
        next += 1;
        cell_ids.push(cell);
        ops.push(Op::Create { id: cell, ty: ty("group"), parent: Some(field), order: key.clone(), facets: vec![at(c as f64 * 200.0, 0.0, 0.0)] });
        key = OrderKey::after(&key);
        let mut rkey = OrderKey::first();
        for r in 0..per {
            let rect = ids[next];
            next += 1;
            rect_ids.push(rect);
            ops.push(Op::Create { id: rect, ty: ty("rect"), parent: Some(cell), order: rkey.clone(), facets: vec![at(r as f64 * 20.0, (r % 3) as f64 * 20.0, 0.0), size(10.0, 10.0)] });
            rkey = OrderKey::after(&rkey);
        }
    }
    store.apply(tx("fixture", ops)).unwrap();
    Fixture { store, composition, field, cells: cell_ids, rects: rect_ids, loose }
}

/// Every drawable leaf under `roots` in painter order, with its world
/// affine and local bounds.
fn leaves(store: &Store, roots: &[NodeId]) -> Vec<(NodeId, Affine, iron_document::geom::LocalBounds)> {
    let doc = store.tree();
    let mut out = Vec::new();
    let mut stack: Vec<NodeId> = roots.iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        if let Some(lb) = store.local_bounds(id) {
            out.push((id, Affine::new(store.world_affine(id).0), lb));
        }
        stack.extend(doc.children(id).iter().rev().copied());
    }
    out
}

/// Leaves whose world-space *axis-aligned* box meets the query: what a flat
/// index in composition space would answer.
fn reference_aabb(store: &Store, roots: &[NodeId], point: Option<Point>, rect: Rect) -> Vec<NodeId> {
    leaves(store, roots)
        .into_iter()
        .filter(|(_, world, lb)| {
            let b = iron_spatial::Bounds::transformed(lb.geometry, *world, lb.paint_pad, lb.hit_pad);
            match point {
                Some(p) => b.interaction.x0 <= p.x && p.x <= b.interaction.x1 && b.interaction.y0 <= p.y && p.y <= b.interaction.y1,
                None => b.painted.x0 <= rect.x1 && rect.x0 <= b.painted.x1 && b.painted.y0 <= rect.y1 && rect.y0 <= b.painted.y1,
            }
        })
        .map(|(id, ..)| id)
        .collect()
}

/// Two convex polygons overlap unless some edge normal separates them.
fn overlap(a: &[Point], b: &[Point]) -> bool {
    for poly in [a, b] {
        for i in 0..poly.len() {
            let e = poly[(i + 1) % poly.len()] - poly[i];
            let (nx, ny) = (-e.y, e.x);
            let proj = |q: &[Point]| q.iter().map(|p| p.x * nx + p.y * ny).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let (alo, ahi) = proj(a);
            let (blo, bhi) = proj(b);
            if ahi < blo || bhi < alo {
                return false;
            }
        }
    }
    true
}

/// Leaves whose transformed local box (a rotated rectangle) exactly meets
/// the query: what a host's own shape test can at most accept.
fn exact(store: &Store, roots: &[NodeId], point: Option<Point>, rect: Rect) -> Vec<NodeId> {
    leaves(store, roots)
        .into_iter()
        .filter(|(_, world, lb)| match point {
            Some(p) => {
                let local = lb.geometry.inflate(lb.hit_pad, lb.hit_pad);
                let q = world.inverse() * p;
                local.x0 <= q.x && q.x <= local.x1 && local.y0 <= q.y && q.y <= local.y1
            }
            None => {
                let local = lb.geometry.inflate(lb.paint_pad, lb.paint_pad);
                let quad: Vec<Point> = [(local.x0, local.y0), (local.x1, local.y0), (local.x1, local.y1), (local.x0, local.y1)].iter().map(|&(x, y)| *world * Point::new(x, y)).collect();
                let r: Vec<Point> = [(rect.x0, rect.y0), (rect.x1, rect.y0), (rect.x1, rect.y1), (rect.x0, rect.y1)].iter().map(|&(x, y)| Point::new(x, y)).collect();
                overlap(&quad, &r)
            }
        })
        .map(|(id, ..)| id)
        .collect()
}

const RECTS: [Rect; 4] = [Rect::new(0.0, 0.0, 400.0, 300.0), Rect::new(105.0, 105.0, 112.0, 112.0), Rect::new(-100.0, -100.0, 0.0, 0.0), Rect::new(90.0, 60.0, 1200.0, 200.0)];
const POINTS: [Point; 4] = [Point::new(105.0, 105.0), Point::new(-45.0, -45.0), Point::new(325.0, 125.0), Point::new(1000.0, 1000.0)];

/// With nothing rotated, the scene answers exactly what a flat
/// composition-space index would.
fn check_flat(scene: &Scene, store: &Store, roots: &[NodeId]) {
    for (i, rect) in RECTS.iter().enumerate() {
        assert_eq!(scene.candidates(roots, None, *rect), reference_aabb(store, roots, None, *rect), "rect query {i}");
    }
    for (i, p) in POINTS.iter().enumerate() {
        assert_eq!(scene.candidates(roots, Some(*p), Rect::ZERO), reference_aabb(store, roots, Some(*p), Rect::ZERO), "point query {i}");
    }
}

/// Candidates are a superset of the exact hits (never a miss), in painter
/// order, and for a point exactly the leaves whose own box holds it.
fn check_conservative(scene: &Scene, store: &Store, roots: &[NodeId]) {
    for (i, rect) in RECTS.iter().enumerate() {
        let got = scene.candidates(roots, None, *rect);
        let want: BTreeSet<NodeId> = exact(store, roots, None, *rect).into_iter().collect();
        let got_set: BTreeSet<NodeId> = got.iter().copied().collect();
        assert!(want.is_subset(&got_set), "rect query {i} missed {:?}", want.difference(&got_set).collect::<Vec<_>>());
        let order: Vec<NodeId> = leaves(store, roots).into_iter().map(|(id, ..)| id).filter(|id| got_set.contains(id)).collect();
        assert_eq!(got, order, "rect query {i} painter order");
    }
    for (i, p) in POINTS.iter().enumerate() {
        assert_eq!(scene.candidates(roots, Some(*p), Rect::ZERO), exact(store, roots, Some(*p), Rect::ZERO), "point query {i}");
    }
}

fn roots_of(store: &Store, composition: NodeId) -> Vec<NodeId> {
    store.tree().children(composition).to_vec()
}


#[test]
fn queries_match_the_reference_and_painter_order() {
    let mut f = fixture(3, 5);
    let mut scene = Scene::default();
    update(&mut scene, &mut f.store);
    assert_eq!(scene.len(), 1 + 3 + 15 + 1, "field, cells, rects, the rect beside it");
    let roots = roots_of(&f.store, f.composition);
    check_flat(&scene, &f.store, &roots);
    check_conservative(&scene, &f.store, &roots);
    // Painter order: the first cell's rects before the second's.
    let all = scene.candidates(&roots, None, Rect::new(-1000.0, -1000.0, 5000.0, 5000.0));
    assert_eq!(all.len(), 16);
    assert_eq!(all[0], f.rects[0]);
    assert_eq!(all[15], f.loose, "the rect made after the field draws last");
    assert_eq!(scene.chain(f.rects[7]), &[f.field, f.cells[1], f.rects[7]]);
    assert!(scene.painted(f.field).unwrap().contains(Point::new(105.0, 105.0)));
}

#[test]
fn rotating_the_field_touches_one_entry_not_its_descendants() {
    let mut f = fixture(4, 25);
    let mut scene = Scene::default();
    update(&mut scene, &mut f.store);
    let roots = roots_of(&f.store, f.composition);
    // A preview, as a slider scrub would.
    f.store.preview(f.field, "transform2d.rot".parse().unwrap(), Value::Number(0.7));
    update(&mut scene, &mut f.store);
    assert_eq!(scene.updated, 1, "the field's own entry; its 104 descendants are untouched");
    check_conservative(&scene, &f.store, &roots);
    // And a transaction, which also re-solves nothing here.
    f.store.cancel_gesture();
    update(&mut scene, &mut f.store);
    f.store.apply(tx("rotate", vec![set(f.field, "transform2d.rot", -1.1), set(f.field, "transform2d.x", 300.0)])).unwrap();
    update(&mut scene, &mut f.store);
    assert_eq!(scene.updated, 1);
    check_conservative(&scene, &f.store, &roots);
    assert!(scene.damage.len() >= 2, "old and new painted bounds of the field: {:?}", scene.damage);
    assert_eq!(f.store.revisions().local(f.rects[0]), f.store.revisions().local(f.rects[1]));
}

#[test]
fn a_leaf_edit_updates_its_entry_and_the_unions_above_it() {
    let mut f = fixture(2, 3);
    let mut scene = Scene::default();
    update(&mut scene, &mut f.store);
    let roots = roots_of(&f.store, f.composition);
    let before = scene.painted(f.field).unwrap();
    f.store.apply(tx("grow", vec![set(f.rects[5], "size.w", 500.0)])).unwrap();
    update(&mut scene, &mut f.store);
    // The rect, its cell, and the field: one entry per level.
    assert_eq!(scene.updated, 3, "rect, cell, field");
    assert!(scene.painted(f.field).unwrap().x1 > before.x1, "the field's box grew with its content");
    check_flat(&scene, &f.store, &roots);
    // Moving the rect is a placement of the rect, still three entries.
    f.store.preview(f.rects[5], "transform2d.y".parse().unwrap(), Value::Number(900.0));
    update(&mut scene, &mut f.store);
    assert_eq!(scene.updated, 3);
    check_flat(&scene, &f.store, &roots);
}

#[test]
fn a_leaf_at_a_nan_position_is_left_out_until_its_position_is_a_number() {
    // A binding can compute NaN (a plot's cursor past the end of its curve):
    // the scene must not panic, and the leaf comes back once it is finite.
    let mut f = fixture(2, 3);
    let mut scene = Scene::default();
    update(&mut scene, &mut f.store);
    let roots = roots_of(&f.store, f.composition);
    let everything = Rect::new(-1e6, -1e6, 1e6, 1e6);
    assert!(scene.candidates(&roots, None, everything).contains(&f.rects[5]));
    f.store.apply(tx("nan", vec![set(f.rects[5], "transform2d.y", f64::NAN)])).unwrap();
    update(&mut scene, &mut f.store);
    assert!(scene.bounds(f.rects[5]).is_none());
    assert!(scene.painted(f.field).is_some_and(|r| r.is_finite()), "the field's union leaves it out");
    assert!(!scene.candidates(&roots, None, everything).contains(&f.rects[5]));
    f.store.apply(tx("back", vec![set(f.rects[5], "transform2d.y", 40.0)])).unwrap();
    update(&mut scene, &mut f.store);
    assert!(scene.bounds(f.rects[5]).is_some());
    assert!(scene.candidates(&roots, None, everything).contains(&f.rects[5]));
}

#[test]
fn structure_rebuilds_and_deletion_drops_entries() {
    let mut f = fixture(2, 3);
    let mut scene = Scene::default();
    update(&mut scene, &mut f.store);
    let roots = roots_of(&f.store, f.composition);
    f.store.apply(tx("delete", vec![Op::Delete { id: f.cells[0] }])).unwrap();
    update(&mut scene, &mut f.store);
    assert_eq!(scene.len(), 1 + 1 + 3 + 1);
    check_flat(&scene, &f.store, &roots);
    f.store.undo(0).unwrap().unwrap();
    update(&mut scene, &mut f.store);
    assert_eq!(scene.len(), 1 + 2 + 6 + 1);
    check_flat(&scene, &f.store, &roots);
    let all: BTreeSet<NodeId> = scene.candidates(&roots, None, Rect::new(-1000.0, -1000.0, 5000.0, 5000.0)).into_iter().collect();
    assert!(all.contains(&f.rects[0]));
}

#[test]
fn an_embeds_region_follows_its_sources_content() {
    let mut f = fixture(1, 2);
    let ids = f.store.authored().next_ids(2);
    let (other, embed) = (ids[0], ids[1]);
    let mut e = Embed::default();
    e.source = Slot::Const(Value::Ref(f.composition));
    f.store
        .apply(tx(
            "embed",
            vec![
                Op::Create { id: other, ty: ty("composition"), parent: None, order: OrderKey::after(&OrderKey::after(&OrderKey::first())), facets: vec![comp2d(), named("other")] },
                Op::Create { id: embed, ty: ty("embed"), parent: Some(other), order: OrderKey::first(), facets: vec![at(1000.0, 0.0, 0.0), e.wrap()] },
            ],
        ))
        .unwrap();
    let mut scene = Scene::default();
    update(&mut scene, &mut f.store);
    assert_eq!(scene.embeds(), &[embed]);
    let content = scene.content_bounds(f.composition).unwrap();
    let region = scene.painted(embed).unwrap();
    assert!((region.x0 - (1000.0 + content.x0 - 2.0)).abs() < 1e-9, "{region:?} vs content {content:?}");
    // Grow the source's content: the embed's box follows, without structure.
    f.store.apply(tx("grow", vec![set(f.rects[1], "size.h", 800.0)])).unwrap();
    update(&mut scene, &mut f.store);
    let region2 = scene.painted(embed).unwrap();
    assert!(region2.y1 > region.y1 + 700.0, "{region2:?}");
    assert_eq!(scene.candidates(&[embed], Some(Point::new(1000.0 + content.x0 + 5.0, content.y0 + 5.0)), Rect::ZERO), vec![embed]);
    // A frame pins it.
    let mut frame = Frame::default();
    frame.x1 = n(50.0);
    frame.y1 = n(50.0);
    f.store.apply(tx("frame", vec![Op::AddFacet { id: embed, facet: frame.wrap() }])).unwrap();
    update(&mut scene, &mut f.store);
    let framed = scene.painted(embed).unwrap();
    assert!((framed.width() - 54.0).abs() < 1e-9, "{framed:?}");
}

/// The stress fixture's shape: 100 cells of 100. Rotating the field is one
/// entry; a leaf drag is three. Timings print for `--release` runs.
#[test]
fn ten_thousand_shapes_rotate_as_one_entry() {
    let mut f = fixture(100, 100);
    let mut scene = Scene::default();
    let t = std::time::Instant::now();
    update(&mut scene, &mut f.store);
    let built = t.elapsed();
    assert_eq!(scene.len(), 1 + 100 + 10_000 + 1);
    let roots = roots_of(&f.store, f.composition);
    let t = std::time::Instant::now();
    f.store.preview(f.field, "transform2d.rot".parse().unwrap(), Value::Number(0.3));
    let previewed = t.elapsed();
    let t = std::time::Instant::now();
    update(&mut scene, &mut f.store);
    let rotated = t.elapsed();
    assert_eq!(scene.updated, 1);
    let t = std::time::Instant::now();
    let visible = scene.candidates(&roots, None, Rect::new(0.0, 0.0, 1600.0, 1000.0));
    let queried = t.elapsed();
    assert!(!visible.is_empty());
    f.store.preview(f.rects[5050], "transform2d.x".parse().unwrap(), Value::Number(1.0));
    let t = std::time::Instant::now();
    update(&mut scene, &mut f.store);
    let dragged = t.elapsed();
    // The rect alone when the cell's union still covers it; the cell and
    // the field only when their unions grew.
    assert!((1..=3).contains(&scene.updated), "{}", scene.updated);
    eprintln!("10k scene: build {built:?}, preview {previewed:?}, rotate update {rotated:?}, visible query {queried:?} ({} hits), drag update {dragged:?}", visible.len());
}

/// What the host does each frame: take the store's changes and give the
/// scene their geometry.
fn update(scene: &mut iron_spatial::Scene, store: &mut iron_document::Store) {
    let changes = store.take_changes().geometry;
    scene.update(store, changes);
}

/// A shape made in one composition rebuilds that composition alone: the
/// other's entries are left as they were, and the result is what a scene
/// built from scratch holds.
#[test]
fn structure_in_one_composition_leaves_another_alone() {
    let mut f = fixture(4, 25);
    let ids = f.store.authored().next_ids(2);
    let (other, dot) = (ids[0], ids[1]);
    let make = vec![Op::Create { id: other, ty: ty("composition"), parent: None, order: OrderKey::after(&OrderKey::after(&OrderKey::first())), facets: vec![comp2d(), named("other")] }];
    f.store.apply(tx("other", make)).unwrap();
    let mut scene = Scene::default();
    update(&mut scene, &mut f.store);
    let before = scene.len();
    f.store.apply(tx("dot", vec![Op::Create { id: dot, ty: ty("rect"), parent: Some(other), order: OrderKey::first(), facets: vec![at(5.0, 5.0, 0.0), size(4.0, 4.0)] }])).unwrap();
    update(&mut scene, &mut f.store);
    assert_eq!(scene.len(), before + 1);
    assert!(scene.updated <= 2, "only the other composition is rebuilt: {} entries rewritten", scene.updated);
    let mut fresh = Scene::default();
    fresh.update(&f.store, iron_document::geom::GeometryChanges { structure: true, ..Default::default() });
    assert_eq!(scene.diff(&fresh), None);
    let roots = roots_of(&f.store, f.composition);
    check_flat(&scene, &f.store, &roots);
    assert_eq!(scene.candidates(&[dot], None, Rect::new(0.0, 0.0, 20.0, 20.0)), vec![dot]);
}

#[test]
fn incremental_scene_tracks_2d_3d_2d_repeat_embed_cycles_and_recovery() {
    let mut store = Store::new();
    let ids = store.authored().next_ids(8);
    let [comp_a, comp_b_3d, comp_c, emb_a_to_b, rep_grp, emb_b_to_c, ov, rect_c] = ids.try_into().unwrap();
    let mut c3d = Composition::default();
    c3d.dims = Slot::Const(Value::Enum("3d".into()));
    let mut e_ab = Embed::default();
    e_ab.source = Slot::Const(Value::Ref(comp_b_3d));
    let mut e_bc = Embed::default();
    e_bc.source = Slot::Const(Value::Ref(comp_c));
    let mut rep = iron_document::facet::Repeat::default();
    rep.count = n(0.0);
    let mut ovf = iron_document::facet::Override::default();
    let target = NodeId::from_path(&[NodeId::item_scope(rep_grp, "0").unwrap().path()[1], emb_b_to_c]).unwrap();
    ovf.target = Slot::Const(Value::Ref(target));
    ovf.leaf = Slot::Const(Value::Str("embed.source".into()));
    ovf.value = Slot::Const(Value::Ref(comp_a));
    let k0 = OrderKey::first();
    let k1 = OrderKey::after(&k0);
    let k2 = OrderKey::after(&k1);
    store
        .apply(tx(
            "setup",
            vec![
                Op::Create { id: comp_a, ty: ty("composition"), parent: None, order: k0.clone(), facets: vec![comp2d(), named("a")] },
                Op::Create { id: comp_b_3d, ty: ty("composition"), parent: None, order: k1.clone(), facets: vec![c3d.wrap(), named("b3d")] },
                Op::Create { id: comp_c, ty: ty("composition"), parent: None, order: k2.clone(), facets: vec![comp2d(), named("c")] },
                Op::Create { id: emb_a_to_b, ty: ty("embed"), parent: Some(comp_a), order: k0.clone(), facets: vec![at(10.0, 10.0, 0.0), e_ab.wrap()] },
                Op::Create { id: rep_grp, ty: ty("group"), parent: Some(comp_b_3d), order: k0.clone(), facets: vec![iron_document::facet::Transform3d::default().wrap(), rep.wrap()] },
                Op::Create { id: emb_b_to_c, ty: ty("embed"), parent: Some(rep_grp), order: k0.clone(), facets: vec![iron_document::facet::Transform3d::default().wrap(), e_bc.wrap()] },
                Op::Create { id: ov, ty: ty("override"), parent: Some(rep_grp), order: k1, facets: vec![ovf.wrap()] },
                Op::Create { id: rect_c, ty: ty("rect"), parent: Some(comp_c), order: k0, facets: vec![at(0.0, 0.0, 0.0), size(40.0, 40.0)] },
            ],
        ))
        .unwrap();

    let assert_matches_rebuild = |scene: &Scene, store: &Store, label: &str| {
        let mut fresh = Scene::default();
        fresh.update(store, iron_document::geom::GeometryChanges { structure: true, ..Default::default() });
        assert_eq!(scene.diff(&fresh), None, "{label}");
    };

    let mut scene = Scene::default();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb_a_to_b).is_some(), "3D embed initially indexed");
    assert_matches_rebuild(&scene, &store, "initial");

    // Reveal repeat in 3D comp_b -> forms 2D A -> 3D B -> 2D A cycle.
    // Incremental Scene::update must drop A's now-blocked 3D embed without full rebuild.
    store.apply(tx("cycle", vec![set(rep_grp, "repeat.count", 1.0)])).unwrap();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb_a_to_b).is_none(), "cycle must drop 3D embed from Scene");
    assert_matches_rebuild(&scene, &store, "cycle active");

    // Hide repeat in 3D comp_b -> breaks cycle; incremental Scene::update restores A's 3D embed.
    store.apply(tx("recover", vec![set(rep_grp, "repeat.count", 0.0)])).unwrap();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb_a_to_b).is_some(), "breaking cycle must restore 3D embed");
    assert_matches_rebuild(&scene, &store, "cycle recovered");
}

#[test]
fn unframed_embed_recovers_when_source_empties_and_regains_content() {
    let mut store = Store::new();
    let ids = store.authored().next_ids(6);
    let [src, host, grp, emb, r1, r2] = ids.try_into().unwrap();
    let mut e = Embed::default();
    e.source = Slot::Const(Value::Ref(src));
    let k0 = OrderKey::first();
    let k1 = OrderKey::after(&k0);
    store
        .apply(tx(
            "setup",
            vec![
                Op::Create { id: src, ty: ty("composition"), parent: None, order: k0.clone(), facets: vec![comp2d(), named("src")] },
                Op::Create { id: host, ty: ty("composition"), parent: None, order: k1, facets: vec![comp2d(), named("host")] },
                Op::Create { id: grp, ty: ty("group"), parent: Some(host), order: k0.clone(), facets: vec![at(50.0, 25.0, 0.0)] },
                Op::Create { id: emb, ty: ty("embed"), parent: Some(grp), order: k0.clone(), facets: vec![at(0.0, 0.0, 0.0), e.wrap()] },
            ],
        ))
        .unwrap();

    let assert_matches_rebuild = |scene: &Scene, store: &Store, label: &str| {
        let mut fresh = Scene::default();
        fresh.update(store, iron_document::geom::GeometryChanges { structure: true, ..Default::default() });
        assert_eq!(scene.diff(&fresh), None, "{label}");
    };

    let mut scene = Scene::default();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb).is_none(), "empty source -> unframed embed absent from entries");
    assert_matches_rebuild(&scene, &store, "initially empty");

    // Source gains content -> unframed embed and its parent group appear incrementally.
    store
        .apply(tx("fill", vec![Op::Create { id: r1, ty: ty("rect"), parent: Some(src), order: k0.clone(), facets: vec![at(0.0, 0.0, 0.0), size(30.0, 20.0)] }]))
        .unwrap();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb).is_some(), "unframed embed must appear once source gains content");
    assert_matches_rebuild(&scene, &store, "source filled");

    // Source empties -> unframed embed disappears cleanly.
    store.apply(tx("empty", vec![Op::Delete { id: r1 }])).unwrap();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb).is_none(), "unframed embed must clear when source empties");
    assert_matches_rebuild(&scene, &store, "source emptied");

    // Source regains content -> unframed embed recovers again.
    store
        .apply(tx("refill", vec![Op::Create { id: r2, ty: ty("rect"), parent: Some(src), order: k0, facets: vec![at(5.0, 5.0, 0.0), size(60.0, 40.0)] }]))
        .unwrap();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb).is_some(), "unframed embed must recover when source refills");
    assert_matches_rebuild(&scene, &store, "source refilled");
}

#[test]
fn deleting_and_restoring_embedded_composition_after_unrelated_edit_restores_scene() {
    let mut store = Store::new();
    let ids = store.authored().next_ids(4);
    let [comp_a, comp_b, rect_b, emb_ab] = ids.try_into().unwrap();
    let mut e = Embed::default();
    e.source = Slot::Const(Value::Ref(comp_b));
    let k0 = OrderKey::first();
    let k1 = OrderKey::after(&k0);
    store
        .apply(tx(
            "setup",
            vec![
                Op::Create { id: comp_a, ty: ty("composition"), parent: None, order: k0.clone(), facets: vec![comp2d(), named("a")] },
                Op::Create { id: comp_b, ty: ty("composition"), parent: None, order: k1, facets: vec![comp2d(), named("b")] },
                Op::Create { id: rect_b, ty: ty("rect"), parent: Some(comp_b), order: k0.clone(), facets: vec![at(0.0, 0.0, 0.0), size(40.0, 30.0)] },
                Op::Create { id: emb_ab, ty: ty("embed"), parent: Some(comp_a), order: k0, facets: vec![at(10.0, 10.0, 0.0), e.wrap()] },
            ],
        ))
        .unwrap();

    let assert_matches_rebuild = |scene: &Scene, store: &Store, label: &str| {
        let mut fresh = Scene::default();
        fresh.update(store, iron_document::geom::GeometryChanges { structure: true, ..Default::default() });
        assert_eq!(scene.diff(&fresh), None, "{label}");
    };

    let mut scene = Scene::default();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb_ab).is_some());
    assert_matches_rebuild(&scene, &store, "initial");

    // 1. Delete B while A embeds it.
    store.apply(tx("del_b", vec![Op::Delete { id: comp_b }])).unwrap();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb_ab).is_none());
    assert_matches_rebuild(&scene, &store, "after delete B");

    // 2. Edit A's `composition.run` while B is absent.
    store
        .apply(tx(
            "edit_a_run",
            vec![Op::Set { id: comp_a, path: "composition.run".parse().unwrap(), slot: Slot::Const(Value::Enum("always".into())) }],
        ))
        .unwrap();
    update(&mut scene, &mut store);
    assert_matches_rebuild(&scene, &store, "after edit A");

    // 3. Undo both edits -> B comes back and A's embed MUST reappear in Scene!
    store.undo(0).unwrap().unwrap();
    update(&mut scene, &mut store);
    store.undo(0).unwrap().unwrap();
    update(&mut scene, &mut store);
    assert!(scene.painted(emb_ab).is_some(), "restoring B must restore A's embed in Scene");
    assert_matches_rebuild(&scene, &store, "after undo both");
}

/// A new text is made empty and typed into through a preview (the text tool,
/// a scene template's label). Empty, it draws nothing and has no entry, so
/// it cannot drag its group's union to its origin; its first words index it,
/// and the group above it that held nothing else, without a structure change.
#[test]
fn an_empty_text_has_no_entry_until_it_has_words() {
    use iron_document::facet::{Font, Text};
    let mut store = Store::new();
    let ids = store.authored().next_ids(3);
    let (composition, group, label) = (ids[0], ids[1], ids[2]);
    let mut body = Text::default();
    body.content = Slot::Const(Value::Str(String::new()));
    store.apply(tx("make", vec![
        Op::Create { id: composition, ty: ty("composition"), parent: None, order: OrderKey::first(), facets: vec![comp2d(), named("page")] },
        Op::Create { id: group, ty: ty("group"), parent: Some(composition), order: OrderKey::first(), facets: vec![at(400.0, 100.0, 0.0)] },
        Op::Create { id: label, ty: ty("text"), parent: Some(group), order: OrderKey::first(), facets: vec![at(76.0, 55.0, 0.0), body.wrap(), Font::default().wrap()] },
    ])).unwrap();
    let mut scene = Scene::default();
    update(&mut scene, &mut store);
    assert_eq!(store.local_bounds(label), None);
    assert!(scene.bounds(label).is_none() && scene.bounds(group).is_none(), "nothing drawn, nothing indexed");
    assert!(scene.candidates(&[group], Some(Point::new(400.0, 100.0)), Rect::new(399.0, 99.0, 401.0, 101.0)).is_empty());
    let content: iron_document::LeafPath = "text.content".parse().unwrap();
    store.preview(label, content, Value::Str("L1".into()));
    update(&mut scene, &mut store);
    let b = scene.bounds(label).expect("its words index it").geometry;
    assert_eq!((b.x0, b.y0), (476.0, 155.0));
    assert_eq!(scene.bounds(group).map(|g| g.geometry), Some(b), "the group's union is its one drawn leaf");
    let mut fresh = Scene::default();
    fresh.update(&store, iron_document::geom::GeometryChanges { structure: true, ..Default::default() });
    assert_eq!(scene.diff(&fresh), None);
    // Emptied again: gone, as a scene built from scratch has it.
    store.preview(label, content, Value::Str(String::new()));
    update(&mut scene, &mut store);
    assert!(scene.bounds(label).is_none() && scene.bounds(group).is_none());
    let mut fresh = Scene::default();
    fresh.update(&store, iron_document::geom::GeometryChanges { structure: true, ..Default::default() });
    assert_eq!(scene.diff(&fresh), None);
}

#[test]
fn a_page_report_indexes_its_embeds_and_omits_unrelated_pages() {
    let mut store = Store::new();
    let (tx, plan) = iron_document::edit::transaction(&store, r#"<edit>
        <composition id="$p" name="p"><rect id="$shown" w="8" h="8"/></composition>
        <composition id="$q" name="q"><embed id="$e" source="$p" w="80" h="80"/></composition>
        <composition name="other"><rect id="$hidden" w="12" h="12"/></composition>
    </edit>"#, "fixture", Actor::Human).unwrap();
    store.apply(tx).unwrap();
    let ids = plan.aliases;
    let scene = Scene::for_page(&store, ids["$q"]);
    let mut all = Scene::default();
    all.update(&store, Default::default());
    for key in ["$shown", "$e"] {
        assert!(scene.bounds(ids[key]).is_some());
        assert_eq!(scene.bounds(ids[key]), all.bounds(ids[key]));
    }
    assert!(scene.bounds(ids["$hidden"]).is_none());
    assert!(all.bounds(ids["$hidden"]).is_some());
}
