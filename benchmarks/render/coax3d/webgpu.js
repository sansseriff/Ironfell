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
  const uniforms = frames.map(objects => objects.map(obj => new Float32Array(obj)));
  const objects = buffer(new Float32Array(frames[0].flat()),GPUBufferUsage.STORAGE);
  const module = device.createShaderModule({code:forward});
  const layout = device.createBindGroupLayout({entries:["uniform","read-only-storage"].map((type,binding) =>
    ({binding, visibility:GPUShaderStage.VERTEX|GPUShaderStage.FRAGMENT, buffer:{type}}))});
  const pipelineLayout = device.createPipelineLayout({bindGroupLayouts:[layout]});
  function group(layout, ...resources) {
    return device.createBindGroup({layout,entries:resources.map((resource,binding)=>({binding,resource}))});
  }
  const scene = group(layout,{buffer:cameraBuffer},{buffer:objects});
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
    for (let i=0;i<current.length;i++) {
      const item = current[i];
      for (let j=0;j<item.length;j++) {
        if (item[j] === previous[i][j]) continue;
        queue.writeBuffer(objects,i*160,item);
        bytes+=160;
        break;
      }
    }
    previous = current;
    const enc = device.createCommandEncoder();
    const attachment = (view,clearValue=[0,0,0,0]) => ({view,clearValue,loadOp:"clear",storeOp:"store"});
    let pass = enc.beginRenderPass({colorAttachments:[attachment(view,clear)],depthStencilAttachment:{
      view:depth,depthLoadOp:"clear",depthClearValue:0,depthStoreOp:"discard"}});
    pass.setViewport(0,0,...size,0,1);
    pass.setBindGroup(0,scene);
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

// Private one-time snapshot for the standalone viewer. Never used in timed frames.
let snapshot;
export function read_pixels() { return JSON.stringify(snapshot ?? null); }
export async function save_pixels(device, texture) {
  snapshot = null;
  const {width, height} = texture;
  const bytesPerRow = Math.ceil(width/64)*256;
  const dst = device.createBuffer({size:bytesPerRow*height,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
  const enc = device.createCommandEncoder();
  enc.copyTextureToBuffer({texture},{buffer:dst,bytesPerRow},[width,height]);
  device.queue.submit([enc.finish()]);
  await dst.mapAsync(GPUMapMode.READ);
  const pixels = new Uint8Array(dst.getMappedRange());
  const rows = [];
  for(let i=0;i<height;i++) rows.push(String.fromCharCode(...pixels.subarray(i*bytesPerRow,i*bytesPerRow+4*width)));
  snapshot = {width,height,data:btoa(rows.join(""))};
  dst.unmap();
  dst.destroy();
}
