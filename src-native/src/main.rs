//! Tauri owns the window/event loop; the shared Iron engine owns all product state.
mod agent_host;
mod bridge;
mod display_link;
mod drag_trace;
mod frame_budget;
mod gpu_timing;
mod models;
mod native_input;
mod native_surface;
mod pacing;
mod present_feedback;
mod vsync_clock;
use iron_engine::Editor;
use bridge::{Bridge, Request};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc, sync::Arc};
use tauri::{Manager, RunEvent, ipc::Channel};
thread_local! {static HOST:RefCell<Option<Host>>=const{RefCell::new(None)};}
struct Host {
    app: Editor,
    native: tauri::WebviewWindow,
    bridge: Arc<Bridge>,
    models: Rc<models::Models>,
    driver: display_link::DisplayDriver,
    frames: u64,
    size: [u32; 2],
    shown: bool,
    active: bool,
    last_time: f64,
    surface: native_surface::NativeSurface,
    input: Option<native_input::NativeInput>,
    last_native_sample: Option<std::time::Instant>,
    native_samples: u64,
    native_input_age_ms: f64,
    pacing: pacing::Pacer,
    present: Option<present_feedback::PresentFeedback>,
}
impl Host {
    fn new(
        native: tauri::WebviewWindow,
        bridge: Arc<Bridge>,
        webview: *mut std::ffi::c_void,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let instance = wgpu::Instance::default();
        let (surface, target) = unsafe { native_surface::NativeSurface::new(&instance, webview) }?;
        let (width, height) = surface.sync();
        let size = [width, height];
        let events = bridge.clone();
        let assets = native.app_handle().asset_resolver();
        let script = assets.get("models.js".into()).ok_or("no models.js in this build: bun run native:ui")?;
        let models = Rc::new(models::Models::start(String::from_utf8(script.bytes)?));
        let (asked, answering) = (models.clone(), models.clone());
        let app = pollster::block_on(Editor::on_surface(
            instance, target, size, native.scale_factor()?, move |event| {
                if event["ty"] == "live" {
                    return asked.ask(&event);
                }
                if event["ty"] == "queries" && event["reset"] == true {
                    asked.reset();
                }
                if event["ty"] == "fonts" {
                    for font in event["fonts"].as_array().into_iter().flatten() {
                        if let Some(file) = font["file"].as_str()
                            && let Some(asset) = assets.get(format!("fonts/{file}"))
                        {
                            iron_text::engine().register(asset.bytes);
                        }
                    }
                } else {
                    events.send(event);
                }
            },
            move || answering.take(),
        ))?;
        drag_trace::install();
        let pacing = pacing::install();
        let driver = display_link::DisplayDriver::for_view(surface.view(), pacing.clone())?;
        let input = if std::env::var_os("IRON_NATIVE_JS_POINTER").is_some()
            || std::env::var_os("IRON_NATIVE_CURSOR_TEST").is_some()
        {
            None
        } else {
            Some(native_input::NativeInput::new(surface.view())?)
        };
        let present = present_feedback::PresentFeedback::install(pacing.is_late_fifo());
        Ok(Self {
            app,
            native,
            bridge,
            models,
            driver,
            frames: 0,
            size,
            shown: false,
            active: false,
            last_time: 0.,
            surface,
            input,
            last_native_sample: None,
            native_samples: 0,
            native_input_age_ms: 0.0,
            pacing,
            present,
        })
    }
    fn prepare_session(&mut self) {
        if self.bridge.prepare(self.input.is_some()) {
            self.app.reset_session();
            self.active = true;
            self.shown = false;
            self.surface.set_shown(false);
        }
    }
    fn end_session(&mut self) {
        self.active = false;
        self.surface.set_shown(false);
        self.driver.pause();
    }
    fn wake(&mut self) {
        self.prepare_session();
        if self.active { self.driver.wake(); }
    }
    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            self.driver.pause();
        } else {
            self.wake();
        }
    }
    fn sync_surface(&mut self) -> bool {
        let (width, height) = self.surface.sync();
        if width == 0 || height == 0 {
            return false;
        }
        if self.size != [width, height] {
            if std::env::var_os("IRON_NATIVE_RESIZE_TEST").is_some() {
                println!("IRON_SURFACE_RESIZE {width} {height}");
            }
            self.size = [width, height];
            self.app.resize(self.size);
        }
        true
    }
    fn tick(&mut self, timing: pacing::DisplayTiming) {
        let start = objc2_quartz_core::CACurrentMediaTime();
        if self.native.is_minimized().unwrap_or(false) {
            self.driver.pause();
            return;
        }
        if !self.sync_surface() {
            return;
        }
        self.prepare_session();
        if !self.active { return; }
        self.models.begin();
        drag_trace::begin_tick(start);
        let mut motion = None;
        let mut input_age = None;
        let mut input_received = None;
        if self.input.is_some() {
            if let Some(sample) = native_input::latest() {
                if self.last_native_sample != Some(sample.received) {
                    self.last_native_sample = Some(sample.received);
                    self.native_samples += 1;
                    self.native_input_age_ms = sample.received.elapsed().as_secs_f64() * 1000.0;
                    input_age = Some(self.native_input_age_ms);
                    input_received = Some(
                        objc2_quartz_core::CACurrentMediaTime()
                            - sample.received.elapsed().as_secs_f64(),
                    );
                    let (x, y) = self.surface.pointer(sample.point);
                    self.app.message(Request::Modifiers { m: sample.modifiers });
                    motion = Some((x, y));
                }
            }
        }
        for _ in 0..256 {
            let Some(request) = self.bridge.pop() else { break };
            // The resize self-test counts how often view positions arrive.
            if matches!(request, Request::SetPanelViewport { .. }) && std::env::var_os("IRON_NATIVE_RESIZE_TEST").is_some() {
                println!("IRON_PANEL_VIEWPORT");
            }
            if let Request::Resize { dpr } = request {
                self.app.set_scale_factor(dpr as f64);
                continue;
            }
            if matches!(request, Request::ProbeStats) {
                self.bridge.send(json!({"ty":"probeStats","stats":{
                    "frames":self.frames,
                    "pacing":self.pacing.mode(), "backend":"Metal", "engine":"iron_engine",
                    "pointerSource":if self.input.is_some(){"native"}else{"webview"},
                    "nativePointerSamples":self.native_samples,
                    "nativeInputAgeMs":self.native_input_age_ms,
                    "physicalSize":self.size,
                    "renderedFrames":self.app.presents()
                }}));
                continue;
            }
            // A press carries its own coordinates. Apply the newest AppKit
            // motion while held even if both edges arrive in the same tick.
            if matches!(request, Request::LeftBtUp | Request::MiddleBt { .. })
                && let Some((x, y)) = motion.take()
            {
                self.app.motion(x, y);
            }
            drag_trace::popped();
            let traced = drag_trace::answer_of(&request);
            let reply = self.app.message(request);
            drag_trace::answered(traced, Some(&reply));
            if !reply.is_null() { self.bridge.send(reply); }
        }
        if let Some((x, y)) = motion {
            self.app.motion(x, y);
        }
        self.pacing.begin(timing, start);
        self.pacing.set_frame_clock(&mut self.app, timing);
        let before = self.app.presents();
        if self.app.restless() || self.models.answered() {
            self.app.tick();
        }
        let rendered = self.app.presents() != before;
        if let Some(present) = &mut self.present {
            let step = if self.last_time == 0. { 0. } else { start - self.last_time };
            self.last_time = start;
            let results =
                present.after_frame(start, self.pacing.planned_vsync(timing), step, self.pacing.engaged());
            self.pacing.observe_frames(&results);
            drag_trace::presented(&results);
            present.note_margin(self.pacing.margin_ms());
        }
        let dragging = self.app.dragging();
        self.pacing.set_engaged(dragging);
        drag_trace::end_tick(rendered, dragging);
        self.frames += 1;
        if rendered && !self.shown && self.app.has_views() {
            self.shown = true;
            self.surface.set_shown(true);
            self.bridge.send(json!({"ty":"surfaceShown"}));
            println!("IRON_NATIVE_PRESENTATION {}", self.surface.presentation());
        }
        self.pacing.tick(
            timing,
            self.frames,
            start,
            input_received,
            input_age,
            rendered,
        );
        if self.pacing.should_stop() {
            let _ = self.native.close();
        }
    }
    fn shutdown(self) {
        self.driver.pause();
        self.pacing.save();
    }
}
pub(crate) fn tick(timing: pacing::DisplayTiming) {
    HOST.with(|host| {
        if let Some(host) = host.borrow_mut().as_mut() {
            host.tick(timing);
        }
    });
}
fn end_session(app: &tauri::AppHandle) {
    let _ = app.run_on_main_thread(|| {
        HOST.with(|host| {
            if let Some(host) = host.borrow_mut().as_mut() {
                host.end_session();
            }
        })
    });
}
fn wake(app: &tauri::AppHandle) {
    let _ = app.run_on_main_thread(|| {
        HOST.with(|host| {
            if let Some(host) = host.borrow_mut().as_mut() {
                host.wake();
            }
        })
    });
}
#[tauri::command]
fn open_session(
    app: tauri::AppHandle,
    bridge: tauri::State<'_, Arc<Bridge>>,
    channel: Channel<Value>,
) -> u32 {
    let generation = bridge.open(channel);
    wake(&app);
    generation
}
#[tauri::command]
fn close_session(app: tauri::AppHandle, bridge: tauri::State<'_, Arc<Bridge>>, generation: u32) {
    if bridge.close(generation) {
        end_session(&app);
    }
}
#[tauri::command]
fn send_batch(
    app: tauri::AppHandle,
    bridge: tauri::State<'_, Arc<Bridge>>,
    generation: u32,
    sequence: u32,
    messages: Vec<Value>,
) -> Result<(), bridge::BatchError> {
    bridge.enqueue(generation, sequence, messages)?;
    wake(&app);
    Ok(())
}
#[tauri::command]
fn native_test(
    window: tauri::WebviewWindow,
    action: String,
    report: Option<Value>,
) -> Result<Value, String> {
    if std::env::var_os("IRON_NATIVE_SELF_TEST").is_none() {
        return Err("self-test controls disabled".into());
    }
    match action.as_str() {
        // The drag trace (`drag_trace.rs`): `{cmd: start|clock|take|stop}`.
        "drag_trace" => {
            let cmd = report.as_ref().and_then(|r| r["cmd"].as_str()).ok_or("drag_trace needs {cmd}")?;
            return drag_trace::control(cmd);
        }
        // Ticks whose live models answered in time, and those that went on without.
        "models" => {
            use std::sync::atomic::Ordering::Relaxed;
            return Ok(json!({"inTime": models::IN_TIME.load(Relaxed), "late": models::LATE.load(Relaxed)}));
        }
        // Write a driver's measurement to `IRON_NATIVE_DRAG_TRACE_OUT`.
        "dump" => {
            let path = std::env::var("IRON_NATIVE_DRAG_TRACE_OUT").map_err(|_| "set IRON_NATIVE_DRAG_TRACE_OUT")?;
            std::fs::write(path, serde_json::to_vec(&report).unwrap()).map_err(|e| e.to_string())?
        }
        "phase" => println!("IRON_NATIVE_PHASE {}", report.unwrap_or_default()),
        "report" => println!("IRON_NATIVE_TEST {}", report.unwrap_or_default()),
        "resize" => window
            .set_size(tauri::PhysicalSize::new(1800, 1200))
            .map_err(|e| e.to_string())?,
        // `{w, h}` in logical px: a resize test sweeps the window through sizes.
        "size" => {
            let size = report.as_ref().ok_or("size needs {w, h}")?;
            let (w, h) = (size["w"].as_f64().ok_or("w")?, size["h"].as_f64().ok_or("h")?);
            window.set_size(tauri::LogicalSize::new(w, h)).map_err(|e| e.to_string())?
        }
        "minimize" => window.minimize().map_err(|e| e.to_string())?,
        "restore" => {
            window.unminimize().map_err(|e| e.to_string())?;
            window.set_focus().map_err(|e| e.to_string())?;
        }
        "close" => window.close().map_err(|e| e.to_string())?,
        _ => return Err("unknown self-test action".into()),
    }
    Ok(Value::Null)
}
fn main() {
    models::Models::prepare();
    let mut expose_diagnostic = std::env::var_os("IRON_NATIVE_SELF_TEST").is_some()
        || std::env::var_os("IRON_NATIVE_PACING_TRACE").is_some()
        || std::env::var_os("IRON_NATIVE_LATENCY").is_some();
    let bridge = Arc::new(Bridge::default());
    let setup_bridge = bridge.clone();
    let app = tauri::Builder::default()
        .manage(bridge)
        .invoke_handler(tauri::generate_handler![
            open_session,
            close_session,
            send_batch,
            agent_host::agent_host,
            agent_host::open_external,
            native_test
        ])
        .on_page_load(|webview, payload| {
            // A page load ends the old page's session, whatever it did
            // before going (a reload, back to the scopes page, a crash).
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                webview.state::<Arc<Bridge>>().end();
                end_session(webview.app_handle());
            }
            if std::env::var_os("IRON_NATIVE_SELF_TEST").is_some()
                && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished)
            {
                // The coax drag baseline loads a document from a file the
                // harness names (a disposable copy), before its script runs.
                if let Ok(path) = std::env::var("IRON_NATIVE_COAX_FIXTURE") {
                    let fixture = std::fs::read_to_string(&path).unwrap_or_default();
                    let config = std::env::var("IRON_NATIVE_COAX_CONFIG").unwrap_or_else(|_| "{}".into());
                    let _ = webview.eval(format!(
                        "window.__coaxFixture={};window.__coaxConfig={};",
                        serde_json::to_string(&fixture).unwrap(),
                        config
                    ));
                }
                // A script from a file needs no rebuild: `test/live.js` runs so.
                let named = std::env::var("IRON_NATIVE_SCRIPT").ok();
                let script = if let Some(path) = &named {
                    &std::fs::read_to_string(path).unwrap_or_else(|e| format!("throw Error({:?})", format!("{path}: {e}")))
                } else if std::env::var_os("IRON_NATIVE_COAX_FIXTURE").is_some() {
                    include_str!("../test/coax-drag.js")
                } else if std::env::var_os("IRON_NATIVE_DEMO_TEST").is_some() {
                    include_str!("../test/demo.js")
                } else if std::env::var_os("IRON_NATIVE_AGENT_HOST_TEST").is_some() {
                    include_str!("../test/agent-host.js")
                } else if std::env::var_os("IRON_NATIVE_SURFACE_TEST").is_some() {
                    include_str!("../test/surface.js")
                } else if std::env::var_os("IRON_NATIVE_CHROME_TEST").is_some() {
                    include_str!("../test/chrome.js")
                } else if std::env::var_os("IRON_NATIVE_RESIZE_TEST").is_some() {
                    include_str!("../test/resize.js")
                } else if std::env::var_os("IRON_NATIVE_CURSOR_TEST").is_some() {
                    include_str!("../test/cursors.js")
                } else {
                    include_str!("../test/workspace.js")
                };
                if let Err(error) = webview.eval(script) {
                    eprintln!("IRON_NATIVE_SELF_TEST_EVAL_ERROR {error}");
                }
            }
        })
        .setup(move |app| {
            let data = app.path().app_data_dir()?.join("agent-host");
            app.manage(agent_host::AgentHost::start(data));
            let native = app
                .get_webview_window("main")
                .ok_or("missing native window")?;
            if std::env::var_os("IRON_NATIVE_AGENT_TOKEN").is_some() {
                let mut url = native.url()?;
                if std::env::var_os("IRON_NATIVE_AGENT_TEST").is_some() {
                    url.query_pairs_mut().append_pair("demo", "");
                } else {
                    url.query_pairs_mut().append_pair("scope", "last");
                }
                native.navigate(url)?;
                app.handle().show()?;
                native.set_focus()?;
            }
            // A URL with no scope is the scopes page, which loads no engine
            // (src-ui/route.ts). The workspace and cursor self-tests, like the
            // agent test above, run on an unsaved demo, as web scripts do.
            if std::env::var_os("IRON_NATIVE_SELF_TEST").is_some()
                && std::env::var_os("IRON_NATIVE_AGENT_TOKEN").is_none()
                && std::env::var_os("IRON_NATIVE_LATENCY").is_none()
                && std::env::var_os("IRON_NATIVE_SURFACE_TEST").is_none()
                && std::env::var_os("IRON_NATIVE_START_QUERY").is_none()
            {
                let mut url = native.url()?;
                url.query_pairs_mut().append_pair("demo", "").append_pair("layout", "default");
                native.navigate(url)?;
            }
            // Open a page directly, for screenshots and manual checks:
            // `IRON_NATIVE_START_QUERY='demo'` is the unsaved demo.
            if let Ok(query) = std::env::var("IRON_NATIVE_START_QUERY") {
                let mut url = native.url()?;
                url.set_query(Some(&query));
                native.navigate(url)?;
            }
            // The Latency view in a fixed layout (plans/rendering/latency-view.md):
            // `IRON_NATIVE_LATENCY=solo|panels|full`, as `?latency=` on the web.
            if let Ok(layout) = std::env::var("IRON_NATIVE_LATENCY") {
                let mut url = native.url()?;
                // Unsaved, like the web's `?latency=…&demo`: a measurement
                // neither opens the scopes page nor writes to a stored scope.
                url.query_pairs_mut().append_pair("latency", &layout).append_pair("demo", "");
                native.navigate(url)?;
                let pacing = pacing::pacing_mode();
                native.set_title(&format!("Iron — latency · {layout} · iron_engine / {pacing}"))?;
                // Room for the sweep beside the Model and Inspector views.
                native.set_size(tauri::LogicalSize::new(1600.0, 1000.0))?;
            }
            let owner = native.clone();
            let bridge = setup_bridge.clone();
            native.with_webview(move |webview| {
                let host = Host::new(owner, bridge, webview.inner())
                    .expect("native engine initialization failed");
                HOST.with(|slot| *slot.borrow_mut() = Some(host));
            })?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("native host construction failed");
    app.run_return(move |handle, event| match event {
        RunEvent::MainEventsCleared if expose_diagnostic => {
            let window = HOST.with(|slot| slot.borrow().as_ref().map(|h| h.native.clone()));
            if let Some(window) = window {
                expose_diagnostic = false;
                // Run after window creation/launch, without borrowing HOST
                // across AppKit calls. Off-screen/hidden views do not tick.
                let _ = window.center();
                // The latency probe captures the main display only; with a
                // second display attached, `center` may pick that one.
                if std::env::var_os("IRON_NATIVE_LATENCY").is_some() {
                    if let Ok(Some(monitor)) = window.primary_monitor() {
                        let _ = window.set_position(*monitor.position());
                    }
                }
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
                println!(
                    "IRON_NATIVE_DIAGNOSTIC_WINDOW {}",
                    json!({
                        "visible":window.is_visible().ok(),
                        "minimized":window.is_minimized().ok(),
                        "position":window.outer_position().ok(),
                    })
                );
                HOST.with(|slot| {
                    if let Some(host) = slot.borrow_mut().as_mut() {
                        host.wake();
                    }
                });
            }
        }
        RunEvent::WindowEvent {
            event: tauri::WindowEvent::Resized(size),
            ..
        } => HOST.with(|slot| {
            if let Some(host) = slot.borrow_mut().as_mut() {
                host.resize(size.width, size.height);
            }
        }),
        RunEvent::WindowEvent {
            event: tauri::WindowEvent::Focused(true) | tauri::WindowEvent::Moved(_),
            ..
        } => HOST.with(|slot| {
            if let Some(host) = slot.borrow_mut().as_mut() {
                host.wake();
            }
        }),
        RunEvent::WindowEvent {
            event: tauri::WindowEvent::CloseRequested { .. },
            ..
        }
        | RunEvent::ExitRequested { .. } => HOST.with(|slot| {
            if let Some(host) = slot.borrow_mut().take() {
                host.shutdown();
            }
        }),
        RunEvent::Exit => {
            if let Some(agents) = handle.try_state::<Arc<agent_host::AgentHost>>() {
                agents.stop();
            }
        }
        _ => {}
    });
}
