use iron_document::id::{CLIENT_LIMIT, Version};
use iron_document::op::{Actor, Transaction};
use iron_document::serial::SCHEMA;
use iron_sync::protocol::{
    PRESENCE_MAX_BYTES, PRESENCE_MAX_COORD, PRESENCE_MAX_ID, PRESENCE_MAX_SELECTION,
    PRESENCE_MAX_ZOOM, PRESENCE_PEER_MAX_BYTES,
};
use iron_sync::*;
use serde_json::json;

fn sample_state() -> PresenceState {
    PresenceState {
        selection: vec!["#5".into(), "#2".into()],
        view: Some(PresenceView { composition: "#1".into(), x: 10.5, y: -2.0, zoom: 2.0 }),
        cursor: Some(PresencePoint { x: 1.0, y: 2.0 }),
    }
}

fn raw_presence(selection: &[&str], view: &str, cursor: &str) -> String {
    format!(
        r#"{{"type":"presence","selection":{},"view":{view},"cursor":{cursor}}}"#,
        serde_json::to_string(selection).unwrap()
    )
}

#[test]
fn presence_wire_format_and_roundtrip_match_server() {
    let state = sample_state();
    let encoded = encode_local_presence(&state).unwrap();
    assert!(encoded.starts_with(r#"{"type":"presence","#), "{encoded}");
    assert_eq!(encoded, serde_json::to_string(&ClientMsg::Presence(state.clone())).unwrap());
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&encoded).unwrap(),
        json!({
            "type": "presence",
            "selection": ["#5", "#2"],
            "view": { "composition": "#1", "x": 10.5, "y": -2.0, "zoom": 2.0 },
            "cursor": { "x": 1.0, "y": 2.0 },
        })
    );
    assert_eq!(decode_client_presence(&encoded), Ok(state.clone()));

    let server_presence = ServerMsg::Presence { client: 3, state: state.clone() };
    let server_text = serde_json::to_string(&server_presence).unwrap();
    assert!(server_text.starts_with(r#"{"type":"presence","#), "{server_text}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&server_text).unwrap(),
        json!({
            "type": "presence",
            "client": 3,
            "selection": ["#5", "#2"],
            "view": { "composition": "#1", "x": 10.5, "y": -2.0, "zoom": 2.0 },
            "cursor": { "x": 1.0, "y": 2.0 },
        })
    );
    assert_eq!(serde_json::from_str::<ServerMsg>(&server_text).unwrap(), server_presence);
    assert_eq!(decode_peer_presence(&server_text), Ok(PeerPresence::Update { client: 3, state: state.clone() }));

    let server_leave = ServerMsg::Leave { client: 3 };
    let leave_text = serde_json::to_string(&server_leave).unwrap();
    assert_eq!(leave_text, r#"{"type":"leave","client":3}"#);
    assert_eq!(serde_json::from_str::<ServerMsg>(&leave_text).unwrap(), server_leave);
    assert_eq!(decode_peer_presence(&leave_text), Ok(PeerPresence::Leave { client: 3 }));

    let idle = encode_local_presence(&PresenceState::default()).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&idle).unwrap(),
        json!({"type": "presence", "selection": [], "view": null, "cursor": null})
    );
    assert_eq!(decode_client_presence(&idle), Ok(PresenceState::default()));
}

#[test]
fn explicit_discriminants_classify_client_and_server_frames_without_fallback() {
    let tx = Transaction {
        version: Version(1),
        label: "edit".into(),
        actor: Actor::Human,
        ts: 0,
        idempotency_key: None,
        ops: vec![],
        derived_ops: vec![],
        inverse: vec![],
        solver: None,
    };
    let push_text = serde_json::to_string(&ClientMsg::Push { txs: vec![Pending { seq: 1, tx: tx.clone() }] }).unwrap();
    assert_eq!(ClientMsgKind::parse(&push_text).unwrap(), ClientMsgKind::Push);
    assert_eq!(parse_client_frame(&push_text).unwrap(), ClientFrame::Push { txs: vec![Pending { seq: 1, tx }] });

    // Presence frames (even invalid/oversized payloads) classify explicitly as Presence,
    // so the server can apply byte/rate limits and drop them without closing the socket.
    let valid_presence = encode_local_presence(&sample_state()).unwrap();
    assert_eq!(ClientMsgKind::parse(&valid_presence).unwrap(), ClientMsgKind::Presence);
    assert_eq!(parse_client_frame(&valid_presence).unwrap(), ClientFrame::Presence(valid_presence.as_str()));

    let bad_presence = r#"{"type":"presence","selection":[],"view":null,"cursor":{"x":1e400,"y":0},"name":"Eve"}"#;
    assert_eq!(ClientMsgKind::parse(bad_presence).unwrap(), ClientMsgKind::Presence);
    assert_eq!(parse_client_frame(bad_presence).unwrap(), ClientFrame::Presence(bad_presence));
    assert!(matches!(decode_client_presence(bad_presence), Err(PresenceError::Malformed(_))));

    // Malformed push, unknown types, duplicate type keys and broken JSON fail outright.
    for bad in [
        r#"{"type":"push"}"#,
        r#"{"type":"push","txs":"bad"}"#,
        r#"{"type":"nope"}"#,
        r#"{"type":"push","type":"presence","txs":[]}"#,
        r#"{}"#,
        r#"{"type":1}"#,
        "[]",
        "not json",
        r#"{"type":"presence","selection":["#,
    ] {
        assert!(parse_client_frame(bad).is_err(), "expected error for {bad}");
    }

    // Server discriminants.
    assert_eq!(ServerMsgKind::parse(&serde_json::to_string(&ServerMsg::Hello { client: 1, head: 0, schema: SCHEMA, through: 0, rejected: vec![] }).unwrap()).unwrap(), ServerMsgKind::Hello);
    assert_eq!(ServerMsgKind::parse(&serde_json::to_string(&ServerMsg::Outcomes { outcomes: vec![] }).unwrap()).unwrap(), ServerMsgKind::Outcomes);
    assert_eq!(ServerMsgKind::parse(&serde_json::to_string(&ServerMsg::Changes { client: 1, txs: vec![] }).unwrap()).unwrap(), ServerMsgKind::Changes);
    assert_eq!(ServerMsgKind::parse(&serde_json::to_string(&ServerMsg::Presence { client: 1, state: PresenceState::default() }).unwrap()).unwrap(), ServerMsgKind::Presence);
    assert_eq!(ServerMsgKind::parse(&serde_json::to_string(&ServerMsg::Leave { client: 1 }).unwrap()).unwrap(), ServerMsgKind::Leave);
    assert!(!ServerMsgKind::Hello.is_presence());
    assert!(!ServerMsgKind::Outcomes.is_presence());
    assert!(!ServerMsgKind::Changes.is_presence());
    assert!(ServerMsgKind::Presence.is_presence());
    assert!(ServerMsgKind::Leave.is_presence());
    assert!(ServerMsgKind::parse(r#"{"type":"nope"}"#).is_err());
    assert!(ServerMsgKind::parse(r#"{"type":"presence","type":"leave","client":1}"#).is_err());
}

#[test]
fn presence_validation_preserves_exact_limits() {
    let long = "x".repeat(PRESENCE_MAX_ID + 1);
    let many: Vec<String> = (0..=PRESENCE_MAX_SELECTION).map(|i| format!("#{i}")).collect();
    let many_refs: Vec<&str> = many.iter().map(String::as_str).collect();
    let view = |x: &str, zoom: &str| format!(r##"{{"composition":"#1","x":{x},"y":0,"zoom":{zoom}}}"##);

    // Every bad case from the original server tests.
    assert_eq!(
        decode_client_presence(&raw_presence(&[&long], "null", "null")),
        Err(PresenceError::IdTooLong { max: PRESENCE_MAX_ID })
    );
    assert_eq!(
        decode_client_presence(&raw_presence(&many_refs, "null", "null")),
        Err(PresenceError::TooManySelected { count: PRESENCE_MAX_SELECTION + 1, max: PRESENCE_MAX_SELECTION })
    );
    assert_eq!(decode_client_presence(&raw_presence(&[], &view("0", "0"), "null")), Err(PresenceError::ViewOutOfRange));
    assert_eq!(decode_client_presence(&raw_presence(&[], &view("0", "-1"), "null")), Err(PresenceError::ViewOutOfRange));
    assert_eq!(decode_client_presence(&raw_presence(&[], &view("1e10", "1"), "null")), Err(PresenceError::ViewOutOfRange));
    assert_eq!(
        decode_client_presence(&raw_presence(&[], &format!(r#"{{"composition":"{long}","x":0,"y":0,"zoom":1}}"#), "null")),
        Err(PresenceError::IdTooLong { max: PRESENCE_MAX_ID })
    );

    for malformed in [
        raw_presence(&[], "null", r#"{"x":1e400,"y":0}"#),
        raw_presence(&[], "null", r#"{"x":"1","y":0}"#),
        raw_presence(&[], "null", r#"{"x":1}"#),
        r#"{"type":"presence","selection":[],"view":null,"cursor":null,"name":"Eve"}"#.into(),
        r##"{"type":"presence","selection":[],"view":{"composition":"#1","x":0,"y":0,"zoom":1,"extra":1},"cursor":null}"##.into(),
        r#"{"type":"presence","selection":[],"view":null,"cursor":{"x":0,"y":0,"z":0}}"#.into(),
    ] {
        assert!(matches!(decode_client_presence(&malformed), Err(PresenceError::Malformed(_))), "{malformed}");
    }

    let oversized = format!(
        r#"{{"type":"presence","selection":["{}"],"view":null,"cursor":null}}"#,
        "#".repeat(PRESENCE_MAX_BYTES)
    );
    assert!(matches!(decode_client_presence(&oversized), Err(PresenceError::TooLarge { max: PRESENCE_MAX_BYTES, .. })));

    // Push is rejected as UnexpectedKind by decode_client_presence.
    assert_eq!(decode_client_presence(r#"{"type":"push","txs":[]}"#), Err(PresenceError::UnexpectedKind));

    // Boundary values that must pass: 128 Unicode scalar values, ±MAX_COORD, 1/MAX_ZOOM..=MAX_ZOOM.
    let unicode_id = "é".repeat(PRESENCE_MAX_ID);
    let boundary = PresenceState {
        selection: vec![unicode_id.clone()],
        view: Some(PresenceView {
            composition: unicode_id,
            x: -PRESENCE_MAX_COORD,
            y: PRESENCE_MAX_COORD,
            zoom: 1.0 / PRESENCE_MAX_ZOOM,
        }),
        cursor: Some(PresencePoint { x: PRESENCE_MAX_COORD, y: -PRESENCE_MAX_COORD }),
    };
    let encoded = encode_local_presence(&boundary).unwrap();
    assert_eq!(decode_client_presence(&encoded), Ok(boundary));

    let max_zoom = PresenceState {
        selection: vec![],
        view: Some(PresenceView { composition: "#1".into(), x: 0.0, y: 0.0, zoom: PRESENCE_MAX_ZOOM }),
        cursor: None,
    };
    assert!(encode_local_presence(&max_zoom).is_ok());

    // Non-finite floats fail validate / encode_local_presence.
    for bad_state in [
        PresenceState { selection: vec![], view: None, cursor: Some(PresencePoint { x: f64::NAN, y: 0.0 }) },
        PresenceState { selection: vec![], view: None, cursor: Some(PresencePoint { x: f64::INFINITY, y: 0.0 }) },
        PresenceState {
            selection: vec![],
            view: Some(PresenceView { composition: "#1".into(), x: 0.0, y: 0.0, zoom: f64::NAN }),
            cursor: None,
        },
        PresenceState {
            selection: vec![],
            view: Some(PresenceView { composition: "#1".into(), x: 0.0, y: 0.0, zoom: PRESENCE_MAX_ZOOM * 1.01 }),
            cursor: None,
        },
    ] {
        assert!(bad_state.validate().is_err());
        assert!(encode_local_presence(&bad_state).is_err());
    }

    // Multi-byte UTF-8 ids that satisfy char-count and selection-count limits can still exceed PRESENCE_MAX_BYTES.
    let wide_id = "😀".repeat(PRESENCE_MAX_ID); // 512 bytes each
    let wide_state = PresenceState {
        selection: vec![wide_id; 20], // 10,240+ bytes > 8,192
        view: None,
        cursor: None,
    };
    assert!(wide_state.validate().is_ok());
    assert!(matches!(encode_local_presence(&wide_state), Err(PresenceError::TooLarge { max: PRESENCE_MAX_BYTES, .. })));
}

#[test]
fn peer_inbound_helpers_validate_filter_and_preserve_headroom() {
    let state = sample_state();
    let update = serde_json::to_string(&ServerMsg::Presence { client: 7, state: state.clone() }).unwrap();
    let leave = serde_json::to_string(&ServerMsg::Leave { client: 7 }).unwrap();

    assert_eq!(decode_peer_presence_for(&update, 7), Ok(None));
    assert_eq!(
        decode_peer_presence_for(&update, 3),
        Ok(Some(PeerPresence::Update { client: 7, state: state.clone() }))
    );
    assert_eq!(decode_peer_presence_for(&leave, 7), Ok(None));
    assert_eq!(decode_peer_presence_for(&leave, 3), Ok(Some(PeerPresence::Leave { client: 7 })));

    // Client bounds enforced (0 and >= CLIENT_LIMIT rejected).
    assert_eq!(
        decode_peer_presence(r#"{"type":"presence","client":0,"selection":[],"view":null,"cursor":null}"#),
        Err(PresenceError::InvalidClient(0))
    );
    assert_eq!(
        decode_peer_presence(&format!(r#"{{"type":"leave","client":{CLIENT_LIMIT}}}"#)),
        Err(PresenceError::InvalidClient(CLIENT_LIMIT))
    );

    // Unknown fields rejected on both server presence and server leave.
    assert!(matches!(
        decode_peer_presence(r#"{"type":"presence","client":2,"selection":[],"view":null,"cursor":null,"name":"Eve"}"#),
        Err(PresenceError::Malformed(_))
    ));
    assert!(matches!(
        decode_peer_presence(r#"{"type":"leave","client":2,"extra":true}"#),
        Err(PresenceError::Malformed(_))
    ));

    // Sync messages are rejected as UnexpectedKind.
    assert_eq!(
        decode_peer_presence(r#"{"type":"changes","client":2,"txs":[]}"#),
        Err(PresenceError::UnexpectedKind)
    );

    // Server forwarding a max-size client presence frame adds `"client":...` and still fits under PRESENCE_PEER_MAX_BYTES.
    let near_max_id = "😀".repeat(PRESENCE_MAX_ID); // 512 bytes
    let mut near_max = PresenceState { selection: vec![near_max_id; 15], view: None, cursor: None };
    let local_frame = encode_local_presence(&near_max).unwrap();
    let pad = PRESENCE_MAX_BYTES - local_frame.len();
    // Add one more id so client frame is right near PRESENCE_MAX_BYTES.
    if pad > 4 {
        near_max.selection.push("a".repeat((pad - 3).min(PRESENCE_MAX_ID)));
    }
    let local_frame = encode_local_presence(&near_max).unwrap();
    assert!(local_frame.len() <= PRESENCE_MAX_BYTES);
    let forwarded = serde_json::to_string(&ServerMsg::Presence { client: CLIENT_LIMIT - 1, state: near_max.clone() }).unwrap();
    assert_eq!(decode_peer_presence(&forwarded), Ok(PeerPresence::Update { client: CLIENT_LIMIT - 1, state: near_max }));

    // Peer frames above PRESENCE_PEER_MAX_BYTES are rejected.
    let huge = format!(
        r#"{{"type":"presence","client":2,"selection":["{}"],"view":null,"cursor":null}}"#,
        "x".repeat(PRESENCE_PEER_MAX_BYTES)
    );
    assert!(matches!(decode_peer_presence(&huge), Err(PresenceError::TooLarge { max: PRESENCE_PEER_MAX_BYTES, .. })));

    // Conversion between ServerMsg and PeerPresence.
    let peer = PeerPresence::Update { client: 4, state };
    let msg: ServerMsg = peer.clone().into();
    assert_eq!(PeerPresence::from_server_msg(msg), Ok(Some(peer)));
    assert_eq!(PeerPresence::from_server_msg(ServerMsg::Outcomes { outcomes: vec![] }), Ok(None));
}

#[test]
fn session_ignores_ephemeral_presence_and_leave_messages() {
    let mut s = Session::new();
    s.receive(ServerMsg::Hello { client: 2, head: 10, schema: SCHEMA, through: 0, rejected: vec![] }).unwrap();
    assert!(s.receive(ServerMsg::Presence { client: 5, state: sample_state() }).unwrap().is_empty());
    assert!(s.receive(ServerMsg::Leave { client: 5 }).unwrap().is_empty());
    assert!(s.loaded(10).unwrap().is_empty());
    assert_eq!(s.resume(0, vec![]).unwrap(), (vec![], vec![]));
    assert!(s.receive(ServerMsg::Presence { client: 5, state: PresenceState::default() }).unwrap().is_empty());
    assert!(s.receive(ServerMsg::Leave { client: 5 }).unwrap().is_empty());
    assert_eq!(s.applied(), Some(10));
}
