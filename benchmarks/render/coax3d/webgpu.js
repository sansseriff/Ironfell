// This renderer runs in the same worker on the same device as the Rust replay.
// Transfer the immutable captured scene once. Only the frame index crosses
// the Wasm boundary during measurement.
export function makeRenderer(device, canvas, target, output, surround, rect, config) {
  const {camera, frames, meshes, size, viewport, forward, convert, present, clear} = JSON.parse(config);
  const ctx = canvas.getContext("webgpu");
  const queue = device.queue;
  const buffer = (data, usage) => {
    const b = device.createBuffer({size:data.byteLength, usage:usage|GPUBufferUsage.COPY_DST});
    queue.writeBuffer(b,0,data);
    return b;
  };
  const view = target.createView(), composed = output.createView();
  const depth = device.createTexture({
    size:[target.width,target.height], format:"depth32float", usage:GPUTextureUsage.RENDER_ATTACHMENT,
  }).createView();
  const cameraBuffer = buffer(new Float32Array(camera),GPUBufferUsage.UNIFORM);
  const uniforms = frames.map(draws => [
    draws.map(m => new Float32Array([0,4,8,12,1,5,9,13,2,6,10,14].map(i=>m[i]))),
    draws.map(m => new Float32Array(m.slice(16))),
  ]);
  const packed = uniforms[0].map(stream=>new Float32Array(stream.flatMap(item=>Array.from(item))));
  const streams = packed.map(data=>buffer(data,GPUBufferUsage.STORAGE));
  const module = device.createShaderModule({code:forward});
  const visibility = GPUShaderStage.VERTEX|GPUShaderStage.FRAGMENT;
  const layout = (...entries)=>device.createBindGroupLayout({entries:entries.map((entry,binding)=>({binding,visibility,...entry}))});
  const storage = {buffer:{type:"read-only-storage"}};
  const layouts = [layout({buffer:{type:"uniform"}}),layout({texture:{}},{sampler:{}}),layout(storage,storage),
    layout({buffer:{type:"uniform"}},{texture:{sampleType:"depth"}},{sampler:{type:"comparison"}})];
  const pipelineLayout = device.createPipelineLayout({bindGroupLayouts:layouts});
  function group(layout, ...resources) {
    return device.createBindGroup({layout,entries:resources.map((resource,binding)=>({binding,resource}))});
  }
  const blank = device.createTexture({size:[1,1],format:"rgba8unorm",usage:GPUTextureUsage.TEXTURE_BINDING});
  // Unshadowed replay. Match forward::default_lights.
  const light = new Float32Array(120);
  light.set([2,0,0,0, -.36,.8,.48,-1, 0,0,0,0, 1,1,1,.47, 2/3,1/3,-2/3,-1, 0,0,0,0, 1,1,1,.15],20);
  const dummy = device.createTexture({size:[1,1],format:"depth32float",usage:GPUTextureUsage.TEXTURE_BINDING});
  const scene = [group(layouts[0],{buffer:cameraBuffer}),group(layouts[1],blank.createView(),device.createSampler()),
    group(layouts[2],...streams.map(buffer=>({buffer}))),
    group(layouts[3],{buffer:buffer(light,GPUBufferUsage.UNIFORM)},dummy.createView(),device.createSampler({compare:"less-equal"}))];
  const pipelines = new Map();
  const draws = meshes.map(({vertices,indices,doubleSided,alpha}) => {
    const key = Number(doubleSided)+2*Number(alpha);
    if (!pipelines.has(key)) pipelines.set(key,device.createRenderPipeline({
      layout:pipelineLayout, primitive:{cullMode:doubleSided ? "none" : "back"},
      vertex:{module,entryPoint:"vs",buffers:[{arrayStride:40,attributes:[
        {shaderLocation:0,offset:0,format:"float32x3"},
        {shaderLocation:1,offset:12,format:"float32x3"},
        {shaderLocation:2,offset:24,format:"float32x4"},
      ]}]},
      depthStencil:{format:"depth32float",depthWriteEnabled:!alpha,depthCompare:"greater-equal"},
      fragment:{module,entryPoint:"fs",targets:[{format:target.format,blend:alpha ? {
        color:{srcFactor:"src-alpha",dstFactor:"one-minus-src-alpha"},
        alpha:{srcFactor:"one",dstFactor:"one-minus-src-alpha"},
      } : undefined}]},
    }));
    return {pipeline:pipelines.get(key),count:indices.length,
      vertex:buffer(new Float32Array(vertices.flat()),GPUBufferUsage.VERTEX),
      index:buffer(new Uint32Array(indices),GPUBufferUsage.INDEX)};
  });
  function screen(code,entryPoint,format) {
    const module = device.createShaderModule({code});
    return device.createRenderPipeline({layout:"auto",vertex:{module,entryPoint:"vs"},
      fragment:{module,entryPoint,targets:[{format}]}});
  }
  const comp = screen(convert,"composite",output.format);
  const paste = screen(present,"fs",ctx.getConfiguration().format);
  const pasteGroup = group(paste.getBindGroupLayout(0),composed);
  let previous = uniforms[0];
  return index => {
    const current = uniforms[index];
    let bytes = 0;
    current.forEach((stream,j)=>stream.forEach((item,i)=>{
      if (item.some((v,k)=>v!==previous[j][i][k])) {
        queue.writeBuffer(streams[j],i*item.byteLength,item);
        bytes+=item.byteLength;
      }
    }));
    previous = current;
    const enc = device.createCommandEncoder();
    const attachment = (view,clearValue=[0,0,0,0]) => ({view,clearValue,loadOp:"clear",storeOp:"store"});
    let pass = enc.beginRenderPass({colorAttachments:[attachment(view,clear)],depthStencilAttachment:{
      view:depth,depthLoadOp:"clear",depthClearValue:0,depthStoreOp:"discard"}});
    pass.setViewport(0,0,...size,0,1);
    scene.forEach((bind,i)=>pass.setBindGroup(i,bind));
    for (let i=0;i<draws.length;i++) {
      const d = draws[i];
      pass.setPipeline(d.pipeline);
      pass.setVertexBuffer(0,d.vertex);
      pass.setIndexBuffer(d.index,"uint32");
      pass.drawIndexed(d.count,1,0,0,i);
    }
    pass.end();
    pass = enc.beginRenderPass({colorAttachments:[attachment(composed)]});
    pass.setPipeline(comp);
    pass.setBindGroup(0,group(comp.getBindGroupLayout(0),view,surround,{buffer:rect}));
    pass.draw(3);
    pass.end();
    pass = enc.beginRenderPass({colorAttachments:[attachment(ctx.getCurrentTexture().createView())]});
    pass.setScissorRect(...viewport);
    pass.setPipeline(paste);
    pass.setBindGroup(0,pasteGroup);
    pass.draw(3);
    pass.end();
    queue.submit([enc.finish()]);
    return bytes;
  };
}
