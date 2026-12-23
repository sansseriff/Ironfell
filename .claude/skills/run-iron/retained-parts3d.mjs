// TD-2. Generate parts3d.json through the SDK with WRITE_FIXTURE=1.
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
  const makePage = () => browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: dpr, colorScheme:"light" });
  const page = await makePage(), ref = await makePage();
  console.log("iron_engine Chrome", browser.version(), dpr+"x");
  const errors = [];
  for (const tab of [page,ref]) {
  tab.on("pageerror", e => errors.push(String(e)));
  tab.on("console", m => /panicked|validation|uncaptured error/i.test(m.text()) && errors.push(m.text()));
  await tab.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty");
  await tab.waitForFunction(() => window.__documentOpened && window.__iron?.engine === "retained");
  }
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
  const open = async (p, ids=["a","b"]) => {
    await p.evaluate(([room,ids]) => {
      for (const id of ids) __dock.addPanel({id,component:"view",title:id,params:{spec:{source:room,notation:"composition"}},
        position:id==="a"?{referencePanel:"viewer",direction:"within"}:{referencePanel:"a",direction:"right"}}).api.setActive();
    },[room,ids]);
    await p.waitForFunction(async () => (await __iron.command({op:"frame_stats"})).work.live_worlds===1);
  };
  const shoot = async (p, ids) => {
    await p.waitForTimeout(240); await p.screenshot(); await p.waitForTimeout(220);
    await settled(p);
    return Promise.all(ids.map(async id=>{
      const b = await p.locator(`[data-panel-id="${id}"]`).boundingBox();
      return p.screenshot({clip:{x:b.x+6,y:b.y+40,width:b.width-12,height:b.height-140}});
    }));
  };
  const save = () => page.evaluate(()=>__iron.save());
  const part = left+"/"+named("part120").slice(1);
  const both = ["a","b"];
  let last, freshDocument;
  // Recreate the reference from the last displayable pair when the two
  // independent producers have not yet published matching revisions.
  const orbit = async p => {
    const b = await p.locator('[data-panel-id="a"]').boundingBox();
    const x=b.x+32, y=b.y+b.height-52;
    await p.mouse.move(x,y);
    await p.mouse.down();
    await p.mouse.move(x+80,y-35,{steps:5});
    await p.mouse.up();
    await p.mouse.move(5,5);
  };
  async function check(name, change, rows, {same=false, pending=false, ids=both, compare=true}={}) {

    const before=await work();
    const result=await change();
    const live=await shoot(page, ids), after=await work();
    const delta = k=>after[k]-before[k];
    const counts = ["rebuilds","pose_rows","material_rows","geometry_bytes"].map(delta);
    console.log(name, "rows",delta("object_rows"),"bytes",delta("bytes"),"instances",delta("instances_3d"),"work",counts);
    if (["initial","move","override","orbit","section moves","move with cap","recolor with cap"].includes(name)) {
      const passes = delta("shadow_passes");
      console.log(name, "shadow passes", passes, "maps", after.shadow_maps);
      assert.equal(after.shadow_maps, 1);
      if (name==="move") {
        const draws = delta("shadow_draws");
        console.log("shadow draws for 1282 parts",draws);
        assert.ok(draws>0 && draws<1282);
      }
      // The two kernel parts can arrive a frame after the static meshes.
      if (name==="initial") assert.ok(passes===1 || passes===2);
      else assert.equal(passes, +!["override","orbit","recolor with cap"].includes(name));
    }
    if (!pending) freshDocument=await save();
    await ref.evaluate(s=>__iron.load(s),freshDocument);
    await ref.waitForTimeout(250); await open(ref, ids[0]==="a" ? ids : both);
    if (name==="orbit") {
      await ref.waitForTimeout(400);
      await orbit(ref);
    }
    const fresh=await shoot(ref,ids);
    for(const [i,id] of ids.entries()) {
      if (name==="mirror" && !process.env.BASELINE) {
        // Mirroring the cube reverses the triangle diagonals. Interpolation
        // at a filtered shadow edge can round a channel one level differently.
        // This allowance is only for symmetry. Fresh must still match exactly.
        const diff = await page.evaluate(async urls=>{
          const [a,b] = await Promise.all(urls.map(async url=>{
            const bitmap = await createImageBitmap(await (await fetch("data:image/png;base64,"+url)).blob());
            const ctx = new OffscreenCanvas(bitmap.width,bitmap.height).getContext("2d");
            ctx.drawImage(bitmap,0,0);
            return ctx.getImageData(0,0,bitmap.width,bitmap.height).data;
          }));
          let pixels=0, peak=0;
          for(let j=0;j<a.length;j+=4) {
            const d = Math.max(...a.subarray(j,j+4).map((v,i)=>Math.abs(v-b[j+i])));
            if(d) { pixels++; peak=Math.max(peak,d); }
          }
          return {pixels,peak};
        },[last[i],live[i]].map(b=>b.toString("base64")));
        console.log("symmetry",id,diff);
        assert.ok(diff.peak<=1 && diff.pixels<=16);
      } else if (last && compare && name!=="mirror") {
        assert.equal(live[i].equals(last[i]),same || (name==="orbit" && id==="b"),name+" unexpected change in "+id);
      }
      if (process.env.OUT && !live[i].equals(fresh[i])) {
        await writeFile(process.env.OUT+"/live.png",live[i]);
        await writeFile(process.env.OUT+"/fresh.png",fresh[i]);
      }
      assert.ok(live[i].equals(fresh[i]),name+" differs from a fresh scene in "+id);
    }
    last=live;
    await ref.evaluate(()=>{for (const id of ["b","a"]) __dock.getPanel(id)?.api.close()});
    await ref.waitForFunction(async () => (await __iron.command({op:"frame_stats"})).work.live_worlds===0);
    if (rows && !process.env.BASELINE) {
      for(const [i,n] of rows.entries()) if (n!==null) assert.equal(counts[i], n, name+" "+i);
    }
    return result;
  }
  const set = (id,attrs) => () => edit(`<set id="${id}" ${attrs}/>`);
  const idle = [0,0,0,0], add = [0,1,1,0], color = [0,0,1,0], move = [0,128,0,0];
  await check("initial",()=>open(page));
  await check("move",set(left,'y="1.1"'),move);
  await check("override",set(part,'color="#ff3300"'),color);
  await check("kernel",set(named("length"),'value="1.25"'),[0,0,0,3168]);
  await check("rotate",set(left,'rz="0.3"'),move);
  const cube = sx => `in="${room}" asset="cube" x="1" y="1.4" z="1" sx="${sx}" sy=".7" sz=".7"`;
  const {$m:m}=await check("insert",()=>edit(`<mesh id="$m" ${cube(.7)} color="#cc4411"/>`),add);
  await check("mirror",set(m,'sx="-.7"'),[0,1,0,0],{same:true});
  await check("delete",()=>edit(`<delete id="${m}"/>`),idle);
  await check("undo",()=>page.keyboard.press("ControlOrMeta+z"),add);
  const {$n:n}=await check("overlap",()=>edit(`<mesh id="$n" ${cube(-.7)} color="#22cc44"/>`),add,{same:true});
  await check("reorder",()=>edit(`<reparent id="${n}" in="${room}" first="true"/>`),idle);
  await check("remove overlap",()=>edit(`<delete id="${n}"/>`),idle);
  const cap = 'record(positions:series(-.4,-.4,.1,.4,-.4,.1,0,.4,.1),indices:series(0,1,2))';
  const section = (x,top,s=1,c=1) => set(m,`geometry="{= record(surface:record(revision:${s}),clip:record(revision:${c},plane:series(1,0,0,${x})${top?',cap:'+cap:''}))}"`);
  await check("section",section(0,false),color);
  await check("section moves",section(-.25,false),color);
  await check("cap arrives",section(-.25,true),[0,1,1,132]);
  await check("new surface first",section(.2,false,2,1),idle,{pending:true,same:true});
  await check("matching clip removes cap",section(.2,false,2,2),[0,0,1,0]);
  await check("new clip first",section(-.1,true,2,3),idle,{pending:true,same:true});
  await check("matching surface",section(-.1,true,3,3),[0,1,2,132]);
  await check("move with cap",set(m,'x="1.3"'),[0,2,0,0]);
  await check("recolor with cap",set(m,'color="#1177bb"'),[0,0,2,0]);
  const {$g:g}=await check("group",()=>edit(`<group in="${room}" id="$g" x=".5"/>`),idle,{same:true});
  await check("reparent",()=>edit(`<reparent id="${m}" in="${g}"/>`),[0,2,0,0]);
  await check("turn parent",set(g,'ry=".5"'),[0,2,0,0]);
  await check("theme",()=>Promise.all([page,ref].map(p=>p.emulateMedia({colorScheme:"dark"}))),idle);
  await page.evaluate(()=>__dock.getPanel("viewer").api.setActive());
  await check("sleep move",set(left,'y=".6"'),move,{ids:["b"],compare:false});
  await check("sleep color",set(part,'color="#22ee33"'),color,{ids:["b"]});
  await check("wake",()=>page.evaluate(()=>__dock.getPanel("a").api.setActive()),idle,{compare:false});
  await page.evaluate(()=>__dock.getPanel("b").api.close());
  await check("one panel",set(left,'y="1.2"'),move,{ids:["a"],compare:false});
  await check("second panel",()=>open(page,["b"]),idle,{compare:false});
  await check("orbit",()=>orbit(page),idle);
  assert.deepEqual(errors,[]);
  console.log("PASS parts3d");
} finally { await browser.close(); }
