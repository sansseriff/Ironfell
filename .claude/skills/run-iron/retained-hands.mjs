// Handles on the canvas: snapping, several shapes at once, paths, ports, pins,
// controls, the Library and the wheel.
import assert from "node:assert/strict";
import {chromium} from "playwright-core";
const dpr=Number(process.env.DPR||1), base=process.env.BASE||"http://localhost:5379/Ironfell/";
const browser=await chromium.launch({executablePath:process.env.CHROME||"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",args:["--use-angle=metal","--enable-gpu"]});
try {
  const page=await browser.newPage({viewport:{width:1680,height:1000},deviceScaleFactor:dpr,colorScheme:"light"});
  const errors=[];
  page.on("pageerror",e=>errors.push(String(e)));
  page.on("console",m=>{if(/panicked at|GPUValidationError/.test(m.text()))errors.push(m.text())});
  const wait=(ms=120)=>page.waitForTimeout(ms);
  const step=n=>process.env.VERBOSE&&console.log(n);
  let r;
  const at=(x,y)=>[r.x+x,r.y+y];
  const open=async query=>{
    await page.goto(base+query);
    await page.waitForFunction(()=>window.__documentOpened&&window.__iron?.engine==="retained");
    await wait(700);
    r=await page.locator('[data-panel-id="viewer"]').boundingBox();
  };
  const drag=async(x,y,u,v,keys=[],during)=>{
    for(const k of keys)await page.keyboard.down(k);
    await page.mouse.move(...at(x,y));await wait(40);await page.mouse.down();await page.mouse.move(...at(u,v),{steps:6});await wait();
    if(during)await during();
    await page.mouse.up();for(const k of keys)await page.keyboard.up(k);await wait();
  };
  const click=async(x,y,...keys)=>{for(const k of keys)await page.keyboard.down(k);await page.mouse.click(...at(x,y));for(const k of keys)await page.keyboard.up(k);await wait()};
  const key=async k=>{await page.keyboard.press(k);await wait()};
  const xml=(o={})=>page.evaluate(o=>window.__iron.view({fidelity:"full",...o}),o);
  const nums=(l,...ks)=>ks.map(k=>+Number(l.match(new RegExp(` ${k}="([^"]*)"`))?.[1]).toFixed(3));
  const get=async(n,...ks)=>nums((await xml()).split("\n").find(l=>l.includes(`name="${n}"`))??"",...ks);
  const ok=async x=>{const o=await page.evaluate(x=>window.__iron.edit(x),x);assert(o.ok,JSON.stringify(o));await wait();return o};
  const cursor=()=>page.evaluate(()=>document.querySelector("canvas").dataset.cursor);
  const snapping=on=>page.evaluate(on=>window.__iron.snapping(on),on);

  await open("?new=empty&showcase=0");
  const root=(await xml()).match(/<composition id="([^"]+)"/)[1];
  // `inner` shows through an artboard that starts at (0, 0).
  const {aliases}=await ok(`<edit><composition id="$in" name="inner" dims="2d"><rect name="a" x="100" y="100" w="60" h="60" color="#3366cc"/><rect name="b" x="260" y="140" w="60" h="60" color="#cc6633"/></composition></edit>`);
  await ok(`<edit><embed in="${root}" name="board" source="${aliases.$in}"/></edit>`);

  step("snapping in an artboard");
  await drag(130,130,233,150,[],async()=>assert((await snapping(true)).lined_up,"guides show"));
  assert.deepEqual(await get("a","x"),[200],"a's right edge meets b's left");
  await key("Meta+z");
  await drag(130,130,233,150,["Meta"]);
  assert.deepEqual(await get("a","x"),[203]);
  await key("Meta+z");
  await click(130,130);
  await drag(160,130,257,130);
  assert.deepEqual(await get("a","x","w"),[100,160],"a resized edge meets b's left");
  await key("Meta+z");
  await ok(`<edit><set id="${root}" grid="dots" grid_spacing="20"/></edit>`);
  await drag(130,130,143,137);
  assert.deepEqual(await get("a","x","y"),[120,100]);
  await key("Meta+z");
  await ok(`<edit><set id="${root}" grid="off"/></edit>`);
  await snapping(false);

  step("several at once");
  await click(130,130);await click(290,170,"Shift");
  await drag(320,200,540,300);
  assert.deepEqual([await get("a","w","h"),await get("b","x","y","w","h")],[[120,120],[420,180,120,120]]);
  await key("Meta+z");
  assert.deepEqual([await get("a","w"),await get("b","x")],[[60],[260]],"one step");

  step("an edit elsewhere ends a drag");
  await key("Escape");await key("Escape");
  const id=(await xml()).match(/<rect id="([^"]+)" name="a"/)[1];
  await drag(130,130,180,180,[],async()=>{await ok(`<edit><set id="${id}" x="40"/></edit>`);await page.mouse.move(...at(200,200));await wait()});
  assert.deepEqual(await get("a","x","y"),[40,100]);
  await key("Meta+z");

  step("a path's edge, bend and corner");
  await ok(`<edit><path in="${root}" name="p" x="0" y="0" d="M400 400L600 400L600 560Z" stroke.width="3" stroke.color="#111111"/></edit>`);
  await key("Escape");
  await click(500,400);
  await page.mouse.dblclick(...at(500,400));await wait(500);
  const points=async()=>(await xml()).match(/<path[^>]*name="p"[\s\S]*?<\/path>/)[0].match(/<point[^>]*>/g);
  await drag(500,400,510,380);
  assert.deepEqual((await points()).map(p=>nums(p,"x","y")),[[410,380],[610,380],[600,560]]);
  await key("Meta+z");
  await page.mouse.move(...at(500,400));await page.keyboard.down("Meta");await wait();
  assert.equal(await cursor(),"bend");
  await page.keyboard.up("Meta");
  await drag(500,400,500,340,["Meta"]);
  assert(nums((await points())[0],"oy")[0]<-50,"bent");
  await click(400,400,"Meta");
  assert.deepEqual(nums((await points())[0],"ox","oy"),[0,0],"a corner");
  await key("Escape");await key("Escape");await key("Escape");

  step("a plot takes the wheel");
  await ok(`<edit><place def="std:plot" in="${root}" x="560" y="40" w="380" h="260" name="P1"/></edit>`);
  await wait(500);
  const ticks=()=>page.evaluate(async()=>{const u=(await window.__iron.view({fidelity:"full"})).match(/<use id="([^"]+)" name="P1"/)[1];const w=await window.__iron.view({fidelity:"full",scope:u,expand:[u]});return [...w.matchAll(/name="x tick"[^>]*content="([^"]*)"/g)].map(m=>m[1]).join()});
  const before=await ticks(), version=async()=>Number((await xml()).match(/version="(\d+)"/)[1]), v=await version();
  await page.mouse.move(...at(760,170));
  for(let i=0;i<5;i++){await page.mouse.wheel(0,-60);await wait(30)}
  await wait(600);
  assert.notEqual(await ticks(),before);
  assert.equal(await version(),v+1,"one step once it rests");

  await open("?demo&showcase=0");
  await snapping(false);
  await page.evaluate(()=>window.__dock.getPanel("components").api.setActive());await wait(500);
  r=await page.locator('[data-panel-id="components"]').boundingBox();
  const inside=(name,part)=>page.evaluate(async([name,part])=>{
    const page=(await window.__iron.view({fidelity:"skeleton"})).match(/<composition id="([^"]+)" name="components"/)[1];
    const u=(await window.__iron.view({fidelity:"skeleton",scope:page})).match(new RegExp(`<use id="([^"]+)" name="${name}"`))[1];
    return (await window.__iron.view({fidelity:"full",scope:u,expand:[u]})).match(new RegExp(`<[a-z]+ id="[^"]+" name="${part}"[^>]*>`))[0];
  },[name,part]);
  const port=async(name,part)=>nums(await inside(name,part),"wx","wy").map(Math.round);

  step("a port pulls off and plugs in");
  await page.mouse.move(...at(545,175));await wait();
  assert.equal(await cursor(),"grab");
  await drag(562,175,257,472);
  assert.deepEqual(await port("meter","in"),[240,475],"onto the spare laser");
  await key("Meta+z");
  assert.deepEqual(await port("meter","in"),[545,175]);
  await drag(545,175,600,300);
  assert.deepEqual([await port("fiber","out"),await port("meter","in")],[[600,300],[600,300]],"the joint moves both");
  await key("Meta+z");

  step("the Library");
  await page.evaluate(()=>window.__dock.getPanel("library").api.setActive());await wait(900);
  const lib=await page.locator('[data-panel-id="library"]').boundingBox();
  await page.mouse.move(lib.x+100,lib.y+74);await page.mouse.down();await page.mouse.move(...at(200,600),{steps:4});await page.mouse.move(...at(380,560),{steps:4});await wait();
  await page.mouse.up();await wait(400);
  assert.deepEqual(nums((await xml()).match(/<use [^>]*name="slider"[^>]*>/)?.[0]??"","x","y"),[380,560]);

  step("a control's pivot");
  await click(800,300);
  await drag(125,475,125,480);
  await key("Meta+z");
  await key("Meta+Alt+g");
  await page.mouse.move(...at(300,440));await wait();
  assert.equal(await cursor(),"crosshair");
  await click(300,440);
  const chosen=(await page.evaluate(()=>window.__iron.rawDocumentCall("selection",[])))[0]?.node;
  const made=async()=>(await xml()).match(new RegExp(`<empty id="${chosen}"[^>]*>`))?.[0]??"";
  assert.deepEqual(nums(await made(),"x","y"),[300,440]);
  await drag(300,406,340,440);
  assert(Math.abs(nums(await made(),"rot")[0]-1.571)<0.05,"it turns by its arm");

  assert.deepEqual(errors,[]);
  console.log("iron_engine handles passed");
} finally { await Promise.race([browser.close(),new Promise(r=>setTimeout(r,2000))]); }
process.exit(0);
