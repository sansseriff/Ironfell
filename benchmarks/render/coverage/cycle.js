// Installed after timestamp instrumentation. Alternate matched controls
// on adjacent frames without rebuilding the retained buffers.
globalThis.cycleCoverage = function () {
  const banks = {base:0, tight:1, wide:2, stack:3, spread:4, two:5, four:6,
    clip1:0, clip2:5, clip4:6};
  const begin=GPUCommandEncoder.prototype.beginRenderPass;
  const draw=GPURenderPassEncoder.prototype.draw;
  const controls=new WeakMap();
  let cursor=0;
  GPUCommandEncoder.prototype.beginRenderPass=function(desc){
    if(desc.label!=="plot coverage" || !globalThis.variants)return begin.call(this,desc);
    const order=globalThis.variants;
    const key=order[cursor++%order.length];
    const pass=begin.call(this,{...desc,label:"coverage "+key});
    if(key.startsWith("clip"))pass.setScissorRect(0,0,1,1);
    controls.set(pass,banks[key]);
    return pass;
  };
  GPURenderPassEncoder.prototype.draw=function(...args){
    const bank=controls.get(this);
    if(bank!==undefined){
      if(args[0]!==6 || (args[3]??0)!==0)throw Error("Unexpected retained draw");
      args[1]*=bank===5?2:bank===6?4:1;
      args[2]=(args[2]??0)%600+600*bank;
    }
    return draw.apply(this,args);
  };
};
