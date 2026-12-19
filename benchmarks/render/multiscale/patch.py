"""Extend the resolution benchmark only in a disposable source tree."""
from pathlib import Path
import runpy
here=Path(__file__).resolve().parent
base=runpy.run_path(str(here.parent/'resolution/patch.py'))
patch,root,p,b,w,s=(base[k] for k in ('patch','root','p','b','w','s'))
(root/'src/vector/tree.rs').write_bytes((here/'tree.rs').read_bytes())
patch(p,'[usize;9]','[usize;13]')
patch(p,'[0;9]','[0;13]')
patch(p,'"livePixel", "liveHalf"', '"livePixel", "liveHalf", "tree", "fixed", "liveTree", "liveFixed"')
patch(b,'Some("pixel"|"half"', 'Some("tree"|"fixed"|"liveTree"|"liveFixed"|"pixel"|"half"')
patch(s,'type Point =','#[path="tree.rs"] mod tree;\ntype Point =')
patch(s,'struct Series {','struct Series {\n    tree:tree::Tree,')
patch(s,'if MODE.get()>=7 {\n                for line','if (7..=10).contains(&MODE.get()) {\n                for line')
patch(s,'matches!(MODE.get(),6|9|10)','matches!(MODE.get(),6|9|10|13|14)')
patch(s,'buffer: &wgpu::Buffer, counts:', 'buffer: &wgpu::Buffer,indices:&wgpu::Buffer, counts:')
patch(s,'            if MODE.get()>=7 {\n                if let Some(dirty)', '''            if MODE.get()>=11 {
                if let Some(r)=s.dirty.as_ref(){
                    let start=bevy::platform::time::Instant::now();
                    let blocks=s.tree.update(&s.points,r.clone(),c.scale as f64,MODE.get()%2==0,|offset,words|{
                        if words.is_empty(){return;}
                        let bytes:Vec<u8>=words.iter().flat_map(|w|w.to_ne_bytes()).collect();
                        q.write_buffer(indices,((i*5*tree::STRIDE+offset)*4) as u64,&bytes);
                        add(9,bytes.len());
                    });
                    add(10,blocks);
                    add(11,start.elapsed().as_micros() as usize);
                }
            }else if MODE.get()>=7 {
                if let Some(dirty)''')
with (root/s).open('a') as f:
    f.write('''
pub fn draw_tree(i:usize,dx:f32,pass:&mut wgpu::RenderPass<'_>){
    CHART.with_borrow(|slot|{
        let c=slot.as_ref().unwrap();
        let line=&c.data[i];
        let base=(3*CAP+i*5*tree::STRIDE) as u32;
        line.tree.draws(&line.points,c.zoom,dx,|r|{
            add(8,r.len());add(12,1);
            pass.draw(0..6,base+r.start..base+r.end);
        });
    })
}
''')
patch(p,'    samples: Buffer,','    indices: Buffer,\n    samples: Buffer,')
patch(p,'        let samples = buffer(','''        let indices = buffer((3*5*2*CAP*4) as u64,BufferUsages::STORAGE);
        let samples = buffer(''')
patch(p,'            samples,','            indices, samples,')
patch(p,'            entries: &[','            entries: &[BindGroupEntry{binding:2,resource:indices.as_entire_binding()},')
patch(p,'series::upload(q,&g.samples,','series::upload(q,&g.samples,&g.indices,')
patch(p,'                let a = (i * CAP) as u32;', '''                if MODE.get()>=11 {series::draw_tree(i,s.dx[i],&mut pass);continue;}
                add(12,1);
                let a = (i * CAP) as u32;''')
patch(w,'struct Segment {','@group(0) @binding(2) var<storage,read> pairs:array<u32>;\nstruct Segment {')
patch(w,'    let c=i/65536u;', '''    var c=i/65536u;
    var ia=i;
    var ib=i+1u;
    if i>=196608u {
        let address=i-196608u;
        c=address/655360u;
        let pair=pairs[address];
        ia=c*65536u+(pair&65535u);
        ib=c*65536u+(pair>>16u);
    }''')
patch(w,'xy[i]','xy[ia]',2)
patch(w,'xy[i+1u]','xy[ib]',2)
