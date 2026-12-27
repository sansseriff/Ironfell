/**
 * A plain page that runs the pair's programs: SVG for what is flat, three.js for what is solid. Each live property is an
 * effect that sets one attribute, as Svelte and Solid compile to, and a list is matched by its keys, as their `each`. No
 * engine, no document. The browser finds what a press is on; a ray does in 3D.
 */
import { computed, effect, effectScope, endBatch, setActiveSub, signal, startBatch } from 'alien-signals';
import * as THREE from 'three';
import { PAGES, PROGRAMS, VIEW } from './programs.js';

type Use = { use: keyof typeof PROGRAMS; inputs?: Record<string, unknown>; reads?: Record<string, [string, string]> };
type Item = Record<string, any> & { kind: string };
const NS = 'http://www.w3.org/2000/svg', live = (v: unknown): v is () => any => typeof v === 'function';
/** Does `set` now, and again whenever what `v` reads changes. */
const bind = (v: unknown, set: (x: any) => void) => { if (live(v)) effect(() => { set(v()); }); else if (v !== undefined) set(v); };
const untracked = <T>(f: () => T): T => { const was = setActiveSub(undefined); try { return f(); } finally { setActiveSub(was); } };
const now = (v: any, or = 0) => (live(v) ? v() : v ?? or), attribute = (k: string) => k.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase());
const hex = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16)), RDBU = ['#053061', '#4393c3', '#f7f7f7', '#d6604d', '#67001f'].map(hex);

(globalThis as any).start = (page: keyof typeof PAGES, zoom: number, left: number, top: number) => {
  const a = signal(VIEW.start), svg = document.createElementNS(NS, 'svg'), W = 1160, H = 800;
  svg.setAttribute('viewBox', `0 0 ${W} ${H}`); svg.style.cssText = `position:absolute;left:${left}px;top:${top}px;width:${W * zoom}px;height:${H * zoom}px;font-family:Inter,sans-serif`; document.body.append(svg);
  let dirty = true, frames = 0, solid: null | (() => void) = null, move: null | ((x: number) => void) = null, at = 0, moved = false;
  const ticks: { f: (dt: number) => void; on?: () => unknown }[] = [];

  /** Entries made once for a key, moved when their place differs, and told their new value. */
  const list = (it: Item, into: Element) => {
    const g = document.createElementNS(NS, 'g'), have = new Map<any, { x: any; i: any; all: Element[]; stop(): void }>(); into.append(g);
    effect(() => { const xs = it.list(); untracked(() => { const seen = new Set(); let at: Element | null = g.firstElementChild;
      const keys = xs.map(it.key); for (const k of keys) seen.add(k);
      for (const [k, o] of have) if (!seen.has(k)) { o.stop(); for (const e of o.all) { if (e === at) at = e.nextElementSibling; e.remove(); } have.delete(k); }
      xs.forEach((d: any, i: number) => { const k = keys[i]; let o = have.get(k); if (o) { o.x(d); o.i(i); } else { const x = signal(d), n = signal(i), last = g.lastElementChild; const stop = effectScope(() => put(it.make(() => x(), String(k), () => n()), g)); const all: Element[] = []; for (let e = last ? last.nextElementSibling : g.firstElementChild; e; e = e.nextElementSibling) all.push(e); have.set(k, o = { x, i: n, all, stop }); }
        for (const e of o.all) if (e !== at) g.insertBefore(e, at); else at = at!.nextElementSibling; }); }); });
  };
  /** Numbers as colours: a canvas of one pixel a cell, drawn larger. */
  const raster = (it: Item, into: Element) => {
    const f = document.createElementNS(NS, 'foreignObject'), c = document.createElement('canvas'), n = it.cols * it.rows; for (const k of ['x', 'y', 'width', 'height']) f.setAttribute(k, it[k]);
    c.width = it.cols; c.height = it.rows; c.style.cssText = `display:block;width:${it.width}px;height:${it.height}px;image-rendering:pixelated`; f.append(c); into.append(f);
    const g = c.getContext('2d')!, pixels = g.createImageData(it.cols, it.rows), ramp = it.palette?.map(hex) ?? RDBU, table = new Uint32Array(256); for (let i = 0; i < 256; i++) { const t = i / 255 * (ramp.length - 1), k = Math.min(ramp.length - 2, Math.floor(t)), [r, gr, b] = ramp[k].map((v: number, j: number) => Math.round(v + (ramp[k + 1][j] - v) * (t - k))); table[i] = 0xff000000 | b << 16 | gr << 8 | r; }
    const words = new Uint32Array(pixels.data.buffer); bind(it.values, (v) => { for (let i = 0; i < n; i++) words[i] = table[Math.max(0, Math.min(255, (v[i] - it.lo) / (it.hi - it.lo) * 255 + 0.5)) | 0]; g.putImageData(pixels, 0, 0); });
  };
  const flat = (it: Item, into: Element = svg) => {
    if (it.kind === 'each') return list(it, into);
    if (it.kind === 'raster') return raster(it, into);
    if (it.kind === 'group') { const g = document.createElementNS(NS, 'g'); into.append(g); bind(() => `translate(${now(it.x)} ${now(it.y)})`, (t) => g.setAttribute('transform', t)); bind(it.opacity, (o) => g.setAttribute('opacity', o)); return put(it.children, g); }
    const e = document.createElementNS(NS, it.kind); into.append(e);
    // A path has no place of its own in SVG.
    const { x, y, ...rest } = it, own = it.kind === 'path' && (x ?? y) !== undefined; if (own) bind(() => `translate(${now(x)} ${now(y)})`, (t) => e.setAttribute('transform', t));
    for (const [k, v] of Object.entries(own ? rest : it)) {
      if (k === 'kind' || k === 'key' || k === 'drag') continue;
      if (k === 'content') bind(v, (x) => { e.textContent = x; });
      else if (k === 'xy') bind(v, (p) => { let d = 'M'; for (let i = 0; i < p.length; i += 2) d += `${i ? 'L' : ''}${p[i]} ${p[i + 1]}`; e.setAttribute('d', d); });
      else { const name = attribute(k); bind(v, (x) => e.setAttribute(name, x)); }
    }
    if (it.drag) e.addEventListener('pointerdown', (ev) => { const d = it.drag, x0 = ev.clientX, from = d.value(); svg.setPointerCapture(ev.pointerId); move = (x) => d.drives(Math.min(d.max, Math.max(d.min, from + (x - x0) / zoom * d.scale))); });
  };
  svg.addEventListener('pointermove', (ev) => { if (move) { at = ev.clientX; moved = true; } });
  svg.addEventListener('pointerup', () => { move = null; });

  const stage = () => {
    const r = new THREE.WebGLRenderer({ antialias: true }), w = VIEW.width * zoom, h = VIEW.height * zoom; r.setPixelRatio(devicePixelRatio); r.setSize(w, h); r.setClearColor('#ffffff'); r.shadowMap.enabled = true; r.shadowMap.type = THREE.PCFShadowMap;
    r.domElement.style.cssText += `;position:absolute;left:${left + VIEW.x * zoom}px;top:${top + VIEW.y * zoom}px`; document.body.append(r.domElement);
    // Iron's own light (engine/render3d/forward.rs): a sky, a key that casts a 2048 px shadow and a weak light opposite.
    const s = new THREE.Scene(), c = new THREE.PerspectiveCamera(VIEW.fov * 180 / Math.PI, w / h, 0.05, 50), sun = (p: number[], power: number) => { const l = new THREE.DirectionalLight(0xffffff, power * Math.PI); l.position.set(0.95 + 4 * p[0], -0.2 + 4 * p[1], 4 * p[2]); l.target.position.set(0.95, -0.2, 0); s.add(l, l.target); return l; };
    c.position.fromArray(VIEW.eye); c.lookAt(new THREE.Vector3().fromArray(VIEW.at)); s.add(new THREE.HemisphereLight(0xffffff, new THREE.Color().setRGB(0.25, 0.25, 0.25), 0.55 * Math.PI));
    const key = sun([-0.36, 0.8, 0.48], 0.47); sun([2 / 3, 1 / 3, -2 / 3], 0.15); key.castShadow = true; key.shadow.mapSize.set(2048, 2048); Object.assign(key.shadow.camera, { left: -1.4, right: 1.4, top: 1.2, bottom: -1.2, near: 0.5, far: 8 }); key.shadow.bias = -0.0005;
    // Its shadow is mixed in linear light and three's in sRGB: 0.14 there looks as 0.065 here.
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(40, 40), new THREE.ShadowMaterial({ opacity: 0.065 })); floor.rotation.x = -Math.PI / 2; floor.receiveShadow = true; s.add(floor);
    const shapes: Record<string, THREE.BufferGeometry> = { box: new THREE.BoxGeometry(1, 1, 1), sphere: new THREE.SphereGeometry(0.5, 32, 16), cylinder: new THREE.CylinderGeometry(0.5, 0.5, 1, 32) }, ray = new THREE.Raycaster();
    r.domElement.addEventListener('pointerdown', (ev) => { ray.setFromCamera(new THREE.Vector2(ev.offsetX / w * 2 - 1, 1 - ev.offsetY / h * 2), c); (globalThis as any).picked = ray.intersectObjects(s.children)[0]?.object.name; });
    // Iron's ground is under the lowest thing that casts a shadow.
    solid = () => { let low = Infinity; for (const m of s.children) if ((m as any).castShadow && (m as any).isMesh) { const e = m.matrix.elements; m.updateMatrix(); low = Math.min(low, m.position.y - ((m as any).tall ?? Math.abs(e[1]) + Math.abs(e[5]) + Math.abs(e[9])) / 2); } floor.position.y = low; r.render(s, c); };
    const is = (f: (x: any) => void) => (x: any) => { f(x); dirty = true; };
    /** Numbers for a buffer that stands, written over when there are as many. */
    const fill = (g: THREE.BufferGeometry, name: string, v: ArrayLike<number>) => { const had = g.getAttribute(name) as THREE.BufferAttribute; if (had?.array.length === v.length) { (had.array as Float32Array).set(v); had.needsUpdate = true; } else g.setAttribute(name, new THREE.BufferAttribute(Float32Array.from(v), 3).setUsage(THREE.DynamicDrawUsage)); };
    return (it: Item) => {
      if (it.kind === 'polyline3') { const g = new THREE.BufferGeometry(), m = new THREE.Line(g, new THREE.LineBasicMaterial({ color: it.color })); m.frustumCulled = false; s.add(m); return bind(it.points, is((p) => fill(g, 'position', p.flat()))); }
      const own = it.shape === 'indexed' ? new THREE.BufferGeometry() : null, m = new THREE.Mesh(own ?? shapes[it.shape], new THREE.MeshStandardMaterial({ roughness: it.roughness ?? 0.6, metalness: 0, side: own ? THREE.DoubleSide : THREE.FrontSide })); m.name = it.key; m.castShadow = m.receiveShadow = true; s.add(m);
      if (own) { let ix: unknown; (m as any).tall = 0; m.frustumCulled = false; bind(it.geometry, is((q) => { fill(own, 'position', q.positions); if (q.indices !== ix) own.setIndex(new THREE.BufferAttribute(Uint32Array.from((ix = q.indices) as Uint32Array), 1)); if (q.normals) fill(own, 'normal', q.normals); else own.computeVertexNormals(); let low = Infinity; for (let i = 1; i < q.positions.length; i += 3) low = Math.min(low, q.positions[i]); (m as any).tall = -2 * low; })); }
      bind(it.pos, is((p) => m.position.set(p[0], p[1], p[2]))); bind(it.rot, is((q) => m.rotation.set(q[0], q[1], q[2]))); bind(it.scale, is((q) => m.scale.set(q[0], q[1], q[2]))); bind(it.color, is((q) => (m.material as any).color.set(q)));
    };
  };
  const make = (kind: string) => (o: object) => ({ kind, ...o }), kinds = ['group', 'line', 'rect', 'circle', 'ellipse', 'path', 'text', 'raster', 'mesh3d', 'polyline3'];
  const cell = (first: any) => { const s = signal(live(first) ? untracked(first) : first), read = () => s(); return { s, read }; };
  const ui = {
    ...Object.fromEntries(kinds.map((k) => [k, make(k)])), derived: (f: () => any) => computed(f), input: () => a,
    each: (l: any, key: any, make: any) => ({ kind: 'each', list: l, key, make }), when: (on: any, yes: any, no?: any) => ({ kind: 'each', list: () => (on() ? [yes] : no ? [no] : []), key: (f: any) => f === yes, make: (f: any) => untracked(f)() }),
    state: (first: any) => { const { s, read } = cell(first); return Object.assign(read, { set: s, update: (f: any) => s(f(untracked(s))) }); },
    buffer: (first: any) => { const { s } = cell(live(first) ? () => ({ of: first() }) : { of: first }); return Object.assign(() => s().of, { edit: (f: any) => { const { of } = untracked(s); f(of); s({ of }); } }); },
    tick: (f: any, o: any = {}) => { ticks.push({ f, on: o.while }); },
  };
  let mesh: null | ((it: Item) => void) = null;
  const put = (x: any, into: Element = svg): void => { if (!x) return; if (Array.isArray(x)) for (const y of x) put(y, into); else if (x.kind === 'mesh3d' || x.kind === 'polyline3') (mesh ??= stage())(x); else flat(x, into); };
  const outs: Record<string, any> = {};
  for (const { use, inputs, reads = {} } of PAGES[page] as Use[]) new Function('defineModel', PROGRAMS[use])((setup: any) => {
    const made = setup({ a: () => a(), ...Object.fromEntries(Object.entries(inputs ?? {}).map(([k, v]) => [k, () => v])), ...Object.fromEntries(Object.entries(reads).map(([k, [of, name]]) => [k, outs[of][name]])) }, ui);
    outs[use] = Object.fromEntries(Object.entries(made.outputs ?? {}).map(([k, v]) => [k, live(v) ? computed(v as any) : () => v])); put(made.scene);
  });
  let last = performance.now();
  const frame = () => {
    requestAnimationFrame(frame);
    const t = performance.now(), dt = Math.min(0.1, (t - last) / 1000), runs = ticks.filter((k) => !k.on || k.on()); last = t;
    if (moved || runs.length) { frames++; startBatch(); if (moved) { moved = false; move!(at); } for (const k of runs) k.f(dt); endBatch(); }
    if (dirty) { dirty = false; solid?.(); }
  }; frame();
  (globalThis as any).pair = { frames: () => frames, a: () => a(), handle: () => [left + (100 + 900 * a()) * zoom, top + 440 * zoom] };
};
