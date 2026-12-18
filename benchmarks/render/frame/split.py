"""Patch a fresh benchmark archive only."""
from pathlib import Path
import sys
root=Path(sys.argv[1]).resolve()
assert root != Path.cwd() and not (root/'.git').exists()
def patch(file,old,new):
    p=root/file
    s=p.read_text()
    assert s.count(old)==1,old
    p.write_text(s.replace(old,new))
r='src/vector/raster.rs'
b='benchmarks/render/coax3d/retained.rs'
patch(b,'    hits: usize,','''    hits: usize,
    other: Option<u64>,
    reasons: [usize; 5],''')
patch(b,'"tileWrites": s.tile_writes,','''"reasons": s.reasons, "tileWrites": s.tile_writes,''')
patch(b,'        let mut moving = Vec::new();','''        let mut other=h.clone();
        let mut moving = Vec::new();''')
patch(b,'            (e, m.id(), a.id()).hash','''            (e, m.id()).hash(&mut other);
            (e, m.id(), a.id()).hash''')
patch(b,'                x.to_matrix().to_cols_array().map(f32::to_bits).hash(&mut h);','''                x.to_matrix().to_cols_array().map(f32::to_bits).hash(&mut other);
                x.to_matrix().to_cols_array().map(f32::to_bits).hash(&mut h);''')
patch(b,'        if !changed && !assets && moving.len() == 4 {','''        let id=other.finish();
        let structural=s.other.replace(id)!=Some(id);
        s.reasons[if structural {0} else if changed && assets {1} else if changed {2} else if assets {3} else {4}]+=1;
        if !changed && !assets && moving.len() == 4 {''')
patch(b,'            Some("pin") =>', '''            Some("tiles" | "normal" | "split" | "learn" | "freezeColor" | "one" | "partition") =>
                MODE.set(match cmd.unwrap() {"tiles"=>1,"split"=>2,"learn"=>3,"freezeColor"=>4,"one"=>5,"partition"=>6,_=>0}),
            Some("pin") =>''')
patch(b,'pub fn pinned() -> bool {','''thread_local! {pub static MODE:std::cell::Cell<u8>=const{std::cell::Cell::new(0)};}
pub fn linked(store:&iron_document::Store,id:iron_document::NodeId)->bool{
    store.reactive().transitive_deps(iron_document::Leaf{node:id,path:"transform2d.x".parse().unwrap()})
        .iter().any(|d| d.path.facet==iron_document::FacetKind::Port && d.path.field=="signal")
}
pub fn pinned() -> bool {''')
patch(r,'        if !self.enabled {\n            vs.rastering', '''        let mode=crate::vector::probe::retained::MODE.get();
        if mode==1 && !desired.is_empty() {vs.rastering=true;}
        thread_local! {static N:std::cell::Cell<u32>=const{std::cell::Cell::new(0)};}
        if N.replace(N.get()+1)%60==15 {
            let runs=items.iter().map(|i|(i.list.cmds().len(),i.cache.is_some(),cost(i.list),bakeable(i.list),i.list.cmds().iter().filter(|c|matches!(c,DrawCmd::Texture{..})).count())).collect::<Vec<_>>();
            crate::web_ffi::log(&format!("AUDIT {mode} {} {} {animated} {cold_cmds} {cold_ms} {desired:?} {runs:?}", self.enabled,vs.rastering));
        }
        if !self.enabled {
            vs.rastering''')
patch(r,'if built.live_cmds >= RATE_MIN_CMDS {','if built.live_cmds >= match mode {3=>32,5=>1,_=>RATE_MIN_CMDS} {')
patch('src/document_bridge/render.rs','(clear, dpr, raster_images): (Res<ClearColor>', '(clear, dpr, raster_images, overlays): (Res<ClearColor>')
patch('src/document_bridge/render.rs','Res<super::raster_images::RasterImages>),','Res<super::raster_images::RasterImages>, Query<(Entity, &crate::bevy_app::select::SelectOverlay)>),')
patch('src/document_bridge/render.rs','        chunks.keep_tinted(tinted);','''        chunks.keep_tinted(tinted);
        if crate::vector::probe::retained::MODE.get()==2
            && let Some(((panel,_,first,_),(rec,_,_,view,cache)))=want.iter_mut().max_by_key(|(_,v)|v.1)
            && rec.cmds().len()==1 && crate::vector::probe::retained::linked(&store.0,*first)
            && let Some((target,_))=overlays.iter().find(|(_,o)|o.panel==*panel)
        {
            *view=target;
            *cache=None;
        }''')
patch('src/document_bridge/materialize.rs','        if material.0 != handle {','''        if crate::vector::probe::retained::MODE.get()==4 {continue;}
        if material.0 != handle {''')
patch('src/bevy_app/select.rs','pub struct SelectOverlay {\n    panel: String','pub struct SelectOverlay {\n    pub(crate) panel: String')
patch('src/document_bridge/chunks.rs','let hot = self.hot.contains(&id);','''let hot = self.hot.contains(&id) ||
                (matches!(crate::vector::probe::retained::MODE.get(),2|6) && ids.last()==Some(&id) &&
                crate::vector::probe::retained::linked(self.store,id));''')
patch('src/document_bridge/render.rs','        let mut dirty: BTreeMap<nest::Home, BTreeSet<usize>> = BTreeMap::new();','''        thread_local!{ static PRIOR:std::cell::Cell<bool>=const{std::cell::Cell::new(false)}; }
        let split=matches!(crate::vector::probe::retained::MODE.get(),2|6);
        if PRIOR.replace(split)!=split { recut.extend(wanted.iter().copied()); }
        let mut dirty: BTreeMap<nest::Home, BTreeSet<usize>> = BTreeMap::new();''')

# Second binary. Reuse the editor's otherwise empty foreground surface, but
# sample it before conversion to linear instead of presenting its own quad.
if '--fused' in sys.argv:
    h='src/vector/hybrid.rs'
    patch(h,'if offscreen {','if offscreen || overlay {')
    patch(h,'    composite: wgpu::RenderPipeline,','''    layered: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,''')
    patch(h,'@fragment\nfn composite(in: VOut) -> @location(0) vec4<f32> {','''@group(0) @binding(3) var motion: texture_2d<f32>;
fn backdrop(in: VOut) -> vec4<f32> {''')
    patch(h,'    return fg + (1.0 - fg.a) * vec4(encode(c.rgb), 1.0);','''    return fg + (1.0 - fg.a) * vec4(encode(c.rgb), 1.0);
}
@fragment
fn composite(in: VOut) -> @location(0) vec4<f32> { return backdrop(in); }
@fragment
fn layered(in: VOut) -> @location(0) vec4<f32> {
    let mark = textureLoad(motion, vec2<i32>(in.pos.xy), 0);
    return mark + (1.0-mark.a)*backdrop(in);''')
    patch(h,'Convert { pipeline: make("fs"),','Convert { layered: make("layered"), pipeline: make("fs"),')
    patch(h,'surround: Option<&Surround>) {','surround: Option<&Surround>, motion: Option<&wgpu::TextureView>) {')
    patch(h,'            &self.composite\n','''            if let Some(m)=motion {
                entries.push(wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(m) });
                &self.layered
            } else { &self.composite }
''')
    patch(h,'        let camera = t.surround.as_ref()', '''        let motion=key.and_then(|k|views.0.get(&k)).and_then(|v|
            views.0.values().find(|o|o.overlay && o.pos==v.pos && o.bucket==v.bucket))
            .and_then(|o|gpu_images.get(&o.image)).map(|img| &*img.texture_view);
        let camera = t.surround.as_ref()''')
    p=root/h
    assert p.read_text().count('&gpu_image.texture_view, Some(s));')==2
    p.write_text(p.read_text().replace('&gpu_image.texture_view, Some(s));','&gpu_image.texture_view, Some(s), motion);'))
    patch(h,'&entry.1, None);','&entry.1, None, None);')
    patch('benchmarks/render/coax3d/probe.rs','&self.output, Some(&self.surround));','&self.output, Some(&self.surround), None);')
    if '--wake' in sys.argv:
        patch(h,'        extracted.dirty.remove(&key);','''        extracted.dirty.remove(&key);
        // The final composition also reads the foreground. In this single
        // panel probe a matching extent and origin identify its consumer.
        if overlay {
            for (k,t) in &mut state.targets {
                if t.surround.is_some() && k.and_then(|e|views.0.get(&e))
                    .is_some_and(|v| v.pos==offset && v.bucket==tsize) {
                    t.rendered=false;
                }
            }
        }''')
