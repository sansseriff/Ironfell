//! Transport-neutral document dispatch. Behavior stays in engine_api; this
//! allowlist only decodes the existing document-call protocol.
use crate::WorkerApp;
use serde::de::DeserializeOwned;
use serde_json::Value;
fn arity(args:&[Value],expected:usize)->Result<(),String>{
    if args.len()==expected {Ok(())} else {Err(format!("expected {expected} arguments, got {}",args.len()))}
}
fn argument<T:DeserializeOwned>(args:&[Value],index:usize)->Result<T,String>{
    serde_json::from_value(args.get(index).cloned().unwrap_or(Value::Null)).map_err(|e|format!("argument {index}: {e}"))
}
pub fn call(app:&mut WorkerApp,name:&str,args:&[Value])->Result<String,String>{
    let text = match name {
        "load" => { arity(args,1)?; crate::engine_api::document_load(app,argument::<String>(args,0)?)?; String::new() },
        "save" => { arity(args,0)?; crate::engine_api::document_save(app) },
        "scope_info" => { arity(args,0)?; crate::engine_api::scope_info(app) },
        "room_open" => { arity(args,1)?; crate::engine_api::room_open(app,argument::<crate::engine_api::RoomOpen>(args,0)?)? },
        "room_exchange" => { arity(args,3)?; crate::engine_api::room_exchange(app,argument::<String>(args,0)?,argument::<u32>(args,1)?,argument::<Vec<String>>(args,2)?)? },
        "scope_open" => { arity(args,4)?; crate::engine_api::scope_open(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<Vec<String>>(args,2)?,argument::<bool>(args,3)?)? },
        "scope_assign" => { arity(args,1)?; crate::engine_api::scope_assign(app,argument::<String>(args,0)?)? },
        "scope_template" => { arity(args,1)?; crate::engine_api::scope_template(app,argument::<String>(args,0)?)? },
        "narrative_list" => { arity(args,0)?; crate::engine_api::narrative_list(app) },
        "narrative_read" => { arity(args,1)?; crate::engine_api::narrative_read(app,argument::<String>(args,0)?) },
        "narrative_edit" => { arity(args,4)?; crate::engine_api::narrative_edit(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?,argument::<String>(args,3)?) },
        "narrative_create" => { arity(args,3)?; crate::engine_api::narrative_create(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?) },
        "narrative_markdown" => { arity(args,1)?; crate::engine_api::narrative_markdown(app,argument::<String>(args,0)?) },
        "timeline_axis" => { arity(args,1)?; crate::engine_api::timeline_axis(app,argument::<String>(args,0)?) },
        "workspace_strip" => { arity(args,0)?; crate::engine_api::workspace_strip(app) },
        "state_key" => { arity(args,1)?; crate::engine_api::state_key(app,argument::<String>(args,0)?) },
        "machine_view" => { arity(args,1)?; crate::engine_api::machine_view(app,argument::<String>(args,0)?) },
        "timeline_rows" => { arity(args,1)?; crate::engine_api::timeline_rows(app,argument::<String>(args,0)?) },
        "timeline_key" => { arity(args,2)?; crate::engine_api::timeline_key(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "inspect_animate" => { arity(args,3)?; crate::engine_api::inspect_animate(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?) },
        "clock_read" => { arity(args,0)?; crate::engine_api::clock_read(app) },
        "clock_set" => { arity(args,1)?; crate::engine_api::clock_set(app,argument::<String>(args,0)?) },
        "narrative_probe" => { arity(args,2)?; crate::engine_api::narrative_probe(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "narrative_targets" => { arity(args,1)?; crate::engine_api::narrative_targets(app,argument::<String>(args,0)?) },
        "narrative_values" => { arity(args,1)?; crate::engine_api::narrative_values(app,argument::<String>(args,0)?) },
        "scope_log" => { arity(args,1)?; crate::engine_api::scope_log(app,argument::<u64>(args,0)?)? },
        "view" => { arity(args,1)?; crate::engine_api::document_view(app,argument::<String>(args,0)?)? },
        "apply" => { arity(args,3)?; crate::engine_api::document_apply(app,argument::<String>(args,0)?,argument::<u32>(args,1)?,argument::<String>(args,2)?) },
        "build_info" => { arity(args,0)?; crate::engine_api::document_build_info(app) },
        "frame_stats" => { arity(args,0)?; crate::engine_api::document_frame_stats(app) },
        "problems" => { arity(args,0)?; crate::engine_api::document_problems(app) },
        "engine_log" => { arity(args,1)?; crate::engine_api::engine_log(app,argument::<u64>(args,0)?) },
        "engine_log_clear" => { arity(args,0)?; crate::engine_api::engine_log_clear(app) },
        "stress" => { arity(args,1)?; crate::engine_api::document_stress(app,argument::<u32>(args,0)?) },
        "meters" => { arity(args,1)?; crate::engine_api::document_meters(app,argument::<u32>(args,0)?) },
        "snapping" => { arity(args,1)?; crate::engine_api::document_snapping(app,argument::<bool>(args,0)?) },
        "raster" => { arity(args,2)?; crate::engine_api::document_raster(app,argument::<bool>(args,0)?,argument::<u32>(args,1)?) },
        "spatial" => { arity(args,1)?; crate::engine_api::document_spatial(app,argument::<bool>(args,0)?) },
        "signals" => { arity(args,0)?; crate::engine_api::document_signals(app) },
        "producer" => { arity(args,2)?; crate::engine_api::document_producer(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "timings" => { arity(args,1)?; crate::engine_api::document_timings(app,argument::<bool>(args,0)?) },
        "make_component" => { arity(args,2)?; crate::engine_api::document_make_component(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "author" => { arity(args,2)?; crate::engine_api::document_author(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "detach" => { arity(args,1)?; crate::engine_api::document_detach(app,argument::<String>(args,0)?) },
        "table" => { arity(args,1)?; crate::engine_api::document_table(app,argument::<String>(args,0)?) },
        "computed" => { arity(args,1)?; crate::engine_api::document_computed(app,argument::<String>(args,0)?) },
        "view_camera" => { arity(args,1)?; crate::engine_api::view_camera(app,argument::<String>(args,0)?) },
        "follow_peer" => { arity(args,1)?; crate::engine_api::follow_peer(app,argument::<u32>(args,0)?) },
        "scope_freeze" => { arity(args,2)?; crate::engine_api::scope_freeze(app,argument::<String>(args,0)?,argument::<Option<u32>>(args,1)?)? },
        "clear_peers" => { arity(args,2)?; crate::engine_api::clear_peers(app,argument::<String>(args,0)?,argument::<u32>(args,1)?) },
        "view_context" => { arity(args,1)?; crate::engine_api::document_view_context(app,argument::<String>(args,0)?) },
        "demo" => { arity(args,0)?; crate::engine_api::document_demo(app) },
        "showcase" => { arity(args,0)?; crate::engine_api::document_showcase(app) },
        "contexts" => { arity(args,0)?; crate::engine_api::document_contexts(app) },
        "picture" => { arity(args,4)?; crate::engine_api::document_picture(app,argument::<String>(args,0)?,argument::<Option<Vec<f64>>>(args,1)?,argument::<Option<f64>>(args,2)?,argument::<Option<String>>(args,3)?) },
        "picture_poll" => { arity(args,2)?; crate::engine_api::document_picture_poll(app,argument::<u64>(args,0)?,argument::<bool>(args,1)?) },
        "edit_plan" => { arity(args,1)?; crate::engine_api::document_edit_plan(app,argument::<String>(args,0)?) },
        "edit_math_sources" => { arity(args,1)?; crate::engine_api::document_edit_math_sources(app,argument::<String>(args,0)?) },
        "edit_plan_math" => { arity(args,2)?; crate::engine_api::document_edit_plan_math(app,argument::<String>(args,0)?,argument::<serde_json::Value>(args,1)?) },
        "netlist" => { arity(args,1)?; crate::engine_api::document_netlist(app,argument::<String>(args,0)?) },
        "netlists" => { arity(args,1)?; crate::engine_api::document_netlists(app,argument::<Vec<String>>(args,0)?) },
        "entities" => { arity(args,0)?; crate::engine_api::document_entities(app) },
        "port_candidates" => { arity(args,1)?; crate::engine_api::document_port_candidates(app,argument::<String>(args,0)?) },
        "reset_state" => { arity(args,1)?; crate::engine_api::document_reset_state(app,argument::<String>(args,0)?) },
        "index" => { arity(args,1)?; crate::engine_api::document_index(app,argument::<Vec<String>>(args,0)?) },
        "edit_revise" => { arity(args,2)?; crate::engine_api::document_edit_revise(argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "reply_read" => { arity(args,1)?; crate::engine_api::document_reply_read(argument::<String>(args,0)?) },
        "reply_stream" => { arity(args,1)?; crate::engine_api::document_reply_stream(argument::<String>(args,0)?) },
        "table_edit" => { arity(args,3)?; crate::engine_api::document_table_edit(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?) },
        "link" => { arity(args,4)?; crate::engine_api::document_link(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?,argument::<String>(args,3)?) },
        "layers" => { arity(args,2)?; crate::engine_api::document_layers(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "select" => { arity(args,2)?; crate::engine_api::document_select(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "counterparts" => { arity(args,1)?; crate::engine_api::document_counterparts(app,argument::<String>(args,0)?) },
        "to_path" => { arity(args,2)?; crate::engine_api::document_to_path(app,argument::<String>(args,0)?,argument::<bool>(args,1)?) },
        "export_svg" => { arity(args,1)?; crate::engine_api::document_export_svg(app,argument::<String>(args,0)?) },
        "image_asset" => { arity(args,2)?; crate::engine_api::image_asset(app,argument::<String>(args,0)?,argument::<String>(args,1)?)? },
        "image_assets" => { arity(args,1)?; crate::engine_api::image_assets(app,argument::<String>(args,0)?)? },
        "image_demand" => { arity(args,1)?; crate::engine_api::image_demand(app,argument::<Option<String>>(args,0)?)? },
        "import_image_plane" => { arity(args,3)?; crate::engine_api::import_image_plane(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?)? },
        "import_svg" => { arity(args,1)?; crate::engine_api::document_import_svg(app,argument::<String>(args,0)?) },
        "import_svg_flat" => { arity(args,1)?; crate::engine_api::document_import_svg_flat(app,argument::<String>(args,0)?) },
        "focus" => { arity(args,1)?; crate::engine_api::document_focus(app,argument::<String>(args,0)?) },
        "selection" => { arity(args,0)?; crate::engine_api::document_selection(app) },
        "version" => { arity(args,0)?; crate::engine_api::document_version(app) },
        "doc_tree" => { arity(args,1)?; crate::engine_api::doc_tree(app,argument::<String>(args,0)?) },
        "scene_views" => { arity(args,2)?; crate::engine_api::scene_views(app,argument::<bool>(args,0)?,argument::<Option<String>>(args,1)?) },
        "doc_find" => { arity(args,1)?; crate::engine_api::doc_find(app,argument::<String>(args,0)?) },
        "doc_changes" => { arity(args,1)?; crate::engine_api::doc_changes(app,argument::<u64>(args,0)?) },
        "spatial_query" => { arity(args,1)?; crate::engine_api::spatial_query(app,argument::<String>(args,0)?) },
        "agent_undo" => { arity(args,1)?; crate::engine_api::agent_undo(app,argument::<String>(args,0)?) },
        "tx_apply" => { arity(args,2)?; crate::engine_api::tx_apply(app,argument::<crate::engine_api::CommitRequest>(args,0)?,argument::<String>(args,1)?) },
        "tx_plan" => { arity(args,2)?; crate::engine_api::tx_plan(app,argument::<Vec<serde_json::Value>>(args,0)?,argument::<String>(args,1)?) },
        "query_lags" => { arity(args,0)?; crate::engine_api::query_lags(app) },
        "settled" => { arity(args,1)?; crate::engine_api::settled(app,argument::<Vec<String>>(args,0)?) },
        "inspect_list" => { arity(args,3)?; crate::engine_api::document_inspect_list(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?) },
        "library_list" => { arity(args,0)?; crate::engine_api::library_list(app) },
        "library_describe" => { arity(args,1)?; crate::engine_api::library_describe(app,argument::<String>(args,0)?) },
        "leaf_json" => { arity(args,2)?; crate::engine_api::document_leaf_json(app,argument::<Vec<String>>(args,0)?,argument::<String>(args,1)?) },
        "inspect" => { arity(args,1)?; crate::engine_api::document_inspect(app,argument::<String>(args,0)?) },
        "connections" => { arity(args,1)?; crate::engine_api::document_connections(app,argument::<String>(args,0)?) },
        "component" => { arity(args,3)?; crate::engine_api::document_component(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<bool>(args,2)?) },
        "inspect_patch" => { arity(args,2)?; crate::engine_api::document_inspect_patch(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "inspect_scrub" => { arity(args,6)?; crate::engine_api::document_inspect_scrub(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?,argument::<u32>(args,3)?,argument::<f64>(args,4)?,argument::<Option<String>>(args,5)?) },
        "colors" => { arity(args,1)?; crate::engine_api::document_colors(app,argument::<String>(args,0)?) },
        "tokens" => { arity(args,0)?; crate::engine_api::document_tokens(app) },
        "inspect_set" => { arity(args,3)?; crate::engine_api::document_inspect_set(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?) },
        "compositions" => { arity(args,0)?; crate::engine_api::document_compositions(app) },
        "composition_info" => { arity(args,1)?; crate::engine_api::document_composition_info(app,argument::<String>(args,0)?) },
        "latency" => { arity(args,2)?; crate::engine_api::document_latency(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "render_inspector" => { arity(args,1)?; crate::engine_api::document_render_inspector(app,argument::<String>(args,0)?) },
        "render_inspector_options" => { arity(args,2)?; crate::engine_api::document_render_inspector_options(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "set_run_mode" => { arity(args,2)?; crate::engine_api::document_set_run_mode(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "schema" => { arity(args,0)?; crate::engine_api::document_schema() },
        "commands" => { arity(args,0)?; crate::engine_api::commands() },
        "inspect_bind" => { arity(args,3)?; crate::engine_api::document_inspect_bind(app,argument::<String>(args,0)?,argument::<String>(args,1)?,argument::<String>(args,2)?) },
        "text_style" => { arity(args,2)?; crate::engine_api::document_text_style(app,argument::<String>(args,0)?,argument::<String>(args,1)?) },
        "fonts" => { arity(args,0)?; crate::engine_api::fonts() },
        "query_result" => { arity(args,4)?; crate::engine_api::query_result(app,argument::<String>(args,0)?,argument::<u64>(args,1)?,argument::<bool>(args,2)?,argument::<serde_json::Value>(args,3)?)? },
        "font_previews" => { arity(args,1)?; crate::engine_api::font_previews(argument::<Vec<String>>(args,0)?) },
        _=>return Err(format!("unknown document operation: {name}")),
    };
    #[cfg(debug_assertions)]
    crate::reply_checks::validate(name, &text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::*;
    use serde_json::json;

    #[test]
    fn invalid_dispatch_is_explicit_and_does_not_touch_the_world() {
        let mut engine = App::new();
        let window = engine.world_mut().spawn_empty().id();
        let mut app = WorkerApp::new(engine, window);
        assert_eq!(call(&mut app, "missing", &[]).unwrap_err(), "unknown document operation: missing");
        assert_eq!(call(&mut app, "stress", &[]).unwrap_err(), "expected 1 arguments, got 0");
        assert!(call(&mut app, "stress", &[json!("wrong type")]).unwrap_err().starts_with("argument 0:"));
        assert!(call(&mut app, "apply", &[json!("{}"), json!(-1), json!("instance")]).unwrap_err().starts_with("argument 1:"));
        assert!(call(&mut app, "load", &[json!("not json")]).is_err());
        // No document store is installed: bad arguments must be rejected before
        // an operation can access it. A valid process-level read still works.
        let schema: Value = serde_json::from_str(&call(&mut app, "schema", &[]).unwrap()).unwrap();
        assert!(schema.is_object());
    }
}

#[cfg(all(test, debug_assertions))]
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
