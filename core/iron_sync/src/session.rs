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
//! - Seqs belong to the replica, not the connection: they continue across
//!   reconnects ([`Session::resume`]), and the server decides each one once,
//!   in seq order. The hello says how far it got.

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

/// The client's state for one connection. A reconnect starts a new one and
/// resumes the replica's seqs.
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
    /// The hello's `through` and `rejected`, until [`Session::resume`].
    decided: Option<(u64, Vec<(u64, Vec<String>)>)>,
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

    /// The highest seq up to which every push was decided (acked, even
    /// ahead of earlier changes, or rejected). Outcomes come in push order,
    /// so the rest are exactly those in flight.
    pub fn after(&self) -> u64 {
        self.in_flight.front().map_or(self.seq, |seq| seq - 1)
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
                ServerMsg::Hello { client, head, schema, through, rejected } => {
                    s.hello(client, head, schema, &mut out)?;
                    let mut last = 0;
                    for &(seq, _) in &rejected {
                        if seq <= last || seq > through {
                            return protocol(format!("hello rejects seq {seq} after {last}, through {through}"));
                        }
                        last = seq;
                    }
                    s.decided = Some((through, rejected));
                }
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
                ServerMsg::Presence { .. } | ServerMsg::Leave { .. } => {}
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

    /// Pick up the replica's seqs once loaded, before any push: every seq
    /// through `after` was decided, and `outbox` holds the later ones as
    /// pushed, consecutive. Of those, the ones the hello says the server
    /// acked are in the load; returns the ones it rejected, to report, and
    /// the rest, in flight again under their seqs, to reapply and resend.
    #[allow(clippy::type_complexity)]
    pub fn resume(&mut self, after: u64, outbox: Vec<Pending>) -> Result<(Vec<Pending>, Vec<(u64, Vec<String>)>), SyncError> {
        self.guard(|s| {
            if s.base.is_none() {
                return protocol("resumed before the scope loaded");
            }
            let Some((through, rejected)) = s.decided.take() else { return protocol("resumed twice") };
            let mut last = after;
            for p in &outbox {
                if last.checked_add(1) != Some(p.seq) {
                    return protocol(format!("outbox seq {} follows {last}", p.seq));
                }
                last = p.seq;
            }
            if through < after || through > last {
                return protocol(format!("the server decided through seq {through}, the replica holds {after} to {last}"));
            }
            if rejected.first().is_some_and(|(seq, _)| *seq <= after) {
                return protocol("a rejection the replica already decided");
            }
            s.seq = last;
            let open: Vec<Pending> = outbox.into_iter().filter(|p| p.seq > through).collect();
            s.in_flight = open.iter().map(|p| p.seq).collect();
            Ok((open, rejected))
        })
    }

    /// Number transactions the client committed locally and wrap them for
    /// sending. Their sequence numbers are pending until settled or rejected.
    pub fn push(&mut self, txs: Vec<Transaction>) -> Result<ClientMsg, SyncError> {
        self.guard(|s| {
            if s.base.is_none() || s.decided.is_some() {
                return protocol("push before the replica resumed");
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
