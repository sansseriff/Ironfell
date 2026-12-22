"""Extend only the disposable multiscale benchmark."""
from pathlib import Path
import runpy
here=Path(__file__).resolve().parent
base=runpy.run_path(str(here.parent/'multiscale/patch.py'))
patch,root,p,b,w,s=(base[k] for k in ('patch','root','p','b','w','s'))
for name in ('pack.rs','pack.wgsl'):
    (root/'src/vector'/name).write_bytes((here/name).read_bytes())
patch(p,'[usize;13]','[usize;15]')
patch(p,'[0;13]','[0;15]')
patch(p,'use wgpu::*;', 'use wgpu::*;\n#[path="pack.rs"] pub mod pack;')
patch(b,'Some("tree"|"fixed"', '''Some(id) if id.starts_with("frag:") => plot::pack::configure(&id[5..]),
            Some("tree"|"fixed"''')
patch(s,'mod tree;', 'pub mod tree;\nuse super::pack;')
patch('src/vector/tree.rs','fn encode(', 'pub fn encode(')
patch(s,'        if c.cursor.take().is_some() {','''        c.data[1].points.clone_from(&c.original);
        for j in 0..pack::CASE.get().blocks{
            let k=pack::point(j);
            c.data[1].points[k]=pack::edited(c.original[k],j,12.);
        }
        if c.cursor.take().is_some() {''')
patch(s,'            if matches!(MODE.get(),6|9|10|13|14)', '''            let mut case=pack::CASE.get();
            if case.stream && c.cursor!=Some(dx[3]){
                c.cursor=Some(dx[3]);
                let j=case.tick%case.blocks;
                let k=pack::point(j);
                let b=&mut c.data[1];
                b.write(b.revision+1,k,&[pack::edited(c.original[k],j,((dx[3]-480.)/18.) as f64)]);
                case.tick+=1;pack::CASE.set(case);s.mask=true;
            }
            if matches!(MODE.get(),6|9|10|13|14)''')
patch(s,'        if c.cursor.take().is_some() {\n            c.data[1].points.clone_from(&c.original);\n        }','        c.cursor=None;')
patch(s,'indices:&wgpu::Buffer, counts:', 'indices:&wgpu::Buffer,pack:&mut pack::Pack, counts:')
patch(s,'let blocks=s.tree.update(','''let blocks=if i==1 {pack.update(&mut s.tree,&s.points,r.clone(),c.scale as f64,q,indices)}else{s.tree.update(''')
patch(s,'                    });\n                    add(10,blocks);','                    })};\n                    add(10,blocks);')
with (root/s).open('a') as f:
    f.write('''
pub fn visible(dx:f32)->Range<usize>{
    CHART.with_borrow(|slot|{
        let c=slot.as_ref().unwrap();
        let line=&c.data[1];
        let x=|v:f64|(v-408.-dx as f64)/c.zoom as f64+408.;
        let first=line.points.partition_point(|v|v[0]<x(-2.)).saturating_sub(1)/tree::BLOCK;
        let end=line.points.partition_point(|v|v[0]<=x(962.)).div_ceil(tree::BLOCK).min(line.tree.levels[0].len());
        // Logical count for diagnostics only. The GPU computes its own count.
        add(8,line.tree.levels[0][first..end].iter().map(|r|r.len()).sum());
        first..end
    })
}
''')
patch(p,'struct Gpu {','struct Gpu {\n    pack:pack::Pack,')
patch(p,'            indices, samples,','            pack:pack::Pack::new(d,&indices),indices, samples,')
patch(p,'&g.indices,&mut counts','&g.indices,&mut g.pack,&mut counts')
patch(p,'            let mut pass = enc.begin_render_pass','''            if pack::CASE.get().gpu {g.pack.prepare(q,enc,series::visible(s.dx[1]));}
            let mut pass = enc.begin_render_pass''')
patch(p,'                if MODE.get()>=11 {series::draw_tree','''                if i==1 && pack::CASE.get().gpu{
                    pass.draw_indirect(&g.pack.args,0);add(12,1);continue;
                }
                if MODE.get()>=11 {series::draw_tree''')
# WebGPU indirect draws use firstInstance zero. The retained direct draws
# start at 3*CAP, leaving the first range for the gathered middle trace.
patch(w,'    if i>=196608u {\n        let address=i-196608u;', '''    if i>=196608u || i<65536u {
        let address=select(i-196608u,786432u+i,i<65536u);''')
