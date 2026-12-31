//! Replies the shell's panels read (src-ui/lib, src-ui/views), checked at
//! dispatch in debug builds and consumed by the TS generator. A fallible
//! reply is its success record or `Refusal` (`{"ok": false, "error"}`).
#![allow(dead_code, non_snake_case)]
use serde_json::Value;
use std::collections::BTreeMap;

// ts: true
pub type Yes = bool;

// ts: { ok: false; error: string }
pub type Refusal = Value;

// ts: "none" | "animated" | "on"
pub type KeyState = String;

// ts: "accumulate" | "trace" | "query"
pub type StateKind = String;

// ts: "auto" | "always" | "on_demand"
pub type RunMode = String;

// ts: "strip" | "graph"
pub type MachineLayout = String;

// ts: "number" | "color" | "text"
pub type ChannelKind = String;

// ts: "object" | "property"
pub type RowKind = String;

// ts: number | string | null
pub type ChannelValue = Value;

// ts: [string[], boolean]
pub type StripOrder = (Vec<String>, bool);

#[derive(serde::Deserialize)]
pub struct Done {
    pub ok: Yes,
    #[serde(default)]
    pub version: Option<u64>,
}

// replies: inspect_patch inspect_animate set_run_mode inspect_list text_style text_point detach table_edit inspect_bind
// ts: Done | Refusal
pub type DoneReply = Done;

// ---- author (every verb's fields; each verb sends its own) ----

#[derive(serde::Deserialize)]
pub struct SliceRef {
    pub tween: String,
    pub channel: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct PromoteClip {
    pub id: String,
    pub name: String,
    pub prop: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct AttachControl {
    pub id: String,
    pub name: String,
    pub port: bool,
}

#[derive(serde::Deserialize)]
pub struct Attachment {
    pub control: Option<String>,
    pub dx: Option<f64>,
    pub dy: Option<f64>,
}

#[derive(serde::Deserialize)]
pub struct AttachPoint {
    pub id: String,
    pub index: u64,
    pub attachment: Option<Attachment>,
}

#[derive(serde::Deserialize)]
pub struct AttachPath {
    pub id: String,
    pub name: String,
    pub packed: bool,
    pub points: Vec<AttachPoint>,
}

#[derive(serde::Deserialize)]
pub struct Authored {
    pub ok: Yes,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub version: Option<u64>,
    #[serde(default)]
    pub made: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub slices: Option<Vec<SliceRef>>,
    #[serde(default)]
    pub instance: Option<String>,
    #[serde(default)]
    pub clips: Option<Vec<PromoteClip>>,
    #[serde(default)]
    pub definition: Option<String>,
    #[serde(default)]
    pub component: Option<String>,
    #[serde(default)]
    pub states: Option<Vec<String>>,
    #[serde(default)]
    pub stops: Option<Vec<f64>>,
    #[serde(default)]
    pub changes: Option<Vec<String>>,
    #[serde(default)]
    pub main: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub controls: Option<Vec<AttachControl>>,
    #[serde(default)]
    pub paths: Option<Vec<AttachPath>>,
    #[serde(default)]
    pub picked_point: Option<String>,
}

// replies: author
// ts: Authored | Refusal
pub type AuthorReply = Authored;

// ---- states (machines.md §6) ----

#[derive(serde::Deserialize)]
pub struct PinScrub {
    pub from: String,
    pub to: String,
    pub progress: f64,
}

#[derive(serde::Deserialize)]
pub struct StatePin {
    pub def: String,
    pub name: Option<String>,
    pub machine: String,
    pub state: String,
    pub scrub: Option<PinScrub>,
}

#[derive(serde::Deserialize)]
pub struct MachineTween {
    pub id: String,
    pub channel: Option<String>,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub ease: Option<String>,
    pub shaped: bool,
}

#[derive(serde::Deserialize)]
pub struct MachineTransition {
    pub id: String,
    pub name: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub ms: Option<f64>,
    pub ease: Option<String>,
    pub tweens: Vec<MachineTween>,
    pub ms_formula: bool,
}

#[derive(serde::Deserialize)]
pub struct StatePair {
    pub from: String,
    pub to: String,
    pub transition: Option<String>,
    pub ms: Option<f64>,
    pub moves: Vec<String>,
}

#[derive(serde::Deserialize)]
pub struct PoseSetter {
    pub patch: String,
    pub states: Vec<String>,
    pub ties: u64,
}

#[derive(serde::Deserialize)]
pub struct MachineState {
    pub id: String,
    pub name: Option<String>,
    pub pose: BTreeMap<String,ChannelValue>,
    pub own: Vec<String>,
    pub by: BTreeMap<String,PoseSetter>,
}

#[derive(serde::Deserialize)]
pub struct MachineNow {
    pub state: Option<String>,
    pub transition: Option<String>,
    pub progress: Option<f64>,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct Machine {
    pub id: String,
    pub port: String,
    pub states: Vec<MachineState>,
    pub transitions: Vec<MachineTransition>,
    pub pairs: Vec<StatePair>,
    pub layout: MachineLayout,
    pub order: StripOrder,
    pub pinned: Option<String>,
    #[serde(rename = "default")]
    pub initial: Option<String>,
    pub current: Option<MachineNow>,
}

#[derive(serde::Deserialize)]
pub struct ChannelPart {
    pub node: String,
    pub shown: Option<String>,
    pub name: String,
    pub path: String,
}

#[derive(serde::Deserialize)]
pub struct MachineChannel {
    pub id: String,
    pub name: String,
    pub rest: ChannelValue,
    pub kind: ChannelKind,
    pub parts: Vec<ChannelPart>,
}

#[derive(serde::Deserialize)]
pub struct MachineView {
    pub def: String,
    pub name: Option<String>,
    pub main: Option<String>,
    pub entity: Option<String>,
    pub machines: Vec<Machine>,
    pub channels: Vec<MachineChannel>,
    pub main_of: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct MachineAnswer {
    pub ok: Yes,
    pub view: Option<MachineView>,
    pub pinned: Option<StatePin>,
    pub shared: u64,
}

// replies: machine_view
// ts: MachineAnswer | Refusal
pub type MachineReply = MachineAnswer;

#[derive(serde::Deserialize)]
pub struct StateKey {
    pub ok: Yes,
    pub def: String,
    pub machine: String,
    pub entity: String,
    pub entity_name: Option<String>,
    pub state: Option<String>,
    pub from: Option<String>,
}

// replies: state_key
// ts: StateKey | Refusal
pub type StateKeyReply = StateKey;

// ---- the inspector ----

#[derive(serde::Deserialize)]
pub struct ListColumn {
    pub name: String,
    pub datatype: String,
    pub options: Option<Vec<String>>,
    pub optional: bool,
}

#[derive(serde::Deserialize)]
pub struct InputList {
    pub fields: Vec<ListColumn>,
    pub items: Vec<BTreeMap<String,String>>,
}

#[derive(serde::Deserialize)]
pub struct InspectField {
    pub leaf: String,
    pub field: String,
    pub kind: Option<String>,
    pub text: Option<String>,
    pub full: Option<String>,
    pub bind: Option<String>,
    pub edit: String,
    pub via: Option<String>,
    pub why: Option<String>,
    pub options: Option<Vec<String>>,
    pub key: KeyState,
    pub auto: bool,
    pub error: Option<String>,
    #[serde(default)]
    pub datatype: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub show: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub list: Option<InputList>,
}

#[derive(serde::Deserialize)]
pub struct InspectFacet {
    pub kind: String,
    pub fields: Vec<InspectField>,
}

#[derive(serde::Deserialize)]
pub struct ContextRead {
    pub name: String,
    pub from: Option<String>,
    pub provider: Option<String>,
    pub text: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct PortWire {
    pub port: String,
    pub name: Option<String>,
    pub entity: Option<String>,
    pub entity_name: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct EntityPort {
    pub node: String,
    pub name: Option<String>,
    pub dir: Option<String>,
    pub text: Option<String>,
    pub wires: Vec<PortWire>,
}

#[derive(serde::Deserialize)]
pub struct EntityPicture {
    pub page: String,
    pub name: Option<String>,
    pub figure: String,
}

#[derive(serde::Deserialize)]
pub struct EntityState {
    pub node: String,
    pub name: Option<String>,
    pub kind: StateKind,
    pub text: Option<String>,
    pub detail: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct InspectInstance {
    pub entity: String,
    pub name: Option<String>,
    pub def: Option<String>,
    pub def_id: String,
    pub linked: bool,
    pub inputs: Vec<InspectField>,
    pub context: Vec<ContextRead>,
    pub ports: Vec<EntityPort>,
    pub pictures: Vec<EntityPicture>,
    pub state: Vec<EntityState>,
    pub awake: bool,
}

#[derive(serde::Deserialize)]
pub struct InspectPort {
    pub spec: String,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub dir: Option<String>,
    pub connector: Option<String>,
    pub gender: Option<String>,
    pub follow: Option<bool>,
    pub signal: Option<String>,
    pub bind: Option<String>,
    pub kinds: Vec<String>,
    pub datatype: Option<String>,
    pub show: Option<String>,
    pub group: Option<String>,
    pub suggest: Vec<String>,
    #[serde(default)]
    pub editable: Option<bool>,
}

#[derive(serde::Deserialize)]
pub struct MainPort {
    pub spec: String,
    pub name: String,
    pub dir: String,
    pub placed: bool,
    pub port: Option<InspectPort>,
}

#[derive(serde::Deserialize)]
pub struct MainState {
    pub id: String,
    pub name: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct MainTransition {
    pub id: String,
    pub name: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub ms: Option<String>,
    pub ease: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct MainMachine {
    pub id: String,
    pub port: String,
    pub states: Vec<MainState>,
    pub transitions: Vec<MainTransition>,
    pub pinned: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct InspectMain {
    pub def: String,
    pub name: Option<String>,
    pub ports: Vec<MainPort>,
    pub instances: u64,
    pub resizable: bool,
    pub machines: Vec<MainMachine>,
}

#[derive(serde::Deserialize)]
pub struct InspectConstraints {
    pub node: String,
    pub horizontal: String,
    pub vertical: String,
}

#[derive(serde::Deserialize)]
pub struct Inspected {
    pub node: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub name: Option<String>,
    pub components: Vec<InspectFacet>,
    pub addable: Vec<String>,
    pub removable: Vec<String>,
    pub component: Option<InspectInstance>,
    pub main: Option<InspectMain>,
    pub port: Option<InspectPort>,
    pub table: Option<String>,
    pub constraints: Option<InspectConstraints>,
    pub problems: Vec<String>,
    pub sections: Vec<String>,
}

// replies: inspect
pub type Inspection = Option<Inspected>;

// replies: inspect_nodes
pub type Inspections = Vec<Inspection>;

#[derive(serde::Deserialize)]
pub struct PortCandidate {
    pub port: String,
    pub name: Option<String>,
    pub entity: String,
    pub entity_name: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct PortCandidates {
    pub ok: Yes,
    pub ports: Vec<PortCandidate>,
}

// replies: port_candidates
// ts: PortCandidates | Refusal
pub type PortCandidatesReply = PortCandidates;

#[derive(serde::Deserialize)]
pub struct StateReset {
    pub ok: Yes,
    pub reset: u64,
}

// replies: reset_state
// ts: StateReset | Refusal
pub type ResetReply = StateReset;

#[derive(serde::Deserialize)]
pub struct Picked {
    pub node: String,
    #[serde(rename = "type")]
    pub ty: Option<String>,
    pub name: Option<String>,
    pub panel: Option<String>,
    pub chain: Option<String>,
}

// replies: selection
pub type Picks = Vec<Picked>;

#[derive(serde::Deserialize)]
pub struct ThemeToken {
    pub id: Option<String>,
    pub name: String,
    pub light: String,
    pub dark: String,
}

// replies: tokens
#[derive(serde::Deserialize)]
pub struct Tokens {
    #[serde(default)]
    pub dark: Option<bool>,
    #[serde(default)]
    pub tokens: Option<Vec<ThemeToken>>,
}

// ---- compositions ----

#[derive(serde::Deserialize)]
pub struct CompositionInfo {
    pub ok: Yes,
    pub id: String,
    pub run: RunMode,
    pub live: bool,
    pub running: Vec<String>,
}

// replies: composition_info
// ts: CompositionInfo | Refusal
pub type CompositionInfoReply = CompositionInfo;

#[derive(serde::Deserialize)]
pub struct Latency {
    pub ok: Yes,
    pub ready: bool,
    #[serde(default)]
    pub composition: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub centre: Option<[f64; 2]>,
}

// replies: latency
// ts: Latency | Refusal
pub type LatencyReply = Latency;

// ---- Settings → Developer ----

#[derive(serde::Deserialize)]
pub struct ProblemCause {
    pub kind: String,
    pub node: String,
    pub shown: String,
    pub select: String,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub ty: Option<String>,
    pub composition: Option<String>,
    pub composition_name: Option<String>,
    pub leaf: Option<String>,
    pub message: String,
    pub readers: u64,
    pub reader_nodes: Vec<String>,
    pub line: String,
}

// replies: problems
#[derive(serde::Deserialize)]
pub struct Problems {
    pub ok: bool,
    pub causes: Vec<ProblemCause>,
}

#[derive(serde::Deserialize)]
pub struct LogLine {
    pub seq: u64,
    pub at: f64,
    pub level: String,
    pub target: String,
    pub message: String,
    pub count: u32,
}

// replies: engine_log
#[derive(serde::Deserialize)]
pub struct EngineLog {
    pub entries: Vec<LogLine>,
    #[serde(default)]
    pub last: Option<u64>,
    #[serde(default)]
    pub errors: Option<u64>,
    #[serde(default)]
    pub warnings: Option<u64>,
    #[serde(default)]
    pub now: Option<f64>,
}

// ---- the timeline ----

#[derive(serde::Deserialize)]
pub struct Clock {
    pub ok: Yes,
    pub page: String,
    pub page_name: String,
    pub id: String,
    pub t: f64,
    pub playing: bool,
    pub autokey: bool,
    pub rate: f64,
    pub loop_in: f64,
    pub loop_out: f64,
    pub end: f64,
}

// replies: clock_read
// ts: Clock | Refusal
pub type ClockReply = Clock;

#[derive(serde::Deserialize)]
pub struct Axis {
    pub ok: Yes,
    pub t0: Option<f64>,
    pub pps: Option<f64>,
    pub y0: Option<f64>,
}

// replies: timeline_axis
// ts: Axis | Refusal
pub type AxisReply = Axis;

#[derive(serde::Deserialize)]
pub struct LaneRun {
    pub name: Option<String>,
    pub progress: f64,
    pub from: String,
    pub to: String,
}

#[derive(serde::Deserialize)]
pub struct LaneState {
    pub state: Option<String>,
    pub running: Option<LaneRun>,
    pub index: u64,
}

#[derive(serde::Deserialize)]
pub struct TimelineRow {
    pub instance: Option<String>,
    pub kind: RowKind,
    pub label: String,
    pub y: f64,
    pub target: String,
    pub prop: Option<String>,
    pub clip: Option<String>,
    pub error: bool,
    pub why: Option<String>,
    pub keyed: bool,
    pub lane: bool,
    pub state: Option<LaneState>,
    pub tween: Option<String>,
    pub bars: Vec<String>,
    pub open: Option<bool>,
}

#[derive(serde::Deserialize)]
pub struct TimelineInside {
    pub from: String,
    pub to: String,
    pub own: bool,
    pub secs: f64,
    pub transition: Option<String>,
    pub cursor: f64,
}

#[derive(serde::Deserialize)]
pub struct TimelineRows {
    pub ok: Yes,
    pub rows: Vec<TimelineRow>,
    pub y0: f64,
    pub zoom: f64,
    pub label_w: f64,
    pub ruler_h: f64,
    pub row_h: f64,
    pub top: f64,
    pub inset: f64,
    pub inside: Option<TimelineInside>,
}

// replies: timeline_rows
// ts: TimelineRows | Refusal
pub type TimelineRowsReply = TimelineRows;

// ---- narratives ----

#[derive(serde::Deserialize)]
pub struct NarrativeEntry {
    pub id: String,
    pub name: String,
    pub blocks: u64,
}

#[derive(serde::Deserialize)]
pub struct NarrativeList {
    pub ok: Yes,
    pub narratives: Vec<NarrativeEntry>,
}

// replies: narrative_list
// ts: NarrativeList | Refusal
pub type NarrativeListReply = NarrativeList;

#[derive(serde::Deserialize)]
pub struct NarrativeMark {
    #[serde(rename = "type")]
    pub kind: String,
    pub start: u64,
    pub end: u64,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub digits: Option<u32>,
    #[serde(default)]
    pub href: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub stale: Option<bool>,
}

#[derive(serde::Deserialize)]
pub struct NarrativeBlock {
    pub id: String,
    pub kind: String,
    pub level: u32,
    /// Of a view block: the step that goes to its page, and what that shows and brings into sight.
    #[serde(default)]
    pub step: Option<String>,
    #[serde(default)]
    pub show: Option<String>,
    #[serde(default)]
    pub focus: Option<String>,
    /// It stands before so many steps that take their time.
    #[serde(default)]
    pub at: Option<usize>,
    pub text: String,
    pub marks: Vec<NarrativeMark>,
}

/// One change of a line, across its steps from `start` up to `end`; of one that takes no time, at once.
#[derive(serde::Deserialize)]
pub struct NarrativeChange {
    pub id: String,
    /// The step that says it.
    pub step: String,
    pub what: String,
    pub to: String,
    pub start: usize,
    pub end: usize,
    /// The step it goes back in.
    pub goes: Option<usize>,
}

/// Where a line is being read, or will be when the step that plays is over: so far through step `n`.
#[derive(serde::Deserialize)]
pub struct NarrativePlace {
    pub n: usize,
    pub far: f64,
}

/// One step that takes its time, in the order of the line, and where the text speaks of it first.
#[derive(serde::Deserialize)]
pub struct NarrativeStep {
    pub id: String,
    pub block: String,
    pub words: String,
    pub says: String,
    pub errors: Vec<String>,
}

/// A step without words in this text: it stands in a block, by number, behind so many of its characters.
#[derive(serde::Deserialize)]
pub struct NarrativeQuiet {
    pub step: String,
    pub block: usize,
    pub at: usize,
    /// It turns to this page, and takes no time.
    pub show: Option<String>,
    /// Another text that has words for it.
    pub other: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct NarrativeRead {
    pub ok: Yes,
    pub id: String,
    /// The line it speaks of, if it has one.
    pub line: Option<String>,
    pub name: String,
    pub version: u64,
    pub blocks: Vec<NarrativeBlock>,
    pub steps: Vec<NarrativeStep>,
    pub quiet: Vec<NarrativeQuiet>,
    pub changes: Vec<NarrativeChange>,
    /// The nodes this was made of.
    pub reads: Vec<String>,
    pub at: Option<NarrativePlace>,
}

/// Where a reader has come to: the page to show, what to bring into sight, and how long the step plays.
#[derive(serde::Deserialize)]
pub struct NarrativeCame {
    pub ok: Yes,
    pub page: Option<String>,
    pub focus: Option<String>,
    pub seconds: f64,
    pub at: Option<NarrativePlace>,
    pub errors: Vec<String>,
}

// replies: narrative_go narrative_at
// ts: NarrativeCame | Refusal
pub type NarrativeCameReply = NarrativeCame;

// replies: narrative_read
// ts: NarrativeRead | Refusal
pub type NarrativeReadReply = NarrativeRead;

#[derive(serde::Deserialize)]
pub struct NarrativeEdited {
    pub ok: Yes,
    pub version: u64,
    pub minted: BTreeMap<String,String>,
}

// replies: narrative_edit
// ts: NarrativeEdited | Refusal
pub type NarrativeEditReply = NarrativeEdited;

#[derive(serde::Deserialize)]
pub struct NarrativeMade {
    pub ok: Yes,
    pub id: String,
    pub version: u64,
    /// What it speaks of that is not here, and what was left out.
    pub problems: Vec<String>,
}

#[derive(serde::Deserialize)]
pub struct NarrativeEnded {
    pub ok: Yes,
    pub version: u64,
}

// replies: narrative_end
// ts: NarrativeEnded | Refusal
pub type NarrativeEndReply = NarrativeEnded;

// replies: narrative_create
// ts: NarrativeMade | Refusal
pub type NarrativeCreateReply = NarrativeMade;

#[derive(serde::Deserialize)]
pub struct NarrativeMarkdown {
    pub ok: Yes,
    pub name: String,
    pub markdown: String,
}

// replies: narrative_markdown
// ts: NarrativeMarkdown | Refusal
pub type NarrativeMarkdownReply = NarrativeMarkdown;

#[derive(serde::Deserialize)]
pub struct NarrativeTarget {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub ty: Option<String>,
    pub composition: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct NarrativeTargets {
    pub ok: Yes,
    pub targets: Vec<NarrativeTarget>,
}

// replies: narrative_targets
// ts: NarrativeTargets | Refusal
pub type NarrativeTargetsReply = NarrativeTargets;

#[derive(serde::Deserialize)]
pub struct Scrub {
    pub ok: Yes,
    #[serde(default)]
    pub token: Option<u32>,
}

// replies: inspect_scrub
// ts: Scrub | Refusal
pub type ScrubReply = Scrub;

#[derive(serde::Deserialize)]
pub struct FontFamily {
    pub name: String,
    pub file: String,
    pub category: String,
    pub weights: [u32;2],
}

#[derive(serde::Deserialize)]
pub struct FontWeight {
    pub weight: u32,
    pub name: String,
}

// replies: fonts
#[derive(serde::Deserialize)]
pub struct FontCatalog {
    #[serde(rename = "default")]
    pub initial: String,
    pub families: Vec<FontFamily>,
    pub weights: Vec<FontWeight>,
    pub system: Vec<String>,
    pub loaded: Vec<String>,
}

#[derive(serde::Deserialize)]
pub struct FontPreview {
    pub d: String,
    pub w: f64,
    pub h: f64,
}

// replies: font_previews
pub type Previews = BTreeMap<String,FontPreview>;

// replies: narrative_value
#[derive(serde::Deserialize)]
pub struct NarrativeValue {
    pub text: String,
}

// ts: "static" | "keyed" | "live"
pub type RenderClass = String;
#[derive(serde::Deserialize)]
pub struct RenderPart {
    pub name: String,
    pub class: RenderClass,
    pub movable: bool,
    pub reasons: Vec<String>,
}

#[derive(serde::Deserialize)]
pub struct RenderRun {
    pub class: String,
    pub parts: usize,
}

#[derive(serde::Deserialize)]
pub struct RenderInstance {
    pub name: String,
    pub definition: String,
    pub inputs: BTreeMap<String,String>,
    pub parts: Vec<RenderPart>,
    pub runs: Vec<RenderRun>,
}

#[derive(serde::Deserialize)]
pub struct RasterStats {
    pub on: bool,
    pub scale: Option<f64>,
    pub tile: f64,
    pub stretched: f64,
    pub live: f64,
    pub split: f64,
    pub tiles: f64,
    pub mb: f64,
    pub budget_mb: f64,
    pub baked: f64,
    pub bake_ms: f64,
    pub live_squares: f64,
}

#[derive(serde::Deserialize)]
pub struct RenderInfo {
    pub ok: Yes,
    pub watching: Option<String>,
    pub zoom: Option<f64>,
    pub chunks: usize,
    pub visible: usize,
    pub nodes: usize,
    pub largest: usize,
    pub recent: usize,
    pub commands: Option<usize>,
    pub culled: Option<usize>,
    pub instance: Option<RenderInstance>,
    pub raster: RasterStats,
}

// replies: render_inspector
// ts: RenderInfo | Refusal
pub type RenderReply = RenderInfo;
