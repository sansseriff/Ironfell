//! Synchronous document protocol for the live editor. Replies are wire text,
//! including raw snapshots, XML views, and the empty load acknowledgement.
use super::*;
use iron_document::{Actor, TransactionInput, Tree, composition, contexts, edit, library};
use serde_json::{Value as Json, json};

fn arg<T: serde::de::DeserializeOwned>(args: &[Json], i: usize) -> Result<T, String> {
    serde_json::from_value(args[i].clone()).map_err(|e| format!("argument {i}: {e}"))
}
use crate::host::timestamp;
fn fail(e: impl ToString) -> String {
    json!({"ok":false, "error":e.to_string()}).to_string()
}
pub(super) fn convert_path(store: &mut Store, id: NodeId, force: bool) -> Json {
    if store.writes_frozen() { return json!({"ok":false,"error":"read-only document"}); }
    let c = match store.current(|s| iron_document::shape::to_path(s, id)) {
        Ok(c) => c,
        Err(error) => return json!({"ok":false,"error":error}),
    };
    if !force && !c.cuts.is_empty() { return json!({"ok":false,"cuts":c.cuts}); }
    let tx = TransactionInput {label:"convert to path".into(), actor:Actor::Human, ts:timestamp(), idempotency_key:None, exact:false, ops:c.ops};
    match store.apply(tx) {
        Ok(_) => json!({"ok":true,"cuts":c.cuts}),
        Err(e) => json!({"ok":false,"error":format!("{e:?}")}),
    }
}

fn node_name(doc: Tree<'_>, id: NodeId) -> Option<String> {
    doc.get::<iron_document::facet::Name>(id)?.text.constant()?.as_str().map(str::to_owned)
}
pub(super) fn page(doc: Tree<'_>, source: &str) -> Option<NodeId> {
    let is_page = |&id: &NodeId| doc.live(id).is_some_and(|n| n.ty.name() == "composition");
    source.parse().ok().filter(is_page)
        .or_else(|| doc.roots_named(source).into_iter().filter(is_page).min_by_key(|&id| doc.order_path(id)))
}
/// Metadata consumed by the dock and side panels. Compare only the
/// transaction delta, before any of the lists are built or serialized.
pub(super) fn lists_changed(doc: Tree<'_>, delta: &iron_document::Changes) -> (bool, bool, bool) {
    use iron_document::FacetKind;
    let ty = |id| doc.ty_of(id).map(|t| t.name());
    let mut pages = delta.embeds_changed;
    let mut narratives = delta.structure.iter().flatten().any(|&id| ty(id) == Some("narrative"));
    let mut entities = delta.entity_clocks_changed || delta.relations.iter().any(|&(a,b)| {
        ty(a) == Some("entity") || ty(b) == Some("entity")
    });
    for id in delta.created.iter().copied().chain(delta.removed.iter().chain(&delta.moved).map(|&(n,_)| n)) {
        match ty(id) {
            Some("composition") => { pages = true; entities = true; }
            Some("narrative") => narratives = true,
            Some("entity" | "definition" | "model") if !id.is_expanded() => entities = true,
            // Deleting a figure tombstones its node and leaves the edge
            // in place for undo. Neither operation needs a relation delta.
            _ if !entities && !id.is_expanded() => entities = doc.relations_from(id).any(|r| r.rel == iron_document::RelKind::Figures),
            _ => {}
        }
    }
    // A group moved between pages can take pictures of entities with it.
    entities |= delta.moved.iter().any(|&(id,old)| !id.is_expanded() && doc.parent_of(id) != old);
    for l in &delta.slots {
        match (l.path.facet, ty(l.node)) {
            (FacetKind::Name, Some("composition")) => { pages = true; entities = true; }
            (FacetKind::Composition, _) => pages = true,
            (FacetKind::Name, Some("narrative")) => narratives = true,
            (FacetKind::Name | FacetKind::Instance, Some("entity" | "definition")) => entities = true,
            _ => {}
        }
    }
    (pages, narratives, entities)
}

fn dims(doc: Tree<'_>, c: NodeId) -> &'static str {
    if matches!(composition::dims(doc, c), Some(composition::Dims::Three)) { "3d" } else { "2d" }
}
impl Editor {
    fn renew_instance(&mut self) {
        self.instance = crate::host::instance();
        self.changed = true;
    }
    // A late query from the old store must never publish to a reused node id.
    fn install_document(&mut self, mut next: Store) {
        next.continue_query_seq(self.doc.query_seq());
        self.reset_input();
        self.doc = next;
        self.selection.clear();
        self.left.clear();
        self.room = None;
        self.renew_instance();
    }

    pub fn call(&mut self, name: &str, args: &[Json]) -> Result<String, String> {
        crate::protocol::check_arity(name, args.len())?;
        let s = |i: usize| args[i].as_str().ok_or_else(|| format!("argument {i}: expected string"));
        let guard = match name {
            "apply" => Some(2),
            "tx_apply" | "tx_plan" => Some(1),
            "agent_undo" => Some(0),
            _ => None,
        };
        if let Some(i) = guard
            && s(i)? != self.instance
        {
            return Ok(json!({"ok":false,"error":"the document was replaced","errors":[{"kind":"replaced","op":null,
                "message":"Document replaced. Reopen the intended document before editing."}]})
            .to_string());
        }
        // A late failure of one connection must not fence the next.
        if name == "scope_freeze"
            && let Some(client) = arg::<Option<u32>>(args, 1)?
        {
            self.is_live(s(0)?, client)?;
        }
        let store = &mut self.doc;
        let version = store.authored().version().0;
        let scope = store.scope();
        let reply = match name {
            "narrative_value" => json!({"text":self.marks.value(store, s(0)?)}).to_string(),
            "version" => json!({"version":version,"instance":self.instance,"scope":scope}).to_string(),
            "scope_info" => json!({"schema":iron_document::serial::SCHEMA,"scope":scope,"version":version,
                "frozen":store.writes_frozen(),"busy":store.active_gesture().is_some()})
            .to_string(),
            "scope_assign" => {
                let scope = if s(0)?.is_empty() { None } else { Some(scope_id(s(0)?)?) };
                store.set_scope(scope);
                self.renew_instance();
                json!({"scope":scope}).to_string()
            }
            "scope_freeze" => {
                if scope != Some(scope_id(s(0)?)?) {
                    return Err("document replaced".into());
                }
                store.freeze_writes();
                self.changed = true;
                json!({"frozen":true}).to_string()
            }
            "scope_open" => self.scope_open(s(0)?, s(1)?, arg(args, 2)?, arg(args, 3)?)?,
            "room_open" => {
                let (store, live, reply) = self.room_open(args[0].clone())?;
                self.install_document(store);
                self.room = Some(live);
                reply.to_string()
            }
            "room_exchange" => self.room_exchange(s(0)?, arg(args, 1)?, arg(args, 2)?)?.to_string(),
            "follow_peer" => self.follow_peer(arg(args, 0)?).to_string(),
            "clear_peers" => {
                self.clear_peers(s(0)?, arg(args, 1)?);
                "{}".into()
            }
            "scope_template" => json!({"snapshot":iron_document::starter()}).to_string(),
            "scope_log" => scope_log(store, arg(args, 0)?, self.reset)?,
            "load" => {
                self.install_document(Store::load(s(0)?).map_err(|e| e.to_string())?);
                String::new()
            }
            "save" => {
                store.solve_resting();
                store.save()
            }
            "view" => store.view_current(&serde_json::from_str(s(0)?).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?,
            "edit_plan" => plan_edit(store, s(0)?, None),
            "edit_math_sources" => json!(edit::math_sources(store.tree(), s(0)?)).to_string(),
            "edit_plan_math" => plan_math(store, s(0)?, &args[1]),
            "apply" => apply(store, s(0)?, arg(args, 1)?),
            "tx_plan" => transaction(store, arg(args, 0)?, None, None),
            "tx_apply" => {
                let req: CommitRequest = arg(args, 0)?;
                transaction(store, req.intents, Some(req.label), req.expect_version)
            }
            "agent_undo" | "undo" | "redo" => {
                let redo = name == "redo";
                if name == "undo" && store.untry() {
                    return Ok(json!({"ok":true,"version":store.authored().version().0}).to_string());
                }
                match if redo { store.redo(timestamp()) } else { store.undo(timestamp()) } {
                    None => fail(if redo { "Nothing to redo" } else { "Nothing to undo" }),
                    Some(Err(es)) => fail(es.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")),
                    Some(Ok(a)) => json!({"ok":true,"version":a.version.0,"models":store.committed_models(a.version)}).to_string(),
                }
            }
            "schema" => iron_document::registry::schema_json().to_string(),
            "commands" => iron_document::commands::registry_json().to_string(),
            "compositions" => {
                let doc = store.tree();
                let all = composition::compositions(doc);
                let inside = composition::embedded_in(doc, &all);
                json!(
                    all.into_iter()
                        .map(|c| json!({"id":c,"name":node_name(doc,c),"dims":dims(doc,c),"session":c.is_session(),"embedded":inside.contains(&c)}))
                        .collect::<Vec<_>>()
                )
                .to_string()
            }
            "index" => {
                let focus: Vec<_> = arg::<Vec<String>>(args, 0)?.iter().filter_map(|n| n.parse().ok()).collect();
                let (index, pages) = store.index_view(&focus);
                let sheets: Vec<_> =
                    pages.iter().filter(|&&c| composition::notation(store.tree(), c).as_deref() == Some(iron_document::parts::NOTATION)).collect();
                json!({"ok":true,"index":index,"pages":pages,"sheets":sheets}).to_string()
            }
            "image_assets" => {
                let snapshot = Store::load(s(0)?).map_err(|e| e.to_string())?;
                json!(iron_document::assets::required_hashes(&snapshot)).to_string()
            }
            "image_demand" => image_demand(store, arg(args, 0)?)?,
            "problems" => problems(store),
            "composition_info" | "set_run_mode" => {
                let source = s(0)?;
                let doc = store.tree();
                let Some(c) = page(doc, source) else { return Ok(fail(format!("no composition {source:?}"))) };
                if name == "composition_info" {
                    // The live host has no external per-frame producers.
                    let reach = composition::reach(doc, &[c], &Default::default());
                    json!({"ok":true,"id":c,"run":composition::run_mode(doc,c).as_str(),"live":reach.live,
                        "running":reach.running.iter().map(|&p|node_name(doc,p).unwrap_or_else(||p.to_string())).collect::<Vec<_>>()})
                    .to_string()
                } else {
                    let mode = s(1)?;
                    if !matches!(mode, "auto" | "always" | "on_demand") {
                        return Ok(fail(format!("unknown run mode {mode:?}; use auto, always or on_demand")));
                    }
                    let op = iron_document::Op::Set {
                        id: c,
                        path: "composition.run".parse().expect("declared leaf"),
                        slot: iron_document::Slot::Const(iron_document::Value::Enum(mode.into())),
                    };
                    if c.is_session() {
                        match store.apply_session(vec![op]) {
                            Ok(()) => {
                                self.changed = true;
                                json!({"ok":true}).to_string()
                            }
                            Err(e) => fail(e),
                        }
                    } else {
                        human_edit(store, "set run mode".into(), vec![op])
                    }
                }
            }
            "counterparts" => {
                let doc = store.tree();
                let entity = s(0)?.parse().ok().and_then(|n| composition::figure_of(doc, n)).map(|(_, e)| e);
                let figures: Vec<_> = entity
                    .into_iter()
                    .flat_map(|e| composition::figures_of(doc, e))
                    .map(|f| {
                        let c = composition::composition_of(doc, f);
                        json!({"node":f,"composition":c,"name":c.and_then(|c|node_name(doc,c))})
                    })
                    .collect();
                json!({"entity":entity,"figures":figures}).to_string()
            }
            "scene_views" => {
                let items = arg::<bool>(args, 0)?;
                let scope = arg::<Option<String>>(args, 1)?.map(|s| s.parse::<NodeId>()).transpose().map_err(|e| e.to_string())?;
                let groups = iron_document::scenes::groups(store.tree(), store.reactive(), scope);
                let scene = items.then(|| {
                    let pages = pages_of(store.tree(), &groups);
                    store.pull_nodes(&pages);
                    iron_spatial::Scene::for_pages(store, &pages)
                });
                iron_spatial::report::scene_views(store, scene.as_ref(), items, groups)
            }
            "spatial_query" => {
                let q: Json = serde_json::from_str(s(0)?).map_err(|e| e.to_string())?;
                if let Some(ids) = q["ids"].as_array() {
                    let ids: Vec<NodeId> = ids.iter().filter_map(|v| v.as_str()?.parse().ok()).collect();
                    store.pull_nodes(&ids);
                    let scene = iron_spatial::Scene::for_pages(store, &pages_of(store.tree(), &ids));
                    Json::Object(ids.into_iter().map(|id| (id.to_string(), bounds(&scene,id))).collect()).to_string()
                } else {
                    let page = q["in"].as_str().and_then(|s|s.parse().ok()).ok_or("missing composition")?;
                    store.pull_nodes(&[page]);
                    if q.get("scene3d").is_some() {
                        let drawn = self.gpu.as_ref().and_then(|g| g.solids(page));
                        return Ok(self.solids.ask(store, page, &q, drawn)?.to_string());
                    }
                    iron_spatial::report::query_2d(store, &iron_spatial::Scene::for_page(store, page), page, &q)
                }
            }
            "layers" => layers(store, s(0)?, s(1)?),
            "select" => self.select_document(s(0)?, s(1)?),
            "selection" => {
                let doc = store.tree();
                let data = store.selection();
                json!(
                    self.selection
                        .iter()
                        .filter_map(|&id| {
                            let ty = doc.live(id)?.ty.name();
                            let field = |k: &str| data.iter().find(|(n, _)| *n == id)?.1.get(k)?.as_str().map(str::to_owned);
                            Some(json!({"node":id,"type":ty,"name":node_name(doc,id),"panel":field("panel"),"chain":field("chain")}))
                        })
                        .collect::<Vec<_>>()
                )
                .to_string()
            }
            "to_path" => {
                let id = s(0)?.parse().map_err(|_| "invalid node")?;
                convert_path(store, id, arg(args, 1)?).to_string()
            }
            "inspect" => inspect(store, s(0)?),
            "inspect_nodes" => {
                let nodes = arg::<Vec<String>>(args, 0)?;
                format!("[{}]", nodes.iter().map(|n| inspect(store, n)).collect::<Vec<_>>().join(","))
            }
            "inspect_scrub" => {
                let reply = inspect_scrub(store, s(0)?, s(1)?, s(2)?, arg(args, 3)?, arg(args, 4)?, arg(args, 5)?);
                self.changed = true;
                reply
            }
            "inspect_set" => inspect_set(store, s(0)?, s(1)?, s(2)?),
            "inspect_bind" => inspect_bind(store, s(0)?, s(1)?, s(2)?),
            "inspect_patch" => inspect_patch(store, s(0)?, s(1)?),
            "inspect_list" => inspect_list(store, s(0)?, s(1)?, s(2)?),
            "component" => {
                let (node, kind, add) = (s(0)?, s(1)?, arg::<bool>(args, 2)?);
                let Ok(id) = node.parse::<NodeId>() else { return Ok(fail(format!("bad id {node:?}"))) };
                let Some(k) = iron_document::FacetKind::from_name(kind).filter(|k| INSPECTOR_OPTIONAL.contains(&k.name())) else {
                    return Ok(fail(format!("no optional component {kind:?}")));
                };
                store.pull_nodes(&[id]);
                let op = if add { iron_document::Op::AddFacet { id, facet: k.default_facet() } } else { iron_document::Op::RemoveFacet { id, kind: k } };
                let label = format!("{} {kind}", if add { "add" } else { "remove" });
                commit_human(store, label, vec![op]).map(|_| json!({"ok":true}).to_string()).unwrap_or_else(fail)
            }
            "connections" => {
                let Ok(id) = s(0)?.parse() else { return Ok("null".into()) };
                store.pull_nodes(&[id]);
                json!(store.inspect(id)).to_string()
            }
            "colors" => colors(store, s(0)?),
            "tokens" => tokens(store),
            "settled" => settled(store, arg(args, 0)?),
            "settled_page" => settled_page(store, s(0)?),
            "model_status" => {
                let ids = arg::<Vec<String>>(args, 0)?.iter().filter_map(|s| s.parse().ok())
                    .filter(|&id| store.is_live_code_model(id)).collect();
                model_status(store, ids)
            }
            "leaf_json" => leaf_json(store, arg(args, 0)?, s(1)?),
            "doc_changes" => json!(store.agent_changes(arg(args, 0)?)).to_string(),
            "doc_tree" | "doc_find" => browse(store, name, s(0)?).unwrap_or_else(fail),
            "entities" => entities(store),
            "library_list" => json!(library::catalogue(store.tree())).to_string(),
            "library_describe" => library::describe(store, s(0)?).map(|text| json!({"ok":true,"text":text}).to_string()).unwrap_or_else(fail),
            // What `iron.trial` runs: a program that is there, with its inputs as they are, or a text; with what it imports.
            "trial_source" => match (s(0)?, s(1)?) {
                ("", text) => json!({"ok": true, "source": &*store.linked(text)}).to_string(),
                (node, _) => match node.parse::<NodeId>().ok().filter(|n| store.tree().is_live(*n)).and_then(|n| Some((n, store.code_of(n)?))) {
                    Some((n, source)) => {
                        store.pull_nodes(&[n]);
                        let input = store.resolved(n, iron_document::LeafPath { facet: iron_document::FacetKind::Query, field: "input" });
                        // What another program gives stays where that runs, and a typed array would come as a list.
                        fn stays(v: &iron_document::Value) -> bool {
                            use iron_document::Value::*;
                            match v { Away(_) | Array(_) => true, Record { vals, .. } | List(vals) => vals.iter().any(stays), _ => false }
                        }
                        let held: Vec<&str> = match &input {
                            Some(iron_document::Value::Record { shape, vals }) => shape.keys().iter().zip(vals.iter()).filter(|(_, v)| stays(v)).map(|(k, _)| *k).collect(),
                            _ => vec![],
                        };
                        json!({"ok": true, "source": &*source, "input": input.as_ref().map(iron_document::query::to_plain), "held": held}).to_string()
                    }
                    None => fail(format!("{node} is no program")),
                },
            },
            "contexts" => json!({"ok":true,"markup":contexts::Library::builtin().print(),"catalog":contexts::describe(store.contexts())}).to_string(),
            "workspace_strip" => {
                let r = contexts::Resolver::new(store.tree(), store.contexts());
                json!({"ok":true,"strip":r.workspace_values().get(contexts::Field::STRIP).split_whitespace().collect::<Vec<_>>()}).to_string()
            }
            "narrative_list" => {
                let doc = store.tree();
                json!({"ok":true,"narratives":iron_document::narrative::narratives(doc).into_iter().map(|n|
                    json!({"id":n,"name":iron_document::narrative::name(doc,n),"blocks":doc.children(n).len()})).collect::<Vec<_>>()})
                .to_string()
            }
            _ => return Err(format!("unknown document operation: {name}")),
        };
        // What is tried while a text is read is no version of the document.
        self.changed |= matches!(name, "undo" | "inspect_patch" | "inspect_set" | "clock_set");
        if self.doc.authored().version().0 != version {
            self.changed = true;
            self.selection.retain(|&id| self.doc.tree().is_live(id));
        }
        Ok(reply)
    }

    // Replay a valid log prefix, then publish the replacement in a single swap.
    fn scope_open(&mut self, id: &str, snapshot: &str, log: Vec<String>, read_only: bool) -> Result<String, String> {
        let id = scope_id(id)?;
        let mut store = Store::load(snapshot).map_err(|e| e.to_string())?;
        let (mut replayed, mut skipped, mut failed) = (0usize, 0usize, Json::Null);
        for (index, line) in log.iter().enumerate() {
            let tx: iron_document::Transaction = match serde_json::from_str(line) {
                Ok(t) => t,
                Err(e) => {
                    failed = json!({"index": index, "message": format!("unreadable: {e}")});
                    break;
                }
            };
            let current = store.authored().version();
            if tx.version <= current {
                skipped += 1;
                continue;
            }
            if tx.version != current.next() {
                failed = json!({"index": index, "message": format!("version {} follows {}", tx.version.0, current.0)});
                break;
            }
            if let Err(errors) = store.replay(&tx) {
                let message = errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
                failed = json!({"index": index, "message": message});
                break;
            }
            replayed += 1;
        }
        store.clear_history();
        if read_only {
            store.freeze_writes();
        }
        store.set_scope(Some(id));
        let version = store.authored().version().0;
        self.install_document(store);
        Ok(json!({"version": version, "replayed": replayed, "skipped": skipped, "failed": failed}).to_string())
    }

    // The editor owns the picked ids. The session holds their panel and layer paths.
    fn select_document(&mut self, items_json: &str, mode: &str) -> String {
        use iron_document::{NodeId, Value};
        #[derive(serde::Deserialize)]
        struct Item {
            node: String,
            #[serde(default)]
            panel: Option<String>,
            #[serde(default)]
            chain: Option<String>,
        }
        let items: Vec<Item> = match serde_json::from_str(items_json) {
            Ok(i) => i,
            Err(e) => return fail(format!("items: {e}")),
        };
        if !matches!(mode, "replace" | "add" | "toggle") {
            return fail(format!("unknown mode {mode:?}; use replace, add or toggle"));
        }
        let store = &mut self.doc;
        let doc = store.tree();
        let mut picked = Vec::new();
        for item in items {
            let Some(id) = item.node.parse::<NodeId>().ok().filter(|&id| doc.is_live(id)) else { return fail(format!("no node {}", item.node)) };
            let chain = match item.chain.filter(|c| !c.is_empty()) {
                Some(c) => c,
                None => iron_document::layers::key(&iron_document::layers::lineage(doc, id)),
            };
            if chain.split(' ').next_back() != Some(item.node.as_str()) && chain.split(' ').next_back() != Some(id.to_string().as_str()) {
                return fail(format!("chain {chain:?} does not end at {}", item.node));
            }
            let mut data = std::collections::BTreeMap::new();
            if let Some(panel) = item.panel.filter(|p| !p.is_empty()) {
                data.insert("panel".to_owned(), Value::Str(panel));
            }
            data.insert("chain".to_owned(), Value::Str(chain));
            picked.push((id, data));
        }
        let metadata = store.selection();
        let data_for = |id: NodeId| metadata.iter().find(|(n, _)| *n == id).map(|(_, d)| d.clone()).unwrap_or_default();
        let mut next: Vec<_> = if mode == "replace" { Vec::new() } else { self.selection.iter().map(|&id| (id, data_for(id))).collect() };
        for (id, data) in picked {
            match next.iter().position(|(n, _)| *n == id) {
                Some(i) if mode == "toggle" => {
                    next.remove(i);
                }
                Some(i) => next[i] = (id, data),
                None => next.push((id, data)),
            }
        }
        if let Err(e) = store.set_selection(&next) {
            return fail(e.to_string());
        }
        self.selection = next.into_iter().map(|(id, _)| id).collect();
        self.changed = true;
        json!({"ok":true,"selected":self.selection}).to_string()
    }
}

fn scope_id(id: &str) -> Result<iron_document::ScopeId, String> {
    id.parse().map_err(|e: iron_document::id::IdParseError| e.to_string())
}

fn scope_log(store: &Store, since: u64, pending: bool) -> Result<String, String> {
    let scope = store.scope().map(|s| s.to_string());
    let version = store.authored().version().0;
    let (gap, ndjson, count) = match store.log_since(iron_document::Version(since)) {
        None => (true, String::new(), 0),
        Some(txs) => {
            let mut out = String::new();
            for t in &txs {
                out.push_str(&serde_json::to_string(t).map_err(|e| e.to_string())?);
                out.push('\n');
            }
            (false, out, txs.len())
        }
    };
    Ok(json!({"pending": pending, "scope": scope, "version": version, "gap": gap, "ndjson": ndjson, "count": count}).to_string())
}

fn apply(store: &mut Store, transaction_json: &str, expect_version: u32) -> String {
    let input: TransactionInput = match serde_json::from_str(transaction_json) {
        Ok(t) => t,
        Err(e) => {
            return json!({"ok": false, "errors": [{"op": null, "kind": "parse", "message": e.to_string()}]}).to_string();
        }
    };
    let current = store.authored().version().0 as u32;
    if expect_version != 0 && expect_version != current {
        return json!({
            "ok": false,
            "version": current,
            "errors": [{"op": null, "kind": "stale", "message": format!("expected version {expect_version}, document is at {current}; re-read before retrying")}]
        })
        .to_string();
    }
    let result = match store.apply(input) {
        Ok(applied) => match applied.solver {
            Some(solver) => json!({"ok": true, "version": applied.version.0, "solver": solver}),
            None => json!({"ok": true, "version": applied.version.0}),
        },
        Err(errors) => json!({"ok": false, "version": current, "errors": errors}),
    };
    result.to_string()
}

fn plan_math(store: &Store, xml: &str, equations: &Json) -> String {
    let math = |index: usize, source: &str, font: &str, size: f64| {
        let answer = equations.get(index.to_string()).ok_or("missing MathJax result")?;
        if answer.get("source").and_then(Json::as_str) != Some(source) || answer.get("font").and_then(Json::as_str) != Some(font) {
            return Err("LaTeX source or font changed while typesetting. Specify both and retry.".into());
        }
        if let Some(error) = answer.get("error").and_then(Json::as_str) {
            return Err(error.to_owned());
        }
        let svg = answer.get("svg").and_then(Json::as_str).ok_or("missing MathJax SVG")?;
        iron_svg::import_math(svg, size)
    };
    plan_edit(store, xml, Some(&math))
}

fn plan_edit(store: &Store, xml: &str, math: Option<iron_document::edit::MathImport<'_>>) -> String {
    use iron_document::edit::{self, Failure};
    let version = store.authored().version().0;
    let svg = |text: &str| iron_svg::import(text).map(|i| (i.fragment, i.cuts));
    match edit::plan_with_math(store, xml, Some(&svg), math) {
        Ok(plan) => json!({"ok": true, "version": version, "plan": plan}),
        Err(Failure::Errors(errors)) => json!({"ok": false, "version": version, "errors": errors}),
        Err(Failure::Markup(failure)) => json!({"ok": false, "version": version, "failure": failure}),
    }
    .to_string()
}
#[derive(serde::Deserialize)]
struct CommitRequest {
    label: String,
    intents: Vec<Json>,
    expect_version: Option<u64>,
}

fn transaction(store: &mut Store, intents: Vec<Json>, label: Option<String>, expect_version: Option<u64>) -> String {
    let version = store.authored().version().0;
    if expect_version.is_some_and(|expected| expected != version) {
        return json!({"ok":false, "version":version, "error":"document changed; reread before committing"}).to_string();
    }
    let plan = match iron_document::edit::plan_intents(store, &Json::Array(intents)) {
        Ok(p) => p,
        Err(iron_document::edit::Failure::Errors(errors)) => return json!({"ok": false, "version": version, "errors": errors}).to_string(),
        Err(f) => return json!({"ok": false, "version": version, "errors": [{"op": null, "kind": "question", "message": f.message()}]}).to_string(),
    };
    let Some(label) = label else {
        return json!({"ok":true, "version":version, "verbs":plan.verbs, "operations":plan.ops.len()}).to_string();
    };
    let input = TransactionInput { label, actor: Actor::Model, ts: 0, idempotency_key: None, ops: plan.ops, exact: plan.exact };
    let result = match store.apply(input) {
        Ok(applied) => {
            let models = store.committed_models(applied.version);
            json!({"ok": true, "version": applied.version.0, "aliases": plan.aliases, "solver": applied.solver, "silent": Some(&plan.silent).filter(|s| !s.is_empty()),
                "models": models, "layout_pages": store.layout_pages(&models)})
        }
        Err(errors) => {
            let errors: Vec<Json> = errors
                .iter()
                .map(|e| {
                    let mut v = serde_json::to_value(e).unwrap_or_default();
                    if let Some(op) = v.get("op").and_then(|o| o.as_u64()) {
                        v["op"] = plan.op_verb.get(op as usize).map_or(Json::Null, |i| (*i).into());
                    }
                    v
                })
                .collect();
            json!({"ok": false, "version": version, "errors": errors})
        }
    };
    result.to_string()
}

fn browse(store: &mut Store, name: &str, query: &str) -> Result<String, String> {
    let raw: Json = serde_json::from_str(query).map_err(|e| e.to_string())?;
    let include_bounds = raw["includeBounds"] == true;
    let mut pull = |names: &Option<String>| {
        let ids = if names.is_none() { composition::compositions(store.tree()) } else { names.iter().filter_map(|s| s.parse().ok()).collect() };
        store.pull_nodes(&ids);
    };
    let answer = if name == "doc_tree" {
        let q: iron_document::agent_api::TreeQuery = serde_json::from_value(raw).map_err(|e| e.to_string())?;
        pull(&q.scope);
        store.agent_tree(&q)?
    } else {
        let q: iron_document::agent_api::FindQuery = serde_json::from_value(raw).map_err(|e| e.to_string())?;
        pull(&q.within);
        store.agent_find(&q)?
    };
    if !include_bounds { return serde_json::to_string(&answer).map_err(|e| e.to_string()); }
    let mut answer = serde_json::to_value(answer).map_err(|e| e.to_string())?;
    if let Some(nodes) = answer["nodes"].as_array_mut() {
        let scene = spatial(store);
        for node in nodes {
            if let Some(id) = node["id"].as_str().and_then(|s| s.parse().ok()) {
                node["bounds"] = bounds(&scene, id);
            }
        }
    }
    Ok(answer.to_string())
}

fn settled(store: &mut Store, nodes: Vec<String>) -> String {
    let all_live = nodes.is_empty();
    let raw_ids: Vec<NodeId> = nodes.into_iter().filter_map(|n| n.parse().ok()).collect();
    let ids = if all_live {
        store.live_code_models()
    } else if raw_ids.iter().all(|&n| store.is_live_code_model(n)) {
        raw_ids
    } else {
        store.code_models_reading(&raw_ids)
    };
    let waiting = store.request_models(&ids);
    model_status(store, waiting)
}

fn pages_of(doc: Tree<'_>, nodes: &[NodeId]) -> Vec<NodeId> {
    let pages: std::collections::BTreeSet<_> = nodes.iter().filter_map(|&n| composition::composition_of(doc, n)).collect();
    pages.into_iter().collect()
}

fn settled_page(store: &mut Store, source: &str) -> String {
    if let Ok(id) = source.parse() && store.is_live_code_model(id) {
        return settled(store, vec![source.to_string()]);
    }
    let doc = store.tree();
    let pages = if source == "selection" {
        store.selection().into_iter().filter_map(|(id, _)| composition::composition_of(doc, id)).collect()
    } else {
        // Camera, composition, or a subtree for SVG export.
        crate::picture::target(doc, source).ok().map(|t| t.0)
            .or_else(|| composition::composition_of(doc, source.parse().ok()?))
            .into_iter().collect::<Vec<_>>()
    };
    store.pull_nodes(&pages);
    let ids = store.models_for_pages(&pages);
    let waiting = store.request_models(&ids);
    model_status(store, waiting)
}

fn model_status(store: &Store, ids: Vec<NodeId>) -> String {
    use iron_document::Value;
    let leaf = |id, path: &str| path.parse::<iron_document::LeafPath>().ok().and_then(|p| store.resolved(id, p));
    let mut done = true;
    let models: Vec<Json> = ids
        .iter()
        .map(|id| {
            let n = id.to_string();
            let status = leaf(*id, "query.status").as_ref().map(iron_document::query::to_plain).unwrap_or_default();
            let value = leaf(*id, "query.value");
            let error = leaf(*id, "query.error").as_ref().map(iron_document::query::to_plain).unwrap_or_default();
            let st = status.as_str().unwrap_or("");
            let busy = store.query_busy(*id) || st == "pending" && !store.is_feed(*id);
            done &= !busy;
            let field = |key| value.as_ref().and_then(|v| v.field(key));
            let data_keys = match field("data") {
                Some(Value::Record { shape, .. }) => shape.keys(),
                _ => &[],
            };
            let items = field("scene").and_then(Value::len).unwrap_or(0);
            let mut m = json!({"id": n, "status": status, "busy": busy, "published": store.query_published(*id), "sceneItems": items, "dataKeys": data_keys});
            if error.as_str().is_some_and(|e| !e.is_empty()) {
                m["error"] = error;
            } else if !busy && st == "idle" && !store.can_request_model(*id) {
                m["error"] = json!("No model request could be made. Check the model and its input.");
            }
            if let Some(w) = field("warnings").map(iron_document::query::to_plain).filter(|w| w.as_array().is_some_and(|a| !a.is_empty())) {
                m["warnings"] = w;
            }
            m
        })
        .collect();
    json!({"done": done, "seq": store.query_seq(), "models": models}).to_string()
}

/// Project records in the store so scalar reads never serialize a whole scene.
fn leaf_json(store: &mut Store, nodes: Vec<String>, leaf: &str) -> String {
    let (root, projection) = leaf.match_indices('.').nth(1).map_or((leaf, None), |(i, _)| (&leaf[..i], Some(&leaf[i + 1..])));
    let Ok(path) = root.parse::<iron_document::LeafPath>() else { return "{}".into() };
    let ids: Vec<(String, NodeId)> = nodes.into_iter().filter_map(|n| n.parse().ok().map(|id| (n, id))).collect();
    store.pull_nodes(&ids.iter().map(|(_, id)| *id).collect::<Vec<_>>());
    let out: serde_json::Map<String, Json> = ids
        .into_iter()
        .map(|(n, id)| {
            let value = store.resolved(id, path);
            let selected = projection.map_or(value.as_ref(), |fields| fields.split('.').try_fold(value.as_ref()?, |v, field| v.field(field)));
            (n, selected.map_or(Json::Null, iron_document::query::to_plain))
        })
        .collect();
    Json::Object(out).to_string()
}

fn entities(store: &Store) -> String {
    let doc = store.tree();
    let name = |id| node_name(doc, id);
    let Some(model) = iron_document::composition::model_root(doc) else {
        return json!({"ok": true, "entities": []}).to_string();
    };
    let entity_ty = iron_document::TypeId::lookup("entity").expect("registered");
    let entities: Vec<Json> = doc
        .nodes_of_type_in(model, entity_ty)
        .into_iter()
        .filter(|&e| doc.is_live(e) && !e.is_expanded())
        .map(|e| {
            let def = iron_document::expand::linked_definition(doc, e)
                .or_else(|| doc.get::<iron_document::facet::Instance>(e).and_then(|i| i.def.constant()).and_then(|v| v.as_ref()));
            let mut pages: Vec<(NodeId, NodeId, usize)> = Vec::new();
            let mut positions = iron_document::tables::HashMap::default();
            for f in iron_document::composition::figures_of(doc, e) {
                let Some(c) = iron_document::composition::composition_of(doc, f) else { continue };
                let i = *positions.entry(c).or_insert_with(|| {
                    pages.push((c, f, 0));
                    pages.len() - 1
                });
                pages[i].2 += 1;
            }
            let pages: Vec<Json> =
                pages.into_iter().map(|(c, f, n)| json!({"id": c.to_string(), "name": name(c), "figure": f.to_string(), "figures": n})).collect();
            json!({
                "id": e.to_string(),
                "name": name(e),
                "definition": def.map(|d| json!({"id": d.to_string(), "name": name(d)})),
                "pages": pages,
                "awake": store.entity_awake(e),
            })
        })
        .collect();
    json!({"ok": true, "entities": entities}).to_string()
}

fn layers(store: &mut Store, source: &str, open_json: &str) -> String {
    let Some(c) = page(store.tree(), source) else { return fail(format!("no composition {source:?}")) };
    store.pull_nodes(&[c]);
    let doc = store.tree();
    let open: std::collections::BTreeSet<String> = match serde_json::from_str(open_json) {
        Ok(o) => o,
        Err(e) => return fail(format!("open: {e}")),
    };
    let mut rows = iron_document::layers::rows(doc, c, &open);
    let notes = store.problem_notes_for(rows.iter().filter_map(|row| row.id.parse().ok()));
    for row in &mut rows {
        row.problem = row.id.parse().ok().and_then(|id| notes.get(&id)).map(|n| n.join("\n"));
    }
    let dims = dims(doc, c);
    json!({"ok": true, "composition": c.to_string(), "dims": dims, "total": rows.len(), "rows": rows}).to_string()
}

fn tokens(store: &Store) -> String {
    let doc = store.tree();
    let hex = |v: Option<&iron_document::Value>| match v {
        Some(iron_document::Value::Color(c)) => {
            format!("#{}", c.iter().map(|x| format!("{:02x}", (x.clamp(0.0, 1.0) * 255.0).round() as u8)).collect::<String>())
        }
        _ => "#000000ff".into(),
    };
    let mut out: Vec<Json> = Vec::new();
    let have = iron_document::palette::tokens(doc);
    for (name, &t) in &have {
        let tok = doc.get::<iron_document::facet::Token>(t);
        out.push(
            json!({"id": t.to_string(), "name": name, "light": hex(tok.and_then(|x| x.light.constant())), "dark": hex(tok.and_then(|x| x.dark.constant()))}),
        );
    }
    let order = |n: &str| iron_document::palette::BUILT_IN.iter().position(|(b, _, _)| *b == n).unwrap_or(usize::MAX);
    out.sort_by_key(|t| order(t["name"].as_str().unwrap_or("")));
    for (name, light, dark) in iron_document::palette::BUILT_IN {
        if !have.contains_key(*name) {
            out.push(json!({"id": null, "name": name, "light": format!("{light}ff"), "dark": format!("{dark}ff")}));
        }
    }
    json!({"dark": store.dark(), "tokens": out}).to_string()
}

fn colors(store: &Store, node: &str) -> String {
    let Ok(id) = node.parse::<NodeId>() else { return "[]".into() };
    let doc = store.tree();
    let Some(root) = iron_document::composition::composition_of(doc, id) else { return "[]".into() };
    let mut seen: Vec<(String, usize)> = Vec::new();
    for n in doc.descendants(root) {
        for facet in doc.facets_of(n) {
            let kind = facet.kind();
            for field in facet.field_names() {
                let Ok(path) = iron_document::LeafPath::new(kind, field) else { continue };
                let Some(iron_document::Value::Color(c)) = store.resolved(n, path) else { continue };
                let hex = iron_document::Value::Color(c).to_string();
                match seen.iter_mut().find(|(h, _)| *h == hex) {
                    Some(entry) => entry.1 += 1,
                    None => seen.push((hex, 1)),
                }
            }
        }
    }
    seen.sort_by(|a, b| b.1.cmp(&a.1));
    serde_json::to_string(&seen.into_iter().take(40).map(|(h, _)| h).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into())
}
const INSPECTOR_OPTIONAL: &[&str] = &[
    "fill",
    "stroke",
    "corners",
    "arc",
    "shadow",
    "blur",
    "mask",
    "appearance",
    "gradient",
    "group_clip",
    "layout",
    "layout_item",
    "rules",
    "trim",
    "constraints",
];

fn inspect(store: &mut Store, node: &str) -> String {
    use iron_document::Handle;
    let Ok(id) = node.parse::<NodeId>() else { return "null".into() };
    store.pull_nodes(&[id]);
    let doc = store.tree();
    let id = if id.is_session() {
        doc.relations_from(id)
            .find(|r| r.rel == iron_document::RelKind::Projects && doc.live(r.to).is_some_and(|t| matches!(t.ty.name(), "key" | "clip")))
            .map_or(id, |r| r.to)
    } else {
        id
    };
    let Some(n) = doc.live(id) else { return "null".into() };
    let name = node_name(doc, id);
    let components: Vec<Json> = doc
        .facets_of(id)
        .filter(|c| c.kind().name() != "name")
        .map(|c| {
            let kind = c.kind();
            let fields: Vec<Json> = c
                .field_names()
                .into_iter()
                .filter_map(|field| {
                    let path = iron_document::LeafPath::new(kind, field).ok()?;
                    let slot = c.get(field)?;
                    let value = store.resolved(id, path);
                    let (edit, via, why) = match store.handle(id, path) {
                        Handle::Direct => ("direct", None, None),
                        Handle::Linear { source, .. } | Handle::Alias { source } => ("via", Some(source.to_string()), None),
                        Handle::Entry(e) => ("via", Some(e.source.to_string()), None),
                        Handle::Locked(reason) => ("locked", None, Some(reason)),
                    };
                    Some(json!({
                        "leaf": format!("{}.{field}", kind.name()),
                        "field": field,
                        "kind": value.as_ref().map(|v| format!("{:?}", v.kind()).to_lowercase()),
                        "text": value.as_ref().map(|v| v.to_string()),
                        "full": value.as_ref().map(|v| v.edit_text()),
                        "bind": slot.expr().map(|e| e.to_string()),
                        "edit": edit,
                        "via": via,
                        "why": why,
                        "options": kind.options(field),
                        "key": key_state(store, iron_document::Leaf { node: id, path }),
                        "auto": kind.default_facet().get(field).and_then(|s| s.constant()).is_some_and(|v| matches!(v, iron_document::Value::Number(x) if x.is_nan())),
                        "error": store.reactive().errors.get(&iron_document::Leaf { node: id, path }),
                    }))
                })
                .collect();
            json!({"kind": kind.name(), "fields": fields})
        })
        .collect();
    let optional = |k: iron_document::FacetKind| n.ty.spec().allows(k) && !n.ty.spec().requires(k) && INSPECTOR_OPTIONAL.contains(&k.name());
    let addable: Vec<&str> = iron_document::FacetKind::ALL.iter().copied().filter(|&k| optional(k) && doc.facet(id, k).is_none()).map(|k| k.name()).collect();
    let removable: Vec<&str> = doc.facets_of(id).map(|c| c.kind()).filter(|&k| optional(k)).map(|k| k.name()).collect();
    let component = inspect_component(store, id);
    let constraints = inspect_constraints(store, id);
    let main = inspect_main(store, id);
    let port = inspect_port(store, id);
    let table = iron_document::table::table_of(doc, id).map(|t| t.to_string());
    let focus = contexts::Focus { world: composition::composition_of(doc, id), ..Default::default() };
    let sections = iron_document::contexts::Resolver::new(doc, store.contexts()).view_values(&focus).get(iron_document::contexts::Field::SECTIONS).to_owned();
    let entity = iron_document::composition::figured_by(doc, id);
    let problems: Vec<String> = store
        .problem_causes_for(std::iter::once(id).chain(entity))
        .into_iter()
        .filter(|c| c.shown == id || Some(c.shown) == entity)
        .map(|c| {
            let at = c.leaf.clone().unwrap_or_else(|| c.kind.to_owned());
            // Only the document Problems list has a complete reader count.
            format!("{at}: {}", c.message)
        })
        .collect();
    json!({"node": id.to_string(), "type": n.ty.name(), "name": name, "components": components, "addable": addable, "removable": removable, "component": component, "main": main, "port": port, "table": table, "constraints": constraints, "problems": problems, "sections": sections.split_whitespace().collect::<Vec<_>>()}).to_string()
}

fn inspect_constraints(store: &Store, id: NodeId) -> Json {
    use iron_document::{FacetKind, expand};
    let doc = store.tree();
    let part = match id.expanded_parts() {
        Some((owner, local)) if expand::main_definition(doc, owner).is_some() => local,
        Some(_) => return Json::Null,
        None => id,
    };
    let Some(parent) = doc.live(part).and_then(|n| n.parent) else { return Json::Null };
    if !doc.live(parent).is_some_and(|n| n.ty.name() == "template")
        || doc.facet(parent, FacetKind::Size).is_none()
        || !doc.live(part).is_some_and(|n| n.ty.spec().allows(FacetKind::Constraints))
    {
        return Json::Null;
    }
    let c = doc.get::<iron_document::facet::Constraints>(part);
    let word = |s: Option<&iron_document::Slot>, d: &str| s.and_then(|s| s.constant()).and_then(|v| v.as_str()).unwrap_or(d).to_owned();
    json!({
        "node": part.to_string(),
        "horizontal": word(c.map(|c| &c.horizontal), "left"),
        "vertical": word(c.map(|c| &c.vertical), "top"),
    })
}

fn inspect_main(store: &Store, id: NodeId) -> Json {
    let doc = store.tree();
    let Some(def) = iron_document::expand::main_definition(doc, id) else { return Json::Null };
    let name = node_name(doc, def);
    let ports: Vec<Json> = iron_document::author::ports_of(doc, def)
        .into_iter()
        .map(|(spec, name, dir, placed)| json!({"spec": spec.to_string(), "name": name, "dir": dir, "placed": placed, "port": port_json(store, spec)}))
        .collect();
    let instances = iron_document::author::entities_of(doc, def).len();
    let resizable =
        doc.children(def).iter().any(|&c| doc.live(c).is_some_and(|n| n.ty.name() == "template") && doc.facet(c, iron_document::FacetKind::Size).is_some());
    let pinned = store.pinned_state().filter(|p| p.def == def && p.scrub.is_none());
    let name_of = |id| node_name(doc, id);
    let kids =
        |n: NodeId, t: &str| doc.children(n).iter().copied().filter(|c| !c.is_expanded() && doc.live(*c).is_some_and(|x| x.ty.name() == t)).collect::<Vec<_>>();
    let text = |n: NodeId, p: &str| store.resolved(n, p.parse().expect("declared")).map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string()));
    let machines: Vec<Json> = iron_document::machine::machines(doc, def)
        .into_iter()
        .map(|(m, port)| {
            let states: Vec<_> = kids(m, "state").into_iter().map(|s| json!({"id": s.to_string(), "name": name_of(s)})).collect();
            let transitions: Vec<_> = kids(m, "transition").into_iter().map(|t| json!({"id": t.to_string(), "name": name_of(t), "from": text(t, "transition.from"), "to": text(t, "transition.to"), "ms": text(t, "transition.ms"), "ease": text(t, "transition.ease")})).collect();
            json!({"id": m.to_string(), "port": port, "states": states, "transitions": transitions, "pinned": pinned.filter(|p| p.machine == m).map(|p| p.state.clone())})
        })
        .collect();
    json!({"def": def.to_string(), "name": name, "ports": ports, "instances": instances, "resizable": resizable, "machines": machines})
}

fn port_json(store: &Store, spec: NodeId) -> Json {
    let doc = store.tree();
    let Some(p) = doc.get::<iron_document::facet::Port>(spec) else { return Json::Null };
    let text = |s: &iron_document::Slot| s.constant().and_then(|v| v.as_str()).map(str::to_owned);
    let name = node_name(doc, spec);
    let def = doc.live(spec).and_then(|n| n.parent);
    let follow = def
        .map(|d| doc.descendants(d))
        .unwrap_or_default()
        .into_iter()
        .filter(|a| !a.is_expanded())
        .find(|&a| doc.get::<iron_document::facet::Anchor>(a).and_then(|x| x.port.constant()).and_then(|v| v.as_ref()) == Some(spec))
        .and_then(|a| doc.get::<iron_document::facet::Anchor>(a))
        .and_then(|x| x.follow.constant())
        .and_then(|v| v.as_bool());
    json!({
        "spec": spec.to_string(),
        "name": name,
        "kind": text(&p.kind),
        "dir": text(&p.dir),
        "connector": text(&p.connector),
        "gender": text(&p.gender),
        "follow": follow,
        "signal": p.signal.constant().map(|v| v.to_string()),
        "bind": p.signal.expr().map(|e| e.to_string()),
        "kinds": iron_document::port::KINDS.iter().map(|k| k.name).collect::<Vec<_>>(),
        "datatype": p.datatype.constant().and_then(|v| v.as_str()).map(str::to_owned),
        "show": text(&p.show),
        "group": text(&p.group),
        "suggest": iron_document::author::type_suggestions(doc, spec),
    })
}

fn inspect_port(store: &Store, id: NodeId) -> Json {
    let doc = store.tree();
    let Some(a) = doc.get::<iron_document::facet::Anchor>(id) else { return Json::Null };
    let Some(port) = a.port.constant().and_then(|v| v.as_ref()) else { return Json::Null };
    let spec = if doc.live(port).is_some_and(|n| n.ty.name() == "port_spec") { port } else { port.expanded_parts().map(|(_, s)| s).unwrap_or(port) };
    let editable = id.path().first().is_some_and(|&root| iron_document::expand::main_definition(doc, root).is_some()) || !id.is_expanded();
    let mut j = port_json(store, spec);
    if let Some(o) = j.as_object_mut() {
        o.insert("editable".into(), Json::Bool(editable));
    }
    j
}

fn inspect_component(store: &Store, id: NodeId) -> Json {
    use iron_document::{FacetKind, Handle, LeafPath, definition};
    let doc = store.tree();
    let is_entity = doc.live(id).is_some_and(|n| n.ty.name() == "entity");
    let Some(entity) = (if is_entity { Some(id) } else { iron_document::composition::figured_by(doc, id) }) else { return Json::Null };
    let name_of = |id| node_name(doc, id);
    let Some(def) = doc.get::<iron_document::facet::Instance>(entity).and_then(|i| i.def.constant()).and_then(|v| v.as_ref()) else { return Json::Null };
    let Ok(inputs) = definition::inputs_of(doc, def) else { return Json::Null };
    let wired = |input: &str| -> Option<String> {
        let port =
            doc.children(entity).iter().copied().find(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port") && name_of(p).as_deref() == Some(input))?;
        let leaf = iron_document::Leaf { node: port, path: "port.signal".parse().expect("declared leaf") };
        let fed = store.reactive().expr_of(leaf).is_some_and(|e| doc.leaf(port, leaf.path).and_then(|s| s.expr()) != Some(e));
        fed.then(|| store.reactive().expr_of(leaf).map(|e| e.to_string()).unwrap_or_default())
    };
    let fields: Vec<Json> = inputs
        .iter()
        .filter_map(|input| {
            let path = LeafPath::new(FacetKind::Args, input.name).ok()?;
            let slot = doc.leaf(entity, path)?;
            let from = wired(input.name);
            let value = match &from {
                Some(_) => doc
                    .children(entity)
                    .iter()
                    .copied()
                    .find(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port") && name_of(p).as_deref() == Some(input.name))
                    .and_then(|p| store.resolved(p, "port.signal".parse().expect("declared leaf"))),
                None => store.resolved(entity, path),
            };
            let (edit, via, why) = match (&from, store.handle(entity, path)) {
                (Some(src), _) => ("locked", None, Some(format!("driven by its connection ({src})"))),
                (None, Handle::Direct) => ("direct", None, None),
                (None, Handle::Linear { source, .. } | Handle::Alias { source }) => ("via", Some(source.to_string()), None),
                (None, Handle::Entry(e)) => ("via", Some(e.source.to_string()), None),
                (None, Handle::Locked(reason)) => ("locked", None, Some(reason)),
            };
            Some(json!({
                "leaf": format!("args.{}", input.name),
                "field": input.name,
                "kind": value.as_ref().map(|v| format!("{:?}", v.kind()).to_lowercase()),
                "text": value.as_ref().map(|v| v.to_string()),
                "full": value.as_ref().map(|v| v.edit_text()),
                "bind": slot.expr().map(|e| e.to_string()),
                "edit": edit,
                "via": via,
                "why": why,
                "error": store.reactive().errors.get(&iron_document::Leaf { node: entity, path }),
                "key": key_state(store, iron_document::Leaf { node: entity, path }),
                "datatype": input.declared.then(|| input.ty.to_string()),
                "options": input.ty.options(),
                "auto": input.ty.auto,
                "unit": input_unit(store, entity, &input.ty),
                "show": port_text(doc, input.spec, "show"),
                "group": port_text(doc, input.spec, "group"),
                "list": input.ty.list_fields().map(|fields| json!({
                    "fields": fields.iter().map(|f| json!({"name": f.name, "datatype": f.ty.to_string(), "options": f.ty.options(), "optional": f.default.is_some()})).collect::<Vec<_>>(),
                    "items": value.as_ref().and_then(|v| input.ty.check(v, &|_| None).ok()).and_then(|v| v.elements()).unwrap_or_default().iter()
                        .map(|item| fields.iter().map(|f| (f.name.clone(), Json::String(item.field(&f.name).map(|x| match x { iron_document::Value::Number(n) if n.is_nan() => "auto".to_owned(), iron_document::Value::Str(t) => t.clone(), x => x.edit_text() }).unwrap_or_default()))).collect::<serde_json::Map<_, _>>())
                        .collect::<Vec<_>>(),
                })),
            }))
        })
        .collect();
    let linked = iron_document::expand::linked_definition(doc, entity).is_some();
    let figure = if is_entity { iron_document::composition::figures_of(doc, entity).first().copied() } else { Some(id) };
    let context: Vec<Json> = figure
        .map(|f| store.context_reads(f))
        .unwrap_or_default()
        .into_iter()
        .map(|(name, provider, value)| {
            let from = provider.map(|p| {
                let holder = doc.live(p).and_then(|n| n.parent);
                holder.and_then(name_of).or_else(|| holder.map(|h| h.to_string())).unwrap_or_else(|| "the document".into())
            });
            json!({"name": name, "from": from, "provider": provider.map(|p| p.to_string()), "text": value.map(|v| v.to_string())})
        })
        .collect();
    let port_of = |p: NodeId| doc.live(p).and_then(|n| n.parent).filter(|&e| doc.live(e).is_some_and(|n| n.ty.name() == "entity"));
    let ports: Vec<Json> = doc
        .children(entity)
        .iter()
        .copied()
        .filter(|&p| doc.live(p).is_some_and(|n| n.ty.name() == "port"))
        .map(|p| {
            let dir = doc.get::<iron_document::facet::Port>(p).and_then(|f| f.dir.constant().and_then(|v| v.as_str().map(str::to_owned)));
            let signal = iron_document::Leaf { node: p, path: "port.signal".parse().expect("declared leaf") };
            let wires: Vec<Json> = doc
                .relations_to(p)
                .filter(|r| r.rel == iron_document::RelKind::Connects && doc.is_live(r.from))
                .filter_map(|r| iron_document::port::ends(doc, r.from))
                .map(|(x, y)| if x == p { y } else { x })
                .map(|other| {
                    let owner = port_of(other);
                    json!({"port": other.to_string(), "name": name_of(other), "entity": owner.map(|e| e.to_string()), "entity_name": owner.and_then(name_of)})
                })
                .collect();
            json!({"node": p.to_string(), "name": name_of(p), "dir": dir, "text": store.resolved(p, signal.path).map(|v| iron_document::view::shown(&v)), "wires": wires})
        })
        .collect();
    let mut pictures: Vec<(NodeId, NodeId)> = Vec::new();
    for f in iron_document::composition::figures_of(doc, entity) {
        if let Some(c) = iron_document::composition::composition_of(doc, f).filter(|c| !pictures.iter().any(|(p, _)| p == c)) {
            pictures.push((c, f));
        }
    }
    let pictures: Vec<Json> = pictures.into_iter().map(|(c, f)| json!({"page": c.to_string(), "name": name_of(c), "figure": f.to_string()})).collect();
    let state: Vec<Json> = store
        .state_nodes(entity)
        .into_iter()
        .map(|(n, kind)| {
            let read = |f: &str| f.parse::<iron_document::LeafPath>().ok().and_then(|path| store.resolved(n, path));
            let text = |f: &str| read(f).map(|v| iron_document::view::shown(&v));
            let (kind, value, detail) = match kind {
                FacetKind::Accumulate => ("accumulate", text("accumulate.value"), text("accumulate.initial").map(|i| format!("starts at {i}"))),
                FacetKind::Trace => {
                    let of = doc.leaf(n, "trace.of".parse().expect("declared leaf")).and_then(|s| s.expr()).and_then(|e| match e {
                        iron_document::Expr::Ref(l) => name_of(l.node),
                        _ => None,
                    });
                    ("trace", text("trace.out"), text("trace.delay").map(|d| format!("{d} s behind {}", of.unwrap_or_else(|| "its input".into()))))
                }
                _ => {
                    let status = read("query.status").and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                    let error = read("query.error").and_then(|v| v.as_str().map(str::to_owned)).filter(|e| !e.is_empty());
                    let stale = read("query.stale").and_then(|v| v.as_bool()).unwrap_or(false);
                    (
                        "query",
                        text("query.value"),
                        Some(format!(
                            "{}{status}{}",
                            text("query.model").map(|m| format!("{m}: ")).unwrap_or_default(),
                            error.map(|e| format!(", {e}")).or(stale.then(|| ", stale".to_owned())).unwrap_or_default()
                        )),
                    )
                }
            };
            json!({"node": n.to_string(), "name": name_of(n), "kind": kind, "text": value, "detail": detail})
        })
        .collect();
    json!({"entity": entity.to_string(), "name": name_of(entity), "def": name_of(def), "def_id": def.to_string(), "linked": linked, "inputs": fields, "context": context, "ports": ports, "pictures": pictures, "state": state, "awake": store.entity_awake(entity)})
}

fn input_unit(store: &Store, entity: NodeId, ty: &iron_document::types::Type) -> Option<String> {
    use iron_document::types::Base;
    match &ty.base {
        Base::Quantity { unit: Some(u), .. } => Some(u.clone()),
        Base::Like(other) => {
            let v = store.resolved(entity, iron_document::LeafPath::new(iron_document::FacetKind::Args, other).ok()?)?;
            let (data, dim) = v
                .as_series()
                .map(|(d, dim)| (d.iter().copied().filter(|x| x.is_finite()).fold(0.0f64, |m, x| m.max(x.abs())), dim))
                .or_else(|| v.as_quantity())?;
            (!dim.is_none()).then(|| iron_document::units::display_unit(data, dim).0)
        }
        _ => None,
    }
}

fn port_text(doc: Tree<'_>, spec: NodeId, field: &str) -> Option<String> {
    let p = doc.get::<iron_document::facet::Port>(spec)?;
    let slot = match field {
        "show" => &p.show,
        _ => &p.group,
    };
    slot.constant().and_then(|v| v.as_str()).filter(|t| !t.is_empty()).map(str::to_owned)
}

fn key_state(store: &Store, leaf: iron_document::Leaf) -> &'static str {
    use iron_document::timeline_view as tv;
    match tv::clip_of(store.tree(), leaf) {
        None => "none",
        Some((clip, offset)) => {
            let u = store.clip_time(clip) - iron_document::time::start(store.tree(), clip) - offset;
            if iron_document::time::keys(store.tree(), clip).iter().any(|k| (k.t - u).abs() <= tv::AT_KEY) { "on" } else { "animated" }
        }
    }
}

fn inspector_current(store: &Store, id: NodeId, path: iron_document::LeafPath) -> Option<iron_document::Value> {
    store.resolved(id, path).or_else(|| {
        let node = store.tree().live(id)?;
        if !node.ty.spec().allows(path.facet) || !INSPECTOR_OPTIONAL.contains(&path.facet.name()) {
            return None;
        }
        path.facet.default_facet().get(path.field).and_then(|s| s.constant()).cloned()
    })
}

fn inspector_formula(text: &str) -> Option<String> {
    let t = text.trim();
    if let Some(inner) = t.strip_prefix("{=").and_then(|r| r.strip_suffix('}')) {
        return Some(inner.trim().to_owned());
    }
    t.strip_prefix('=').filter(|r| !r.trim().is_empty()).map(|r| r.trim().to_owned())
}

fn inspector_value(current: &iron_document::Value, text: &str) -> Result<iron_document::Value, String> {
    use iron_document::Value;
    let t = text.trim();
    let nums = |n: usize| -> Option<Vec<f64>> {
        let v: Vec<f64> = t.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
        (v.len() == n && v.iter().all(|v| v.is_finite())).then_some(v)
    };
    if t == "auto" && matches!(current, Value::Number(_) | Value::Quantity { .. }) {
        return Ok(Value::Number(f64::NAN));
    }
    let value = match current {
        Value::Number(_) => t.parse::<f64>().ok().filter(|v| v.is_finite()).map(Value::Number).or_else(|| Value::parse_quantity(t).ok()),
        Value::Series { .. } => Value::parse_series(t).and_then(Result::ok),
        Value::Bool(_) => t.parse().ok().map(Value::Bool),
        Value::Str(_) => Some(Value::Str(t.to_owned())),
        Value::Enum(_) => Some(Value::Enum(t.to_owned())),
        Value::Vec2(_) => nums(2).map(|v| Value::Vec2([v[0], v[1]])),
        Value::Vec3(_) => nums(3).map(|v| Value::Vec3([v[0], v[1], v[2]])),
        Value::Color(c) => {
            if let Some(alpha) = t.strip_prefix("alpha:") {
                let alpha = alpha.parse::<f32>().map_err(|e| e.to_string())?;
                if !alpha.is_finite() {
                    return Err("opacity must be finite".into());
                }
                return Ok(Value::Color([c[0], c[1], c[2], alpha.clamp(0.0, 1.0)]));
            }
            let h = t.trim_start_matches('#');
            let ch = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|b| b as f32 / 255.0);
            match h.len() {
                6 | 8 => (|| Some(Value::Color([ch(0)?, ch(2)?, ch(4)?, if h.len() == 8 { ch(6)? } else { c[3] }])))(),
                _ => None,
            }
        }
        Value::Quantity { .. } => Value::parse_quantity(t).ok(),
        _ => None,
    };
    value.ok_or_else(|| format!("{t:?} is not a {:?}", current.kind()))
}

pub(super) fn inspector_targets(node: &str, options: &Json) -> Result<Vec<NodeId>, String> {
    let names: Vec<String> = match options.get("nodes") {
        Some(nodes) => serde_json::from_value(nodes.clone()).map_err(|e| e.to_string())?,
        None => vec![node.to_owned()],
    };
    let mut ids = Vec::new();
    for name in names {
        let id = name.parse::<NodeId>().map_err(|e| e.to_string())?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Err("an inspector edit needs a target".into());
    }
    Ok(ids)
}

/// Resolve reversible writes first so conflicting edits can fail before commit.
/// `said`: the values it gives, by the leaves they are of; `None` once it does anything else.
fn inspector_patch_ops(store: &Store, id: NodeId, patch: &Json, said: &mut Option<Vec<(iron_document::Leaf, iron_document::Value)>>) -> Result<Vec<iron_document::Op>, String> {
    use iron_document::{FacetKind, Leaf, LeafPath, Op, Slot, Value};
    use std::collections::BTreeMap;
    let mut writes: BTreeMap<Leaf, Value> = BTreeMap::new();
    let mut bindings: Vec<Op> = Vec::new();
    if ["unbind", "add", "remove"].iter().any(|k| patch.get(k).and_then(|v| v.as_array()).is_some_and(|a| !a.is_empty())) {
        *said = None;
    }
    if let Some(values) = patch.get("values").and_then(|v| v.as_object()) {
        for (leaf, text) in values {
            let path = leaf.parse::<LeafPath>().map_err(|e| e.to_string())?;
            if let Some(formula) = text.as_str().and_then(inspector_formula) {
                let formula = formula.replace("$self.", &format!("#{}.args.", id.to_string().trim_start_matches('#')));
                let expr = iron_document::Expr::parse(&formula).map_err(|e| format!("formula: {e}"))?;
                bindings.push(Op::Set { id, path, slot: Slot::bound(expr) });
                *said = None;
                continue;
            }
            let current = inspector_current(store, id, path).ok_or_else(|| format!("no property {id}.{path}"))?;
            let value = inspector_value(&current, text.as_str().ok_or("a property value must be text")?)?;
            if let Some(keyed) = iron_document::timeline_view::set_animated_ops(store, iron_document::Leaf { node: id, path }, value.clone()) {
                said.iter_mut().for_each(|s| s.push((Leaf { node: id, path }, value.clone())));
                bindings.extend(keyed);
                continue;
            }
            if patch.get("replace").and_then(|v| v.as_bool()) == Some(true) && store.tree().leaf(id, path).is_some_and(|s| s.expr().is_some()) {
                bindings.push(Op::Set { id, path, slot: Slot::Const(value) });
                *said = None;
                continue;
            }
            let (target, value) = iron_document::handle::resolve_target(store.tree(), store.reactive(), Leaf { node: id, path }, value)?;
            said.iter_mut().for_each(|s| s.push((target, value.clone())));
            if let Some(prior) = writes.insert(target, value.clone())
                && prior != value
            {
                return Err(format!("linked fields require conflicting values of {target}"));
            }
        }
    }
    let mut adds = BTreeMap::new();
    let mut ops = Vec::new();
    for (target, value) in writes {
        if store.tree().facet(target.node, target.path.facet).is_none() {
            let comp = adds.entry((target.node, target.path.facet)).or_insert_with(|| target.path.facet.default_facet());
            comp.set(target.path.field, Slot::Const(value)).map_err(|e| e.to_string())?;
        } else {
            ops.push(Op::Set { id: target.node, path: target.path, slot: Slot::Const(value) });
        }
    }
    if let Some(unbind) = patch.get("unbind").and_then(|v| v.as_array()) {
        for leaf in unbind {
            let path = leaf.as_str().ok_or("unbind takes leaf paths")?.parse::<LeafPath>().map_err(|e| e.to_string())?;
            let value = store.resolved(id, path).ok_or_else(|| format!("{id}.{path} has no value to keep"))?;
            if matches!(value, Value::Fn(_)) {
                return Err("a function has no constant form; edit its formula instead".into());
            }
            ops.push(Op::Set { id, path, slot: Slot::Const(value) });
        }
    }
    let mut added: Vec<_> = adds.into_iter().map(|((id, _), comp)| Op::AddFacet { id, facet: comp }).collect();
    added.append(&mut ops);
    for op in bindings {
        if let Op::Set { id, path, slot } = &op
            && store.tree().facet(*id, path.facet).is_none()
        {
            let mut comp = path.facet.default_facet();
            comp.set(path.field, slot.clone()).map_err(|e| e.to_string())?;
            added.push(Op::AddFacet { id: *id, facet: comp });
        } else {
            added.push(op);
        }
    }
    if let Some(kinds) = patch.get("add").and_then(|v| v.as_array()) {
        for kind in kinds {
            let kind =
                kind.as_str().and_then(FacetKind::from_name).filter(|k| INSPECTOR_OPTIONAL.contains(&k.name())).ok_or("not an optional inspector component")?;
            if store.tree().facet(id, kind).is_none() {
                added.push(Op::AddFacet { id, facet: kind.default_facet() });
            }
        }
    }
    if let Some(remove) = patch.get("remove").and_then(|v| v.as_array()) {
        for kind in remove {
            let kind =
                kind.as_str().and_then(FacetKind::from_name).filter(|k| INSPECTOR_OPTIONAL.contains(&k.name())).ok_or("not an optional inspector component")?;
            if store.tree().facet(id, kind).is_some() {
                added.push(Op::RemoveFacet { id, kind });
            }
        }
    }
    Ok(added)
}

fn inspect_patch(store: &mut Store, node: &str, patch: &str) -> String {
    use iron_document::Op;
    let mut run = || -> Result<Json, String> {
        let patch: Json = serde_json::from_str(patch).map_err(|e| e.to_string())?;
        let ids = inspector_targets(node, &patch)?;
        store.pull_nodes(&ids);
        let (mut added, mut said) = (Vec::new(), Some(Vec::new()));
        for id in ids {
            for op in inspector_patch_ops(store, id, &patch, &mut said)? {
                if let Op::Set { id, path, slot } = &op {
                    if let Some(Op::Set { slot: prior, .. }) =
                        added.iter().find(|o| matches!(o, Op::Set { id: other, path: p, .. } if other == id && p == path))
                    {
                        if prior != slot {
                            return Err(format!("linked fields require conflicting values of {id}.{path}"));
                        }
                        continue;
                    }
                }
                added.push(op);
            }
        }
        if said.is_some_and(|s| store.try_values(s)) {
            return Ok(json!({"ok": true}));
        }
        added.retain(|op| match op {
            Op::Set { id, path, slot } => store.tree().leaf(*id, *path) != Some(slot),
            _ => true,
        });
        if added.is_empty() {
            return Ok(json!({"ok": true}));
        }
        let label = patch.get("label").and_then(|v| v.as_str()).unwrap_or("edit appearance").to_owned();
        commit_human(store, label, added)?;
        Ok(json!({"ok": true}))
    };
    let result = run();
    result.unwrap_or_else(|error| json!({"ok": false, "error": error})).to_string()
}

fn inspect_list(store: &mut Store, node: &str, input: &str, edit: &str) -> String {
    let mut run = || -> Result<(), String> {
        let edit: iron_document::types::ListEdit = serde_json::from_str(edit).map_err(|e| e.to_string())?;
        let entity: NodeId = node.parse().map_err(|_| format!("{node:?} is not a node"))?;
        let doc = store.tree();
        let def = doc.get::<iron_document::facet::Instance>(entity).and_then(|i| i.def.constant()).and_then(|v| v.as_ref()).ok_or("not a component")?;
        let spec = iron_document::definition::inputs_of(doc, def)?.into_iter().find(|i| i.name == input).ok_or_else(|| format!("no input {input}"))?;
        let path: iron_document::LeafPath = format!("args.{input}").parse().map_err(|_| "bad input name")?;
        let slot = doc.leaf(entity, path).ok_or_else(|| format!("no argument {input}"))?;
        let current = slot.constant().cloned().ok_or("this list is a formula: edit the formula")?;
        let next = spec.ty.edit_list(&current, &edit)?;
        let op = iron_document::Op::Set { id: entity, path, slot: iron_document::Slot::Const(next) };
        commit_human(store, format!("edit {input}"), vec![op]).map(|_| ())
    };
    let result = run();
    match result {
        Ok(()) => json!({"ok": true}),
        Err(e) => json!({"ok": false, "error": e}),
    }
    .to_string()
}

fn inspect_set(store: &mut Store, node: &str, leaf: &str, text: &str) -> String {
    let Ok(id) = node.parse::<NodeId>() else { return fail(format!("bad id {node:?}")) };
    let Ok(path) = leaf.parse::<iron_document::LeafPath>() else { return fail(format!("no leaf {leaf:?}")) };
    store.pull_nodes(&[id]);
    let Some(current) = store.resolved(id, path) else { return fail(format!("{id} has no {leaf}")) };
    let value = match inspector_value(&current, text) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let now = timestamp();
    let result = match store.set_through_handle(id, path, value, format!("set {leaf}"), Actor::Human, now) {
        Ok(None) => json!({"ok": true, "version": store.authored().version().0}),
        Ok(Some(applied)) => json!({"ok": true, "version": applied.version.0}),
        Err(error) => json!({"ok": false, "error": error}),
    };
    result.to_string()
}

fn inspect_bind(store: &mut Store, node: &str, leaf: &str, expr: &str) -> String {
    use iron_document::{Expr, LeafPath, Op, Slot};
    let Ok(id) = node.parse::<NodeId>() else { return fail(format!("bad id {node:?}")) };
    let Ok(path) = leaf.parse::<LeafPath>() else { return fail(format!("no leaf {leaf:?}")) };
    let slot = if expr.trim().is_empty() {
        store.pull_nodes(&[id]);
        match store.resolved(id, path) {
            Some(v) => Slot::Const(v),
            None => return fail(format!("{id} has no {leaf}")),
        }
    } else {
        match Expr::parse(expr.trim()) {
            Ok(e) => Slot::bound(e),
            Err(e) => return fail(e.to_string()),
        }
    };
    let label = if matches!(slot, Slot::Bound(_)) { format!("bind {leaf}") } else { format!("unbind {leaf}") };
    human_edit(store, label, vec![Op::Set { id, path, slot }])
}

fn human_edit(store: &mut Store, label: String, ops: Vec<iron_document::Op>) -> String {
    commit_human(store, label, ops).map(|version| json!({"ok":true,"version":version}).to_string()).unwrap_or_else(fail)
}

pub(super) fn commit_human(store: &mut Store, label: String, ops: Vec<iron_document::Op>) -> Result<u64, String> {
    let input = TransactionInput { label, actor: Actor::Human, ts: timestamp(), idempotency_key: None, ops, exact: false };
    store.apply(input).map(|a| a.version.0).map_err(|es| es.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))
}

fn image_demand(store: &Store, source: Option<String>) -> Result<String, String> {
    use iron_document::assets;
    let pages = if let Some(source) = source {
        let (root, _, _) = crate::picture::target(store.tree(), &source)?;
        Some(store.pages_shown_from(root))
    } else {
        store.shown_compositions().map(|pages| pages.into_iter().flat_map(|c| store.pages_shown_from(c)).collect())
    };
    let Some(pages) = pages else { return Ok(json!(assets::live_hashes(store)).to_string()) };
    let pages = pages.into_iter().collect();
    let hashes: std::collections::BTreeSet<_> = assets::images_on(store, &pages)
        .filter_map(|(_, asset)| asset.hash().map(str::to_owned))
        .collect();
    Ok(json!(hashes).to_string())
}

// Build only for explicit inspection. No index maintenance in the frame loop.
fn spatial(store: &Store) -> iron_spatial::Scene {
    let mut scene = iron_spatial::Scene::default();
    scene.update(store, Default::default());
    scene
}
fn bounds(scene: &iron_spatial::Scene, id: NodeId) -> Json {
    scene.bounds(id).map_or(Json::Null, |b| {
        let r = b.geometry;
        json!([r.x0, r.y0, r.x1, r.y1])
    })
}

fn problems(store: &Store) -> String {
    use iron_document::composition::{composition_of, figures_of};
    let doc = store.tree();
    let causes: Vec<_> = store
        .problem_causes()
        .iter()
        .map(|c| {
            let (comp, select) = composition_of(doc, c.shown)
                .map(|p| (Some(p), c.shown))
                .or_else(|| figures_of(doc, c.shown).into_iter().find_map(|f| composition_of(doc, f).map(|p| (Some(p), f))))
                .unwrap_or((None, c.shown));
            let at = match &c.leaf {
                Some(leaf) => format!("{}.{leaf}", c.node),
                None => format!("{} ({})", c.node, c.kind),
            };
            let line = match c.readers.len() {
                0 => format!("{at}: {}", c.message),
                n => format!("{at}: {} ({n} more failing because they read it)", c.message),
            };
            json!({"kind":c.kind,"node":c.node,"shown":c.shown,"select":select,"name":node_name(doc,c.shown),
            "type":doc.live(c.shown).map(|n|n.ty.name()),"composition":comp,"composition_name":comp.and_then(|p|node_name(doc,p)),
            "leaf":c.leaf,"message":c.message,"readers":c.readers.len(),"reader_nodes":c.readers.iter().take(50).collect::<Vec<_>>(),"line":line})
        })
        .collect();
    json!({"ok":true,"causes":causes}).to_string()
}

fn inspect_scrub(store: &mut Store, node: &str, leaf: &str, phase: &str, token: u32, value: f64, options: Option<String>) -> String {
    use iron_document::{Actor, GestureId, Handle, Value};
    let mut run = || -> Result<Json, String> {
        let options: Json = serde_json::from_str(options.as_deref().unwrap_or("{}")).map_err(|e| e.to_string())?;
        let ids = inspector_targets(node, &options)?;
        let leaves: Vec<String> =
            if let Some(leaves) = options.get("leaves") { serde_json::from_value(leaves.clone()).map_err(|e| e.to_string())? } else { vec![leaf.to_owned()] };
        if leaves.is_empty() {
            return Err("a scrub needs a property".into());
        }
        let paths = leaves.iter().map(|l| l.parse::<iron_document::LeafPath>().map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
        let channel = options.get("channel").and_then(|v| v.as_str());
        let alpha = channel == Some("alpha");
        // A colour picker's drag: `value` carries the whole colour packed as
        // 0xRRGGBBAA (exact in an f64), one preview per pointer move.
        let rgba = channel == Some("color");

        if phase == "begin" {
            for &id in &ids {
                for &path in &paths {
                    let current = inspector_current(store, id, path);
                    if !(matches!(current, Some(Value::Number(_))) && !alpha && !rgba || matches!(current, Some(Value::Color(_))) && (alpha || rgba)) {
                        return Err("this property cannot be scrubbed as a number".into());
                    }
                    if let Handle::Locked(why) = store.handle(id, path) {
                        return Err(why);
                    }
                }
            }
            let gesture = store.begin_gesture(&ids);
            return Ok(json!({"ok": true, "token": gesture.0}));
        }
        if store.active_gesture() != Some(GestureId(token as u64)) {
            return Err("the gesture ended or was cancelled by another edit".into());
        }
        match phase {
            "move" => {
                if !value.is_finite() {
                    return Err("value must be finite".into());
                }
                let mut writes = std::collections::BTreeMap::new();
                for &id in &ids {
                    for &path in &paths {
                        let next = if rgba {
                            let packed = value.clamp(0.0, u32::MAX as f64) as u32;
                            Value::Color(packed.to_be_bytes().map(|c| c as f32 / 255.0))
                        } else if alpha {
                            let Some(Value::Color(mut color)) = inspector_current(store, id, path) else {
                                store.cancel_gesture();
                                return Err("no colour".into());
                            };
                            color[3] = value.clamp(0.0, 1.0) as f32;
                            Value::Color(color)
                        } else {
                            Value::Number(value)
                        };
                        // Through a binding to its source, as that is now.
                        let resolved = store
                            .current(|s| iron_document::handle::resolve_target(s.tree(), s.reactive(), iron_document::Leaf { node: id, path }, next.clone()));
                        let (target, next) = match resolved {
                            Ok(v) => v,
                            Err(error) => {
                                store.cancel_gesture();
                                return Err(error);
                            }
                        };
                        if let Some(prior) = writes.insert(target, next.clone())
                            && prior != next
                        {
                            store.cancel_gesture();
                            return Err(format!("linked fields require conflicting values of {target}"));
                        }
                    }
                }
                for (target, next) in writes {
                    store.preview(target.node, target.path, next);
                }
            }
            "commit" => {
                if let Some(r) = store.commit_gesture(format!("set {leaf}"), Actor::Human, timestamp()) {
                    r.map_err(|es| es.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
                }
            }
            "cancel" => store.cancel_gesture(),
            _ => return Err("unknown scrub phase".into()),
        }
        Ok(json!({"ok": true}))
    };
    let result = run();

    result.unwrap_or_else(|error| json!({"ok": false, "error": error})).to_string()
}

#[cfg(all(test, feature = "work"))]
#[test]
fn side_panel_work_is_independent_of_hidden_pages() {
    use iron_document::work;
    let measure = |count| {
        let mut store = Store::new();
        let hidden = r#"<composition dims="3d"><light kind="point" shadow="true"/></composition>"#.repeat(count);
        let xml = format!(r#"<edit><composition id="$p" name="shown"><rect id="$r" w="50" h="50"/></composition>{hidden}</edit>"#);
        let (tx, plan) = edit::transaction(&store, &xml, "fixture", Actor::Human).unwrap();
        store.apply(tx).unwrap();
        let page = plan.aliases["$p"].to_string();
        let rect = plan.aliases["$r"].to_string();
        work::take();
        let rows: Json = serde_json::from_str(&layers(&mut store, &page, "[]")).unwrap();
        assert_eq!(rows["rows"][0]["id"], rect);
        assert_eq!(rows["rows"][0]["problem"], Json::Null);
        let inspected: Json = serde_json::from_str(&inspect(&mut store, &rect)).unwrap();
        assert_eq!(inspected["problems"], json!([]));
        let scoped = work::take();
        // A positive control for the counter, using the former Layers read.
        assert_eq!(store.problem_notes().len(), count);
        let (global, _) = work::take();
        assert!(global.iter().any(|&(name, n)| name == "nodes_with" && n >= count as u64));
        scoped
    };
    let base = measure(0);
    for n in [8, 128] {
        assert_eq!(measure(n), base, "{n} hidden pages");
    }
}

#[cfg(all(test, feature = "work"))]
#[test]
fn diagnostics_skip_healthy_repeat_copies() {
    let measure = |count| {
        let mut store = Store::new();
        let xml = format!(r#"<edit><composition name="shown"><group id="$g" repeat.count="{count}" repeat.max="2048"><rect w="10" h="10"/></group></composition></edit>"#);
        let (tx, plan) = edit::transaction(&store, &xml, "fixture", Actor::Human).unwrap();
        store.apply(tx).unwrap();
        let group = plan.aliases["$g"];
        assert_eq!(store.tree().children(group).iter().filter(|n| n.is_expanded()).count(), count);
        iron_document::work::take();
        assert!(store.problem_notes_for([group]).is_empty());
        iron_document::work::take()
    };
    assert_eq!(measure(1), measure(2048));
}

#[test]
fn inspector_shows_the_reason_without_a_partial_reader_count() {
    let mut store = Store::new();
    let xml = r#"<edit><composition name="shown"><let id="$a" name="a" value="{= 2 mW + 3}"/><rect id="$r" x="{= $a}" y="{= $a}" w="10" h="10"/></composition></edit>"#;
    let (tx, plan) = edit::transaction(&store, xml, "fixture", Actor::Human).unwrap();
    store.apply(tx).unwrap();
    let inspected: Json = serde_json::from_str(&inspect(&mut store, &plan.aliases["$r"].to_string())).unwrap();
    let problems = inspected["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1);
    assert!(!problems[0].as_str().unwrap().contains("more fail"));
    assert!(!store.problem_causes()[0].readers.is_empty());
}

#[test]
fn menu_metadata_follows_page_and_embed_changes_only() {
    let mut store = Store::new();
    let mut apply = |xml: &str| {
        let (tx, plan) = edit::transaction(&store, xml, "fixture", Actor::Human).unwrap();
        store.apply(tx).unwrap();
        let delta = store.take_changes();
        (plan.aliases, lists_changed(store.tree(), &delta))
    };
    let (ids, changes) = apply(r#"<edit><composition id="$p" name="shown"><rect id="$r" w="20" h="20"/></composition><composition id="$q" name="other"/></edit>"#);
    assert!(changes.0);
    let (p, q, r) = (ids["$p"], ids["$q"], ids["$r"]);
    assert_eq!(apply(&format!(r#"<edit><set id="{r}" x="5"/></edit>"#)).1, (false, false, false));
    assert_eq!(apply(&format!(r#"<edit><set id="{p}" name="renamed"/></edit>"#)).1, (true, false, true));
    let (embed, changes) = apply(&format!(r#"<edit><embed id="$e" in="{p}" source="{q}" w="150" h="150"/></edit>"#));
    assert!(changes.0);
    assert!(apply(&format!(r#"<edit><delete id="{}"/></edit>"#, embed["$e"])).1.0);
}

#[test]
fn panel_lists_follow_tombstones_and_undo() {
    use iron_document::narrative;
    let mut store = Store::new();
    let (tx, plan) = edit::transaction(&store, r#"<edit>
        <library name="library"><definition id="$d" name="d"/></library>
        <model name="model"><entity id="$e" name="e" instance.def="$d"/></model>
        <composition id="$c" name="home"><group id="$g"><rect id="$f" w="2" h="2"/></group></composition>
        <composition id="$other" name="other"/>
        <link rel="figures" from="$f" to="$e"/>
    </edit>"#, "setup", Actor::Human).unwrap();
    store.apply(tx).unwrap();
    let flags = |store: &mut Store| {
        let delta = store.take_changes();
        lists_changed(store.tree(), &delta)
    };
    assert!(flags(&mut store).2);
    for key in ["$f", "$g", "$c"] {
        let (tx, _) = edit::transaction(&store, &format!(r#"<edit><delete id="{}"/></edit>"#, plan.aliases[key]), "delete", Actor::Human).unwrap();
        store.apply(tx).unwrap();
        assert!(flags(&mut store).2, "delete {key}");
        store.undo(0).unwrap().unwrap();
        assert!(flags(&mut store).2, "undo {key}");
    }
    let op = iron_document::Op::Reparent { id: plan.aliases["$g"], parent: Some(plan.aliases["$other"]), order: iron_document::OrderKey::first() };
    commit_human(&mut store, "move".into(), vec![op]).unwrap();
    assert!(flags(&mut store).2);
    let (_, ops, _) = narrative::create_ops(store.tree(), "notes", narrative::parse_markdown("hello")).unwrap();
    commit_human(&mut store, "new".into(), ops).unwrap();
    assert_eq!(flags(&mut store), (false, true, false));
    store.undo(0).unwrap().unwrap();
    assert_eq!(flags(&mut store), (false, true, false));
}

/// The programs answer, all with `v`: who had a turn.
#[cfg(test)]
fn answer_all(store: &mut Store, now: f64, v: f64) -> Vec<NodeId> {
    let mut had = vec![];
    while let Some(batch) = store.hand_out(now) {
        had.extend(batch.turns.iter().map(|t| t.node));
        let all = batch.turns.iter().map(|t| iron_document::query::live::Answer::whole(t.node, &json!({"data": {"v": v}}))).collect();
        store.take_turns(batch.run, all).unwrap();
    }
    had
}

#[test]
fn settling_a_hidden_chain_waits_for_its_upstream_answer() {
    let mut store = Store::new();
    let (tx, plan) = edit::transaction(&store, r#"<edit>
        <composition id="$p" name="hidden">
          <let id="$v" name="v" value="1"/>
          <code_model id="$a" model="code:js" source="a" input="{= record(v: $v)}" debounce="0"/>
          <code_model id="$b" model="code:js" source="b" input="{= record(x: 1 * get(get($a, 'data', record()), 'v', 0))}" debounce="0"/>
        </composition>
        <composition id="$q" name="other"><code_model model="code:js" source="other" input="0"/></composition>
        <composition id="$r" name="show"><embed source="$p" w="100" h="100"/></composition>
    </edit>"#, "setup", Actor::Human).unwrap();
    store.apply(tx).unwrap();
    store.set_observe_all(false);
    assert!(store.hand_out(0.).is_none());
    let (a, b) = (plan.aliases["$a"], plan.aliases["$b"]);
    let read = |store: &mut Store| serde_json::from_str::<Json>(&settled(store, vec![b.to_string()])).unwrap();
    let page: Json = serde_json::from_str(&settled_page(&mut store, "show")).unwrap();
    assert_eq!(page["models"].as_array().unwrap().len(), 2);
    assert_eq!(answer_all(&mut store, 1., 1.), [a, b]);
    assert_eq!(read(&mut store)["done"], true);
    store.take_changes();
    let (tx, _) = edit::transaction(&store, &format!(r#"<edit><set id="{}" value="3"/></edit>"#, plan.aliases["$v"]), "change", Actor::Human).unwrap();
    store.apply(tx).unwrap();
    assert_eq!(store.layout_pages(&[]).len(), 1);
    assert_eq!(read(&mut store)["done"], false);
    let due = store.hand_out(8.).unwrap();
    assert_eq!((due.turns.len(), due.turns[0].node), (1, a));
    let say = |n| vec![iron_document::query::live::Answer::whole(n, &json!({"data": {"v": 3}}))];
    assert!(store.take_turns(due.run, say(a)).unwrap());
    assert_eq!(read(&mut store)["done"], false);
    let due = store.hand_out(8.).unwrap();
    assert_eq!((due.turns.len(), due.turns[0].node), (1, b));
    assert_eq!(store.resolved(b, "query.input".parse().unwrap()).unwrap().field("x"), Some(&iron_document::Value::Number(3.)));
    assert!(store.take_turns(due.run, say(b)).unwrap());
    assert_eq!(read(&mut store)["done"], true);
}

/// A program is looked at again, and nothing comes of it. Whoever was told it is busy hears that it rests.
#[test]
fn a_model_that_finds_nothing_new_is_said_to_rest() {
    let mut store = Store::new();
    let (tx, plan) = edit::transaction(&store, r#"<edit><composition id="$p"><let id="$v" name="v" value="1"/><code_model id="$m" model="code:js" source="a" input="{= 2}" debounce="0"/></composition></edit>"#, "setup", Actor::Human).unwrap();
    store.apply(tx).unwrap();
    let m = plan.aliases["$m"];
    assert_eq!(answer_all(&mut store, 0., 1.), [m]);
    let done = |store: &mut Store| serde_json::from_str::<Json>(&settled(store, vec![m.to_string()])).unwrap()["done"].as_bool().unwrap();
    // Asked for its whole answer for the first time, it has one more turn.
    assert!(!done(&mut store));
    assert_eq!(answer_all(&mut store, 1., 1.), [m]);
    store.take_rested();
    assert!(done(&mut store));
    let (tx, _) = edit::transaction(&store, &format!(r#"<edit><set id="{m}" debounce="1"/></edit>"#), "wait longer", Actor::Human).unwrap();
    store.apply(tx).unwrap();
    assert!(!done(&mut store) && store.take_rested().is_empty());
    assert!(answer_all(&mut store, 2., 1.).is_empty(), "it reads what it read");
    assert_eq!(store.take_rested(), [m].into());
    assert!(done(&mut store) && store.take_rested().is_empty());
}

#[test]
fn explicit_model_reads_wait_through_shared_or_visible_inputs() {
    for shared in [true, false] {
        let mut store = Store::new();
        let relay = if shared { r#"<let id="$relay" name="relay" value="{= get($a, 'data', 0)}"/>"# } else { "" };
        let input = if shared { "$relay" } else { "get($a, 'data', 0)" };
        let xml = format!(r#"<edit>
            <composition id="$source" name="source">
                <code_model id="$a" model="code:js" source="a" input="1" debounce="0"/>
            </composition>
            {relay}
            <composition id="$dest" name="dest">
                <code_model id="$b" model="code:js" source="b" input="{{= record(x: {input})}}" debounce="0"/>
            </composition>
            <composition name="reader"><rect x="{{= {input}}}" w="5" h="5"/></composition>
        </edit>"#);
        let (tx, plan) = edit::transaction(&store, &xml, "fixture", Actor::Human).unwrap();
        store.apply(tx).unwrap();
        store.set_observe_all(false);
        let ids = plan.aliases;
        if !shared { store.observe(iron_document::Interest::Nodes(vec![ids["$source"]])); }
        let due = store.hand_out(0.).unwrap();
        assert_eq!((due.turns.len(), due.turns[0].node), (1, ids["$a"]));
        let read = |s: &str| serde_json::from_str::<Json>(s).unwrap();
        let page = read(&settled_page(&mut store, "reader"));
        assert_eq!(page["done"], false);
        assert_eq!(page["models"][0]["id"], ids["$a"].to_string());
        let model = read(&settled(&mut store, vec![ids["$a"].to_string()]));
        assert_eq!(model["models"].as_array().unwrap().len(), 1);
        assert!(store.hand_out(0.5).is_none(), "a read must not request downstream consumers");
        let dependent = read(&settled(&mut store, vec![ids["$b"].to_string()]));
        assert_eq!(dependent["models"].as_array().unwrap().len(), 2);
        assert_eq!(dependent["done"], false);
    }
}

#[cfg(all(test, feature = "work"))]
#[test]
fn hidden_playheads_are_not_visited_on_preview_or_advance() {
    use iron_document::work;
    let mut store = Store::new();
    let xml = format!(r#"<edit><composition id="$p"><rect id="$r" w="10" h="10"/></composition>{}</edit>"#, "<composition/>".repeat(128));
    let (tx, ids) = edit::transaction(&store, &xml, "fixture", Actor::Human).unwrap();
    store.apply(tx).unwrap();
    for page in composition::compositions(store.tree()) { store.ensure_clock(page).unwrap(); }
    store.set_observe_all(false);
    store.observe(iron_document::Interest::Nodes(vec![ids.aliases["$p"]]));
    store.advance(0.);
    work::take();
    store.preview(ids.aliases["$r"], "transform2d.x".parse().unwrap(), iron_document::Value::Number(10.));
    store.advance(1.);
    let (_, maps) = work::take();
    assert_eq!(maps[work::CLOCKS].1, 0);
}

#[test]
fn a_model_that_cannot_run_is_diagnosable_without_an_endless_wait() {
    let mut store = Store::new();
    let (tx, plan) = edit::transaction(&store, r#"<edit><composition><code_model id="$m" source="run()" input="{= get(record(), 'nothing')}"/></composition></edit>"#, "fixture", Actor::Human).unwrap();
    store.apply(tx).unwrap();
    store.set_observe_all(false);
    assert!(store.hand_out(0.).is_none());
    let answer: Json = serde_json::from_str(&settled(&mut store, vec![plan.aliases["$m"].to_string()])).unwrap();
    assert_eq!(answer["done"], true);
    assert!(answer["models"][0]["error"].as_str().unwrap().contains("nothing"));
    store.advance(1.);
    assert!(!store.query_tick_due());
}
