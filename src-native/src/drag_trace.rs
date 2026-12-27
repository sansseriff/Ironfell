//! Opt-in drag trace: for each engine tick while recording, its frame time,
//! whether it rendered, and when its drawable reached the display
//! (`MTLDrawable.presentedTime`, through `present_feedback`).
//!
//! Absent unless `IRON_NATIVE_DRAG_TRACE` is set. A self-test script starts and
//! takes it through `native_test`. Times are epoch ms.
use objc2_quartz_core::CACurrentMediaTime;
use serde_json::{Value, json};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};

static ENABLED: AtomicBool = AtomicBool::new(false);
static TRACE: Mutex<Trace> = Mutex::new(Trace { recording: false, ticks: Vec::new(), current: None, offset_ms: 0.0 });

struct Trace {
    recording: bool,
    ticks: Vec<Tick>,
    current: Option<Tick>,
    /// Epoch ms minus `CACurrentMediaTime` ms, taken when recording starts.
    offset_ms: f64,
}

struct Tick {
    /// `CACurrentMediaTime` at the tick's start, which `present_feedback`
    /// reports its frames by.
    start: f64,
    frame_end: f64,
    /// Requests the tick took from the webview's queue.
    popped: u32,
    rendered: bool,
    dragging: bool,
    present: Option<f64>,
    glass: Option<f64>,
}

pub fn install() {
    ENABLED.store(std::env::var_os("IRON_NATIVE_DRAG_TRACE").is_some(), Relaxed);
    TRACE.lock().unwrap().offset_ms = epoch_ms() - CACurrentMediaTime() * 1000.0;
}

fn enabled() -> bool {
    ENABLED.load(Relaxed)
}

fn epoch_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

pub fn begin_tick(start: f64) {
    if !enabled() {
        return;
    }
    let mut t = TRACE.lock().unwrap();
    if t.recording {
        t.current = Some(Tick { start, frame_end: 0.0, popped: 0, rendered: false, dragging: false, present: None, glass: None });
    }
}

pub fn popped() {
    if !enabled() {
        return;
    }
    if let Some(tick) = TRACE.lock().unwrap().current.as_mut() {
        tick.popped += 1;
    }
}

pub fn end_tick(rendered: bool, dragging: bool) {
    if !enabled() {
        return;
    }
    let mut t = TRACE.lock().unwrap();
    if let Some(mut tick) = t.current.take() {
        tick.frame_end = CACurrentMediaTime();
        tick.rendered = rendered;
        tick.dragging = dragging;
        t.ticks.push(tick);
    }
}

/// Frames whose display time arrived (`PresentFeedback::after_frame`).
pub fn presented(results: &[crate::present_feedback::FrameResult]) {
    if !enabled() || results.is_empty() {
        return;
    }
    let mut t = TRACE.lock().unwrap();
    for r in results {
        if let Some(tick) = t.ticks.iter_mut().rev().take(64).find(|k| k.start == r.start) {
            tick.present = Some(r.present);
            tick.glass = Some(r.glass);
        }
    }
}

/// The driver's controls: `start` clears and records, `clock` answers the
/// native epoch ms (for checking the shared clock), `take` returns the ticks
/// so far and clears them, `stop` ends recording.
pub fn control(cmd: &str) -> Result<Value, String> {
    if !enabled() {
        return Err("drag trace disabled: set IRON_NATIVE_DRAG_TRACE".into());
    }
    let mut t = TRACE.lock().unwrap();
    match cmd {
        "start" => {
            t.ticks.clear();
            t.current = None;
            t.offset_ms = epoch_ms() - CACurrentMediaTime() * 1000.0;
            t.recording = true;
            Ok(json!({"offsetMs": t.offset_ms}))
        }
        "clock" => Ok(json!({"now": CACurrentMediaTime() * 1000.0 + t.offset_ms})),
        "stop" => {
            t.recording = false;
            Ok(Value::Null)
        }
        "take" => {
            let off = t.offset_ms;
            let ms = |s: f64| s * 1000.0 + off;
            let ticks: Vec<Value> = std::mem::take(&mut t.ticks)
                .into_iter()
                .map(|k| {
                    json!({
                        "start": ms(k.start),
                        "frameEnd": ms(k.frame_end),
                        "popped": k.popped,
                        "rendered": k.rendered,
                        "dragging": k.dragging,
                        "present": k.present.map(ms),
                        "glass": k.glass.filter(|g| *g > 0.0).map(ms),
                    })
                })
                .collect();
            Ok(json!({"ticks": ticks}))
        }
        _ => Err(format!("unknown drag trace command {cmd}")),
    }
}
