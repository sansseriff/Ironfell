import { settled } from "./settled.mjs";
import { chromium } from "playwright-core";
import assert from "node:assert/strict";
const browser = await chromium.launch({executablePath:process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", args:["--use-angle=metal","--enable-gpu"]});
try {
  const p = await browser.newPage({viewport:{width:1800,height:1120}, deviceScaleFactor:Number(process.env.DPR||1)});
  const errors = [];
  p.on("pageerror", e => errors.push(String(e)));
  await p.goto((process.env.BASE||"http://localhost:5379/Ironfell/")+"?demo=gallery&runtime=worker");
  await p.waitForFunction(()=>window.__documentOpened && window.__dock?.getPanel("oscillator") && window.__iron?.engine==="retained");
  await p.evaluate(()=>window.__dock.getPanel("oscillator").api.setActive());
  await p.waitForTimeout(1500);
  const r=await p.locator('[data-panel-id="oscillator"]').boundingBox();
  // Compare document pixels with identical hover feedback.
  const shot = async () => {await p.mouse.move(r.x+10,r.y+10);await p.waitForTimeout(100);await settled(p);return p.screenshot({clip:{x:r.x+540,y:r.y+340,width:460,height:320}});};
  const trace = a => p.evaluate(a=>window.__iron.rawDocumentCall("frame_trace",[a,"drag"]),a);
  async function drag(x,y,action) {
    await trace("start");
    await p.mouse.move(r.x+x,r.y+y);
    await p.mouse.down();
    await p.mouse.move(r.x+x+50,r.y+y+34,{steps:12});
    await p.mouse.up();
    await p.waitForTimeout(550);
    const [ticks] = await trace("stop");
    const targets = [...new Set(ticks.map(t=>t.interaction).filter(Boolean))];
    assert.ok(targets.some(t=>t.includes(" · "+action+" · ")), JSON.stringify(targets));
  }
  const undo = async () => {
    await p.keyboard.press("Meta+z");
    await p.waitForTimeout(550);
  };
  const before = await shot();
  let moved;
  // Interior, grid intersection, curve, and marker. Identical motion must
  // reach the same viewport and undo in a single step from every hit.
  for (const [x,y] of [[810,456],[788,495],[865,495],[678,484]]) {
    await drag(x,y,"pan plot");
    const after = await shot();
    assert.ok(!before.equals(after),"pan had no effect");
    if (moved) assert.ok(moved.equals(after),"inconsistent pan at "+[x,y]);
    moved = after;
    await undo();
    assert.ok(before.equals(await shot()),"pan undo differed at "+[x,y]);
  }
  console.log("iron_engine phase portrait pan and undo passed");
  const camera=await p.evaluate(()=>window.__iron.command({op:"view_camera",panel:"oscillator"}));
  const result=await p.evaluate(page=>window.__iron.code.run(`
    const tx=await iron.tx();
    const part=tx.defineComponent("DragPad",{
      width:120,height:80,
      build(c) {
        const value=c.node(c.root,"let",{name:"offset",value:0});
        const pad=c.node(c.root,"group",{name:"pad"});
        c.node(pad,"rect",{width:120,height:80,fill:"#dddddd"});
        const on=c.node(pad,"on",{name:"slide pad",event:"drag"});
        c.node(on,"set",{target:String(value),to:{bind:value+" + "+on+".on.dx"}});
        c.node(pad,"rect",{x:{bind:String(value)},width:10,height:80,fill:"#0000ff"});
        c.node(c.root,"rect",{width:120,height:80,fill:"#ff0000",opacity:0.3,"affords.style":"select: inert"});
      }
    });
    tx.place(part,"${page}",{x:540,y:340});
    const answer=await tx.commit("Add drag pad");
    if(!answer.ok) throw Error(JSON.stringify(answer.errors));
  `),camera.composition);
  assert.ok(result.ok,JSON.stringify(result));
  await p.waitForTimeout(500);
  const pad=await shot();
  await drag(575,380,"slide pad");
  assert.ok(!pad.equals(await shot()));
  await undo();
  assert.ok(pad.equals(await shot()));
  console.log("iron_engine SDK drag through inert overlay passed");
  // Free-standing paths above a rectangle. Empty interiors, a gap between
  // dashes and a trimmed segment must leave the rectangle reachable.
  const paths=await p.evaluate(page=>window.__iron.code.run(`
    const tx=await iron.tx();
    tx.createNode("${page}","rect",{name:"behind",x:600,y:400,width:300,height:200,fill:"#ffffff"});
    const path=(name,d,extra={})=>tx.createNode("${page}","path",{
      name,x:600,y:400,d,fillOpacity:0,stroke:"#222222",strokeWidth:6,...extra
    });
    path("curve","M 20 120 Q 120 -80 220 120");
    path("dashes","M 20 150 L 220 150",{strokeDasharray:"20 20"});
    path("trimmed","M 20 175 L 220 175",{"trim.end":0.5});
    path("filled","M 240 20 L 280 20 L 280 60 Z",{fill:"#ff0000",fillOpacity:1});
    const answer=await tx.commit("Add path picking targets");
    if(!answer.ok) throw Error(JSON.stringify(answer.errors));
  `),camera.composition);
  assert.ok(paths.ok,JSON.stringify(paths));
  await p.waitForTimeout(450);
  for (const [x,y,name] of [[120,90,"behind"],[120,20,"curve"],[30,150,"dashes"],
      [50,150,"behind"],[60,175,"trimmed"],[180,175,"behind"],[270,30,"filled"],[245,55,"behind"]]) {
    await p.mouse.click(r.x+600+x,r.y+400+y);
    await p.waitForTimeout(100);
    const selected=await p.evaluate(()=>window.__iron.rawDocumentCall("selection",[]));
    assert.equal(selected[0]?.name,name,JSON.stringify({x,y,selected}));
  }
  console.log("iron_engine standalone curve, dash, trim, fill and click-through passed");
  assert.deepEqual(errors,[]);
} finally {await browser.close()}
