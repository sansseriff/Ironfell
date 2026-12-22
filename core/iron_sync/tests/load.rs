use iron_document::{Actor, LeafStruct, Op, OrderKey, ScopeId, Store, Transaction, TransactionInput, TypeId, facet, serial::SCHEMA};
use iron_sync::{ServerMsg, Session, SyncError};
use serde_json::{Value, json};

fn connection(client: u32, head: u64) -> Session {
    let mut session = Session::new();
    session.receive(ServerMsg::Hello { client, head, schema: SCHEMA, through: 0, rejected: vec![] }).unwrap();
    session
}

fn fixture() -> (ScopeId, Value, Vec<Transaction>, Store) {
    let scope = ScopeId::from_u128(42);
    let mut store = Store::new();
    store.set_scope(Some(scope));
    let snapshot: Value = serde_json::from_str(&store.save()).unwrap();
    let before = store.authored().version();
    let id = store.authored().next_id();
    let create = Op::Create {
        id,
        ty: TypeId::lookup("composition").unwrap(),
        parent: None,
        order: OrderKey::first(),
        facets: vec![facet::Composition::default().wrap(), facet::Name::default().wrap()],
    };
    for op in [create, Op::Delete { id }] {
        store.apply(TransactionInput {
            label: "edit".into(), actor: Actor::Human, ts: 0, idempotency_key: None, ops: vec![op], exact: false,
        }).unwrap();
    }
    let log: Vec<_> = store.log_since(before).unwrap().into_iter().cloned().collect();
    let body = json!({"id":scope.to_string(), "snapshot":snapshot, "snapshot_version":before.0,
        "head_version":log[0].version.0, "log":&log[..1]});
    (scope, body, log, store)
}

#[test]
fn overlapping_changes_replay_once_and_reconnect_starts_clean() {
    let (scope, mut body, log, store) = fixture();
    let mut session = connection(7, log[0].version.0);
    session.receive(ServerMsg::Changes { client: 2, txs: log.clone() }).unwrap();
    let (session, opened) = session.open_scope(scope, &body.to_string()).unwrap();
    assert_eq!(opened.save(), store.save());
    assert_eq!(session.applied(), Some(store.authored().version().0));
    assert_eq!(opened.client(), 7);
    assert!(!opened.history().can_undo());
    assert_eq!(opened.history().log().count(), 0);
    body["snapshot"] = serde_json::from_str(&store.save()).unwrap();
    body["snapshot_version"] = json!(store.authored().version().0);
    body["head_version"] = body["snapshot_version"].clone();
    body["log"] = json!([]);
    let (_, reopened) = connection(8, log[1].version.0).open_scope(scope, &body.to_string()).unwrap();
    assert_eq!(reopened.client(), 8);
    assert_eq!(reopened.save(), opened.save());
}

#[test]
fn bad_loads_and_unreplayable_queued_changes_are_discarded() {
    let (scope, body, log, _) = fixture();
    for path in ["/id", "/snapshot/scope", "/snapshot/schema", "/snapshot_version", "/head_version", "/log/0/version"] {
        let mut broken = body.clone();
        *broken.pointer_mut(path).unwrap() = if path.ends_with("id") || path.ends_with("scope") {
            json!(ScopeId::from_u128(43).to_string())
        } else { json!(9999) };
        assert!(connection(7, 0).open_scope(scope, &broken.to_string()).is_err(), "{path}");
    }
    let mut duplicate = log[0].clone();
    duplicate.version = log[1].version;
    let mut session = connection(7, 0);
    session.receive(ServerMsg::Changes { client: 3, txs: vec![duplicate] }).unwrap();
    assert!(matches!(session.open_scope(scope, &body.to_string()), Err(SyncError::Protocol(_))));
    assert!(matches!(connection(8, log[1].version.0).open_scope(scope, &body.to_string()), Err(SyncError::Gap { .. })));
}
