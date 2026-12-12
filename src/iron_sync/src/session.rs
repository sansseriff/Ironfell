//! One connection's sequence as the client sees it: the hello, the version
//! its document has reached, and its own pushes from sent to settled.
//!
//! What the server guarantees, and so what this checks:
//!
//! - Every applied transaction bumps the scope's version by one, so the
//!   versions a client hears of (others' changes, plus acks of its own) are
//!   contiguous after the version it loaded.
//! - A connection subscribes to changes before it reads `head` for the hello,
//!   so changes at or before `head` may still arrive; they are duplicates of
//!   what the load already holds, and are skipped.
//! - The server does not echo a client's own changes; their acks stand in.
//! - Outcomes come in push order, one per pushed transaction.
//! - An ack may arrive before changes the server sequenced ahead of it (they
//!   were still queued for the connection when the push returned). An acked
//!   transaction therefore stays pending until every earlier version has
//!   arrived: until then a change sequenced before it may still come, and
//!   it must not overwrite what the client's own, later write set.
//! - Changes never run ahead of the client's own acks: the connection sends a
//!   push's outcomes before relaying anything sequenced after it. So a
//!   change whose version skips one the client has not heard of is a gap
//!   the stream will never fill (the connection fell behind), and the client
//!   reloads.

use std::collections::{BTreeMap, VecDeque};

use iron_document::op::Transaction;
use iron_document::serial::SCHEMA;

use crate::protocol::{ClientMsg, Outcome, Pending, ServerMsg};

/// What the client does in response to a server message.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Mint ids as `client` (`Store::set_client`), load the scope, then call
    /// [`Session::loaded`] with the version the load reached.
    Hello { client: u32, head: u64 },
    /// Another client's transactions to replay, in server order, each one
    /// version after the last. Skip values a still-pending transaction of the
    /// client's own writes: the server sequenced it after these, so it wins.
    Remote { client: u32, txs: Vec<Transaction> },
    /// The client's own transactions, in push order, that the server applied
    /// and whose versions the client has now reached. They are no longer
    /// pending: later remote changes overwrite what they set as usual.
    Settled { seqs: Vec<u64> },
    /// An own transaction the server refused: roll it back.
    Rejected { seq: u64, errors: Vec<String> },
}

/// Why a connection can't continue. Every case ends the session: drop the
/// connection; for [`SyncError::Gap`] and [`SyncError::Protocol`], reload the
/// scope on a fresh connection. Never automatically resend uncertain pushes:
/// the server may already have applied them before disconnecting.
#[derive(Clone, Debug, PartialEq)]
pub enum SyncError {
    /// The server speaks another document schema: the app must update.
    Schema { server: u64, client: u64 },
    /// The document is at `after`, and the next version the stream offers is
    /// `got`: the versions between will never arrive on this connection.
    Gap { after: u64, got: u64 },
    /// A message the protocol doesn't allow at this point.
    Protocol(String),
}

/// The client's state for one connection. A reconnect starts a new one.
#[derive(Debug, Default)]
pub struct Session {
    /// The hello's client number and head.
    hello: Option<(u32, u64)>,
    /// The version the client loaded, then the version its document has
    /// reached (remote changes applied and own acks settled). `None` until
    /// [`Session::loaded`].
    base: Option<u64>,
    applied: u64,
    /// Changes that arrived between the hello and the load.
    early: Vec<(u32, Vec<Transaction>)>,
    /// The last sequence number handed out.
    seq: u64,
    /// Pushed and not yet answered, in push order.
    in_flight: VecDeque<u64>,
    /// Acked past `applied`, by version: seq.
    acked: BTreeMap<u64, u64>,
    last_ack: u64,
    failed: bool,
}

fn protocol<T>(msg: impl Into<String>) -> Result<T, SyncError> {
    Err(SyncError::Protocol(msg.into()))
}

impl Session {
    pub fn new() -> Session {
        Session::default()
    }

    /// The number this connection mints ids as, once the hello arrived.
    pub fn client(&self) -> Option<u32> {
        self.hello.map(|(client, _)| client)
    }

    /// The version the client's document has reached, once loaded.
    pub fn applied(&self) -> Option<u64> {
        self.base.map(|_| self.applied)
    }

    /// Own transactions not yet settled or rejected, in push order: those
    /// pushed and unanswered, and those acked ahead of the client's version.
    pub fn pending(&self) -> Vec<u64> {
        self.acked.values().chain(&self.in_flight).copied().collect()
    }

    /// Track a message from the server and say what the client should do.
    pub fn receive(&mut self, msg: ServerMsg) -> Result<Vec<Event>, SyncError> {
        self.guard(|s| {
            let mut out = Vec::new();
            match msg {
                ServerMsg::Hello { client, head, schema } => s.hello(client, head, schema, &mut out)?,
                ServerMsg::Changes { client, txs } => {
                    if s.hello.is_none() {
                        return protocol("changes before the hello");
                    }
                    if s.client() == Some(client) {
                        return protocol("the server echoed this client's own changes");
                    }
                    match s.base {
                        None => s.early.push((client, txs)),
                        Some(_) => s.remote(client, txs, &mut out)?,
                    }
                }
                ServerMsg::Outcomes { outcomes } => {
                    for outcome in outcomes {
                        s.outcome(outcome, &mut out)?;
                    }
                }
            }
            Ok(out)
        })
    }

    /// The client loaded the scope up to `version` (the snapshot's version,
    /// or the last log transaction's). Releases changes that arrived during
    /// the load. A load from before the hello's head leaves a gap.
    pub fn loaded(&mut self, version: u64) -> Result<Vec<Event>, SyncError> {
        self.guard(|s| {
            let Some((_, head)) = s.hello else { return protocol("loaded before the hello") };
            if s.base.is_some() {
                return protocol("loaded twice");
            }
            if version < head {
                return Err(SyncError::Gap { after: version, got: head.saturating_add(1) });
            }
            s.base = Some(version);
            s.applied = version;
            let mut out = Vec::new();
            for (client, txs) in std::mem::take(&mut s.early) {
                s.remote(client, txs, &mut out)?;
            }
            Ok(out)
        })
    }

    /// Number transactions the client committed locally and wrap them for
    /// sending. Their sequence numbers are pending until settled or rejected.
    pub fn push(&mut self, txs: Vec<Transaction>) -> Result<ClientMsg, SyncError> {
        self.guard(|s| {
            if s.base.is_none() {
                return protocol("push before the scope loaded");
            }
            let txs = txs
                .into_iter()
                .map(|tx| {
                    s.seq += 1;
                    s.in_flight.push_back(s.seq);
                    Pending { seq: s.seq, tx }
                })
                .collect();
            Ok(ClientMsg::Push { txs })
        })
    }

    /// Run `f`, and fail every later call once it fails.
    fn guard<T>(&mut self, f: impl FnOnce(&mut Session) -> Result<T, SyncError>) -> Result<T, SyncError> {
        if self.failed {
            return protocol("the session already failed");
        }
        let result = f(self);
        self.failed = result.is_err();
        result
    }

    fn hello(&mut self, client: u32, head: u64, schema: u64, out: &mut Vec<Event>) -> Result<(), SyncError> {
        if self.hello.is_some() {
            return protocol("a second hello");
        }
        if schema != SCHEMA {
            return Err(SyncError::Schema { server: schema, client: SCHEMA });
        }
        if client == 0 || client >= iron_document::id::CLIENT_LIMIT {
            return protocol("invalid assigned client number");
        }
        self.hello = Some((client, head));
        out.push(Event::Hello { client, head });
        Ok(())
    }

    fn remote(&mut self, client: u32, txs: Vec<Transaction>, out: &mut Vec<Event>) -> Result<(), SyncError> {
        let base = self.base.expect("remote changes wait for the load");
        let mut fresh = Vec::new();
        for tx in txs {
            let version = tx.version.0;
            if version <= self.applied {
                if version > base {
                    return protocol(format!("version {version} arrived twice"));
                }
                continue; // already in the load
            }
            if version != self.applied + 1 {
                return Err(SyncError::Gap { after: self.applied, got: version });
            }
            self.applied = version;
            fresh.push(tx);
            if self.applied.checked_add(1).is_some_and(|next| self.acked.contains_key(&next)) {
                out.push(Event::Remote { client, txs: std::mem::take(&mut fresh) });
                self.settle(out);
            }
        }
        if !fresh.is_empty() {
            out.push(Event::Remote { client, txs: fresh });
        }
        Ok(())
    }

    fn outcome(&mut self, outcome: Outcome, out: &mut Vec<Event>) -> Result<(), SyncError> {
        let (Outcome::Ack { seq, .. } | Outcome::Reject { seq, .. }) = outcome;
        match self.in_flight.pop_front() {
            Some(expected) if expected == seq => {}
            expected => return protocol(format!("an outcome for seq {seq}, expected {expected:?}")),
        }
        match outcome {
            Outcome::Ack { seq, version } => {
                if version <= self.applied || version <= self.last_ack {
                    return protocol(format!("seq {seq} acked at version {version}, already reached"));
                }
                self.last_ack = version;
                self.acked.insert(version, seq);
                self.settle(out);
            }
            Outcome::Reject { seq, errors } => out.push(Event::Rejected { seq, errors }),
        }
        Ok(())
    }

    /// Advance through own acks that are next in line, into one `Settled`.
    fn settle(&mut self, out: &mut Vec<Event>) {
        let mut seqs = Vec::new();
        while let Some(seq) = self.applied.checked_add(1).and_then(|next| self.acked.remove(&next)) {
            self.applied += 1;
            seqs.push(seq);
        }
        if seqs.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(Event::Settled { seqs: last }) => last.extend(seqs),
            _ => out.push(Event::Settled { seqs }),
        }
    }
}
