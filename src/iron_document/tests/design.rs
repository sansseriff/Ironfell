//! Design capabilities an agent relies on (code-bench/design-probes): theme
//! (in the `fonts` binary: label wrapping needs Inter registered)
//! tokens it can make, and standard parts that draw inside the box a layout
//! gives them and take the width a stretch or flexGrow allocates.

use iron_document::*;
use serde_json::json;

fn apply(store: &mut Store, intents: serde_json::Value) -> std::collections::BTreeMap<String, NodeId> {
    let plan = edit::plan_intents(store, &intents).unwrap_or_else(|f| panic!("{}", f.message()));
    store.apply(TransactionInput { label: "t".into(), actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: false }).unwrap_or_else(|e| panic!("{e:?}"));
    plan.aliases
}

/// Wrapping needs real glyph widths: Inter, as `layout.rs` registers it.
fn inter() {
    static ONCE: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        iron_text::engine().register(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/fonts/Inter.ttf")).unwrap());
    });
}

fn page() -> (Store, NodeId) {
    inter();
    let mut store = Store::new();
    let a = apply(&mut store, json!([{ "op": "create", "type": "composition", "id": "$c", "props": { "name": "main", "dims": "2d" } }]));
    (store, a["$c"])
}

fn f(store: &Store, id: NodeId, leaf: &str) -> f64 {
    store.resolved(id, leaf.parse().unwrap()).and_then(|v| v.as_f64()).unwrap_or_else(|| panic!("{id}.{leaf}"))
}

/// The copy named `name` inside a placed part's picture.
fn part(store: &Store, u: NodeId, name: &str) -> NodeId {
    let doc = store.tree();
    doc.descendants(u).into_iter().find(|&n| doc.get::<facet::Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name)).unwrap_or_else(|| panic!("no part {name}"))
}

/// Where a part sits in its picture: its transforms summed up to the use.
fn at(store: &Store, u: NodeId, n: NodeId) -> [f64; 2] {
    let doc = store.tree();
    let (mut x, mut y, mut cur) = (0.0, 0.0, Some(n));
    while let Some(c) = cur.filter(|&c| c != u) {
        x += store.resolved(c, "transform2d.x".parse().unwrap()).and_then(|v| v.as_f64()).unwrap_or(0.0);
        y += store.resolved(c, "transform2d.y".parse().unwrap()).and_then(|v| v.as_f64()).unwrap_or(0.0);
        cur = doc.node(c).and_then(|x| x.parent);
    }
    [x, y]
}

#[test]
fn a_token_is_made_on_demand_and_recoloured_in_place() {
    let (mut store, c) = page();
    assert!(palette::tokens(store.tree()).is_empty(), "no theme until something uses one");
    let a = apply(&mut store, json!([
        { "op": "token", "name": "brand", "light": "#0f766e", "dark": "#5eead4" },
        { "op": "create", "type": "rect", "in": c.to_string(), "id": "$r", "props": { "name": "r", "fill.color": "@brand" } },
    ]));
    let tokens = palette::tokens(store.tree());
    assert!(tokens.contains_key("brand") && tokens.contains_key("accent"), "the palette came with the built-in theme: {:?}", tokens.keys());
    let fill = "fill.color".parse().unwrap();
    assert_eq!(store.resolved(a["$r"], fill), Some(Value::Color(palette::hex("#0f766e"))));
    store.set_theme(true);
    assert_eq!(store.resolved(a["$r"], fill), Some(Value::Color(palette::hex("#5eead4"))));
    // A second token op recolours the same token: no second token, one undo step.
    apply(&mut store, json!([{ "op": "token", "name": "brand", "light": "#111111", "dark": "#eeeeee" }]));
    assert_eq!(palette::tokens(store.tree()).len(), tokens.len());
    assert_eq!(store.resolved(a["$r"], fill), Some(Value::Color(palette::hex("#eeeeee"))));
    let bad = edit::plan_intents(&store, &json!([{ "op": "token", "name": "2x", "light": "#000000", "dark": "#ffffff" }])).err().unwrap();
    assert!(bad.message().contains("a letter"), "{}", bad.message());
}

#[test]
fn inputs_default_to_the_theme_accent_not_orange() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([{ "op": "place", "def": "std:slider", "in": c.to_string(), "id": "$s", "props": { "name": "s" } }]));
    let slider = part(&store, a["$s"], "slider");
    let accent = |dark| palette::BUILT_IN.iter().find(|t| t.0 == "accent").map(|t| palette::hex(if dark { t.2 } else { t.1 })).unwrap();
    assert_eq!(store.resolved(slider, "slider.color".parse().unwrap()), Some(Value::Color(accent(false))));
    assert!(!palette::BUILT_IN.iter().any(|t| t.0 == "slider-accent"), "one accent, the theme's");
    // Track and thumb are inputs too, a colour or a token.
    let b = apply(&mut store, json!([{ "op": "place", "def": "std:slider", "in": c.to_string(), "id": "$t", "props": { "name": "t", "track": "@series-3", "thumb": "#123456" } }]));
    let s2 = part(&store, b["$t"], "slider");
    let series3 = palette::BUILT_IN.iter().find(|t| t.0 == "series-3").map(|t| palette::hex(t.1)).unwrap();
    assert_eq!(store.resolved(s2, "slider.track_color".parse().unwrap()), Some(Value::Color(series3)));
    assert_eq!(store.resolved(s2, "slider.thumb_color".parse().unwrap()), Some(Value::Color(palette::hex("#123456"))));
}

#[test]
fn a_slider_draws_its_label_and_value_inside_its_box() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$col", "props": { "name": "col", "layout.mode": "stack_y", "layout.gap": 8 } },
        { "op": "place", "def": "std:slider", "in": "$col", "id": "$s", "props": { "name": "s", "label": "A long label that runs past the box and must wrap inside it", "readout": true, "level": 12, "suffix": " mm" } },
        { "op": "place", "def": "std:slider", "in": "$col", "id": "$bare", "props": { "name": "bare" } },
    ]));
    let s = a["$s"];
    let (w, h) = (f(&store, s, "size.w"), f(&store, s, "size.h"));
    assert_eq!(w, 200.0, "its template's width where nothing stretches it");
    let (label, value, track) = (part(&store, s, "label"), part(&store, s, "value"), part(&store, s, "slider"));
    let [lx, ly] = at(&store, s, label);
    let [vx, _] = at(&store, s, value);
    let [_, ty] = at(&store, s, track);
    assert!(lx >= 0.0 && ly >= 0.0, "the label is inside, not above: {lx}, {ly}");
    assert!(f(&store, label, "size.w") + lx <= vx + 0.01, "the label wraps short of the value");
    assert!(vx + 10.0 <= w, "the value is inside the box, not right of it: {vx}");
    assert!(ty > 30.0, "two lines of label above the track: {ty}");
    assert!((ty + 24.0 - h).abs() < 0.5, "the box ends with the track: {h} vs {}", ty + 24.0);
    // Without a label or readout the box is the track.
    assert!((f(&store, a["$bare"], "size.h") - 24.0).abs() < 0.5);
}

#[test]
fn stretch_and_flex_grow_give_placed_parts_and_code_models_their_width() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$col", "props": { "name": "col", "layout.mode": "stack_y", "layout.gap": 8, "layout.align": "stretch", "layout.sizing_w": "fixed", "w": 500 } },
        { "op": "place", "def": "std:slider", "in": "$col", "id": "$s", "props": { "name": "s", "label": "gap" } },
        { "op": "place", "def": "std:field", "in": "$col", "id": "$f", "props": { "name": "f", "label": "width" } },
        { "op": "place", "def": "std:slider", "in": "$col", "id": "$fixed", "props": { "name": "fixed", "w": 160 } },
        { "op": "place", "def": "std:button", "in": "$col", "id": "$b", "props": { "name": "b", "label": "Run" } },
        { "op": "place", "def": "std:button", "in": "$col", "id": "$start", "props": { "name": "start", "label": "Run", "layout_item.align": "start" } },
        { "op": "create", "type": "code_model", "in": "$col", "id": "$m", "props": { "name": "m", "model": "code:js", "source": "run()", "debounce": 0 } },
        { "op": "create", "type": "group", "in": "$col", "id": "$scene", "props": { "name": "m scene", "x": 0, "y": 0, "size.w": 0, "size.h": 40, "repeat.each": { "bind": "get($m, 'scene', list())" } } },
    ]));
    for (n, want) in [("$s", 500.0), ("$f", 500.0), ("$fixed", 160.0), ("$b", 500.0), ("$scene", 500.0)] {
        assert_eq!(f(&store, a[n], "size.w"), want, "{n}");
    }
    // The track follows the width it was given.
    assert_eq!(f(&store, part(&store, a["$s"], "slider"), "size.w"), 500.0);
    assert_eq!(f(&store, part(&store, a["$f"], "box"), "size.w"), 500.0);
    // alignSelf start keeps the button's own width: it hugs "Run".
    let hug = f(&store, a["$start"], "size.w");
    assert!((40.0..70.0).contains(&hug), "{hug}");
    // In a row, flexGrow shares what is left.
    let r = apply(&mut store, json!([
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$row", "props": { "name": "row", "y": 400, "layout.mode": "stack_x", "layout.gap": 10, "layout.sizing_w": "fixed", "w": 600 } },
        { "op": "place", "def": "std:slider", "in": "$row", "id": "$grow", "props": { "name": "grow", "layout_item.w": "fill" } },
        { "op": "place", "def": "std:button", "in": "$row", "id": "$go", "props": { "name": "go", "label": "Go" } },
    ]));
    let go = f(&store, r["$go"], "size.w");
    assert!((f(&store, r["$grow"], "size.w") - (600.0 - 10.0 - go)).abs() < 0.01);
}

#[test]
fn a_button_hugs_its_label_and_wraps_it_inside_a_given_width() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "place", "def": "std:button", "in": c.to_string(), "id": "$hug", "props": { "name": "hug", "label": "Run full calibration sweep" } },
        { "op": "place", "def": "std:button", "in": c.to_string(), "id": "$narrow", "props": { "name": "narrow", "y": 100, "w": 120, "label": "Run full calibration sweep" } },
    ]));
    let hug = a["$hug"];
    let label = part(&store, hug, "label");
    let frame = part(&store, hug, "button");
    let [lx, _] = at(&store, hug, label);
    let lw = store.resolved(label, "size.w".parse().unwrap()).and_then(|v| v.as_f64());
    let fw = f(&store, frame, "size.w");
    assert!(fw > 150.0, "the frame grew to the label: {fw}");
    if let Some(lw) = lw {
        assert!(lx >= 0.0 && lx + lw <= fw + 0.01, "the label sits inside the frame");
    }
    let narrow = a["$narrow"];
    let nf = part(&store, narrow, "button");
    assert_eq!(f(&store, nf, "size.w"), 120.0, "a width fixes it");
    assert!(f(&store, nf, "size.h") > 40.0, "and the label wraps, so it grows taller: {}", f(&store, nf, "size.h"));
    let nl = part(&store, narrow, "label");
    assert!(f(&store, nl, "size.w") <= 120.0 - 28.0 + 0.01, "inside its padding");
}

#[test]
fn a_field_and_a_legend_take_the_room_they_draw_in() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$col", "props": { "name": "col", "layout.mode": "stack_y", "layout.gap": 8, "layout.align": "stretch" } },
        { "op": "place", "def": "std:legend", "in": "$col", "id": "$l", "props": { "name": "l", "entries": { "bind": "list(record(label: 'one', color: @series-1), record(label: 'two', color: rgb(4, 5, 6), style: 'dashed'))" } } },
        { "op": "place", "def": "std:field", "in": "$col", "id": "$f", "props": { "name": "f", "label": "Width of it", "value": 3.5 } },
        { "op": "place", "def": "std:field", "in": c.to_string(), "id": "$g", "props": { "name": "g", "y": 300, "label": "Alone", "value": 1 } },
    ]));
    // Two legend rows, 20 px apart, each a line of 12 px text.
    assert!(f(&store, a["$l"], "size.h") > 30.0, "{}", f(&store, a["$l"], "size.h"));
    for u in [a["$f"], a["$g"]] {
        let (label, entry) = (part(&store, u, "label"), part(&store, u, "entry box"));
        let [_, ey] = at(&store, u, entry);
        assert!(at(&store, u, label)[1] == 0.0 && ey > 14.0, "the label above the entry: {ey}");
        assert!((f(&store, u, "size.h") - (ey + 28.0)).abs() < 0.5, "its box ends with the entry");
    }
    // In a column that hugs, a field keeps its template's width, as an input keeps its intrinsic one.
    assert_eq!(f(&store, a["$f"], "size.w"), 160.0);
    assert_eq!(f(&store, a["$l"], "size.w"), 160.0, "and the legend stretches to it");
}

#[test]
fn a_code_model_s_box_hugs_the_size_it_returns_and_stretches_across() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$col", "props": { "name": "col", "layout.mode": "stack_y", "layout.gap": 8, "layout.align": "stretch", "layout.sizing_w": "fixed", "w": 600 } },
        { "op": "create", "type": "code_model", "in": "$col", "id": "$m", "props": { "name": "m", "model": "code:js", "source": "run()", "debounce": 0, "initial": { "bind": "record(scene: list())" }, "input": { "bind": "record(_ui: record(size: list($s.size.w, $s.size.h)))" } } },
        { "op": "create", "type": "group", "in": "$col", "id": "$s", "props": { "name": "m scene", "x": 0, "y": 0, "size.w": 0, "size.h": 0, "repeat.each": { "bind": "get($m, 'scene', list())" } } },
        { "op": "create", "type": "text", "in": "$col", "id": "$t", "props": { "name": "footer", "content": "after" } },
    ]));
    let due = store.advance_queries(0.0);
    let answer = json!({ "data": {}, "scene": [], "size": { "w": 320.0, "h": 50.0 } });
    assert!(store.resolve_query(a["$m"], due[0].seq, Ok(query::from_plain(&answer))));
    // Its box changed, which it reads (`_ui.size`): it runs again and answers the same.
    for t in [0.1, 0.2, 0.3] {
        for d in store.advance_queries(t) {
            assert!(store.resolve_query(d.node, d.seq, Ok(query::from_plain(&answer))));
        }
    }
    assert_eq!((f(&store, a["$s"], "size.w"), f(&store, a["$s"], "size.h")), (600.0, 50.0), "stretched across, as tall as it asked");
    assert_eq!(f(&store, a["$t"], "transform2d.y") - f(&store, a["$s"], "transform2d.y"), 58.0, "the footer after it");
}

#[test]
fn buttons_in_a_narrow_row_wrap_to_their_longest_word_not_past_it() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "create", "type": "group", "in": c.to_string(), "id": "$row", "props": { "name": "row", "layout.mode": "stack_x", "layout.gap": 8, "layout.align": "stretch", "layout.sizing_w": "fixed", "w": 264, "h": 0 } },
        { "op": "place", "def": "std:button", "in": "$row", "id": "$a", "props": { "name": "a", "label": "Run full calibration sweep" } },
        { "op": "place", "def": "std:button", "in": "$row", "id": "$b", "props": { "name": "b", "label": "Reset every manual override" } },
        { "op": "place", "def": "std:button", "in": "$row", "id": "$c", "props": { "name": "c", "label": "Save" } },
    ]));
    let w = |n: &str| f(&store, a[n], "size.w");
    // "Save" keeps its word and padding (CSS min-content): the long labels wrap instead.
    assert!(w("$c") > 55.0, "{}", w("$c"));
    assert!((w("$a") + w("$b") + w("$c") + 16.0 - 264.0).abs() < 0.5, "they share the row");
    for n in ["$a", "$b", "$c"] {
        let label = part(&store, a[n], "label");
        let [lx, _] = at(&store, a[n], label);
        assert!(lx >= 13.9, "{n}: its padding holds: {lx}");
    }
}

/// A part coloured by a theme token is shared only within a theme: its
/// analysis carries the token's value, which the bridge's run sharing keys
/// on, so a theme switch redraws it instead of reusing the light drawing on
/// a dark page.
#[test]
fn a_token_coloured_part_is_keyed_on_the_theme() {
    let (mut store, c) = page();
    let a = apply(&mut store, json!([
        { "op": "place", "def": "std:readout", "in": c.to_string(), "id": "$u", "props": { "name": "ro", "x": 40, "y": 40, "args.value": 12.5, "args.label": "Spread" } },
    ]));
    let key = |store: &Store| {
        let an = analysis::classify(store.tree(), store.reactive(), a["$u"]).unwrap();
        let p = an.parts.iter().find(|p| p.tokens.contains_key("@ink")).expect("the value text reads @ink").clone();
        (p.class(), p.tokens["@ink"].clone())
    };
    let (class, light) = key(&store);
    assert_eq!(class, analysis::Class::Keyed, "still shared between instances with equal inputs");
    store.set_theme(true);
    let (_, dark) = key(&store);
    assert_eq!(light, Value::Color(palette::hex("#0b0b0b")));
    assert_eq!(dark, Value::Color(palette::hex("#f0efec")), "the dark theme's ink keys a different drawing");
}

/// A page no view shows rests through a theme switch; shown again (as a
/// capture of it shows it), its token-coloured leaves are reported as moved,
/// so the drawing the bridge keeps for it takes the new theme's colours.
#[test]
fn a_page_shown_after_a_theme_switch_reports_its_new_colours() {
    let (mut store, a) = page();
    let b = apply(&mut store, json!([{ "op": "create", "type": "composition", "id": "$b", "props": { "name": "b", "dims": "2d" } }]))["$b"];
    let t = apply(&mut store, json!([
        { "op": "create", "type": "text", "in": b.to_string(), "id": "$t", "props": { "name": "t", "content": "hi", "fill.color": "@ink" } },
    ]))["$t"];
    let everything = [-1e4, -1e4, 2e4, 2e4];
    store.set_observe_all(false);
    store.observe(Interest::Region { composition: a, rect: everything, zoom: 1.0 });
    let _ = store.take_changes();
    store.set_theme(true);
    let fill = Leaf { node: t, path: "fill.color".parse().unwrap() };
    assert!(!store.take_changes().values.contains(&fill), "a resting page waits");
    store.observe(Interest::Region { composition: b, rect: everything, zoom: 1.0 });
    assert!(store.take_changes().values.contains(&fill), "shown, its text's colour moved");
    assert_eq!(store.resolved(t, "fill.color".parse().unwrap()), Some(Value::Color(palette::hex("#f0efec"))), "the dark theme's ink");
}
