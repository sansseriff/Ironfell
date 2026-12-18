// Browser-only control for replay-cpu.mjs. No Iron, wasm, Vite or fixture.
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  headless: process.env.WINDOW !== "window",
  args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
});
try {
  const cdp = await browser.newBrowserCDPSession();
  const cpu = async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo;
  const page = await browser.newPage({ viewport: {width:1600, height:1000}, deviceScaleFactor:1 });
  await page.route("http://localhost/", route => route.fulfill({contentType:"text/html",
    body:'<body style="margin:0"><canvas width="1600" height="1000"></canvas>'}));
  await page.goto("http://localhost/");
  await page.evaluate(async () => {
    const worker = new Worker(URL.createObjectURL(new Blob([`
      let count = 0, mode;
      onmessage = async ({data}) => {
        if (typeof data === "string") {
          if (data !== "read") mode = data;
          postMessage(count);
          return;
        }
        const device = await (await navigator.gpu.requestAdapter()).requestDevice();
        const ctx = data.getContext("webgpu");
        ctx.configure({device,format:navigator.gpu.getPreferredCanvasFormat()});
        device.onuncapturederror = e => postMessage(e.error.message);
        function tick() {
          count++;
          if (mode !== "idle") {
            const encoder = device.createCommandEncoder();
            if (mode === "clear") {
              encoder.beginRenderPass({colorAttachments:[{
                view:ctx.getCurrentTexture().createView(), loadOp:"clear",storeOp:"store",
                clearValue:[(count%60)/60,0.25,0.5,1]}]}).end();
            }
            device.queue.submit([encoder.finish()]);
          }
          requestAnimationFrame(tick);
        }
        mode = "clear";
        tick();
        postMessage(count);
      };
    `],{type:"text/javascript"})));
    const canvas = document.querySelector("canvas").transferControlToOffscreen();
    window.read = (message,transfer=[]) => new Promise((resolve,reject) => {
      worker.onmessage = ({data}) => typeof data === "number" ? resolve(data) : reject(Error(data));
      worker.onerror = e => reject(Error(e.message));
      worker.postMessage(message,transfer);
    });
    await window.read(canvas,[canvas]);
  });
  const runs = [];
  const read = arg => page.evaluate(arg => window.read(arg),arg);
  for (const cut of ["clear","idle","empty","empty","idle","clear","idle","clear","empty"]) {
    await read(cut);
    await page.waitForTimeout(600);
    const start = await read("read");
    const initial = await cpu();
    await page.waitForTimeout(2400);
    const end = await cpu();
    const ticks = await read("read")-start;
    if (ticks<100 || initial.length !== end.length) throw Error("Unstable control");
    const ms = {};
    for (const p of end) {
      const prior = initial.find(q => q.id === p.id);
      ms[p.type] = (ms[p.type] ?? 0)+(p.cpuTime-prior.cpuTime)*1000;
    }
    runs.push({cut,ticks,ms,cpuPerTick:Object.values(ms).reduce((a,b)=>a+b,0)/ticks});
  }
  console.log(JSON.stringify({browser:browser.version(),headless:process.env.WINDOW !== "window",runs}));
} finally {
  await browser.close();
}
