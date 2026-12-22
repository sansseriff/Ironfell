"""Adapt the previous packing experiment in a disposable source tree."""

import runpy
from pathlib import Path

here = Path(__file__).resolve().parent
base = runpy.run_path(str(here.parent / "fragmentation/patch.py"))
patch, root, p, w, s = (base[k] for k in ("patch", "root", "p", "w", "s"))


def replace(file, start, end, new):
    text = (root / file).read_text()
    i = text.index(start)
    (root / file).write_text(text[:i] + new + text[text.index(end, i) :])


k = "src/vector/pack.rs"
g = "src/vector/pack.wgsl"
patch(k, "pub tick: usize,", "pub count: usize,")
replace(
    k,
    "    let blocks =",
    "    CASE.set",
    """    let count = it.next().unwrap().parse().unwrap();
    assert!((1..=100).contains(&count));
    let blocks=128;
""",
)
patch(k, "tick: 0,", "count,")
patch(
    k,
    '    super::mode("fixed");',
    '    super::mode("fixed");\n    super::STATE.with_borrow_mut(|s|s.gpu.as_mut().map(|g|{g.pack.lines.clear();g.pack.changed=false;}));',
)
patch(k, "packed: Vec<u32>,", "pub lines: Vec<Line>,")
patch(k, "packed: vec![],", "lines: vec![],")
patch(k, "make(257 * 8", "make(100 * 256 * 8")
patch(k, "make(16,", "make(100 * 16,")
patch(k, "        tree: &mut Tree,", "        id:usize, tree: &mut Tree,")
patch(k, "5 * 2 * CAP", "id * 3 * CAP")
text = (root / k).read_text().replace("self.packed", "self.lines[id].packed")
(root / k).write_text(text)
patch(k, "(blocks.start * 8)", "((id*256+blocks.start) * 8)")
replace(
    k,
    "    pub fn prepare",
    "        if self.changed",
    """    pub fn prepare(&mut self, enc: &mut CommandEncoder) {
""",
)
patch(
    k,
    "pass.dispatch_workgroups(1,",
    "pass.dispatch_workgroups(CASE.get().count as u32,",
)
patch(k, "    window: Range<usize>,", "")
patch(k, "            window: 0..0,", "")
with (root / k).open("a") as f:
    f.write((here / "many.rs").read_text())
patch(g, "i:u32)", "i:u32,@builtin(workgroup_id) gid:vec3u)")
replace(
    g,
    "    let window",
    "    offsets[i]=",
    """    let id=gid.x;
    let r=ranges[id*256u+i];
    let n=r.y-r.x;
    let base=id*196608u;
""",
)
patch(g, "786432u+start+k", "base+131072u+start+k")
patch(g, "655360u+r.x+k", "base+r.x+k")
for i in range(4):
    patch(g, f"args[{i}]", f"args[id*4u+{i}u]")
# Indirect firstInstance must be zero on WebGPU. Select the gathered
# range in the vertex shader via a second bank of firstVertex values.
patch(g, "args[id*4u+2u]=0u", "args[id*4u+2u]=(id+100u)*6u")
replace(s, "            let mut case=pack::CASE", "            if matches!(MODE", "")
patch(p, "3*5*2*CAP", "100*3*CAP")
patch(p, "CAP * 24", "CAP * 800")
replace(
    p,
    "            let mut counts",
    "            let mut pass = enc",
    """            if pack::CASE.get().count==0 {return None;}
            let start=bevy::platform::time::Instant::now();
            g.pack.upload_many(q,enc,&g.samples,&g.indices,s.dx[3]);
            add(11,start.elapsed().as_micros() as usize);
            let record=bevy::platform::time::Instant::now();
""",
)
replace(
    p,
    "            for (i, n) in counts",
    "            s.mask = false;",
    """            g.pack.draw_many(&mut pass);
            drop(pass);
            add(7,record.elapsed().as_micros() as usize);
""",
)
replace(s, "pub fn upload(", "pub fn scale(", "")
replace(
    w,
    "    var c=",
    "    if a.y>",
    """    let id=(v/6u)%100u;
    let c=id%3u;
    let pair=pairs[id*196608u+i+select(0u,131072u,v>=600u)];
    let ia=id*65536u+(pair&65535u);
    let ib=id*65536u+(pair>>16u);
    let dx=72.+12.*sin(f32(id)*2.4+(params[0].w-480.)*(0.006+f32(id)*0.0001));
    let a=xy[ia]+vec2f(dx,0.);
    let b=xy[ib]+vec2f(dx,0.);
""",
)
patch(w, "corners[v]", "corners[v%6u]")
