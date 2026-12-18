# Track B · Web host control, 17 December 2026
**Keep Bevy and render on demand for now.** Every host averaged below 1 ms of main-thread CPU
per active tick. The 30% application startup/download gate remains untested.
Next run the same PBR mesh, vector view and compositor *inside* each host on M2,
trim schedules with the scene intact, and measure release bytes, RSS and input to display.

Apple M5, Chrome 158.0.8127.37 headless, ANGLE Metal requested, WebGL2, dev-opt.
Medians of [three runs per host](host.csv), fresh pages. All times in ms. CPU is CDP ThreadTime
per tick for 500 calls after 100 warmups. Sleep is total CPU over 250 ms without ticks.
First includes setup and one empty tick after module load. Memory is WASM capacity.
Read is p95 of 40 synthetic moves through synchronous one-pixel readback, no presentation.

| Host (flag) | Empty CPU | Active CPU | Sleep | Load | First | MiB | Read |
|---|---:|---:|---:|---:|---:|---:|---:|
| Iron on demand (0) | 0.1079 | 0.1067 | 1.09 | 172.3 | 621.2 | 46.44 | 2.8 |
| Iron always (64) | 0.6240 | 0.4606 | 1.00 | 167.5 | 615.1 | 64.00 | 4.0 |
| DefaultPlugins (4) | 0.1981 | 0.1795 | 0.10 | 170.4 | 362.7 | 38.56 | 2.9 |
| Empty, no log (5) | 0.2020 | 0.1908 | 0.09 | 168.5 | 357.8 | 38.56 | 3.2 |
| Iron, no log (1) | 0.1074 | 0.1057 | 0.98 | 180.9 | 641.1 | 46.44 | 1.1 |
| Direct JS (-1) | 0.0014 | 0.0018 | 0.33 | 169.4 | 7.5 | 8.56 | 0.7 |

Every active tick moves a blended two-triangle quad textured with a Canvas2D disk.
All active final RGBA hashes matched (-815973831). The draw runs on a second
640×360 canvas. Direct skips the Bevy call but loads identical WASM. Only Bevy
receives cursor messages. No authored document or worker. Empty hosts run
`App::update` unconditionally while Iron can skip extraction. No GPU timing. Builds and caching add noise.

Disabling logging gave no consistent win. Stock c668f9f3 `min` (2) panicked in
Bevy 0.20 `MeshRenderAssetPlugin::finish` (missing `Assets<Mesh>`). Restoring
MeshPlugin, CameraPlugin and LightPlugin in a temporary build still failed ECS
resource validation. Schedule trimming remains unverified.
Seeded build 141 s + 16.5 s bindgen, WASM 22,330,960 bytes via `gzip -9c`.
Save JS as `repro.ts` with playwright-core in an archive of c668f9f3.
```sh
cargo build --locked --profile dev-opt --no-default-features --features webgl2 --target wasm32-unknown-unknown
wasm-bindgen --out-dir web --web target/wasm32-unknown-unknown/dev-opt/ironfell.wasm
bun repro.ts 4 5 0 1 64 -1 -1 64 1 0 5 4 0 4 -1 5 1 64
```
```js
import {chromium} from 'playwright-core'
const server=Bun.serve({hostname:'127.0.0.1',port:0,fetch(req){let p=new URL(req.url).pathname;return p=='/'?new Response('<html></html>',{headers:{'Content-Type':'text/html'}}):new Response(Bun.file('web'+p))}})
const browser=await chromium.launch({executablePath:'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',args:['--use-angle=metal','--enable-gpu','--ignore-gpu-blocklist']})
for(let flags of process.argv.slice(2).map(Number)){ let p=await browser.newPage();await p.goto(server.url.href)
let c=await p.context().newCDPSession(p);await c.send("Performance.enable",{timeDomain:"threadTicks"})
const cpu=async()=> (await c.send('Performance.getMetrics')).metrics.find(m=>m.name=='ThreadTime')?.value
const boot=await p.evaluate(async flags=>{ window.rustBridge={collect_queries:()=>'[]',send_event_from_worker:()=>{}}
let t=performance.now(),w=await import('/ironfell.js'),mod=await w.default(),load=performance.now()-t
let a=new OffscreenCanvas(640,360);t=performance.now();let ptr=flags<0?null:w.init_bevy_app_with_canvas(a,1,false,flags)
while(ptr&&!w.is_preparation_completed(ptr)){if(performance.now()-t>5000)throw Error("Timeout");await new Promise(r=>setTimeout(r,5))}
let g=new OffscreenCanvas(640,360).getContext('webgl2',{preserveDrawingBuffer:true}),p=g.createProgram()
for(let [type,src] of [[g.VERTEX_SHADER,'uniform float x;out vec2 uv;void main(){uv=vec2(gl_VertexID&1,gl_VertexID>>1);gl_Position=vec4(uv*1.6-0.8+vec2(x,0),0,1);}'],[g.FRAGMENT_SHADER,'precision highp float;in vec2 uv;uniform sampler2D s;out vec4 c;void main(){c=texture(s,uv);}']]){
let shader=g.createShader(type);g.shaderSource(shader,'#version 300 es\n'+src);g.compileShader(shader);g.attachShader(p,shader)}
g.linkProgram(p);if(!g.getProgramParameter(p,g.LINK_STATUS))throw Error(g.getProgramInfoLog(p));g.useProgram(p)
let x=g.getUniformLocation(p,'x'),v=new OffscreenCanvas(256,256).getContext('2d');v.fillStyle='#2683cc';v.arc(128,128,100,0,7);v.fill()
g.bindTexture(g.TEXTURE_2D,g.createTexture());g.texImage2D(g.TEXTURE_2D,0,g.RGBA,g.RGBA,g.UNSIGNED_BYTE,v.canvas)
g.texParameteri(g.TEXTURE_2D,g.TEXTURE_MIN_FILTER,g.LINEAR);g.enable(g.BLEND);g.blendFunc(g.SRC_ALPHA,g.ONE_MINUS_SRC_ALPHA)
window.read=()=>g.readPixels(320,180,1,1,g.RGBA,g.UNSIGNED_BYTE,new Uint8Array(4))
window.check=()=>{let b=new Uint8Array(640*360*4);g.readPixels(0,0,640,360,g.RGBA,g.UNSIGNED_BYTE,b);return [g.getError(),b.reduce((a,v)=>Math.imul(a^v,16777619),2166136261)]}
window.tick=(i,active)=>{if(ptr)w.enter_frame_with_mouse(ptr,i%320,100,active);if(active){g.clear(g.COLOR_BUFFER_BIT);g.uniform1f(x,i%320/1000-.16);g.drawArrays(g.TRIANGLE_STRIP,0,4);g.flush()}}
window.mem=()=>mod.memory.buffer.byteLength/1048576;window.tick(0,false);return {load,first:performance.now()-t,mem:window.mem()} },flags)
let startCPU=await cpu();await p.waitForTimeout(250);boot.sleep=1000*((await cpu())-startCPU)
for(let active of [false,true]){ await p.evaluate(active=>{for(let i=0;i<100;i++)window.tick(i,active)},active)
let before=await cpu();let data=await p.evaluate(active=>{ let times=[];for(let i=0;i<500;i++){ let t=performance.now();window.tick(i,active);times.push(performance.now()-t)}
return {times,mem:window.mem()} },active)
let after=await cpu(),pixels=await p.evaluate(()=>window.check())
let read95=active?await p.evaluate(()=>{let a=[];for(let i=0;i<40;i++){let t=performance.now();window.tick(i,true);window.read();a.push(performance.now()-t)}return a.sort((a,b)=>a-b)[37]}):null
console.log(JSON.stringify({flags,boot,active,pixels,read95,cpu:(after-before)*2,mem:data.mem,p50:data.times.sort((a,b)=>a-b)[250],p95:data.times[474]}))
} await p.close()}
await browser.close();server.stop()
```
