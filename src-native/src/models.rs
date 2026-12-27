//! The live models (`code:js`) in macOS's JavaScript engine, on a thread of
//! their own (plans/specs/one-graph.md, `OG-4`). The main thread asks and may
//! wait for the answer in the frame that asked, as the web's engine does.
//!
//! The script is the web's own two sides of the model worker
//! (`src-ui/runtime/native_models.ts`), each in a context of its own. A model
//! that never ends is stopped and its context replaced.
//!
//! **Speed needs a signature:** without the `allow-jit` entitlement macOS
//! only interprets JavaScript, about 20 times slower. The build scripts sign.
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    ffi::{CString, c_char, c_void},
    ptr::{null, null_mut},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicI32, AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

/// How far into a tick the main thread may wait (the web's `KERNEL_WAIT_MS`).
const WAIT: Duration = Duration::from_millis(8);
/// A function still running at two looks this far apart never ends.
const LOOK_S: f64 = 0.25;
/// And how long what is no model's own.
const NOBODY_S: f64 = 10.;

/// For the tests: how many ticks had their answer in time, and how many went on without.
pub static IN_TIME: AtomicU32 = AtomicU32::new(0);
pub static LATE: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct Desk {
    asks: Vec<String>,
    answers: Vec<Vec<u8>>,
    /// Something asked is not answered yet.
    busy: bool,
    /// Counts the documents: an answer about an older one is dropped.
    document: u64,
    closed: bool,
}
#[derive(Default)]
struct Shared {
    desk: Mutex<Desk>,
    asked: Condvar,
    answered: Condvar,
}
impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The main thread's side.
pub struct Models {
    shared: Arc<Shared>,
    until: Cell<Instant>,
}
impl Models {
    /// Before any other thread starts: makes compiled JavaScript check
    /// whether it is to stop. Without it an endless loop cannot be.
    pub fn prepare() {
        unsafe { std::env::set_var("JSC_usePollingTraps", "1") };
    }
    pub fn start(script: String) -> Self {
        let shared = Arc::<Shared>::default();
        let theirs = shared.clone();
        std::thread::Builder::new()
            .name("models".into())
            .stack_size(8 << 20)
            .spawn(move || work(&theirs, &script))
            .expect("a thread for the models");
        Self { shared, until: Cell::new(Instant::now()) }
    }
    /// A tick begins: what it asks may be waited for.
    pub fn begin(&self) {
        self.until.set(Instant::now() + WAIT);
    }
    /// The engine's `live` event.
    pub fn ask(&self, event: &Value) {
        let mut desk = self.shared.desk();
        desk.asks.push(event.to_string());
        desk.busy = true;
        self.shared.asked.notify_one();
    }
    /// The document was replaced: everything about the old one is forgotten.
    pub fn reset(&self) {
        let mut desk = self.shared.desk();
        desk.asks.clear();
        desk.answers.clear();
        desk.document += 1;
        desk.busy = false;
        self.shared.asked.notify_one();
    }
    /// Answers came after the tick that asked had stopped waiting.
    pub fn answered(&self) -> bool {
        !self.shared.desk().answers.is_empty()
    }
    /// The answers, in order, waited for until the tick's time is up.
    pub fn take(&self) -> Vec<Vec<u8>> {
        let mut desk = self.shared.desk();
        let asked = desk.busy;
        while desk.busy {
            let left = self.until.get().saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            desk = self.shared.answered.wait_timeout(desk, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        if asked {
            if desk.busy { &LATE } else { &IN_TIME }.fetch_add(1, Relaxed);
        }
        std::mem::take(&mut desk.answers)
    }
}
impl Drop for Models {
    fn drop(&mut self) {
        self.shared.desk().closed = true;
        self.shared.asked.notify_one();
    }
}

fn work(shared: &Shared, script: &str) {
    // The main thread waits for this one, so it runs as urgently.
    unsafe { pthread_set_qos_class_self_np(0x21, 0) };
    let mut js = Js::new(script);
    let mut document = 0;
    loop {
        let (asks, now) = {
            let mut desk = shared.desk();
            while desk.asks.is_empty() && desk.document == document && !desk.closed {
                desk = shared.asked.wait(desk).unwrap_or_else(|e| e.into_inner());
            }
            if desk.closed {
                return;
            }
            (std::mem::take(&mut desk.asks), desk.document)
        };
        if now != document {
            document = now;
            js.reset();
        }
        for ask in &asks {
            js.ask(ask);
        }
        js.turn();
        let answers = ANSWERS.take();
        let mut desk = shared.desk();
        if desk.document == document {
            desk.answers.extend(answers);
            desk.busy = !desk.asks.is_empty();
            shared.answered.notify_one();
        }
    }
}

thread_local! {
    static ANSWERS: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}
/// Whose function runs, and how many have begun: JavaScript writes it, and
/// the look at a slow run reads it.
struct Watch {
    beats: [AtomicI32; 2],
    seen: [Cell<i32>; 2],
    /// For how many looks nothing has moved.
    still: Cell<u32>,
    stopped: Cell<bool>,
    group: Ref,
}

/// The two contexts: the runner, and the models it runs.
struct Js {
    script: String,
    watch: Box<Watch>,
    runner: Ref,
    models: Ref,
}
impl Js {
    fn new(script: &str) -> Self {
        let group = unsafe { JSContextGroupCreate() };
        let watch = Box::new(Watch { beats: Default::default(), seen: Default::default(), still: Cell::new(0), stopped: Cell::new(false), group });
        let mut js = Js { script: script.into(), watch, runner: null(), models: null() };
        js.runner = js.context("asRunner");
        js.renew();
        js
    }
    fn context(&self, side: &str) -> Ref {
        unsafe {
            let cx = JSGlobalContextCreateInGroup(self.watch.group, null());
            let beats = self.watch.beats.as_ptr() as *mut c_void;
            // Int32Array over our own memory, which outlives every context.
            set(cx, "beats", JSObjectMakeTypedArrayWithBytesNoCopy(cx, 2, beats, 8, None, null_mut(), null_mut()));
            set(cx, "answer", function(cx, "answer", answer));
            set(cx, "cssColour", function(cx, "cssColour", css_colour));
            let script = text(&self.script);
            let mut threw = null();
            JSEvaluateScript(cx, script, null(), null(), 0, &mut threw);
            JSStringRelease(script);
            if !threw.is_null() {
                eprintln!("IRON_MODELS the script failed: {}", said(cx, threw));
            }
            if let Err(why) = self.call(cx, side, None) {
                eprintln!("IRON_MODELS {side}: {why}");
            }
            cx
        }
    }
    /// New models, for the runner to run.
    fn renew(&mut self) {
        let new = self.context("asModels");
        let old = std::mem::replace(&mut self.models, new);
        unsafe {
            set(self.runner, "models", JSContextGetGlobalObject(self.models));
            if !old.is_null() {
                JSGlobalContextRelease(old);
            }
        }
    }
    fn reset(&mut self) {
        self.tell("reset", None);
        self.renew();
    }
    fn ask(&self, event: &str) {
        self.tell("ask", Some(event));
    }
    /// Run what was asked, until every model has answered or failed.
    fn turn(&mut self) {
        while let Err(why) = self.call(self.runner, "turn", None) {
            let told = if self.watch.stopped.take() { self.tell("stuck", None) } else { self.tell("crashed", Some(&why)) };
            if !told {
                break;
            }
            self.renew();
        }
    }
    /// False if the runner itself failed.
    fn tell(&self, name: &str, with: Option<&str>) -> bool {
        self.call(self.runner, name, with).map_err(|why| eprintln!("IRON_MODELS {name}: {why}")).is_ok()
    }
    fn call(&self, cx: Ref, name: &str, with: Option<&str>) -> Result<(), String> {
        for (seen, beat) in self.watch.seen.iter().zip(&self.watch.beats) {
            seen.set(beat.load(Relaxed));
        }
        self.watch.still.set(0);
        unsafe {
            watch(&self.watch);
            let key = text(name);
            let f = JSObjectGetProperty(cx, JSContextGetGlobalObject(cx), key, null_mut());
            JSStringRelease(key);
            let args = with.map(|s| {
                let s = text(s);
                let v = JSValueMakeString(cx, s);
                JSStringRelease(s);
                v
            });
            let mut threw = null();
            JSObjectCallAsFunction(cx, f, null(), args.is_some() as usize, args.as_slice().as_ptr(), &mut threw);
            if threw.is_null() { Ok(()) } else { Err(said(cx, threw)) }
        }
    }
}
impl Drop for Js {
    fn drop(&mut self) {
        unsafe {
            JSGlobalContextRelease(self.models);
            JSGlobalContextRelease(self.runner);
            JSContextGroupRelease(self.watch.group);
        }
    }
}

/// Look again after `LOOK_S`: JavaScriptCore forgets the limit once it asked.
unsafe fn watch(w: &Watch) {
    unsafe { JSContextGroupSetExecutionTimeLimit(w.group, LOOK_S, look, w as *const _ as *mut c_void) };
}
/// Whether to stop what runs: the same function of the same model as last
/// time, or for `NOBODY_S` what is no model's own.
extern "C" fn look(_: Ref, w: *mut c_void) -> bool {
    let w = unsafe { &*(w as *const Watch) };
    let now = [0, 1].map(|i| w.beats[i].load(Relaxed));
    let was = [0, 1].map(|i| w.seen[i].replace(now[i]));
    w.still.set(if now == was { w.still.get() + 1 } else { 0 });
    let stop = w.still.get() as f64 * LOOK_S >= if now[0] != 0 { LOOK_S } else { NOBODY_S };
    w.stopped.set(stop);
    if !stop {
        unsafe { watch(w) };
    }
    stop
}
extern "C" fn answer(cx: Ref, _: Ref, _: Ref, n: usize, args: *const Ref, _: *mut Ref) -> Ref {
    unsafe {
        if n > 0 {
            let bytes = *args;
            let len = JSObjectGetTypedArrayByteLength(cx, bytes, null_mut());
            let offset = JSObjectGetTypedArrayByteOffset(cx, bytes, null_mut());
            // Last: the pointer is good only until the next call into JavaScriptCore.
            let at = JSObjectGetTypedArrayBytesPtr(cx, bytes, null_mut()) as *const u8;
            if !at.is_null() && len > 0 {
                let from = at.add(offset);
                ANSWERS.with_borrow_mut(|a| a.push(std::slice::from_raw_parts(from, len).to_vec()));
            }
        }
        JSValueMakeUndefined(cx)
    }
}
/// Any CSS colour as `#rrggbbaa`, which the web asks a canvas for.
extern "C" fn css_colour(cx: Ref, _: Ref, _: Ref, n: usize, args: *const Ref, _: *mut Ref) -> Ref {
    unsafe {
        let named = if n > 0 { said(cx, *args) } else { String::new() };
        let Ok(colour) = peniko::color::parse_color(&named) else { return JSValueMakeUndefined(cx) };
        let c = colour.to_alpha_color::<peniko::color::Srgb>().to_rgba8();
        let hex = text(&format!("#{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a));
        let v = JSValueMakeString(cx, hex);
        JSStringRelease(hex);
        v
    }
}

unsafe fn text(s: &str) -> Ref {
    let s = CString::new(s).unwrap_or_default();
    unsafe { JSStringCreateWithUTF8CString(s.as_ptr()) }
}
unsafe fn said(cx: Ref, v: Ref) -> String {
    unsafe {
        let s = JSValueToStringCopy(cx, v, null_mut());
        if s.is_null() {
            return "no text".into();
        }
        let mut bytes = vec![0u8; JSStringGetMaximumUTF8CStringSize(s)];
        let n = JSStringGetUTF8CString(s, bytes.as_mut_ptr() as *mut c_char, bytes.len());
        JSStringRelease(s);
        String::from_utf8_lossy(&bytes[..n.saturating_sub(1)]).into_owned()
    }
}
unsafe fn set(cx: Ref, name: &str, v: Ref) {
    unsafe {
        let name = text(name);
        JSObjectSetProperty(cx, JSContextGetGlobalObject(cx), name, v, 0, null_mut());
        JSStringRelease(name);
    }
}
unsafe fn function(cx: Ref, name: &str, f: Function) -> Ref {
    unsafe {
        let name = text(name);
        let made = JSObjectMakeFunctionWithCallback(cx, name, f);
        JSStringRelease(name);
        made
    }
}

/// Any of JavaScriptCore's opaque pointers.
type Ref = *const c_void;
type Function = extern "C" fn(Ref, Ref, Ref, usize, *const Ref, *mut Ref) -> Ref;
#[link(name = "JavaScriptCore", kind = "framework")]
unsafe extern "C" {
    fn JSContextGroupCreate() -> Ref;
    fn JSContextGroupRelease(group: Ref);
    fn JSGlobalContextCreateInGroup(group: Ref, class: Ref) -> Ref;
    fn JSGlobalContextRelease(cx: Ref);
    fn JSContextGetGlobalObject(cx: Ref) -> Ref;
    fn JSEvaluateScript(cx: Ref, script: Ref, this: Ref, url: Ref, line: i32, threw: *mut Ref) -> Ref;
    fn JSObjectCallAsFunction(cx: Ref, f: Ref, this: Ref, n: usize, args: *const Ref, threw: *mut Ref) -> Ref;
    fn JSObjectMakeFunctionWithCallback(cx: Ref, name: Ref, f: Function) -> Ref;
    fn JSObjectGetProperty(cx: Ref, of: Ref, name: Ref, threw: *mut Ref) -> Ref;
    fn JSObjectSetProperty(cx: Ref, of: Ref, name: Ref, v: Ref, how: u32, threw: *mut Ref);
    fn JSObjectMakeTypedArrayWithBytesNoCopy(
        cx: Ref, kind: u32, bytes: *mut c_void, len: usize,
        free: Option<extern "C" fn(*mut c_void, *mut c_void)>, with: *mut c_void, threw: *mut Ref,
    ) -> Ref;
    fn JSObjectGetTypedArrayBytesPtr(cx: Ref, of: Ref, threw: *mut Ref) -> *mut c_void;
    fn JSObjectGetTypedArrayByteLength(cx: Ref, of: Ref, threw: *mut Ref) -> usize;
    fn JSObjectGetTypedArrayByteOffset(cx: Ref, of: Ref, threw: *mut Ref) -> usize;
    fn JSValueMakeString(cx: Ref, s: Ref) -> Ref;
    fn JSValueMakeUndefined(cx: Ref) -> Ref;
    fn JSValueToStringCopy(cx: Ref, v: Ref, threw: *mut Ref) -> Ref;
    fn JSStringCreateWithUTF8CString(s: *const c_char) -> Ref;
    fn JSStringGetMaximumUTF8CStringSize(s: Ref) -> usize;
    fn JSStringGetUTF8CString(s: Ref, to: *mut c_char, len: usize) -> usize;
    fn JSStringRelease(s: Ref);
    /// Exported by the framework but in none of its public headers.
    fn JSContextGroupSetExecutionTimeLimit(group: Ref, seconds: f64, ask: extern "C" fn(Ref, *mut c_void) -> bool, with: *mut c_void);
    fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    const CHAIN: [&str; 2] = [
        "defineModel(({ a }, ui) => ({ outputs: { twice: () => { if (a() < 0) throw new Error('below zero'); return 2 * a(); } }, scene: [ui.text({ key: 'a', x: 0, y: 0, content: () => 'a is ' + a() })] }))",
        "defineModel(({ two }, ui) => ({ scene: [ui.text({ key: 'd', x: 0, y: 0, fill: 'rebeccapurple', content: () => 'twice is ' + two() + ' é€😀' }), ui.text({ key: 's', x: 0, y: 9, content: 'still' })] }))",
    ];
    pub(crate) fn models() -> Models {
        Models::prepare();
        let script = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../dist-native/models.js")).expect("bun run native:models first");
        let m = Models::start(script);
        // The first answer waits for the engine to start.
        m.until.set(Instant::now() + Duration::from_secs(5));
        m
    }
    fn setup(node: &str, source: &str, input: Value) -> Value {
        json!({"node": node, "seq": 1, "source": source, "input": input, "data": false})
    }
    fn chain(m: &Models) {
        let mut down = setup("#d", CHAIN[1], json!({"two": 0}));
        down["links"] = json!([{"field": "two", "node": "#a", "path": ["twice"]}]);
        m.ask(&json!({"asks": [down, setup("#a", CHAIN[0], json!({"a": 1}))], "rest": [], "back": []}));
    }
    fn change(node: &str, seq: u64, input: Value) -> Value {
        json!({"asks": [{"node": node, "seq": seq, "input": input}], "rest": [], "back": []})
    }
    fn has(answers: &[Vec<u8>], s: &str) -> bool {
        answers.iter().any(|a| a.windows(s.len()).any(|w| w == s.as_bytes()))
    }

    #[test]
    fn a_chain_answers_while_the_asking_thread_waits() {
        let m = models();
        chain(&m);
        let first = m.take();
        assert!(has(&first, "twice is 2 é€😀") && has(&first, "still") && has(&first, "#663399ff"));
        // Only what changed, in both models, in the same frame.
        let mut took = Vec::new();
        for i in 2..400 {
            std::thread::sleep(Duration::from_millis(if i % 4 == 0 { 8 } else { 0 }));
            m.begin();
            let at = Instant::now();
            m.ask(&change("#a", i, json!({"a": i})));
            let next = m.take();
            took.push(at.elapsed().as_secs_f64() * 1e3);
            assert!(has(&next, &format!("a is {i}")) && has(&next, &format!("twice is {}", 2 * i)) && !has(&next, "still"));
        }
        took.sort_by(f64::total_cmp);
        println!("an answer: {:.3} ms, one in a hundred {:.3} ms", took[took.len() / 2], took[took.len() * 99 / 100]);
        assert!(!m.answered());
    }
    #[test]
    fn asks_made_while_a_run_is_out_go_in_one() {
        let m = models();
        chain(&m);
        for i in 2..50 {
            m.ask(&change("#a", i, json!({"a": i})));
        }
        let answers = m.take();
        assert!(answers.len() < 10 && has(&answers, "twice is 98"), "{}", answers.len());
    }
    #[test]
    fn a_failing_model_says_why_and_recovers() {
        let m = models();
        chain(&m);
        m.take();
        m.until.set(Instant::now() + Duration::from_secs(5));
        m.ask(&change("#a", 2, json!({"a": -1})));
        assert!(has(&m.take(), "below zero"));
        m.ask(&change("#a", 3, json!({"a": 4})));
        assert!(has(&m.take(), "twice is 8"));
        m.ask(&json!({"asks": [setup("#x", "defineModel((", json!({}))], "rest": [], "back": []}));
        assert!(has(&m.take(), "SyntaxError"));
    }
    #[test]
    fn a_model_that_never_ends_is_stopped_and_the_others_go_on() {
        let m = models();
        chain(&m);
        m.take();
        m.begin();
        let at = Instant::now();
        m.ask(&json!({"asks": [setup("#h", "defineModel(({ n }, ui) => ({ scene: [ui.text({ key: 'h', x: 0, y: 0, content: () => { let x = 0; while (n()) x = (x * 1.1 + 1) % 7; return 'h' + x; } })] }))", json!({"n": 1}))], "rest": [], "back": []}));
        // The app is not held up by it.
        assert!(m.take().is_empty() && at.elapsed() < Duration::from_millis(60), "{:?}", at.elapsed());
        // Told a change while it is stuck, which it can no longer hear.
        m.ask(&json!({"asks": [{"node": "#h", "seq": 2, "input": {"n": 0}}, {"node": "#a", "seq": 3, "input": {"a": 6}}], "rest": [], "back": []}));
        m.until.set(Instant::now() + Duration::from_secs(5));
        let answers = m.take();
        assert!(has(&answers, "ran longer than 250 ms") && has(&answers, "twice is 12"));
        assert!(at.elapsed() < Duration::from_secs(2), "{:?}", at.elapsed());
        m.ask(&change("#a", 9, json!({"a": 21})));
        assert!(has(&m.take(), "twice is 42"));
    }
    #[test]
    fn a_new_document_forgets_the_old_ones_models() {
        let m = models();
        chain(&m);
        m.reset();
        assert!(!has(&m.take(), "twice"));
        chain(&m);
        assert!(has(&m.take(), "twice is 2"));
    }
}
