//! Wire records checked at dispatch in debug builds and consumed by the TS generator.
#![allow(dead_code, non_snake_case)]
use serde_json::Value;
use std::collections::BTreeMap;

// replies: version
#[derive(serde::Deserialize)]
pub struct Identity {
    pub version: u64,
    pub instance: String,
    pub scope: Option<String>,
}

// replies: scope_info
#[derive(serde::Deserialize)]
pub struct ScopeInfo {
    pub schema: u32,
    pub scope: Option<String>,
    pub version: u64,
    pub frozen: bool,
    pub busy: bool,
}

#[derive(serde::Deserialize)]
pub struct ReplayFailure {
    pub index: usize,
    pub message: String,
}

// replies: scope_open
#[derive(serde::Deserialize)]
pub struct ScopeOpen {
    pub version: u64,
    pub replayed: usize,
    pub skipped: usize,
    pub failed: Option<ReplayFailure>,
}

// replies: scope_assign
#[derive(serde::Deserialize)]
pub struct Assigned {
    pub scope: Option<String>,
}

// replies: scope_template
#[derive(serde::Deserialize)]
pub struct Template {
    pub snapshot: String,
}

// replies: scope_freeze
#[derive(serde::Deserialize)]
pub struct Frozen {
    pub frozen: bool,
}

// replies: image_demand image_assets
pub type Hashes = Vec<String>;

// replies: clear_peers
pub type Clear = BTreeMap<String,Value>;

#[derive(serde::Deserialize)]
pub struct LogReady {
    pub pending: bool,
    pub scope: Option<String>,
    pub version: u64,
    pub gap: bool,
    pub ndjson: String,
    pub count: usize,
}

#[derive(serde::Deserialize)]
pub struct LogPending {
    pub pending: bool,
}

#[derive(serde::Deserialize)]
pub struct Deferred {
    pub deferred: bool,
}

#[derive(serde::Deserialize)]
pub struct Reload {
    pub reload: bool,
    pub local: u64,
    pub after: u64,
    pub outbox: String,
}

#[derive(serde::Deserialize)]
pub struct RoomCommit {
    pub local: u64,
    pub pending: usize,
    pub pushes: Vec<String>,
    pub rejected: usize,
    pub after: u64,
    pub version: u64,
    #[serde(default)]
    pub outbox: Option<String>,
}

// replies: room_open
#[derive(serde::Deserialize)]
pub struct RoomOpen {
    pub local: u64,
    pub pending: usize,
    pub pushes: Vec<String>,
    pub rejected: usize,
    pub after: u64,
    pub version: u64,
    pub client: u32,
    pub outbox: String,
}

// replies: scope_log
#[derive(serde::Deserialize)]
#[serde(untagged)]
pub enum ScopeLog { Ready(LogReady), Pending(LogPending) }

// replies: room_exchange
#[derive(serde::Deserialize)]
#[serde(untagged)]
pub enum Exchange { Deferred(Deferred), Reload(Reload), Commit(RoomCommit) }

#[derive(serde::Deserialize)]
pub struct ModelStatus {
    pub id: String,
    pub status: String,
    pub busy: bool,
    pub published: Option<u64>,
    pub sceneItems: usize,
    pub dataKeys: Vec<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub warnings: Option<Vec<String>>,
}

// replies: settled settled_page model_status
#[derive(serde::Deserialize)]
pub struct Settlement {
    pub done: bool,
    pub seq: u64,
    pub models: Vec<ModelStatus>,
}

#[derive(serde::Deserialize)]
pub struct Problem {
    pub op: Option<usize>,
    pub message: String,
}

// replies: tx_apply
#[derive(serde::Deserialize)]
pub struct Applied {
    pub ok: bool,
    pub version: u64,
    pub aliases: BTreeMap<String,String>,
    /// Steps whose words are gone; they still happen.
    #[serde(default)]
    pub silent: Option<Vec<String>>,
    pub layout_pages: BTreeMap<String,String>,
    pub models: Vec<String>,
}

// replies: tx_plan
#[derive(serde::Deserialize)]
pub struct Planned {
    pub ok: bool,
    pub version: u64,
    pub verbs: Vec<String>,
    pub operations: usize,
}

#[derive(serde::Deserialize)]
pub struct SceneItem {
    pub id: String,
    pub key: String,
    pub kind: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub meta: Option<Value>,
    pub bounds: Option<[f64;4]>,
    pub drag: bool,
}

#[derive(serde::Deserialize)]
pub struct SceneView {
    pub group: String,
    pub model: Option<String>,
    pub models: Vec<String>,
    pub composition: String,
    pub items: Vec<SceneItem>,
}

// replies: scene_views
pub type Scenes = Vec<SceneView>;

#[derive(serde::Deserialize)]
pub struct Leaf {
    pub authored: Value,
    pub resolved: Value,
    #[serde(default)]
    pub error: Option<String>,
}

// ts: import('../model/discovery.generated').ModelInput
pub type ModelInput = Value;

// ts: import('../model/discovery.generated').NodeOwner
pub type Owner = Value;

// ts: import('../model/discovery.generated').MeshInfo
pub type MeshInfo = Value;

// ts: import('../model/discovery.generated').MeshHit
pub type MeshHit = Value;

// ts: import('../model/discovery.generated').Visibility
pub type Visibility = Value;

#[derive(serde::Deserialize)]
pub struct NodeDto {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub parent: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub page: Option<String>,
    #[serde(default)]
    pub def: Option<String>,
    #[serde(default)]
    pub entity: Option<String>,
    #[serde(default)]
    pub sceneOf: Option<String>,
    #[serde(default)]
    pub sceneModels: Option<Vec<String>>,
    #[serde(default)]
    pub inputs: Option<Vec<ModelInput>>,
    #[serde(default)]
    pub owners: Option<Vec<Owner>>,
    #[serde(default)]
    pub children: Option<Vec<String>>,
    pub childCount: usize,
    pub derivedCount: usize,
    #[serde(default)]
    pub leaves: Option<BTreeMap<String,Leaf>>,
    #[serde(default)]
    pub bounds: Option<Option<[f64;4]>>,
}

// replies: doc_tree doc_find
#[derive(serde::Deserialize)]
pub struct TreeAnswer {
    pub version: u64,
    pub nodes: Vec<NodeDto>,
    pub truncated: bool,
    pub total: usize,
}

#[derive(serde::Deserialize)]
pub struct ChangeNode {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub name: Option<String>,
    pub parent: Option<String>,
    pub page: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct ChangeLeaf {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub name: Option<String>,
    pub leaf: String,
    pub before: Value,
    pub after: Value,
}

// replies: doc_changes
#[derive(serde::Deserialize)]
pub struct Changes {
    pub since: u64,
    pub version: u64,
    pub gap: bool,
    pub leaves: Vec<ChangeLeaf>,
    pub created: Vec<ChangeNode>,
    pub deleted: Vec<Gone>,
}

// replies: leaf_json
pub type Leaves = BTreeMap<String,Value>;

#[derive(serde::Deserialize)]
pub struct LibraryEntry {
    pub name: String,
    pub title: String,
    pub about: String,
}

// replies: library_list
pub type Catalogue = Vec<LibraryEntry>;

// replies: trial_source
#[derive(serde::Deserialize)]
pub struct TrialSource {
    pub source: String,
    #[serde(default)]
    pub input: Option<Value>,
    /// Inputs that have no value here.
    #[serde(default)]
    pub held: Vec<String>,
}

// replies: library_describe
#[derive(serde::Deserialize)]
pub struct Description {
    pub text: String,
}

#[derive(serde::Deserialize)]
pub struct Connections {
    #[serde(default)]
    pub driven_by: Option<Vec<Value>>,
    #[serde(default)]
    pub drives: Option<Vec<Value>>,
}

// replies: connections
pub type Links = Option<Connections>;

#[derive(serde::Deserialize)]
pub struct Figure {
    pub node: String,
    pub composition: Option<String>,
    pub name: Option<String>,
}

// replies: counterparts
#[derive(serde::Deserialize)]
pub struct Counterparts {
    pub entity: Option<String>,
    pub figures: Vec<Figure>,
}

#[derive(serde::Deserialize)]
pub struct LayoutReport {
    pub overlapCount: usize,
    pub clippedCount: usize,
    pub pastEdge: Vec<Value>,
    pub largestEmpty: Value,
}

#[derive(serde::Deserialize)]
pub struct SpatialHit {
    pub id: String,
    pub bounds: [f64;4],
    #[serde(default)]
    pub sceneItem: Option<String>,
}

// replies: build_info
#[derive(serde::Deserialize)]
pub struct BuildInfo {
    pub profile: String,
    pub opt: String,
    pub simd: bool,
    pub fast: bool,
    pub gfx: String,
}

// replies: frame_stats
#[derive(serde::Deserialize)]
pub struct FrameStats {
    pub t: f64,
    pub views: BTreeMap<String,u64>,
    pub tick_fps: Option<f64>,
    pub canvas: Option<[u32;2]>,
    pub build: BuildInfo,
}

#[derive(serde::Deserialize)]
pub struct Composition {
    pub id: String,
    pub name: Option<String>,
    pub dims: String,
    pub session: bool,
    pub embedded: bool,
}

// replies: compositions
pub type Compositions = Vec<Composition>;

// replies: image_asset
#[derive(serde::Deserialize)]
pub struct PictureAsset {
    pub ok: bool,
    pub hash: String,
    pub width: u32,
    pub height: u32,
}

// replies: import_image_plane
#[derive(serde::Deserialize)]
pub struct ImportedImage {
    pub ok: bool,
    pub id: String,
}

// replies: agent_undo
#[derive(serde::Deserialize)]
pub struct Undone {
    pub ok: bool,
    pub version: u64,
    pub models: Vec<String>,
}

// replies: select
#[derive(serde::Deserialize)]
pub struct Success {
    pub ok: bool,
}

// replies: export_svg
#[derive(serde::Deserialize)]
pub struct Svg {
    pub ok: bool,
    pub svg: String,
    #[serde(default)]
    pub cuts: Option<Vec<String>>,
}


// replies: to_path import_svg import_svg_flat
#[derive(serde::Deserialize)]
pub struct Conversion {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub cuts: Option<Vec<String>>,
    #[serde(default)]
    pub nodes: Option<usize>,
    #[serde(default)]
    pub anchors: Option<usize>,
    #[serde(default)]
    pub definitions: Option<usize>,
    #[serde(default)]
    pub references: Option<usize>,
}

// replies: link
#[derive(serde::Deserialize)]
pub struct Link {
    pub ok: bool,
    #[serde(default)]
    pub question: Option<BTreeMap<String,Value>>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct Gone {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
}

// replies: picture
#[derive(serde::Deserialize)]
pub struct PictureTicket {
    pub ok: bool,
    #[serde(default)]
    pub ticket: Option<u64>,
    #[serde(default)]
    pub error: Option<String>,
}

// ts: import('../model/images').ModelImage
pub type PictureImage = Value;
// ts: import('../model/capture').CaptureFrame
pub type PictureFrame = Value;
// ts: import('../model/capture').CapturePixels
pub type PicturePixels = Value;

// replies: picture_poll
#[derive(serde::Deserialize)]
pub struct PictureResult {
    #[serde(default)]
    pub pending: Option<bool>,
    #[serde(default)]
    pub ok: Option<bool>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub image: Option<PictureImage>,
    #[serde(default)]
    pub frame: Option<PictureFrame>,
    #[serde(default)]
    pub pixels: Option<PicturePixels>,
    #[serde(default)]
    pub node: Option<String>,
}

// replies: edit_math_sources
// ts: [number, string, string][]
pub type Equations = Vec<(usize, String, String)>;

// replies: schema
// ts: Awaited<ReturnType<import('../model/api').DocumentApi['schema']>>
pub type AgentSchema = Value;

// replies: edit_plan edit_plan_math
// ts: Awaited<ReturnType<import('../model/api').DocumentApi['plan']>>
pub type AgentPlan = Value;

// replies: apply
// ts: Awaited<ReturnType<import('../model/api').DocumentApi['apply']>>
pub type AgentApply = Value;


// replies: index
// ts: Awaited<ReturnType<import('../model/api').DocumentApi['index']>>
pub type AgentIndex = Value;

// replies: netlists
// ts: Awaited<ReturnType<import('../model/api').DocumentApi['netlists']>>
pub type AgentNetlists = Value;
