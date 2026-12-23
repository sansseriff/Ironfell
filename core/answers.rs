use iron_document::NodeId;
// Resolve scalar data and all point batches as one immutable query answer.
// Store sequence checks therefore reject both halves of a stale publication.
pub(super) fn unpack_points(payload: &serde_json::Value, xy: &[f32]) -> Result<iron_document::Value, String> {
    use iron_document::{Dim, Value};
    use std::sync::Arc;
    fn field<'a>(value: &'a mut Value, name: &str) -> Option<&'a mut Value> {
        let Value::Record { shape, vals } = value else { return None };
        Arc::make_mut(vals).get_mut(shape.index(name)?)
    }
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
            .filter(|a| a.length() <= 200_000).map(|a| a.to_vec());
        #[cfg(not(target_arch = "wasm32"))]
        let points = serde_json::from_value::<Vec<f32>>(_packet).ok();
        points.ok_or_else(|| "missing point packet".to_owned()).and_then(|xy| unpack_points(&payload, &xy))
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
