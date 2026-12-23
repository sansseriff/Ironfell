// Run against the ordinary retained dev server. No benchmark worker or fixture.
import { settled } from "./settled.mjs";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const page = await browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: Number(process.env.DPR || 1) });
  const errors = [], wasm = [];
  page.on("pageerror", e => errors.push(String(e)));
  page.on("console", m => { if (/panicked at|GPUValidationError|uncaptured error/i.test(m.text())) errors.push(m.text()); });
  page.on("response", r => {
    const path = new URL(r.url()).pathname;
    if (path.endsWith("/ironfell_bg.wasm") && r.headers()["content-type"]?.includes("application/wasm")) wasm.push(path);
  });
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?demo=scene");
  await page.waitForFunction(() => window.__iron?.protocolState().version > 0 && window.__dock);
  const cmd = c => page.evaluate(c => window.__iron.command(c), c);
  const camera = panel => cmd({ op: "view_camera", panel });
  const waitView = (panel, visible) => page.waitForFunction(async ([panel, visible]) =>
    (await window.__iron.command({ op: "view_camera", panel })).ok === visible, [panel, visible]);
  await waitView("viewer", true);
  assert.equal(await page.evaluate(() => window.__iron.engine), "retained");
  assert.equal(wasm.length, 1);
  assert.match(wasm[0], /\/retained(-small)?\//);
  const xml = () => page.evaluate(() => window.__iron.view({ fidelity: "full" }));
  const node = (await xml()).match(/<rect id="([^"]+)" name="square"/)[1];
  assert.ok((await cmd({ op: "select", items_json: JSON.stringify([{ node }]), mode: "replace" })).ok);
  const counters = () => cmd({ op:"frame_stats" });
  await page.waitForTimeout(900);
  const initial = await counters();
  const cropViewer = () => settled(page).then(() => page.screenshot({clip:{x:380,y:150,width:810,height:480}}));
  const original = await cropViewer();
  const set = await cmd({ op: "inspect_set", node, leaf: "transform2d.x", text: "551" });
  assert.ok(set.ok, JSON.stringify(set));
  assert.match(await xml(), /name="shadow" x="651"/);
  await page.waitForTimeout(250);
  const edited = await counters();
  assert.equal(edited.work.leaf_patches-initial.work.leaf_patches,2);
  assert.equal(edited.work.projections,initial.work.projections);
  assert.ok(!original.equals(await cropViewer()), "edit did not change pixels");
  await page.keyboard.press("Meta+z");
  await page.waitForTimeout(250);
  assert.ok(original.equals(await cropViewer()), "undo differed from initial pixels");
  assert.match(await xml(), /name="square" x="500"/);
  await page.keyboard.press("Meta+Shift+z");
  assert.match(await xml(), /name="square" x="551"/);
  await page.evaluate(() => window.__dock.addPanel({
    id: "spatial", component: "view", title: "Spatial",
    params: { spec: { source: "assembly", notation: "composition" } },
    position: { referencePanel: "viewer", direction: "right" },
  }).api.setActive());
  await waitView("spatial", true);
  await page.waitForTimeout(400);
  const left = await camera("viewer"), right = await camera("spatial");
  assert.equal(left.dims, "2d");
  assert.equal(right.dims, "3d");
  const startPan = await counters();
  const leftPixels = () => settled(page).then(() => page.screenshot({clip:{x:360,y:90,width:450,height:550}}));
  await page.mouse.move(500, 280);
  await page.waitForTimeout(200);
  const fresh = await leftPixels();
  await page.mouse.wheel(30, 40);
  await page.waitForTimeout(200);
  assert.notEqual(left.x, (await camera("viewer")).x);
  assert.ok(!fresh.equals(await leftPixels()), "pan did not change pixels");
  await page.mouse.wheel(-30,-40);
  await page.waitForTimeout(200);
  assert.ok(fresh.equals(await leftPixels()), "reverse pan differed from fresh view");
  await page.keyboard.down("Control");
  await page.mouse.wheel(0, -50);
  await page.keyboard.up("Control");
  await page.waitForTimeout(200);
  const moved = await camera("viewer");
  assert.ok(moved.zoom > left.zoom);
  assert.deepEqual(await camera("spatial"), right);
  const zoomed = await counters();
  assert.equal(zoomed.views.spatial,startPan.views.spatial);
  assert.equal(zoomed.work.projections,startPan.work.projections);
  assert.equal(zoomed.work.rebuilds,startPan.work.rebuilds);
  await page.mouse.move(1050, 300);
  await page.mouse.down();
  await page.mouse.move(1150, 300, { steps: 8 });
  await page.mouse.up();
  await page.waitForTimeout(150);
  assert.notEqual((await camera("spatial")).orbit, right.orbit);
  assert.deepEqual(await camera("viewer"), moved);
  // The card standing there is drawn larger as it comes closer, then finely:
  // its row alone, not both in each of the eight or more camera frames.
  const turned = await counters();
  assert.ok(turned.work.cameras - zoomed.work.cameras >= 8 && turned.work.object_rows - zoomed.work.object_rows <= 3, "orbit scanned object rows");
  assert.equal((await counters()).views.viewer,zoomed.views.viewer);
  await page.setViewportSize({ width: 1500, height: 900 });
  await page.waitForTimeout(400);
  assert.notEqual((await camera("viewer")).x, moved.x);
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  await page.evaluate(() => window.__dock.getPanel("spatial").api.close());
  await waitView("spatial", false);
  assert.match(await xml(), /name="shadow" x="651"/);
  if (process.env.COAX_FIXTURE) {
    await page.evaluate(doc => window.__iron.load(doc), readFileSync(process.env.COAX_FIXTURE, "utf8"));
    await page.waitForFunction(async () =>
      (await window.__iron.command({ op: "view_camera", panel: "viewer" })).composition === "#1");
    await page.waitForTimeout(1800);
    const crop = () => page.screenshot({ clip: { x: 410, y: 190, width: 650, height: 250 } });
    const before = await crop();
    const warm = await counters();
    const baseline = warm.views.viewer;
    await page.waitForTimeout(500);
    const active = await counters();
    assert.equal(active.work.projections,warm.work.projections);
    assert.equal(active.work.rebuilds,warm.work.rebuilds);
    assert.equal(active.work.patches-warm.work.patches,4*(active.views.viewer-baseline));
    assert.equal(active.work.object_rows-warm.work.object_rows,active.work.patches-warm.work.patches);
    assert.ok(active.views.viewer > baseline + 2, "Coax stopped updating");
    assert.ok(!before.equals(await crop()), "Coax pixels stayed frozen");
    if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT + ".coax.png" });
    console.log("PASS live Coax document replacement and continued draws");
  }
  await page.goto((process.env.BASE || "http://localhost:5173/Ironfell/") + "?new=empty");
  await page.waitForFunction(() => window.__iron?.code && window.__documentOpened && window.__iron.scope().current);
  const result = await page.evaluate(() => window.__iron.code.run(`
    const page = (await iron.index()).compositions.find(c => c.dims === '2d').id;
    const tx = await iron.tx();
    tx.createParam(page, "RetainedCheck", 123);
    const r = await tx.commit("Retained SDK check");
    if (!r.ok) throw Error(JSON.stringify(r.errors));
    return page;
  `));
  assert.ok(result.ok, JSON.stringify(result));
  assert.match(await xml(), /RetainedCheck/);
  // The same rectangular clip on adjacent siblings, then a nested ellipse.
  // The red and blue rectangles extend beyond both clipping boundaries.
  const clipped = await page.evaluate(id => window.__iron.edit(`<edit>
    <group in="${id}" id="$outer" x="120" y="100"/>
    <add id="$outer" group_clip.enabled="true" group_clip.shape="rect" group_clip.w="100" group_clip.h="80"/>
    <rect in="$outer" x="-30" y="-20" w="160" h="60" color="#ff0000"/>
    <rect in="$outer" x="-30" y="40" w="160" h="60" color="#ff0000"/>
    <group in="$outer" id="$inner" x="10" y="0"/>
    <add id="$inner" group_clip.enabled="true" group_clip.shape="ellipse" group_clip.w="80" group_clip.h="80"/>
    <rect id="$blue" appearance.opacity="1" in="$inner" x="-20" y="-20" w="120" h="120" color="#0000ff"/>
  </edit>`),result.returned);
  assert.ok(clipped.ok, JSON.stringify(clipped));
  await page.waitForTimeout(500);
  const clipPixels = () => settled(page).then(() => page.screenshot({clip:{x:390,y:90,width:260,height:190}}));
  const still = await clipPixels();
  const area = await page.evaluate(async data=>{
    const image = await createImageBitmap(await (await fetch("data:image/png;base64,"+data)).blob());
    const c = new OffscreenCanvas(image.width,image.height).getContext("2d");
    c.drawImage(image,0,0);
    const p=c.getImageData(0,0,image.width,image.height).data;
    let red=0, blue=0;
    for(let i=0;i<p.length;i+=4){
      if(p[i]>128 && p[i+1]<10 && p[i+2]<=128) red++;
      if(p[i]<=128 && p[i+1]<10 && p[i+2]>128) blue++;
    }
    return [red,blue].map(n=>n/devicePixelRatio**2);
  },still.toString("base64"));
  assert.ok(Math.abs(area[0]+area[1]-8000)<250 && Math.abs(area[1]-Math.PI*1600)<200,JSON.stringify(area));
  await page.mouse.move(520,220);
  const prior = await counters();
  await page.mouse.wheel(12, 4);
  await page.waitForTimeout(180);
  assert.ok(!still.equals(await clipPixels()));
  await page.mouse.wheel(-12, -4);
  await page.waitForTimeout(180);
  assert.ok(still.equals(await clipPixels()));
  assert.equal((await counters()).work.pan_replays-prior.work.pan_replays,2);
  // Move two clip scopes together, including a visibility transition.
  // A theme change and back forces a cold projection for comparison.
  const cold=async()=>{
    for(const colorScheme of ["dark","light"]) {await page.emulateMedia({colorScheme});await page.waitForTimeout(200)}
    return clipPixels();
  };
  const { $outer, $inner, $blue } = clipped.aliases;
  const change = async ops => {
    const res = await page.evaluate(ops=>window.__iron.edit("<edit>"+ops+"</edit>"),ops);
    assert.ok(res.ok,JSON.stringify(res));
    await page.waitForTimeout(170);
    return clipPixels();
  };
  const warm = await counters();
  const movedClip = await change(`<set id="${$outer}" x="150"/><set id="${$inner}" x="30"/>`);
  assert.ok(!movedClip.equals(still));
  const hidden = await change(`<set id="${$blue}" appearance.opacity="0"/>`);
  assert.ok(!hidden.equals(movedClip));
  assert.ok(movedClip.equals(await change(`<set id="${$blue}" appearance.opacity="1"/>`)));
  assert.equal((await counters()).work.projections,warm.work.projections);
  assert.ok(movedClip.equals(await cold()));
  assert.ok((await counters()).work.projections>warm.work.projections);
  assert.ok(still.equals(await change(`<set id="${$outer}" x="120"/><set id="${$inner}" x="10"/>`)));
  // Keyed items overlap so a reorder with unchanged geometry must change pixels.
  const keys=await page.evaluate(page=>window.__iron.code.run(`
    const tx=await iron.tx();
    const rows=tx.createNode('${page}','let',{name:'Keys',value:{bind:"list('red','blue')"}});
    let calls=0;
    const part=tx.defineComponent('Swatches',{
      width:50,height:44,inputs:{colors:{type:'any',default:'NaN'}},
      build(c) {
        c.repeat(c.root,c.in('colors'),(row,item,index)=>{
          calls++;
          c.node(row,'rect',{width:50,height:44,fill:{bind:item.formula+" == 'red' ? @accent : @ink"}});
        },{name:'Swatch rows',key:'t => t'});
      }
    });
    tx.place(part,'${page}',{x:90,y:90,inputs:{colors:rows.out()}});
    const result=await tx.commit('Keyed component');
    if(!result.ok) throw Error(JSON.stringify(result.errors));
    return {calls,id:rows.id};
  `),result.returned);
  assert.ok(keys.ok,JSON.stringify(keys));
  assert.equal(keys.returned.calls,1);
  const source=await page.evaluate(()=>window.__iron.code.library.describe("Swatches"));
  assert.ok(source.includes("repeat.each") && !source.includes("<definition"),source);
  await page.waitForTimeout(300);
  const firstOrder=await clipPixels();
  const orderBefore=await counters();
  const order=async names=>{
    const result=await page.evaluate(([id,names])=>window.__iron.code.run(`
      const tx=await iron.tx();
      tx.set('${id}',{value:{bind:"list(${names})"}});
      return await tx.commit("Change order");
    `),[keys.returned.id,names]);
    assert.ok(result.ok&&result.returned.ok,JSON.stringify(result));
    await page.waitForTimeout(170);
    return clipPixels();
  };
  const reverse=await order("'blue','red'");
  assert.ok(!reverse.equals(firstOrder));
  const empty=await order("");
  assert.ok(!empty.equals(reverse));
  assert.ok(firstOrder.equals(await order("'red','blue'")));
  const orderAfter=await counters();
  assert.equal(orderAfter.work.projections,orderBefore.work.projections);
  assert.equal(orderAfter.work.inserted-orderBefore.work.inserted,2);
  assert.equal(orderAfter.work.removed-orderBefore.work.removed,2);
  assert.ok(orderAfter.work.kept-orderBefore.work.kept>=1);
  assert.ok(firstOrder.equals(await cold()));
  console.log("PASS iron_engine keyed reorder, empty, refill and cold comparison");
  // Independent pixel checks for isolated opacity, gradients and a packed raster.
  const sample = await page.evaluate(id => window.__iron.edit(`<edit>
    <group in="${id}" id="$masked" x="450" y="230"/>
    <rect in="$masked" name="test mask" x="20" y="0" w="60" h="60" color="#000000" mask.enabled="true" blur.radius="3"/>
    <rect in="$masked" x="0" y="0" w="100" h="60" color="#00ff00"/>
    <group in="${id}" id="$group" x="45" y="230" appearance.opacity="0.5"/>
    <rect in="$group" x="0" y="0" w="70" h="60" color="#ff0000"/>
    <rect in="$group" x="30" y="0" w="70" h="60" color="#ff0000"/>
    <rect in="${id}" x="180" y="230" w="100" h="60" gradient.start="#ff0000" gradient.end="#0000ff" gradient.x1="1" gradient.y1="0"/>
  </edit>`),result.returned);
  assert.ok(sample.ok,JSON.stringify(sample));
  const heat = await page.evaluate(() => window.__iron.code.run(`
    const page=(await iron.index()).compositions.find(c=>c.dims==="2d").id;
    const tx=await iron.tx();
    tx.createCodeModel(page,{name:"Cells",inputs:{},source:"function run(_,ui){return {scene:[ui.raster({key:'cells',x:310,y:230,width:100,height:60,cols:2,rows:1,values:[0,1],palette:['#00ff00','#ff00ff']})]}}"});
    const r=await tx.commit("Heat map"); if(!r.ok)throw Error(JSON.stringify(r.errors));
  `));
  assert.ok(heat.ok,JSON.stringify(heat));
  await page.waitForTimeout(1000);
  const viewer=await page.locator('[data-panel-id="viewer"]').boundingBox();
  const png=await page.screenshot({clip:viewer});
  const colors=await page.evaluate(async data=>{
    const img=await createImageBitmap(await(await fetch("data:image/png;base64,"+data)).blob());
    const ctx=new OffscreenCanvas(img.width,img.height).getContext("2d");
    ctx.drawImage(img,0,0);
    return [55,95,130,190,270,330,385,455,500,545].map(x=>Array.from(ctx.getImageData(x*devicePixelRatio,250*devicePixelRatio,1,1).data).slice(0,3));
  },png.toString("base64"));
  console.log("iron_engine sampled colors",JSON.stringify(colors));
  for(const c of colors.slice(0,3))assert.ok(c[0]===255 && Math.abs(c[1]-128)<=2 && Math.abs(c[2]-128)<=2);
  assert.ok(colors[3][0]>colors[3][2] && colors[4][0]<colors[4][2]);
  assert.deepEqual(colors.slice(5),[[0,255,0],[255,0,255],[255,255,255],[0,255,0],[255,255,255]]);
  assert.equal((await counters()).work.raster_bytes,8);
  const mask=(await xml()).match(/<rect id="([^"]+)" name="test mask"/)[1];
  const maskCrop=()=>page.screenshot({clip:{x:viewer.x+440,y:viewer.y+220,width:125,height:80}});
  const originalMask=await maskCrop();
  const priorMask=await counters();
  assert.ok((await cmd({op:"inspect_set",node:mask,leaf:"transform2d.x",text:"45"})).ok);
  await page.waitForTimeout(200);
  assert.ok(!originalMask.equals(await maskCrop()),"moving alpha mask left pixels unchanged");
  assert.equal((await counters()).work.projections,priorMask.work.projections);
  await page.keyboard.press("Meta+z");
  await page.waitForTimeout(220);
  assert.ok(originalMask.equals(await maskCrop()),"undo did not restore mask");
  const spatial=await page.evaluate(()=>window.__iron.code.run(`
    const tx=await iron.tx(),page=tx.createComposition('Instances','3d');
    tx.createCodeModel(page,{name:'Cubes',inputs:{},source:"function run(_,ui){const scene=[];for(let i=0;i<1026;i++)scene.push(ui.mesh3d({key:'c'+i,shape:'box',pos:[i%38,0,Math.floor(i/38)],scale:[.8,.8,.8],color:i===1025?'#ff00ff':'#0088ff',unlit:true}));return {scene}}"});
    const r=await tx.commit("Cubes");if(!r.ok)throw Error(JSON.stringify(r.errors));return page.id;
  `));
  assert.ok(spatial.ok,JSON.stringify(spatial));
  const show=()=>page.evaluate(id=>window.__dock.addPanel({id:"cubes",component:"view",title:"Cubes",
    params:{spec:{source:id,notation:"composition"}},position:{referencePanel:"viewer",direction:"within"}}).api.setActive(),spatial.returned);
  for(let i=0;i<2;i++){
    const prior=await counters();
    assert.equal(prior.work.live_worlds,0);
    await show();
    await page.waitForFunction(async start=>(await window.__iron.command({op:"frame_stats"})).work.instances_3d-start>=1026,prior.work.instances_3d,{timeout:12000});
    await page.waitForTimeout(500);
    const active=await counters();
    assert.equal(active.work.live_worlds,1);
    const image=await page.screenshot({clip:await page.locator('[data-panel-id="cubes"]').boundingBox()});
    const visible=await page.evaluate(async data=>{
      const img=await createImageBitmap(await(await fetch("data:image/png;base64,"+data)).blob());
      const ctx=new OffscreenCanvas(img.width,img.height).getContext("2d");
      ctx.drawImage(img,0,0);
      const pixels=ctx.getImageData(0,0,img.width,img.height).data;
      let hits=0;
      for(let k=0;k<pixels.length;k+=4)if(pixels[k]>240&&pixels[k+1]<10&&pixels[k+2]>240)hits++;
      return hits;
    },image.toString("base64"));
    assert.ok(visible>10,"missing final cube");
    assert.equal((active.work.instances_3d-prior.work.instances_3d)%1026,0);
    assert.ok(active.work.bytes-prior.work.bytes < 2*1026*160,"duplicated cube mesh uploads");
    await page.evaluate(()=>window.__dock.getPanel("cubes").api.close());
    await page.waitForTimeout(500);
    assert.equal((await counters()).work.live_worlds,0);
  }
  assert.deepEqual(errors, []);
  console.log("PASS", wasm[0], "inspector, binding, history, pan, orbit, resize, close");
} finally {
  await browser.close();
}
