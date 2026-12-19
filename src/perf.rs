//! Per-phase CPU timings for the render benchmark (roadmap stage H: measure
//! before culling or caching).
//!
//! A phase is timed with a guard, `let _t = perf::span(Phase::Encode);`, and
//! each completed span is one sample. Samples go to one process-wide table so
//! main-world and render-world systems report to the same place (on wasm both
//! run on the worker thread). `document_timings` reads the table as JSON, and
//! `__iron.timings(reset)` from the shell.
//!
//! The cost is two clock reads and a push per span, a handful of spans per
//! frame, so it is always on.

use bevy::platform::time::Instant;
use std::sync::Mutex;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// `sync_document`: apply queued transactions and reconcile entities.
    Sync,
    /// `sync_document` after the tools, with only previews to drain: rewrite
    /// entities a drag moved, in-frame.
    GestureReconcile,
    /// `render_document_layer`: walk every 2D view's nodes into display lists.
    DisplayList,
    /// `extract_layers`: copy changed display lists into the render world.
    Extract,
    /// `prepare_scene`: encode changed views' display lists into retained scenes
    /// (flatten, tile and strip on the CPU).
    Encode,
    /// `prepare_scene` for editor-feedback views ([`crate::vector::Overlay`]):
    /// hover, selection and grips, encoded apart from content.
    OverlayEncode,
    /// `render_scene`: submit each changed view's scene to the GPU.
    Render,
    /// `prepare_scene`: encode cold chunks into raster tiles
    /// (`vector::raster`), apart from [`Phase::Encode`].
    Bake,
    /// `pick_document_2d_system`: hit-test the pointer against a 2D view,
    /// every frame the pointer is over one.
    Pick,
    /// Rebuild a cached selection/hover box and grip eligibility. Idle frames
    /// reuse it; excludes drawing the small overlay command list.
    OverlayGeometry,
    /// Independent resolved bounds/index update, including hidden compositions.
    Bounds,
    /// Bevy's transform propagation (`TransformSystems::Propagate`), timed
    /// from outside the set; every frame, idle ones included.
    Propagate,
    /// A Bevy-side producer's step and publish (`document_bridge::gas`),
    /// only while it runs.
    Produce,
    /// `Store::pointer_action`: a document's own `drag` or `wheel` action
    /// (reactivity.md §5.2), its previewed writes and what they settle,
    /// repeats re-expanding included.
    Action,
    /// `Store::advance` (`document_bridge::motion`): glides, machines,
    /// traces, accumulators, queries, presence and the playhead, and the
    /// gate that pauses hidden compositions. Every frame.
    Advance,
    /// `motion::collect` (bitter-lesson BL-11 step 3): waiting inside the
    /// frame for code models' answers, and taking them. Only frames with a
    /// code model's request out.
    KernelWait,
    /// One whole frame on the worker (`WorkerApp::frame`), main world and,
    /// when it renders, extraction and rendering. CPU only: the GPU's share
    /// shows in frames per second.
    Frame,
    /// Whole frames in which some view, content or overlay, re-encoded: the
    /// cost of a change.
    ChangedFrame,
}

impl Phase {
    const ALL: [Phase; 18] = [
        Phase::Sync,
        Phase::GestureReconcile,
        Phase::DisplayList,
        Phase::Extract,
        Phase::Encode,
        Phase::OverlayEncode,
        Phase::Render,
        Phase::Bake,
        Phase::Pick,
        Phase::OverlayGeometry,
        Phase::Bounds,
        Phase::Propagate,
        Phase::Produce,
        Phase::Action,
        Phase::Advance,
        Phase::KernelWait,
        Phase::Frame,
        Phase::ChangedFrame,
    ];

    fn name(self) -> &'static str {
        match self {
            Phase::Sync => "sync",
            Phase::GestureReconcile => "gesture_reconcile",
            Phase::DisplayList => "display_list",
            Phase::Extract => "extract",
            Phase::Encode => "encode",
            Phase::OverlayEncode => "overlay_encode",
            Phase::Render => "render",
            Phase::Bake => "bake",
            Phase::Pick => "pick",
            Phase::OverlayGeometry => "overlay_geometry",
            Phase::Bounds => "bounds",
            Phase::Propagate => "propagate",
            Phase::Produce => "produce",
            Phase::Action => "action",
            Phase::Advance => "advance",
            Phase::KernelWait => "kernel_wait",
            Phase::Frame => "frame",
            Phase::ChangedFrame => "changed_frame",
        }
    }
}

/// Samples kept per phase: two minutes at 60 fps, enough for any scenario.
const CAP: usize = 7200;

struct Table {
    samples: [Vec<f32>; Phase::ALL.len()],
    bounds_updated: u32,
    pick_candidates: u32,
    /// Whether a view encoded during the current frame.
    encoded: bool,
    /// The largest encode since the last reset: commands emitted, and the
    /// layers that encode culled.
    commands: u32,
    culled: u32,
    /// Nodes drawn by the last display-list walk.
    drawn: u32,
}

static TABLE: Mutex<Table> = Mutex::new(Table { samples: [const { Vec::new() }; Phase::ALL.len()], encoded: false, commands: 0, culled: 0, drawn: 0, bounds_updated: 0, pick_candidates: 0 });

pub fn set_bounds_updates(n: u32) { if let Ok(mut t) = TABLE.lock() { t.bounds_updated = t.bounds_updated.max(n); } }
pub fn set_pick_candidates(n: u32) { if let Ok(mut t) = TABLE.lock() { t.pick_candidates = t.pick_candidates.max(n); } }

pub struct Span {
    phase: Phase,
    start: Instant,
}

pub fn span(phase: Phase) -> Span {
    Span { phase, start: Instant::now() }
}

impl Span {
    /// Drop without recording: the phase turned out to have nothing to do,
    /// and an idle frame's near-zero sample would hide the real cost.
    pub fn discard(self) {
        std::mem::forget(self);
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        let ms = self.start.elapsed().as_secs_f32() * 1000.0;
        if let Ok(mut t) = TABLE.lock() {
            push(&mut t, self.phase, ms);
        }
    }
}

/// Record one sample measured by hand, for a phase whose work is split
/// between callers a guard cannot separate. An encode of either kind makes
/// the frame a changed frame.
pub fn record(phase: Phase, ms: f32) {
    if let Ok(mut t) = TABLE.lock() {
        push(&mut t, phase, ms);
        if matches!(phase, Phase::Encode | Phase::OverlayEncode) {
            t.encoded = true;
        }
    }
}

fn push(t: &mut Table, phase: Phase, ms: f32) {
    let v = &mut t.samples[phase as usize];
    if v.len() < CAP {
        v.push(ms);
    }
}

/// Close a frame begun at `start`: record it as a frame, and as a changed
/// frame if a view encoded during it.
pub fn end_frame(start: Instant) {
    let ms = start.elapsed().as_secs_f32() * 1000.0;
    if let Ok(mut t) = TABLE.lock() {
        push(&mut t, Phase::Frame, ms);
        if std::mem::take(&mut t.encoded) {
            push(&mut t, Phase::ChangedFrame, ms);
        }
    }
}

/// Per-schedule samples: each main-world schedule (`First`, `PreUpdate`,
/// …) and the render sub-app's extract and update, every frame they run.
/// Keyed by name; a handful of entries, so a linear scan.
static SCHEDULES: Mutex<Vec<(String, Vec<f32>)>> = Mutex::new(Vec::new());

/// Record a main-world schedule's run that began at `start`.
pub fn schedule(label: bevy::ecs::schedule::InternedScheduleLabel, start: Instant) {
    let ms = start.elapsed().as_secs_f32() * 1000.0;
    record_schedule(|| format!("{label:?}"), ms);
}

/// Record a named step of the frame that began at `start`.
pub fn schedule_named(name: &'static str, start: Instant) {
    let ms = start.elapsed().as_secs_f32() * 1000.0;
    record_schedule(|| name.to_string(), ms);
}

fn record_schedule(name: impl Fn() -> String, ms: f32) {
    let Ok(mut s) = SCHEDULES.lock() else { return };
    let key = name();
    match s.iter_mut().find(|(k, _)| *k == key) {
        Some((_, v)) => {
            if v.len() < CAP {
                v.push(ms)
            }
        }
        None => s.push((key, vec![ms])),
    }
}

pub fn set_encode_counts(commands: u32, culled: u32) {
    if let Ok(mut t) = TABLE.lock() {
        t.encoded = true;
        if commands >= t.commands {
            t.commands = commands;
            t.culled = culled;
        }
    }
}

pub fn set_drawn(drawn: u32) {
    if let Ok(mut t) = TABLE.lock() {
        t.drawn = drawn;
    }
}

/// Every phase's sample count, total, p50, p95 and max in milliseconds, plus
/// the last encode's command and cull counts. `reset` clears the samples
/// after reading, so a scenario reads only its own frames.
pub fn report(reset: bool) -> serde_json::Value {
    let Ok(mut t) = TABLE.lock() else { return serde_json::json!({"error": "timings unavailable"}) };
    let mut phases = serde_json::Map::new();
    for p in Phase::ALL {
        let v = &mut t.samples[p as usize];
        let mut sorted = v.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let pct = |q: f32| sorted.get(((sorted.len() as f32 * q) as usize).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0.0);
        let round = |x: f32| (x as f64 * 100.0).round() / 100.0;
        phases.insert(
            p.name().into(),
            serde_json::json!({
                "n": sorted.len(),
                "total": round(sorted.iter().sum()),
                "p50": round(pct(0.5)),
                "p95": round(pct(0.95)),
                "p99": round(pct(0.99)),
                "max": round(sorted.last().copied().unwrap_or(0.0)),
            }),
        );
        if reset {
            v.clear();
        }
    }
    let mut schedules = serde_json::Map::new();
    if let Ok(mut s) = SCHEDULES.lock() {
        for (k, v) in s.iter_mut() {
            let mut sorted = v.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let pct = |q: f32| sorted.get(((sorted.len() as f32 * q) as usize).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0.0);
            let round = |x: f32| (x as f64 * 1000.0).round() / 1000.0;
            let n = sorted.len().max(1) as f32;
            schedules.insert(k.clone(), serde_json::json!({"n": sorted.len(), "mean": round(sorted.iter().sum::<f32>() / n), "p50": round(pct(0.5)), "p95": round(pct(0.95)), "p99": round(pct(0.99)), "max": round(sorted.last().copied().unwrap_or(0.0))}));
            if reset {
                v.clear();
            }
        }
    }
    let systems: serde_json::Map<String, serde_json::Value> = SYSTEMS.lock().map(|s| s.iter().map(|(k, n)| (k.clone(), (*n).into())).collect()).unwrap_or_default();
    let out = serde_json::json!({ "phases": phases, "schedules": schedules, "systems": systems, "commands": t.commands, "culled": t.culled, "drawn": t.drawn, "bounds_updated": t.bounds_updated, "pick_candidates": t.pick_candidates });
    if reset {
        t.commands = 0;
        t.culled = 0;
        t.bounds_updated = 0;
        t.pick_candidates = 0;
    }
    out
}

/// Times the render schedule's system sets (`RenderSystems`, in the order
/// Bevy chains them) with marker systems between them, into the same table
/// as the schedules (`render/<set>`), and counts each schedule's systems once
/// (`systems`). Systems in no set run wherever the executor puts them, so a
/// set's time can include a few of those. Single-threaded on the web, where
/// the markers' order is the order things ran.
pub struct PerfPlugin;

#[derive(bevy::prelude::Resource)]
struct SetClock(Instant);

static SYSTEMS: Mutex<Vec<(String, usize)>> = Mutex::new(Vec::new());

impl bevy::prelude::Plugin for PerfPlugin {
    fn build(&self, app: &mut bevy::prelude::App) {
        use bevy::prelude::IntoScheduleConfigs;
        use bevy::render::{Render, RenderApp, RenderSystems as S};
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.insert_resource(SetClock(Instant::now()));
        let sets = [
            ("ExtractCommands", S::ExtractCommands),
            ("PrepareMeshes", S::PrepareMeshes),
            ("CreateViews", S::CreateViews),
            ("Specialize", S::Specialize),
            ("PrepareViews", S::PrepareViews),
            ("Queue", S::Queue),
            ("PhaseSort", S::PhaseSort),
            ("Prepare", S::Prepare),
            ("Render", S::Render),
            ("Cleanup", S::Cleanup),
            ("PostCleanup", S::PostCleanup),
        ];
        render.add_systems(Render, (|mut c: bevy::prelude::ResMut<SetClock>| c.0 = Instant::now()).before(S::ExtractCommands));
        for (i, (name, set)) in sets.iter().enumerate() {
            let name: &'static str = name;
            let mark = move |mut c: bevy::prelude::ResMut<SetClock>| {
                let now = Instant::now();
                record_schedule(|| format!("render/{name}"), (now - c.0).as_secs_f32() * 1000.0);
                c.0 = now;
            };
            match sets.get(i + 1) {
                Some((_, next)) => render.add_systems(Render, mark.after(set.clone()).before(next.clone())),
                None => render.add_systems(Render, mark.after(set.clone())),
            };
        }
    }
}

/// Count every schedule's systems, main world and render world, once they
/// have been initialised (after the first frames).
pub fn count_systems(app: &mut bevy::prelude::App) {
    let mut out = Vec::new();
    let mut count = |world: &bevy::prelude::World, prefix: &str| {
        if let Some(s) = world.get_resource::<bevy::ecs::schedule::Schedules>() {
            for (label, schedule) in s.iter() {
                out.push((format!("{prefix}{label:?}"), schedule.systems_len()));
            }
        }
    };
    count(app.world(), "");
    if let Some(render) = app.get_sub_app(bevy::render::RenderApp) {
        count(render.world(), "render/");
    }
    if let Ok(mut s) = SYSTEMS.lock() {
        *s = out;
    }
}
