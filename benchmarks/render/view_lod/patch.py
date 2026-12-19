"""Install in an archived copy only."""

import runpy
from pathlib import Path

here = Path(__file__).resolve().parent
base = runpy.run_path(str(here.parent / "many/patch.py"))
patch, replace, k, p, s, w, root = (
    base[key] for key in ("patch", "replace", "k", "p", "s", "w", "root")
)
src = (here.parent / "many/many.rs").read_text()
sample = src[src.index("fn sample(") : src.index("impl Pack")]
(root / k).write_text((here / "levels.rs").read_text() + "\n" + sample)
replace(s, "        c.data[1].points.clone_from", "        c.cursor=None;", "")
patch(
    s,
    "        let b = &mut c.data[1];\n        if let Some(x)",
    """        if let Some(x)=v["screenX"].as_f64(){
            return STATE.with_borrow(|s|s.gpu.as_ref().unwrap().pack.pick(x,c.zoom,s.dx[3]));
        }
        let b = &mut c.data[1];
        if let Some(x)""",
)
with (root / s).open("a") as f:
    f.write("pub fn zoom()->f32{ CHART.with_borrow(|c|c.as_ref().unwrap().zoom) }\n")
patch(p, "100*3*CAP", "100*5*CAP")
patch(p, "g.pack.draw_many(&mut pass);", "g.pack.draw_many(&mut pass,s.dx[3]);")
patch(w, "pairs[id*196608u+i+select(0u,131072u,v>=600u)]", "pairs[i]")
replace(
    w,
    "    let a=xy[ia]",
    "    if a.y>",
    """    let a=vec2f((xy[ia].x-408.)*params[2].w+408.+dx,xy[ia].y);
    let b=vec2f((xy[ib].x-408.)*params[2].w+408.+dx,xy[ib].y);
""",
)
