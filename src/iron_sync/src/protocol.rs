//! The sync protocol's messages, after Figma's multiplayer design
//! (https://www.figma.com/blog/how-figmas-multiplayer-technology-works/):
//! the server is the authority and defines the order of changes, so a value
//! ends up as the last write it sequenced.
//!
//! Messages are JSON text frames. Field names, tags and variants are the wire
//! format: renaming one is a protocol change for client and server together.

use iron_document::op::Transaction;
use serde::{Deserialize, Serialize};

/// A transaction the client committed locally and has not had acknowledged.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Pending {
    /// The replica's own sequence number, echoed back in the outcome. It
    /// continues across reconnects: the server decides each seq once.
    pub seq: u64,
    pub tx: Transaction,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Push { txs: Vec<Pending> },
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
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
