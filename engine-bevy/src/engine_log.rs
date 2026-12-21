//! The engine's log: warnings and errors kept in memory for the app to show
//! (Settings → Developer → Log), not only written to a console nobody reads.
//!
//! Every warning and error the engine logs (`warn!`, `error!`, and `log`
//! crate records from wgpu and the rest) lands in a capped ring, a repeat of
//! the line before folded into it as a count. The shell reads it on request
//! (`engine_log`). On the web this module also replaces Bevy's `LogPlugin`,
//! which installs tracing-wasm: that writes each line to the console with
//! four `%c` styles and adds two performance-timeline entries per line that
//! nothing ever clears (plans/handoff-render.md §11). Here the console gets a
//! plain line, and only when asked (development, `?bevy=debuglog`).
//! Natively Bevy's `LogPlugin` stays (stderr) with the capture layer added.
//!
//! A document's broken bindings are not log lines: they are state, shown as
//! problems (`Store::problem_causes`). The sync logs a cause once, when it
//! appears.

use bevy::log::tracing::{Event, Level, Subscriber, field::Field, field::Visit};
use bevy::log::tracing_subscriber::{Layer, layer::Context};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Lines kept. The ring forgets the oldest; a burst of one repeated line
/// takes one entry.
const CAP: usize = 500;

struct Entry {
    seq: u64,
    /// Milliseconds since the log began, at the line's last repeat.
    at: f64,
    level: Level,
    target: String,
    message: String,
    count: u32,
}

struct Ring {
    entries: VecDeque<Entry>,
    next: u64,
    errors: u64,
    warnings: u64,
}

static RING: Mutex<Ring> = Mutex::new(Ring { entries: VecDeque::new(), next: 1, errors: 0, warnings: 0 });
static START: std::sync::OnceLock<bevy::platform::time::Instant> = std::sync::OnceLock::new();

fn now_ms() -> f64 {
    START.get_or_init(bevy::platform::time::Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// Keep one line. A line equal to the one before it (level, target, words)
/// counts as a repeat of it, so a line logged every frame stays one entry.
pub fn record(level: Level, target: &str, message: String) {
    let at = now_ms();
    let Ok(mut r) = RING.lock() else { return };
    match level {
        Level::ERROR => r.errors += 1,
        Level::WARN => r.warnings += 1,
        _ => {}
    }
    if let Some(last) = r.entries.back_mut()
        && last.level == level
        && last.target == target
        && last.message == message
    {
        last.count += 1;
        last.at = at;
        return;
    }
    let seq = r.next;
    r.next += 1;
    r.entries.push_back(Entry { seq, at, level, target: target.to_owned(), message, count: 1 });
    while r.entries.len() > CAP {
        r.entries.pop_front();
    }
}

/// The lines after `since` (a `seq`; 0 for all kept), oldest first, with the
/// totals since the start and the clock they are timed on.
/// `{"entries": [{seq, at, level, target, message, count}], "last", "errors", "warnings", "now"}`.
pub fn read(since: u64) -> serde_json::Value {
    let Ok(r) = RING.lock() else { return serde_json::json!({"entries": []}) };
    let entries: Vec<serde_json::Value> = r
        .entries
        .iter()
        // A repeat moves an older line's count: send it again.
        .filter(|e| e.seq > since || (e.count > 1 && r.entries.back().is_some_and(|b| b.seq == e.seq)))
        .map(|e| serde_json::json!({"seq": e.seq, "at": e.at, "level": e.level.as_str(), "target": e.target, "message": e.message, "count": e.count}))
        .collect();
    serde_json::json!({"entries": entries, "last": r.next - 1, "errors": r.errors, "warnings": r.warnings, "now": now_ms()})
}

/// Forget every line (the Log's Clear).
pub fn clear() {
    if let Ok(mut r) = RING.lock() {
        r.entries.clear();
        r.errors = 0;
        r.warnings = 0;
    }
}

/// A line's words: its `message` field, then any others as `name=value`.
#[derive(Default)]
struct Words(String);

impl Visit for Words {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write;
        if field.name() == "message" {
            let _ = write!(self.0, "{value:?}");
        } else if !field.name().starts_with("log.") {
            let _ = write!(self.0, "{}{}={value:?}", if self.0.is_empty() { "" } else { " " }, field.name());
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.0.push_str(value);
        } else {
            self.record_debug(field, &value);
        }
    }
}

/// The target a line names: a `log` record's own (`log.target`), else the
/// event's.
fn target_of(event: &Event<'_>) -> String {
    struct Target(Option<String>);
    impl Visit for Target {
        fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
        fn record_str(&mut self, field: &Field, value: &str) {
            if field.name() == "log.target" {
                self.0 = Some(value.to_owned());
            }
        }
    }
    let mut t = Target(None);
    event.record(&mut t);
    t.0.unwrap_or_else(|| event.metadata().target().to_owned())
}

/// Keeps every warning and error in the ring.
pub struct Capture;

impl<S: Subscriber> Layer<S> for Capture {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let level = *event.metadata().level();
        if level > Level::WARN {
            return;
        }
        let mut words = Words::default();
        event.record(&mut words);
        record(level, &target_of(event), words.0);
    }
}

/// For `LogPlugin::custom_layer` (native).
pub fn capture_layer(_: &mut bevy::app::App) -> Option<bevy::log::BoxedLayer> {
    Some(Box::new(Capture))
}

/// Writes each line to the browser's console as one plain string, by level.
#[cfg(target_arch = "wasm32")]
struct Console;

#[cfg(target_arch = "wasm32")]
impl<S: Subscriber> Layer<S> for Console {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let meta = event.metadata();
        let mut words = Words::default();
        event.record(&mut words);
        let origin = match (meta.file(), meta.line()) {
            (Some(f), Some(l)) => format!(" {f}:{l}"),
            _ => String::new(),
        };
        let line = wasm_bindgen::JsValue::from_str(&format!("{}{origin} {}", meta.level(), words.0));
        match *meta.level() {
            Level::ERROR => web_sys::console::error_1(&line),
            Level::WARN => web_sys::console::warn_1(&line),
            Level::INFO => web_sys::console::info_1(&line),
            _ => web_sys::console::debug_1(&line),
        }
    }
}

/// The web's logging, in place of Bevy's `LogPlugin`: Bevy's filter, the
/// ring, and the console when `console` is set. Once per page: a restarted
/// engine in the same worker keeps the first.
#[cfg(target_arch = "wasm32")]
pub fn install_web(filter: &str, console: bool) {
    use bevy::log::tracing_subscriber::{EnvFilter, Registry, layer::SubscriberExt};
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = START.get_or_init(bevy::platform::time::Instant::now);
        let subscriber = Registry::default()
            .with(EnvFilter::builder().parse_lossy(filter))
            .with(Capture)
            .with(console.then_some(Console));
        let _ = tracing_log::LogTracer::init();
        let _ = bevy::log::tracing::subscriber::set_global_default(subscriber);
    });
}

/// Keep a panic's message in the ring before the panic hook already
/// installed (the console's, on the web) runs: the frame wrapper catches a
/// panic, so the engine, and the ring, can outlive it.
pub fn capture_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            record(Level::ERROR, "panic", info.to_string());
            previous(info);
        }));
    });
}
