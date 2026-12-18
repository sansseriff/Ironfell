// Separate diagnostic window. Timestamp each pass, excluding CPU sample windows.
if(globalThis.GPUAdapter){
  const request=GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice=async function(desc={}){
    const features=new Set(desc.requiredFeatures);
    if(this.features.has("timestamp-query"))features.add("timestamp-query");
    const device=await request.call(this,{...desc,requiredFeatures:[...features]});
    globalThis.startPasses=()=>{
      if(!device.features.has("timestamp-query"))throw Error("No timestamps");
      const set=device.createQuerySet({type:"timestamp",count:128});
      const resolve=device.createBuffer({size:1024,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
      const read=device.createBuffer({size:1024,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
      let pending=false,rows=[],writes=0,bytes=0;
      globalThis.passSamples=[];
      for(const method of ["beginRenderPass","beginComputePass"]){
        const begin=GPUCommandEncoder.prototype[method];
        GPUCommandEncoder.prototype[method]=function(d={}){
          if(pending)return begin.call(this,d);
          const i=rows.length*2;
          rows.push([d.label||method,0]);
          return begin.call(this,{...d,timestampWrites:{querySet:set,
            beginningOfPassWriteIndex:i,endOfPassWriteIndex:i+1}});
        };
      }
      for(const method of ["draw","drawIndexed","drawIndirect","drawIndexedIndirect","dispatchWorkgroups","dispatchWorkgroupsIndirect"]){
        const type=method.startsWith("draw")?GPURenderPassEncoder:GPUComputePassEncoder;
        const orig=type.prototype[method];
        type.prototype[method]=function(...args){
          if(rows.length)rows.at(-1)[1]++;
          return orig.apply(this,args);
        };
      }
      const write=GPUQueue.prototype.writeBuffer,submit=GPUQueue.prototype.submit;
      GPUQueue.prototype.writeBuffer=function(b,o,src,start=0,size){
        const stride=src.BYTES_PER_ELEMENT??1;
        bytes+=size===undefined?src.byteLength-start*stride:size*stride;
        writes++;
        return write.apply(this,arguments);
      };
      GPUQueue.prototype.submit=function(cmds){
        submit.call(this,cmds);
        const calls=writes,total=bytes;
        writes=bytes=0;
        if(!rows.length||pending)return;
        const data=rows,n=data.length*2;
        rows=[];pending=true;
        const e=device.createCommandEncoder();
        e.resolveQuerySet(set,0,n,resolve,0);
        e.copyBufferToBuffer(resolve,0,read,0,n*8);
        submit.call(this,[e.finish()]);
        read.mapAsync(GPUMapMode.READ).then(()=>{
          const v=new BigUint64Array(read.getMappedRange());
          const origin=v.find(x=>x>0n);
          data.forEach((row,i)=>row.push(...[v[2*i],v[2*i+1]].map(x=>x?Number(x-origin)/1e6:null)));
          globalThis.passSamples.push({calls,total,data});
          read.unmap();pending=false;
        });
      };
    };
    return device;
  };
}
