/**
 * The optical workbench, without a browser: the optics against textbook values, the
 * three models compiled and run the way Iron runs them, checked for anything that stays still when an
 * input moves, the actions the buttons call, and the build script
 * dry-run against a recording stand-in for the `iron` SDK.
 *
 *   bun test .claude/skills/run-iron/examples/optical-workbench
 */
import { describe, expect, test } from 'bun:test';
import { compile, wire, type Setup } from '../../../../../src-ui/model/live';
import { check } from '../../../../../src-ui/model/live-check';
import { ui } from '../../../../../src-ui/model/scene';
import { measureText } from '../../../../../src-ui/model/text-measure';
import { buildScript, checkScript, updateScript } from './build';
import { ACTIONS, DEFAULTS, LAYOUT, MODEL_NAMES, SLIDERS, SOURCES } from './models';
import { loadOptics } from './optics';

const O = loadOptics();

// ---- a model, run as Iron runs it, and its items as it writes them ----
const models = { optics: compile(SOURCES.optics), diagram: compile(SOURCES.diagram), bench3d: compile(SOURCES.bench3d) };
/** The items of a scene that is one ui.items, before Iron turns them into what it draws. */
const written = (setup: Setup, inputs: Record<string, unknown>): any[] =>
  (setup(Object.fromEntries(Object.entries(inputs).map(([k, v]) => [k, () => v])), { ...ui, derived: (f: unknown) => f, items: (f: () => unknown) => f() }).scene as any[]) ?? [];

function runModel(setup: Setup, inputs: Record<string, unknown>) {
  const t0 = performance.now();
  const m = wire(setup, inputs), f = m.flush();
  const ms = performance.now() - t0;
  if (f.errors) throw new Error(f.errors[0]);
  const all = [...m.records.values()] as any[];
  return { data: JSON.parse(JSON.stringify(m.outputs)), scene: written(setup, inputs), norm: { scene: all.filter((r) => r.kind !== 'polyline3'), lines: all.filter((r) => r.kind === 'polyline3') }, ms };
}
/** Where a shape is drawn, half its line included. A curve counts with its handles. */
function extent(r: any): [number, number, number, number] {
  const x = r['transform2d.x'], y = r['transform2d.y'], d = r['path.d'], half = (r['stroke.color'] ?? '#00000000').endsWith('00') ? 0 : (r['stroke.width'] ?? 1) / 2;
  const box = (l: number, t: number, w: number, h: number): [number, number, number, number] => [x + l - half, y + t - half, x + l + w + half, y + t + h + half];
  if (r['size.w'] !== undefined) return box(0, 0, r['size.w'], r['size.h']);
  if (r['radius.rx'] !== undefined) return box(-r['radius.rx'], -r['radius.ry'], 2 * r['radius.rx'], 2 * r['radius.ry']);
  if (r['text.content'] !== undefined) { const m = measureText(r['text.content'], { fontSize: r['font.size'], fontWeight: r['font.weight'] }); return box(0, 0, m.width, m.height); }
  if (typeof d === 'string' && /[^MLQCZ\d\s.,e+-]/.test(d)) throw new Error(`${r.key}: a path this cannot measure: ${d}`);
  const at = typeof d === 'string' ? (d.match(/-?\d*\.?\d+(?:e[+-]?\d+)?/g) ?? []).map(Number) : d as number[];
  const xs = at.filter((_, i) => i % 2 === 0), ys = at.filter((_, i) => i % 2 === 1), l = Math.min(...xs), t = Math.min(...ys);
  return box(l, t, Math.max(...xs) - l, Math.max(...ys) - t);
}
/** The whole chain for one bench setting: optics upstream, then both views. */
function bench(settings: Partial<Record<string, number>> = {}) {
  const inputs = { ...DEFAULTS, ...settings };
  const optics = runModel(models.optics, inputs);
  const diagram = runModel(models.diagram, { a: optics.data, lens: inputs.lens, screen: inputs.screen });
  const bench3d = runModel(models.bench3d, { b: optics.data.bench });
  return { inputs, optics, diagram, bench3d, a: optics.data };
}
const act = (name: string, settings: Partial<Record<string, number>> = {}) => { const set = wire(models.optics, { ...DEFAULTS, ...settings }).act(name); return set && { set }; };

describe('thin-lens optics', () => {
  test('Gaussian lens law and magnification', () => {
    expect(O.imageDistance(200, 100)).toBeCloseTo(200, 9);          // 2f–2f
    expect(O.magnification(200, 200)).toBeCloseTo(-1, 9);
    expect(O.imageDistance(300, 100)).toBeCloseTo(150, 9);
    expect(O.magnification(300, 150)).toBeCloseTo(-0.5, 9);
    expect(O.imageDistance(50, 100)).toBeCloseTo(-100, 9);          // virtual, upright, ×2
    expect(O.magnification(50, -100)).toBeCloseTo(2, 9);
    expect(O.imageDistance(100, 100)).toBe(Infinity);
  });

  test("Newton's form x·x′ = f² holds across the bench", () => {
    for (const f of [25, 50, 100, 250]) for (const u of [30, 120, 333, 900]) {
      if (u === f) continue;
      const v = O.imageDistance(u, f);
      expect((u - f) * (v - f)).toBeCloseTo(f * f, 6);
    }
  });

  test("Bessel's conjugates focus the same separation, and need L ≥ 4f", () => {
    const [u1, u2] = O.besselPositions(600, 100);
    for (const u of [u1, u2]) expect(u + O.imageDistance(u, 100)).toBeCloseTo(600, 9);
    expect(u1 * u2).toBeCloseTo(600 * 100, 6);
    expect(O.besselPositions(400, 100)).toEqual([200, 200]);
    expect(O.besselPositions(399, 100)).toEqual([]);
  });

  test('every ray from a point meets at its image (paraxial imaging is exact)', () => {
    const f = 100, u = 300, h = 12, v = O.imageDistance(u, f);
    for (let yL = -12.7; yL <= 12.7; yL += 2.54) expect(O.traceY(h, u, yL, f, v)).toBeCloseTo(-0.5 * h, 9);
  });

  test("the geometric blur is the ray fan's spread on the screen", () => {
    const f = 100, u = 300, D = 25.4, v = O.imageDistance(u, f);
    for (const s of [100, 140, 150, 170, 400]) {
      const spread = Math.abs(O.traceY(0, u, D / 2, f, s) - O.traceY(0, u, -D / 2, f, s));
      expect(O.geometricBlur(D, v, s)).toBeCloseTo(spread, 9);
    }
    // A virtual image's cone only spreads; at infinity it stays the aperture's width.
    expect(O.geometricBlur(10, -100, 100)).toBeCloseTo(20, 9);
    expect(O.geometricBlur(10, Infinity, 100)).toBe(10);
  });

  test('N-BK7 matches the catalogue: n_d, n_F, n_C and the Abbe number', () => {
    const nd = O.nBK7(587.56), nF = O.nBK7(486.13), nC = O.nBK7(656.27);
    expect(nd).toBeCloseTo(1.5168, 4);
    expect(nF).toBeCloseTo(1.5224, 4);
    expect(nC).toBeCloseTo(1.5143, 4);
    expect((nd - 1) / (nF - nC)).toBeCloseTo(64.17, 1);
    // Longitudinal colour of a thin singlet: f_C − f_F = f (n_d − 1)(n_F − n_C) / ((n_C − 1)(n_F − 1)), about f / V.
    const dF = O.focalAt(100, 656.27) - O.focalAt(100, 486.13);
    expect(dF).toBeCloseTo((100 * (nd - 1) * (nF - nC)) / ((nC - 1) * (nF - 1)), 9);
    expect(Math.abs(dF / (100 / 64.17) - 1)).toBeLessThan(0.01);
    expect(O.focalAt(100, 587.56)).toBeCloseTo(100, 12);
    expect(O.focalAt(100, 450)).toBeLessThan(100);                  // blue focuses short
  });

  test('Airy disc and depth of focus', () => {
    // 2.44 λ N: 550 nm at f/4 is 5.37 µm.
    expect(O.airyDiameter(550, 100, 25)).toBeCloseTo(2.44 * 550e-6 * 4, 12);
    // At best focus ± the depth of focus, the spot is exactly at the sharp threshold.
    const D = 25.4, v = 150, coc = 0.02, airy = O.airyDiameter(550, v, D);
    const dof = O.depthOfFocus(D, v, coc, airy), T = O.sharpThreshold(coc, airy);
    for (const z of [v - dof, v + dof]) expect(Math.hypot(O.geometricBlur(D, v, z), airy)).toBeCloseTo(T, 9);
    // Diffraction-limited (CoC below the Airy disc): depth of focus is ±N·Airy ≈ ±2.44 λ N².
    const small = O.depthOfFocus(5, 150, 0.001, O.airyDiameter(550, 150, 5));
    expect(small).toBeCloseTo((150 / 5) * O.airyDiameter(550, 150, 5), 9);
  });

  test('depth of field: objects at its limits blur exactly to the allowance', () => {
    const f = 100, D = 25.4, s = 150, allow = 0.05;
    const { near, far } = O.objectRange(f, D, s, allow);
    expect(near).toBeLessThan(300);
    expect(far).toBeGreaterThan(300);
    for (const u of [near, far]) expect(O.geometricBlur(D, O.imageDistance(u, f), s)).toBeCloseTo(allow, 9);
  });
});

describe('the optics model (diagnostics and actions)', () => {
  test('opens 30 mm out of focus, says which way, and the plot brackets both positions', () => {
    const { a } = bench();
    expect(a.image).toBe('real');
    expect(a.level).toBe('adjust');
    expect(a.focus_error_mm).toBeGreaterThan(25);
    expect(a.advice).toContain('toward');
    expect(a.curve.z.length).toBe(121);
    expect(Math.min(...a.curve.z)).toBeLessThan(a.best_screen_mm);
    expect(Math.max(...a.curve.z)).toBeGreaterThan(DEFAULTS.screen);
    for (const k of ['z', 'blur_um', 'airy_um']) for (const x of a.curve[k]) expect(Number.isFinite(x) && x > 0).toBe(true);
  });

  test('Focus the screen puts it at best focus, and then it reads in focus', () => {
    const set = act('focusScreen').set;
    const { a } = bench(set);
    expect(set.screen).toBeCloseTo(DEFAULTS.lens + O.imageDistance(DEFAULTS.lens, O.focalAt(DEFAULTS.f, DEFAULTS.lambda)), 9);
    expect(a.level).toBe('ok');
    expect(a.in_focus).toBe(true);
    expect(Math.abs(a.focus_error_mm)).toBeLessThan(0.01);
    expect(a.spot_um).toBeLessThanOrEqual(a.threshold_um);
  });

  test('the two Bessel lens positions both focus on the screen where it is', () => {
    for (const name of ['lensNear', 'lensFar']) {
      const set = act(name).set;
      const { a } = bench(set);
      expect(a.in_focus).toBe(true);
    }
    expect(act('lensNear').set.lens).toBeLessThan(act('lensFar').set.lens);
    // Too close to fit 4f: no move.
    expect(act('lensNear', { screen: 300 })).toBeUndefined();
  });

  test('2f–2f gives unit magnification in focus', () => {
    const set = act('twoF');
    const { a } = bench(set.set);
    expect(a.m).toBeCloseTo(-1, 3);
    expect(a.in_focus).toBe(true);
    expect(act('twoF', { f: 300 })).toBeUndefined();               // 4f = 1.2 m: off the rail
  });

  test('says why there is no image, for each way there can be none', () => {
    expect(bench({ lens: 80 }).a).toMatchObject({ image: 'virtual', level: 'error' });
    expect(bench({ lens: 80 }).a.advice).toContain('move the lens past');
    expect(bench({ lens: 300, screen: 200 }).a).toMatchObject({ level: 'error', status: 'Screen is not past the lens' });
    const f550 = O.focalAt(100, 550);
    expect(bench({ lens: f550 }).a.image).toBe('infinity');
    const far = bench({ lens: 110, screen: 1000 }).a;                 // v ≈ 1.1 m
    expect(far.status).toContain('past the rail');
    expect(act('focusScreen', { lens: 110 })).toBeUndefined();
  });

  test('flags fast cones and diffraction-limited settings', () => {
    expect(bench({ f: 50, D: 50.8, lens: 70, screen: 245 }).a.paraxial).toBe(false);
    expect(bench().a.paraxial).toBe(true);
    const slow = bench({ D: 3, coc: 2 }).a;
    expect(slow.notes.join(' ')).toContain('Diffraction-limited');
    expect(slow.threshold_um).toBeGreaterThan(slow.coc_um);
  });

  test('wavelength moves focus: blue focuses closer than red', () => {
    const blue = bench({ lambda: 450 }).a, red = bench({ lambda: 650 }).a;
    expect(blue.best_screen_mm).toBeLessThan(red.best_screen_mm);
    expect(red.best_screen_mm - blue.best_screen_mm).toBeGreaterThan(1);
  });
});

describe('the views', () => {
  // Corners and edges of every slider, the failure cases, and the defaults.
  const cases: Partial<Record<string, number>>[] = [{}, { lens: 20 }, { lens: 980 }, { screen: 40 }, { screen: 1000 }, { lens: 80 }, { lens: 300, screen: 200 },
    { f: 25 }, { f: 300 }, { D: 3 }, { D: 50.8 }, { h: 2 }, { h: 30 }, { lambda: 400 }, { lambda: 700 }, { coc: 2 }, { coc: 100 },
    { lens: O.focalAt(100, 550) }, { lens: 110, screen: 1000 }, { f: 50, D: 50.8, lens: 55, screen: 600 }, act('twoF').set, act('focusScreen').set];

  test('moved in any way, each model shows what it would set up afresh', () => {
    const { inputs, optics } = bench();
    expect(check(models.optics, inputs)).toEqual([]);
    expect(check(models.diagram, { a: optics.data, lens: inputs.lens, screen: inputs.screen })).toEqual([]);
    expect(check(models.bench3d, { b: optics.data.bench })).toEqual([]);
  });

  test('every setting draws: valid scenes, unique keys, finite numbers, fast', () => {
    for (const c of cases) {
      const b = bench(c);
      expect(b.optics.norm.scene.length).toBe(0);
      expect(b.diagram.norm.scene.length).toBeGreaterThan(30);
      expect(b.diagram.norm.scene.length).toBeLessThan(400);
      expect(b.bench3d.norm.scene.length).toBeGreaterThan(10);
      expect(b.bench3d.norm.lines.length).toBeLessThanOrEqual(2000);
      for (const ln of b.bench3d.norm.lines) for (const p of ln['line3.points']) expect(Number.isFinite(p)).toBe(true);
      for (const m of [b.optics, b.diagram, b.bench3d]) expect(m.ms).toBeLessThan(50);
    }
  });

  test('the diagram stays inside its panel', () => {
    const V = LAYOUT.diagram;
    for (const c of cases) {
      for (const r of bench(c).diagram.norm.scene as any[]) {
        const [x0, y0, x1, y1] = extent(r);
        if (x0 < V.x - 0.5 || x1 > V.x + V.width + 0.5 || y0 < V.y - 0.5 || y1 > V.y + V.height + 0.5) {
          throw new Error(`${r.key} (${r.kind}) spans ${extent(r).join(', ')}: outside the panel for ${JSON.stringify(c)}`);
        }
      }
    }
  });

  test('ray segments stay in the field, and lines are clipped not dropped', () => {
    const V = LAYOUT.diagram;
    const b = bench();
    const rays = b.diagram.scene.filter((it: any) => /^(tip|axis|pr)[AB]\d$/.test(it.key));
    expect(rays.length).toBe(7 * 2 + 4 * 2 + 3 * 2);
    for (const r of rays) for (const y of [r.y1, r.y2]) expect(y >= V.y + 100 - 1e-6 && y <= V.y + 404 + 1e-6).toBe(true);
  });

  test('the lens and screen drag their sliders, with focus detents', () => {
    const b = bench();
    const items = Object.fromEntries((b.diagram.norm.scene as any[]).map((r) => [r.key, r]));
    const lens = b.diagram.scene.find((it: any) => it.key === 'lensCarrier');
    const screen = b.diagram.scene.find((it: any) => it.key === 'screenCarrier');
    expect(lens.drag.drives).toEqual({ input: 'lens' });
    expect(screen.drag.drives).toEqual({ input: 'screen' });
    const kx = b.diagram.data.px_per_mm;
    expect(lens.drag.scale).toBeCloseTo(1 / kx, 12);
    // Detents: both Bessel positions and 2f for the lens; best focus for the screen.
    for (const u of b.a.bessel_mm) expect(lens.drag.snap.some((x: number) => Math.abs(x - u) < 0.01)).toBe(true);
    expect(lens.drag.snap.some((x: number) => Math.abs(x - 2 * b.a.f_mm) < 0.01)).toBe(true);
    expect(screen.drag.snap[0]).toBeCloseTo(b.a.best_screen_mm, 1);
    // Bounds match the sliders', so a drag stops where the slider does.
    const spec = Object.fromEntries(SLIDERS.map((s) => [s.key, s]));
    expect([lens.drag.min, lens.drag.max]).toEqual([spec.lens.min, spec.lens.max]);
    expect([screen.drag.min, screen.drag.max]).toEqual([spec.screen.min, spec.screen.max]);
    // The carrier is drawn where the slider says.
    expect(items.lensCarrier['transform2d.x'] + 12).toBeCloseTo(LAYOUT.diagram.x + 50 + DEFAULTS.lens * kx, 6);
  });

  test('the spot on the screen shrinks to a point at best focus', () => {
    const spot = (s: Partial<Record<string, number>>) => {
      const it = bench(s).diagram.scene.find((x: any) => x.key === 'tipSpot');
      return Math.abs(it.y2 - it.y1);
    };
    expect(spot({})).toBeGreaterThan(20);
    expect(spot(act('focusScreen').set)).toBeLessThanOrEqual(1.01);
  });

  test('the 3D bench follows the same state', () => {
    const b = bench({ lens: 250, screen: 700 });
    const at = (key: string) => b.bench3d.scene.find((x: any) => x.key === key);
    expect(at('lens').pos[0]).toBeCloseTo(25, 9);
    expect(at('screen').pos[0]).toBeCloseTo(70, 9);
    expect(at('lens').glass).toBe(true);
    expect(b.bench3d.scene.filter((x: any) => x.kind === 'polyline3').length).toBe(26);
    // A tip ray lands on the screen where the 2D trace says it does.
    const ray = at('tipRay0');
    const f = b.a.bench.f, h = DEFAULTS.h, yL = 0, zL = DEFAULTS.D / 2;
    expect(ray.points[2][1]).toBeCloseTo(10 + O.traceY(h, 250, yL, f, 450) / 10, 9);
    expect(ray.points[2][2]).toBeCloseTo(O.traceY(0, 250, zL, f, 450) / 10, 9);
    // Best focus is marked where the image forms.
    expect(at('bestFocus').pos[0]).toBeCloseTo(b.a.bench.best / 10, 9);
  });
});

describe('the build script', () => {
  /** A stand-in for the SDK: records what the script asks for, refs and outs included. */
  function fakeIron(index: any) {
    const calls: { op: string; args: any[] }[] = [];
    let n = 0;
    const ref = (kind: string, name?: string) => {
      const r: any = { __ref: true, kind, name, id: undefined as string | undefined, out: (port?: string) => ({ from: r, port }) };
      return r;
    };
    const rec = (op: string, kind: string) => (...args: any[]) => { const r = ref(kind, args.find((a) => a && typeof a === 'object' && !a.__ref && 'name' in a)?.name ?? (typeof args[0] === 'string' ? args[0] : undefined)); calls.push({ op, args: [...args, r] }); return r; };
    const tx = {
      createComposition: rec('createComposition', 'composition'), stack: rec('stack', 'group'), grid: rec('grid', 'group'), createNode: rec('createNode', 'node'),
      place: rec('place', 'use'), createCodeModel: rec('createCodeModel', 'code_model'), embed: rec('embed', 'embed'),
      setCodeModel: rec('setCodeModel', 'none'),
      commit: async (label: string) => {
        for (const c of calls) { const r = c.args[c.args.length - 1]; r.id = `#${++n}`; }
        calls.push({ op: 'commit', args: [label] });
        return { ok: true, codeModels: [] };
      },
    };
    const iron = { index: async () => index, tx: async () => tx, get: async () => ({ data: null }) };
    return { iron, calls };
  }
  const run = async (script: string, iron: unknown) => {
    const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
    return new AsyncFunction('iron', 'console', script)(iron, console);
  };
  // As index() answers in a fresh document (no field says which page is shown).
  const emptyIndex = { compositions: [{ id: '#0', name: 'other', dims: '2d', children: 0 }, { id: '#1', name: 'main', dims: '2d', children: 0 }], codeModels: [], sliders: [] };

  test('builds the whole workbench in one transaction, on the empty shown page', async () => {
    const { iron, calls } = fakeIron(emptyIndex);
    const out = await run(buildScript(), iron);
    expect(out.ok).toBe(true);
    expect(calls.filter((c) => c.op === 'commit').length).toBe(1);
    // The empty main page is reused (not the first empty one); only the 3D bench composition is created.
    expect(calls.find((c) => c.op === 'stack')!.args[0]).toBe('#1');
    expect(calls.filter((c) => c.op === 'createComposition').map((c) => c.args.slice(0, 2))).toEqual([['Optical bench 3D', '3d']]);
    const sliders = calls.filter((c) => c.op === 'place' && c.args[0] === 'std:slider');
    expect(sliders.map((c) => c.args[2].name)).toEqual(SLIDERS.map((s) => s.key));
    for (const c of sliders) expect(c.args[2].inputs.unit).toBe(1);   // value = level: drags invert onto it exactly
    // The models carry exactly the sources the tests ran, wired as the tests wired them.
    const cm = Object.fromEntries(calls.filter((c) => c.op === 'createCodeModel').map((c) => [c.args[1].name, c.args]));
    expect(cm[MODEL_NAMES.optics][1].source).toBe(SOURCES.optics);
    expect(cm[MODEL_NAMES.diagram][1].source).toBe(SOURCES.diagram);
    expect(cm[MODEL_NAMES.bench3d][1].source).toBe(SOURCES.bench3d);
    expect(Object.keys(cm[MODEL_NAMES.optics][1].inputs).sort()).toEqual(SLIDERS.map((s) => s.key).sort());
    expect(Object.keys(cm[MODEL_NAMES.diagram][1].inputs).sort()).toEqual(['a', 'lens', 'screen']);
    expect(cm[MODEL_NAMES.diagram][1].inputs.lens.from.name).toBe('lens');
    expect(cm[MODEL_NAMES.bench3d][0].kind).toBe('composition');      // drawn in the 3D composition
    expect(cm[MODEL_NAMES.bench3d][1].inputs.b.port).toBe('bench');
    // Buttons call the analysis's actions, all of which exist.
    const buttons = calls.filter((c) => c.op === 'place' && c.args[0] === 'std:button');
    expect(buttons.map((c) => c.args[2].inputs.action)).toEqual(ACTIONS.map((a) => a.action));
    for (const b of buttons) expect(Object.keys(wire(models.optics, DEFAULTS).actions)).toContain(b.args[2].inputs.action);
    expect(calls.filter((c) => c.op === 'embed').length).toBe(1);
    expect(out.ids.optics).toMatch(/^#\d+$/);
  });

  test('every plot column and readout field it reads exists in the analysis data', async () => {
    const { iron, calls } = fakeIron(emptyIndex);
    await run(buildScript(), iron);
    const { a } = bench();
    const fields = new Set<string>();
    for (const c of calls) for (const v of Object.values(c.args.find((x) => x && x.inputs)?.inputs ?? {}) as any[]) if (v && v.from?.kind === 'code_model' && v.from.name === 'optics' && v.port) fields.add(v.port);
    expect([...fields].sort()).toEqual(['best_screen_mm', 'bench', 'curve', 'dof_mm', 'focus_error_mm', 'm', 'N_working', 'spot_um', 'threshold_um', 'v_mm'].sort());
    for (const f of fields) expect(f in a).toBe(true);
    const plot = calls.find((c) => c.op === 'place' && c.args[0] === 'std:plot')!;
    expect(plot.args[2].inputs.xKey in a.curve).toBe(true);
    for (const c of calls.filter((c) => c.op === 'place' && c.args[0] === 'std:plot_line')) expect(c.args[2].inputs.dataKey in a.curve).toBe(true);
  });

  test('a new page when the shown one is in use; refuses to build twice', async () => {
    const busy = { ...emptyIndex, compositions: emptyIndex.compositions.map((c) => ({ ...c, children: 4 })) };
    const a = fakeIron(busy);
    await run(buildScript(), a.iron);
    expect(a.calls.filter((c) => c.op === 'createComposition').map((c) => c.args[0])).toEqual(['Optical workbench', 'Optical bench 3D']);
    const b = fakeIron({ ...emptyIndex, codeModels: [{ id: '#9', name: 'optics' }] });
    const out = await run(buildScript(), b.iron);
    expect(out).toMatchObject({ ok: false, built: true });
    expect(b.calls.length).toBe(0);
  });

  test('update replaces the three sources in one commit; check reads only', async () => {
    const idx = { ...emptyIndex, codeModels: Object.values(MODEL_NAMES).map((name, k) => ({ id: `#${k + 10}`, name, status: 'ready', sceneItems: 1 })) };
    const u = fakeIron(idx);
    const out = await run(updateScript(), u.iron);
    expect(out.ok).toBe(true);
    expect(u.calls.filter((c) => c.op === 'setCodeModel').map((c) => c.args[1].source)).toEqual([SOURCES.optics, SOURCES.diagram, SOURCES.bench3d]);
    const k = fakeIron(idx);
    const chk = await run(checkScript(), k.iron);
    expect(chk.models.every((m: any) => m.status === 'ready')).toBe(true);
    expect(k.calls.length).toBe(0);
  });
});
