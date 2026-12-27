//! Shared UI input/control protocol. Hosts own acquisition, surfaces and scheduling;
//! all ordinary engine messages are decoded and dispatched here.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Live {
    pub all: bool,
    pub expressions: bool,
    pub nodes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "ty", rename_all = "camelCase")]
pub enum Request {
    SetUiInterest {
        all: bool,
        compositions: bool,
        expressions: Vec<String>,
        nodes: Vec<String>,
        /// What the panel in use, and an agent's waits, follow while something
        /// moves. Every other panel holds still until it stops.
        live: Live,
    },
    Resize {
        dpr: f32,
    },
    SetPanelViewport {
        id: String,
        kind: String,
        composition: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    DespawnPanel {
        id: String,
    },
    Mousemove {
        x: f32,
        y: f32,
    },
    LeftBtDown {
        x: Option<f32>,
        y: Option<f32>,
    },
    LeftBtUp,
    MiddleBt {
        down: bool,
    },
    Modifiers {
        m: u8,
    },
    ToolKey {
        key: String,
        m: u8,
    },
    /// Pasted text; at canvas px `x`, `y` (Paste here) or placed as a
    /// paste is (where it was, or centred in the view).
    Paste {
        text: String,
        x: Option<f32>,
        y: Option<f32>,
    },
    /// A command by id (iron_document `commands.rs`): a menu item, a
    /// button, `__iron`. Runs in key order with the keys.
    Command {
        id: String,
    },
    /// A right-click at the pointer: select what it is on, then answer with
    /// the view's menu (a `menu` event).
    Menu,
    TextInput {
        text: String,
        anchor: u32,
        focus: u32,
        seq: u32,
    },
    TextMotion {
        motion: String,
        extend: bool,
    },
    TextToggle {
        what: String,
    },
    Theme {
        dark: bool,
    },
    MouseWheel {
        dx: f32,
        dy: f32,
        mode: u32,
    },
    AutoAnimation {
        #[serde(rename = "autoAnimation")]
        auto_animation: u32,
    },
    Keydown {
        key: String,
    },
    Keyup {
        key: String,
    },
    StartRunning,
    StopRunning,
    ReleaseApp,
    DocumentSave {
        #[serde(rename = "requestId")]
        request_id: i64,
    },
    DocumentLoad {
        #[serde(rename = "requestId")]
        request_id: i64,
        text: String,
    },
    DocumentView {
        #[serde(rename = "requestId")]
        request_id: i64,
        query: Value,
    },
    DocumentCall {
        #[serde(rename = "requestId")]
        request_id: i64,
        r#fn: String,
        args: Vec<Value>,
    },
    SolveBench {
        #[serde(rename = "requestId")]
        request_id: i64,
        iterations: u32,
        repeats: u32,
    },
    ProbeStats,
    ProbeReset,
    /// Dev: destroy the GPU device, as a browser's GPU process dropping it
    /// would, to exercise the renderer's recovery (`render_loss`).
    LoseDevice,
}
