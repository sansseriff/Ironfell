// Loaded only in the probe worker. The harness selects the builder before
// Bevy initializes. Pass timing is enabled separately after CPU collection.
export function cpu_builder(){return globalThis.ironCpuBuilder===true}
let device, samples, pending=false, active=false;
if(globalThis.ironCpuBuilder!==undefined && globalThis.GPUAdapter){
  const request=GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice=async function(desc={}){
    const features=new Set(desc.requiredFeatures);
    if(this.features.has("timestamp-query")) features.add("timestamp-query");
    device=await request.call(this,{...desc,requiredFeatures:[...features]});
    return device;
  };
}
let installed=false;
function install(){
  installed=true;
  const set=device.createQuerySet({type:"timestamp",count:64});
  const resolve=device.createBuffer({size:512,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
  const read=device.createBuffer({size:512,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
  let count=0;
  for(const method of ["beginRenderPass","beginComputePass"]){
    const begin=GPUCommandEncoder.prototype[method];
    GPUCommandEncoder.prototype[method]=function(desc={}){
      if(!active||pending)return begin.call(this,desc);
      return begin.call(this,{...desc,timestampWrites:{querySet:set,
        beginningOfPassWriteIndex:count++,endOfPassWriteIndex:count++}});
    };
  }
  const submit=GPUQueue.prototype.submit;
  GPUQueue.prototype.submit=function(commands){
    submit.call(this,commands);
    if(!count||pending)return;
    pending=true;
    const n=count, dest=samples;
    count=0;
    const enc=device.createCommandEncoder();
    enc.resolveQuerySet(set,0,n,resolve,0);
    enc.copyBufferToBuffer(resolve,0,read,0,n*8);
    submit.call(this,[enc.finish()]);
    read.mapAsync(GPUMapMode.READ).then(()=>{
      const v=new BigUint64Array(read.getMappedRange());
      let ns=0;
      for(let i=0;i<n;i+=2)ns+=Number(v[i+1]-v[i]);
      dest.push([n/2,ns/1e6]);
      read.unmap();pending=false;
    });
  };
}
export function timer(cmd){
  if(cmd==="stop"){active=false;return JSON.stringify(samples)}
  samples=[];
  if(!device?.features.has("timestamp-query"))return "false";
  if(!installed)install();
  active=true;return "true";
}
