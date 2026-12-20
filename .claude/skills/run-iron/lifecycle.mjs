// One browser per launch. Surface ownership transfers exactly once.
export async function measure({page,control,cpu,duration,runs,mode}) {
  const flame = enabled => page.evaluate(on => window.__iron.rawDocumentCall("flame",[on,[]]),enabled);
  const profile = process.env.LIFECYCLE === "flame";
  if (process.env.LIFECYCLE === "seed") {
    if(mode!=="direct")return;
    const dir=process.env.CHECK;
    const seed=await control("seed");
    await page.addStyleTag({content:".ui-layer{visibility:hidden!important}"});
    for(let i=0;i<50&&!seed.pixels;i++){
      await page.waitForTimeout(100);
      seed.pixels=await control("pixels");
    }
    if (!seed.pixels) throw Error("No surround readback");
    await Bun.write(dir+"seed.json",JSON.stringify(seed));
    console.error(seed.canvas,seed.output,seed.pos,seed.extent,seed.rect,seed.ids);
    await control("experiment","calibrate");
    for(const [i,t] of [0.15,0.73,0.31].entries()){
      await pin(page,t);
      await page.waitForTimeout(800);
      await Bun.write(dir+"doc"+i+".json",await page.evaluate(()=>window.__iron.save()));
      await page.screenshot({path:dir+"ref"+i+".png",clip:{x:seed.pos[0],y:seed.pos[1],width:seed.extent[0],height:seed.extent[1]}});
    }
    return;
  }
  if (process.env.LIFECYCLE === "pixels") {
    if(mode==="direct") await pixels(page,control,runs);
    return;
  }
  const tasks = profile ? [mode] : ({
    live:["live","recorded","paused","frozen","alternate","calibrate","live"],
    hosted:["hosted","calibrate","alternate","hosted"],
    direct:["direct","recorded","paused","frozen","no_gpu","calibrate","direct","bridge"],
    bare:["full","idle","empty","camera","composite","present","calibrate","full"]
  }[mode] ?? [mode]);
  if (process.env.REVERSE && tasks.length>1) {
    const end = tasks.length-(mode==="direct"?2:1);
    tasks.splice(1,end-1,...tasks.slice(1,end).reverse());
  }
  for (const task of tasks) {
    if (!profile && mode!=="bevy") {
      if (mode==="bare") await control("cut",task==="calibrate"?"full":task);
      await control("experiment",task===mode || (mode==="bare" && task!=="calibrate")?"":task);
    }
    await page.waitForTimeout(400);
    const before = await control();
    await page.evaluate(()=>window.__iron.timings(true));
    if (profile) await flame(true);
    const a = await cpu();
    await page.waitForTimeout(duration);
    const b = await cpu();
    const nodes = profile ? (await flame(false))[0] : undefined;
    const {phases,schedules} = await page.evaluate(()=>window.__iron.timings(true));
    const after = await control();
    const ticks = phases.frame.n;
    if (ticks < 20 || (mode !== "bevy" && Math.abs(after.submitted-before.submitted-ticks)>3))
      throw Error(JSON.stringify({task,ticks,delta:after.submitted-before.submitted}));
    const ms = {};
    if (a.length !== b.length) throw Error("Process count changed");
    for (const p of b) {
      const start = a.find(x=>x.id===p.id);
      ms[p.type]=(ms[p.type]??0)+(p.cpuTime-start.cpuTime)*1000/ticks;
    }
    const graph=Object.fromEntries(Object.entries(after.graph).map(([k,v])=>[k,v-(before.graph[k]??0)]));
    if(task==="bridge" && (before.graph.detached!==11 || Math.abs(graph.patched-4*ticks)>12 || schedules["coax capture"].n))
      throw Error("Bridge did not replace capture");
    const row={mode,task,detached:before.graph.detached,bytes:after.bytes-before.bytes,ticks,ms,cpu:Object.values(ms).reduce((x,y)=>x+y),graph,phases,schedules,nodes};
    console.error(task,ticks,row.cpu,phases.frame.total/ticks,nodes?.length);
    runs.push(row);
  }
}

async function pixels(page,control,runs) {
  const shots=[];
  for(const path of ["reference","bridge"]) {
    await control("experiment",path==="bridge"?"bridge":"calibrate");
    await page.waitForTimeout(250);
    for(const [i,t] of [0.15,0.73,0.31].entries()) {
      await pin(page,t);
      await page.waitForTimeout(750);
      const shot=await page.locator('[data-panel-id="viewer"]').screenshot();
      if(process.env.CHECK) await Bun.write(process.env.CHECK+path+i+".png",shot);
      if(path==="bridge" && !shots[i].equals(shot)) throw Error("Pixel mismatch at "+t);
      shots.push(shot);
    }
  }
  if(new Set(shots.map(s=>s.toString("base64"))).size!==3) throw Error("Static controls");
  runs.push({equal:3,distinct:3,detached:(await control()).graph.detached});
}

async function pin(page,t) {
      const result=await page.evaluate(async t=>{
        const d=JSON.parse(await window.__iron.save());
        const input=d.facets.query["#Q"].input.bind.replace(/^record\(t: [^,]+,/, "record(t: "+t+",");
        return window.__iron.edit(`<edit><set id="#P" value="false"/><set id="#Q" query.input="{= ${input}}"/></edit>`);
      },t);
      if(!result.ok)throw Error(JSON.stringify(result.errors));
}
