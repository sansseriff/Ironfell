//! Multiplayer sync for Iron scopes: the wire messages a client and the sync
//! server exchange over a WebSocket (`protocol`), and the client's tracking of
//! one connection's sequence (`session`). `Session::open_scope` builds the
//! initial document; a `Room` reconciles live events and the client's own
//! pending writes with the editor's store, and resumes a replica's durable
//! outbox on reconnect.

mod load;
pub mod protocol;
pub mod room;
pub mod session;

pub use protocol::{
    ClientFrame, ClientMsg, ClientMsgKind, Outcome, PeerPresence, Pending, PresenceError,
    PresencePoint, PresenceState, PresenceView, ServerMsg, ServerMsgKind, decode_client_presence,
    decode_peer_presence, decode_peer_presence_for, encode_local_presence, parse_client_frame,
};
pub use room::{Receipt, Room, RoomError};
pub use session::{Event, Session, SyncError};
