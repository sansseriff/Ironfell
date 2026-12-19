export async function compare({state,output,edit,ids,set,fixed,wait,shot,samples,result}){
  const move=t=>edit(ids.map((_,i)=>set(i,fixed(t))).join(""));
  await edit('<set id="#P" value="false"/>');
  let revision=10000;
  for(const mode of ["repair","cpu","gpu"]){
    const replay=!!process.env.FRAG_REPLAY;
    await state("frag:"+mode+(replay?"-0":"-128"));
    await output({zoom:1});
    await move(.32);await wait(300);
    await move(.15);await wait(500);
    async function capture(name,action){
      const a=await state();
      await action();await wait(350);
      const b=await state();
      result.checks.push({mode,name,counts:b.builds.map((v,i)=>v-a.builds[i])});
      await shot(mode+name);
    }
    if(replay){
      // Wait for each application so adjacent requests never merge.
      for(let j=0;j<128;j++){
        const k=512*j+97,[x,y]=samples[1][k];
        const before=await state();
        await output({revision:revision++,start:k,points:[[x,y+(j%2?-12:12)]]});
        let end;
        for(let tries=0;tries<50;tries++){
          await wait(10);
          end=await state();
          if(end.builds[3]>before.builds[3])break;
        }
        const change=end.builds.map((v,i)=>v-before.builds[i]);
        if(change[3]!==1||change[2]!==8)throw Error(JSON.stringify(change));
        result.checks.push({mode,step:j+1,counts:change});
        if([1,8,32,128].includes(j+1))await shot(mode+(j+1));
      }
      await capture("seed",()=>move(.22));
      continue;
    }
    await capture("seed",()=>move(.22));
    const change=(start,ys)=>output({revision:revision++,start,points:ys.map((y,i)=>[samples[1][start+i][0],y])});
    await capture("edge",()=>change(32768,[40]));
    await capture("zoom",()=>output({zoom:16}));
    await capture("gap",()=>change(32740,Array(60).fill(1e30)));
    await capture("join",()=>change(32740,samples[1].slice(32740,32800).map(p=>p[1])));
    await capture("pan",()=>move(1.5));
    await capture("wide",()=>output({zoom:1}));
    await capture("last",()=>change(65535,[134]));
  }
}
