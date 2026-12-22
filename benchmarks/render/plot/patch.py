"""Single-panel experiment on a fresh git archive. Never patch the checkout."""
from pathlib import Path
import sys
root = Path(sys.argv[1]).resolve()
assert root != Path.cwd() and not (root/'.git').exists()

def patch(file, before, after, count=1):
    path = root/file
    s = path.read_text()
    assert s.count(before) == count, before
    path.write_text(s.replace(before, after))

b = 'benchmarks/render/coax3d/retained.rs'
r = 'src/document_bridge/render.rs'
c = 'src/document_bridge/chunks.rs'
h = 'src/vector/hybrid.rs'
probe = 'crate::vector::probe::retained'
patch(b, 'pub fn control(cmd:', '''#[derive(Component,Clone,Copy,PartialEq,Debug)]
pub struct Band(pub Entity, pub usize);
thread_local! {
    pub static MODE:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};
    pub static BUILDS:std::cell::Cell<[usize;6]>=const{std::cell::Cell::new([0;6])};
    pub static AREA:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};
}
pub fn linked(store:&iron_document::Store,id:iron_document::NodeId)->bool {
    store.reactive().transitive_deps(iron_document::Leaf{node:id,path:"transform2d.x".parse().unwrap()})
        .iter().any(|d| d.path.facet==iron_document::FacetKind::Port && d.path.field=="signal")
}
pub fn control(cmd:''')
patch(b,'            Some("pin") =>','''            Some("base"|"shared"|"bands") => MODE.set(match cmd.unwrap(){"base"=>0,"shared"=>1,_=>5}),
            Some("pin") =>''')
patch(b,'"tileWrites": s.tile_writes,','"builds":BUILDS.get(),"area":AREA.get(),"tileWrites": s.tile_writes,')
for file in (r,c,h):
    patch(file,'use bevy::prelude::*;',f'use {probe} as plot;\nuse bevy::prelude::*;') if 'use bevy::prelude::*;' in (root/file).read_text() else None
    if ' as plot;' not in (root/file).read_text():
        with (root/file).open('a') as f:
            f.write(f'\nuse {probe} as plot;\n')

# Dedicated cropped surfaces keep editor feedback independent. Retain allocations
# across trials so switching is cheap. Only sample the active slots.
patch(r,'commands.entity(e).insert(VectorLayer::screen(order::DOCUMENT_2D).in_view(e));','''commands.entity(e).insert(VectorLayer::screen(order::DOCUMENT_2D).in_view(e));
                for i in 0..5 {
                    let mut area=next;
                    area.size.y=area.size.y.min(192);
                    commands.spawn((area,crate::vector::Offscreen,plot::Band(e,i)));
                }''')
patch(r,'(clear, dpr, raster_images):','(clear, dpr, raster_images, bands):')
patch(r,'Res<super::raster_images::RasterImages>),','Res<super::raster_images::RasterImages>, Query<(Entity,&plot::Band)>),')
patch(r,'        let mut dirty: BTreeMap<nest::Home, BTreeSet<usize>> = BTreeMap::new();','''        thread_local!{static PRIOR:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};}
        if PRIOR.replace(plot::MODE.get())!=plot::MODE.get(){recut.extend(wanted.iter().copied());}
        let mut dirty: BTreeMap<nest::Home, BTreeSet<usize>> = BTreeMap::new();''')
patch(c,'            let hot = self.hot.contains(&id);','''            if plot::MODE.get()>0 && plot::linked(self.store,id) {
                self.flush(&mut run,&mut run_cost);
                run.push(id);
                run_cost=(cost,nodes);
                self.flush(&mut run,&mut run_cost);
                run_hot=false;
                continue;
            }
            let hot = self.hot.contains(&id);''')
patch(r,'        chunks.keep_tinted(tinted);','''        chunks.keep_tinted(tinted);
        if plot::MODE.get()>0 {
            let mut layers:Vec<_>=want.iter_mut().collect();
            layers.sort_by_key(|(_,v)|v.1);
            if layers.len()>=5 {
                let start=layers.len()-5;
                let tail=&mut layers[start..];
                // Only accept the known ordered suffix, including its static reference.
                if tail.iter().enumerate().all(|(i,((_,_,id,_),v))|
                    v.0.cmds().len()>0 && plot::linked(&store.0,*id)==(i!=1)) {
                    for (i,(_,v)) in tail.iter_mut().enumerate(){
                        let slot=if plot::MODE.get()==1 {0} else {i};
                        if let Some((target,_))=bands.iter().find(|(_,b)|b.0==v.3 && b.1==slot){
                            v.3=target;
                            v.4=None;
                        }
                    }
                }
            }
        }''')
patch(h,'    overlay: bool,\n}', '    overlay: bool,\n    band:Option<plot::Band>,\n}')
patch(h,'&ViewTarget2d, Has<Overlay>)>>,','&ViewTarget2d, Has<Overlay>, Option<&plot::Band>)>>,')
patch(h,'for (e, view, target, overlay) in views.iter()', 'for (e, view, target, overlay, band) in views.iter()')
patch(h,'image: target.image.clone(), overlay };','image: target.image.clone(), overlay, band:band.copied() };')
patch(h,'        extracted.dirty.remove(&key);','''        extracted.dirty.remove(&key);
        if let Some(b)=key.and_then(|k|views.0[&k].band){
            let mut n=plot::BUILDS.get();n[b.1]+=1;plot::BUILDS.set(n);
            plot::AREA.set(tsize.x as usize*tsize.y as usize);
            if let Some(parent)=state.targets.get_mut(&Some(b.0)){parent.rendered=false;}
        }''')
# Keep original pipeline for the baseline. Compose in premultiplied encoded space.
patch(h,'    composite: wgpu::RenderPipeline,','''    shared: wgpu::RenderPipeline,
    bands: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,''')
patch(h,'@fragment\nfn composite(in: VOut) -> @location(0) vec4<f32> {','fn backdrop(in: VOut) -> vec4<f32> {')
anchor='    return fg + (1.0 - fg.a) * vec4(encode(c.rgb), 1.0);'
shader=anchor+'\n}\n'+''.join(f'@group(0) @binding({3+i}) var layer{i}: texture_2d<f32>;\n' for i in range(5))
for count, name in ((0,'composite'),(1,'shared_plot'),(5,'bands')):
    shader+=f'@fragment fn {name}(in: VOut) -> @location(0) vec4<f32> {{\n    var out_color=backdrop(in);\n'
    if count:
        shader+='    if in.pos.y >= 192.0 {return out_color;}\n'
    for i in range(count):
        shader+=f'    let c{i}=textureLoad(layer{i},vec2<i32>(in.pos.xy),0);out_color=c{i}+(1.0-c{i}.a)*out_color;\n'
    shader+='    return out_color;\n}\n'
patch(h,anchor+'\n}',shader)
patch(h,'Convert { pipeline: make("fs"),','Convert { shared:make("shared_plot"),bands:make("bands"),pipeline: make("fs"),')
patch(h,'surround: Option<&Surround>) {','surround: Option<&Surround>, layers:&[&wgpu::TextureView]) {')
patch(h,'            &self.composite\n','''            for (i,layer) in layers.iter().enumerate(){
                entries.push(wgpu::BindGroupEntry{binding:3+i as u32,resource:wgpu::BindingResource::TextureView(layer)});
            }
            match layers.len(){1=>&self.shared,5=>&self.bands,_=>&self.composite}
''')
patch(h,'        let camera = t.surround.as_ref()', '''        let mut layers:Vec<&wgpu::TextureView>=Vec::new();
        if t.surround.is_some() {
            let mut n=plot::BUILDS.get();n[5]+=1;plot::BUILDS.set(n);
            for i in 0..plot::MODE.get(){
                let Some(v)=views.0.values().find(|v|v.band==key.map(|k|plot::Band(k,i))) else {continue};
                if let Some(img)=gpu_images.get(&v.image){layers.push(&*img.texture_view);}
            }
        }
        let camera = t.surround.as_ref()''')
patch(h,'&gpu_image.texture_view, Some(s));','&gpu_image.texture_view, Some(s), &layers);',2)
patch(h,'&entry.1, None);','&entry.1, None, &[]);')
patch('benchmarks/render/coax3d/probe.rs','&self.output, Some(&self.surround));','&self.output, Some(&self.surround), &[]);')

# Preserve analytic subpixel phase. Only the integer part of a translation
# moves to the compositor. The fixture's unit scale and bounds are fixed.
patch(b,'    pub static MODE:', '''    pub static COMPOSED:std::cell::Cell<[i32;5]>=const{std::cell::Cell::new([0;5])};
    pub static DX:std::cell::Cell<[i32;5]>=const{std::cell::Cell::new([0;5])};
    pub static MODE:''')
patch(b,'Some("base"|"shared"|"bands")','Some("base"|"shared"|"bands"|"shift")')
patch(b,'"shared"=>1,_=>5','"shared"=>1,"shift"=>6,_=>5')
patch('src/vector/display_list.rs','    fn of(cmds: Vec<DrawCmd>) -> Recorded {','''    pub fn place(&self)->(Self,i32) {
        let mut cmds=self.cmds.clone();
        let mut dx=None;
        for cmd in &mut cmds {
            match cmd {
                DrawCmd::Fill{transform,..}|DrawCmd::Stroke{transform,..}=>{
                    let offset=*dx.get_or_insert_with(||transform.as_coeffs()[4].floor() as i32-60);
                    *transform=Affine::translate((-(offset as f64),0.))* *transform;
                }
                _=>panic!("expected a plot primitive"),
            }
        }
        (Self::of(cmds),dx.unwrap())
    }
    fn of(cmds: Vec<DrawCmd>) -> Recorded {''')
patch(r,'                            v.3=target;', '''                            let mut offsets=plot::DX.get();
                            if plot::MODE.get()==6 {
                                let (list,dx)=v.0.place();
                                v.0=Arc::new(list);
                                offsets[slot]=dx;
                            } else {offsets[slot]=0;}
                            plot::DX.set(offsets);
                            v.3=target;''')
patch(r,'            list.set(rec);\n            if vl.sub','''            if plot::MODE.get()!=6 || !bands.iter().any(|(id,_)|id==view) || *list.shared()!=*rec {
                list.set(rec);
            }
            if vl.sub''')
patch(h,'    let mut keys: Vec<TargetKey> = vec![None];','''    if plot::COMPOSED.get()!=plot::DX.get() {
        for t in state.targets.values_mut().filter(|t|t.surround.is_some()){t.rendered=false;}
    }
    let mut keys: Vec<TargetKey> = vec![None];''')
patch(h,'for i in 0..plot::MODE.get(){','for i in 0..plot::MODE.get().min(5){')
patch(h,'@fragment fn bands(in:', '''@group(0) @binding(8) var<uniform> delta:array<vec4<i32>,2>;
@fragment fn bands(in:''')
for i in (0,1,2,3,4):
    before=f'let c{i}=textureLoad(layer{i},vec2<i32>(in.pos.xy),0);'
    # Out of bounds loads may clamp on WebGPU.
    after=f'let p{i}=vec2<i32>(in.pos.xy)-vec2<i32>(delta[{i//4}][{i%4}],0);let c{i}=select(vec4(0.0),textureLoad(layer{i},p{i},0),p{i}.x>=0 && p{i}.x<960);'
    path=root/h
    head,tail=path.read_text().split('@fragment fn bands(in:')
    assert before in tail
    path.write_text(head+'@fragment fn bands(in:'+tail.replace(before,after))
patch(h,'        let pipeline = if let Some(s) = surround {','''        let offsets;
        let pipeline = if let Some(s) = surround {
            if layers.len()==5 {
                use wgpu::util::DeviceExt;
                let mut dx=[0i32;8];dx[..5].copy_from_slice(&plot::DX.get());
                offsets=device.create_buffer_init(&wgpu::util::BufferInitDescriptor{
                    label:Some("plot translation"),contents:&dx.map(i32::to_ne_bytes).concat(),usage:wgpu::BufferUsages::UNIFORM
                });
                entries.push(wgpu::BindGroupEntry{binding:8,resource:offsets.as_entire_binding()});
            }''')
# The private static surround already retains its pixels. Keeping atlas page
# references on that target prevents camera-only reuse during this test.
patch(b,'Some("base"|"shared"|"bands"|"shift")','Some("base"|"shared"|"bands"|"shift"|"resident")')
patch(b,'"shared"=>1,"shift"=>6,_=>5','"shared"=>1,"shift"=>6,"resident"=>7,_=>5')
patch(r,'if plot::MODE.get()==6 {','if plot::MODE.get()>=6 {')
patch(r,'if plot::MODE.get()!=6 ||','if plot::MODE.get()<6 ||')
patch(r,'            let mut layers:Vec<_>=want.iter_mut().collect();','''            if plot::MODE.get()==7 {
                for v in want.values_mut(){v.4=None;}
            }
            let mut layers:Vec<_>=want.iter_mut().collect();''')

# Placement changes no display list. Check the same pending dependency both
# at the outer redraw gate and when preparing the final composition.
patch('src/lib.rs','    let changed = live\n',f'    let changed = live || {probe}::DX.get()!={probe}::COMPOSED.get()\n')
patch(h,'&gpu_image.texture_view, Some(s), &layers);','&gpu_image.texture_view, Some(s), &layers); plot::COMPOSED.set(plot::DX.get());',2)
