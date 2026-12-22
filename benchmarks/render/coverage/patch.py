"""Install matched coverage and sparse-update controls in the archive."""

import runpy
from pathlib import Path

here = Path(__file__).resolve().parent
base = runpy.run_path(str(here.parent / "many/patch.py"))
patch, k, g, w = (base[key] for key in ("patch", "k", "g", "w"))
patch(
    k,
    "pub count: usize,",
    """pub count: usize,
    pub split:u32, pub clip:bool, pub variant:u32,
    pub dirty:usize, pub all:bool, pub tick:usize,""",
)
patch(
    k,
    "    let blocks=128;",
    """    let blocks=128;
    let mode=it.next().unwrap();
    let split=match mode {"two"|"clip2"=>2,"four"|"clip4"=>4,_=>1};
    let variant=match mode {"tight"=>1,"wide"=>2,"stack"=>3,"spread"=>4,_=>0};
    let dirty=match mode {"one"|"all"=>1,"ten"=>10,"live"=>100,_=>0};
    assert_eq!(count,100);
    assert!(dirty==0 || variant==0 && split==1);""",
)
patch(
    k,
    'stream: it.next() == Some("live"),',
    """stream:dirty!=0, dirty, all:mode=="all", tick:0,
        split,clip:mode.starts_with("clip"),variant,""",
)
# The extra table entries hold series IDs for the gather workgroups.
patch(k, "make(100 * 256 * 8", "make(100 * 256 * 8 + 400")
patch(g, "let id=gid.x;", "let id=ranges[25600u+gid.x/2u][gid.x%2u];")
patch(
    k,
    "pub fn prepare(&mut self, enc: &mut CommandEncoder)",
    "pub fn prepare(&mut self, enc: &mut CommandEncoder, groups:u32)",
)
patch(
    k,
    "pass.dispatch_workgroups(CASE.get().count as u32,",
    "add(0,groups as usize);pass.dispatch_workgroups(groups,",
)
patch(
    k,
    "        for id in 0..case.count {",
    """        let changed=if full{case.count}else{case.dirty};
        let ids:Vec<u32>=(0..changed).map(|j|((case.tick*37+j)%case.count) as u32).collect();
        if !full {CASE.set(Case{tick:case.tick+1,..case});}
        for &id in &ids {
            let id=id as usize;""",
)
patch(
    k,
    "            self.prepare(enc);",
    """            // Full gathers can reuse the identity list written on initialization.
            if full || (!case.all && changed<case.count) {
                q.write_buffer(&self.table,204800,&bytes(&ids));
                add(13,4*ids.len());
            }
            self.prepare(enc,if case.all {100} else {changed as u32});""",
)
patch(
    k,
    "        for (i, line) in self.lines.iter().enumerate() {",
    """        if case.clip {pass.set_scissor_rect(0,0,1,1);}
        for (i, line) in self.lines.iter().enumerate() {""",
)
patch(
    k,
    "let start = i as u32 * 6;",
    """let bank=match case.split {2=>5,4=>6,_=>case.variant};
            let start=(i as u32+bank*100)*6;""",
)
patch(
    k,
    "pass.draw(start..start + 6, 0..line.packed.len() as u32);",
    """let n=line.packed.len() as u32*case.split;
                add(8,n as usize);
                pass.draw(start..start+6,0..n);""",
)
# Reserve bank 7 for indirect draws. Other banks encode the control
# without changing the common composition uniforms.
patch(g, "(id+100u)*6u", "(id+700u)*6u")
patch(
    w,
    "    let c=id%3u;",
    """    let bank=v/600u;
    let split=select(select(1u,2u,bank==5u),4u,bank==6u);
    let c=id%3u;""",
)
patch(
    w,
    "196608u+i+select(0u,131072u,v>=600u)",
    "196608u+i/split+select(0u,131072u,bank==7u)",
)
patch(
    w,
    "    let dx=72.",
    """    let motion=select(id,0u,bank==3u || bank==4u);
    let dx=72.""",
)
patch(w, "f32(id)", "f32(motion)", 2)
patch(
    w,
    """    let a=xy[ia]+vec2f(dx,0.);
    let b=xy[ib]+vec2f(dx,0.);""",
    """    let dy=select(0.,f32(id%49u)-24.,bank==4u);
    let shift=vec2f(dx,dy);
    let left=xy[ia]+shift;
    let right=xy[ib]+shift;
    let a=mix(left,right,f32(i%split)/f32(split));
    let b=mix(left,right,f32(i%split+1u)/f32(split));""",
)
patch(
    w,
    "    let p=mix(min(a,b)-1.5,max(a,b)+1.5,corners[v%6u]);",
    """    let pad=select(select(1.5,1.25,bank==1u),4.,bank==2u);
    let p=mix(min(a,b)-pad,max(a,b)+pad,corners[v%6u]);""",
)
patch(
    k,
    "line.points = (0..CAP).map(|k| sample(id, k)).collect();",
    """let source=if matches!(case.variant,3|4){0}else{id};
                line.points=(0..CAP).map(|k|sample(source,k)).collect();""",
)
