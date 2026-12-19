"""Wire the small series API into the archived 100-trace renderer."""

import runpy
from pathlib import Path

here = Path(__file__).resolve().parent
base = runpy.run_path(str(here.parent / "view_lod/patch.py"))
patch, replace, k, p, s, root = (
    base[key] for key in ("patch", "replace", "k", "p", "s", "root")
)
(root / "src/vector/demand.rs").write_bytes((here / "series.rs").read_bytes())
patch(p, "[usize;15]", "[usize;21]")
patch(p, "[0;15]", "[0;21]")
patch(
    k,
    "use wgpu::*;",
    """use wgpu::*;
#[path="demand.rs"] mod demand;
use demand::{Series,Update,Validity,ViewDemand};""",
)
patch(k, "    levels: usize,", "    lazy:bool,levels: usize,")
patch(k, '"fixed" | "auto" | "raw"', '"fixed" | "auto" | "raw" | "lazy"')
patch(
    k,
    'levels: if layout == "auto"',
    'lazy:layout=="lazy",levels: if layout=="auto" || layout=="lazy"',
)
patch(
    k,
    "    points: Vec<Point>,",
    "    source:Series, validity:[Validity;5],selected:usize,",
)
t = (
    (root / k)
    .read_text()
    .replace("line.points", "line.source.samples")
    .replace("self.lines[0].points", "self.lines[0].source.samples")
    .replace(
        ".points\n                .partition_point",
        ".source.samples\n                .partition_point",
    )
)
(root / k).write_text(t)
replace(
    k,
    "            let (r, block)",
    "            let bytes: Vec<_> = line.source.samples",
    """            let update;
            let delta;
            if full {
                line.levels.resize_with(c.levels,Level::default);
                update=Update::Replace{revision:1,samples:(0..CAP).map(|i|initial(id,i,c)).collect()};
            } else {
                let k=((37*id+line.tick*(1+2*(id%64)))%128)*512+97;
                line.tick+=1;
                let base=line.source.revision;
                delta=[[line.source.samples[k][0],sample(id,k)[1]+1.5*(dx(id,cursor)-72.)]];
                update=Update::Patch{base,revision:base+1,start:k,samples:&delta};
                add(6,1);
            }
            let r=line.source.apply(update).unwrap();
            for v in &mut line.validity[..c.levels]{v.invalidate(r.clone());}
""",
)
replace(
    k,
    "            for (level, l)",
    "            if full {\n                add(13",
    """            for level in (if c.lazy{4}else{0})..c.levels {
                let z=if c.raw{0}else if c.levels==1{16}else{1<<level};
                line.validity[level].repair(|block|{
                    line.levels[level].rebuild(&line.source.samples,z,block,q,indices,(id*5+level)*CAP);
                });
            }
""",
)
patch(
    k,
    "        if !full && count > 0 {",
    """        let requested=if c.levels==1{0}else{ViewDemand{zoom:zoom() as f64}.level()};
        let start=bevy::platform::time::Instant::now();
        let mut pending=0;
        for (id,line) in self.lines.iter_mut().enumerate(){
            if !line.validity[requested].current() && !full && start.elapsed().as_micros()<1000 {
                line.validity[requested].repair(|block|{
                    add(if block.is_none(){15}else{16},1);
                    line.levels[requested].rebuild(&line.source.samples,1<<requested,block,q,indices,(id*5+requested)*CAP);
                });
            }
            line.selected=(requested..c.levels).find(|&l|line.validity[l].current()).unwrap();
            if line.selected!=requested{pending+=1;}
        }
        let elapsed=start.elapsed().as_micros() as usize;
        add(17,pending);add(18,elapsed);add(19,usize::from(pending!=0));add(20,usize::from(elapsed>1000));
        if !full && count > 0 {""",
)
replace(
    k,
    "        let level = if c.levels",
    "            let x = |screen:",
    """        for (id,line) in self.lines.iter().enumerate(){
            let level=line.selected;
            add(14,if c.raw{0}else if c.levels==1{16}else{1<<level});
""",
)
patch(
    s,
    '        if let Some(z)=v["zoom"].as_f64(){',
    """        if let Some(n)=v["edits"].as_u64(){
            let mut c=pack::CASE.get();c.dirty=n as usize;pack::CASE.set(c);
            return "true".into();
        }
        if let Some(z)=v["zoom"].as_f64(){""",
)
patch(k, "    dirty: usize,", "    pub dirty: usize,")
