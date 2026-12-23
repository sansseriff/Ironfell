// Real keyboard and pointer input against the retained editor in a disposable document.
import {mkdtempSync,rmSync,writeFileSync,readFileSync} from "node:fs";
import {tmpdir} from "node:os";
import {execFileSync} from "node:child_process";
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

  const key=async k=>{await page.keyboard.press(k);await wait()};
  const xml=()=>page.evaluate(()=>window.__iron.view({fidelity:"full"}));
  const stats=()=>page.evaluate(async()=> (await window.__iron.command({op:"frame_stats"})).work);
  const save=()=>page.evaluate(()=>window.__iron.save());
  const samples=await page.evaluate(()=>{
    const c=document.createElement("canvas");c.width=200;c.height=120;
    const g=c.getContext("2d");
    g.fillStyle="#ff0000";g.fillRect(0,0,100,120);g.fillStyle="#0000ff";g.fillRect(100,0,100,120);
    return ["png","jpeg"].map(f=>c.toDataURL("image/"+f).split(",")[1]);
  });
  page.on("dialog",async d=>{console.log(d.message());errors.push(d.message());await d.dismiss()});

  const drop=async (name,data,x=700,y=300)=>{
    await page.evaluate(({name,data,x,y})=>{
      const dt=new DataTransfer();
      dt.items.add(new File([Uint8Array.from(atob(data),s=>s.charCodeAt(0))],"fixture-"+name+"."+name,{type:"image/"+name}));
      for (const type of ["dragover","drop"]) document.querySelector("canvas").dispatchEvent(new DragEvent(type,{bubbles:true,cancelable:true,clientX:x,clientY:y,dataTransfer:dt}));
    },{name,data,x:x+r.x,y:y+r.y});
    if(name!=="svg") await page.waitForFunction(async name=>(await window.__iron.view({fidelity:"full"})).includes('name="fixture-'+name+'"'),name,{timeout:10000});
    await wait(250);
  };
  const pixel=async(x,y)=>{
    const shot=await page.screenshot({clip:{x:r.x+x,y:r.y+y,width:3,height:3}});
    return page.evaluate(async src=>{
      const img=new Image();img.src=src;await img.decode();
      const c=document.createElement("canvas"),g=c.getContext("2d");g.drawImage(img,0,0);
      return Array.from(g.getImageData(1,1,1,1).data).slice(0,3);
    },"data:image/png;base64,"+shot.toString("base64"));
  };
  // A decoder may take a while longer than the node.
  const until=async(x,y,ok)=>{let rgb;for(let i=0;i<30&&!ok(rgb=await pixel(x,y));i++)await wait(50);return rgb};
  const red=async(x,y)=>{const rgb=await until(x,y,c=>c[0]>220&&c[2]<30);assert.ok(rgb[0]>220 && rgb[2]<30,JSON.stringify({x,y,rgb}))};
  const blue=async(x,y)=>{const rgb=await until(x,y,c=>c[2]>220&&c[0]<30);assert.ok(rgb[2]>220 && rgb[0]<30,JSON.stringify({x,y,rgb}))};
  const drag=async(x,u)=>{await move(x,300);await page.mouse.down();await move(u,300);await wait();await page.mouse.up();await wait()};
  const first=(await stats()).raster_bytes;
  await drop("png",samples[0]);
  const line=async()=>(await xml()).split("\n").find(s=>s.includes('name="fixture-png"'));
  const original=await line();
  assert.match(original,/x="600" y="240"/);
  const hash=original.match(/values="([a-f0-9]{64})"/)[1];
  const initial=await save();
  assert.ok(initial.includes(hash)&&!initial.includes("iVBORw0KGgo"));
  const bytes=(await stats()).raster_bytes;
  assert.equal(bytes-first,200*120*4);
  await red(620,300);await blue(760,300);
  await page.mouse.dblclick(r.x+700,r.y+300);await wait();
  await drag(600,660);await key("Enter");
  assert.match(await line(),/w="140".*x0="60"/);
  await red(680,300);await blue(710,300);
  await key("Enter");await drag(730,770);await page.mouse.wheel(0,-100);await wait();await key("Escape");
  assert.match(await line(),/w="140".*x0="60"/);
  await key("ControlOrMeta+z");assert.equal(await line(),original);
  await key("ControlOrMeta+Shift+z");assert.match(await line(),/w="140".*x0="60"/);
  await page.keyboard.down("Alt");await drag(730,900);await page.keyboard.up("Alt");
  assert.equal((await xml()).split(hash).length,3);
  assert.equal((await stats()).raster_bytes,bytes,"crop or duplicate uploaded pixels");
  await key("ControlOrMeta+z");
  console.log("iron_engine crop, cancellation, duplication and texture reuse passed");
  await drop("jpeg",samples[1],700,480);
  await red(620,480);await blue(760,480);
  const tmp=mkdtempSync(tmpdir()+"/iron-photo-");
  try {
    writeFileSync(tmp+"/a.png",Buffer.from(samples[0],"base64"));
    execFileSync("sips",["-s","format","heic",tmp+"/a.png","--out",tmp+"/a.heic"]);
    await drop("heic",readFileSync(tmp+"/a.heic").toString("base64"),700,640);
    await red(620,640);await blue(760,640);
  }finally{rmSync(tmp,{recursive:true,force:true})}
  const snapshot=await save();
  assert.ok(!snapshot.includes("iVBORw0KGgo"));
  const hashes=await page.evaluate(s=>window.__iron.command({op:"image_assets",snapshot:s}),snapshot);
  assert.ok(hashes.includes(hash));
  await page.evaluate(s=>window.__iron.load(s),snapshot);
  await wait(1000);
  await red(680,300);await blue(710,300);await red(620,480);await blue(760,640);
  const dl=page.waitForEvent("download",{timeout:7000});
  await page.evaluate(()=> (window.__dock.getPanel("document")??window.__dock.addPanel({
    id:"document",component:"view",title:"Document",params:{spec:{source:"document",notation:"markup"}},
    position:{referencePanel:"model",direction:"within"}
  })).api.setActive());
  await page.getByTitle("Save the document as a file").click({timeout:4000});
  const file=await dl;
  assert.match(file.suggestedFilename(),/\.iron$/);
  const archive=readFileSync(await file.path());
  assert.equal(archive.subarray(0,8).toString(),"IRON0001");
  const other=await browser.newPage({viewport:{width:1800,height:1120},deviceScaleFactor:Number(process.env.DPR||1)});
  await other.goto(process.env.BASE||"http://localhost:5379/Ironfell/");
  await other.locator('input[type="file"][accept*=".iron"]').first().setInputFiles({name:"copy.iron",mimeType:"application/octet-stream",buffer:archive},{timeout:6000});
  await other.waitForFunction(()=>window.__documentOpened && window.__dock?.getPanel("controls"),null,{timeout:8000});
  await other.evaluate(()=>window.__dock.getPanel("controls").api.setActive());
  await other.waitForFunction(async()=> (await window.__iron.command({op:"frame_stats"})).work.raster_bytes>=3*200*120*4,null,{timeout:7000});
  assert.ok((await other.evaluate(()=>window.__iron.save())).includes(hash));
  await other.close();
  console.log("iron_engine binary archive opened in clean scope");
  const svg='<svg xmlns="http://www.w3.org/2000/svg" width="80" height="64"><rect width="80" height="64" fill="#00ff00"/></svg>';
  await page.evaluate(()=>window.__dock.getPanel("controls").api.setActive());
  await wait(300);
  await drop("svg",Buffer.from(svg).toString("base64"),700,420);
  const green=await pixel(740,450);
  assert.ok(green[0]<30 && green[1]>220 && green[2]<30,JSON.stringify(green));
  await key("ControlOrMeta+z");
  assert.notDeepEqual(await pixel(740,450),green);
  const imported=await page.evaluate(text=>window.__iron.importSvg(text),svg);
  assert.ok(imported.ok && imported.nodes>0,JSON.stringify(imported));
  await wait();
  await key("ControlOrMeta+z");
  console.log("iron_engine editable SVG import",imported);
  assert.deepEqual(errors,[]);
  console.log("iron_engine PNG, JPEG, HEIC and hash-only reload passed");
}finally{await browser.close()}
