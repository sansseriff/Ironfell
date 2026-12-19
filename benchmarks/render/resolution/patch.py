"""Install the level selection probe in a disposable series build."""
from pathlib import Path
import runpy
here=Path(__file__).resolve().parent
base=runpy.run_path(str(here.parent/'series/patch.py'))
patch,root,p,b,w=(base[k] for k in ('patch','root','p','b','w'))
s='src/vector/series.rs'
(root/'src/vector/lod.rs').write_bytes((here/'lod.rs').read_bytes())
patch(p,'[usize;8]','[usize;9]')
patch(p,'[0;8]','[0;9]')
patch(p,'"series", "updates"', '"series", "updates", "pixel", "half", "livePixel", "liveHalf"')
patch(b,'Some("series"|"updates"', 'Some("pixel"|"half"|"livePixel"|"liveHalf"|"series"|"updates"')
patch(s,'type Point =','#[path="lod.rs"] mod lod;\ntype Point =')
patch(s,'struct Series {','struct Series {\n    level:lod::Level,')
patch(s,'        self.points = points;', '        self.level.invalidate();\n        self.points = points;')
patch(s,'        self.points[r.clone()].copy_from_slice(points);','''        if self.points[r.clone()].iter().zip(points).any(|(a,b)|a[0]!=b[0]||lod::gap(*a)!=lod::gap(*b)){
            self.level.invalidate();
            self.dirty=Some(0..self.points.len());
        }
        self.points[r.clone()].copy_from_slice(points);''')
patch(s,'struct Chart {','struct Chart {\n    zoom:f32,')
patch(s,'                scale: v[','                zoom:1.,\n                scale: v[')
patch(s,'        let b = &mut c.data[1];\n        if let Some(x)', '''        if let Some(z)=v["zoom"].as_f64(){
            c.zoom=z as f32;
            assert!(c.zoom>0.);
            if MODE.get()>=7 {
                for line in &mut c.data{line.dirty=Some(0..line.points.len());}
            }
            STATE.with_borrow_mut(|s|{s.mask=true;s.uniform=true;});
            return "true".into();
        }
        let b = &mut c.data[1];
        if let Some(x)''')
patch(s,'            return b.pick(x).to_string();','''            let i=b.pick((x-408.)/c.zoom as f64+408.);
            return if lod::gap(b.points[i]){"null".into()}else{i.to_string()};''')
patch(s,'MODE.get() == 6','matches!(MODE.get(),6|9|10)')
patch(s,'c.scale as f32, 0.','c.scale as f32, c.zoom')
patch(s,'            counts[i] = s.points.len();','''            if MODE.get()>=7 {
                if let Some(dirty)=s.dirty.take(){
                    let density=c.scale as f64*c.zoom as f64*if MODE.get()%2==0 {2.}else{1.};
                    let range=s.level.update(&s.points,density,dirty);
                    let mut bytes=Vec::with_capacity(range.len()*8);
                    for &idx in &s.level.indices[range.clone()]{
                        for v in s.points[idx]{bytes.extend_from_slice(&(v as f32).to_ne_bytes());}
                    }
                    q.write_buffer(buffer,((i*CAP+range.start)*8) as u64,&bytes);
                    add(1,1);add(2,bytes.len());
                }
                counts[i]=s.level.indices.len();
                continue;
            }
            counts[i] = s.points.len();''')
with (root/s).open('a') as f:
    f.write('''
pub fn segments(i:usize,n:usize,dx:f32)->Range<u32>{
    let range=if MODE.get()>=7 {
        CHART.with_borrow(|slot|{
            let c=slot.as_ref().unwrap();
            let line=&c.data[i];
            let x=|p:f64| (p-408.-dx as f64)/c.zoom as f64+408.;
            line.level.visible(&line.points,x(-2.),x(962.))
        })
    }else{0..n-1};
    add(8,range.len());
    range.start as u32..range.end as u32
}
''')
patch(p,'pass.draw(0..6, a..a + n as u32 - 1);','let r=series::segments(i,n,s.dx[i]);pass.draw(0..6, a+r.start..a+r.end);')
for var,index in [('a','i'),('b','i+1u')]:
    patch(w,f'let {var}=xy[{index}]+vec2f(dx[c],0.);',f'let {var}=vec2f((xy[{index}].x-408.)*params[2].w+408.+dx[c],xy[{index}].y);')
patch(s,'for (i, s) in slot.as_mut().unwrap().data.iter_mut().enumerate()', 'let c=slot.as_mut().unwrap(); for (i, s) in c.data.iter_mut().enumerate()')
