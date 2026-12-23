// TD-6b. Every light edit must agree with a new scene. The end of the
// script drives the Y handle, one pointer sample per settled frame.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { settled } from "./settled.mjs";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu"],
});
try {
  const dpr = +(process.env.DPR || 1);
  const page = await browser.newPage({viewport:{width:1600,height:1000},deviceScaleFactor:dpr,colorScheme:"light"});
  console.log("iron_engine WebGPU Chrome",browser.version(),dpr+"x");
  const errors = [];
  page.on("pageerror",e=>errors.push(String(e)));
  page.on("console",m=>/panicked|validation|uncaptured error/i.test(m.text()) && errors.push(m.text()));
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/")+"?new=empty");
  await page.waitForFunction(()=>window.__documentOpened && window.__iron?.engine==="retained");
  const run = async code => {
    const r = await page.evaluate(code=>__iron.code.run(code),code);
    assert.ok(r.ok,JSON.stringify(r).slice(0,900));
    return r.returned;
  };
  const edit = async xml => {
    const r = await page.evaluate(xml=>__iron.edit(xml),"<edit>"+xml+"</edit>");
    assert.ok(r.ok,JSON.stringify(r).slice(0,900));
    return r.aliases;
  };
  const [room,box,lamp] = await run(`
    const tx = await iron.tx();
    const room = tx.createComposition("Room","3d");
    const box = tx.createNode(room,"mesh",{asset:"cube",fill:"#df7332"});
    const fixture = tx.defineComponent("Lamp",{dims:"3d",build(c){
      c.light(c.root,{kind:"spot",position:[0,3,2],rotation:iron.lookAt([0,3,2],[0,0,0]),color:"#ffeeff",intensity:9,shadow:true});
    }});
    const lamp = tx.place(fixture,room,{name:"lamp"});
    const result = await tx.commit("Set up lights");
    if(!result.ok) throw Error(JSON.stringify(result.errors));
    return [room.id,box.id,lamp.id];
  `);
  const work = ()=>page.evaluate(async ()=>(await __iron.command({op:"frame_stats"})).work);
  const open = async ()=>{
    await page.evaluate(id=>__dock.addPanel({id:"room",component:"view",title:"Room",
      params:{spec:{source:id,notation:"composition"}},position:{referencePanel:"viewer",direction:"right"}}).api.setActive(),room);
    await page.waitForFunction(async ()=>(await __iron.command({op:"frame_stats"})).work.live_worlds===1);
  };
  const shot = async name=>{
    await page.waitForTimeout(name.startsWith("glass-floor") ? 780 : 360);
    await settled(page);
    const b=await page.locator('[data-panel-id="room"]').boundingBox();
    // Keep the floating toolbar and its CSS shadow out of the scene comparison.
    return page.screenshot({clip:{x:b.x+6,y:b.y+40,width:b.width-12,height:b.height-140},
      path:process.env.OUT && process.env.OUT+"/"+name+".png"});
  };
  const set = (id,attrs)=>()=>edit(`<set id="${id}" ${attrs}/>`);
  let prev;
  async function check(name,action,passes,writes,maps,change=true) {
    const before = await work();
    const result = await action();
    const live = await shot(name);
    const after = await work();
    const counts = [after.shadow_passes-before.shadow_passes,after.light_writes-before.light_writes,after.shadow_maps];
    console.log(name,"passes, light writes, maps",counts,"upload bytes",after.bytes-before.bytes);
    assert.deepEqual(counts,[passes,writes,maps],name);
    if(prev && change!==null) assert.equal(live.equals(prev),!change,name+" visibility");
    prev=live;
    await page.evaluate(()=>__dock.getPanel("room").api.close());
    await page.waitForFunction(async ()=>(await __iron.command({op:"frame_stats"})).work.live_worlds===0);
    await open();
    const fresh = await shot(name+"-fresh");
    assert.ok(live.equals(fresh),name+" differs from a fresh scene");
    assert.deepEqual(errors,[]);
    return result;
  }
  await check("spot",open,1,1,1);
  await check("ground",set(room,'ground="shadow"'),0,1,1);
  assert.equal(await run(`return (await iron.scene3d("${room}")).length`),1);
  await check("move-lamp",set(lamp,'x="1"'),1,1,1);
  await check("recolor",set(box,'color="#2288cc"'),0,0,1);
  await check("glass",set(box,'look="glass"'),0,1,0);
  await check("glass-no-shadow",set(room,'ground="none"'),0,0,0,false);
  await check("matte",set(box,'look="matte"'),1,1,1);
  await check("default-key",()=>edit(`<delete id="${lamp}"/>`),1,1,1);
  const {$light:light}=await check("point",()=>edit(`<light in="${room}" id="$light" kind="point" y="2" z="1" intensity="2"/>`),0,1,0);
  await check("sun",set(light,'kind="sun" intensity=".6" rx="-.8"'),0,1,0);
  await check("sun-shadow",set(light,'shadow="true"'),1,1,1,false);
  await check("turn-sun",set(light,'ry=".6"'),1,1,1);
  await check("floor",set(room,'ground="shadow"'),0,1,1);
  const undo=()=>page.keyboard.press("ControlOrMeta+z");
  const lit=prev;
  await check("zero",set(light,'intensity="0"'),0,1,0);
  const sky=prev;
  await check("undo-zero",undo,1,1,1);
  assert.ok(prev.equals(lit),"undo intensity restores light and ground shadow");
  await check("hide",set(light,'visible="false"'),0,1,0);
  assert.ok(prev.equals(sky),"hiding the last lamp must match zero intensity");
  await check("undo-hide",undo,1,1,1);
  assert.ok(prev.equals(lit),"undo hide restores light and ground shadow");
  await check("delete-last",()=>edit(`<delete id="${light}"/>`),1,1,1);
  const b=await page.locator('[data-panel-id="room"]').boundingBox();
  const x=b.x+b.width/2, y=b.y+b.height/2;
  await page.mouse.click(x,y);
  await page.waitForTimeout(420);
  assert.deepEqual(await page.evaluate(()=>__iron.selection()),[box]);
  const handle=y-112*Math.cos(.5743);
  await page.mouse.move(x,handle);
  await page.mouse.down();
  for(const dy of [20,35,50]) {
    const before=await work();
    await page.mouse.move(x,handle+dy);
    await page.waitForTimeout(140);
    const after=await work();
    console.log("lower",dy,"passes, writes",after.shadow_passes-before.shadow_passes,after.light_writes-before.light_writes);
    assert.equal(after.shadow_passes-before.shadow_passes,1);
    assert.equal(after.light_writes-before.light_writes,1);
  }
  await page.mouse.up();
  await page.waitForTimeout(600);
  await page.mouse.click(b.x+20,b.y+80);
  await page.mouse.move(5,5);
  await page.waitForTimeout(400);
  const height=()=>page.evaluate(async id=>JSON.parse(await __iron.save()).facets.transform3d[id].y,box);
  assert.ok(await height()<-.1);
  await check("lowered",async()=>{},0,0,1,null);
  await check("undo",()=>page.keyboard.press("ControlOrMeta+z"),1,1,1,null);
  assert.equal(await height(),0);
  const {$tag:tag}=await check("add-detail",()=>edit(`<mesh id="$tag" in="${room}" asset="cube" sx=".2" sy=".2" sz=".2"/>`),1,0,1,null);
  await check("toggle",set(tag,'cast_shadow="false"'),1,0,1,null);
  await check("undo-toggle",undo,1,0,1,null);
  await check("disable",set(tag,'cast_shadow="false"'),1,0,1,null);
  await check("move-annotation",set(tag,'y=".25"'),0,0,1,null);
  assert.equal(await run(`return (await iron.scene3d("${room}")).length`),2);
  await check("make-glass",set(tag,'cast_shadow="true" look="glass"'),0,0,1,null);
  await check("move-glass",set(tag,'y=".2"'),0,0,1,null);
  // A mesh below the cube changes camera framing. After it settles,
  // glass supports the ground and an annotation at the same height doesn't.
  await check("glass-floor",set(tag,'y="-.9"'),0,1,1);
  await check("remove-glass-floor",set(tag,'cast_shadow="false"'),0,1,1);
  await check("nothing-casts",set(box,'cast_shadow="false"'),0,1,0);
  await check("no-floor",set(room,'ground="none"'),0,0,0,false);
  console.log("PASS shadows");
} finally { await browser.close(); }
