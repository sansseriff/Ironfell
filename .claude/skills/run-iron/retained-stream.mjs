// A real SDK publication, two camera consumers, one GPU instance buffer.
import { chromium } from "playwright-core";
import assert from "node:assert/strict";
const browser=await chromium.launch({executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",args:["--use-angle=metal","--enable-gpu","--ignore-gpu-blocklist"]});
try {
  const page=await browser.newPage({viewport:{width:2200,height:960}});
  const errors=[];
  page.on("pageerror", e=>errors.push(String(e)));
  page.on("console", m=>{if(/panicked at|GPUValidationError|uncaptured error/i.test(m.text())) errors.push(m.text())});
  await page.goto((process.env.BASE||"http://localhost:5173/Ironfell/")+"?new=empty&showcase=0");
  await page.waitForFunction(()=>window.__documentOpened && window.__iron?.scope().current && window.__iron.engine==="retained");
  const run=async code=>{
    const result=await page.evaluate(code=>window.__iron.code.run(code),code);
    assert.ok(result.ok,JSON.stringify(result));return result.returned;
  };
  const source=`defineModel({
    state:()=>({xy:null}),
    run({offset,t},ui,s){
      if(!s.xy){
        s.xy=new Float32Array(20000);
        for(let i=0;i<10000;i++){s.xy[2*i]=60+5*(i%100);s.xy[2*i+1]=70+5*Math.floor(i/100)}
      }
      s.xy[0]=60+offset+Math.sin(t*4)*10;
      return {data:{offset},scene:[ui.points({key:'gas',xy:s.xy,color:'#ff00ff',diameter:3})]};
    }
  })`;
  const ids=await run(`
    const page=(await iron.index()).compositions.find(c=>c.dims==='2d').id;
    const tx=await iron.tx(),offset=tx.createParam(page,'Offset',0),play=tx.createParam(page,'Play',false);
    const clock=tx.place('std:clock',page,{inputs:{playing:play.out()}});
    tx.createCodeModel(page,{name:'Points',inputs:{offset,t:clock.out('seconds')},source:${JSON.stringify(source)}});
    const cover=tx.createComposition('Cover','2d');
    const r=await tx.commit('Seed');if(!r.ok)throw Error(JSON.stringify(r.errors));
    return {page,offset:offset.id,play:play.id,cover:cover.id};`);
  const set=(key,value)=>run(`const tx=await iron.tx(); tx.setParam('${ids[key]}',${value}); const r=await tx.commit('Update');if(!r.ok)throw Error(JSON.stringify(r.errors));`);
  const add=(id,source,referencePanel,direction)=>page.evaluate(([id,source,referencePanel,direction])=>window.__dock.addPanel({id,component:"view",title:id,params:{spec:{source,notation:"composition"}},position:{referencePanel,direction}}).api.setActive(),[id,source,referencePanel,direction]);
  const stats=()=>page.evaluate(()=>window.__iron.command({op:'frame_stats'}));
  const wait=async(ms=400)=>page.waitForTimeout(ms);
  await wait(900);
  await add('linked',ids.page,'viewer','right');
  await wait(700);
  const baseline=await stats();
  console.log('baseline',baseline.work,errors);
  assert.equal(baseline.work.point_bytes,80000);
  assert.equal(baseline.work.point_allocations,1);
  await wait();
  assert.equal((await stats()).ticks,baseline.ticks);
  const shot = async () => page.screenshot();
  const masks = async (png) =>
    page.evaluate(
      async ([b, greenLimit]) => {
        const img = await createImageBitmap(
          await (await fetch("data:image/png;base64," + b)).blob(),
        );
        const c = new OffscreenCanvas(img.width, img.height).getContext("2d");
        c.drawImage(img, 0, 0);
        const { data } = c.getImageData(0, 0, img.width, img.height);
        const views = Array.from({ length: 2 }, () => ({
          dots: 0,
          marker: 0,
          x: 0,
          hash: 0,
        }));
        for (let i = 0; i < data.length; i += 4) {
          const x = (i / 4) % img.width;
          const v = views[+(x > img.width / 2)];
          if (data[i] > 200 && data[i + 1] < greenLimit && data[i + 2] > 200) {
            v.dots++;
            v.first ??= i;
            v.relative = (Math.imul(v.relative ?? 0, 31) + i - v.first) >>> 0;
            v.hash = (Math.imul(v.hash, 31) + i) >>> 0;
          }
          if (data[i] < 80 && data[i + 1] > 200 && data[i + 2] < 80) {
            v.marker++;
            v.x += x;
          }
        }
        return views.map((v) => ({ ...v, x: v.x / v.marker }));
      },
      [png.toString("base64"), process.env.PATH_ONLY ? 180 : 115],
    );
  const pixels = async () => masks(await shot());
  const initial=await pixels();
  assert.ok(initial.every(v=>v.dots>10000),JSON.stringify(initial));
  // Both views share XY data, but translation belongs to just one camera.
  // Beside the points: over them, the hover outline covers some.
  const left = await page.evaluate(() => document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect().x);
  await page.mouse.move(left + 20, 300);
  await page.mouse.wheel(12, 5);
  await wait(200);
  const shifted = await pixels();
  assert.notEqual(shifted[0].hash, initial[0].hash);
  assert.equal(shifted[1].hash, initial[1].hash);
  await page.mouse.wheel(-12, -5);
  await wait(200);
  assert.deepEqual(await pixels(), initial);
  const returned = await stats();
  assert.equal(returned.work.pan_replays - baseline.work.pan_replays, 2);
  assert.equal(returned.work.placements, baseline.work.placements);
  assert.equal(returned.work.point_bytes, baseline.work.point_bytes);
  await set("offset",-25); await wait();
  const edit=await stats();
  assert.equal(edit.work.point_bytes-baseline.work.point_bytes,8);
  assert.ok((await pixels()).every((v,i)=>v.hash!==initial[i].hash));
  await set("play",true);await wait();
  await add("cover",ids.cover,"linked","within");await wait();
  const asleep=await stats();await wait(900);const later=await stats();
  assert.equal(later.views.linked,asleep.views.linked);
  assert.ok(later.views.viewer-asleep.views.viewer>=30);
  assert.equal(later.work.point_bytes-asleep.work.point_bytes,8*(later.work.point_revisions-asleep.work.point_revisions));
  await set("play",false);await wait();
  const paused=await stats();
  await page.evaluate(()=>window.__dock.getPanel("linked").api.setActive());await wait();
  const awake=await stats();
  assert.equal(awake.work.point_bytes,paused.work.point_bytes);
  const pair=await pixels();
  assert.ok(pair[0].dots>10000);
  assert.equal(pair[0].relative,pair[1].relative);
  assert.deepEqual(errors,[]);
  console.log("PASS",later.views.viewer-asleep.views.viewer,"updates, sparse edit, independent sleep, current pixels on resume");
}finally{await browser.close()}
