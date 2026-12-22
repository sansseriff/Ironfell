// Capture all 100 fixed draw lengths at 1× where no blocks are culled.
// The auto layout also owns those exact pairs in its fifth bank.
globalThis.alternateLevels=()=>{
  const begin=GPUCommandEncoder.prototype.beginRenderPass;
  const draw=GPURenderPassEncoder.prototype.draw;
  const controls=new WeakMap(),lengths=[];
  let frame=0;
  GPUCommandEncoder.prototype.beginRenderPass=function(d){
    if(d.label!=="plot coverage" || !globalThis.levelTest)return begin.call(this,d);
    const mode=globalThis.levelTest==="learn"?"learn":["fine","coarse","coarse","fine"][frame++%4];
    const pass=begin.call(this,{...d,label:"levels "+mode});
    controls.set(pass,mode);
    return pass;
  };
  GPURenderPassEncoder.prototype.draw=function(...a){
    const mode=controls.get(this);
    if(mode){
      const id=(a[2]??0)/6;
      if((a[3]??0)!==id*5*65536 || a[0]!==6)throw Error("Expected full range");
      if(mode==="learn")lengths[id]=a[1];
      if(mode==="fine"){
        if(!lengths[id])throw Error("Missing fine length");
        a[1]=lengths[id];
        a[3]=id*5*65536+4*65536;
      }
    }
    return draw.apply(this,a);
  };
};
