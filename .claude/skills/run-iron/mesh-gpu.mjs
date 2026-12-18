// Inject into the isolated benchmark page only. Request timestamps at device
// creation, but install pass instrumentation only after the throughput runs.
export function gpuTimers(engine) {
  let device;
  if (engine !== "webgl") {
    const request = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = async function(desc={}) {
      const features = new Set(desc.requiredFeatures);
      if (this.features.has("timestamp-query")) features.add("timestamp-query");
      device = await request.call(this,{...desc, requiredFeatures:[...features]});
      return device;
    };
  }
  const next = () => new Promise(resolve=>requestAnimationFrame(resolve));
  // Bound the queue and include the final wait in each measured window.
  window.bounded = async (draw, rounds, ms) => {
    const gl=engine==="webgl" ? document.querySelector("canvas").getContext("webgl2") : null;
    async function fence() {
      if (!gl) return device.queue.onSubmittedWorkDone();
      const sync=gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE,0);
      gl.flush();
      for (;;) {
        const status=gl.clientWaitSync(sync,0,0);
        if (status===gl.WAIT_FAILED) throw Error("GL fence failed");
        if (status!==gl.TIMEOUT_EXPIRED) break;
        await next();
      }
      gl.deleteSync(sync);
    }
    await fence();
    const windows=[];
    for(let run=-1;run<rounds;run++) {
      const start=performance.now();
      let ticks=0;
      do {
        for(let i=0;i<4;i++) {
          await next();
          draw(ticks++);
        }
        await fence();
      } while(performance.now()-start < (run===-1?500:ms));
      const elapsed=performance.now()-start;
      if(run>=0) windows.push({run,ticks,elapsed,hz:1000*ticks/elapsed});
    }
    return windows;
  };
  // Independent end-of-queue latency sample. Yield to the browser before
  // checking the GL fence. Busy waiting would prevent a WebGL sync update.
  window.completion = async draw => {
    const gl=engine==="webgl" ? document.querySelector("canvas").getContext("webgl2") : null;
    const channel=new MessageChannel();
    async function fence() {
      if(!gl) return device.queue.onSubmittedWorkDone();
      const sync=gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE,0);
      gl.flush();
      const deadline=performance.now()+4000;
      try {
        for(;;) {
          await new Promise(resolve=>{
            channel.port1.onmessage=resolve;
            channel.port2.postMessage(0);
          });
          const status=gl.clientWaitSync(sync,0,0);
          if(status===gl.WAIT_FAILED || performance.now()>deadline) throw Error("GL completion failed");
          if(status!==gl.TIMEOUT_EXPIRED) return;
        }
      } finally {gl.deleteSync(sync)}
    }
    const samples=[];
    await fence();
    for(let i=0;i<65;i++){
      await next();
      const start=performance.now();
      draw(i);
      const submitted=performance.now();
      await fence();
      const end=performance.now();
      if(i>=5) samples.push({elapsed:end-start,wait:end-submitted});
    }
    channel.port1.close();
    channel.port2.close();
    return samples;
  };
  window.measureGpu = async draw => {
    // Drain queued work before the isolated timestamp samples.
    const start=performance.now();
    if(device) await device.queue.onSubmittedWorkDone();
    else document.querySelector("canvas").getContext("webgl2").finish();
    const drainMs=performance.now()-start;
    const samples = [], passes = [];
    if (engine==="webgl") {
      const gl = document.querySelector("canvas").getContext("webgl2");
      const ext = gl.getExtension("EXT_disjoint_timer_query_webgl2");
      if (!ext) return {drainMs,unsupported:"EXT_disjoint_timer_query_webgl2"};
      for(let i=0;i<60;i++) {
        await next();
        const query = gl.createQuery();
        gl.beginQuery(ext.TIME_ELAPSED_EXT,query);
        draw(i);
        gl.endQuery(ext.TIME_ELAPSED_EXT);
        gl.flush();
        while (!gl.getQueryParameter(query,gl.QUERY_RESULT_AVAILABLE)) await next();
        if (!gl.getParameter(ext.GPU_DISJOINT_EXT)) {
          samples.push(gl.getQueryParameter(query,gl.QUERY_RESULT)/1e6);
        }
        gl.deleteQuery(query);
      }
    } else {
      if (!device?.features.has("timestamp-query")) return {drainMs,unsupported:"timestamp-query"};
      const set=device.createQuerySet({type:"timestamp",count:64});
      const resolve=device.createBuffer({size:512,usage:GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC});
      const read=device.createBuffer({size:512,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
      let count=0;
      for (const method of ["beginRenderPass","beginComputePass"]) {
        const begin=GPUCommandEncoder.prototype[method];
        GPUCommandEncoder.prototype[method]=function(desc={}) {
          if(count>=64) throw Error("Too many passes");
          return begin.call(this,{...desc,timestampWrites:{
            querySet:set,beginningOfPassWriteIndex:count++,endOfPassWriteIndex:count++}});
        };
      }
      for(let i=0;i<60;i++) {
        await next();
        count=0;
        draw(i);
        if (!count) throw Error("No measured GPU passes");
        const enc=device.createCommandEncoder();
        enc.resolveQuerySet(set,0,count,resolve,0);
        enc.copyBufferToBuffer(resolve,0,read,0,count*8);
        device.queue.submit([enc.finish()]);
        await read.mapAsync(GPUMapMode.READ);
        const values=new BigUint64Array(read.getMappedRange());
        let duration=0;
        for(let j=0;j<count;j+=2) duration+=Number(values[j+1]-values[j]);
        samples.push(duration/1e6);
        passes.push(count/2);
        read.unmap();
      }
    }
    return {drainMs,samples,passes};
  };
}
