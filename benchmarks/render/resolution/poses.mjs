// The middle series has two single-sample spikes, a gap and fast reversals.
// All input edits go to the benchmark producer. Document placement stays bound.
export async function compare({state,output,edit,ids,set,fixed,wait,shot,samples,result}){
  const n=samples[1].length, mid=n/2;
  const data=samples[1].map(([x],i)=>{
    const k=i-mid;
    let y=91+4*Math.sin(.031*k);
    if(k===-1501)y=35;
    if(k===-871)y=146;
    if(k>=600&&k<1100)y=1e30;
    if(k>=1500&&k<1800)y=k%2?51:127;
    return [x,y];
  });
  const t=.15,dx=72+12*Math.sin(3*t);
  await edit('<set id="#P" value="false"/>'+ids.map((_,i)=>set(i,fixed(t))).join(""));
  await wait(650);
  let revision=10000;
  const multi=!!process.env.MULTISCALE;
  for(const mode of multi?["series","half","fixed","tree"]:["series","pixel","half"]){
    await state(mode);
    await edit(ids.map((_,i)=>set(i,fixed(.73))).join(""));
    await wait(200);
    await edit(ids.map((_,i)=>set(i,fixed(t))).join(""));
    await wait(300);
    await output({zoom:1});
    await output({revision:revision++,points:samples[1]});
    await wait(550);
    await shot(mode+"smooth");
    await output({revision:revision++,points:data});
    if(multi)await wait(450);
    for(const z of multi?[1,1.01,2,2.01,4,8.01,16]:[1,4,16]){
      const start=await state();
      await output({zoom:z});
      await wait(400);
      const end=await state();
      const probes=[-1501,-871,-142,0,850,1501];
      for(const k of probes){
        const x=(data[mid+k][0]-408)*z+408+dx;
        const picked=await output({pick:x});
        if(picked!==(k===850?null:mid+k))throw Error("pick "+[mode,z,k,picked]);
      }
      result.checks.push({mode,z,picks:probes.length,counts:end.builds.map((v,i)=>v-start.builds[i])});
      await shot(mode+z);
    }
    const start=await state();
    await output({revision:revision++,start:mid-142,points:[[data[mid-142][0],39]]});
    await wait(400);
    const end=await state();
    result.checks.push({mode,edit:true,counts:end.builds.map((v,i)=>v-start.builds[i])});
    await shot(mode+"edit");
    if(multi){
      await output({zoom:1});
      await wait(350);
      await shot(mode+"back");
    }
  }
}
