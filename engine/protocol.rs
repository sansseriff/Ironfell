//! Positional wire signatures shared with generate-ui-protocol.py. The editor
//! decodes each operation in its owning module.
macro_rules! commands {
    ($($op:ident($($field:ident: $ty:ty),*);)*) => {
        pub fn arity(name: &str) -> Option<usize> {
            match name {
                $(stringify!($op) => Some(<[&str]>::len(&[$(stringify!($field)),*])),)*
                // Direct editor actions, outside the typed document client.
                "undo" | "redo" => Some(0),
                _ => None,
            }
        }
    };
}

pub fn check_arity(name: &str, count: usize) -> Result<(), String> {
    let expected = arity(name).ok_or_else(|| format!("unknown document operation: {name}"))?;
    if count != expected {
        return Err(format!("expected {expected} arguments, got {count}"));
    }
    Ok(())
}

commands! {
    load(text: String);
    save();
    scope_info();
    room_open(request: Open);
    room_exchange(id: String, client: u32, frames: Vec<String>);
    scope_open(id: String, snapshot: String, log: Vec<String>, read_only: bool);
    scope_assign(id: String);
    scope_template();
    narrative_list();
    narrative_read(source: String);
    narrative_edit(source: String, edits: String, steps: String, label: String, actor: String);
    narrative_end(source: String, change: String, step: String);
    narrative_create(name: String, markdown: String, actor: String);
    narrative_markdown(source: String, ids: bool);
    timeline_axis(fields: String);
    workspace_strip();
    state_key(key: String);
    machine_view(node: String);
    timeline_rows(panel: String);
    timeline_key(action: String, clip: String);
    inspect_animate(node: String, leaf: String, action: String);
    clock_read();
    clock_set(fields: String);
    narrative_go(source: String, step: String, how: String);
    narrative_at(source: String, step: String, far: f64);
    narrative_stop(source: String);
    narrative_probe(node: String, action: String);
    narrative_targets(query: String);
    narrative_value(expression: String);
    scope_log(since: u64);
    view(query_json: String);
    apply(transaction_json: String, expect_version: u32, instance: String);
    build_info();
    frame_stats();
    problems();
    engine_log(since: u64);
    engine_log_clear();
    stress(shapes: u32);
    meters(n: u32);
    snapping(enabled: bool);
    raster(enabled: bool, budget_mb: u32);
    spatial(enabled: bool);
    signals();
    producer(name: String, action: String);
    timings(reset: bool);
    make_component(ids: String, name: String);
    author(verb: String, args: String);
    detach(entity: String);
    table(spec: String);
    computed(node: String);
    view_camera(panel: String);
    follow_peer(client: u32);
    scope_freeze(id: String, client: Option<u32>);
    clear_peers(id: String, client: u32);
    view_context(panel: String);
    contexts();
    picture(source: String, region: Option<Vec<f64>>, density: Option<f64>, panel: Option<String>);
    picture_poll(ticket: u64, cancel: bool);
    edit_plan(xml: String);
    edit_math_sources(xml: String);
    edit_plan_math(xml: String, equations: Json);
    netlist(sheet: String);
    netlists(sheets: Vec<String>);
    entities();
    port_candidates(port: String);
    reset_state(entity: String);
    index(focus: Vec<String>);
    table_edit(table: String, verb: String, cells: String);
    link(a: String, b: String, keep: String, actor: String);
    layers(source: String, open_json: String);
    select(items_json: String, mode: String);
    counterparts(node: String);
    to_path(node: String, force: bool);
    export_svg(scope: String);
    image_asset(hash: String, png: String);
    image_assets(snapshot: String);
    image_demand(source: Option<String>);
    import_image_plane(composition: String, name: String, hash: String);
    import_svg(text: String);
    import_svg_flat(text: String);
    focus(node: String);
    selection();
    version();
    doc_tree(query_json: String);
    scene_views(include_items: bool, scope: Option<String>);
    doc_find(query_json: String);
    doc_changes(since: u64);
    spatial_query(query_json: String);
    agent_undo(instance: String);
    tx_apply(request: CommitRequest, instance: String);
    tx_plan(intents: Vec<Json>, instance: String);
    query_lags();
    settled(nodes: Vec<String>);
    settled_page(source: String);
    model_status(nodes: Vec<String>);
    inspect_list(node: String, input: String, edit: String);
    library_list();
    library_describe(name: String);
    trial_source(node: String, source: String);
    leaf_json(nodes: Vec<String>, leaf: String);
    inspect(node: String);
    inspect_nodes(nodes: Vec<String>);
    connections(node: String);
    component(node: String, kind: String, add: bool);
    inspect_patch(node: String, patch: String);
    inspect_scrub(node: String, leaf: String, phase: String, token: u32, value: f64, options: Option<String>);
    colors(node: String);
    tokens();
    inspect_set(node: String, leaf: String, text: String);
    compositions();
    composition_info(source: String);
    latency(panel: String, fields: String);
    render_inspector(panel: String);
    render_inspector_options(panel: String, options: String);
    set_run_mode(source: String, mode: String);
    schema();
    commands();
    inspect_bind(node: String, leaf: String, expr: String);
    text_style(node: String, patch: String);
    text_point(node: String, patch: String);
    fonts();
    query_result(node: String, seq: u64, ok: bool, payload: Json);
    font_previews(names: Vec<String>);
}

#[cfg(test)]
#[test]
fn response_shapes_reject_drift() {
    use crate::reply_checks::validate;
    assert!(validate("version", r#"{"version":2,"instance":"a","scope":null}"#).is_ok());
    assert!(validate("version", r#"{"version":2,"instance":42}"#).is_err());
    assert!(validate("tx_plan", r#"{"ok":true,"version":2,"aliases":{},"models":[]}"#).is_err());
    assert!(validate("tx_apply", r#"{"ok":false,"error":"replaced"}"#).is_ok());
    assert!(validate("scope_log", r#"{"pending":true}"#).is_ok());
    assert!(validate("image_demand", r#"["a",2]"#).is_err());
}
