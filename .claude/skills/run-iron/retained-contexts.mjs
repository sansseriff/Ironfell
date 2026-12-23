// Real keyboard and pointer input against the retained editor in a disposable document.
import { settled } from "./settled.mjs";
import assert from "node:assert/strict";
import {chromium} from "playwright-core";
const browser=await chromium.launch({executablePath:process.env.CHROME||"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",args:["--use-angle=metal","--enable-gpu"]});
try {
  const page=await browser.newPage({viewport:{width:1800,height:1120},deviceScaleFactor:Number(process.env.DPR||1)});
  const errors=[];
  page.on("pageerror",e=>errors.push(String(e)));
  page.on("console",m=>{if(/panicked at|GPUValidationError/.test(m.text()))errors.push(m.text())});
  await page.goto((process.env.BASE||"http://localhost:5379/Ironfell/")+"?demo=gallery");
  await page.waitForFunction(()=>window.__documentOpened && window.__dock?.getPanel("controls") && window.__iron?.engine==="retained");
  await page.evaluate(()=>window.__dock.getPanel("controls").api.setActive());
  const wait=(ms=140)=>page.waitForTimeout(ms);
  await wait(1100);
  const r=await page.locator('[data-panel-id="controls"]').boundingBox();
  const move=(x,y)=>page.mouse.move(r.x+x,r.y+y);
  const click=async(x,y)=>{await move(x,y);await page.mouse.down();await page.mouse.up();await wait()};
  const key=async k=>{await page.keyboard.press(k);await wait()};
  const drag=async(x,y,u,v,preview)=>{await move(x,y);await page.mouse.down();await move(u,v);await wait();if(preview)await preview();await page.mouse.up();await wait()};
  const xml=()=>page.evaluate(()=>window.__iron.view({fidelity:"full"}));
  const selected=()=>page.evaluate(()=>window.__iron.rawDocumentCall("selection",[]));
  const shot=()=>settled(page).then(()=>page.screenshot({clip:{x:r.x+600,y:r.y+150,width:320,height:320}}));
  const cursor=async(x,y)=>{await move(x,y);await wait();return page.evaluate(()=>document.querySelector("canvas").dataset.cursor)};
  const pixels=async color=>page.evaluate(async({src,color})=>{
    const img=new Image();img.src=src;await img.decode();
    const c=document.createElement("canvas");c.width=img.width;c.height=img.height;
    const ctx=c.getContext("2d");ctx.drawImage(img,0,0);
    const data=ctx.getImageData(0,0,c.width,c.height).data;
    let n=0;
    for(let i=0;i<data.length;i+=4)if(color.every((v,j)=>Math.abs(data[i+j]-v)<12))n++;
    return n;
  },{src:"data:image/png;base64,"+(await shot()).toString("base64"),color});
  const camera=await page.evaluate(()=>window.__iron.command({op:"view_camera",panel:"controls"}));
  const run=async src=>page.evaluate(src=>window.__iron.code.run(src),src);
  const result=await run(`
    const tx=await iron.tx();
    tx.defineContext("Workshop",{extends:"std:free-2d",rules:[
      {match:"view","palette.tools":"select ellipse pen","keys.tools":"v:select r:ellipse p:pen","chrome.accent":"#00aa33","chrome.grip":10},
      {match:"type:rect","affords.edit":"none"},
      {match:"type:rect state:selected","affords.drag":"none"}
    ]});
    tx.defineContext("Inside",{rules:[{match:"view","palette.tools":"select rect","keys.tools":"v:select r:rect"}]});
    const group=tx.createNode("${camera.composition}","group",{x:540,y:500,"context.name":"Inside"});
    tx.createNode(group,"rect",{width:100,height:80,fill:"#0066ff"});
    tx.setViewContext("${camera.composition}","Workshop");
    const res=await tx.commit("Set workshop");
    if(!res.ok)throw Error(JSON.stringify(res.errors));
    const catalog=await iron.contexts();
    return catalog.definitions.find(c=>c.name==="Workshop");
  `);
  assert.ok(result.ok,JSON.stringify(result));
  assert.equal(result.returned.rules[0]["chrome.grip"],"10");
  await wait(400);
  await key("r");await drag(650,250,750,350);
  assert.equal((await selected())[0]?.type,"ellipse");
  assert.ok(await pixels([0,170,51])+await pixels([128,213,153])>20,"custom accent");
  assert.match(await cursor(750,350),/^resize:/);
  assert.match(await cursor(762,362),/^rotate:/);
  await drag(750,350,790,380);
  assert.match(await xml(),/name="ellipse" [^>]*rx="70" ry="65"/);
  await key("Meta+z");
  console.log("iron_engine SDK context and live keymap passed");
  await click(560,520);await click(560,520);
  assert.equal((await selected())[0]?.type,"rect");
  const left=await xml();
  await drag(560,520,610,570);
  assert.equal((await xml())===left,true,"selected-state drag override");
  await key("r");await drag(700,420,760,460);
  assert.equal((await selected())[0]?.type,"rect","nested tool override");
  await key("Meta+z");
  const invalid=await run(`
    const tx=await iron.tx();
    tx.defineContext("Workshop",{rules:[{match:"view","affords.drag":"none"}]});
    return (await tx.commit("Invalid scope")).ok;
  `);
  assert.equal(invalid.returned,false,JSON.stringify(invalid));
  await key("Meta+z");await key("Meta+z");
  await key("r");await drag(650,250,750,350);
  assert.equal((await selected())[0]?.type,"rect");
  console.log("iron_engine context validation and undo passed");
  const original=(await selected())[0].node;
  const rectLine=async id=>(await xml()).split("\n").find(s=>s.includes('id="'+id+'"'));
  assert.equal(await cursor(664,264),"radius");
  // The four white dots must actually be painted inside the grey fill.
  const centers=await page.evaluate(async src=>{
    const img=new Image();img.src=src;await img.decode();
    const c=document.createElement("canvas");c.width=img.width;c.height=img.height;
    const ctx=c.getContext("2d");ctx.drawImage(img,0,0);
    const at=(x,y)=>ctx.getImageData(x*devicePixelRatio,y*devicePixelRatio,1,1).data[0];
    return [at(64,114),at(136,114),at(136,186),at(64,186),at(100,150)];
  },"data:image/png;base64,"+(await shot()).toString("base64"));
  assert.deepEqual(centers,[255,255,255,255,217]);
  await drag(664,264,680,280);
  assert.match(await rectLine(original),/tl="30" tr="30" br="30" bl="30"/);
  await key("Meta+z");
  await page.keyboard.down("Alt");
  await drag(664,264,680,280);
  await page.keyboard.up("Alt");
  assert.match(await rectLine(original),/tl="30" tr="0" br="0" bl="0"/);
  await key("Meta+z");
  const count=async()=>((await xml()).match(/<rect\b/g)||[]).length;
  const before=await count();
  await page.keyboard.down("Alt");
  await drag(700,300,840,320);
  await page.keyboard.up("Alt");
  const copy=(await selected())[0].node;
  assert.notEqual(copy,original);
  assert.equal(await count(),before+1);
  assert.match(await rectLine(copy),/x="790" y="270"/);
  assert.match(await rectLine(original),/x="650" y="250"/);
  await key("Meta+z");
  assert.equal(await count(),before);
  await move(700,300);await page.mouse.down();await move(840,320);await wait();
  await page.keyboard.down("Alt");await wait();assert.equal(await count(),before+1);
  await page.keyboard.up("Alt");await wait();assert.equal(await count(),before);
  await page.keyboard.down("Alt");await wait();assert.equal(await count(),before+1);
  await key("Escape");await page.mouse.up();await page.keyboard.up("Alt");await wait();
  assert.equal(await count(),before);
  assert.match(await rectLine(original),/x="650" y="250"/);
  console.log("iron_engine Alt drag, retarget, cancel and undo passed");
  await key("r");await drag(800,390,860,450);
  await drag(830,420,832,282,async()=>{
    assert.ok(await pixels([242,71,33])>25,"missing red alignment guide");
  });
  assert.match(await xml(),/name="rectangle" x="802" y="250"/);
  assert.equal(await pixels([242,71,33]),0);
  await click(620,190);await move(610,180);await wait();
  const blank=await shot();
  await move(680,280);await wait();
  assert.ok(!blank.equals(await shot()),"no hover");
  await move(610,180);await wait();
  assert.ok(blank.equals(await shot()),"stale hover");
  console.log("iron_engine resize, rotation cursor, guide and hover passed");
  assert.deepEqual(errors,[]);
} finally {await browser.close()}
