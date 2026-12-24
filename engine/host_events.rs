//! Outbound wire records shared with the UI protocol generator.
#![allow(dead_code)]
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "ty", rename_all = "camelCase")]
pub enum EngineEvent {
    Hover { list: Vec<String> },
    Selection { list: Vec<String> },
    DocumentChanged { version: u32 },
    /// A waiting scope installation or deferred exchange can continue.
    ScopeReady,
    ImageNeeded { hash: String },
    Presence { frame: String },
    Peers { clients: Vec<u32>, following: Option<u32> },
    /// What is moving values that no commit has kept, if anything: `drag` or
    /// `play` (a playhead, a glide or a simulation). Panels not in use hold
    /// still until it is null again.
    Motion { motion: Option<String> },
    /// UI read invalidation, coalesced at the end of a frame. While `moving`
    /// it is for the live reads alone; the rest hears of everything held at
    /// the next commit, or when the motion ends.
    #[serde(rename_all = "camelCase")]
    StateChanged { version: u32, session_version: u64, resolved_version: u64, expressions: Vec<String>, nodes: Vec<String>, authored: bool, structure: bool, compositions: bool, narratives: bool, entities: bool, reset: bool, moving: bool, can_undo: bool, can_redo: bool },
    Cursor { cursor: String },
    Tool { tool: String },
    ConvertQuestion { question: serde_json::Value },
    Clipboard { text: String },
    /// Font files the engine wants, most needed first (plans/specs/text.md §4).
    Fonts { fonts: Vec<FontRequest> },
    /// Questions for Models (iron_document `query.rs`): the host carries
    /// each out and answers with the `query_result` command. `reset`: the
    /// document was replaced; the host drops everything still in flight
    /// before taking `requests` (sent at the replacement, ahead of the new
    /// store's requests and of `StateChanged.reset`).
    Queries { requests: Vec<QueryRequest>, reset: bool },
    /// What live models are told (iron_document `Told`) and which are no longer
    /// shown. Their answers come as bytes (`Host::live`).
    Live { asks: Vec<serde_json::Value>, rest: Vec<String> },
    /// Text editing on the canvas (`text`): the draft and
    /// its selection (UTF-16 offsets) for the host's hidden textarea, and
    /// the caret's top-left and height in window px, where the textarea
    /// goes so an IME's candidates appear by the text.
    TextEdit { active: bool, node: String, text: String, anchor: u32, focus: u32, caret: [f32; 3], seq: u32 },
    /// A link dropped from a main's port onto one of its parts
    /// (component-authoring.md §3): the host asks which property, and how
    /// the port's range maps onto it. `x`, `y` are CSS px in the window.
    LinkDrop { spec: String, node: String, x: f32, y: f32 },
    /// What a view offers, resolved from its focus context
    /// (plans/specs/contexts.md §2.7): its palette (`select rect|ellipse
    /// pen`, `|` sharing a slot), keymap (`v:select r:rect`) and command
    /// keymap (`mod+alt+g:create-control ]:front`, every chord it binds).
    Focus { panel: String, palette: String, keys: String, commands: String },
    /// A right-click's menu (`menu.canvas` of the view it was over, after
    /// the click selected what it was on): its items in order, `None` for a
    /// divider. Empty when there is no menu there.
    Menu { panel: String, items: Vec<Option<MenuItem>> },
    /// Session-only control placement and visibility shared with the inspector.
    ControlState { placing: String, visible: bool },
    /// A command could not run, and why (a menu or a button asked for it).
    CommandFailed { id: String, reason: String },
    /// The renderer stopped: the GPU device was lost or wgpu reported an
    /// error (`render_loss`). `kind` is wgpu's error type (`DeviceLost`,
    /// `Validation`, `OutOfMemory`, `Internal`). The main world still runs.
    RenderLost { kind: String, error: String },
    /// A double-click on a node whose context says entering opens it
    /// (`affords.enter="open"`): the shell opens what it stands for. `node`
    /// is the clicked node, `name` its name (what kind of piece it is, as a
    /// timeline names its pieces: `band <key> …`), `stands_for` what it
    /// projects, if anything.
    Open { panel: String, node: String, name: String, stands_for: Option<String> },
    /// The document's problems moved (`problems`): how many
    /// causes stand, and the compositions holding one, for a mark on their
    /// tabs. The list itself is read on request (`problems`).
    Problems { causes: u32, compositions: Vec<String> },
}

/// A right-click menu's item: a command as the view offers it now.
#[derive(Debug, Clone, Serialize)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub icon: String,
    /// Its chord in the view's keymap (`mod+alt+g`), or empty.
    pub chord: String,
    pub enabled: bool,
    /// Why it is disabled, or empty.
    pub reason: String,
    /// `none`, `write` or `read`: what it does with the clipboard.
    pub clip: String,
    /// `engine` or `shell`.
    pub runs: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FontRequest {
    pub family: String,
    /// Relative to the host's font root.
    pub file: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueryRequest {
    pub node: String,
    /// Names the request among the node's: the answer repeats it.
    pub seq: u64,
    /// Which Model: to the web host, a URL to POST `input` to.
    pub model: String,
    /// A code model's program (`code:js`); empty for a URL.
    pub source: String,
    pub input: serde_json::Value,
    /// Input fields that are another code model's data in the same batch
    /// (`BL-4`): `{field, node, path}`.
    pub links: Vec<serde_json::Value>,
    /// A call to one of the model's actions (`BL-5`): `{name, args, preview}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<serde_json::Value>,
}
