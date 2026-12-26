/**
 * A plain page that runs the pair's programs: SVG for what is flat, three.js for what is solid. Each live property is an
 * effect that sets one attribute, as Svelte and Solid compile to. No engine, no document. The browser finds what a press
 * is on; a ray does in 3D.
 */
import { computed, effect, endBatch, signal, startBatch } from 'alien-signals';
import * as THREE from 'three';
import { PAGES, PROGRAMS, VIEW } from './programs.js';

type Item = Record<string, any> & { kind: string };
const NS = 'http://www.w3.org/2000/svg', live = (v: unknown): v is () => any => typeof v === 'function';
/** Does `set` now, and again whenever what `v` reads changes. */
const bind = (v: unknown, set: (x: any) => void) => { if (live(v)) effect(() => { set(v()); }); else if (v !== undefined) set(v); };
const NAMES: Record<string, string> = { strokeWidth: 'stroke-width', fontSize: 'font-size', dominantBaseline: 'dominant-baseline' };

(globalThis as any).start = (page: keyof typeof PAGES, zoom: number, left: number, top: number) => {
  const a = signal(VIEW.start), svg = document.createElementNS(NS, 'svg'), W = 1160, H = 800;
  svg.setAttribute('viewBox', `0 0 ${W} ${H}`); svg.style.cssText = `position:absolute;left:${left}px;top:${top}px;width:${W * zoom}px;height:${H * zoom}px;font-family:Inter,sans-serif`; document.body.append(svg);
  let dirty = true, frames = 0, solid: null | (() => void) = null, move: null | ((x: number) => void) = null, at = 0, moved = false;

  const flat = (it: Item, into: Element = svg) => {
    if (it.kind === 'group') { const g = document.createElementNS(NS, 'g'), now = (v: any) => (live(v) ? v() : v ?? 0); into.append(g); bind(() => `translate(${now(it.x)} ${now(it.y)})`, (t) => g.setAttribute('transform', t)); for (const c of it.children.flat(9)) flat(c, g); return; }
    const e = document.createElementNS(NS, it.kind); into.append(e);
    for (const [k, v] of Object.entries(it)) {
      if (k === 'kind' || k === 'key' || k === 'drag') continue;
      if (k === 'content') bind(v, (x) => { e.textContent = x; });
      else if (k === 'xy') bind(v, (p) => { let d = 'M'; for (let i = 0; i < p.length; i += 2) d += `${i ? 'L' : ''}${p[i]} ${p[i + 1]}`; e.setAttribute('d', d); });
      else bind(v, (x) => e.setAttribute(NAMES[k] ?? k, x));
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
    const box = new THREE.BoxGeometry(1, 1, 1), ray = new THREE.Raycaster();
    r.domElement.addEventListener('pointerdown', (ev) => { ray.setFromCamera(new THREE.Vector2(ev.offsetX / w * 2 - 1, 1 - ev.offsetY / h * 2), c); (globalThis as any).picked = ray.intersectObjects(s.children)[0]?.object.name; });
    // Iron's ground is under the lowest thing that casts a shadow.
    solid = () => { let low = Infinity; for (const m of s.children) if ((m as any).castShadow && (m as any).isMesh) { const e = m.matrix.elements; m.updateMatrix(); low = Math.min(low, m.position.y - (Math.abs(e[1]) + Math.abs(e[5]) + Math.abs(e[9])) / 2); } floor.position.y = low; r.render(s, c); };
    return (it: Item) => { const m = new THREE.Mesh(box, new THREE.MeshStandardMaterial({ roughness: it.roughness ?? 0.6, metalness: 0 })); m.name = it.key; m.castShadow = m.receiveShadow = true; s.add(m); const is = (f: (x: any) => void) => (x: any) => { f(x); dirty = true; };
      bind(it.pos, is((p) => m.position.set(p[0], p[1], p[2]))); bind(it.rot, is((q) => m.rotation.set(q[0], q[1], q[2]))); bind(it.scale, is((q) => m.scale.set(q[0], q[1], q[2]))); bind(it.color, is((q) => (m.material as any).color.set(q))); };
  };
  const make = (kind: string) => (o: object) => ({ kind, ...o }), ui = { derived: (f: () => any) => computed(f), input: () => a, group: make('group'), line: make('line'), rect: make('rect'), circle: make('circle'), path: make('path'), text: make('text'), mesh3d: make('mesh3d') };
  let mesh: null | ((it: Item) => void) = null;
  const put = (x: any) => { if (Array.isArray(x)) x.forEach(put); else if (x.kind === 'mesh3d') (mesh ??= stage())(x); else flat(x); };
  for (const p of PAGES[page]) new Function('defineModel', PROGRAMS[p as keyof typeof PROGRAMS])((setup: any) => put(setup({ a: () => a() }, ui).scene));
  const frame = () => { requestAnimationFrame(frame); if (moved) { moved = false; frames++; startBatch(); move!(at); endBatch(); } if (dirty) { dirty = false; solid?.(); } }; frame();
  (globalThis as any).pair = { frames: () => frames, a: () => a(), handle: () => [left + (100 + 900 * a()) * zoom, top + 440 * zoom] };
};
