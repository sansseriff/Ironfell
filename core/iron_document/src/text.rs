//! Text nodes: their style and box from resolved leaves, measured through
//! `iron_text` (plans/specs/text.md §2–3). One function, [`measure`], so
//! bounds, picking, the renderer and the caret all agree on where a text's
//! glyphs are.

use crate::{NodeId, StoreCore, Value};
use iron_text::{Align, StyleRun, TextLayout, TextStyle, VAlign};
use kurbo::Rect;
use std::sync::Arc;

/// The path of a declared property, looked up by its name once.
macro_rules! leaf {
    ($name:literal) => {{
        static PATH: std::sync::LazyLock<crate::LeafPath> = std::sync::LazyLock::new(|| $name.parse().expect("declared leaf"));
        *PATH
    }};
}

/// How a text node's box sizes (the `text.sizing` leaf).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sizing {
    AutoWidth,
    AutoHeight,
    Fixed,
}

impl Sizing {
    pub fn parse(s: &str) -> Sizing {
        match s {
            "auto_height" => Sizing::AutoHeight,
            "fixed" => Sizing::Fixed,
            _ => Sizing::AutoWidth,
        }
    }
}

/// A measured text node.
#[derive(Clone, Debug)]
pub struct Measured {
    pub layout: Arc<TextLayout>,
    /// The node's box, round its origin: what bounds, picking and the
    /// selection outline use. Its corner is the origin, unless the text is
    /// placed by another point (`text.anchor`, `text.baseline`).
    pub frame: Rect,
    /// Where the layout's origin sits from the node's.
    pub offset: kurbo::Vec2,
    pub sizing: Sizing,
}

/// What a value reads as on a text node. `content` is a string leaf, but
/// a runtime signal or a binding may hand it a number or a quantity; those
/// show as `fmt` would show them, never as an error.
pub fn display(v: &Value) -> String {
    match v {
        Value::Str(s) | Value::Enum(s) => s.clone(),
        Value::Number(n) => crate::expr::format_number(*n, None),
        Value::Bool(b) => b.to_string(),
        Value::Quantity { si, dim } => crate::units::format(*si, *dim),
        other => format!("{other:?}"),
    }
}

/// The node's `font` leaves as a style.
pub fn style(store: &dyn crate::reads::Reads, id: NodeId) -> TextStyle {
    let read = |leaf: crate::LeafPath| store.resolved(id, leaf);
    let num = |leaf: crate::LeafPath, d: f64| read(leaf).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(d);
    let word = |leaf: crate::LeafPath| read(leaf).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    let family = word(leaf!("font.family"));
    TextStyle {
        family: if family.is_empty() { iron_text::DEFAULT_FAMILY.to_owned() } else { family },
        size: num(leaf!("font.size"), 24.0).clamp(0.5, 4096.0) as f32,
        weight: num(leaf!("font.weight"), 400.0).clamp(1.0, 1000.0) as f32,
        italic: read(leaf!("font.italic")) == Some(Value::Bool(true)),
        line_height: num(leaf!("font.line_height"), 0.0) as f32,
        letter_spacing: num(leaf!("font.letter_spacing"), 0.0) as f32,
        align: Align::parse(&word(leaf!("font.align"))),
        tabular: read(leaf!("font.tabular")) == Some(Value::Bool(true)),
        underline: read(leaf!("font.underline")) == Some(Value::Bool(true)),
        strike: read(leaf!("font.strike")) == Some(Value::Bool(true)),
    }
}

/// The node's text as it should read now.
pub fn content(store: &dyn crate::reads::Reads, id: NodeId) -> String {
    store.resolved(id, leaf!("text.content")).map(|v| display(&v)).unwrap_or_default()
}

/// The node's style runs (`text.runs`), valid for its current content.
pub fn runs(store: &dyn crate::reads::Reads, id: NodeId) -> Vec<StyleRun> {
    runs_of(store, id, &content(store, id))
}
fn runs_of(store: &dyn crate::reads::Reads, id: NodeId, text: &str) -> Vec<StyleRun> {
    match store.resolved(id, leaf!("text.runs")).as_ref().and_then(|v| v.as_str()) {
        None | Some("") => vec![],
        Some(json) => iron_text::runs::normalize(text, iron_text::runs::parse(json)),
    }
}

/// Lay out a text node with its current content and style.
pub fn measure(store: &dyn crate::reads::Reads, id: NodeId) -> Measured {
    let text = content(store, id);
    measure_with(store, id, &text, &runs_of(store, id, &text))
}

/// Lay out a text node as if its content were `text` styled by `runs` (the
/// editor's draft).
pub fn measure_with(store: &dyn crate::reads::Reads, id: NodeId, text: &str, runs: &[StyleRun]) -> Measured {
    let read = |leaf: crate::LeafPath| store.resolved(id, leaf);
    let num = |leaf: crate::LeafPath, d: f64| read(leaf).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(d);
    let sizing = Sizing::parse(read(leaf!("text.sizing")).and_then(|v| v.as_str().map(str::to_owned)).as_deref().unwrap_or("auto_width"));
    laid(store, id, text, runs, sizing, (num(leaf!("size.w"), 100.0), num(leaf!("size.h"), 100.0)))
}

/// Those words in a box of this kind and size, whatever the text's own is.
fn laid(store: &dyn crate::reads::Reads, id: NodeId, text: &str, runs: &[StyleRun], sizing: Sizing, (w, h): (f64, f64)) -> Measured {
    let read = |leaf: crate::LeafPath| store.resolved(id, leaf);
    let style = style(store, id);
    let (w, h) = (w.max(1.0), h.max(1.0));
    // A table's cell: its box is the whole cell, its words inset by the
    // table's padding (layout-and-tables.md §3).
    let [px, py] = cell_pad(store, id);
    let layout = iron_text::engine().layout(text, &style, runs, (sizing != Sizing::AutoWidth).then_some((w - 2.0 * px).max(1.0)));
    let (fw, fh) = match sizing {
        Sizing::AutoWidth => (layout.width + 2.0 * px, layout.height + 2.0 * py),
        Sizing::AutoHeight => (w, layout.height + 2.0 * py),
        Sizing::Fixed => (w, h),
    };
    let valign = VAlign::parse(read(leaf!("font.valign")).and_then(|v| v.as_str().map(str::to_owned)).as_deref().unwrap_or("top"));
    let dy = if sizing == Sizing::Fixed { valign.offset(layout.height, fh - 2.0 * py) } else { 0.0 };
    let offset = kurbo::Vec2::new(px, py + dy);
    let point = point(store, id, fw, fh, || {
        let (base, capitals) = layout.first_line();
        (offset.y + base, capitals)
    });
    Measured { layout, frame: Rect::new(0.0, 0.0, fw, fh) - point, offset: offset - point, sizing }
}

/// The point of a text's box, `w` by `h`, that its place is. `line` says
/// where its first line's letters stand in the box, and how tall capitals are.
fn point(store: &dyn crate::reads::Reads, id: NodeId, w: f64, h: f64, line: impl FnOnce() -> (f64, f64)) -> kurbo::Vec2 {
    let read = |leaf: crate::LeafPath| store.resolved(id, leaf);
    let (anchor, baseline) = (read(leaf!("text.anchor")), read(leaf!("text.baseline")));
    let [anchor, baseline] = [&anchor, &baseline].map(|v| v.as_ref().and_then(|v| v.as_str()).unwrap_or_default());
    point_of(anchor, baseline, w, h, line)
}
fn point_of(anchor: &str, baseline: &str, w: f64, h: f64, line: impl FnOnce() -> (f64, f64)) -> kurbo::Vec2 {
    let across = match anchor {
        "middle" => w / 2.0,
        "end" => w,
        _ => 0.0,
    };
    let down = match baseline {
        "middle" => h / 2.0,
        "bottom" => h,
        "alphabetic" => line().0,
        "capitals" => {
            let (base, tall) = line();
            base - tall / 2.0
        }
        _ => 0.0,
    };
    kurbo::Vec2::new(across, down)
}

/// Place a text by another point of its box and leave it where it is.
pub fn place_by(store: &StoreCore, id: NodeId, anchor: Option<&str>, baseline: Option<&str>) -> Vec<crate::Op> {
    use crate::{Op, Slot};
    let word = |leaf: crate::LeafPath| store.resolved(id, leaf).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    let m = measure(store, id);
    let anchor = anchor.map_or_else(|| word(leaf!("text.anchor")), str::to_owned);
    let baseline = baseline.map_or_else(|| word(leaf!("text.baseline")), str::to_owned);
    let was = -m.frame.origin().to_vec2();
    let (base, capitals) = m.layout.first_line();
    let now = point_of(&anchor, &baseline, m.frame.width(), m.frame.height(), || (m.offset.y - m.frame.y0 + base, capitals));
    let at = kurbo::Affine::new(store.local_affine(id).0) * (now - was).to_point();
    let set = |path, v| Op::Set { id, path, slot: Slot::Const(v) };
    let mut ops = vec![set(leaf!("text.anchor"), Value::Enum(anchor)), set(leaf!("text.baseline"), Value::Enum(baseline))];
    for (path, v) in [(leaf!("transform2d.x"), at.x), (leaf!("transform2d.y"), at.y)] {
        // One that a formula says stays where the formula has it.
        if store.tree().leaf(id, path).is_none_or(|s| s.constant().is_some()) {
            ops.push(set(path, Value::Number((v * 1e6).round() / 1e6)));
        }
    }
    ops
}

/// That point in a box a layout or a constraint is about to give the text,
/// which is then sized so.
pub(crate) fn placed_at(store: &dyn crate::reads::Reads, id: NodeId, sizing: Sizing, w: f64, h: f64) -> kurbo::Vec2 {
    point(store, id, w, h, || {
        let text = content(store, id);
        let m = laid(store, id, &text, &runs_of(store, id, &text), sizing, (w, h));
        (m.offset.y - m.frame.y0 + m.layout.first_line().0, m.layout.first_line().1)
    })
}

/// How far a text's words sit inside its box: a table's cell padding, or
/// nothing for any other text.
pub fn cell_pad(store: &dyn crate::reads::Reads, id: NodeId) -> [f64; 2] {
    let doc = store.tree();
    let row = doc.live(id).and_then(|n| n.parent).filter(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "row"));
    match row.and_then(|r| crate::table::table_of(doc, r)) {
        Some(t) => {
            let num = |leaf: crate::LeafPath, d: f64| store.resolved(t, leaf).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(d).max(0.0);
            [num(leaf!("table.pad_x"), 12.0), num(leaf!("table.pad_y"), 8.0)]
        }
        None => [0.0, 0.0],
    }
}

/// A page's own background as black or white, whichever shows on it. None
/// when it follows the theme.
fn against(store: &dyn crate::reads::Reads, page: NodeId) -> Option<[f32; 4]> {
    let get = |leaf: &str| store.resolved(page, leaf.parse().expect("declared leaf"));
    if get("composition.background").is_none_or(|v| v.as_str() != Some("custom")) {
        return None;
    }
    let [r, g, b, _] = get("composition.background_color")?.as_color()?;
    let v = if 0.299 * r + 0.587 * g + 0.114 * b > 0.5 { 0.0 } else { 1.0 };
    Some([v, v, v, 1.0])
}

/// The colour new words on `page` start in. A page that follows the theme
/// gives the theme's ink, which stays readable when the theme changes; one
/// with its own background gives black or white.
pub fn ink(store: &dyn crate::reads::Reads, page: NodeId) -> crate::Slot {
    match against(store, page) {
        Some(c) => crate::Slot::Const(Value::Color(c)),
        None => crate::Slot::bound(crate::Expr::parse("@ink").expect("a colour token")),
    }
}

/// The colour words with no fill of their own are drawn in, as [`ink`].
pub fn readable(store: &dyn crate::reads::Reads, id: NodeId, dark: bool) -> [f32; 4] {
    let page = crate::composition::composition_of(store.tree(), id);
    page.and_then(|p| against(store, p)).unwrap_or_else(|| {
        let (_, light, night) = crate::palette::BUILT_IN.iter().find(|t| t.0 == "ink").expect("built in");
        crate::palette::hex(if dark { night } else { light })
    })
}

/// Plain text pasted onto the canvas (plans/specs/text.md §7): a fragment of
/// one `auto_width` text node in the default style and black, its box
/// centred on `centre`, for the paste path to place like any other.
pub fn fragment(text: &str, centre: [f64; 2], color: crate::Slot) -> Result<crate::copy::Fragment, String> {
    use crate::facet::{Fill, Font, Name, Text, Transform2d};
    use crate::{Actor, Affine2, LeafStruct, Op, OrderKey, Slot, TransactionInput, TypeId};
    use std::collections::BTreeMap;
    // Line endings as the editor keeps them; trailing ones dropped.
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim_end_matches('\n');
    let l = iron_text::engine().layout(text, &TextStyle::default(), &[], None);
    let mut store = StoreCore::new();
    let [page, id] = store.authored().next_ids(2)[..] else { unreachable!("two ids") };
    let mut t = Transform2d::default();
    t.x = Slot::Const(Value::Number((centre[0] - l.width * 0.5).round()));
    t.y = Slot::Const(Value::Number((centre[1] - l.height * 0.5).round()));
    let mut body = Text::default();
    body.content = Slot::Const(Value::Str(text.to_owned()));
    let mut fill = Fill::default();
    fill.color = color;
    let mut name = Name::default();
    let first_line: String = text.lines().next().unwrap_or("").chars().take(40).collect();
    name.text = Slot::Const(Value::Str(if first_line.is_empty() { "Text".into() } else { first_line }));
    let ops = vec![crate::copy::scratch_page(page), Op::Create { id, ty: TypeId::lookup("text").expect("registered"), parent: Some(page), order: OrderKey::first(), facets: vec![t.wrap(), body.wrap(), Font::default().wrap(), fill.wrap(), name.wrap()] }];
    store
        .apply(TransactionInput { label: "paste text".into(), actor: Actor::System, ts: 0, idempotency_key: None, ops, exact: false })
        .map_err(|e| format!("the text did not apply: {e:?}"))?;
    Ok(crate::copy::Fragment {
        doc: crate::copy::lift(store.authored(), page),
        roots: vec![id],
        extras: Vec::new(),
        homes: BTreeMap::from([(id, (None, OrderKey::first()))]),
        parent_world: BTreeMap::from([(id, Affine2::IDENTITY)]),
        externals: BTreeMap::new(),
        origin: "text".into(),
        dropped: Vec::new(),
    })
}
