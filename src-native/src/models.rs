//! The programs (`code_model`) in macOS's JavaScript engine, on a thread of
//! their own (plans/specs/crossing.md). The main thread hands out a batch and
//! may wait for the answer in the same frame, as the web's engine does.
//!
//! The script is the web's own worker (`src-ui/runtime/native_models.ts`). A
//! function that never ends is stopped and its context replaced.
//!
//! **Speed needs a signature:** without the `allow-jit` entitlement macOS
//! only interprets JavaScript, about 20 times slower. The build scripts sign.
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
    asks: Vec<Vec<u8>>,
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
    /// A batch, as `iron_document::tell` writes it.
    pub fn ask(&self, batch: Vec<u8>) {
        let mut desk = self.shared.desk();
        desk.asks.push(batch);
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
    /// For the tests: the worker goes, at whatever it is.
    #[cfg(test)]
    pub fn lose(&self) {
        self.reset();
        self.shared.desk().answers.push(iron_document::query::live::lost(0, "it went"));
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
            js.run(ask);
        }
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

struct Js {
    script: String,
    watch: Box<Watch>,
    context: Ref,
}
impl Js {
    fn new(script: &str) -> Self {
        let group = unsafe { JSContextGroupCreate() };
        let watch = Box::new(Watch { beats: Default::default(), seen: Default::default(), still: Cell::new(0), stopped: Cell::new(false), group });
        let mut js = Js { script: script.into(), watch, context: null() };
        js.reset();
        js
    }
    fn context(&self) -> Ref {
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
            cx
        }
    }
    /// A new context, which knows nothing.
    fn reset(&mut self) {
        self.watch.beats[0].store(0, Relaxed);
        let new = self.context();
        let old = std::mem::replace(&mut self.context, new);
        if !old.is_null() {
            unsafe { JSGlobalContextRelease(old) };
        }
    }
    /// Run a batch. If that does not end, or fails outside any program, all
    /// is lost, and the document is told whose function ran.
    fn run(&mut self, batch: &[u8]) {
        let Err(why) = self.call(self.context, "run", batch) else { return };
        let why = if self.watch.stopped.take() {
            format!("the code model ran longer than {} ms and was stopped (an endless loop, or too much work in one function)", LOOK_S * 1e3)
        } else {
            format!("the code model's sandbox failed: {why}")
        };
        ANSWERS.with_borrow_mut(|a| a.push(iron_document::query::live::lost(self.watch.beats[0].load(Relaxed) as u32, &why)));
        self.reset();
    }
    fn call(&self, cx: Ref, name: &str, with: &[u8]) -> Result<(), String> {
        for (seen, beat) in self.watch.seen.iter().zip(&self.watch.beats) {
            seen.set(beat.load(Relaxed));
        }
        self.watch.still.set(0);
        unsafe {
            watch(&self.watch);
            let key = text(name);
            let f = JSObjectGetProperty(cx, JSContextGetGlobalObject(cx), key, null_mut());
            JSStringRelease(key);
            let mut threw = null();
            // A Uint8Array over the batch, which is read before this returns.
            let arg = JSObjectMakeTypedArrayWithBytesNoCopy(cx, 3, with.as_ptr() as *mut c_void, with.len(), None, null_mut(), &mut threw);
            JSObjectCallAsFunction(cx, f, null(), 1, &arg, &mut threw);
            if threw.is_null() { Ok(()) } else { Err(said(cx, threw)) }
        }
    }
}
impl Drop for Js {
    fn drop(&mut self) {
        unsafe {
            JSGlobalContextRelease(self.context);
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
    use iron_document::{NodeId, programs::{Batch, Turn}, value::{Away, Value}};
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
    fn id(n: u64) -> NodeId {
        format!("#{n}").parse().unwrap()
    }
    /// What one program is told, whose `source` is a new one's with its number.
    fn turn(node: u64, source: Option<(&str, u32)>, fields: Vec<(&'static str, Value)>) -> Turn {
        Turn { node: id(node), wants: source.map(|_| [("twice", 1)].into()), source: source.map(|(s, n)| (s.into(), n)), fields, undo: 0, dt: None, actions: Vec::new() }
    }
    fn ask(m: &Models, run: u64, turn: Turn) {
        m.ask(Batch { run, gone: Vec::new(), turns: vec![turn] }.tell(&Default::default()));
    }
    fn twice() -> Vec<(&'static str, Value)> {
        vec![("two", Value::Away(Arc::new(Away::There { node: id(1), output: "twice", nth: 0 })))]
    }
    /// The one that others read, then its reader, as `programs.rs` hands them out.
    fn chain(m: &Models, run: u64) {
        ask(m, run, turn(1, Some((CHAIN[0], 1)), vec![("a", Value::Number(1.))]));
        ask(m, run + 1, turn(2, Some((CHAIN[1], 2)), twice()));
    }
    fn change(m: &Models, run: u64, a: f64) {
        ask(m, run, turn(1, None, vec![("a", Value::Number(a))]));
        ask(m, run + 1, turn(2, None, twice()));
    }
    fn long(m: &Models) {
        m.until.set(Instant::now() + Duration::from_secs(5));
    }
    fn has(answers: &[Vec<u8>], s: &str) -> bool {
        answers.iter().any(|a| a.windows(s.len()).any(|w| w == s.as_bytes()))
    }

    #[test]
    fn a_chain_answers_while_the_asking_thread_waits() {
        let m = models();
        chain(&m, 1);
        let first = m.take();
        assert!(has(&first, "twice is 2 é€😀") && has(&first, "still") && has(&first, "#663399ff"));
        // Only what changed, in both models, in the same frame.
        let mut took = Vec::new();
        for i in 2..400 {
            std::thread::sleep(Duration::from_millis(if i % 4 == 0 { 8 } else { 0 }));
            m.begin();
            let at = Instant::now();
            change(&m, 2 * i, i as f64);
            let next = m.take();
            took.push(at.elapsed().as_secs_f64() * 1e3);
            assert!(has(&next, &format!("a is {i}")) && has(&next, &format!("twice is {}", 2 * i)) && !has(&next, "still"));
        }
        took.sort_by(f64::total_cmp);
        println!("an answer: {:.3} ms, one in a hundred {:.3} ms", took[took.len() / 2], took[took.len() * 99 / 100]);
        assert!(!m.answered());
    }
    #[test]
    fn a_failing_model_says_why_and_recovers() {
        let m = models();
        chain(&m, 1);
        m.take();
        long(&m);
        change(&m, 3, -1.);
        assert!(has(&m.take(), "below zero"));
        change(&m, 5, 4.);
        assert!(has(&m.take(), "twice is 8"));
        ask(&m, 7, turn(3, Some(("defineModel((", 3)), vec![]));
        assert!(has(&m.take(), "SyntaxError"));
    }
    #[test]
    fn one_that_never_ends_is_stopped_and_named() {
        let m = models();
        chain(&m, 1);
        m.take();
        m.begin();
        let at = Instant::now();
        ask(&m, 3, turn(3, Some(("defineModel(({ n }, ui) => ({ scene: [ui.text({ key: 'h', x: 0, y: 0, content: () => { let x = 0; while (n()) x = (x * 1.1 + 1) % 7; return 'h' + x; } })] }))", 7)), vec![("n", Value::Number(1.))]));
        // The app is not held up by it.
        assert!(m.take().is_empty() && at.elapsed() < Duration::from_millis(60), "{:?}", at.elapsed());
        long(&m);
        let answers = m.take();
        assert!(at.elapsed() < Duration::from_secs(2), "{:?}", at.elapsed());
        match iron_document::query::live::read(&answers[0]) {
            Ok(iron_document::query::live::Packet::Lost { owner: 7, why }) => assert!(why.contains("ran longer than 250 ms")),
            other => panic!("{other:?}"),
        }
        // A new context knows nothing, and runs.
        chain(&m, 5);
        assert!(has(&m.take(), "twice is 2"));
    }
    #[test]
    fn a_new_document_forgets_the_old_ones_models() {
        let m = models();
        chain(&m, 1);
        m.reset();
        assert!(!has(&m.take(), "twice"));
        chain(&m, 1);
        long(&m);
        assert!(has(&m.take(), "twice is 2"));
    }
}
