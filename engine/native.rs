//! Native hosts feed the same commands as the browser. Live models answer
//! through the host's `live`, in the frame that asked if they are quick; other
//! models' answers arrive later, as query_result commands on its control queue.
use super::*;
use std::{
    rc::Rc,
    sync::OnceLock,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub(crate) fn now_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.
}
pub(crate) const GRAPHICS: &str = "Metal";

pub(crate) fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub(crate) fn instance() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("{}-{}", timestamp(), NEXT.fetch_add(1, Ordering::Relaxed))
}

#[derive(Clone)]
pub(crate) struct Host {
    pub emit: Rc<dyn Fn(Value)>,
    pub live: Rc<dyn Fn() -> Vec<Vec<u8>>>,
}
impl Host {
    pub fn emit(&self, event: Value) {
        (self.emit)(event)
    }
    pub fn collect(&self) -> Vec<(NodeId, u64, bool, Value)> {
        Vec::new()
    }
    /// What the live models answered, as bytes (`query::live`).
    pub fn live(&self) -> Vec<Vec<u8>> {
        (self.live)()
    }
    pub fn trace_input(&self, start: f64) -> Vec<f64> {
        vec![timestamp() as f64 - now_ms(), start]
    }
}

impl Editor {
    pub async fn on_surface(
        instance: Instance,
        surface: Surface<'static>,
        size: [u32; 2],
        dpr: f64,
        emit: impl Fn(Value) + 'static,
        live: impl Fn() -> Vec<Vec<u8>> + 'static,
    ) -> Result<Self, String> {
        let host = Host { emit: Rc::new(emit), live: Rc::new(live) };
        let gpu = panels::Panels::new(host.clone(), instance, surface, size).await?;
        let mut editor = Self::new(host, size, dpr);
        editor.gpu = Some(gpu);
        Ok(editor)
    }
}
