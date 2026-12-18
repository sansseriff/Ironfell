// These controls take the same 24-byte vertices, u32 indices and reverse-Z
// clip matrix as stack.rs. All resources except the swapchain view persist.
export async function webgpu(canvas,samples) {
  const adapter=await navigator.gpu.requestAdapter();
  const device=await adapter.requestDevice();
  const ctx=canvas.getContext("webgpu"),format=navigator.gpu.getPreferredCanvasFormat();
  ctx.configure({device,format,alphaMode:"opaque"});
  const view=format=>device.createTexture({size:[canvas.width,canvas.height],format,sampleCount:samples,usage:GPUTextureUsage.RENDER_ATTACHMENT}).createView();
  const depth=view("depth24plus"), color=samples>1?view(format):null;
  const module=device.createShaderModule({code:await (await fetch("/stack.wgsl")).text()});
  const pipeline=device.createRenderPipeline({layout:"auto",primitive:{cullMode:"back"},
    vertex:{module,entryPoint:"vs",buffers:[{arrayStride:24,attributes:[
      {shaderLocation:0,offset:0,format:"float32x3"},{shaderLocation:1,offset:12,format:"float32x3"}]}]},
    depthStencil:{format:"depth24plus",depthWriteEnabled:true,depthCompare:"greater"},
    multisample:{count:samples},fragment:{module,entryPoint:"fs",targets:[{format}]}});
  const camera=device.createBuffer({size:64,usage:GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST});
  const group=device.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[{binding:0,resource:{buffer:camera}}]});
  function upload(data,usage) {
    const b=device.createBuffer({size:data.byteLength,usage,mappedAtCreation:true});
    new Uint8Array(b.getMappedRange()).set(new Uint8Array(data.buffer,data.byteOffset,data.byteLength));
    b.unmap();
    return b;
  }
  let v,i;
  return ({vertices,indices,ends})=>{
    v?.destroy();i?.destroy();
    v=upload(vertices,GPUBufferUsage.VERTEX);i=upload(indices,GPUBufferUsage.INDEX);
    return clip=>{
      device.queue.writeBuffer(camera,0,clip);
      const target=ctx.getCurrentTexture().createView(), enc=device.createCommandEncoder();
      const pass=enc.beginRenderPass({colorAttachments:[{view:color??target,resolveTarget:color?target:undefined,
        clearValue:[0,0,0,1],loadOp:"clear",storeOp:color?"discard":"store"}],
        depthStencilAttachment:{view:depth,depthLoadOp:"clear",depthClearValue:0,depthStoreOp:"discard"}});
      pass.setPipeline(pipeline);pass.setBindGroup(0,group);pass.setVertexBuffer(0,v);pass.setIndexBuffer(i,"uint32");
      let start=0;
      for(const end of ends){pass.drawIndexed(end-start,1,start);start=end;}
      pass.end();device.queue.submit([enc.finish()]);
    };
  };
}

export function webgl(canvas,samples,engine) {
  const copy=engine!=="js-gl",flip=copy&&engine!=="js-resolve";
  // Model a submission fence after rendering and after presentation.
  // This is a control, not a replacement for wgpu's synchronization.
  const sync=()=>{
    if(engine!=="js-sync")return;
    const fence=g.fenceSync(g.SYNC_GPU_COMMANDS_COMPLETE,0);
    g.flush();g.deleteSync(fence);
  };
  const g=canvas.getContext("webgl2",{antialias:!copy && samples>1,alpha:["js-resolve","js-flip","js-sync"].includes(engine)});
  const {width:w,height:h}=canvas,program=g.createProgram();
  function attach(type,code) {
    const shader=g.createShader(type);
    g.shaderSource(shader,"#version 300 es\nprecision highp float;\n"+code);
    g.compileShader(shader);
    if(!g.getShaderParameter(shader,g.COMPILE_STATUS)) throw Error(g.getShaderInfoLog(shader));
    g.attachShader(program,shader);
  }
  attach(g.VERTEX_SHADER,`layout(location=0) in vec3 pos; layout(location=1) in vec3 c;
    uniform mat4 clip; out vec3 color;
    void main(){gl_Position=clip*vec4(pos,1.);gl_Position.z=2.*gl_Position.z-gl_Position.w;
    ${flip?"gl_Position.y=-gl_Position.y;":""}color=c;}`);
  attach(g.FRAGMENT_SHADER,`in vec3 color;out vec4 outColor;
    void main(){outColor=vec4(1.055*pow(color,vec3(1./2.4))-.055,1.);}`);
  g.linkProgram(program);
  if(!g.getProgramParameter(program,g.LINK_STATUS))throw Error(g.getProgramInfoLog(program));
  g.useProgram(program);
  const clip=g.getUniformLocation(program,"clip");
  function framebuffer(n,depth){
    const f=g.createFramebuffer();g.bindFramebuffer(g.FRAMEBUFFER,f);
    function storage(slot,format){
      g.bindRenderbuffer(g.RENDERBUFFER,g.createRenderbuffer());
      g.renderbufferStorageMultisample(g.RENDERBUFFER,n,format,w,h);
      g.framebufferRenderbuffer(g.FRAMEBUFFER,slot,g.RENDERBUFFER,g.getParameter(g.RENDERBUFFER_BINDING));
    }
    storage(g.COLOR_ATTACHMENT0,g.RGBA8);
    if(depth)storage(g.DEPTH_ATTACHMENT,g.DEPTH_COMPONENT24);
    if(g.checkFramebufferStatus(g.FRAMEBUFFER)!==g.FRAMEBUFFER_COMPLETE)throw Error("Incomplete framebuffer");
    return f;
  }
  const f=copy?framebuffer(samples===1?0:samples,true):null;
  const resolved=flip && samples>1?framebuffer(0,false):null;
  g.enable(g.CULL_FACE);g.frontFace(flip?g.CW:g.CCW);
  g.enable(g.DEPTH_TEST);g.depthFunc(g.GREATER);g.clearDepth(0);g.clearColor(0,0,0,1);
  g.bindBuffer(g.ARRAY_BUFFER,g.createBuffer());g.bindBuffer(g.ELEMENT_ARRAY_BUFFER,g.createBuffer());
  for(let j=0;j<2;j++){g.enableVertexAttribArray(j);g.vertexAttribPointer(j,3,g.FLOAT,false,24,j*12);}
  return ({vertices,indices,ends})=>{
    g.bufferData(g.ARRAY_BUFFER,vertices,g.STATIC_DRAW);g.bufferData(g.ELEMENT_ARRAY_BUFFER,indices,g.STATIC_DRAW);
    return matrix=>{
      if(copy)g.bindFramebuffer(g.FRAMEBUFFER,f);
      g.clear(g.COLOR_BUFFER_BIT|g.DEPTH_BUFFER_BIT);g.uniformMatrix4fv(clip,false,matrix);
      let start=0;
      for(const end of ends){g.drawElements(g.TRIANGLES,end-start,g.UNSIGNED_INT,start*4);start=end;}
      if(resolved){
        g.bindFramebuffer(g.DRAW_FRAMEBUFFER,resolved);
        g.blitFramebuffer(0,0,w,h,0,0,w,h,g.COLOR_BUFFER_BIT,g.NEAREST);
        g.bindFramebuffer(g.READ_FRAMEBUFFER,resolved);
      }
      if(copy){
        sync();
        g.bindFramebuffer(g.DRAW_FRAMEBUFFER,null);
        g.blitFramebuffer(0,flip?h:0,w,flip?0:h,0,0,w,h,g.COLOR_BUFFER_BIT,g.NEAREST);
        sync();
      }
    };
  };
}
