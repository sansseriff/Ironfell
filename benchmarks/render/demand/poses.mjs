// Request one coverage pass at a time. A paused document lets us inspect
// the very first displayed frame and every subsequent refinement separately.
export async function compare({state,output,edit,ids,set,fixed,wait,shot,result}){
  const t=.15,dx=72+12*Math.sin(325*Math.sin(4*t)*.006);
  await edit('<set id="#P" value="false"/>'+ids.map((_,i)=>set(i,fixed(t))).join(""));
  await wait(700);
  for(const input of ["smooth","pulse"]){
    for(const mode of ["raw","auto","lazy"]){
      const label=mode+"-"+input;
      await output({zoom:16});
      await wait(250);
      await state("frag:"+label);
      // Re-resolve placement after the diagnostic mode resets its uniforms.
      for(const v of [.73,t]){
        await edit(ids.map((_,i)=>set(i,fixed(v))).join(""));
        await wait(300);
      }
      await output({zoom:16});
      await wait(1400);
      async function request(name,z,edits=0,steps=1){
        const frames=[];
        await output({edits});
        for(let i=0;i<120;i++){
          const a=await state();
          await output({zoom:z});
          let b;
          for(let j=0;j<100;j++){
            await wait(8);
            b=await state();
            if(b.builds[3]>a.builds[3])break;
          }
          const counts=b.builds.map((v,k)=>v-a.builds[k]);
          if(counts[3]!==1)throw Error(JSON.stringify({label,name,i,counts}));
          frames.push(counts);
          if(!i && name!=="edit"){await wait(160);await shot(label+"-"+name+"-first");}
          if(i+1>=steps && !counts[17])break;
        }
        await output({edits:0});
        await wait(200);
        await shot(label+"-"+name);
        const probes=[32001,32767,32768,32865,33541];
        for(const k of probes){
          const screenX=(816*k/65535-408)*z+408+dx;
          const got=await output({screenX});
          if(got!==k)throw Error("Incorrect pick "+[label,name,k,got]);
        }
        result.checks.push({label,name,z,edits,frames,picks:probes.length});
      }
      await request("overview",1);
      await request("warm",1);
      if(input==="smooth"){
        await request("detail",2.5);
        await request("edit",16,100,8);
        await request("return",1);
        await request("detailAgain",2.5);
        await request("final",1);
      }
    }
  }
}
