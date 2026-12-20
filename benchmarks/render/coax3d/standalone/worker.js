import { ModelLoader } from "../../../../src-ui/runtime/model_loader.ts";
import init, { Viewer } from "../../../../.agents/coax-viewer/coax_viewer.js";
const late = [];
const loader = new ModelLoader((...answer) => late.push(answer));
let start,
  viewer,
  mode = 4,
  times = [];
globalThis.enqueue = (json) => loader.request(JSON.parse(json));
globalThis.collect = () => JSON.stringify([...late.splice(0), ...loader.collect(start + 8)]);
function frame() {
  start = performance.now();
  viewer.tick(start / 1000, mode);
  times.push(performance.now() - start);
  requestAnimationFrame(frame);
}
onmessage = async ({ data }) => {
  if (data.canvas) {
    if (!crossOriginIsolated) throw Error("Shared answer buffer unavailable");
    await init();
    const { pixels, ...seed } = data.seed;
    viewer = await Viewer.init(
      data.canvas,
      data.doc,
      JSON.stringify(seed),
      Uint8Array.from(atob(pixels.data), (c) => c.charCodeAt(0)),
      pixels.width,
      pixels.height,
    );
    frame();
    postMessage("ready");
  } else {
    const stats = Array.from(viewer.take());
    postMessage({ stats, times });
    times = [];
    mode = data.mode;
  }
};
