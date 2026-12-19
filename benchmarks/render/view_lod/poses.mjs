// Freeze placement and camera. The assembled raw trace is the image oracle.
export async function compare({state,output,edit,ids,set,fixed,wait,shot,result}){
  const t=.15;
  const cursor=480+325*Math.sin(4*t);
  const dx=72+12*Math.sin((cursor-480)*.006);
  const move=v=>edit(ids.map((_,i)=>set(i,fixed(v))).join(""));
  await edit('<set id="#P" value="false"/>');
  await move(t);await wait(700);
  for(const input of ["smooth","quality","pulse","smooth-100"]){
    for(const layout of ["raw","fixed","auto"]){
      const label=layout+"-"+input;
      await state("frag:"+label);
      await move(.73);await wait(350);
      await move(t);await wait(input==="pulse"?2600:1600);
      const scales=input==="quality"?[1,1.01,2,2.01,4,4.01,8,8.01,16,1]:input==="smooth-100"?[1,2.5,16,1]:[1,2.5,16];
      for(const [index,z] of scales.entries()){
        const a=await state();
        await output({zoom:z});
        await wait(layout==="raw"?650:350);
        const b=await state();
        const probes=[32767,32768,32865,32921,32922,33099,33100,33250,33400,33401];
        for(const k of probes){
          const screenX=(816*k/65535-408)*z+408+dx;
          const picked=await output({screenX});
          const expected=input==="quality"&&k>=33100&&k<=33400?null:k;
          if(picked!==expected)throw Error("pick "+[label,z,k,picked,expected]);
        }
        result.checks.push({label,z,index,picks:probes.length,counts:b.builds.map((v,i)=>v-a.builds[i])});
        await shot(label+"-"+index);
      }
    }
  }
}
