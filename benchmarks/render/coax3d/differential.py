"""Emit an offline differential flame graph for the coax executor trace."""
import json
from pathlib import Path
import sys

data = {}
for row in json.loads(Path(sys.argv[1]).read_text())["runs"]:
    nodes = row["nodes"]
    assert nodes[0][1] == "Iron frame"
    data[row["task"]] = [[p, name, round(ns / nodes[0][2] / 1e6, 6)]
                         for p, name, _, ns in nodes]
print("""<!doctype html><meta charset="utf-8"><title>Iron · coax differential flame graphs</title>
<style>
body{font:14px system-ui;color:var(--foreground);margin:0}
button,select{font:inherit;border:1px solid #ccd5df;padding:6px;border-radius:5px;background:var(--card);color:inherit}
button{cursor:pointer} #g{position:relative;margin:14px 0;height:350px;overflow:auto}
#g button{position:absolute;text-align:left;color:white;font-size:12px;overflow:hidden;white-space:nowrap;border:0;box-shadow:inset -0.5px -0.5px #ffffff77;height:26px;border-radius:3px}
#g button:hover{outline:2px solid #15283a;z-index:3}#info{overflow-wrap:anywhere;min-height:48px}
</style>
<select id="pick"><option value="live direct">Live → direct</option>
<option value="hosted bare">Replay → direct</option>
<option value="live hosted">Live → replay</option>
<option value="bevy live">Stock → live forward</option></select>
<button id="back">Up</button> <button id="reset">Reset</button>
<p>Width combines the larger self time at each stack location. Hover for inclusive milliseconds per tick.
Click to zoom. <b style="color:#08786b">Teal decreased</b> · <b style="color:#b45229">Orange increased</b>.
Instrumentation adds overhead.</p><div id="info"></div><div id="g"></div>
<script>const profiles=""" + json.dumps(data).replace("<", "\\u003c") + """;
const pick=document.querySelector('#pick'),g=document.querySelector('#g'),info=document.querySelector('#info');
let root,focus;
function build(){
  root={kids:new Map()};
  pick.value.split(' ').forEach((id,j)=>{
    const parents=[root];
    for(const [p,name,ms] of profiles[id]){
      const parent=parents[p];
      if(!parent.kids.has(name))parent.kids.set(name,{name,parent,kids:new Map(),ms:[0,0]});
      const x=parent.kids.get(name);x.ms[j]+=ms;parents.push(x);
    }
  });
  root=[...root.kids.values()][0];
  function size(x){
    const kids=[...x.kids.values()];
    const self=x.ms.map((m,j)=>m-kids.reduce((v,k)=>v+k.ms[j],0));
    return x.w=kids.reduce((v,k)=>v+size(k),0)+Math.max(0,...self);
  }
  size(root);show(root);
}
function describe(x){
  const [a,b]=x.ms;
  info.textContent=x.name+' · '+a.toFixed(4)+' → '+b.toFixed(4)+' ms / tick · Δ '+(b-a).toFixed(4);
}
function show(x){
  focus=x;describe(x);g.replaceChildren();
  function draw(n,left,depth){
    const width=100*n.w/x.w;
    if(width<0.1)return;
    const b=document.createElement('button'),d=n.ms[1]-n.ms[0];
    b.textContent=width<2?"":n.name.split('::').pop();
    b.style.cssText='padding:0;left:'+left+'%;width:'+width+'%;top:'+depth*26+'px;background:'+(Math.abs(d)<0.0005?'#61778e':d>0?'#b45229':'#08786b');
    b.onmouseenter=b.onfocus=()=>describe(n);b.onclick=()=>show(n);g.append(b);
    for(const k of [...n.kids.values()].sort((a,b)=>b.w-a.w)){
      draw(k,left,depth+1);left+=100*k.w/x.w;
    }
  }
  draw(x,0,0);
}
pick.onchange=build;document.querySelector('#reset').onclick=()=>show(root);
document.querySelector('#back').onclick=()=>show(focus===root?root:focus.parent);build();
</script>""")
