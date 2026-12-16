//! Bounded control mailbox. IPC threads never borrow the ECS world.
pub use ironfell::engine_protocol::{Request, dispatch};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Mutex};
use tauri::ipc::Channel;

const MAX_PENDING: usize = 1024;
const MAX_BATCH: usize = 256;
// Fits a valid 4 MiB PNG in base64 (~5.34 MiB) plus its JSON request envelope.
const MAX_BATCH_BYTES: usize = 6 * 1024 * 1024;
// Fits up to four concurrent 4 MiB PNG transfers plus control traffic.
const MAX_PENDING_BYTES: usize = 24 * 1024 * 1024;
const _: () = assert!(MAX_BATCH <= MAX_PENDING && MAX_BATCH_BYTES <= MAX_PENDING_BYTES);

/// Structured transport errors. Non-fatal errors leave the session open and the
/// sequence untouched:
/// - `BatchTooLarge`: batch exceeded per-IPC count or byte limits; split in order.
/// - `MessageTooLarge`: single payload permanently exceeds transport limits; reject only it.
/// - `MailboxFull`: mailbox is temporarily congested; resume in order on `nativeCapacity`.
/// - `Fatal`: session or protocol error; terminate the session.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BatchError {
    BatchTooLarge { message: &'static str },
    MessageTooLarge { message: &'static str },
    MailboxFull { message: &'static str },
    Fatal { message: String },
}

#[derive(Default)]
pub struct Bridge(pub Mutex<Session>);
#[derive(Default)]
pub struct Session {
    pub generation: u32,
    sequence: u32,
    pub ready: bool,
    pub channel: Option<Channel<Value>>,
    inbox: VecDeque<(Request, usize)>,
    bytes: usize,
    waiting_capacity: Option<(usize, usize)>,
}

impl Bridge {
    pub fn open(&self, channel: Channel<Value>) -> u32 {
        let mut s = self.0.lock().unwrap();
        let generation = s.generation.wrapping_add(1).max(1);
        *s = Session {
            generation,
            channel: Some(channel),
            ..Default::default()
        };
        generation
    }
    /// The page that opened the session is gone (the webview is loading
    /// another): drop its channel and queue whatever its generation, so the
    /// next page's `open` starts clean and `prepare` reports it again.
    pub fn end(&self) {
        let mut s = self.0.lock().unwrap();
        s.channel = None;
        s.ready = false;
        s.inbox.clear();
        s.bytes = 0;
        s.waiting_capacity = None;
    }
    /// Close `generation` if it is still the current session; true if it was.
    pub fn close(&self, generation: u32) -> bool {
        let mut s = self.0.lock().unwrap();
        if s.generation != generation || s.channel.is_none() {
            return false;
        }
        s.channel = None;
        s.ready = false;
        s.inbox.clear();
        s.bytes = 0;
        s.waiting_capacity = None;
        true
    }
    pub fn enqueue(
        &self,
        generation: u32,
        sequence: u32,
        messages: Vec<Value>,
    ) -> Result<(), BatchError> {
        use BatchError::{BatchTooLarge, Fatal, MailboxFull, MessageTooLarge};
        {
            let s = self.0.lock().unwrap();
            if s.channel.is_none() || generation != s.generation {
                return Err(Fatal { message: "stale native session".into() });
            }
            if s.sequence.checked_add(1) != Some(sequence) {
                return Err(Fatal { message: "out-of-order control batch".into() });
            }
        }
        let count = messages.len();
        if count > MAX_BATCH {
            return Err(BatchTooLarge { message: "too many control messages" });
        }
        let mut decoded = Vec::with_capacity(count);
        let mut queued_bytes = 0usize;
        let mut wire = Vec::new();
        for message in messages {
            wire.clear();
            serde_json::to_writer(&mut wire, &message)
                .map_err(|e| Fatal { message: e.to_string() })?;
            let size = wire.len();
            if count == 1 && (size + 2 > MAX_BATCH_BYTES || size > MAX_PENDING_BYTES) {
                return Err(MessageTooLarge { message: "control message exceeds maximum size" });
            }
            queued_bytes += size;
            if queued_bytes + 2 + decoded.len() > MAX_BATCH_BYTES {
                return Err(BatchTooLarge { message: "control batch too large" });
            }
            decoded.push((
                serde_json::from_value(message).map_err(|e| Fatal { message: e.to_string() })?,
                size,
            ));
        }
        let mut s = self.0.lock().unwrap();
        if s.channel.is_none() || generation != s.generation {
            return Err(Fatal { message: "stale native session".into() });
        }
        if s.sequence.checked_add(1) != Some(sequence) {
            return Err(Fatal { message: "out-of-order control batch".into() });
        }
        if s.inbox.len() + decoded.len() > MAX_PENDING || s.bytes + queued_bytes > MAX_PENDING_BYTES
        {
            s.waiting_capacity = Some((decoded.len(), queued_bytes));
            return Err(MailboxFull { message: "native control mailbox full" });
        }
        s.sequence = sequence;
        s.bytes += queued_bytes;
        s.inbox.extend(decoded);
        s.waiting_capacity = None;
        Ok(())
    }
    pub fn pop(&self) -> Option<Request> {
        let (next, notify) = {
            let mut s = self.0.lock().unwrap();
            let (next, bytes) = s.inbox.pop_front()?;
            s.bytes -= bytes;
            let notify = match s.waiting_capacity {
                Some((need_len, need_bytes))
                    if s.inbox.len() + need_len <= MAX_PENDING
                        && s.bytes + need_bytes <= MAX_PENDING_BYTES =>
                {
                    s.waiting_capacity = None;
                    s.channel.clone()
                }
                _ => None,
            };
            (next, notify)
        };
        if let Some(channel) = notify {
            let _ = channel.send(json!({"ty":"nativeCapacity"}));
        }
        Some(next)
    }
    pub fn send(&self, value: Value) {
        let s = self.0.lock().unwrap();
        if let Some(channel) = &s.channel {
            let _ = channel.send(value);
        }
    }
    pub fn prepare(&self, direct_pointer: bool) -> bool {
        let mut s = self.0.lock().unwrap();
        if s.channel.is_some() && !s.ready {
            s.ready = true;
            let _ = s
                .channel
                .as_ref()
                .unwrap()
                .send(json!({"ty":"enginePrepared","pointerSource":if direct_pointer{"native"}else{"webview"}}));
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    fn channel() -> Channel<Value> {
        Channel::new(|_| Ok(()))
    }
    fn counting_channel() -> (Channel<Value>, Arc<AtomicUsize>) {
        let capacity_events = Arc::new(AtomicUsize::new(0));
        let seen = capacity_events.clone();
        let ch = Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(text) = body
                && let Ok(v) = serde_json::from_str::<Value>(&text)
                && v.get("ty").and_then(Value::as_str) == Some("nativeCapacity")
            {
                seen.fetch_add(1, Ordering::SeqCst);
            }
            Ok(())
        });
        (ch, capacity_events)
    }
    #[test]
    fn a_page_load_ends_the_session_until_the_next_page_opens_one() {
        let bridge = Bridge::default();
        let old = bridge.open(channel());
        assert!(bridge.prepare(true));
        bridge
            .enqueue(old, 1, vec![json!({"ty":"command","id":"undo"})])
            .unwrap();
        bridge.end();
        assert!(bridge.pop().is_none(), "the old page's queue is dropped");
        assert!(!bridge.prepare(true), "no page, nothing to prepare");
        bridge.open(channel());
        assert!(bridge.prepare(true), "the next page is prepared afresh");
    }
    #[test]
    fn replacement_rejects_stale_batches_and_disposal() {
        let bridge = Bridge::default();
        let old = bridge.open(channel());
        let current = bridge.open(channel());
        assert!(matches!(
            bridge.enqueue(old, 1, vec![json!({"ty":"command","id":"undo"})]),
            Err(BatchError::Fatal { .. })
        ));
        bridge.close(old);
        assert!(
            bridge
                .enqueue(current, 1, vec![json!({"ty":"command","id":"undo"})])
                .is_ok()
        );
        assert!(matches!(bridge.pop(), Some(Request::Command { .. })));
    }
    #[test]
    fn batch_validation_is_atomic_and_backpressure_is_explicit() {
        let bridge = Bridge::default();
        let (ch, capacity_events) = counting_channel();
        let generation = bridge.open(ch);
        assert!(matches!(
            bridge.enqueue(
                generation,
                1,
                vec![json!({"ty":"command","id":"undo"}), json!({"ty":"unknown"})]
            ),
            Err(BatchError::Fatal { .. })
        ));
        assert!(bridge.pop().is_none());
        assert!(matches!(
            bridge.enqueue(generation, 1, vec![json!({"ty":"command","id":"undo"}); 257]),
            Err(BatchError::BatchTooLarge { .. })
        ));
        for sequence in 1..=4 {
            assert!(
                bridge
                    .enqueue(generation, sequence, vec![json!({"ty":"command","id":"undo"}); 256])
                    .is_ok()
            );
        }
        assert!(matches!(
            bridge.enqueue(generation, 5, vec![json!({"ty":"command","id":"redo"})]),
            Err(BatchError::MailboxFull { .. })
        ));
        assert_eq!(capacity_events.load(Ordering::SeqCst), 0);
        // Popping one item frees capacity for the single refused message and signals once.
        assert!(matches!(bridge.pop(), Some(Request::Command { .. })));
        assert_eq!(capacity_events.load(Ordering::SeqCst), 1);
        for _ in 1..1024 {
            assert!(matches!(bridge.pop(), Some(Request::Command { .. })));
        }
        assert_eq!(capacity_events.load(Ordering::SeqCst), 1);
        assert!(
            bridge
                .enqueue(generation, 5, vec![json!({"ty":"command","id":"redo"})])
                .is_ok()
        );
        assert!(matches!(
            bridge.enqueue(generation, 5, vec![]),
            Err(BatchError::Fatal { .. })
        ));
    }
    fn image_asset_message(request_id: i64, base64_len: usize) -> Value {
        json!({
            "ty": "documentCall",
            "requestId": request_id,
            "fn": "image_asset",
            "args": ["a".repeat(64), "A".repeat(base64_len)],
        })
    }
    #[test]
    fn valid_four_mib_png_in_base64_fits_and_releases_bytes_on_pop() {
        let bridge = Bridge::default();
        let (ch, capacity_events) = counting_channel();
        let generation = bridge.open(ch);
        let four_mib_base64 = (4 * 1024 * 1024usize).div_ceil(3) * 4;
        for sequence in 1..=4 {
            assert!(
                bridge
                    .enqueue(
                        generation,
                        sequence,
                        vec![image_asset_message(sequence as i64, four_mib_base64)],
                    )
                    .is_ok(),
                "4 MiB PNG base64 transfer {sequence} should fit"
            );
        }
        // Fifth concurrent 4 MiB transfer hits mailbox byte backpressure without advancing sequence.
        let err = bridge
            .enqueue(generation, 5, vec![image_asset_message(5, four_mib_base64)])
            .unwrap_err();
        assert!(matches!(err, BatchError::MailboxFull { .. }));
        assert_eq!(capacity_events.load(Ordering::SeqCst), 0);
        // Popping one item releases its bytes immediately and emits one nativeCapacity signal.
        assert!(matches!(
            bridge.pop(),
            Some(Request::DocumentCall { request_id: 1, .. })
        ));
        assert_eq!(capacity_events.load(Ordering::SeqCst), 1);
        assert!(
            bridge
                .enqueue(generation, 5, vec![image_asset_message(5, four_mib_base64)])
                .is_ok()
        );
        for expected_id in 2..=5 {
            assert!(matches!(
                bridge.pop(),
                Some(Request::DocumentCall { request_id, .. }) if request_id == expected_id
            ));
        }
        assert_eq!(capacity_events.load(Ordering::SeqCst), 1);
        assert!(bridge.pop().is_none());
    }
    #[test]
    fn oversize_single_payload_vs_batch_are_distinguished_without_killing_session() {
        let bridge = Bridge::default();
        let generation = bridge.open(channel());
        assert!(
            bridge
                .enqueue(generation, 1, vec![json!({"ty":"command","id":"undo"})])
                .is_ok()
        );
        // Single request permanently larger than MAX_BATCH_BYTES (e.g. 5 MiB PNG in base64).
        let five_mib_base64 = (5 * 1024 * 1024usize).div_ceil(3) * 4;
        let err = bridge
            .enqueue(generation, 2, vec![image_asset_message(2, five_mib_base64)])
            .unwrap_err();
        assert!(matches!(err, BatchError::MessageTooLarge { .. }));
        // Combined batch of two valid 4 MiB PNGs exceeds MAX_BATCH_BYTES and is splittable.
        let four_mib_base64 = (4 * 1024 * 1024usize).div_ceil(3) * 4;
        let err = bridge
            .enqueue(
                generation,
                2,
                vec![
                    image_asset_message(3, four_mib_base64),
                    image_asset_message(4, four_mib_base64),
                ],
            )
            .unwrap_err();
        assert!(matches!(err, BatchError::BatchTooLarge { .. }));
        // Session remains open and sequence 2 is still accepted.
        assert!(
            bridge
                .enqueue(generation, 2, vec![json!({"ty":"command","id":"redo"})])
                .is_ok()
        );
        assert!(matches!(
            bridge.pop(),
            Some(Request::Command { id }) if id == "undo"
        ));
        assert!(matches!(
            bridge.pop(),
            Some(Request::Command { id }) if id == "redo"
        ));
        assert!(bridge.pop().is_none());
    }
    #[test]
    fn stale_session_and_bad_sequence_are_fatal_even_for_oversized_batches() {
        let bridge = Bridge::default();
        let old = bridge.open(channel());
        let current = bridge.open(channel());
        let five_mib_base64 = (5 * 1024 * 1024usize).div_ceil(3) * 4;
        assert!(matches!(
            bridge.enqueue(old, 1, vec![image_asset_message(1, five_mib_base64)]),
            Err(BatchError::Fatal { .. })
        ));
        assert!(matches!(
            bridge.enqueue(current, 2, vec![json!({"ty":"command","id":"undo"}); 257]),
            Err(BatchError::Fatal { .. })
        ));
        // Verify tagged JSON wire contract consumed by NativeAdapter.
        assert_eq!(
            serde_json::to_value(BatchError::BatchTooLarge { message: "b" }).unwrap(),
            json!({"kind": "batchTooLarge", "message": "b"})
        );
        assert_eq!(
            serde_json::to_value(BatchError::MessageTooLarge { message: "m" }).unwrap(),
            json!({"kind": "messageTooLarge", "message": "m"})
        );
        assert_eq!(
            serde_json::to_value(BatchError::MailboxFull { message: "f" }).unwrap(),
            json!({"kind": "mailboxFull", "message": "f"})
        );
        assert_eq!(
            serde_json::to_value(BatchError::Fatal { message: "x".into() }).unwrap(),
            json!({"kind": "fatal", "message": "x"})
        );
    }
    #[test]
    fn burst_of_images_and_interleaved_traffic_preserves_order_and_bounds() {
        let bridge = Bridge::default();
        let (ch, capacity_events) = counting_channel();
        let generation = bridge.open(ch);
        let four_mib_base64 = (4 * 1024 * 1024usize).div_ceil(3) * 4;

        let mut planned: Vec<(String, Value)> = Vec::new();
        for i in 1..=7i64 {
            planned.push((format!("ptr:{i}"), json!({"ty":"mousemove","x":i as f64,"y":2.0})));
            planned.push((format!("key:{i}"), json!({"ty":"keydown","key":format!("k{i}")})));
            planned.push((
                format!("room:{i}"),
                json!({
                    "ty": "documentCall",
                    "requestId": 100 + i,
                    "fn": "room_exchange",
                    "args": ["scope-1", 1, [format!("frame-{i}")]],
                }),
            ));
            planned.push((format!("img:{i}"), image_asset_message(i, four_mib_base64)));
        }

        let mut delivered = Vec::new();
        let mut sequence = 0u32;
        let mut peak_len = 0usize;
        let mut peak_bytes = 0usize;
        let mut backpressure_hits = 0usize;

        let tag_of = |req: Request| -> String {
            match req {
                Request::Mousemove { x, .. } => format!("ptr:{}", x as i64),
                Request::Keydown { key } => format!("key:{}", key.trim_start_matches('k')),
                Request::DocumentCall { request_id, r#fn, .. } if r#fn == "room_exchange" => {
                    format!("room:{}", request_id - 100)
                }
                Request::DocumentCall { request_id, r#fn, .. } if r#fn == "image_asset" => {
                    format!("img:{request_id}")
                }
                other => panic!("unexpected request: {other:?}"),
            }
        };

        for (_, msg) in &planned {
            loop {
                match bridge.enqueue(generation, sequence + 1, vec![msg.clone()]) {
                    Ok(()) => {
                        sequence += 1;
                        let s = bridge.0.lock().unwrap();
                        peak_len = peak_len.max(s.inbox.len());
                        peak_bytes = peak_bytes.max(s.bytes);
                        assert!(s.inbox.len() <= MAX_PENDING);
                        assert!(s.bytes <= MAX_PENDING_BYTES);
                        break;
                    }
                    Err(BatchError::MailboxFull { .. }) => {
                        backpressure_hits += 1;
                        let before = capacity_events.load(Ordering::SeqCst);
                        while capacity_events.load(Ordering::SeqCst) == before {
                            let req = bridge
                                .pop()
                                .expect("mailbox must be non-empty on MailboxFull");
                            delivered.push(tag_of(req));
                        }
                    }
                    Err(other) => panic!("unexpected error during valid burst: {other:?}"),
                }
            }
        }
        while let Some(req) = bridge.pop() {
            delivered.push(tag_of(req));
        }

        assert!(backpressure_hits >= 3, "expected multiple byte-capacity backpressure pauses");
        assert!(peak_bytes <= MAX_PENDING_BYTES);
        assert!(peak_len <= MAX_PENDING);
        let s = bridge.0.lock().unwrap();
        assert_eq!(s.inbox.len(), 0);
        assert_eq!(s.bytes, 0);
        drop(s);

        let expected: Vec<String> = planned.into_iter().map(|(tag, _)| tag).collect();
        assert_eq!(delivered, expected);
    }
}
