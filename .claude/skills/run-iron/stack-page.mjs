import * as T from "three";
import {GLTFLoader} from "/addons/loaders/GLTFLoader.js";
import {DRACOLoader, DRACO_GLTF_CONFIG} from "/addons/loaders/DRACOLoader.js";
import {Sky} from "/addons/objects/Sky.js";
import {webgl,webgpu} from "/stack-bare.mjs";

// Littlest Tokyo by Glen Fox, CC BY 4.0. Bake one common posed vertex
// stream before timing. No file decoding or skinning in the controls.
async function tokyo(aspect) {
  const draco=new DRACOLoader().setDecoderPath(DRACO_GLTF_CONFIG);
  const gltf=await new GLTFLoader().setDRACOLoader(draco).loadAsync("/city.glb");
  draco.dispose();
  const model=gltf.scene,camera=new T.PerspectiveCamera(40,aspect,1,100);
  camera.position.set(5,2,8);camera.lookAt(0,.7,0);camera.updateMatrixWorld();
  model.position.set(1,1,0);model.scale.setScalar(.01);
  const mixer=new T.AnimationMixer(model);
  mixer.clipAction(gltf.animations[0]).play();
  mixer.setTime(1);model.updateMatrixWorld(true);
  const meshes=[],pixels=new Map();
  let nv=0,ni=0;
  model.traverse(m=>{
    if(!m.isMesh)return;
    meshes.push(m);nv+=m.geometry.attributes.position.count;ni+=m.geometry.index.count;
  });
  const vertices=new Float32Array(nv*6),indices=new Uint32Array(ni),ends=[],bases=[];
  let base=0,k=0;
  const pos=new T.Vector3(),uv=new T.Vector2(),color=new T.Color();
  for(const m of meshes){
    const g=m.geometry,map=m.material.map;
    if(map&&!pixels.has(map.image)){
      const c=document.createElement("canvas");
      c.width=map.image.width;c.height=map.image.height;
      const ctx=c.getContext("2d");ctx.drawImage(map.image,0,0);
      pixels.set(map.image,ctx.getImageData(0,0,c.width,c.height).data);
    }
    bases.push(base);
    const flip=m.matrixWorld.determinant()<0;
    for(let j=0;j<g.index.count;j+=3){
      indices[k++]=g.index.array[j]+base;
      indices[k++]=g.index.array[j+(flip?2:1)]+base;
      indices[k++]=g.index.array[j+(flip?1:2)]+base;
    }
    ends.push(k);
    for(let j=0;j<g.attributes.position.count;j++){
      m.getVertexPosition(j,pos).applyMatrix4(m.matrixWorld).applyMatrix4(camera.matrixWorldInverse);
      pos.z+=5;
      color.copy(m.material.color);
      if(map){
        uv.fromBufferAttribute(g.attributes.uv,j);map.transformUv(uv);
        const {width,height}=map.image;
        const offset=4*((Math.floor(uv.y*height)%height)*width+Math.floor(uv.x*width)%width);
        const data=pixels.get(map.image);
        color.setRGB(data[offset]/255,data[offset+1]/255,data[offset+2]/255,T.SRGBColorSpace).multiply(m.material.color);
      }
      pos.toArray(vertices,base*6);
      color.toArray(vertices,base*6+3);
      for(let i=3;i<6;i++)vertices[base*6+i]=Math.max(.004,vertices[base*6+i]);
      base++;
    }
  }
  return {model,camera,mixer,vertices,indices,ends,bases};
}

function threeScene(renderer,ns,aspect){
  const scene=new ns.Scene(),cam=new ns.PerspectiveCamera(40,aspect,1,100);
  cam.position.z=5;
  const material=new ns.MeshBasicMaterial({vertexColors:true});
  return ({vertices,indices,ends})=>{
    for(const mesh of scene.children)mesh.geometry.dispose();
    scene.clear();
    const g=new ns.BufferGeometry(),b=new ns.InterleavedBuffer(vertices,6);
    g.setAttribute("position",new ns.InterleavedBufferAttribute(b,3,0));
    g.setAttribute("color",new ns.InterleavedBufferAttribute(b,3,3));
    g.setIndex(new ns.BufferAttribute(indices,1));
    let start=0;
    for(const end of ends){g.addGroup(start,end-start,0);start=end;}
    const mesh=new ns.Mesh(g,[material]);mesh.frustumCulled=false;scene.add(mesh);
    return (_,angle)=>{mesh.rotation.z=angle;renderer.render(scene,cam);};
  };
}

export async function setup(engine,samples){
  const canvas=document.querySelector("canvas"),aspect=canvas.width/canvas.height;
  const gl=engine.endsWith("-gl")||["js-copy","js-resolve","js-flip","js-sync"].includes(engine);
  const city=await tokyo(aspect);
  const triangle={vertices:new Float32Array([-2,-1,0,1,.2,.1, 2,-1,0,.1,1,.2, 0,1,0,.1,.2,1]),indices:new Uint32Array([0,1,2]),ends:[3],bases:[0]};
  let upload,live;
  if(engine.startsWith("three")){
    const ns=gl?T:await import("three/webgpu");
    const options={canvas,antialias:samples>1};
    const r=gl?new ns.WebGLRenderer(options):new ns.WebGPURenderer(options);
    if(!gl){await r.init();if(!r.backend.isWebGPUBackend)throw Error("unexpected fallback");}
    r.setClearColor(0,1);
    upload=threeScene(r,ns,aspect);
    if(gl){
      const scene=new T.Scene(),sky=new Sky();
      sky.scale.setScalar(10000);
      const u=sky.material.uniforms;
      u.turbidity.value=0;u.rayleigh.value=3;u.mieDirectionalG.value=.7;
      if(u.cloudElevation)u.cloudElevation.value=1;
      u.sunPosition.value.set(-.8,.19,.56);
      scene.add(sky,city.model);
      const env=new T.PMREMGenerator(r).fromScene(sky);
      scene.environment=env.texture;
      live=(_,angle,time)=>{city.mixer.setTime(time);r.render(scene,city.camera);};
      const base=upload;
      upload=data=>{
        r.toneMapping=T.NoToneMapping;
        return base(data);
      };
      r.toneMapping=T.ACESFilmicToneMapping;
    }
  } else if(engine.startsWith("js")){
    upload=gl?webgl(canvas,samples,engine):await webgpu(canvas,samples);
  } else {
    const wasm=await import("/mesh_scale.js");
    await wasm.default({module_or_path:window.binary});delete window.binary;
    if(engine.startsWith("rust")){
      const bare=await wasm.Bare.init(canvas,gl,samples);
      upload=({vertices,indices,ends})=>{
        bare.upload(vertices,indices,new Uint32Array(ends));
        return clip=>bare.draw(clip);
      };
    } else {
      const app=await wasm.Test.init(canvas,engine.startsWith("cut-")?engine:"bevy-iron",false);
      while(!app.ready())await new Promise(r=>setTimeout(r,10));
      app.aa(samples,aspect);
      let hot;
      upload=({vertices,indices,ends,bases})=>{
        app.reset_scene();
        let start=0;
        ends.forEach((end,i)=>{
          const base=bases[i],limit=bases[i+1]??vertices.length/6;
          app.add(vertices.subarray(base*6,limit*6),indices.slice(start,end).map(x=>x-base),i);
          start=end;
        });
        if(["cut-main","cut-hot","cut-periodic"].includes(engine)){
          hot?.free();
          hot=new wasm.Hot(app,engine==="cut-main",samples,vertices,indices,new Uint32Array(ends));
          window.lighting=on=>hot.lighting(app,on);
          let n=0;
          return (clip,angle)=>{
            if(engine==="cut-periodic" && ++n%8===0)app.spin(angle);
            else hot.frame(app,clip,angle);
          };
        }
        return (_,angle)=>app.spin(angle);
      };
    }
  }
  const f=1/Math.tan(Math.PI/9);
  const projection=new T.Matrix4().set(f/aspect,0,0,0,0,f,0,0,0,0,0,1,0,0,-1,5);
  const rotation=new T.Matrix4(),matrix=new T.Matrix4(),clip=new Float32Array(16);
  let draw,active=false,tick=0,values=[];
  const frame=i=>{
    const angle=.15*Math.sin(i*Math.PI/60);
    matrix.multiplyMatrices(projection,rotation.makeRotationZ(angle)).toArray(clip);
    draw(clip,angle,i/60);
  };
  function loop(){
    if(active){
      const t=performance.now();frame(tick++);values.push(performance.now()-t);
    }
    requestAnimationFrame(loop);
  }
  loop();
  window.stage=name=>{
    active=false;
    draw=name==="live"?live:upload(name==="triangle"?triangle:name==="merged"?{...city,ends:[city.indices.length],bases:[0]}:city);
    tick=0;
    active=true;
  };
  window.pin=()=>{active=false;frame(30);};
  window.resume=()=>{tick=0;active=true;};
  window.sample=()=>{const a=values;values=[];return a;};
  window.finish=async()=>{active=false;return window.completion(frame);};
  window.audit=()=>{
    active=false;
    const counts={},blits=[],patches=[];
    function wrap(proto,names) {
      for(const name of names){
        const old=proto[name];
        proto[name]=function(...args){
          counts[name]=(counts[name]??0)+1;
          if(name==="blitFramebuffer")blits.push(args);
          return old.apply(this,args);
        };
        patches.push(()=>proto[name]=old);
      }
    }
    if(gl)wrap(WebGL2RenderingContext.prototype,["drawArrays","drawElements","drawArraysInstanced","drawElementsInstanced","blitFramebuffer","bindFramebuffer","bindTexture","useProgram","bindVertexArray","uniformMatrix4fv","bufferSubData","fenceSync","flush","finish","readPixels","clear","clearBufferfv"]);
    else {
      wrap(GPUQueue.prototype,["submit","writeBuffer"]);
      wrap(GPUComputePassEncoder.prototype,["dispatchWorkgroups","dispatchWorkgroupsIndirect"]);
      wrap(GPUCommandEncoder.prototype,["beginRenderPass","beginComputePass","copyTextureToTexture"]);
      wrap(GPURenderPassEncoder.prototype,["draw","drawIndexed","setBindGroup","setPipeline","setVertexBuffer","setIndexBuffer"]);
    }
    try{frame(31);}finally{for(const restore of patches)restore();}
    return {counts,blits};
  };
  return {vertices:city.vertices.length/6,triangles:city.indices.length/3,draws:city.ends.length,
    hash:Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",city.vertices))).map(n=>n.toString(16).padStart(2,"0")).join("")};
}
