//! Native hosts feed the same commands as the browser. Code models
//! answer through the host's `live`, in the frame that asked if they are quick;
//! those at a URL later, as query_result commands on its control queue.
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
    pub ask: Rc<dyn Fn(Vec<u8>)>,
    pub live: Rc<dyn Fn() -> Vec<Vec<u8>>>,
    pub feed: Rc<dyn Fn(&str, Option<(u64, &str, Vec<u8>)>) -> bool>,
}
impl Host {
    pub fn emit(&self, event: Value) {
        (self.emit)(event)
    }
    /// What programs are told next (`iron_document::tell`).
    pub fn ask(&self, batch: Vec<u8>) {
        (self.ask)(batch)
    }
    /// What the code models answered, as bytes (`query::live`), waited for a
    /// little if they are at work.
    pub fn live(&self) -> Vec<Vec<u8>> {
        (self.live)()
    }
    /// The number of what a feed is asked, its source and its inputs, or that
    /// it is one no more. False where none can run.
    pub fn feed(&self, node: &str, ask: Option<(u64, &str, Vec<u8>)>) -> bool {
        (self.feed)(node, ask)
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
        ask: impl Fn(Vec<u8>) + 'static,
        live: impl Fn() -> Vec<Vec<u8>> + 'static,
    ) -> Result<Self, String> {
        let host = Host { emit: Rc::new(emit), ask: Rc::new(ask), live: Rc::new(live), feed: Rc::new(|_, _| false) };
        let gpu = panels::Panels::new(host.clone(), instance, surface, size).await?;
        let mut editor = Self::new(host, size, dpr);
        editor.gpu = Some(gpu);
        Ok(editor)
    }

    /// One that draws nowhere, and its document: for tests of the programs
    /// and the engine together.
    pub fn unseen(ask: impl Fn(Vec<u8>) + 'static, live: impl Fn() -> Vec<Vec<u8>> + 'static, feed: impl Fn(&str, Option<(u64, &str, Vec<u8>)>) -> bool + 'static) -> Self {
        Self::new(Host { emit: Rc::new(|_| {}), ask: Rc::new(ask), live: Rc::new(live), feed: Rc::new(feed) }, [800, 600], 1.)
    }
    pub fn document(&mut self) -> &mut iron_document::Store {
        &mut self.doc
    }
}
