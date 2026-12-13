//! The sync protocol's messages, after Figma's multiplayer design
//! (https://www.figma.com/blog/how-figmas-multiplayer-technology-works/):
//! the server is the authority and defines the order of changes, so a value
//! ends up as the last write it sequenced.
//!
//! Ephemeral presence (`presence` and `leave`) shares the same WebSocket
//! connection with explicit `"type"` discriminants, but is never logged,
//! persisted or replayed through [`crate::Session`] / [`crate::Room`].
//!
//! Messages are JSON text frames. Field names, tags and variants are the wire
//! format: renaming one is a protocol change for client and server together.

use std::fmt;

use iron_document::id::CLIENT_LIMIT;
use iron_document::op::Transaction;
use serde::{Deserialize, Serialize};

/// Largest client-to-server presence JSON frame accepted, in bytes.
pub const PRESENCE_MAX_BYTES: usize = 8 * 1024;
/// Largest server-to-client peer presence JSON frame accepted, in bytes.
/// Leaves headroom above [`PRESENCE_MAX_BYTES`] for the server's `"client"`
/// field and floating-point formatting.
pub const PRESENCE_PEER_MAX_BYTES: usize = 16 * 1024;
/// Most node ids in a presence selection.
pub const PRESENCE_MAX_SELECTION: usize = 32;
/// Longest node or composition id in presence, in Unicode scalar values.
pub const PRESENCE_MAX_ID: usize = 128;
/// Largest coordinate magnitude in presence, in composition units.
pub const PRESENCE_MAX_COORD: f64 = 1e9;
/// Zoom (CSS px per composition unit) lies within
/// `1.0 / PRESENCE_MAX_ZOOM..=PRESENCE_MAX_ZOOM`.
pub const PRESENCE_MAX_ZOOM: f64 = 1e6;

/// A transaction the client committed locally and has not had acknowledged.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Pending {
    /// The replica's own sequence number, echoed back in the outcome. It
    /// continues across reconnects: the server decides each seq once.
    pub seq: u64,
    pub tx: Transaction,
}

/// A 2D point in composition units.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PresencePoint {
    pub x: f64,
    pub y: f64,
}

/// The visible region: its centre in composition units and its zoom.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PresenceView {
    pub composition: String,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

/// Ephemeral presence state for one peer: selection, viewport and cursor.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PresenceState {
    pub selection: Vec<String>,
    pub view: Option<PresenceView>,
    pub cursor: Option<PresencePoint>,
}

/// Why a presence state or frame was rejected.
#[derive(Clone, Debug, PartialEq)]
pub enum PresenceError {
    /// Serialized frame exceeded the byte limit.
    TooLarge { bytes: usize, max: usize },
    /// JSON syntax or schema error (including unknown or missing fields).
    Malformed(String),
    /// Frame carried a valid sync discriminant other than presence/leave.
    UnexpectedKind,
    /// Client number was 0 or at/above `iron_document::id::CLIENT_LIMIT`.
    InvalidClient(u32),
    /// `selection` held more than [`PRESENCE_MAX_SELECTION`] ids.
    TooManySelected { count: usize, max: usize },
    /// A selection or composition id exceeded [`PRESENCE_MAX_ID`] characters.
    IdTooLong { max: usize },
    /// `view` had non-finite or out-of-range coordinates or zoom.
    ViewOutOfRange,
    /// `cursor` had non-finite or out-of-range coordinates.
    CursorOutOfRange,
}

impl fmt::Display for PresenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PresenceError::TooLarge { bytes, max } => write!(f, "{bytes} bytes, at most {max}"),
            PresenceError::Malformed(msg) => f.write_str(msg),
            PresenceError::UnexpectedKind => f.write_str("not a presence message"),
            PresenceError::InvalidClient(client) => write!(f, "invalid client number {client}"),
            PresenceError::TooManySelected { count, max } => write!(f, "selection holds {count}, at most {max}"),
            PresenceError::IdTooLong { max } => write!(f, "an id is over {max} characters"),
            PresenceError::ViewOutOfRange => f.write_str("view out of range"),
            PresenceError::CursorOutOfRange => f.write_str("cursor out of range"),
        }
    }
}

impl std::error::Error for PresenceError {}

fn valid_point(x: f64, y: f64) -> bool {
    [x, y].iter().all(|c| c.is_finite() && c.abs() <= PRESENCE_MAX_COORD)
}

fn valid_zoom(zoom: f64) -> bool {
    zoom.is_finite() && (1.0 / PRESENCE_MAX_ZOOM..=PRESENCE_MAX_ZOOM).contains(&zoom)
}

fn valid_client(client: u32) -> bool {
    client != 0 && client < CLIENT_LIMIT
}

impl PresencePoint {
    pub fn validate(&self) -> Result<(), PresenceError> {
        if !valid_point(self.x, self.y) {
            return Err(PresenceError::CursorOutOfRange);
        }
        Ok(())
    }
}

impl PresenceView {
    pub fn validate(&self) -> Result<(), PresenceError> {
        if self.composition.chars().count() > PRESENCE_MAX_ID {
            return Err(PresenceError::IdTooLong { max: PRESENCE_MAX_ID });
        }
        if !(valid_point(self.x, self.y) && valid_zoom(self.zoom)) {
            return Err(PresenceError::ViewOutOfRange);
        }
        Ok(())
    }
}

impl PresenceState {
    pub fn validate(&self) -> Result<(), PresenceError> {
        if self.selection.len() > PRESENCE_MAX_SELECTION {
            return Err(PresenceError::TooManySelected { count: self.selection.len(), max: PRESENCE_MAX_SELECTION });
        }
        if self.selection.iter().any(|id| id.chars().count() > PRESENCE_MAX_ID) {
            return Err(PresenceError::IdTooLong { max: PRESENCE_MAX_ID });
        }
        if let Some(view) = &self.view {
            view.validate()?;
        }
        if let Some(cursor) = &self.cursor {
            cursor.validate()?;
        }
        Ok(())
    }
}

/// Explicit wire `"type"` discriminant of a [`ClientMsg`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientMsgKind {
    Push,
    Presence,
}

/// Explicit wire `"type"` discriminant of a [`ServerMsg`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerMsgKind {
    Hello,
    Outcomes,
    Changes,
    Presence,
    Leave,
}

#[derive(Deserialize)]
struct Tag<K> {
    #[serde(rename = "type")]
    kind: K,
}

impl ClientMsgKind {
    /// Parse the explicit `"type"` discriminant of a client-to-server text frame.
    pub fn parse(frame: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<Tag<Self>>(frame).map(|t| t.kind)
    }
}

impl ServerMsgKind {
    /// Parse the explicit `"type"` discriminant of a server-to-client text frame.
    pub fn parse(frame: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<Tag<Self>>(frame).map(|t| t.kind)
    }

    /// Whether this discriminant is an ephemeral presence frame (`presence` or `leave`).
    pub fn is_presence(self) -> bool {
        matches!(self, Self::Presence | Self::Leave)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Push { txs: Vec<Pending> },
    Presence(PresenceState),
}


/// A client-to-server text frame classified by its explicit `"type"` discriminant.
#[derive(Clone, Debug, PartialEq)]
pub enum ClientFrame<'a> {
    /// A reliable push of pending transactions.
    Push { txs: Vec<Pending> },
    /// Raw `"presence"` text frame, deferred so the server can enforce byte
    /// and rate limits before parsing and validating with [`decode_client_presence`].
    Presence(&'a str),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ServerMsg {
    /// First message on a connection. `schema` is iron_document's file
    /// format version (`serial::SCHEMA`); a client built against another one
    /// is refused before this. The client loads the snapshot and log, then
    /// applies `changes` after `head`. `client` is the number this connection
    /// mints ids as (`Store::set_client`); every create of a new id it pushes
    /// must be that client's. A reconnecting replica gets a new `client`;
    /// the server fences its earlier sockets and still accepts creates
    /// minted under its earlier numbers.
    ///
    /// `through` is the replica's highest seq up to which the server decided
    /// every push (acked ones are in the load), and `rejected` its
    /// rejections after the `after` the replica connected with, in seq
    /// order: (seq, errors).
    Hello { client: u32, head: u64, schema: u64, through: u64, rejected: Vec<(u64, Vec<String>)> },
    /// One outcome per pushed transaction, in push order.
    Outcomes { outcomes: Vec<Outcome> },
    /// Transactions another client's push sequenced, in server order.
    Changes { client: u32, txs: Vec<Transaction> },
    /// Ephemeral presence update broadcast by the server for `client`.
    Presence {
        client: u32,
        #[serde(flatten)]
        state: PresenceState,
    },
    /// Ephemeral departure notice broadcast when `client` disconnects or is superseded.
    Leave { client: u32 },
}


/// A validated peer presence event received from the server (`presence` or `leave`).
#[derive(Clone, Debug, PartialEq)]
pub enum PeerPresence {
    /// A peer updated its selection, viewport or cursor.
    Update { client: u32, state: PresenceState },
    /// A peer left the room (disconnected or superseded by a newer socket).
    Leave { client: u32 },
}

impl PeerPresence {
    pub fn client(&self) -> u32 {
        match self {
            PeerPresence::Update { client, .. } | PeerPresence::Leave { client } => *client,
        }
    }

    /// Extract and validate a peer presence event from a [`ServerMsg`].
    /// Returns `Ok(None)` for reliable sync messages (`Hello`, `Outcomes`, `Changes`).
    pub fn from_server_msg(msg: ServerMsg) -> Result<Option<Self>, PresenceError> {
        match msg {
            ServerMsg::Presence { client, state } => {
                if !valid_client(client) {
                    return Err(PresenceError::InvalidClient(client));
                }
                state.validate()?;
                Ok(Some(PeerPresence::Update { client, state }))
            }
            ServerMsg::Leave { client } => {
                if !valid_client(client) {
                    return Err(PresenceError::InvalidClient(client));
                }
                Ok(Some(PeerPresence::Leave { client }))
            }
            ServerMsg::Hello { .. } | ServerMsg::Outcomes { .. } | ServerMsg::Changes { .. } => Ok(None),
        }
    }
}

impl From<PeerPresence> for ServerMsg {
    fn from(peer: PeerPresence) -> Self {
        match peer {
            PeerPresence::Update { client, state } => ServerMsg::Presence { client, state },
            PeerPresence::Leave { client } => ServerMsg::Leave { client },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Outcome {
    /// Applied and logged at `version`.
    Ack { seq: u64, version: u64 },
    /// Refused (an op no longer applies: its node was deleted, an id was
    /// taken, a reparent would make a cycle; or it mints an id under
    /// another client's number). The client rolls it back.
    Reject { seq: u64, errors: Vec<String> },
}

/// Parse a client-to-server text frame by its explicit `"type"` discriminant,
/// with no fallback between message kinds.
pub fn parse_client_frame(frame: &str) -> Result<ClientFrame<'_>, serde_json::Error> {
    #[derive(Deserialize)]
    struct PushBody {
        txs: Vec<Pending>,
    }
    match ClientMsgKind::parse(frame)? {
        ClientMsgKind::Push => {
            let PushBody { txs } = serde_json::from_str(frame)?;
            Ok(ClientFrame::Push { txs })
        }
        ClientMsgKind::Presence => Ok(ClientFrame::Presence(frame)),
    }
}

/// Decode and validate a client-to-server `"presence"` text frame.
/// Enforces [`PRESENCE_MAX_BYTES`], explicit `"type": "presence"`, strict
/// schema (`deny_unknown_fields`), and [`PresenceState::validate`].
pub fn decode_client_presence(frame: &str) -> Result<PresenceState, PresenceError> {
    if frame.len() > PRESENCE_MAX_BYTES {
        return Err(PresenceError::TooLarge { bytes: frame.len(), max: PRESENCE_MAX_BYTES });
    }
    let kind = ClientMsgKind::parse(frame).map_err(|e| PresenceError::Malformed(e.to_string()))?;
    if kind != ClientMsgKind::Presence {
        return Err(PresenceError::UnexpectedKind);
    }
    let ClientMsg::Presence(state) = serde_json::from_str(frame).map_err(|e| PresenceError::Malformed(e.to_string()))? else {
        return Err(PresenceError::UnexpectedKind);
    };
    state.validate()?;
    Ok(state)
}

/// Validate local presence state and encode it as a client-to-server
/// `"presence"` JSON text frame, enforcing all limits including [`PRESENCE_MAX_BYTES`].
pub fn encode_local_presence(state: &PresenceState) -> Result<String, PresenceError> {
    state.validate()?;
    let text = serde_json::to_string(&ClientMsg::Presence(state.clone())).expect("validated presence serializes");
    if text.len() > PRESENCE_MAX_BYTES {
        return Err(PresenceError::TooLarge { bytes: text.len(), max: PRESENCE_MAX_BYTES });
    }
    Ok(text)
}

/// Decode and validate a server-to-client peer presence text frame
/// (`"presence"` or `"leave"`). Enforces [`PRESENCE_PEER_MAX_BYTES`], explicit
/// discriminant, strict schema (`deny_unknown_fields`), valid client number
/// (`1..CLIENT_LIMIT`), and [`PresenceState::validate`].
pub fn decode_peer_presence(frame: &str) -> Result<PeerPresence, PresenceError> {
    if frame.len() > PRESENCE_PEER_MAX_BYTES {
        return Err(PresenceError::TooLarge { bytes: frame.len(), max: PRESENCE_PEER_MAX_BYTES });
    }
    let kind = ServerMsgKind::parse(frame).map_err(|e| PresenceError::Malformed(e.to_string()))?;
    if !kind.is_presence() {
        return Err(PresenceError::UnexpectedKind);
    }
    let msg = serde_json::from_str(frame).map_err(|e| PresenceError::Malformed(e.to_string()))?;
    PeerPresence::from_server_msg(msg)?.ok_or(PresenceError::UnexpectedKind)
}

/// Decode and validate a server-to-client peer presence text frame, returning
/// `Ok(None)` when the message is for `local_client`.
pub fn decode_peer_presence_for(frame: &str, local_client: u32) -> Result<Option<PeerPresence>, PresenceError> {
    let peer = decode_peer_presence(frame)?;
    Ok((peer.client() != local_client).then_some(peer))
}
