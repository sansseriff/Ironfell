//! Advance widths for measuring text outside the engine (bitter-lesson
//! `BL-15`): a code model runs in a worker with no font stack, so it sums
//! these, measured here with the same layout the canvas draws with, plus
//! the kerning between printable ASCII pairs; `tests/metrics.rs` bounds the
//! error.

use crate::{TextStyle, engine};

/// Where the table is kept, from the repository root.
pub const FILE: &str = "src-ui/model/text-metrics.json";

/// The weights measured; others take the nearest.
pub const WEIGHTS: [f32; 4] = [400.0, 500.0, 600.0, 700.0];

/// The size measured at, px: advances are stored per px of font size.
const SIZE: f32 = 100.0;

/// The characters measured: Latin, Greek, and the symbols engineering labels use.
pub fn chars() -> Vec<char> {
    let mut cs: Vec<char> = (0x20u32..=0x7e).chain(0xa0..=0x17f).chain(0x391..=0x3c9).filter_map(char::from_u32).collect();
    cs.extend("–—‘’“”•…′″→←↑↓↔⇒≈≠≤≥±×÷−∞√∑∫∂∆∇Ω·₀₁₂₃₄₅₆₇₈₉⁰¹²³⁴⁵⁶⁷⁸⁹ⁿ€".chars());
    cs.sort_unstable();
    cs.dedup();
    cs
}

fn style(weight: f32) -> TextStyle {
    TextStyle { size: SIZE, weight, ..TextStyle::default() }
}

/// A one-line text's width, px, at [`SIZE`].
pub fn width(text: &str, weight: f32) -> f64 {
    engine().layout(text, &style(weight), &[], None).width
}

/// One character's advance per px of size: ten of it between two Hs, less
/// the two Hs, so a space (trimmed at a line's end) is measured too.
fn advance(c: char, weight: f32) -> f64 {
    let run: String = std::iter::repeat_n(c, 10).collect();
    (width(&format!("H{run}H"), weight) - width("HH", weight)) / 10.0 / SIZE as f64
}

/// `{ weights: { "400": { advances: { "a": 0.55, … }, fallback, kern: { "Ta": -0.07, … } }, … }, line, ascent }`:
/// per px of font size; `line` is a line's height, `ascent` the baseline's
/// depth below the top.
pub fn table() -> serde_json::Value {
    let round = |x: f64| (x * 10_000.0).round() / 10_000.0;
    let probe = engine().layout("Hg", &style(400.0), &[], None);
    let baseline = probe.segments(&[]).first().map_or(0.0, |s| s.2);
    let weights: serde_json::Map<String, serde_json::Value> = WEIGHTS
        .iter()
        .map(|&w| {
            let advances: serde_json::Map<String, serde_json::Value> = chars().into_iter().map(|c| (c.to_string(), round(advance(c, w)).into())).collect();
            let fallback = round(advance('n', w));
            // Pairs whose kerning moves them by a fiftieth of an em or more.
            let ascii: Vec<char> = (0x21u8..=0x7e).map(char::from).collect();
            let alone: Vec<f64> = ascii.iter().map(|&c| width(&c.to_string(), w)).collect();
            let mut kern = serde_json::Map::new();
            for (i, &a) in ascii.iter().enumerate() {
                for (j, &b) in ascii.iter().enumerate() {
                    let k = (width(&format!("{a}{b}"), w) - alone[i] - alone[j]) / SIZE as f64;
                    if k.abs() >= 0.005 {
                        kern.insert(format!("{a}{b}"), round(k).into());
                    }
                }
            }
            ((w as u32).to_string(), serde_json::json!({ "advances": advances, "fallback": fallback, "kern": kern }))
        })
        .collect();
    serde_json::json!({ "family": crate::catalog::DEFAULT_FAMILY, "weights": weights, "line": round(probe.height / SIZE as f64), "ascent": round(baseline / SIZE as f64) })
}
