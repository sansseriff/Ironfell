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
  const cube = process.env.CUBE ? await Bun.file("benchmarks/render/coax3d/cube.wgsl").text() : "";
  await page.evaluate(async code => {
    const worker = new Worker(URL.createObjectURL(new Blob([`
      let count = 0, mode, fault;
      const code = ${JSON.stringify(code)};
      onmessage = async ({data}) => {
        if (typeof data === "string") {
          if (data !== "read") mode = data;
          postMessage(fault ?? count);
          return;
        }
        const device = await (await navigator.gpu.requestAdapter()).requestDevice();
        const ctx = data.getContext("webgpu");
        ctx.configure({device,format:navigator.gpu.getPreferredCanvasFormat()});
        device.onuncapturederror = e => { fault = e.error.message; };
        let pipeline, rotation, bind, depth;
        if (code) {
          const module = device.createShaderModule({code});
          pipeline = device.createRenderPipeline({layout:"auto",vertex:{module,entryPoint:"vs"},
            fragment:{module,entryPoint:"fs",targets:[{format:navigator.gpu.getPreferredCanvasFormat()}]},
            depthStencil:{format:"depth32float",depthWriteEnabled:true,depthCompare:"less"}});
          rotation = device.createBuffer({size:16,usage:GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST});
          bind = device.createBindGroup({layout:pipeline.getBindGroupLayout(0),
            entries:[{binding:0,resource:{buffer:rotation}}]});
          depth = device.createTexture({format:"depth32float",size:[data.width,data.height],
            usage:GPUTextureUsage.RENDER_ATTACHMENT}).createView();
        }
        function tick() {
          count++;
          if (mode !== "idle") {
            const encoder = device.createCommandEncoder();
            if (mode === "cube") {
              device.queue.writeBuffer(rotation,0,new Float32Array([count/60]));
              const pass = encoder.beginRenderPass({colorAttachments:[{
                view:ctx.getCurrentTexture().createView(),loadOp:"clear",storeOp:"store",
                clearValue:[0.04,0.05,0.09,1]}],depthStencilAttachment:{
                  view:depth,depthClearValue:1,depthLoadOp:"clear",depthStoreOp:"discard"}});
              pass.setPipeline(pipeline);
              pass.setBindGroup(0,bind);
              pass.draw(36);
              pass.end();
            } else if (mode === "clear") {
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
  },cube);
  const runs = [];
  const read = arg => page.evaluate(arg => window.read(arg),arg);
  if (cube && process.env.CHECK) {
    await read("cube");
    for (const i of [0,1]) {
      await page.waitForTimeout(450);
      await page.screenshot({path:process.env.CHECK+i+".png"});
    }
  }
  const third = cube ? "cube" : "empty";
  for (const cut of ["clear","idle",third,third,"idle","clear","idle","clear",third]) {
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
