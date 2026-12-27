//! Browser bindings. One editor per canvas, owned by its worker.
use super::*;
use std::{cell::RefCell, collections::BTreeMap};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=performance, js_name=now)]
    pub(crate) fn now_ms() -> f64;
    #[wasm_bindgen(js_namespace=rustBridge)]
    fn send_event_from_worker(event: String);
    #[wasm_bindgen(js_namespace=rustBridge)]
    fn ask_live(batch: Vec<u8>);
    #[wasm_bindgen(js_namespace=rustBridge)]
    fn take_live() -> Vec<js_sys::Uint8Array>;
    #[wasm_bindgen(js_namespace=rustBridge)]
    fn tell_feed(node: &str, seq: f64, source: &str, inputs: Vec<u8>);
    #[wasm_bindgen(js_namespace=rustBridge)]
    fn end_feed(node: &str);
    #[wasm_bindgen(js_namespace=rustBridge)]
    fn trace_input() -> Vec<f64>;
}

pub(crate) const GRAPHICS: &str = "webgpu";

pub(crate) fn timestamp() -> u64 {
    js_sys::Date::now() as u64
}
pub(crate) fn instance() -> String {
    js_sys::Math::random().to_string()
}

#[derive(Clone)]
pub(crate) struct Host;
impl Host {
    pub fn emit(&self, event: Value) {
        send_event_from_worker(event.to_string());
    }
    /// What programs are told next (`iron_document::tell`).
    pub fn ask(&self, batch: Vec<u8>) {
        ask_live(batch);
    }
    /// What the code models answered, as bytes (`query::live`), waited for a
    /// little if they are at work.
    pub fn live(&self) -> Vec<Vec<u8>> {
        take_live().iter().map(|a| a.to_vec()).collect()
    }
    /// The number of what a feed is asked, its source and its inputs, or that
    /// it is one no more. False where none can run.
    pub fn feed(&self, node: &str, ask: Option<(u64, &str, Vec<u8>)>) -> bool {
        match ask {
            Some((seq, source, inputs)) => tell_feed(node, seq as f64, source, inputs),
            None => end_feed(node),
        }
        true
    }
    pub fn trace_input(&self, _start: f64) -> Vec<f64> {
        trace_input()
    }
}

thread_local! {
 static APPS:RefCell<BTreeMap<u64,Editor>>=const{RefCell::new(BTreeMap::new())};
 static NEXT:std::cell::Cell<u64>=const{std::cell::Cell::new(1)};
}
fn with<T>(id: u64, f: impl FnOnce(&mut Editor) -> T) -> T {
    APPS.with_borrow_mut(|apps| f(apps.get_mut(&id).expect("released editor")))
}
#[wasm_bindgen]
pub fn init_retained_app_with_canvas(
    canvas: web_sys::OffscreenCanvas,
    dpr: f32,
) -> u64 {
    console_error_panic_hook::set_once();
    let id = NEXT.with(|n| n.replace(n.get() + 1));
    APPS.with_borrow_mut(|apps| {
        apps.insert(
            id,
            Editor::new(Host, [canvas.width(), canvas.height()], dpr as f64),
        )
    });
    wasm_bindgen_futures::spawn_local(async move {
        let size = [canvas.width(), canvas.height()];
        let instance = Instance::default();
        let result = async {
            let surface = instance
                .create_surface(SurfaceTarget::OffscreenCanvas(canvas))
                .map_err(|e| e.to_string())?;
            panels::Panels::new(Host, instance, surface, size).await
        }
        .await;
        match result {
            Ok(gpu) => APPS.with_borrow_mut(|apps| {
                if let Some(app) = apps.get_mut(&id) {
                    app.gpu = Some(gpu);
                    app.changed = true;
                }
            }),
            Err(e) => {
                Host.emit(json!({"ty":"renderLost","kind":"webgpu","error":format!("{e:?}")}))
            }
        }
    });
    id
}
#[wasm_bindgen]
pub fn is_preparation_completed(id: u64) -> u32 {
    with(id, |e| e.gpu.is_some() as u32)
}
#[wasm_bindgen]
pub fn release_app(id: u64) {
    APPS.with_borrow_mut(|apps| apps.remove(&id));
}
#[wasm_bindgen]
pub fn enter_frame(id: u64) {
    with(id, Editor::tick)
}
#[wasm_bindgen]
pub fn enter_frame_with_mouse(id: u64, x: f32, y: f32, moved: bool) {
    with(id, |e| {
        if moved {
            e.motion(x, y);
        }
        e.tick()
    })
}
#[wasm_bindgen]
pub fn mouse_move(id: u64, x: f32, y: f32) {
    with(id, |e| e.motion(x, y))
}
#[wasm_bindgen]
pub fn resize(id: u64, w: u32, h: u32) {
    with(id, |e| e.resize([w, h]))
}
#[wasm_bindgen]
pub fn set_scale_factor(id: u64, dpr: f64) {
    with(id, |e| e.set_scale_factor(dpr))
}
#[wasm_bindgen]
pub fn set_frame_time(id: u64, ahead: f64) {
    with(id, |e| e.set_frame_time(ahead))
}
#[wasm_bindgen]
pub fn register_font(bytes: Vec<u8>) -> String {
    let names = iron_text::engine().register(bytes);
    APPS.with_borrow_mut(|apps| {
        for e in apps.values_mut() {
            e.fonts_changed();
        }
    });
    names.join(", ")
}
#[wasm_bindgen]
pub fn engine_message(id: u64, message: &str) -> Result<String, JsValue> {
    let request = serde_json::from_str(message).map_err(|e| e.to_string())?;
    Ok(with(id, |e| e.message(request)).to_string())
}
#[wasm_bindgen]
pub fn document_call(id: u64, name: &str, args_json: &str) -> Result<String, JsValue> {
    let args: Vec<Value> = serde_json::from_str(args_json).map_err(|e| e.to_string())?;
    Ok(with(id, |e| e.dispatch(name, &args))?)
}

/// A feed's next frame, before the tick that shows it. False: it is not taken.
#[wasm_bindgen]
pub fn take_frame(id: u64, node: &str, seq: f64, bytes: &[u8]) -> bool {
    with(id, |e| e.take_frame(node, seq as u64, bytes))
}

#[wasm_bindgen]
pub fn needs_frame(id: u64) -> bool {
    with(id, |e| e.restless())
}
