//! Rooms against a deterministic in-memory server: each connection's frames
//! queue in order and the test chooses when, and in what order, to deliver
//! them (an outcome may overtake changes sequenced before it). The server
//! decides each replica's seqs once, durably, and a reconnect fences the
//! replica's earlier connection: its queued frames are lost, and anything
//! it pushes later is dropped.

use std::collections::VecDeque;

use iron_document::facet::{Composition, FacetKind, LeafPath, Name};
use iron_document::serial::SCHEMA;
use iron_document::*;
use iron_sync::*;
use serde_json::json;

const SCOPE: u128 = 42;

fn input(ops: Vec<Op>) -> TransactionInput {
    TransactionInput { label: "edit".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops, exact: false }
}

fn name_path() -> LeafPath {
    LeafPath::new(FacetKind::Name, "text").unwrap()
}

fn rename(id: NodeId, text: &str) -> Op {
    Op::Set { id, path: name_path(), slot: Slot::Const(Value::Str(text.into())) }
}

fn group(id: NodeId, parent: NodeId, order: OrderKey, text: &str) -> Op {
    let mut n = Name::default();
    n.text = Slot::Const(Value::Str(text.into()));
    Op::Create { id, ty: TypeId::lookup("group").unwrap(), parent: Some(parent), order, facets: vec![n.wrap()] }
}

struct Server {
    store: Store,
    /// Per connection: its queued frames, client number and replica.
    queues: Vec<VecDeque<String>>,
    clients: Vec<u32>,
    replicas: Vec<usize>,
    /// Per replica: its live connection, and each seq's decision in order
    /// (`None` acked, or the rejection's errors).
    live: Vec<Option<usize>>,
    decided: Vec<Vec<Option<Vec<String>>>>,
}

struct Client {
    room: Room,
    store: Store,
    at: usize,
    replica: usize,
}

impl Server {
    /// A page holding groups `x` and `y`, uploaded by client 0.
    fn new() -> (Server, [NodeId; 3]) {
        let mut store = Store::new();
        store.set_scope(Some(ScopeId::from_u128(SCOPE)));
        let ids = store.authored().next_ids(3);
        let (page, x, y) = (ids[0], ids[1], ids[2]);
        let mut name = Name::default();
        name.text = Slot::Const(Value::Str("page".into()));
        let mut c = Composition::default();
        c.dims = Slot::Const(Value::Enum("2d".into()));
        let page_op = Op::Create { id: page, ty: TypeId::lookup("composition").unwrap(), parent: None, order: OrderKey::first(), facets: vec![name.wrap(), c.wrap()] };
        let second = OrderKey::after(&OrderKey::first());
        store.apply(input(vec![page_op, group(x, page, OrderKey::first(), "x"), group(y, page, second, "y")])).unwrap();
        let server = Server { store, queues: Vec::new(), clients: Vec::new(), replicas: Vec::new(), live: Vec::new(), decided: Vec::new() };
        (server, [page, x, y])
    }

    /// A new replica on a new connection.
    fn connect(&mut self) -> Client {
        self.live.push(None);
        self.decided.push(Vec::new());
        let (room, store, receipt) = self.open(self.live.len() - 1, 0, "[]").unwrap();
        assert_eq!(receipt, Receipt::default());
        let (at, replica) = (self.queues.len() - 1, self.live.len() - 1);
        Client { room, store, at, replica }
    }

    /// Connect `replica` again from what it stored, fencing its earlier
    /// connection; the receipt's push goes to the server at once.
    fn reconnect(&mut self, client: &mut Client, after: u64, outbox: &str) -> Receipt {
        let (room, store, receipt) = self.open(client.replica, after, outbox).unwrap();
        (client.room, client.store, client.at) = (room, store, self.queues.len() - 1);
        if let Some(push) = &receipt.push {
            self.push(client, push);
        }
        receipt
    }

    /// A connection for `replica` under the next client number: the hello
    /// reports its decisions since `after`, then the load.
    fn open(&mut self, replica: usize, after: u64, outbox: &str) -> Result<(Room, Store, Receipt), RoomError> {
        self.disconnect(replica);
        let client = self.clients.len() as u32 + 1;
        self.queues.push(VecDeque::new());
        self.clients.push(client);
        self.replicas.push(replica);
        self.live[replica] = Some(self.queues.len() - 1);
        let decided = &self.decided[replica];
        let rejected = decided.iter().zip(1..).skip(after as usize).filter_map(|(d, seq)| Some((seq, d.clone()?))).collect();
        let head = self.store.authored().version().0;
        let mut session = Session::new();
        session.receive(ServerMsg::Hello { client, head, schema: SCHEMA, through: decided.len() as u64, rejected }).unwrap();
        let snapshot: serde_json::Value = serde_json::from_str(&self.store.save()).unwrap();
        let body = json!({"id": ScopeId::from_u128(SCOPE).to_string(), "snapshot": snapshot,
            "snapshot_version": head, "head_version": head, "log": []});
        Room::open(session, ScopeId::from_u128(SCOPE), &body.to_string(), after, outbox)
    }

    /// Drop `replica`'s connection, with the frames queued for it.
    fn disconnect(&mut self, replica: usize) {
        if let Some(at) = self.live[replica].take() {
            self.queues[at].clear();
        }
    }

    /// Sequence a push: decide each seq once, in order, apply what applies,
    /// answer the pusher, relay the rest. A fenced connection's is dropped.
    fn push(&mut self, from: &Client, frame: &str) {
        if self.live[from.replica] != Some(from.at) {
            return;
        }
        let ClientMsg::Push { txs } = serde_json::from_str(frame).unwrap() else {
            panic!("expected Push");
        };
        let (mut outcomes, mut relayed) = (Vec::new(), Vec::new());
        for p in txs {
            let decided = &mut self.decided[from.replica];
            assert_eq!(p.seq, decided.len() as u64 + 1, "each seq is pushed once, in order");
            match self.store.replay(&p.tx) {
                Ok(applied) => {
                    decided.push(None);
                    outcomes.push(Outcome::Ack { seq: p.seq, version: applied.version.0 });
                    relayed.push(self.store.history().log().last().unwrap().clone());
                }
                Err(errors) => {
                    let errors: Vec<String> = errors.iter().map(|e| e.message.clone()).collect();
                    decided.push(Some(errors.clone()));
                    outcomes.push(Outcome::Reject { seq: p.seq, errors });
                }
            }
        }
        self.queues[from.at].push_back(serde_json::to_string(&ServerMsg::Outcomes { outcomes }).unwrap());
        if relayed.is_empty() {
            return;
        }
        let msg = serde_json::to_string(&ServerMsg::Changes { client: self.clients[from.at], txs: relayed }).unwrap();
        for at in self.live.iter().flatten().copied().filter(|&at| at != from.at) {
            self.queues[at].push_back(msg.clone());
        }
    }

    /// Flush `client`'s local writes to the server, if any.
    fn flush(&mut self, client: &mut Client) {
        if let Some(frame) = client.room.flush(&mut client.store).unwrap() {
            self.push(client, &frame);
        }
    }

    /// Deliver the frame at `index` in `client`'s queue; any push the
    /// receive collected goes to the server at once.
    fn deliver_at(&mut self, client: &mut Client, index: usize) -> Receipt {
        let frame = self.queues[client.at].remove(index).unwrap();
        let receipt = client.room.exchange(&mut client.store, &[frame]).unwrap();
        if let Some(push) = &receipt.push {
            self.push(client, push);
        }
        receipt
    }

    fn drain(&mut self, clients: &mut [&mut Client]) {
        while let Some(client) = clients.iter_mut().find(|c| !self.queues[c.at].is_empty()) {
            self.deliver_at(client, 0);
        }
    }
}

impl Client {
    fn edit(&mut self, ops: Vec<Op>) {
        self.store.apply(input(ops)).unwrap();
    }
}

/// The live tree: id, parent, order and name. Versions are local counters on
/// a replica, so tombstones and saved files differ; the content must not.
fn content(store: &Store) -> Vec<String> {
    let tree = store.tree();
    let mut out = Vec::new();
    let mut stack: Vec<NodeId> = tree.roots().to_vec();
    while let Some(id) = stack.pop() {
        let Some(node) = tree.live(id) else { continue };
        let name = tree.get::<Name>(id).map(|n| format!("{:?}", n.text));
        out.push(format!("{id} {:?} {:?} {name:?}", node.parent, node.order));
        stack.extend(tree.children(id).iter().copied());
    }
    out.sort();
    out
}

fn name(store: &Store, id: NodeId) -> Option<String> {
    store.tree().live(id)?;
    match &store.tree().get::<Name>(id)?.text {
        Slot::Const(Value::Str(s)) => Some(s.clone()),
        other => panic!("{other:?}"),
    }
}

fn converged(server: &Server, clients: &[&Client]) {
    for c in clients {
        assert_eq!(content(&c.store), content(&server.store), "client {}", c.room.client());
        assert!(c.room.pending().is_empty());
        assert_eq!(c.room.version(), server.store.authored().version().0);
    }
}

#[test]
fn uncontested_acks_leave_the_store_untouched() {
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    a.edit(vec![rename(x, "a1")]);
    a.edit(vec![rename(x, "a2")]);
    server.flush(&mut a);
    assert_eq!(a.room.pending(), vec![1, 2]);
    let before = a.store.authored().version();
    let receipt = server.deliver_at(&mut a, 0);
    assert_eq!(receipt, Receipt::default());
    assert_eq!(a.store.authored().version(), before);
    assert!(a.store.history().can_undo(), "an uncontested ack keeps local undo");
    server.drain(&mut [&mut a, &mut b]);
    assert_eq!(name(&b.store, x).as_deref(), Some("a2"));
    converged(&server, &[&a, &b]);
}

#[test]
fn crossed_writes_to_one_leaf_follow_server_order_and_local_undo_stays_safe() {
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    a.edit(vec![rename(x, "a")]);
    b.edit(vec![rename(x, "b")]);
    server.flush(&mut a);
    // b's write is collected by its next receive, after a's was sequenced.
    let receipt = server.deliver_at(&mut b, 0);
    assert!(receipt.push.is_some() && receipt.changed);
    assert_eq!(name(&b.store, x).as_deref(), Some("b"), "b's own pending write stays on top");
    server.drain(&mut [&mut a, &mut b]);
    assert_eq!(name(&server.store, x).as_deref(), Some("b"));
    converged(&server, &[&a, &b]);

    // a's write was overwritten by b's, so a has nothing left to undo; b's
    // undo puts back a's value, the one b's write replaced in server order.
    assert!(a.store.undo(0).is_none(), "a's undo would overwrite b's write");
    b.store.undo(0).unwrap().unwrap();
    assert_eq!(name(&b.store, x).as_deref(), Some("a"));
    server.flush(&mut b);
    server.drain(&mut [&mut a, &mut b]);
    assert_eq!(name(&server.store, x).as_deref(), Some("a"));
    converged(&server, &[&a, &b]);
}

#[test]
fn undo_survives_a_remote_write_to_another_leaf_and_a_reconcile() {
    let (mut server, [_, x, y]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    a.edit(vec![rename(x, "a")]);
    b.edit(vec![rename(y, "b")]);
    server.flush(&mut b);
    // a's pending write is rewound under b's and reapplied on top.
    assert!(server.deliver_at(&mut a, 0).changed);
    server.drain(&mut [&mut a, &mut b]);
    a.store.undo(0).unwrap().unwrap();
    assert_eq!((name(&a.store, x).as_deref(), name(&a.store, y).as_deref()), (Some("x"), Some("b")));
    server.flush(&mut a);
    server.drain(&mut [&mut a, &mut b]);
    converged(&server, &[&a, &b]);
    assert_eq!(name(&b.store, x).as_deref(), Some("x"));
}

#[test]
fn an_edit_crossing_a_deletion_is_dropped_then_rejected() {
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    a.edit(vec![Op::Delete { id: x }]);
    b.edit(vec![rename(x, "b")]);
    server.flush(&mut a);
    server.flush(&mut b);
    let receipt = server.deliver_at(&mut b, 0); // a's delete
    assert!(receipt.changed && receipt.rejected.is_empty());
    assert!(b.store.tree().live(x).is_none(), "the rename no longer applies");
    assert_eq!(b.room.pending(), vec![1]);
    let receipt = server.deliver_at(&mut b, 0);
    assert_eq!(receipt.rejected.len(), 1);
    assert!(!receipt.changed, "a write already dropped needs no rollback");
    server.drain(&mut [&mut a, &mut b]);
    converged(&server, &[&a, &b]);
}

#[test]
fn crossed_reparents_reject_the_cycle_and_keep_the_first() {
    let (mut server, [_, x, y]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    a.edit(vec![Op::Reparent { id: x, parent: Some(y), order: OrderKey::first() }]);
    b.edit(vec![Op::Reparent { id: y, parent: Some(x), order: OrderKey::first() }]);
    server.flush(&mut a);
    server.flush(&mut b);
    assert!(server.deliver_at(&mut b, 0).changed);
    assert_eq!(b.store.tree().live(x).unwrap().parent, Some(y), "b's cycle no longer applies");
    assert_eq!(server.deliver_at(&mut b, 0).rejected.len(), 1);
    server.drain(&mut [&mut a, &mut b]);
    assert_eq!(server.store.tree().live(x).unwrap().parent, Some(y));
    converged(&server, &[&a, &b]);
}

#[test]
fn an_ack_ahead_of_earlier_changes_waits_and_its_write_wins() {
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    b.edit(vec![rename(x, "b")]);
    a.edit(vec![rename(x, "a")]);
    server.flush(&mut b);
    server.flush(&mut a);
    // a's queue: [b's change, a's outcome]. The outcome overtakes it.
    let receipt = server.deliver_at(&mut a, 1);
    assert!(!receipt.changed);
    assert_eq!(a.room.pending(), vec![1], "acked ahead of the version reached");
    let receipt = server.deliver_at(&mut a, 0);
    assert!(receipt.changed);
    assert_eq!(name(&a.store, x).as_deref(), Some("a"));
    server.drain(&mut [&mut a, &mut b]);
    converged(&server, &[&a, &b]);
}

#[test]
fn a_rejection_ahead_of_its_cause_rolls_back_and_keeps_later_writes() {
    let (mut server, [page, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    b.edit(vec![Op::Delete { id: x }]);
    server.flush(&mut b);
    let z = a.store.authored().next_id();
    a.edit(vec![rename(x, "a")]);
    a.edit(vec![group(z, page, OrderKey::first(), "z")]);
    server.flush(&mut a);
    // a's queue: [b's delete, outcomes reject 1 / ack 2]: the outcomes first.
    let receipt = server.deliver_at(&mut a, 1);
    assert_eq!(receipt.rejected.iter().map(|r| r.0).collect::<Vec<_>>(), vec![1]);
    assert!(receipt.changed);
    assert_eq!(name(&a.store, x).as_deref(), Some("x"), "the rejected rename is rolled back");
    assert_eq!(name(&a.store, z).as_deref(), Some("z"), "the later write is reapplied");
    assert_eq!(a.room.pending(), vec![2]);
    server.drain(&mut [&mut a, &mut b]);
    assert!(a.store.tree().live(x).is_none());
    converged(&server, &[&a, &b]);
}

#[test]
fn an_ack_for_a_write_that_no_longer_applies_fails_closed() {
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    a.edit(vec![Op::Delete { id: x }]);
    server.flush(&mut a);
    b.edit(vec![rename(x, "b")]);
    server.deliver_at(&mut b, 0);
    assert_eq!(b.room.pending(), vec![1]);
    let version = server.store.authored().version().0 + 1;
    let forged = serde_json::to_string(&ServerMsg::Outcomes { outcomes: vec![Outcome::Ack { seq: 1, version }] }).unwrap();
    match b.room.exchange(&mut b.store, &[forged]) {
        Err(RoomError::Reload { cause, outbox: None, .. }) => assert!(matches!(*cause, RoomError::Diverged { unsettled, .. } if unsettled.len() == 1)),
        other => panic!("{other:?}"),
    }
    assert!(b.room.flush(&mut b.store).is_err(), "a failed room stays failed");
}

#[test]
fn a_store_that_is_not_the_rooms_fails_closed() {
    let (mut server, _) = Server::new();
    let mut a = server.connect();
    let mut other = Store::new();
    other.set_scope(Some(ScopeId::from_u128(SCOPE + 1)));
    other.set_client(1);
    assert!(matches!(a.room.flush(&mut other), Err(RoomError::Diverged { .. })));
    assert!(a.room.flush(&mut a.store).is_err());
}

/// What the client stored after its last flush or receive.
fn saved(client: &Client) -> (u64, String) {
    (client.room.after(), client.room.outbox())
}

fn seqs(outbox: &str) -> Vec<u64> {
    serde_json::from_str::<Vec<Pending>>(outbox).unwrap().iter().map(|p| p.seq).collect()
}

#[test]
fn lost_outcomes_are_decided_by_the_hello_and_only_the_rest_is_resent() {
    let (mut server, [page, x, y]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    b.edit(vec![Op::Delete { id: y }]);
    server.flush(&mut b);
    let z = a.store.authored().next_id();
    a.edit(vec![rename(x, "a1")]);
    a.edit(vec![rename(y, "a")]); // crosses b's delete: rejected
    a.edit(vec![group(z, page, OrderKey::first(), "z")]);
    server.flush(&mut a);
    assert_eq!(server.decided[a.replica].len(), 3, "the server decided all three");
    // The connection drops before any outcome arrives; editing goes on
    // offline, and its push goes nowhere.
    server.disconnect(a.replica);
    a.edit(vec![rename(x, "a2")]);
    server.flush(&mut a);
    let (after, outbox) = saved(&a);
    assert_eq!((after, seqs(&outbox)), (0, vec![1, 2, 3, 4]));

    let receipt = server.reconnect(&mut a, after, &outbox);
    assert_eq!(receipt.rejected.iter().map(|r| r.0).collect::<Vec<_>>(), vec![2]);
    assert!(receipt.changed, "the undecided rename is reapplied");
    assert_eq!(a.room.pending(), vec![4], "only seq 4 is resent");
    assert_eq!((a.room.after(), seqs(&a.room.outbox())), (3, vec![4]));
    assert_eq!((name(&a.store, x).as_deref(), name(&a.store, z).as_deref()), (Some("a2"), Some("z")));
    assert!(a.store.tree().live(y).is_none());
    server.drain(&mut [&mut a, &mut b]);
    assert_eq!(name(&b.store, x).as_deref(), Some("a2"));
    assert_eq!(saved(&a), (4, "[]".to_string()));
    converged(&server, &[&a, &b]);
}

#[test]
fn a_push_lost_before_the_server_is_resent_under_its_seqs() {
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    server.disconnect(a.replica);
    a.edit(vec![rename(x, "a")]);
    server.flush(&mut a);
    let (after, outbox) = saved(&a);
    let receipt = server.reconnect(&mut a, after, &outbox);
    assert!(receipt.push.is_some() && receipt.rejected.is_empty());
    server.drain(&mut [&mut a, &mut b]);
    assert_eq!(server.decided[a.replica].len(), 1);
    assert_eq!(name(&b.store, x).as_deref(), Some("a"));
    converged(&server, &[&a, &b]);
}

#[test]
fn an_ack_ahead_of_changes_is_decided_and_left_out_of_the_outbox() {
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    b.edit(vec![rename(x, "b")]);
    server.flush(&mut b);
    a.edit(vec![rename(x, "a")]);
    server.flush(&mut a);
    server.deliver_at(&mut a, 1); // the ack, ahead of b's change
    assert_eq!(a.room.pending(), vec![1]);
    assert_eq!(saved(&a), (1, "[]".to_string()));
    server.disconnect(a.replica);
    let (after, outbox) = saved(&a);
    assert_eq!(server.reconnect(&mut a, after, &outbox), Receipt::default());
    assert_eq!(name(&a.store, x).as_deref(), Some("a"), "the load holds the acked write after b's");
    server.drain(&mut [&mut a, &mut b]);
    converged(&server, &[&a, &b]);
}

#[test]
fn offline_creates_under_an_old_client_number_land_after_crossed_remote_edits() {
    let (mut server, [page, x, y]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    let old = a.room.client();
    server.disconnect(a.replica);
    let z = a.store.authored().next_id();
    a.edit(vec![group(z, page, OrderKey::first(), "z")]);
    a.edit(vec![rename(x, "a")]);
    server.flush(&mut a);
    b.edit(vec![rename(x, "b")]);
    b.edit(vec![rename(y, "b")]);
    server.flush(&mut b);
    server.drain(&mut [&mut b]);

    let (after, outbox) = saved(&a);
    let receipt = server.reconnect(&mut a, after, &outbox);
    assert_ne!(a.room.client(), old, "a reconnect mints as a new client");
    assert!(receipt.changed && receipt.rejected.is_empty());
    // Own undecided writes sit on the load, as the server will order them.
    assert_eq!((name(&a.store, x).as_deref(), name(&a.store, y).as_deref(), name(&a.store, z).as_deref()), (Some("a"), Some("b"), Some("z")));
    assert_eq!(a.room.pending(), vec![1, 2]);
    // New writes continue the replica's seqs and mint under the new number.
    let w = a.store.authored().next_id();
    assert_ne!(w, z);
    a.edit(vec![group(w, page, OrderKey::first(), "w")]);
    server.flush(&mut a);
    assert_eq!(a.room.pending(), vec![1, 2, 3]);
    server.drain(&mut [&mut a, &mut b]);
    assert_eq!((name(&b.store, x).as_deref(), name(&b.store, z).as_deref(), name(&b.store, w).as_deref()), (Some("a"), Some("z"), Some("w")));
    converged(&server, &[&a, &b]);
}

#[test]
fn an_offline_create_that_no_longer_applies_is_resent_for_the_server_to_reject() {
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    server.disconnect(a.replica);
    let z = a.store.authored().next_id();
    a.edit(vec![group(z, x, OrderKey::first(), "z")]);
    a.edit(vec![rename(x, "a")]);
    server.flush(&mut a);
    b.edit(vec![Op::Delete { id: x }]);
    server.flush(&mut b);

    let (after, outbox) = saved(&a);
    let receipt = server.reconnect(&mut a, after, &outbox);
    assert!(!receipt.changed, "neither write applies on the load");
    assert!(receipt.push.is_some());
    assert_eq!(a.room.pending(), vec![1, 2]);
    assert!(a.store.tree().live(z).is_none());
    let receipt = server.deliver_at(&mut a, 0);
    assert_eq!(receipt.rejected.iter().map(|r| r.0).collect::<Vec<_>>(), vec![1, 2]);
    assert!(!receipt.changed);
    server.drain(&mut [&mut a, &mut b]);
    assert_eq!(saved(&a), (2, "[]".to_string()));
    converged(&server, &[&a, &b]);
}

#[test]
fn a_stale_or_corrupt_outbox_fails_the_open() {
    let (mut server, [_, x, _]) = Server::new();
    let mut a = server.connect();
    a.edit(vec![rename(x, "a")]);
    server.flush(&mut a);
    // The server decided seq 1, which this replica claims never to have pushed.
    assert!(matches!(server.open(a.replica, 0, "[]"), Err(RoomError::Sync(SyncError::Protocol(_)))));
    assert!(matches!(server.open(a.replica, 1, "{"), Err(RoomError::Sync(SyncError::Protocol(_)))));
    assert!(server.open(a.replica, 1, "[]").is_ok());
}

#[test]
fn gap_after_an_ack_preserves_the_original_cursor_and_new_local_writes() {
    let (mut server, [_, x, y]) = Server::new();
    let mut a = server.connect();
    a.edit(vec![rename(x, "decided")]);
    server.flush(&mut a);
    let ack = server.queues[a.at].pop_front().unwrap();
    a.edit(vec![rename(y, "unsent")]);
    let mut tx = server.store.history().log().last().unwrap().clone();
    tx.version = Version(tx.version.0 + 2);
    let gap = serde_json::to_string(&ServerMsg::Changes { client: 99, txs: vec![tx] }).unwrap();
    let Err(RoomError::Reload { after, outbox: Some(outbox), .. }) = a.room.exchange(&mut a.store, &[ack, gap]) else {
        panic!("expected the journal from before reconciliation");
    };
    assert_eq!((after, seqs(&outbox)), (0, vec![1, 2]));
    assert!(a.store.apply(input(vec![rename(x, "unsafe")])).is_err());
    assert!(a.store.undo(0).unwrap().is_err());
    server.reconnect(&mut a, after, &outbox);
    server.drain(&mut [&mut a]);
    assert_eq!(server.decided[a.replica].len(), 2);
    assert_eq!(name(&a.store, y).as_deref(), Some("unsent"));
    converged(&server, &[&a]);
}

#[test]
fn a_viewer_follows_and_writes_nothing() {
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    b.store.set_viewing();
    assert!(b.store.writes_frozen());
    let refused = b.store.apply(input(vec![rename(x, "b")])).unwrap_err();
    assert_eq!(refused[0].kind, ErrorKind::ReadOnly);
    a.edit(vec![rename(x, "a")]);
    server.flush(&mut a);
    server.drain(&mut [&mut a, &mut b]);
    assert_eq!(name(&b.store, x).as_deref(), Some("a"));
    assert!(b.store.apply(input(vec![rename(x, "b")])).is_err() && b.store.undo(0).is_none());
    converged(&server, &[&a, &b]);
}

/// A rewind takes one's own unsent step out of the text and puts it back: to who reads it, nothing happened.
#[test]
fn a_reader_stays_in_a_step_of_their_own_while_a_peer_s_edit_arrives() {
    use iron_document::reading::How;
    let (mut server, [_, x, _]) = Server::new();
    let (mut a, mut b) = (server.connect(), server.connect());
    let write = |store: &Store, xml: String| iron_document::edit::transaction(store, &xml, "t", Actor::Human).unwrap().0;
    let made = write(&a.store, "<edit><let id=\"$p\" name=\"pitch\" value=\"2\"/><narrative id=\"$n\" name=\"a story\"/><write narrative=\"$n\">Words.</write></edit>".into());
    a.store.apply(made).unwrap();
    server.flush(&mut a);
    server.drain(&mut [&mut a, &mut b]);
    let n = iron_document::narrative::find(a.store.tree(), "a story").unwrap();
    let pitch = a.store.tree().roots_named("pitch")[0];
    let step = write(&a.store, format!("<edit><write narrative=\"{n}\" after=\"end\">:go[One.]{{pitch=5}} :go[Two.]{{pitch=8}}</write></edit>"));
    a.store.apply(step).unwrap();
    let two = iron_document::line::story(a.store.tree(), n).steps[1].id;
    a.store.read_to(n, Some(two), How::At(1.)).unwrap();
    let see = |c: &Client| (c.store.read_place(n), c.store.resolved(pitch, "let.value".parse().unwrap()).and_then(|v| v.as_f64()));
    assert_eq!(see(&a), (Some((1, 1.)), Some(8.)));
    assert!(a.store.try_values(vec![(Leaf { node: pitch, path: "let.value".parse().unwrap() }, Value::Number(3.))]));
    b.edit(vec![rename(x, "b")]);
    server.flush(&mut b);
    assert!(server.deliver_at(&mut a, 0).changed);
    assert_eq!(see(&a), (Some((1, 1.)), Some(3.)), "where they were, with what they tried");
    server.drain(&mut [&mut a, &mut b]);
    converged(&server, &[&a, &b]);
    assert!(a.store.untry());
    assert_eq!(see(&a).1, Some(8.));
}
