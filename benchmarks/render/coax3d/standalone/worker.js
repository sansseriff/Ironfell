import { ModelLoader } from "../../../../src-ui/runtime/model_loader.ts";

const late = [];
const loader = new ModelLoader((...answer) => late.push(answer));
let canvas,
  start,
  phase = 0,
  viewer,
  mode = 4,
  times = [];
globalThis.enqueue = (json) => loader.request(JSON.parse(json));
globalThis.collect = () => JSON.stringify([...late.splice(0), ...loader.collect(start + 8)]);
function frame() {
  start = performance.now();
  const sign = ++phase % 2 ? 1 : -1;
  if (mode === 5) viewer.input("pan", sign * 1.25, 0, 0);
  if (mode === 6) viewer.input("orbit", sign * 2, 0, 0);
  if (mode === 7) viewer.input("zoom", 420, 270, sign > 0 ? 1.01 : 1 / 1.01);
  if (mode === 8) viewer.input("move", 80 + sign * 4, 45, 0);
  if (mode === 9) {
    viewer.input("down", 80 + sign * 4, 45, 0);
    viewer.input("cancel", 0, 0, 0);
  }
  if (mode === 10) {
    canvas.width = 1600 + sign * 8;
    viewer.resize(960 + sign * 8, 714);
  }
  if (mode === 11) viewer.edit(`<edit><set id="#V" x="${40 + sign * 3}"/></edit>`, Date.now());
  viewer.tick(start / 1000, Math.min(mode, 4));
  if (times.length < 6000) times.push(performance.now() - start);
  requestAnimationFrame(frame);
}
onmessage = async ({ data }) => {
  if (data.canvas) {
    try {
      if (!crossOriginIsolated) throw Error("Shared answer buffer unavailable");
      canvas = data.canvas;
      // Vite does not invalidate cached transforms under the ignored .agents directory.
      const url = import.meta.env.BASE_URL + ".agents/coax-viewer/iron_engine.js?build=" + Date.now();
      const { default: init, Viewer } = await import(/* @vite-ignore */ url);
      await init();
      const font = await fetch(import.meta.env.BASE_URL + "fonts/Inter.ttf");
      if (!font.ok) throw Error("missing Inter");
      viewer = await Viewer.init(
        data.canvas,
        data.doc,
        new Uint8Array(await font.arrayBuffer()),
        ...data.viewport,
      );
      frame();
      postMessage("ready");
    } catch (e) {
      postMessage({ initError: String(e) });
    }
  } else if (data.op) {
    try {
      if (data.op === "resize") [canvas.width, canvas.height] = data.args;
      const result = viewer[data.op](...data.args);
      postMessage({ result, id: data.id });
    } catch (e) {
      postMessage({ error: String(e), id: data.id });
    }
  } else {
    const stats = Array.from(viewer.take());
    postMessage({ stats, times });
    times = [];
    if (mode !== data.mode) {
      if (mode === 8) viewer.input("cancel", 0, 0, 0);
      if (mode === 10) {
        canvas.width = 1600;
        viewer.resize(960, 714);
      }
      if (mode === 11) viewer.edit('<edit><set id="#V" x="40"/></edit>', Date.now());
      mode = data.mode;
      if (mode === 8 && viewer.input("down", 80, 45, 0) !== "#V") throw Error("pick failed");
    }
  }
};
