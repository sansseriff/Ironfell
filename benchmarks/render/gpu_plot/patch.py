"""Install the fixed-size, single-view probe in a disposable archive."""
from pathlib import Path
import sys
root = Path(sys.argv[1]).resolve()
assert root != Path.cwd() and not (root/'.git').exists()
here = Path(__file__).parent

def patch(file, before, after, count=1):
    path = root/file
    s = path.read_text()
    assert s.count(before) == count, before
    path.write_text(s.replace(before, after))

b = 'benchmarks/render/coax3d/retained.rs'
r = 'src/document_bridge/render.rs'
c = 'src/document_bridge/chunks.rs'
h = 'src/vector/hybrid.rs'
for file in (r,c,h,b):
    with (root/file).open('a') as f:
        f.write('\nuse crate::vector::plot;\n')
patch('src/vector/mod.rs','mod hybrid;', 'mod hybrid;\npub(crate) mod plot;')
patch('src/vector/display_list.rs','    fn of(cmds:', '    pub(super) fn of(cmds:')
for name in ['plot.rs','lines.wgsl']:
    (root/'src/vector'/name).write_bytes((here/name).read_bytes())
patch(b,'            Some("pin") =>','''            Some("base"|"gpu"|"stream"|"delta"|"upload") => plot::mode(cmd.unwrap()),
            Some("pin") =>''')
patch(b,'"tileWrites": s.tile_writes,','"builds":plot::COUNTS.get(),"tileWrites": s.tile_writes,')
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
                if tail.iter().enumerate().all(|(i,((_,_,id,_),v))|
                    !v.0.cmds().is_empty() && plot::linked(&store.0,*id)==(i!=1)) {
                    let cursor=plot::offset(&tail[4].1.0,tail[4].1.2);
                    for (i,j) in [0,2,3].into_iter().enumerate(){
                        let v=&mut tail[j].1;
                        plot::trace(i,&mut v.0,v.2,cursor);
                    }
                    if plot::MODE.get()>=2 {
                        let keys:Vec<_>=tail.iter().map(|(k,_)|(*k).clone()).collect();
                        for k in keys{want.remove(&k);}
                        for v in want.values_mut(){v.4=None;}
                    }
                }
            }
        }''')
patch('src/lib.rs','    let changed = live\n','    let changed = live || crate::vector::plot::pending()\n')
patch(h,'    let mut keys: Vec<TargetKey> = vec![None];','''    if plot::pending() {
        for t in state.targets.values_mut().filter(|t|t.surround.is_some()){t.rendered=false;}
    }
    let mut keys: Vec<TargetKey> = vec![None];''')
patch(h,'    composite: wgpu::RenderPipeline,','    chart: wgpu::RenderPipeline,\n    composite: wgpu::RenderPipeline,')
patch(h,'@fragment\nfn composite(in: VOut) -> @location(0) vec4<f32> {','fn backdrop(in: VOut) -> vec4<f32> {')
patch(h,'    return fg + (1.0 - fg.a) * vec4(encode(c.rgb), 1.0);\n}', '''    return fg + (1.0 - fg.a) * vec4(encode(c.rgb), 1.0);
}
@fragment fn composite(in: VOut) -> @location(0) vec4<f32> {return backdrop(in);}
@group(0) @binding(3) var mask: texture_2d<f32>;
@group(0) @binding(4) var<uniform> shift:vec4<f32>;
@fragment fn chart(in: VOut) -> @location(0) vec4<f32> {
    var color=backdrop(in);
    let p=in.pos.xy;
    if p.y>=192.0 {return color;}
    let m=textureLoad(mask,vec2<i32>(p),0);
    color=mix(color,vec4(0.,127.,138.,255.)/255.,m.r);
    if p.x>=60 && p.x<900 && p.y>=90 && p.y<93 {color=vec4(53.,75.,101.,255.)/255.;}
    color=mix(color,vec4(194.,78.,23.,255.)/255.,m.g);
    color=mix(color,vec4(104.,70.,197.,255.)/255.,m.b);
    if p.y>=27 && p.y<157 {color=mix(color,vec4(219.,17.,107.,255.)/255.,clamp(3.-abs(p.x-shift.w-2.5),0.,1.));}
    return color;
}''')
patch(h,'Convert { pipeline: make("fs"),','Convert { chart:make("chart"),pipeline: make("fs"),')
patch(h,'surround: Option<&Surround>) {','surround: Option<&Surround>, q:Option<&wgpu::Queue>) {\n        let chart=q.and_then(|q|plot::draw(device,q,encoder));')
patch(h,'            &self.composite\n','''            if let Some((view,uniform))=&chart {
                entries.push(wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::TextureView(view)});
                entries.push(wgpu::BindGroupEntry{binding:4,resource:uniform.as_entire_binding()});
                &self.chart
            } else {&self.composite}
''')
patch(h,'&gpu_image.texture_view, Some(s));','&gpu_image.texture_view, Some(s),Some(queue.as_ref()));',2)
patch(h,'&entry.1, None);','&entry.1, None,None);')
patch('benchmarks/render/coax3d/probe.rs','&self.output, Some(&self.surround));','&self.output, Some(&self.surround),None);')
