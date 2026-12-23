fn field<'a>(value: &'a mut iron_document::Value, name: &str) -> Option<&'a mut iron_document::Value> {
    let iron_document::Value::Record { shape, vals } = value else { return None };
    std::sync::Arc::make_mut(vals).get_mut(shape.index(name)?)
}

use iron_document::NodeId;
// Resolve scalar data and all point batches as one immutable query answer.
// Store sequence checks therefore reject both halves of a stale publication.
pub(super) fn unpack_points(payload: &serde_json::Value, xy: &[f32]) -> Result<iron_document::Value, String> {
    use iron_document::{Dim, Value};
    use std::sync::Arc;
    let invalid = || "invalid point batch".to_owned();
    if xy.len() > 200_000 || !xy.iter().all(|v| v.is_finite()) { return Err(invalid()); }
    let mut result = iron_document::query::from_plain(payload);
    let Some(Value::List(scene)) = field(&mut result, "scene") else { return Err(invalid()) };
    let mut rest = xy;
    for item in Arc::make_mut(scene) {
        if item.field("kind").and_then(Value::as_str) != Some("points") { continue; }
        let count = item.field("pointCount").and_then(Value::as_f64).ok_or_else(invalid)?;
        if count.fract() != 0. || !(0.0..=100_000.).contains(&count) { return Err(invalid()); }
        let (points, tail) = rest.split_at_checked(count as usize * 2).ok_or_else(invalid)?;
        rest = tail;
        if points.is_empty() { continue; }
        let column = |i: usize| Value::series(points.chunks_exact(2).map(|p| p[i] as f64).collect::<Vec<_>>(), Dim::NONE);
        let series = Value::record("record", [("xs", column(0)), ("ys", column(1)), ("dots", Value::Bool(true))]);
        *field(item, "d").ok_or_else(invalid)? = Value::record("record", [("series", series)]);
    }
    if !rest.is_empty() { return Err(invalid()); }
    Ok(result)
}

/// Reconstitute immutable numeric series wherever the kernel placed them.
/// A shared array is decoded once. Retain an equal series from the previous
/// publication so unchanged mesh streams compare by identity downstream.
pub(super) fn unpack_columns(payload: &mut serde_json::Value, packet: &[f32], old: Option<&iron_document::Value>) -> Result<iron_document::Value, String> {
    use iron_document::{Dim, Value};
    use std::sync::Arc;
    let Some(layout) = payload.as_object_mut().and_then(|p| p.remove("__ironColumns")) else {
        return unpack_points(payload, packet);
    };
    let invalid = || "invalid model column packet".to_owned();
    let xy = layout.get("xy").and_then(|n| n.as_u64()).and_then(|n| usize::try_from(n).ok()).ok_or_else(invalid)?;
    let (points, mut tail) = packet.split_at_checked(xy).ok_or_else(invalid)?;
    let mut result = if xy == 0 { iron_document::query::from_plain(payload) } else { unpack_points(payload, points)? };
    let layout: Vec<(usize, bool)> = serde_json::from_value(layout["streams"].clone()).map_err(|_| invalid())?;
    let mut columns = Vec::with_capacity(layout.len());
    for (n, indices) in layout {
        let (raw, rest) = tail.split_at_checked(n).ok_or_else(invalid)?;
        if !indices && !raw.iter().all(|x| x.is_finite()) {
            return Err(invalid());
        }
        columns.push((raw, indices, None));
        tail = rest;
    }
    if !tail.is_empty() { return Err(invalid()); }

    fn restore(value: &mut Value, old: Option<&Value>, columns: &mut [(&[f32], bool, Option<Value>)]) -> Result<(), String> {
        let invalid = || "invalid model column reference".to_owned();
        if let Some(index) = value.field("__ironColumn") {
            let i = index.as_f64().filter(|n| *n >= 0. && n.fract() == 0.).ok_or_else(invalid)?;
            let (raw, unsigned, cached) = columns.get_mut(i as usize).ok_or_else(invalid)?;
            *value = cached.get_or_insert_with(|| {
                let number = |v: &f32| if *unsigned { v.to_bits() as f64 } else { *v as f64 };
                if let Some(previous) = old
                    && let Some((series, dim)) = previous.as_series()
                    && dim == Dim::NONE && series.len() == raw.len()
                    && raw.iter().map(number).eq(series.iter().copied())
                {
                    return previous.clone();
                }
                Value::series(raw.iter().map(number).collect::<Arc<[f64]>>(), Dim::NONE)
            }).clone();
            return Ok(());
        }
        match value {
            Value::Record { shape, vals } => {
                for (key, item) in shape.keys().iter().zip(Arc::make_mut(vals)) {
                    restore(item, old.and_then(|v| v.field(key)), columns)?;
                }
            }
            Value::List(items) => {
                for (i, item) in Arc::make_mut(items).iter_mut().enumerate() {
                    let prev = match old { Some(Value::List(v)) => v.get(i), _ => None };
                    restore(item, prev, columns)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    if let Some(data) = field(&mut result, "data") {
        restore(data, old.and_then(|v| v.field("data")), &mut columns)?;
    }
    if let Some(Value::List(rows)) = field(&mut result, "scene") {
        let prior = old.and_then(|v| v.field("scene"));
        for (i, row) in Arc::make_mut(rows).iter_mut().enumerate() {
            let Some(mesh) = field(row, "geometry") else { continue };
            let prev = match prior { Some(Value::List(v)) => v.get(i), _ => None };
            restore(mesh, prev.and_then(|v| v.field("geometry")), &mut columns)?;
        }
    }
    if columns.iter().any(|(_, _, v)| v.is_none()) { return Err(invalid()); }
    Ok(result)
}

/// A code model's answer, resolved: its value, and what an action it ran
/// set (`writes`, bitter-lesson BL-5), applied as one undo step. Whether
/// the answer was the one waited for.
pub fn take_answer(store: &mut iron_document::Store, node: NodeId, seq: u64, ok: bool, mut payload: serde_json::Value) -> bool {
    let writes = payload.as_object_mut().and_then(|p| p.remove("writes"));
    let action = payload.as_object_mut().and_then(|p| p.remove("action")).and_then(|a| a.as_str().map(str::to_owned));
    let result = if !ok {
        Err(payload.as_str().map_or_else(|| payload.to_string(), str::to_owned))
    } else if let Some(_packet) = payload.as_object_mut().and_then(|p| p.remove("__ironPointPacket")) {
        #[cfg(target_arch = "wasm32")]
        let points = crate::web_ffi::take_points(&node.to_string(), seq as f64)
            .filter(|a| a.length() <= 32_000_000).map(|a| a.to_vec());
        #[cfg(not(target_arch = "wasm32"))]
        let points = serde_json::from_value::<Vec<f32>>(_packet).ok();
        points.ok_or_else(|| "missing point packet".to_owned()).and_then(|xy| {
            let old = store.resolved(node, "query.value".parse().unwrap());
            unpack_columns(&mut payload, &xy, old.as_ref())
        })
    } else { Ok(iron_document::query::from_plain(&payload)) };
    // A model that runs every frame has moved on before an action answers.
    let apply_writes = store.take_action(seq) && result.is_ok();
    let taken = store.resolve_query(node, seq, result);
    if apply_writes && let Some(writes) = writes {
        let label = action.unwrap_or_else(|| "action".to_owned());
        if let Err(why) = store.apply_action_writes(node, &writes, &label, iron_document::Actor::Human, 0) {
            store.fail_query(node, why);
        }
    }
    taken
}
