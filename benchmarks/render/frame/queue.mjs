// Use the captured JS/WebGPU coax renderer at one pinned pose.
// All writes carry the existing object values. Change API traffic only.
export async function hook(page){
  await page.route("**/coax3d/webgpu.js*",async r=>{
    const res=await r.fetch();
    let body=await res.text();
    const a=body.indexOf("let previous = uniforms"),b=body.indexOf("const enc = device.createCommandEncoder()",a);
    if(a<0||b<a)throw Error("Replay module changed");
    body=body.slice(0,a)+`
      globalThis.writeTrial="none";
      return index=>{
        if(index!==0) throw Error("Expected frozen frame");
        let bytes=0;
        const mode=globalThis.writeTrial;
        if(mode==="single"){
          packed.forEach((data,j)=>{queue.writeBuffer(streams[j],0,data);bytes+=data.byteLength});
        }else if(mode==="separate"){
          uniforms[0].forEach((stream,j)=>stream.forEach((item,i)=>{queue.writeBuffer(streams[j],i*item.byteLength,item);bytes+=item.byteLength}));
        }else if(mode==="submit"){
          queue.submit([device.createCommandEncoder().finish()]);
        }
        `+body.slice(b).replace("const enc = device.createCommandEncoder();",
      'const enc = device.createCommandEncoder();if(mode==="passes")for(let i=0;i<9;i++)enc.beginComputePass().end();');
    await r.fulfill({response:res,body});
  });
}

export async function replay({page,wait,shot}){
  const control=(...args)=>page.evaluate(a=>window.__iron.rawDocumentCall("coax_probe",a),args);
  for(const step of ["live","hosted","bare"]){
    await control(step);await wait(2200);
    if((await control()).frames!==60)throw Error("Missing replay");
  }
  await control("cut","javascript",0);
  await wait(750);
  for(const w of page.workers()){
    if(!await w.evaluate(()=>!!globalThis.writeTrial))continue;
    const set=mode=>w.evaluate(m=>globalThis.writeTrial=m,mode);
    for(const mode of ["none","single","separate","submit","passes"]){
      await set(mode);await wait(250);await shot(mode);
    }
    return (...args)=>args.length?set(args[0]):control();
  }
  throw Error("No queue hook");
}
