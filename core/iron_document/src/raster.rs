//! A `raster`'s pixels (bitter-lesson BL-6): its values coloured by its
//! palette or colormap, one RGBA texel per cell, sRGB bytes, row by row.

use crate::id::NodeId;
use crate::reads::Reads;
use crate::value::Value;

/// Colormap stops, evenly spaced from low to high (sRGB, 0–255).
fn stops(name: &str) -> &'static [[u8; 3]] {
    match name {
        "magma" => &[[0, 0, 4], [59, 15, 112], [140, 41, 129], [222, 73, 104], [254, 159, 109], [252, 253, 191]],
        "gray" => &[[0, 0, 0], [255, 255, 255]],
        "rdbu" => &[[5, 48, 97], [67, 147, 195], [247, 247, 247], [214, 96, 77], [103, 0, 31]],
        _ => &[[68, 1, 84], [59, 82, 139], [33, 145, 140], [94, 201, 98], [253, 231, 37]],
    }
}

/// A colour's channels as bytes (colours hold sRGB channels, as `#rrggbb` writes them).
fn bytes(c: [f32; 4]) -> [u8; 4] {
    c.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8)
}

const COLOURS: usize = 4096;

fn premultiplied([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let by = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
    [by(r), by(g), by(b), a]
}

/// `t` (0–1) along evenly spaced stops, linearly between them.
fn along(stops: &[[u8; 4]], t: f64) -> [u8; 4] {
    if stops.len() == 1 {
        return stops[0];
    }
    let x = t.clamp(0.0, 1.0) * (stops.len() - 1) as f64;
    let i = (x.floor() as usize).min(stops.len() - 2);
    let f = x - i as f64;
    std::array::from_fn(|k| (stops[i][k] as f64 + (stops[i + 1][k] as f64 - stops[i][k] as f64) * f).round() as u8)
}

/// The raster's size in cells and its texels, premultiplied, or `None` when it
/// has no values. At most 4096 cells a side.
pub fn rgba(store: &dyn Reads, id: NodeId) -> Option<(u32, u32, Vec<u8>)> {
    match &store.resolved(id, "raster.values".parse().expect("declared leaf"))? {
        Value::Array(a) if a.kind() == 0 => texels(store, id, &a.f32s()),
        v @ (Value::Series { .. } | Value::Array(_)) => texels(store, id, v.numbers().expect("numbers")),
        Value::List(items) => texels(store, id, &items.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect::<Vec<_>>()),
        _ => None,
    }
}

fn texels<T: Copy + Into<f64>>(store: &dyn Reads, id: NodeId, values: &[T]) -> Option<(u32, u32, Vec<u8>)> {
    let get = |leaf: &str| store.resolved(id, leaf.parse().expect("declared leaf"));
    let num = |leaf: &str| get(leaf).and_then(|v| v.as_f64()).filter(|x| x.is_finite());
    let cols = num("raster.cols").unwrap_or(1.0).clamp(1.0, 4096.0) as usize;
    let rows = num("raster.rows").unwrap_or((values.len() / cols) as f64).clamp(1.0, 4096.0) as usize;
    let finite = || values.iter().map(|x| (*x).into()).filter(|x: &f64| x.is_finite());
    let lo = num("raster.lo").or_else(|| finite().reduce(f64::min)).unwrap_or(0.0);
    let hi = num("raster.hi").or_else(|| finite().reduce(f64::max)).unwrap_or(1.0);
    let palette: Vec<[u8; 4]> = match get("raster.palette") {
        Some(Value::List(items)) => items.iter().filter_map(|c| match c {
            Value::Color(c) => Some(bytes(*c)),
            Value::Str(s) | Value::Enum(s) => crate::compose::hex_color(s).and_then(|v| match v {
                Value::Color(c) => Some(bytes(c)),
                _ => None,
            }),
            _ => None,
        }).collect(),
        _ => Vec::new(),
    };
    let palette = if palette.is_empty() {
        let name = get("raster.colormap").and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
        stops(&name).iter().map(|&[r, g, b]| [r, g, b, 255]).collect()
    } else {
        palette
    };
    let span = if hi > lo { hi - lo } else { 1.0 };
    // Every colour there is, so that a cell only looks its own up. A step is less than half a level of any channel.
    let table: Vec<[u8; 4]> = (0..=COLOURS).map(|i| premultiplied(along(&palette, i as f64 / COLOURS as f64))).collect();
    let scale = COLOURS as f64 / span;
    let mut out = vec![0u8; cols * rows * 4];
    for (px, v) in out.as_chunks_mut().0.iter_mut().zip(values) {
        let v: f64 = (*v).into();
        if v.is_finite() {
            // Out of range is held at the end.
            *px = table[(((v - lo) * scale + 0.5) as usize).min(COLOURS)];
        }
    }
    Some((cols as u32, rows as u32, out))
}
