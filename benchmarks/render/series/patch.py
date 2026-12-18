"""Extend the existing GPU probe only inside its disposable source archive."""
from pathlib import Path
import runpy
import sys
here = Path(__file__).resolve().parent
base = runpy.run_path(str(here.parent/'gpu_plot/patch.py'))
patch, root, r, b, h = (base[k] for k in ('patch','root','r','b','h'))
p = 'src/vector/plot.rs'
(root/'src/vector/series.rs').write_bytes((here/'series.rs').read_bytes())
patch(p,'use wgpu::*;', 'use wgpu::*;\n#[path="series.rs"] pub mod series;')
patch(p,'[usize;7]', '[usize;8]')
patch(p,'[0;7]', '[0;8]')
patch(p,'fn add(', 'pub fn add(')
patch(p,'"delta", "upload"', '"delta", "upload", "series", "updates"')
patch(p,'        let gpu = s.gpu.take();','''        if series::active(){series::reset();}
        let gpu = s.gpu.take();''')
patch(p,'if s.paths.iter().any','if !series::active() && s.paths.iter().any')
patch(p,'            for (i, path) in s.paths.iter().enumerate() {','''            if series::active(){series::upload(q,&g.samples,&mut counts);} else {
            for (i, path) in s.paths.iter().enumerate() {''')
patch(p,'            let mut pass = enc.begin_render_pass','            }\n            let mut pass = enc.begin_render_pass')
patch(b,'Some("base"|"gpu"', '''Some(s) if s.starts_with("series:") => {
                return plot::series::output(&s[7..]);
            }
            Some("series"|"updates"|"base"|"gpu"''')
patch(r,'                let mut record = chunk.fresh()', '''                if plot::series::active() && plot::series::owns(chunk.roots[0]){
                    assert_eq!(chunk.roots.len(),1);
                    chunk.recorded=None;
                    continue;
                }
                let mut record = chunk.fresh()''')
patch(r,'                let rec = Recorded::record(|b| cx.chunk', '''                if plot::series::owns(chunk.roots[0]){plot::add(7,1);}
                let rec = Recorded::record(|b| cx.chunk''')
patch(r,'        if plot::MODE.get()>0 {','''        if plot::series::active(){
            plot::series::sync(&store.0);
            for v in want.values_mut(){v.4=None;}
        } else if plot::MODE.get()>0 {''')
patch(base['c'],'if plot::MODE.get()>0 && plot::linked(self.store,id)', 'if plot::MODE.get()>0 && (if plot::series::active(){plot::series::owns(id)}else{plot::linked(self.store,id)})')
# The two paths share the same shader, allocation, uniforms and draw calls.
w = 'src/vector/lines.wgsl'
patch(p,'const CAP: usize = 16384;', 'const CAP: usize = 65536;')
patch(w,'i/16384u','i/65536u')
patch(p,'buffer(16, BufferUsages::UNIFORM)', 'buffer(48, BufferUsages::UNIFORM)')
patch(p,'width: 960,','width: 960 * series::scale(),')
patch(p,'height: 192,','height: 192 * series::scale(),')
patch(p,'&s.dx.map(f32::to_ne_bytes).concat()', '&series::uniform(s.dx)')
patch(w,'var<uniform> dx:vec4f;', 'var<uniform> params:array<vec4f,3>;')
patch(w,'    let a=xy[i]', '''    let dx=params[0];
    let a=xy[i]''')
patch(w,'    let corners=', '''    if a.y>1e20 || b.y>1e20 {return Segment(vec4f(2,2,0,1),vec2f(0),vec2f(0),c);}
    let corners=''')
patch(w,'    let p=s.pos.xy-s.a;', '    let scale=params[2].z;\n    let p=s.pos.xy/scale-s.a;')
patch(w,'1.25-length(r)', '0.5+scale*(0.75-length(r))')
patch(h,'var<uniform> shift:vec4<f32>;', 'var<uniform> params:array<vec4f,3>;')
patch(h,'    let p=in.pos.xy;', '''    let shift=params[0];
    let scale=params[2].z;
    let p=in.pos.xy/scale;''')
patch(h,'textureLoad(mask,vec2<i32>(p),0)','textureLoad(mask,vec2<i32>(in.pos.xy),0)')
patch(h,'    color=mix(color,vec4(194.,78.,23.,255.)/255.,m.g);','''    if p.x>=params[2].x && p.x<params[2].y {
        color=mix(color,vec4(params[1].rgb,1.),m.g*params[1].a);
    }''')
patch(h,'3.-abs(p.x-shift.w-2.5)','0.5+scale*(2.5-abs(p.x-shift.w-2.5))')
