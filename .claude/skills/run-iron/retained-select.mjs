// Selecting with a real pointer and keyboard, and what commands do to it.
import { settled } from "./settled.mjs";
import assert from "node:assert/strict";
import {chromium} from "playwright-core";
const dpr=Number(process.env.DPR||1);
const browser=await chromium.launch({executablePath:process.env.CHROME||"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",args:["--use-angle=metal","--enable-gpu"]});
try {
  const context=await browser.newContext({viewport:{width:1500,height:1000},deviceScaleFactor:dpr,colorScheme:"light",permissions:["clipboard-read","clipboard-write"]});
  const page=await context.newPage();
  const errors=[];
  page.on("pageerror",e=>errors.push(String(e)));
  page.on("console",m=>{if(/panicked at|GPUValidationError/.test(m.text()))errors.push(m.text())});
  await page.goto((process.env.BASE||"http://localhost:5379/Ironfell/")+"?new=empty&showcase=0");
  await page.waitForFunction(()=>window.__documentOpened&&window.__iron?.engine==="retained");
  const wait=(ms=140)=>page.waitForTimeout(ms);
  await wait(900);
  const r=await page.locator('[data-panel-id="viewer"]').boundingBox();
  const at=(x,y)=>[r.x+x,r.y+y];
  const move=async(x,y)=>{await page.mouse.move(...at(x,y));await wait(60)};
  const click=async(x,y,...keys)=>{for(const k of keys)await page.keyboard.down(k);await page.mouse.click(...at(x,y));for(const k of keys)await page.keyboard.up(k);await wait()};
  const drag=async(x,y,u,v,keys=[],during)=>{
    for(const k of keys)await page.keyboard.down(k);
    await page.mouse.move(...at(x,y));await page.mouse.down();await page.mouse.move(...at(u,v),{steps:5});await wait();
    if(during)await during();
    await page.mouse.up();for(const k of keys)await page.keyboard.up(k);await wait();
  };
  const key=async k=>{await page.keyboard.press(k);await wait()};
  const xml=()=>page.evaluate(()=>window.__iron.view({fidelity:"full"}));
  const line=async n=>(await xml()).split("\n").find(l=>l.includes(`name="${n}"`));
  const num=async(n,k)=>Number((await line(n))?.match(new RegExp(` ${k}="([^"]*)"`))?.[1]);
  const names=async()=>{const x=await xml();return (await page.evaluate(()=>window.__iron.rawDocumentCall("selection",[]))).map(s=>x.match(new RegExp(`id="${s.node}" name="([^"]*)"`))?.[1]??s.type).sort().join(" ")};
  const step=n=>process.env.VERBOSE&&console.log(n);
  const shot=()=>settled(page).then(()=>page.screenshot({clip:{x:r.x+60,y:r.y+60,width:640,height:420}}));
  const ok=async x=>{const o=await page.evaluate(x=>window.__iron.edit(x),x);assert(o.ok,JSON.stringify(o));await wait()};
  const root=(await xml()).match(/<composition id="([^"]+)"/)[1];
  await ok(`<edit><rect in="${root}" name="a" x="100" y="100" w="60" h="60" color="#3366cc"/><rect in="${root}" name="b" x="220" y="100" w="60" h="60" color="#3366cc"/><rect in="${root}" name="c" x="340" y="100" w="60" h="60" color="#3366cc"/>
    <group in="${root}" name="g" x="100" y="260"><rect name="g1" w="50" h="50" color="#cc6633"/><rect name="g2" x="90" w="50" h="50" color="#cc6633"/></group>
    <rect in="${root}" name="tilt" x="400" y="260" w="120" h="20" rot="45" color="#339966"/></edit>`);

  step("marquee");
  const blank=await shot();
  await drag(80,80,300,180,[],async()=>{
    assert.equal(await names(),"a b","selects while dragging");
    assert(!blank.equals(await shot()),"the marquee shows");
  });
  assert.equal(await names(),"a b");
  await page.screenshot({path:`/tmp/iron-select-${dpr}.png`,clip:{x:r.x,y:r.y,width:700,height:500}});
  await drag(330,80,350,110,["Shift"]);
  assert.equal(await names(),"a b c","shift adds");
  await drag(480,262,520,300);
  assert.equal(await names(),"","the corner of a turned box is empty");
  await drag(80,80,300,180);
  await page.mouse.move(...at(330,90));await page.mouse.down();await page.mouse.move(...at(420,170),{steps:3});await wait();
  assert.equal(await names(),"c");
  await key("Escape");await page.mouse.up();await wait();
  assert.equal(await names(),"a b","escape puts the selection back");

  step("click and shift-click");
  await click(130,130);assert.equal(await names(),"a","a click on one of several leaves it alone");
  await click(250,130,"Shift");assert.equal(await names(),"a b");
  await click(130,130,"Shift");assert.equal(await names(),"b");
  await click(600,400);assert.equal(await names(),"");

  step("several move together");
  await drag(80,80,300,180);
  await drag(130,130,150,170,["Meta"]);
  assert.deepEqual([await num("a","x"),await num("a","y"),await num("b","x"),await num("b","y"),await num("c","x")],[120,140,240,140,340]);
  await key("Meta+z");
  assert.deepEqual([await num("a","x"),await num("b","y")],[100,100],"one step");
  await drag(190,130,190,150,["Meta"]);
  assert.equal(await num("b","y"),120,"a drag between them moves them");
  await key("Meta+z");
  await drag(130,130,130,190,["Alt","Meta"]);
  assert.equal((await xml()).match(/name="[ab]"/g).length,4,"alt copies all of them");
  await key("Meta+z");
  assert.equal((await xml()).match(/name="[ab]"/g).length,2);

  step("keys");
  await click(130,130);
  await key("ArrowRight");await key("Shift+ArrowDown");
  assert.deepEqual([await num("a","x"),await num("a","y")],[101,110]);
  await key("Meta+z");await key("Meta+z");
  await key("Tab");assert.equal(await names(),"b");
  await key("Shift+Tab");assert.equal(await names(),"a");
  await key("Meta+a");assert.equal(await names(),"a b c g tilt");
  await click(110,280);assert.equal(await names(),"g");
  await key("Enter");assert.equal(await names(),"g1 g2");
  await key("Escape");assert.equal(await names(),"g");
  await key("Escape");assert.equal(await names(),"");
  await drag(80,80,300,180);await key("Delete");
  assert(!(await line("a"))&&!(await line("b"))&&await line("c"));
  await key("Meta+z");assert(await line("a")&&await line("b"));

  step("commands");
  await drag(80,80,300,180);await key("Meta+g");
  assert.match(await names(),/^(group|Group)/i);
  await key("Meta+Shift+g");assert.equal(await names(),"a b");
  const order=async()=>[...(await xml()).matchAll(/^    <\w+ id="[^"]+" name="([^"]+)"/gm)].map(m=>m[1]).join(" ");
  await click(130,130);await key("]");assert.match(await order(),/a$/);
  await key("[");assert.match(await order(),/^a/);
  await key("Meta+d");assert.equal((await xml()).match(/name="a"/g).length,2);
  await key("Meta+z");
  await click(370,130);await key("Meta+x");await wait(200);assert(!(await line("c")));
  await move(600,400);await key("Meta+v");await wait(200);assert(await line("c"),"cut pastes back");

  step("actions");
  await ok(`<edit><let in="${root}" id="$n" name="count" value="false"/><group in="${root}" name="button" x="100" y="420"><rect w="80" h="40" color="#999999"/><on event="click" target="$n" verb="toggle"/></group></edit>`);
  const counted=()=>line("count");
  await click(140,440);
  if(process.env.VERBOSE)console.log(await counted(),await names());
  assert.match(await counted(),/value="true"/,"a click runs the button's action");
  await drag(140,440,240,440);
  assert.match(await counted(),/value="true"/,"a drag off it is not a click");
  assert.equal(await num("button","x"),100);

  step("zoom");
  const scale=()=>page.evaluate(()=>window.__iron.command({op:"clock_read"})).then(()=>shot());
  const before=await scale();
  await key("Shift+Digit1");const fit=await scale();assert(!before.equals(fit),"fits");
  await key("Shift+Digit0");await key("=");assert(!fit.equals(await scale()));
  await key("-");await key("Shift+Digit1");assert(fit.equals(await scale()),"fits the same again");

  step("menu");
  await page.mouse.click(...at(r.width/2,r.height/2),{button:"right"});await wait(250);
  const items=await page.locator('[role="menuitem"]').allInnerTexts();
  assert(items.some(t=>/Bring to front/.test(t))&&items.some(t=>/Group/.test(t)),items.join("|"));
  await key("Escape");

  step("space pans");
  const still=await scale();
  await page.keyboard.down("Space");await wait();
  await drag(500,300,560,340);
  await page.keyboard.up("Space");await wait();
  assert(!still.equals(await scale()));

  assert.deepEqual(errors,[]);
  console.log("retained selection passed");
} finally {await Promise.race([browser.close(),new Promise(r=>setTimeout(r,2000))])}
process.exit(0);
