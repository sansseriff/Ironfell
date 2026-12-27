//! Text nodes (plans/specs/text.md): bounds from layout, the three box
//! sizings, content bound to values through `fmt`, a runtime signal
//! driving content, and re-measuring when a font arrives.

use iron_document::facet::{Font, Size, Slider, Text, Transform2d};
use iron_document::*;
use std::collections::BTreeMap;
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

fn inter() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/fonts/Inter.ttf")).unwrap();
        iron_text::engine().register(bytes);
    });
}

fn text(store: &mut Store, content: Slot, sizing: &str) -> NodeId {
    let page = crate::page::page_of(store);
    let id = store.authored().next_ids(1)[0];
    let mut t = Text::default();
    t.content = content;
    t.sizing = Slot::Const(Value::Enum(sizing.into()));
    let mut s = Size::default();
    s.w = Slot::Const(Value::Number(120.0));
    s.h = Slot::Const(Value::Number(200.0));
    store
        .apply(tx("text", vec![Op::Create { id, ty: ty("text"), parent: Some(page), order: OrderKey::first(), facets: vec![Transform2d::default().wrap(), t.wrap(), Font::default().wrap(), s.wrap()] }]))
        .unwrap();
    id
}

fn str_slot(s: &str) -> Slot {
    Slot::Const(Value::Str(s.into()))
}

#[test]
fn auto_width_bounds_fit_the_words() {
    inter();
    let mut store = Store::new();
    let short = text(&mut store, str_slot("Hi"), "auto_width");
    let long = text(&mut store, str_slot("Hello, wide world"), "auto_width");
    let a = store.local_bounds(short).unwrap().geometry;
    let b = store.local_bounds(long).unwrap().geometry;
    assert!(a.width() > 10.0 && b.width() > a.width() * 3.0, "{a:?} {b:?}");
    assert!((a.height() - b.height()).abs() < 0.01);
}

#[test]
fn sizing_modes() {
    inter();
    let mut store = Store::new();
    let words = "one two three four five six";
    let auto_h = text(&mut store, str_slot(words), "auto_height");
    let fixed = text(&mut store, str_slot(words), "fixed");
    let h = store.local_bounds(auto_h).unwrap().geometry;
    assert_eq!(h.width(), 120.0);
    assert!(h.height() > 50.0, "wrapped onto several lines: {h:?}");
    assert_eq!(store.local_bounds(fixed).unwrap().geometry.size(), kurbo::Size::new(120.0, 200.0));
}

/// A text's place is the point of its box it names, and it grows from there
/// (text.md §9.1).
#[test]
fn a_text_is_placed_by_a_point_of_its_box() {
    inter();
    let mut store = Store::new();
    let id = text(&mut store, str_slot("Hi"), "auto_width");
    let set = |store: &mut Store, leaf: &str, v: Value| store.apply(tx("set", vec![Op::Set { id, path: path(leaf), slot: Slot::Const(v) }])).map(|_| ()).unwrap();
    let frame = |store: &Store| store.local_bounds(id).unwrap().geometry;
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} {b}");
    set(&mut store, "text.anchor", Value::Enum("middle".into()));
    set(&mut store, "text.baseline", Value::Enum("middle".into()));
    for words in ["Hi", "A good deal wider"] {
        set(&mut store, "text.content", Value::Str(words.into()));
        let f = frame(&store);
        (near(f.x0, -f.x1), near(f.y0, -f.y1));
    }
    set(&mut store, "text.anchor", Value::Enum("end".into()));
    set(&mut store, "text.baseline", Value::Enum("alphabetic".into()));
    let (f, m) = (frame(&store), iron_document::text::measure(&store, id));
    near(f.x1, 0.0);
    let runs = m.layout.run_placements();
    near(runs[0].baseline + m.offset.y, 0.0);
    // Its capitals stand on that line, and reach as far above it.
    set(&mut store, "text.baseline", Value::Enum("capitals".into()));
    set(&mut store, "text.content", Value::Str("H".into()));
    let m = iron_document::text::measure(&store, id);
    let ink = m.layout.inks().map(|i| i.bounds()).reduce(|a, b| a.union(b)).unwrap() + m.offset;
    assert!((ink.y0 + ink.y1).abs() < 0.3, "{ink:?}");
    // Another point, and it stays where it is, turned and stretched too.
    set(&mut store, "transform2d.rot", Value::Number(0.7));
    set(&mut store, "transform2d.sx", Value::Number(2.0));
    let corners = |store: &Store| {
        let (f, m) = (frame(store), kurbo::Affine::new(store.local_affine(id).0));
        [(f.x0, f.y0), (f.x1, f.y0), (f.x1, f.y1)].map(|p| m * kurbo::Point::from(p))
    };
    let before = corners(&store);
    for (anchor, baseline) in [(Some("start"), Some("top")), (Some("middle"), None), (None, Some("bottom")), (Some("end"), Some("alphabetic"))] {
        let ops = iron_document::text::place_by(&store, id, anchor, baseline);
        store.apply(tx("place", ops)).unwrap();
        for (a, b) in before.iter().zip(corners(&store)) {
            assert!(a.distance(b) < 1e-5, "{anchor:?} {baseline:?}: {a} {b}");
        }
    }
}

#[test]
fn content_binds_through_fmt() {
    inter();
    let mut store = Store::new();
    let page = crate::page::page(&mut store);
    let gauge = store.authored().next_ids(1)[0];
    let mut sl = Slider::default();
    sl.value = Slot::Const(Value::Number(0.123456));
    store.apply(tx("gauge", vec![Op::Create { id: gauge, ty: ty("slider"), parent: Some(page), order: OrderKey::first(), facets: vec![Transform2d::default().wrap(), sl.wrap()] }])).unwrap();
    let readout = text(&mut store, Slot::bound(Expr::parse(&format!("\"v = \" + fmt({gauge}.slider.value, 2)")).unwrap()), "auto_width");
    assert_eq!(iron_document::text::content(&store, readout), "v = 0.12");
    store.apply(tx("set", vec![Op::Set { id: gauge, path: path("slider.value"), slot: Slot::Const(Value::Number(0.987)) }])).unwrap();
    assert_eq!(iron_document::text::content(&store, readout), "v = 0.99");
}

#[test]
fn fmt_with_units() {
    let eval = |src: &str| Expr::parse(src).unwrap().eval(&|_| None).unwrap();
    assert_eq!(eval("fmt(1500 Pa, \"kPa\", 1)"), Value::Str("1.5 kPa".into()));
    assert_eq!(eval("fmt(0.5 kg)"), Value::Str("500 g".into()));
    assert_eq!(eval("fmt(3.14159)"), Value::Str("3.14159".into()));
    assert_eq!(eval("sci(0.000123, 1)"), Value::Str("1.2e-4".into()));
    assert_eq!(eval("str(true)"), Value::Str("true".into()));
    assert!(Expr::parse("fmt(2 m, \"kPa\")").unwrap().eval(&|_| None).is_err());
}

#[test]
fn a_signal_drives_content() {
    inter();
    let mut store = Store::new();
    let id = text(&mut store, str_slot("idle"), "auto_width");
    let before = store.local_bounds(id).unwrap().geometry.width();
    let p = store.register_producer("instrument");
    store.publish(p, BTreeMap::from([(Leaf { node: id, path: path("text.content") }, Value::Str("reading: 42.000 mV".into()))]));
    assert_eq!(iron_document::text::content(&store, id), "reading: 42.000 mV");
    assert!(store.local_bounds(id).unwrap().geometry.width() > before);
    // A number published onto text shows as a number.
    store.publish(p, BTreeMap::from([(Leaf { node: id, path: path("text.content") }, Value::Number(2.5))]));
    assert_eq!(iron_document::text::content(&store, id), "2.5");
}

#[test]
fn font_arrival_remeasures_text() {
    inter();
    let mut store = Store::new();
    let id = text(&mut store, str_slot("abc"), "auto_width");
    store.take_changes();
    assert!(!store.refresh_text(), "no font change yet");
    iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/fonts/SpaceGrotesk.ttf")).unwrap());
    assert!(store.refresh_text());
    let c = store.take_changes();
    assert!(c.marks.iter().any(|l| l.node == id), "reported as changed with no change of value");
    assert!(c.geometry.local.contains(&id));
}
