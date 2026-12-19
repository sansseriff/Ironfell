// Runs inside the isolated fixture page with the local Three.js import map.
export async function post({gpu, renderer, scene, camera, mode, T}) {
  if(gpu){
    const {pass,renderOutput}=await import("three/tsl");
    const pipeline=new T.RenderPipeline(renderer);
    const color=pass(scene,camera).getTextureNode("output");
    if(mode==="fxaa"){
      const {fxaa}=await import("/addons/tsl/display/FXAANode.js");
      pipeline.outputColorTransform=false;
      pipeline.outputNode=fxaa(renderOutput(color));
    } else {
      const {smaa}=await import("/addons/tsl/display/SMAANode.js");
      pipeline.outputNode=smaa(color);
    }
    return ()=>pipeline.render();
  }
  const {EffectComposer}=await import("/addons/postprocessing/EffectComposer.js");
  const {RenderPass}=await import("/addons/postprocessing/RenderPass.js");
  const {OutputPass}=await import("/addons/postprocessing/OutputPass.js");
  const composer=new EffectComposer(renderer);
  composer.addPass(new RenderPass(scene,camera));
  if(mode==="fxaa"){
    const {FXAAPass}=await import("/addons/postprocessing/FXAAPass.js");
    composer.addPass(new OutputPass());
    composer.addPass(new FXAAPass());
  } else {
    const {SMAAPass}=await import("/addons/postprocessing/SMAAPass.js");
    composer.addPass(new SMAAPass());
    composer.addPass(new OutputPass());
  }
  return ()=>composer.render();
}
