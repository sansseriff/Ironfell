// Install only after timing. A wrapper on each draw call distorts CPU timings.
export async function auditCommands() {
  let counts, passes, current;
  function observe(type, names, extra) {
    for (const name of names) {
      const original=type.prototype[name];
      if (!original) continue;
      type.prototype[name]=function(...args) {
        counts[name]=(counts[name]??0)+1;
        extra?.(name,args);
        return original.apply(this,args);
      };
    }
  }
  observe(GPUDevice,["createBuffer","createTexture","createBindGroup","createRenderPipeline","createRenderPipelineAsync"]);
  observe(GPUQueue,["writeBuffer","writeTexture","submit"]);
  observe(GPUCommandEncoder,["copyBufferToBuffer","beginRenderPass","beginComputePass"],(name,[desc])=>{
    if(name.startsWith("begin")) {
      current={label:desc?.label??name,draws:0};
      passes.push(current);
    }
  });
  observe(GPURenderPassEncoder,["setBindGroup","setPipeline","draw","drawIndexed","drawIndirect","drawIndexedIndirect","executeBundles"],name=>{
    if(name.startsWith("draw")) current.draws++;
  });
  observe(GPUComputePassEncoder,["dispatchWorkgroups","dispatchWorkgroupsIndirect"]);
  const frames=[];
  for(const active of [0,1024]) {
    for(let i=0;i<8;i++) {
      counts={}; passes=[];
      await new Promise(resolve=>requestAnimationFrame(()=>{
        window.drawAudit(i*0.05,active);
        resolve();
      }));
      if(i>=5) frames.push({active,counts,passes});
    }
  }
  return frames;
}
