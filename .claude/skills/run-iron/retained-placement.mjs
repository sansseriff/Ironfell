// TD-1. Generate parts3d.json through the SDK with WRITE_FIXTURE=1.
// Panels belong to the editor workspace. Open both on the fixture here.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { settled } from "./settled.mjs";
import { readFile, writeFile } from "node:fs/promises";
const fixture = new URL("../../../tests/fixtures/parts3d.json", import.meta.url);
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
try {
  const dpr = +(process.env.DPR || 1);
  const page = await browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: dpr });
  console.log("iron_engine Chrome", browser.version(), dpr+"x");
  const errors = [];
  page.on("pageerror", e => errors.push(String(e)));
  page.on("console", m => /panicked|validation|uncaptured error/i.test(m.text()) && errors.push(m.text()));
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty");
  await page.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  const edit = async xml => {
    const r = await page.evaluate(x => __iron.edit(x), `<edit>${xml}</edit>`);
    assert.ok(r.ok, JSON.stringify(r).slice(0,600));
    return r.aliases;
  };
  const run = async code => {
    const r = await page.evaluate(code => __iron.code.run(code), code);
    assert.ok(r.ok, JSON.stringify(r).slice(0,1200));
    return r.returned;
  };
  if (process.env.WRITE_FIXTURE) {
    const room = await run(`
      const tx = await iron.tx();
      const room = tx.createComposition("Parts", "3d");
      const pin = tx.defineComponent("Pin", {dims:"3d", build(c) {
        c.mesh(c.root, {name:"tip", asset:"cylinder", fill:"#da583b", scale:[.22,.4,.22]});
      }});
      const rack = tx.defineComponent("Rack", {dims:"3d", inputs:{lift:0}, build(c) {
        const frame = c.group(c.root, {name:"frame", position:[0,c.in("lift"),0]});
        c.place(pin,frame,{position:[-1.5,0,-.7],rotation:[0,0,Math.PI/2]});
        for (let i=1; i<128; i++) c.mesh(frame,{name:"part"+i, asset:"cube",
          position:[(i%16-7.5)*.2,0,(Math.floor(i/16)-3.5)*.2], scale:[.16,.4,.16], fill:"#2785ac"});
      }});
      tx.place(rack,room,{name:"left",position:[-1.8,.5,0]});
      tx.place(rack,room,{name:"right",position:[1.8,.5,0],rotation:[0,.2,0]});
      const length=tx.createParam(room,"length",1);
      const model=tx.createCodeModel(room,{name:"tools",inputs:{length},source:
        "function run({length},ui){const make=length=>ui.arrow({length,shaftRadius:.08,headRadius:.2,headLength:.3});return {data:{first:make(length),second:make(1.5)},scene:[]}}"});
      for (const [i,key] of ["first","second"].entries()) tx.createNode(room,"mesh",{name:key,asset:"indexed",geometry:model.out(key),position:[i-.5,1,0],fill:"#d64724"});
      const result=await tx.commit("Build racks");
      if(!result.ok) throw Error(JSON.stringify(result.errors));
      return room.id;
    `);
    // Four built-ins and four shared, indexed pyramids.
    const shapes = await edit(Array.from({length:4},(_,i) =>
      `<let in="${room}" id="$s${i}" name="pyramid${i}" value="{= record(positions: series(-1,0,-1,1,0,-1,1,0,1,-1,0,1,0,${i+1},0), indices: series(0,4,1,1,4,2,2,4,3,3,4,0,0,1,2,0,2,3))}"/>`).join(""));
    for (let row=0; row<32; row+=4) {
      await edit(Array.from({length:128},(_,i)=>{
        const j = row*32+i, k = (j%32)>>2;
        const shape = k<4 ? `asset="${["cube","cylinder","sphere","torus"][k]}"` : `asset="indexed" geometry="{= ${shapes["$s"+(k-4)]}.let.value}"`;
        // Two corner markers keep the automatic camera bounds fixed while
        // the racks move. The comparison must use exactly the same lens.
        const y = j===0 ? 2.5 : j===1023 ? -2.5 : -.4;
        return `<mesh in="${room}" name="loose${j}" ${shape} x="${j===0 ? -4.2 : j===1023 ? 4.2 : (j%32-15.5)*.22}" y="${y}" z="${(Math.floor(j/32)-15.5)*.22}" sx=".08" sy=".08" sz=".08" color="#82919c"/>`;
      }).join(""));
    }
    // A portable test document carries no workspace identity.
    const text = await page.evaluate(()=>__iron.save());
    await writeFile(fixture,text.replace(/ "scope": "[^"]+",/,""));
  }
  const snapshot = await readFile(fixture,"utf8");
  await page.evaluate(s=>__iron.load(s),snapshot);
  const doc = JSON.parse(snapshot);
  const named = name => Object.keys(doc.facets.name).find(id=>doc.facets.name[id].text===name);
  const room = named("Parts"), left = Object.keys(doc.facets.use).find(id=>doc.facets.name[id].text==="left");
  const work = () => page.evaluate(async () => (await __iron.command({op:"frame_stats"})).work);
  const open = async () => {
    await page.evaluate(room => {
      for (const id of ["a","b"]) __dock.addPanel({id,component:"view",title:id,params:{spec:{source:room,notation:"composition"}},
        position:id==="a"?{referencePanel:"viewer",direction:"within"}:{referencePanel:"a",direction:"right"}}).api.setActive();
    },room);
    await page.waitForFunction(async () => (await __iron.command({op:"frame_stats"})).work.live_worlds===1);
  };
  const shoot = async () => {
    await page.waitForTimeout(200);
    await settled(page);
    // Exclude editor chrome, including the floating Import image button.
    return Promise.all(["a","b"].map(async id=>{
      const b = await page.locator(`[data-panel-id="${id}"]`).boundingBox();
      return page.screenshot({clip:{x:b.x+6,y:b.y+40,width:b.width-12,height:b.height-140}});
    }));
  };
  await open();
  await page.waitForTimeout(800);
  let last = await shoot();
  const part = left+"/"+named("part120").slice(1);
  for (const [name,xml] of [
    ["move",`<set id="${left}" y="1.1"/>`],
    ["override",`<set id="${part}" color="#ff3300"/>`],
    ["kernel",`<set id="${named("length")}" value="2"/>`],
    ["rotate",`<set id="${left}" rz="0.3"/>`],
  ]) {
    const before=await work();
    await edit(xml);
    await page.waitForFunction(async n=>(await __iron.command({op:"frame_stats"})).work.object_rows>n,before.object_rows);
    const live=await shoot(), after=await work();
    console.log(name, "rows",after.object_rows-before.object_rows,"bytes",after.bytes-before.bytes,"instances",after.instances_3d-before.instances_3d);
    await page.evaluate(()=>{for (const id of ["b","a"]) __dock.getPanel(id).api.close()});
    await page.waitForFunction(async () => (await __iron.command({op:"frame_stats"})).work.live_worlds===0);
    await open();
    const fresh=await shoot();
    for (const i of [0,1]) {
      assert.ok(!live[i].equals(last[i]),name+" did not change panel "+i);
      if (process.env.OUT && !live[i].equals(fresh[i])) {
        await writeFile(process.env.OUT+"/live.png",live[i]);
        await writeFile(process.env.OUT+"/fresh.png",fresh[i]);
      }
      assert.ok(live[i].equals(fresh[i]),name+" differs from a fresh scene in panel "+i);
    }
    last=fresh;
  }
  assert.deepEqual(errors,[]);
  console.log("PASS placement");
} finally { await browser.close(); }
