/**
 * The least that Iron's design can cost: the pair's flat programs, drawn by WebGPU from a buffer of numbers. Each live
 * property is an effect whose value goes to one number (some shapes have several), and one draw shows them all. `one` has everything on
 * the page's thread. `three` is Iron's shape: the mouse goes from the page to an engine, the engine asks the program on a
 * third thread and waits for it, and each value comes back as (place, number), is kept as the program's, checked for a
 * person's override, and shown. A floor to measure against, not a renderer to keep: no document, zoom, themes or undo.
 */
import { computed, effect, endBatch, signal, startBatch } from 'alien-signals';
import { PAGES, PROGRAMS, VIEW } from './programs.js';

type View = { page: keyof typeof PAGES; zoom: number; left: number; top: number; width: number; height: number; dpr: number };
/** Numbers a shape has: four of place, width of line, kind, two of the atlas, four of colour. */
const N = 12, MAX = 2048, RECT = 0, CIRCLE = 1, LINE = 2, LETTER = 3, CHARS = '0123456789.-', CELL = 64;
const live = (v: unknown): v is () => any => typeof v === 'function';

/** Runs the programs. What changes is told to `put`: the number at this place is now this. */
function programs(page: keyof typeof PAGES, letters: Float32Array, put: (at: number, x: number) => void) {
  const a = signal(VIEW.start); let shapes = 0, drag: any = null;
  const bind = (v: any, set: (x: any) => void) => { if (live(v)) effect(() => { set(v()); }); else if (v !== undefined) set(v); };
  const room = (n: number, kind: number, colour: string) => { const at = shapes * N; for (let i = 0; i < n; i++, shapes++) { put(shapes * N + 5, kind); [1, 3, 5].forEach((c, k) => put(shapes * N + 8 + k, parseInt(colour.slice(c, c + 2), 16) / 255)); put(shapes * N + 11, 1); } return at; };
  const one = (it: any) => {
    if (Array.isArray(it)) return it.forEach(one);
    if (it.kind === 'rect') { const o = room(1, RECT, it.fill); bind(it.x, (x) => put(o, x)); bind(it.y, (x) => put(o + 1, x)); bind(it.width, (x) => put(o + 2, x)); bind(it.height, (x) => put(o + 3, x)); }
    else if (it.kind === 'circle') { const o = room(1, CIRCLE, it.fill); bind(it.cx, (x) => put(o, x)); bind(it.cy, (x) => put(o + 1, x)); bind(it.r, (x) => put(o + 2, x)); if (it.drag) drag = it.drag; }
    else if (it.kind === 'line') { const o = room(1, LINE, it.stroke); [it.x1, it.y1, it.x2, it.y2, it.strokeWidth].forEach((v, k) => bind(v, (x) => put(o + k, x))); }
    else if (it.kind === 'path') { const n = 199, o = room(n, LINE, it.stroke); for (let i = 0; i < n; i++) put(o + i * N + 4, it.strokeWidth); bind(it.xy, (p) => { for (let i = 0; i < n; i++) for (let k = 0; k < 4; k++) put(o + i * N + k, p[2 * i + k]); }); }
    else if (it.kind === 'text') { const n = 7, o = room(n, LETTER, it.fill); bind(it.content, (s: string) => { let x = it.x; for (let i = 0; i < n; i++) { const c = i < s.length ? CHARS.indexOf(s[i]) : -1, q = o + i * N, z = c < 0 ? 0 : it.fontSize * 1.5; put(q, x - it.fontSize * 0.25); put(q + 1, it.y - it.fontSize * 0.25); put(q + 2, z); put(q + 3, z); put(q + 6, Math.max(c, 0)); if (c >= 0) x += letters[c] * it.fontSize; } }); }
  };
  const make = (kind: string) => (o: object) => ({ kind, ...o }), ui = { derived: (f: () => any) => computed(f), input: () => a, line: make('line'), rect: make('rect'), circle: make('circle'), path: make('path'), text: make('text') };
  for (const { use } of PAGES[page]) new Function('defineModel', PROGRAMS[use as keyof typeof PROGRAMS])((setup: any) => one(setup({ a: () => a() }, ui).scene));
  return { shapes, value: () => a(), move: (from: number, dx: number) => { startBatch(); drag.drives(Math.min(drag.max, Math.max(drag.min, from + dx * drag.scale))); endBatch(); } };
}

/** The widths of the letters, and a picture of them. */
function atlas() {
  const c = new OffscreenCanvas(CELL * CHARS.length, CELL), x = c.getContext('2d')!, w = new Float32Array(CHARS.length), size = CELL / 1.5;
  x.font = `${size}px Inter, sans-serif`; x.textBaseline = 'hanging'; x.fillStyle = '#fff';
  [...CHARS].forEach((ch, i) => { w[i] = x.measureText(ch).width / size; x.fillText(ch, i * CELL + size * 0.25, size * 0.25); });
  return { c, w };
}

/** Draws the numbers. `show` uploads those between two places and draws the page. */
async function screen(canvas: HTMLCanvasElement | OffscreenCanvas, v: View, F: Float32Array<ArrayBuffer>, letters: OffscreenCanvas) {
  const d = await (await navigator.gpu.requestAdapter())!.requestDevice(), format = navigator.gpu.getPreferredCanvasFormat(), g = canvas.getContext('webgpu') as GPUCanvasContext; g.configure({ device: d, format, alphaMode: 'premultiplied' });
  const code = `struct S { p: vec4f, q: vec4f, c: vec4f } struct V { @builtin(position) at: vec4f, @location(0) u: vec2f, @location(1) @interpolate(flat) i: u32 }
@group(0) @binding(0) var<storage, read> s: array<S>; @group(0) @binding(1) var<uniform> view: vec4f; @group(0) @binding(2) var t: texture_2d<f32>; @group(0) @binding(3) var m: sampler;
@vertex fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> V { let k = vec2f(f32(v & 1u), f32(v >> 1u)); let a = s[i]; var lo = a.p.xy; var hi = a.p.xy + a.p.zw;
  if (a.q.y == 1.) { lo = a.p.xy - a.p.z; hi = a.p.xy + a.p.z; } if (a.q.y == 2.) { lo = min(a.p.xy, a.p.zw) - a.q.x; hi = max(a.p.xy, a.p.zw) + a.q.x; }
  let u = mix(lo - 1., hi + 1., k); let px = u * view.z + view.xy; return V(vec4f(px.x * 2. / ${(v.width * v.dpr).toFixed(1)} - 1., 1. - px.y * 2. / ${(v.height * v.dpr).toFixed(1)}, 0., 1.), u, i); }
@fragment fn fs(v: V) -> @location(0) vec4f { let a = s[v.i]; var e = 0.; let k = (v.u - a.p.xy) / max(a.p.zw, vec2f(.001)); let l = textureSampleLevel(t, m, vec2f((clamp(k.x, 0., 1.) + a.q.z) / ${CHARS.length}., k.y), 0.).a;
  if (a.q.y == 0.) { let h = a.p.zw / 2.; let r = abs(v.u - a.p.xy - h) - h; e = -max(r.x, r.y); } if (a.q.y == 1.) { e = a.p.z - distance(v.u, a.p.xy); }
  if (a.q.y == 2.) { let b = a.p.zw - a.p.xy; let w = v.u - a.p.xy; e = a.q.x / 2. - distance(w, b * clamp(dot(w, b) / dot(b, b), 0., 1.)); }
  let o = a.c.a * select(clamp(e * view.z + .5, 0., 1.), l, a.q.y == 3.); return vec4f(a.c.rgb * o, o); }`;
  const module = d.createShaderModule({ code }), pipe = d.createRenderPipeline({ layout: 'auto', vertex: { module }, fragment: { module, targets: [{ format, blend: { color: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' }, alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' } } }] }, primitive: { topology: 'triangle-strip' } });
  const buffer = d.createBuffer({ size: F.byteLength, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST }), view = d.createBuffer({ size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST }), t = d.createTexture({ size: [letters.width, letters.height], format: 'rgba8unorm', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST | GPUTextureUsage.RENDER_ATTACHMENT });
  d.queue.writeBuffer(view, 0, new Float32Array([v.left * v.dpr, v.top * v.dpr, v.zoom * v.dpr, 0])); d.queue.copyExternalImageToTexture({ source: letters }, { texture: t }, [letters.width, letters.height]);
  const group = d.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer } }, { binding: 1, resource: { buffer: view } }, { binding: 2, resource: t.createView() }, { binding: 3, resource: d.createSampler({ magFilter: 'linear', minFilter: 'linear' }) }] });
  return (shapes: number, lo: number, hi: number) => { if (hi > lo) d.queue.writeBuffer(buffer, lo * 4, F, lo, hi - lo); const e = d.createCommandEncoder(), p = e.beginRenderPass({ colorAttachments: [{ view: g.getCurrentTexture().createView(), loadOp: 'clear', storeOp: 'store', clearValue: [1, 1, 1, 1] }] }); p.setPipeline(pipe); p.setBindGroup(0, group); p.draw(4, shapes); p.end(); d.queue.submit([e.finish()]); };
}

/** The engine: what is shown, and a frame when the mouse moved. `ask` runs the program and gives its changes to `take`. */
function engine(show: (shapes: number, lo: number, hi: number) => void, F: Float32Array, shapes: () => number, ask: (dx: number) => void) {
  // What a program last said is kept, and a person's override wins over it.
  const said = new Float32Array(F.length), overridden = new Uint8Array(F.length); let lo = Infinity, hi = 0, dx = 0, moved = false, frames = 0;
  const frame = () => { requestAnimationFrame(frame); if (moved) { moved = false; frames++; ask(dx); } if (hi > lo) { show(shapes(), lo, hi); lo = Infinity; hi = 0; } };
  return { take: (at: number, x: number) => { said[at] = x; if (overridden[at] || F[at] === x) return; F[at] = x; if (at < lo) lo = at; if (at >= hi) hi = at + 1; }, start: () => { frame(); }, to: (x: number) => { dx = x; moved = true; }, frames: () => frames };
}

const S = globalThis as any;
if (typeof document !== 'undefined') S.start = async (v: View, three: boolean, script: string) => {
  const canvas = document.createElement('canvas'); canvas.width = v.width * v.dpr; canvas.height = v.height * v.dpr; canvas.style.cssText = `position:absolute;left:0;top:0;width:${v.width}px;height:${v.height}px`; document.body.append(canvas);
  let to: (dx: number) => void, frames: () => number | Promise<number>;
  if (three) {
    const url = URL.createObjectURL(new Blob([script], { type: 'text/javascript' })), w = new Worker(url, { type: 'module' }), off = canvas.transferControlToOffscreen();
    const said = (is: string) => new Promise<any>((r) => { const f = (e: MessageEvent) => { if (is in e.data) { w.removeEventListener('message', f); r(e.data[is]); } }; w.addEventListener('message', f); });
    const ready = said('ready'); w.postMessage({ engine: v, canvas: off, url }, [off]); await ready; to = (dx) => w.postMessage({ dx }); frames = () => { const n = said('frames'); w.postMessage({ count: true }); return n; };
  } else { const F = new Float32Array(MAX * N), A = atlas(), show = await screen(canvas, v, F, A.c); let p: ReturnType<typeof programs>, from = 0; const e = engine(show, F, () => p.shapes, (dx) => p.move(from, dx)); p = programs(v.page, A.w, e.take); from = p.value(); e.start(); to = e.to; frames = e.frames; }
  let x0: number | null = null; canvas.addEventListener('pointerdown', (ev) => { x0 = ev.clientX; }); canvas.addEventListener('pointermove', (ev) => { if (x0 !== null) to((ev.clientX - x0) / v.zoom); }); S.pair = { frames: () => frames() };
}; else {
  let e: ReturnType<typeof engine>, p: ReturnType<typeof programs>;
  // Shared: how many answers were given, how many changes the last holds, then (place, number) for each.
  S.onmessage = async ({ data }: MessageEvent) => {
    if (data.engine) {
      const v: View = data.engine, F = new Float32Array(MAX * N), A = atlas(), show = await screen(data.canvas, v, F, A.c), shared = new SharedArrayBuffer(8 + MAX * N * 8), head = new Int32Array(shared, 0, 2), at = new Int32Array(shared, 8), num = new Float32Array(shared, 8), w = new Worker(data.url, { type: 'module' }); let shapes = 0, seen = 0;
      const take = () => { Atomics.wait(head, 0, seen, 1000); seen = Atomics.load(head, 0); for (let i = 0, n = head[1]; i < n; i++) e.take(at[2 * i], num[2 * i + 1]); };
      e = engine(show, F, () => shapes, (dx) => { w.postMessage({ run: dx }); take(); });
      w.onmessage = (m) => { shapes = m.data; take(); e.start(); S.postMessage({ ready: true }); }; w.postMessage({ program: v.page, letters: A.w, shared });
    } else if (data.program) {
      const head = new Int32Array(data.shared, 0, 2), at = new Int32Array(data.shared, 8), num = new Float32Array(data.shared, 8); let n = 0; const done = () => { head[1] = n; n = 0; Atomics.add(head, 0, 1); Atomics.notify(head, 0); };
      p = programs(data.program, data.letters, (i, x) => { at[2 * n] = i; num[2 * n++ + 1] = x; }); const from = p.value(); done(); S.postMessage(p.shapes); S.onmessage = (m: MessageEvent) => { p.move(from, m.data.run); done(); };
    } else if (data.count) S.postMessage({ frames: e.frames() }); else e.to(data.dx);
  };
}
