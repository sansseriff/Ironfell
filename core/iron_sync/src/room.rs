//! A live replica of one room: the connection's [`Session`] plus the client's
//! own writes the server has not settled, reconciled against the editor's
//! [`Store`] (scopes.md §10.6 steps 3 and 4). The Room never owns the store; every
//! call borrows it, and the store must hold this room's scope and client.
//!
//! The store always holds the server's state at [`Room::version`] with the
//! pending local writes on top, in push order, as the server will sequence
//! them. Local writes are collected from the store's log, never re-derived.
//!
//! - Remote changes rewind the pending writes (through their recorded
//!   inverses), apply on the server's state, and reapply the pending writes:
//!   the server sequenced every one of them after those changes. Rewinds
//!   and reapplies leave local undo alone (`Store::replay_silent`); remote
//!   writes stay out of it (`Store::replay_remote`), and a reapplied write's
//!   undo entry is refreshed to undo onto what the remote writes left.
//! - A settled write becomes part of the server's state. Uncontested acks
//!   leave the store untouched.
//! - A rejected write is rewound with every later one, dropped, and the later
//!   ones are reapplied. A pending write that no longer applies locally is
//!   kept, unapplied, until its outcome: the server should reject it too.
//!
//! Anything else fails closed ([`RoomError::Diverged`]): the store's content
//! can no longer be trusted. Drop the connection and the store.
//!
//! Reconnecting is durable (§10.6 step 5). Whenever [`Room::after`] or
//! [`Room::outbox`] change (after a flush or receive that pushed or decided
//! something), store both together before sending the push. A reconnect,
//! after a disconnect, a failure or a restart, passes them to
//! [`Room::open`] on a fresh connection: the hello says which of the outbox
//! the server decided, so writes whose outcome was lost are neither lost
//! nor applied twice. While disconnected, keep flushing: local writes join
//! the outbox, and the push frames are not sent.

use std::collections::VecDeque;

use iron_document::id::Version;
use iron_document::{ScopeId, Store, Transaction};

use crate::protocol::{ClientMsg, Pending};
use crate::session::{Event, Session, SyncError};

#[derive(Clone, Debug, PartialEq)]
pub enum RoomError {
    /// Discard this session and resume from the pre-batch journal. None
    /// means the host already has the complete journal at this cursor.
    Reload { after: u64, outbox: Option<String>, cause: Box<RoomError> },
    /// The store is mid-gesture. Nothing was consumed: call again after it
    /// ends with the same frame.
    Busy,
    /// From the session: drop the connection and reload (see [`SyncError`]).
    Sync(SyncError),
    /// The store no longer matches the server's order. Reload; `unsettled`
    /// are the client's own writes the server has not settled, in push order.
    Diverged { reason: String, unsettled: Vec<Transaction> },
}

impl From<SyncError> for RoomError {
    fn from(error: SyncError) -> Self {
        RoomError::Sync(error)
    }
}

/// What a receive did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Receipt {
    /// Local writes collected before the inbound frame (on open, the
    /// writes to resend): send this push frame once after and outbox are
    /// stored.
    pub push: Option<String>,
    /// Own writes the server refused, rolled back here (on open, left out
    /// of the load): (seq, errors).
    pub rejected: Vec<(u64, Vec<String>)>,
    /// Whether reconciling wrote to the store (not counting the collected
    /// local writes, which were already there).
    pub changed: bool,
}

#[derive(Debug)]
struct Local {
    seq: u64,
    /// As pushed: what the server applies, and what is reapplied here.
    sent: Transaction,
    /// The store's record of its latest application here, whose inverse
    /// rewinds it; `None` once it no longer applies locally.
    applied: Option<Transaction>,
}

#[derive(Debug)]
pub struct Room {
    session: Session,
    scope: ScopeId,
    /// The store's version once everything before it was collected or
    /// written by reconciling: later log entries are unsent local writes.
    seen: Version,
    /// Unsettled own writes, in push order.
    pending: VecDeque<Local>,
    /// How many of `pending` are applied in the store (outside a receive,
    /// all of them). Those past it are rewound.
    live: usize,
    failed: bool,
}

impl Room {
    /// Open the scope on a connection past its hello ([`Session::open_scope`]),
    /// resuming the replica from its stored [`Room::after`] and
    /// [`Room::outbox`] (a new replica: `0` and `"[]"`). Writes the server
    /// has not decided are reapplied on the load, in seq order, and resent
    /// in the receipt's push; those it rejected are in `rejected`. One that
    /// no longer applies here is resent anyway, for the server to reject.
    /// Install the returned store; pass it to every later call.
    pub fn open(session: Session, scope: ScopeId, body: &str, after: u64, outbox: &str) -> Result<(Room, Store, Receipt), RoomError> {
        let outbox: Vec<Pending> = serde_json::from_str(outbox).map_err(|_| SyncError::Protocol("invalid outbox".into()))?;
        let (mut session, mut store) = session.open_scope(scope, body)?;
        let (open, rejected) = session.resume(after, outbox)?;
        let pending = open.into_iter().map(|p| Local { seq: p.seq, sent: p.tx, applied: None }).collect();
        let mut room = Room { session, scope, seen: store.authored().version(), pending, live: 0, failed: false };
        let changed = room.forward(&mut store, room.pending.len())?;
        room.seen = store.authored().version();
        let push = (!room.pending.is_empty()).then(|| serde_json::to_string(&ClientMsg::Push { txs: room.undecided() }).expect("a push serializes"));
        Ok((room, store, Receipt { push, rejected, changed }))
    }

    /// The highest seq up to which the server decided every own write (its
    /// ack arrived, even ahead of earlier changes, or its rejection). Store
    /// with [`Room::outbox`].
    pub fn after(&self) -> u64 {
        self.session.after()
    }

    /// Every own write pushed after [`Room::after`], as opaque JSON: what a
    /// reconnect passes to [`Room::open`]. Writes not yet flushed are not
    /// in it.
    pub fn outbox(&self) -> String {
        serde_json::to_string(&self.undecided()).expect("pending writes serialize")
    }

    fn undecided(&self) -> Vec<Pending> {
        let after = self.after();
        self.pending.iter().filter(|l| l.seq > after).map(|l| Pending { seq: l.seq, tx: l.sent.clone() }).collect()
    }

    /// The number this connection mints ids as.
    pub fn client(&self) -> u32 {
        self.session.client().expect("a room opens after the hello")
    }

    /// The server version the store's base has reached.
    pub fn version(&self) -> u64 {
        self.session.applied().expect("a room opens loaded")
    }

    /// Own writes not yet settled or rejected, by seq, in push order.
    pub fn pending_len(&self) -> usize { self.pending.len() }

    pub fn pending(&self) -> Vec<u64> {
        self.pending.iter().map(|l| l.seq).collect()
    }

    /// Collect the local writes committed since the last call, as a push
    /// frame to send, if there are any.
    pub fn flush(&mut self, store: &mut Store) -> Result<Option<String>, RoomError> {
        self.guard(store, |room, store| room.collect(store))
    }

    /// Collect once before the first frame can advance the decision cursor
    /// or rewind local ops. Never expose a partial batch as a new checkpoint.
    pub fn exchange(&mut self, store: &mut Store, frames: &[String]) -> Result<Receipt, RoomError> {
        let push = self.flush(store)?;
        let after = self.after();
        let checkpoint = (push.is_some() && !frames.is_empty()).then(|| self.outbox());
        let mut receipt = Receipt { push, ..Receipt::default() };
        if frames.is_empty() { return Ok(receipt); }
        store.batch(true);
        let done = self.guard(store, |room, store| {
            for frame in frames {
                let msg = serde_json::from_str(frame).map_err(|_| SyncError::Protocol("invalid frame".into()))?;
                for event in room.session.receive(msg)? {
                    room.event(store, event, &mut receipt)?;
                }
                receipt.changed |= room.forward(store, room.pending.len())?;
                room.seen = store.authored().version();
            }
            Ok(receipt)
        });
        store.batch(false);
        done.map_err(|cause| {
            store.freeze_writes();
            RoomError::Reload { after, outbox: checkpoint, cause: Box::new(cause) }
        })
    }

    /// Run `f` on a store that is this room's, and fail every later call once
    /// it fails.
    fn guard<T>(&mut self, store: &mut Store, f: impl FnOnce(&mut Room, &mut Store) -> Result<T, RoomError>) -> Result<T, RoomError> {
        if self.failed {
            return Err(SyncError::Protocol("the room already failed".into()).into());
        }
        if store.active_gesture().is_some() {
            return Err(RoomError::Busy);
        }
        let result = if store.scope() != Some(self.scope) || Some(store.client()) != self.session.client() || store.authored().version() < self.seen {
            Err(self.diverged("the store is not this room's"))
        } else {
            f(self, store)
        };
        self.failed = result.is_err();
        result
    }

    fn diverged(&self, reason: impl Into<String>) -> RoomError {
        RoomError::Diverged { reason: reason.into(), unsettled: self.pending.iter().map(|l| l.sent.clone()).collect() }
    }

    fn collect(&mut self, store: &Store) -> Result<Option<String>, RoomError> {
        let txs: Vec<Transaction> = match store.log_since(self.seen) {
            Some(txs) => txs.into_iter().cloned().collect(),
            None => return Err(self.diverged("the log no longer reaches the last collected write")),
        };
        self.seen = store.authored().version();
        if txs.is_empty() {
            return Ok(None);
        }
        let msg = self.session.push(txs)?;
        let frame = serde_json::to_string(&msg).expect("a push serializes");
        let ClientMsg::Push { txs } = msg else { unreachable!("Session::push returns Push") };
        self.pending.extend(txs.into_iter().map(|p| Local { seq: p.seq, applied: Some(p.tx.clone()), sent: p.tx }));
        self.live = self.pending.len();
        Ok(Some(frame))
    }

    fn event(&mut self, store: &mut Store, event: Event, receipt: &mut Receipt) -> Result<(), RoomError> {
        match event {
            Event::Remote { txs, .. } => {
                self.rewind(store, 0)?;
                let pending: Vec<Version> = self.pending.iter().filter_map(|l| l.applied.as_ref().map(|t| t.version)).collect();
                for tx in &txs {
                    if store.replay_remote(tx, &pending).is_err() {
                        return Err(self.diverged(format!("remote version {} does not apply", tx.version.0)));
                    }
                }
                receipt.changed |= !txs.is_empty();
            }
            Event::Settled { seqs } => {
                for seq in seqs {
                    if self.pending.front().map(|l| l.seq) != Some(seq) {
                        return Err(self.diverged(format!("seq {seq} settled out of push order")));
                    }
                    receipt.changed |= self.forward(store, 1)?;
                    if self.pending[0].applied.is_none() {
                        return Err(self.diverged(format!("the server applied seq {seq}, which does not apply here")));
                    }
                    self.pending.pop_front();
                    self.live -= 1;
                }
            }
            Event::Rejected { seq, errors } => {
                let Some(at) = self.pending.iter().position(|l| l.seq == seq) else {
                    return Err(self.diverged(format!("seq {seq} rejected but not pending")));
                };
                receipt.changed |= self.rewind(store, at)?;
                if let Some(Local { applied: Some(tx), .. }) = self.pending.remove(at) {
                    store.refresh_undo(tx.version, None);
                }
                receipt.rejected.push((seq, errors));
            }
            Event::Hello { .. } => return Err(SyncError::Protocol("a hello after the load".into()).into()),
        }
        Ok(())
    }

    /// Undo applied pending writes, newest first, until only `to` remain.
    fn rewind(&mut self, store: &mut Store, to: usize) -> Result<bool, RoomError> {
        let mut touched = false;
        while self.live > to {
            self.live -= 1;
            let Some(tx) = &self.pending[self.live].applied else { continue };
            let undo = Transaction {
                version: tx.version,
                label: tx.label.clone(),
                actor: tx.actor,
                ts: tx.ts,
                idempotency_key: None,
                ops: tx.undo_ops(),
                derived_ops: Vec::new(),
                inverse: Vec::new(),
                solver: None,
            };
            if store.replay_silent(&undo).is_err() {
                return Err(self.diverged(format!("pending seq {} does not rewind", self.pending[self.live].seq)));
            }
            touched = true;
        }
        Ok(touched)
    }

    /// Reapply rewound pending writes, in push order, until `to` are applied,
    /// pointing each one's undo entry at its new record. One that no longer
    /// applies stays pending, unapplied, for its outcome, and leaves undo.
    fn forward(&mut self, store: &mut Store, to: usize) -> Result<bool, RoomError> {
        let mut touched = false;
        while self.live < to {
            let local = &self.pending[self.live];
            let record = match store.replay_silent(&local.sent) {
                Err(_) => None,
                Ok(applied) => {
                    touched = true;
                    match store.history().log().last().filter(|t| t.version == applied.version) {
                        Some(record) => Some(record.clone()),
                        None => return Err(self.diverged("a reapplied write left no log record")),
                    }
                }
            };
            if let Some(was) = local.applied.as_ref().map(|t| t.version) {
                store.refresh_undo(was, record.as_ref());
            }
            self.pending[self.live].applied = record;
            self.live += 1;
        }
        Ok(touched)
    }
}
