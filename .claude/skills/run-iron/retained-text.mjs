// Typing on the canvas with a real keyboard and pointer (plans/specs/text.md §7).
import { settled } from "./settled.mjs";
import assert from "node:assert/strict";
import {chromium} from "playwright-core";
const dpr=Number(process.env.DPR||1);
const browser=await chromium.launch({executablePath:process.env.CHROME||"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",args:["--use-angle=metal","--enable-gpu"]});
try {
  const context=await browser.newContext({viewport:{width:1500,height:1000},deviceScaleFactor:dpr,colorScheme:process.env.SCHEME||"dark",permissions:["clipboard-read","clipboard-write"]});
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
  const click=async(x,y,o={})=>{await page.mouse.click(...at(x,y),o);await wait()};
  const key=async k=>{await page.keyboard.press(k);await wait()};
  const drag=async(x,y,u,v)=>{await page.mouse.move(...at(x,y));await page.mouse.down();await page.mouse.move(...at(u,v),{steps:4});await wait();await page.mouse.up();await wait()};
  const xml=()=>page.evaluate(()=>window.__iron.view({fidelity:"full"}));
  const texts=async()=>(await xml()).split("\n").filter(l=>l.includes("<text"));
  const field=()=>page.evaluate(()=>{const t=document.querySelector('textarea[aria-label="Text"]');return document.activeElement!==t?null:{focused:true,value:t.value,range:[t.selectionStart,t.selectionEnd]}});
  const shot=(w=400,h=120,x=280,y=180)=>settled(page).then(()=>page.screenshot({clip:{x:r.x+x,y:r.y+y,width:w,height:h}}));
  const step=n=>process.env.VERBOSE&&console.log(n);

  step("click and type");
  await page.mouse.move(...at(600,600)); // shortcuts belong to the panel under the pointer
  const blank=await shot();
  await key("t");await click(300,240);
  assert.deepEqual(await field(),{focused:true,value:"",range:[0,0]});
  // No delay between keys: nothing typed may be lost or put back.
  await page.keyboard.type("The quick brown fox jumps",{delay:0});await wait(250);
  assert.equal((await field()).value,"The quick brown fox jumps");
  assert.ok(!blank.equals(await shot()),"the draft shows while typing");
  await key("Escape");
  assert.equal(await field(),null);
  let t=await texts();
  assert.equal(t.length,1);assert.match(t[0],/content="The quick brown fox jumps"/);
  assert.match(t[0],/color.bind="@ink"/,"new words take the theme's ink");
  await key("Meta+z");
  assert.equal((await texts()).length,0,"making and typing are one step");
  await key("Meta+Shift+z");
  assert.equal((await texts()).length,1);

  step("an empty text goes");
  await key("t");await click(300,500);await key("Escape");
  assert.equal((await texts()).length,1);

  step("double click takes the word");
  await key("v");await click(600,600);await wait(450);
  await page.mouse.dblclick(...at(312,248));await wait();
  assert.deepEqual((await field())?.range,[0,3]);
  await page.keyboard.type("One");await wait();
  assert.equal((await field()).value,"One quick brown fox jumps");

  step("select, style a range, line ends");
  await key("Home");for(let i=0;i<3;i++)await page.keyboard.press("Shift+ArrowRight");await wait();
  assert.deepEqual((await field()).range,[0,3]);
  await key("Meta+b");await key("End");
  assert.deepEqual((await field()).range,[25,25]);
  await page.keyboard.press("Enter");await page.keyboard.type("second line");await wait();
  await key("ArrowUp");
  assert.ok((await field()).range[0]<26,"up reaches the first line");
  await key("ArrowDown");
  assert.ok((await field()).range[0]>=26,"down returns");
  await click(600,600);
  assert.equal(await field(),null,"a press outside ends the edit");
  t=(await xml()).match(/<text[\s\S]*?(?:\/>|<\/text>)/)[0];
  assert.match(t,/second line/);assert.match(t,/700/);
  await key("Meta+z");
  assert.match((await texts())[0],/content="The quick brown fox jumps"/);

  step("enter edits a lone selection, undo ends it");
  await click(312,248);await key("Enter");
  assert.deepEqual((await field())?.range,[0,25]);
  await page.keyboard.type("Gone");await wait();
  await key("Escape");
  assert.match((await texts())[0],/content="Gone"/);
  await key("Meta+z");
  assert.match((await texts())[0],/content="The quick/);

  step("drag selects");
  await wait(450);await page.mouse.dblclick(...at(312,248));await wait();
  await page.screenshot({path:`/tmp/iron-text-word-${dpr}.png`,clip:{x:r.x,y:r.y,width:700,height:500}});
  await drag(302,248,520,248);
  const [a,b]=(await field()).range;
  assert.ok(a===0&&b>8,`dragged ${a}..${b}`);
  await page.screenshot({path:`/tmp/iron-text-${dpr}.png`,clip:{x:r.x,y:r.y,width:700,height:500}});
  await key("Escape");

  step("drag a fixed box");
  await key("t");await drag(300,350,460,450);
  await page.keyboard.type("wraps inside the box it was drawn in");await wait();
  await key("Escape");
  t=(await texts()).find(l=>l.includes("wraps"));
  assert.match(t,/w="160"/);assert.match(t,/h="100"/);

  step("paste");
  await page.evaluate(()=>navigator.clipboard.writeText("from elsewhere"));
  await click(600,600);await key("Meta+v");await wait(300);
  assert.ok((await texts()).some(l=>l.includes('content="from elsewhere"')),"plain text pastes as a text");
  assert.deepEqual(errors,[]);
  console.log("retained text passed");
} finally {await Promise.race([browser.close(),new Promise(r=>setTimeout(r,2000))])}
process.exit(0);
