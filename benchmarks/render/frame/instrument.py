"""Make disposable instrumented sources. Never edit Cargo's registry or the checkout."""
from pathlib import Path
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
root = here.parents[2]
tmp = Path(sys.argv[1]).resolve()
app = tmp / "app"
ecs = tmp / "ecs"
if not app.exists():
    app.mkdir(parents=True)
    subprocess.run(["tar", "-xf", "-", "-C", app], input=subprocess.check_output(
        ["git", "archive", "HEAD"], cwd=root), check=True)
    shutil.rmtree(app / "assets")
    (app / "assets").symlink_to(root / "assets")
    shutil.copytree(next((Path.home()/".cargo/registry/src").glob("*/bevy_ecs-0.20.0")), ecs)
    with (app/"Cargo.toml").open("a") as f:
        f.write(f'\n[patch.crates-io.bevy_ecs]\npath = "{ecs}"\n')


def patch(dest, old, new):
    text = dest.read_text()
    if new in text:
        return
    assert text.count(old) == (2 if old.startswith("app.frame();") else 1), (dest, old)
    dest.write_text(text.replace(old, new))


patch(ecs/"Cargo.toml", "[dependencies.bevy_utils]", '[dependencies.bevy_utils]\nfeatures = ["debug"]')
patch(ecs/"src/lib.rs", "\nextern crate alloc;", "\nextern crate alloc;\npub mod flame;")
if not (ecs/"src/flame.rs").exists() or (ecs/"src/flame.rs").read_bytes() != (here/"flame.rs").read_bytes():
    shutil.copyfile(here/"flame.rs", ecs/"src/flame.rs")
schedule = ecs/"src/schedule/schedule.rs"
patch(schedule, "pub fn run(&mut self, world: &mut World) {", '''pub fn run(&mut self, world: &mut World) {
        let _schedule = crate::flame::span(&alloc::format!("Schedule {:?}", self.label));''')
executor = ecs/"src/schedule/executor/single_threaded.rs"
patch(executor, "let mut should_run =", '''let _conditions = crate::flame::span("Check conditions and dispatch");
            let mut should_run =''')
patch(executor, "if !should_run {", "drop(_conditions);\n            if !should_run {")
patch(executor, "let f = |system: &mut _| {", '''let name = system.name();
            if crate::flame::omit(&name) {continue;}
            let _body = crate::flame::span(&name);
            let f = |system: &mut _| {''')
patch(executor, "for system_index in self.unapplied_systems.ones() {", '''let _apply = crate::flame::span("Apply deferred commands");
        for system_index in self.unapplied_systems.ones() {''')
src = app/"src"
patch(src/"engine_dispatch.rs", '        "timings" =>', '''        "flame" => {
            arity(args,2)?;
            serde_json::to_string(&bevy::ecs::flame::control(argument::<bool>(args,0)?,
                argument::<Vec<String>>(args,1)?)).unwrap()
        },
        "timings" =>''')
patch(src/"lib.rs", "pub fn frame(&mut self) {", '''pub fn frame(&mut self) {
        let _root = bevy::ecs::flame::span("Iron frame");''')
for body, name in [("sub.extract(subs.main.world_mut());","Extract sub-app"),("sub.update();","Update render world")]:
    patch(src/"lib.rs", body, '{let _step=bevy::ecs::flame::span("'+name+'"); '+body+' }')
if "--lifecycle" in sys.argv:
    probe = app/"benchmarks/render/coax3d/probe.rs"
    patch(probe, "let start = bevy::platform::time::Instant::now();\n        let g = p.gpu.as_mut().unwrap();", 'let _root = bevy::ecs::flame::span("Iron frame");\n        let start = bevy::platform::time::Instant::now();\n        let g = p.gpu.as_mut().unwrap();')
    for body, name in [("sub.extract(subs.main.world_mut());","Extract sub-app"),("sub.update();","Update render world")]:
        patch(probe, body, '{let _step=bevy::ecs::flame::span("'+name+'"); '+body+' }')
    for body,name in [("if cut == Cut::Idle {","Forward"),("let mut cams = world","Capture"),("self.q.submit([enc.finish()]);","Submit")]:
        patch(probe,body,'let _step=bevy::ecs::flame::span("'+name+'"); '+body)
    sys.exit()
bridge = src/"document_bridge/mod.rs"
patch(bridge, 'let timeline_result = if reuse {', '''let _lane=bevy::ecs::flame::span("Timeline sync");
    let timeline_result = if reuse || bevy::ecs::flame::omit("Timeline sync") {''')
patch(bridge, 'if let Err(e) = timeline_result {','''drop(_lane);
    if matches!(&timeline_result, Ok(None)) {let _same=bevy::ecs::flame::span("Timeline returned unchanged");}
    if let Err(e) = timeline_result {''')

motion=src/"document_bridge/motion.rs"
def scoped(file, token, title):
    patch(file,token,'{ let _sub=bevy::ecs::flame::span("'+title+'"); '+token+' }')
scoped(motion, 'store.bypass_change_detection().0.advance(time.elapsed_secs_f64())','Advance reactive graph')
scoped(motion, 'send(&events, out.queries);','Send model requests')
scoped(motion, 'serde_json::from_str(&crate::web_ffi::collect_queries()).unwrap_or_default()', 'Collect and parse worker answers')
scoped(motion, 'take_answer(store, node, seq, ok, payload)', 'Apply model answer')
for names,title in [('mut due, mut published','Check after tools'),('due, more','Publish after collection')]:
    token='store.bypass_change_detection().0.ask_queries(now)'
    line=f'let ({names}) = '
    patch(motion,line+token+';',line+'{ let _sub=bevy::ecs::flame::span("'+title+'"); let x='+token+''';
    if x.0.is_empty() && !x.1 {let _none=bevy::ecs::flame::span("No request or publication");}
    x };''')
scoped(bridge,'materialize::reconcile(&store.0, &affected, &rebuild, &mut map, &mut layers, &mut commands, &assets, &mut drawables, &modes);','Reconcile document entities')
hybrid=src/"vector/hybrid.rs"
scoped(hybrid,'raster.draw_view(key, &items, viewport, !changed, device.wgpu_device(), scene, pages, &mut emit)','Build view strips')
patch(hybrid,'let mut emitted = 0;\n    for (cmd, bounds)', '''let _emit=bevy::ecs::flame::span("Encode display list");
    let mut emitted = 0;
    for (cmd, bounds)''')
for kind,name in [('Fill','Fill shapes'),('Stroke','Stroke shapes')]:
    key='DrawCmd::'+kind+' {'
    text=hybrid.read_text()
    start=text.index(key+'\n',text.index('fn emit_list('))
    end=text.index('scene.set_transform', start)
    if 'flame::span' not in text[start:end]:
        hybrid.write_text(text[:end]+'let _cmd=bevy::ecs::flame::span("'+name+'");\n                '+text[end:])
patch(hybrid,'if let Err(err) = own.render(','''let _vello=bevy::ecs::flame::span("Vello encode GPU passes");
        if let Err(err) = own.render(''')
patch(hybrid,'if let (Some(s), Some(src)) = (&mut t.surround, camera) {','''drop(_vello);
        if let (Some(s), Some(src)) = (&mut t.surround, camera) {''')
patch(hybrid,'fn record(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, src: &wgpu::TextureView, dst: &wgpu::TextureView, surround: Option<&Surround>) {','''fn record(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, src: &wgpu::TextureView, dst: &wgpu::TextureView, surround: Option<&Surround>) {
        let _convert=bevy::ecs::flame::span("Composite camera texture");''')
patch(src/"web_ffi.rs",'pub fn enter_frame_with_mouse(ptr: u64, mouse_x: f32, mouse_y: f32, has_mouse_update: bool) {','''pub fn enter_frame_with_mouse(ptr: u64, mouse_x: f32, mouse_y: f32, has_mouse_update: bool) {
    let _enter=bevy::ecs::flame::span("Worker entry");''')
patch(src/"web_ffi.rs",'app.frame();\n        flush_events(app);','''app.frame();
        let _emit=bevy::ecs::flame::span("Flush host events");
        flush_events(app);''')

# A separate audit counts physical commands in emission order, after culling.
patch(hybrid, 'fn emit_list(scene:', '''thread_local! {
    static HISTORY: std::cell::RefCell<(usize,Vec<(Affine,DrawCmd)>)> = Default::default();
}
fn emit_list(scene:''')
patch(hybrid,'let mut emitted = 0_u32;', '''let mut emitted = 0_u32;
    HISTORY.with_borrow_mut(|h|h.0=0);''')
patch(hybrid,'let _emit=bevy::ecs::flame::span("Encode display list");','''let _emit=bevy::ecs::flame::span("Encode display list");
    let audit=bevy::ecs::flame::omit("Audit");''')
patch(hybrid,'''        match cmd {
            DrawCmd::Fill {
                transform,
                brush,
                fill_rule,''','''        if audit {
            let same=HISTORY.with_borrow_mut(|(i,rows)|{
                let pos=*i; *i+=1;
                let value=(base,cmd.clone());
                if pos==rows.len(){ rows.push(value);return false; }
                let old=std::mem::replace(&mut rows[pos],value);
                old.0==base && same_encoding(core::slice::from_ref(&old.1),core::slice::from_ref(cmd))
            });
            let _count=bevy::ecs::flame::span(if same {"Same encoding"}else if matches!(cmd,DrawCmd::Fill{shape:Shape::Rect(_),..}){"Changed rectangle"}else{"Changed encoding"});
        }
        match cmd {
            DrawCmd::Fill {
                transform,
                brush,
                fill_rule,''')
