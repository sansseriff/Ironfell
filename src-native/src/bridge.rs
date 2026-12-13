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

/// Capacity errors leave the sequence untouched. The adapter can split
/// the batch or reject one request. Session and protocol errors are fatal.
#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum BatchError {
    Capacity { capacity: &'static str },
    Fatal(String),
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
    pub fn close(&self, generation: u32) {
        let mut s = self.0.lock().unwrap();
        if s.generation == generation {
            s.channel = None;
            s.inbox.clear();
            s.bytes = 0;
        }
    }
    pub fn enqueue(
        &self,
        generation: u32,
        sequence: u32,
        messages: Vec<Value>,
    ) -> Result<(), BatchError> {
        use BatchError::{Capacity, Fatal};
        if messages.len() > MAX_BATCH {
            return Err(Capacity { capacity: "too many control messages" });
        }
        let mut decoded = Vec::with_capacity(messages.len());
        let mut queued_bytes = 0;
        let mut wire = Vec::new();
        for message in messages {
            wire.clear();
            serde_json::to_writer(&mut wire, &message).map_err(|e| Fatal(e.to_string()))?;
            let size = wire.len();
            queued_bytes += size;
            if queued_bytes + 2 + decoded.len() > MAX_BATCH_BYTES {
                return Err(Capacity { capacity: "control batch too large" });
            }
            decoded.push((serde_json::from_value(message).map_err(|e| Fatal(e.to_string()))?, size));
        }
        let mut s = self.0.lock().unwrap();
        if s.channel.is_none() || generation != s.generation {
            return Err(Fatal("stale native session".into()));
        }
        if sequence != s.sequence + 1 {
            return Err(Fatal("out-of-order control batch".into()));
        }
        if s.inbox.len() + decoded.len() > MAX_PENDING || s.bytes + queued_bytes > MAX_PENDING_BYTES
        {
            return Err(Capacity { capacity: "native control mailbox full" });
        }
        s.sequence = sequence;
        s.bytes += queued_bytes;
        s.inbox.extend(decoded);
        Ok(())
    }
    pub fn pop(&self) -> Option<Request> {
        let mut s = self.0.lock().unwrap();
        let (next, bytes) = s.inbox.pop_front()?;
        s.bytes -= bytes;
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
    fn channel() -> Channel<Value> {
        Channel::new(|_| Ok(()))
    }
    #[test]
    fn replacement_rejects_stale_batches_and_disposal() {
        let bridge = Bridge::default();
        let old = bridge.open(channel());
        let current = bridge.open(channel());
        assert!(bridge.enqueue(old, 1, vec![json!({"ty":"command","id":"undo"})]).is_err());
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
        let generation = bridge.open(channel());
        assert!(
            bridge
                .enqueue(
                    generation,
                    1,
                    vec![json!({"ty":"command","id":"undo"}), json!({"ty":"unknown"})]
                )
                .is_err()
        );
        assert!(bridge.pop().is_none());
        assert!(
            bridge
                .enqueue(generation, 1, vec![json!({"ty":"command","id":"undo"}); 257])
                .is_err()
        );
        for sequence in 1..=4 {
            assert!(
                bridge
                    .enqueue(generation, sequence, vec![json!({"ty":"command","id":"undo"}); 256])
                    .is_ok()
            );
        }
        assert!(
            bridge
                .enqueue(generation, 5, vec![json!({"ty":"command","id":"redo"})])
                .is_err()
        );
        for _ in 0..1024 {
            assert!(matches!(bridge.pop(), Some(Request::Command { .. })));
        }
        assert!(
            bridge
                .enqueue(generation, 5, vec![json!({"ty":"command","id":"redo"})])
                .is_ok()
        );
        assert!(bridge.enqueue(generation, 5, vec![]).is_err());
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
        let generation = bridge.open(channel());
        let four_mib_base64 = (4 * 1024 * 1024usize).div_ceil(3) * 4;
        for sequence in 1..=4 {
            assert!(
                bridge
                    .enqueue(generation, sequence, vec![image_asset_message(sequence as i64, four_mib_base64)])
                    .is_ok(),
                "4 MiB PNG base64 transfer {sequence} should fit"
            );
        }
        // Fifth concurrent 4 MiB transfer hits mailbox byte backpressure without advancing sequence.
        let err = bridge
            .enqueue(generation, 5, vec![image_asset_message(5, four_mib_base64)])
            .unwrap_err();
        assert!(matches!(err, BatchError::Capacity { .. }));
        // Popping one item releases its bytes immediately even while three items remain queued.
        assert!(matches!(
            bridge.pop(),
            Some(Request::DocumentCall { request_id: 1, .. })
        ));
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
        assert!(bridge.pop().is_none());
    }
    #[test]
    fn oversize_batch_is_rejected_without_killing_session_or_advancing_sequence() {
        let bridge = Bridge::default();
        let generation = bridge.open(channel());
        assert!(
            bridge
                .enqueue(generation, 1, vec![json!({"ty":"command","id":"undo"})])
                .is_ok()
        );
        // Single request larger than MAX_BATCH_BYTES (e.g. 5 MiB PNG in base64).
        let five_mib_base64 = (5 * 1024 * 1024usize).div_ceil(3) * 4;
        let err = bridge
            .enqueue(generation, 2, vec![image_asset_message(2, five_mib_base64)])
            .unwrap_err();
        assert!(matches!(err, BatchError::Capacity { .. }));
        // Combined batch of two valid 4 MiB PNGs also exceeds MAX_BATCH_BYTES.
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
        assert!(matches!(err, BatchError::Capacity { .. }));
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
}
