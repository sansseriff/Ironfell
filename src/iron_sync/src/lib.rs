//! Multiplayer sync for Iron scopes: the wire messages a client and the sync
//! server exchange over a WebSocket (`protocol`), and the client's tracking of
//! one connection's sequence (`session`). Applying transactions to a document
//! is the caller's, through `iron_document`.

pub mod protocol;
pub mod session;

pub use protocol::{ClientMsg, Outcome, Pending, ServerMsg};
pub use session::{Event, Session, SyncError};
