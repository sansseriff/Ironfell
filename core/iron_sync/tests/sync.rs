use iron_document::id::Version;
use iron_document::op::{Actor, Transaction};
use iron_document::serial::SCHEMA;
use iron_sync::*;
use serde_json::json;

fn tx(version: u64) -> Transaction {
    Transaction {
        version: Version(version),
        label: "edit".into(),
        actor: Actor::Human,
        ts: 0,
        idempotency_key: None,
        ops: vec![],
        derived_ops: vec![],
        inverse: vec![],
        solver: None,
    }
}

fn hello(client: u32, head: u64) -> ServerMsg {
    ServerMsg::Hello { client, head, schema: SCHEMA, through: 0, rejected: vec![] }
}

fn changes(client: u32, versions: impl IntoIterator<Item = u64>) -> ServerMsg {
    ServerMsg::Changes { client, txs: versions.into_iter().map(tx).collect() }
}

fn acks(pairs: &[(u64, u64)]) -> ServerMsg {
    ServerMsg::Outcomes { outcomes: pairs.iter().map(|&(seq, version)| Outcome::Ack { seq, version }).collect() }
}

fn remote(client: u32, versions: impl IntoIterator<Item = u64>) -> Event {
    Event::Remote { client, txs: versions.into_iter().map(tx).collect() }
}

fn settled(seqs: &[u64]) -> Event {
    Event::Settled { seqs: seqs.to_vec() }
}

/// A session past its hello, loaded at `version`.
fn live(client: u32, version: u64) -> Session {
    let mut s = Session::new();
    s.receive(hello(client, version)).unwrap();
    assert!(s.loaded(version).unwrap().is_empty());
    assert_eq!(s.resume(0, vec![]).unwrap(), (vec![], vec![]));
    s
}

fn push(s: &mut Session, n: u64) -> Vec<u64> {
    let ClientMsg::Push { txs } = s.push((0..n).map(|_| tx(0)).collect()).unwrap() else {
        panic!("expected Push");
    };
    txs.into_iter().map(|p| p.seq).collect()
}

#[test]
fn messages_match_the_servers_json() {
    let msg = hello(3, 7);
    let text = serde_json::to_value(&msg).unwrap();
    assert_eq!(text, json!({ "type": "hello", "client": 3, "head": 7, "schema": SCHEMA, "through": 0, "rejected": [] }));

    let outcomes = ServerMsg::Outcomes {
        outcomes: vec![Outcome::Ack { seq: 1, version: 8 }, Outcome::Reject { seq: 2, errors: vec!["gone".into()] }],
    };
    assert_eq!(
        serde_json::to_value(&outcomes).unwrap(),
        json!({ "type": "outcomes", "outcomes": [
            { "status": "ack", "seq": 1, "version": 8 },
            { "status": "reject", "seq": 2, "errors": ["gone"] },
        ] })
    );

    let push = ClientMsg::Push { txs: vec![Pending { seq: 4, tx: tx(9) }] };
    let value = serde_json::to_value(&push).unwrap();
    assert_eq!(value["type"], "push");
    assert_eq!(value["txs"][0]["seq"], 4);
    assert_eq!(value["txs"][0]["tx"], serde_json::to_value(tx(9)).unwrap());

    let change = changes(5, [10]);
    let value = serde_json::to_value(&change).unwrap();
    assert_eq!((value["type"].clone(), value["client"].clone()), (json!("changes"), json!(5)));
    for msg in [msg, outcomes, change] {
        let back: ServerMsg = serde_json::from_value(serde_json::to_value(&msg).unwrap()).unwrap();
        assert_eq!(back, msg);
    }
    let back: ClientMsg = serde_json::from_value(serde_json::to_value(&push).unwrap()).unwrap();
    assert_eq!(back, push);
}

#[test]
fn hello_then_load_releases_changes_after_the_load() {
    let mut s = Session::new();
    assert_eq!(s.receive(hello(2, 10)).unwrap(), vec![Event::Hello { client: 2, head: 10 }]);
    assert_eq!(s.client(), Some(2));
    // Queued while loading: 10 and 11 are in the load, 12 is not.
    assert!(s.receive(changes(5, [10, 11])).unwrap().is_empty());
    assert!(s.receive(changes(6, [12])).unwrap().is_empty());
    assert_eq!(s.loaded(11).unwrap(), vec![remote(6, [12])]);
    assert_eq!(s.applied(), Some(12));
    assert_eq!(s.receive(changes(5, [13, 14])).unwrap(), vec![remote(5, [13, 14])]);
}

#[test]
fn a_load_older_than_the_head_is_a_gap() {
    let mut s = Session::new();
    s.receive(hello(2, 10)).unwrap();
    assert_eq!(s.loaded(8), Err(SyncError::Gap { after: 8, got: 11 }));
}

#[test]
fn an_ack_in_line_settles_at_once() {
    let mut s = live(2, 10);
    assert_eq!(push(&mut s, 2), vec![1, 2]);
    assert_eq!(s.pending(), vec![1, 2]);
    assert_eq!(s.receive(acks(&[(1, 11), (2, 12)])).unwrap(), vec![settled(&[1, 2])]);
    assert!(s.pending().is_empty());
    assert_eq!(s.applied(), Some(12));
}

#[test]
fn an_ack_ahead_of_queued_changes_stays_pending_until_they_arrive() {
    let mut s = live(2, 10);
    push(&mut s, 1);
    // Another client's 11 and 12 were sequenced first and are still queued.
    assert!(s.receive(acks(&[(1, 13)])).unwrap().is_empty());
    assert_eq!(s.pending(), vec![1]);
    assert_eq!(s.receive(changes(5, [11, 12])).unwrap(), vec![remote(5, [11, 12]), settled(&[1])]);
    assert_eq!(s.applied(), Some(13));
    assert_eq!(s.receive(changes(5, [14])).unwrap(), vec![remote(5, [14])]);
}

#[test]
fn settling_splits_a_batch_where_an_own_ack_falls() {
    let mut s = live(2, 10);
    push(&mut s, 2);
    assert!(s.receive(acks(&[(1, 12), (2, 13)])).unwrap().is_empty());
    assert_eq!(s.receive(changes(5, [11])).unwrap(), vec![remote(5, [11]), settled(&[1, 2])]);
}

#[test]
fn a_skipped_version_is_a_gap() {
    let mut s = live(2, 10);
    assert_eq!(s.receive(changes(5, [12])), Err(SyncError::Gap { after: 10, got: 12 }));
    // A failed session refuses everything after.
    assert!(matches!(s.receive(changes(5, [11])), Err(SyncError::Protocol(_))));
}

#[test]
fn a_change_past_an_unfilled_ack_is_a_gap() {
    // Changes never overtake this client's acks, so a change at 14 with 12
    // unheard of means 12 is gone.
    let mut s = live(2, 10);
    push(&mut s, 1);
    s.receive(acks(&[(1, 13)])).unwrap();
    s.receive(changes(5, [11])).unwrap();
    assert_eq!(s.receive(changes(5, [14])), Err(SyncError::Gap { after: 11, got: 14 }));
}

#[test]
fn a_rejection_is_reported_and_takes_no_version() {
    let mut s = live(2, 10);
    push(&mut s, 3);
    let outcomes = ServerMsg::Outcomes {
        outcomes: vec![
            Outcome::Ack { seq: 1, version: 11 },
            Outcome::Reject { seq: 2, errors: vec!["deleted".into()] },
            Outcome::Ack { seq: 3, version: 12 },
        ],
    };
    assert_eq!(
        s.receive(outcomes).unwrap(),
        vec![settled(&[1]), Event::Rejected { seq: 2, errors: vec!["deleted".into()] }, settled(&[3])]
    );
    assert_eq!(s.applied(), Some(12));
}

#[test]
fn protocol_violations_end_the_session() {
    let bad = |setup: &dyn Fn(&mut Session), msg: ServerMsg| {
        let mut s = Session::new();
        setup(&mut s);
        assert!(matches!(s.receive(msg), Err(SyncError::Protocol(_))));
    };
    let none = |_: &mut Session| {};
    let loaded = |s: &mut Session| {
        s.receive(hello(2, 10)).unwrap();
        s.loaded(10).unwrap();
        s.resume(0, vec![]).unwrap();
    };
    let pushed = |s: &mut Session| {
        loaded(s);
        push(s, 1);
    };
    bad(&none, changes(5, [1]));
    bad(&loaded, hello(2, 10));
    bad(&none, hello(0, 10));
    bad(&none, hello(iron_document::id::CLIENT_LIMIT, 10));
    bad(&loaded, changes(2, [11])); // its own changes echoed
    bad(&loaded, acks(&[(1, 11)])); // nothing pushed
    bad(&pushed, acks(&[(7, 11)])); // the wrong seq
    bad(&pushed, acks(&[(1, 10)])); // a version already reached
    let mut s = live(2, 10);
    s.receive(changes(5, [11])).unwrap();
    assert!(matches!(s.receive(changes(5, [11])), Err(SyncError::Protocol(_))), "a duplicate after the load");
}

#[test]
fn another_schema_is_refused() {
    let mut s = Session::new();
    let msg = ServerMsg::Hello { client: 2, head: 0, schema: SCHEMA + 1, through: 0, rejected: vec![] };
    assert_eq!(s.receive(msg), Err(SyncError::Schema { server: SCHEMA + 1, client: SCHEMA }));
}

#[test]
fn push_waits_for_the_load() {
    let mut s = Session::new();
    s.receive(hello(2, 0)).unwrap();
    assert!(s.push(vec![tx(0)]).is_err());
    let mut s = Session::new();
    s.receive(hello(2, 0)).unwrap();
    s.loaded(0).unwrap();
    assert!(s.push(vec![tx(0)]).is_err(), "nor before the replica resumed");
}

fn pending(seqs: impl IntoIterator<Item = u64>) -> Vec<Pending> {
    seqs.into_iter().map(|seq| Pending { seq, tx: tx(0) }).collect()
}

fn resumed(through: u64, rejected: &[u64], after: u64, outbox: Vec<Pending>) -> Result<(Session, Vec<u64>, Vec<u64>), SyncError> {
    let mut s = Session::new();
    let rejected = rejected.iter().map(|&seq| (seq, vec!["no".to_string()])).collect();
    s.receive(ServerMsg::Hello { client: 2, head: 10, schema: SCHEMA, through, rejected })?;
    s.loaded(10)?;
    let (open, rejected) = s.resume(after, outbox)?;
    Ok((s, open.iter().map(|p| p.seq).collect(), rejected.iter().map(|r| r.0).collect()))
}

#[test]
fn resuming_drops_decided_seqs_and_continues_the_sequence() {
    // 3 and 4 were pushed after 2; the server acked 3 and rejected 4.
    let (mut s, open, rejected) = resumed(4, &[4], 2, pending(3..=6)).unwrap();
    assert_eq!((open, rejected), (vec![5, 6], vec![4]));
    assert_eq!((s.after(), s.pending()), (4, vec![5, 6]));
    assert_eq!(push(&mut s, 1), vec![7], "seqs continue past the outbox");
    s.receive(ServerMsg::Outcomes { outcomes: vec![Outcome::Ack { seq: 5, version: 11 }] }).unwrap();
    assert_eq!(s.after(), 5);
    // Nothing decided since: everything is resent.
    let (s, open, _) = resumed(2, &[], 2, pending(3..=4)).unwrap();
    assert_eq!((open, s.after()), (vec![3, 4], 2));
}

#[test]
fn resuming_validates_the_replicas_seqs_against_the_hello() {
    let bad = |through, rejected: &[u64], after, outbox| assert!(matches!(resumed(through, rejected, after, outbox), Err(SyncError::Protocol(_))));
    bad(3, &[], 2, pending([4])); // a gap after `after`
    bad(4, &[], 2, pending([3, 5])); // a gap inside the outbox
    bad(5, &[], 2, pending(3..=4)); // decided past anything pushed
    bad(1, &[], 2, pending(3..=4)); // forgot what the replica knows decided
    bad(4, &[2], 2, pending(3..=4)); // a rejection already decided
    bad(4, &[4, 3], 2, pending(3..=4)); // rejections out of order
    bad(3, &[4], 2, pending(3..=4)); // a rejection past `through`
    let mut s = Session::new();
    assert!(s.resume(0, vec![]).is_err(), "before the load");
    let (mut s, ..) = resumed(0, &[], 0, vec![]).unwrap();
    assert!(s.resume(0, vec![]).is_err(), "twice");
}
