//! Rooms against a deterministic in-memory server: each connection's frames
//! queue in order and the test chooses when, and in what order, to deliver
//! them (an outcome may overtake changes sequenced before it).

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
    queues: Vec<VecDeque<String>>,
    clients: Vec<u32>,
}

struct Client {
    room: Room,
    store: Store,
    at: usize,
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
        (Server { store, queues: Vec::new(), clients: Vec::new() }, [page, x, y])
    }

    fn connect(&mut self, client: u32) -> Client {
        let head = self.store.authored().version().0;
        let mut session = Session::new();
        session.receive(ServerMsg::Hello { client, head, schema: SCHEMA }).unwrap();
        let snapshot: serde_json::Value = serde_json::from_str(&self.store.save()).unwrap();
        let body = json!({"id": ScopeId::from_u128(SCOPE).to_string(), "snapshot": snapshot,
            "snapshot_version": head, "head_version": head, "log": []});
        let (room, store) = Room::open(session, ScopeId::from_u128(SCOPE), &body.to_string()).unwrap();
        self.queues.push(VecDeque::new());
        self.clients.push(client);
        Client { room, store, at: self.queues.len() - 1 }
    }

    /// Sequence a push: apply what applies, answer the pusher, relay the rest.
    fn push(&mut self, from: &Client, frame: &str) {
        let ClientMsg::Push { txs } = serde_json::from_str(frame).unwrap();
        let (mut outcomes, mut relayed) = (Vec::new(), Vec::new());
        for p in txs {
            match self.store.replay(&p.tx) {
                Ok(applied) => {
                    outcomes.push(Outcome::Ack { seq: p.seq, version: applied.version.0 });
                    relayed.push(self.store.history().log().last().unwrap().clone());
                }
                Err(errors) => outcomes.push(Outcome::Reject { seq: p.seq, errors: errors.iter().map(|e| e.message.clone()).collect() }),
            }
        }
        self.queues[from.at].push_back(serde_json::to_string(&ServerMsg::Outcomes { outcomes }).unwrap());
        if relayed.is_empty() {
            return;
        }
        let msg = serde_json::to_string(&ServerMsg::Changes { client: self.clients[from.at], txs: relayed }).unwrap();
        for (at, queue) in self.queues.iter_mut().enumerate() {
            if at != from.at {
                queue.push_back(msg.clone());
            }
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
        let receipt = client.room.receive(&mut client.store, &frame).unwrap();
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
    let (mut a, mut b) = (server.connect(1), server.connect(2));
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
    let (mut a, mut b) = (server.connect(1), server.connect(2));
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
    let (mut a, mut b) = (server.connect(1), server.connect(2));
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
    let (mut a, mut b) = (server.connect(1), server.connect(2));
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
    let (mut a, mut b) = (server.connect(1), server.connect(2));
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
    let (mut a, mut b) = (server.connect(1), server.connect(2));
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
    let (mut a, mut b) = (server.connect(1), server.connect(2));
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
    let (mut a, mut b) = (server.connect(1), server.connect(2));
    a.edit(vec![Op::Delete { id: x }]);
    server.flush(&mut a);
    b.edit(vec![rename(x, "b")]);
    server.deliver_at(&mut b, 0);
    assert_eq!(b.room.pending(), vec![1]);
    let version = server.store.authored().version().0 + 1;
    let forged = serde_json::to_string(&ServerMsg::Outcomes { outcomes: vec![Outcome::Ack { seq: 1, version }] }).unwrap();
    match b.room.receive(&mut b.store, &forged) {
        Err(RoomError::Diverged { unsettled, .. }) => assert_eq!(unsettled.len(), 1),
        other => panic!("{other:?}"),
    }
    assert!(b.room.flush(&mut b.store).is_err(), "a failed room stays failed");
}

#[test]
fn a_store_that_is_not_the_rooms_fails_closed() {
    let (mut server, _) = Server::new();
    let mut a = server.connect(1);
    let mut other = Store::new();
    other.set_scope(Some(ScopeId::from_u128(SCOPE + 1)));
    other.set_client(1);
    assert!(matches!(a.room.flush(&mut other), Err(RoomError::Diverged { .. })));
    assert!(a.room.flush(&mut a.store).is_err());
}
