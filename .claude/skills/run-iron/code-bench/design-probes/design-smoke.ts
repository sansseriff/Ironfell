/**
 * Browser smoke for the design probes: builds small pages through the public SDK
 * (`__iron.code.run`, the agent's own `iron` / `tx`), then measures them from
 * the document (layout boxes, spatial bounds, the commit's layout report) and
 * from pixels (iron.capture PNGs), in the light and the dark theme.
 *
 *   IRON_URL="http://localhost:5197/Ironfell/?gfx=webgl2&new=empty" \
 *     bun .claude/skills/run-iron/code-bench/design-probes/design-smoke.ts [--strict]
 *
 * Env: DPR (1 default; 2 for the 2× check), OUT (default .agents/bench/design-probes/<stamp>@<dpr>).
 * Writes report.json, report.md and every capture there. Prints one line per finding:
 * ok / gap-api / gap-docs / bug-layout / bug-component / bug-render / observed /
 * unmeasured / error (measure.ts says what each means). Exits 0 unless the
 * harness itself fails; --strict also exits 1 on any gap or bug.
 * Free: no model calls. Needs a running Vite dev server.
 */
import { mkdirSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { PageHost } from "../page-host";
import { decodePng, type PngImage } from "../png";
import { wired } from "../wired";
import { ROOT, survey } from "./api-surface";
import {
  contrast, grow, hex, hueName, inkBounds, intersection, modalColour, near, overflow, overlaps, pixel, textColour, toRgb,
  type Box, type Finding, type RGB, type Verdict,
} from "./measure";

const URL = process.env.IRON_URL ?? "http://localhost:5197/Ironfell/?gfx=webgl2&new=empty";
const DPR = Number(process.env.DPR ?? 1);
const OUT = process.env.OUT ?? join(ROOT, ".agents/bench/design-probes", `${new Date().toISOString().replace(/[:.]/g, "-")}@${DPR}`);
const STRICT = process.argv.includes("--strict");
mkdirSync(OUT, { recursive: true });

const findings: Finding[] = [];
const raw: Record<string, unknown> = { url: URL, dpr: DPR };
const say = (f: Finding) => { findings.push(f); console.log(`${f.verdict.padEnd(13)} ${f.id}: ${f.summary}`); };

// ---- page-side helpers, prepended to every script ----------------------------------
const PRELUDE = String.raw`
const num = (v, d = 0) => (typeof v === 'number' && Number.isFinite(v) ? v : d);
/** Every node under root with an absolute layout box (summed transform2d down the tree, size.w/h) and its spatial bounds. */
async function boxes(rootId) {
  const t = await iron.tree(rootId, { leaves: ['transform2d.x', 'transform2d.y', 'size.w', 'size.h'], includeBounds: true });
  const out = {};
  const walk = (n, ox, oy) => {
    const ax = ox + num(n.value('transform2d.x')), ay = oy + num(n.value('transform2d.y'));
    const w = n.value('size.w'), h = n.value('size.h');
    out[n.name || n.id] = { id: n.id, type: n.type, box: typeof w === 'number' && typeof h === 'number' ? [ax, ay, ax + w, ay + h] : null, spatial: n.bounds };
    for (const c of n.children) walk(c, ax, ay);
  };
  walk(t, 0, 0);
  return out;
}
async function capture(page, region, density, theme) {
  const c = await iron.capture(page, { region, density, ...(theme ? { theme } : {}) });
  return { frame: c.frame, pixels: c.pixels, png: c.image.data };
}
/** boxes(rootId) once layout has landed: a stack eases to a new layout (a model answering), so read until two reads agree. */
async function settled(rootId) {
  let last = JSON.stringify(await boxes(rootId));
  for (let i = 0; i < 30; i++) {
    await new Promise((r) => setTimeout(r, 100));
    const now = JSON.stringify(await boxes(rootId));
    if (now === last) return JSON.parse(now);
    last = now;
  }
  return JSON.parse(last);
}
`;

let host: PageHost;
async function run<T = any>(body: string, label: string): Promise<T> {
  const r = (await host.eval(`return await __iron.code.run(${JSON.stringify(PRELUDE + body)})`)) as any;
  if (!r?.ok) throw new Error(`${label}: ${typeof r?.error === "string" ? r.error : JSON.stringify(r?.error ?? r)}`);
  return r.returned as T;
}
/** A probe step that may legitimately fail: its error is evidence, not a harness failure. */
async function attempt<T = any>(body: string, label: string): Promise<{ ok: true; value: T } | { ok: false; error: string }> {
  try { return { ok: true, value: await run<T>(body, label) }; } catch (e) { return { ok: false, error: e instanceof Error ? e.message : String(e) }; }
}

interface Shot { frame: { origin: [number, number]; density: number; size: [number, number] }; img: PngImage; bg: RGB; file: string }
async function shoot(page: string, region: Box, name: string, theme?: "light" | "dark"): Promise<Shot> {
  const side = Math.max(region[2] - region[0], region[3] - region[1]);
  const density = Math.min(DPR, Math.floor((1560 / side) * 100) / 100);
  const c = await run<any>(`return await capture(${JSON.stringify(page)}, ${JSON.stringify(region)}, ${density}${theme ? `, ${JSON.stringify(theme)}` : ""});`, `capture ${name}`);
  const bytes = Buffer.from(c.png, "base64"), file = join(OUT, `${name}.png`);
  writeFileSync(file, bytes);
  const img = decodePng(bytes);
  return { frame: c.frame, img, bg: pixel(img, 1, 1), file };
}
/** Composition px → capture px, and boxes likewise (capture-frame.ts: point = origin + pixel / density). */
const px = (s: Shot, [x, y]: [number, number]): [number, number] => [(x - s.frame.origin[0]) * s.frame.density, (y - s.frame.origin[1]) * s.frame.density];
const pxBox = (s: Shot, b: Box): Box => [...px(s, [b[0], b[1]]), ...px(s, [b[2], b[3]])] as Box;
const toComp = (s: Shot, b: Box): Box => [b[0] / s.frame.density + s.frame.origin[0], b[1] / s.frame.density + s.frame.origin[1], b[2] / s.frame.density + s.frame.origin[0], b[3] / s.frame.density + s.frame.origin[1]];
/** The modal colour of a 5×5 patch at a composition point; `fg` skips the background (a thin track). */
const sample = (s: Shot, at: [number, number], fg = false) => { const [x, y] = px(s, at); return modalColour(s.img, [x - 2, y - 2, x + 3, y + 3], fg ? s.bg : undefined); };
const ink = (s: Shot, b: Box) => { const r = inkBounds(s.img, s.bg, pxBox(s, b)); return r ? toComp(s, r) : null; };
const r1 = (b: Box | null) => b?.map((v) => Math.round(v * 10) / 10) ?? null;

async function setTheme(dark: boolean, ready: () => Promise<boolean>): Promise<number | null> {
  await host.page.emulateMedia({ colorScheme: dark ? "dark" : "light" });
  const t0 = Date.now();
  while (Date.now() - t0 < 8000) {
    await host.page.waitForTimeout(250);
    if (await ready()) return Date.now() - t0;
  }
  return null;
}

// ---- colour, tokens and slider accents ---------------------------------------------
const COLOUR_REGION: Box = [0, 0, 840, 640];
/** A code model that draws whatever colour its input holds (a string, [r, g, b, a] or { rgba }) and echoes it. */
const VIA_PARAM = wired(`function draw({ c }, ui) {
  const h = (x) => Math.round(x <= 1 ? x * 255 : x).toString(16).padStart(2, '0');
  const arr = Array.isArray(c) ? c : c && Array.isArray(c.rgba) ? c.rgba : null;
  const fill = typeof c === 'string' && c[0] === '#' ? c : arr ? '#' + arr.slice(0, 3).map(h).join('') : '#000000';
  return { data: { got: c, type: Array.isArray(c) ? 'array' : typeof c, fill }, scene: [ui.rect({ key: 'r', x: 200, y: 520, width: 120, height: 60, fill })] };
}`, ["got", "type", "fill"]);
async function colourProbes() {
  const made = await run<any>(String.raw`
    const tx = await iron.tx();
    const page = tx.createComposition('Design colour', '2d');
    tx.createNode(page, 'rect', { name: 'literal', x: 40, y: 40, width: 120, height: 60, fill: '#2a78d6' });
    tx.createNode(page, 'rect', { name: 'token string', x: 200, y: 40, width: 120, height: 60, fill: '@accent' });
    tx.createNode(page, 'rect', { name: 'token bind', x: 360, y: 40, width: 120, height: 60, fill: { bind: '@series-2' } });
    tx.createNode(page, 'rect', { name: 'surface', x: 520, y: 40, width: 260, height: 60, fill: '@surface', stroke: '@axis', strokeWidth: 1 });
    tx.createNode(page, 'text', { name: 'ink', x: 536, y: 60, content: 'Ink on surface', fontSize: 18, fill: '@ink' });
    const col = tx.stack(page, { x: 40, y: 140, width: 300, gap: 24, name: 'sliders' });
    const s = (name, color, more = {}) => tx.place('std:slider', col, { name, width: 300, inputs: { label: name, level: 15, min: 0, max: 20, unit: 1, ...(color ? { color } : {}), ...more } });
    s('default'); s('token accent', '@accent'); s('literal green', '#1baf7a'); s('track override', '@accent'); s('track port', null, { track: '#6250d6' });
    tx.place('std:button', page, { name: 'accent button', x: 40, y: 600, inputs: { label: 'Primary', color: '@accent' } });
    tx.place('std:legend', page, { name: 'legend', x: 520, y: 180, inputs: { entries: [{ label: '@series-1 in a record', color: '@series-1', style: 'dot' }, { label: 'literal #e34948', color: '#e34948', style: 'dot' }] } });
    const r = await tx.commit('design probe: colour');
    if (!r.ok) throw new Error(JSON.stringify(r.errors));
    return { page: page.id, col: col.id };
  `, "colour page");
  raw.colourPage = made;

  const override = await attempt(String.raw`
    const b = await boxes(${JSON.stringify(made.col)});
    const tx = await iron.tx();
    tx.override(b['track override'].id, 'slider', { 'slider.track_color': '#6250d6' });
    const r = await tx.commit('design probe: track override');
    return { ok: r.ok, errors: r.errors ?? null };
  `, "track override");
  const sceneToken = await attempt(String.raw`
    const tx = await iron.tx();
    tx.createCodeModel(${JSON.stringify(made.page)}, { name: 'token in scene', source: "defineModel((i, ui) => ({ scene: [ui.rect({ key: 'r', x: 40, y: 520, width: 120, height: 60, fill: '@accent' })] }))" });
    const r = await tx.commit('design probe: token in a code-model scene');
    return { ok: r.ok, errors: r.errors ?? null, models: r.codeModels };
  `, "token in scene");
  const viaParam = await attempt(String.raw`
    const tx = await iron.tx();
    const p = tx.createParam(${JSON.stringify(made.page)}, 'accent colour', '@accent');
    const m = tx.createCodeModel(${JSON.stringify(made.page)}, { name: 'token via param', inputs: { c: p }, source: ${JSON.stringify(VIA_PARAM)} });
    const r = await tx.commit('design probe: token via a param');
    const got = await iron.get(m.id);
    return { ok: r.ok, errors: r.errors ?? null, models: r.codeModels, data: got?.data ?? null, param: p.id };
  `, "token via param");
  const custom = await attempt(String.raw`
    const tx = await iron.tx();
    tx.token('probe-brand', { light: '#0f766e', dark: '#5eead4' });
    tx.createNode(${JSON.stringify(made.page)}, 'rect', { name: 'custom token', x: 360, y: 520, width: 120, height: 60, fill: '@probe-brand' });
    const r = await tx.commit('design probe: custom token');
    return { ok: r.ok, errors: r.errors ?? null, listed: (await iron.tokens()).tokens.find(t => t.name === 'probe-brand') ?? null };
  `, "custom token");
  const state = await run<any>(String.raw`
    const tokens = (await iron.find({ type: 'token', leaves: ['token.light', 'token.dark', 'token.color'] })).map(n => ({ id: n.id, name: n.name, light: n.value('token.light'), dark: n.value('token.dark'), color: n.value('token.color') }));
    const rects = (await iron.find({ in: ${JSON.stringify(made.page)}, type: 'rect', leaves: ['fill.color'] })).map(n => ({ name: n.name, fill: n.leaves['fill.color'] ?? null }));
    const sliders = await settled(${JSON.stringify(made.col)});
    const button = (await boxes(${JSON.stringify(made.page)}))['accent button'] ?? null;
    return { tokens, rects, sliders, button };
  `, "colour state");
  raw.colour = { override, sceneToken, viaParam, custom, state };
  const token = (name: string) => state.tokens.find((t: any) => t.name === name);
  const tl = (name: string) => toRgb(token(name)?.light), td = (name: string) => toRgb(token(name)?.dark);
  const centre = (x: number, y: number): [number, number] => [x + 60, y + 30];

  // The track is the bottom 24 px of a slider's box (its label and value sit above it, inside).
  const sliderAt = (name: string, f: number): [number, number] | null => {
    const b = state.sliders[name]?.box as Box | null;
    return b ? [b[0] + (b[2] - b[0]) * f, b[3] - 12] : null;
  };
  const buttonAt = (): [number, number] | null => { const b = state.button?.box as Box | null; return b ? [b[0] + 4, (b[1] + b[3]) / 2] : null; };
  const read = (s: Shot) => ({
    literal: sample(s, centre(40, 40)), tokenString: sample(s, centre(200, 40)), tokenBind: sample(s, centre(360, 40)),
    surface: sample(s, [760, 90]), sliderDefault: sliderAt("default", 0.3) && sample(s, sliderAt("default", 0.3)!, true),
    sliderToken: sliderAt("token accent", 0.3) && sample(s, sliderAt("token accent", 0.3)!, true),
    sliderLiteral: sliderAt("literal green", 0.3) && sample(s, sliderAt("literal green", 0.3)!, true),
    trackOverride: sliderAt("track override", 0.93) && sample(s, sliderAt("track override", 0.93)!, true),
    trackDefault: sliderAt("default", 0.93) && sample(s, sliderAt("default", 0.93)!, true),
    trackPort: sliderAt("track port", 0.93) && sample(s, sliderAt("track port", 0.93)!, true),
    button: buttonAt() && sample(s, buttonAt()!, true),
    sceneToken: sample(s, centre(40, 520)), viaParam: sample(s, centre(200, 520)), custom: sample(s, centre(360, 520)),
    corner: s.bg,
  });
  const light = await shoot(made.page, COLOUR_REGION, "colour-light");
  const L = read(light);
  const settle = await setTheme(true, async () => near(read(await shoot(made.page, COLOUR_REGION, "colour-dark")).tokenString, td("accent")));
  const D = read(await shoot(made.page, COLOUR_REGION, "colour-dark"));
  await setTheme(false, async () => near(read(await shoot(made.page, COLOUR_REGION, "colour-light-again")).tokenString, tl("accent")));
  raw.colourPixels = { light: L, dark: D, themeSettleMs: settle };
  const show = (c: RGB | null) => (c ? hex(c) : "none");
  const follows = (l: RGB | null, d: RGB | null, name: string) => near(l, tl(name)) && near(d, td(name));

  // Theme tokens on primitives.
  const rectFill = (n: string) => state.rects.find((r: any) => r.name === n)?.fill?.authored;
  const bound = (n: string) => { const a = rectFill(n); return !!a && typeof a === "object" && /@/.test(String((a as { bind?: unknown }).bind ?? "")); };
  for (const [id, name, tok, l, d] of [["token-string-prop", "token string", "accent", L.tokenString, D.tokenString], ["token-bind-prop", "token bind", "series-2", L.tokenBind, D.tokenBind]] as const) {
    say({ id, concern: "theme-tokens", verdict: !bound(name) ? "gap-api" : follows(l, d, tok) ? "ok" : "bug-render",
      summary: `rect fill ${name === "token string" ? "'@" + tok + "'" : "{ bind: '@" + tok + "' }"}: authored ${JSON.stringify(rectFill(name))}; light ${show(l)} vs token ${show(tl(tok))}, dark ${show(d)} vs ${show(td(tok))}`,
      evidence: { authored: rectFill(name), light: l, dark: d } });
  }
  say({ id: "literal-stays-literal", concern: "theme-tokens", verdict: near(L.literal, [42, 120, 214]) && near(D.literal, [42, 120, 214]) ? "ok" : "bug-render",
    summary: `literal #2a78d6 rect: light ${show(L.literal)}, dark ${show(D.literal)} (a literal does not follow the theme, by design)` });
  say({ id: "capture-follows-theme", concern: "theme-tokens", verdict: settle === null ? "bug-render" : "observed",
    summary: settle === null ? `after switching the page to dark, captures kept the light token values for 8 s (corner ${show(L.corner)} → ${show(D.corner)})` : `captures follow the app theme ${settle} ms after the switch; capture background ${show(L.corner)} → ${show(D.corner)}, @surface ${show(L.surface)} → ${show(D.surface)}` });

  // Custom token and the code-model routes.
  if (!custom.ok) say({ id: "custom-token", concern: "theme-tokens", verdict: "gap-api", summary: `tx.token refused: ${custom.error}` });
  else {
    const v = (custom as any).value;
    say({ id: "custom-token", concern: "theme-tokens", verdict: !v.ok ? "gap-api" : near(L.custom, [15, 118, 110]) && near(D.custom, [94, 234, 212]) && v.listed ? "ok" : "bug-render",
      summary: v.ok ? `tx.token('probe-brand', { light: '#0f766e', dark: '#5eead4' }) then fill '@probe-brand': light ${show(L.custom)}, dark ${show(D.custom)}; iron.tokens() lists it: ${JSON.stringify(v.listed)}` : `commit refused: ${JSON.stringify(v.errors)}` });
  }
  const st = sceneToken.ok ? (sceneToken as any).value : null;
  const stModel = st?.models?.[0];
  say({ id: "token-in-scene", concern: "theme-tokens", verdict: !sceneToken.ok || stModel?.status === "error" || stModel?.error ? "gap-api" : follows(L.sceneToken, D.sceneToken, "accent") ? "ok" : "bug-render",
    summary: sceneToken.ok ? `code-model ui.rect({ fill: '@accent' }): model ${stModel?.status ?? "?"}${stModel?.error ? `, error ${JSON.stringify(String(stModel.error).slice(0, 160))}` : ""}; pixel light ${show(L.sceneToken)}, dark ${show(D.sceneToken)}` : `refused: ${sceneToken.error}` });
  const vp = viaParam.ok ? (viaParam as any).value : null;
  say({ id: "token-via-param", concern: "theme-tokens",
    verdict: !viaParam.ok || !vp?.ok ? "gap-api" : follows(L.viaParam, D.viaParam, "accent") ? "ok" : near(L.viaParam, tl("accent")) ? "bug-render" : "gap-api",
    summary: viaParam.ok ? `createParam('@accent') as a code-model input: model received ${JSON.stringify(vp?.data?.got)} (${vp?.data?.type}); pixel light ${show(L.viaParam)}, dark ${show(D.viaParam)}${follows(L.viaParam, D.viaParam, "accent") ? " — the model reruns on a theme switch (the documented route is '@accent' in the scene)" : near(L.viaParam, tl("accent")) ? " — light right, but the model did not rerun for dark" : ""}` : `refused: ${viaParam.error}` });
  {
    // std:legend draws an entry's dot centred at (10, 8 + 20 i) from where it is placed (520, 180).
    const a = sample(light, [530, 188], true), b = sample(light, [530, 208], true);
    say({ id: "token-in-record-input", concern: "theme-tokens", verdict: near(a, tl("series-1")) ? "ok" : near(b, [227, 73, 72]) ? "gap-api" : "unmeasured",
      summary: `std:legend entry { color: '@series-1' } inside a record input: swatch ${show(a)} vs token ${show(tl("series-1"))}; literal control #e34948 drew ${show(b)}` });
  }

  // Slider accents.
  say({ id: "slider-default-colour", concern: "slider-colour", verdict: follows(L.sliderDefault, D.sliderDefault, "accent") ? "ok" : "bug-component",
    summary: `default std:slider level: light ${show(L.sliderDefault)} (${L.sliderDefault ? hueName(L.sliderDefault) : "?"}), dark ${show(D.sliderDefault)} (${D.sliderDefault ? hueName(D.sliderDefault) : "?"}); the theme's @accent is ${show(tl("accent"))} / ${show(td("accent"))}` });
  say({ id: "slider-color-token", concern: "slider-colour", verdict: follows(L.sliderToken, D.sliderToken, "accent") ? "ok" : near(L.sliderToken, L.sliderDefault) ? "bug-component" : "bug-render",
    summary: `std:slider inputs.color '@accent': light ${show(L.sliderToken)}, dark ${show(D.sliderToken)} vs token ${show(tl("accent"))} / ${show(td("accent"))}` });
  say({ id: "slider-color-literal", concern: "slider-colour", verdict: near(L.sliderLiteral, [27, 175, 122]) ? "ok" : near(L.sliderLiteral, L.sliderDefault) ? "bug-component" : "bug-render",
    summary: `std:slider inputs.color '#1baf7a': light ${show(L.sliderLiteral)}` });
  const ov = override.ok ? (override as any).value : null;
  say({ id: "slider-track-override", concern: "slider-colour", verdict: !override.ok || !ov?.ok ? "gap-api" : near(L.trackOverride, [98, 80, 214]) ? "ok" : "bug-render",
    summary: override.ok ? `tx.override(slider, 'slider', { 'slider.track_color': '#6250d6' }): commit ${ov?.ok ? "ok" : JSON.stringify(ov?.errors)}; track pixel ${show(L.trackOverride)} (default track ${show(L.trackDefault)})` : `refused: ${override.error}` });
  say({ id: "slider-track-port", concern: "slider-colour", verdict: near(L.trackPort, [98, 80, 214]) ? "ok" : near(L.trackPort, L.trackDefault) ? "bug-component" : "bug-render",
    summary: `std:slider inputs.track '#6250d6': track pixel ${show(L.trackPort)} (default track ${show(L.trackDefault)})` });
  say({ id: "button-color-token", concern: "slider-colour", verdict: follows(L.button, D.button, "accent") ? "ok" : "bug-component",
    summary: `std:button inputs.color '@accent' fills it: light ${show(L.button)}, dark ${show(D.button)} vs token ${show(tl("accent"))} / ${show(td("accent"))}` });

  // A document-wide restyle: recolour the theme's accent, look, undo.
  const restyle = await attempt(String.raw`
    const tx = await iron.tx();
    tx.token('accent', { light: '#0f766e', dark: '#5eead4' });
    const r = await tx.commit('design probe: restyle the accent');
    return { ok: r.ok, errors: r.errors ?? null };
  `, "restyle");
  if (restyle.ok && (restyle as any).value.ok) {
    const after = read(await shoot(made.page, COLOUR_REGION, "colour-restyled"));
    await run(`const u = await iron.undo(); return u;`, "undo restyle");
    const back = read(await shoot(made.page, COLOUR_REGION, "colour-restyle-undone"));
    say({ id: "accent-token-edit", concern: "slider-colour", verdict: near(after.sliderDefault, [15, 118, 110]) && near(after.button, [15, 118, 110]) ? (near(back.sliderDefault, L.sliderDefault) ? "ok" : "bug-render") : "bug-render",
      summary: `tx.token('accent', { light: '#0f766e', … }) recolours every default slider and accent button: slider ${show(L.sliderDefault)} → ${show(after.sliderDefault)}, button → ${show(after.button)}, undo → ${show(back.sliderDefault)}` });
  } else say({ id: "accent-token-edit", concern: "slider-colour", verdict: "gap-api", summary: `recolouring the accent was refused: ${restyle.ok ? JSON.stringify((restyle as any).value.errors) : restyle.error}` });
  // The other theme without switching the app: a capture's theme option.
  {
    const dark = read(await shoot(made.page, COLOUR_REGION, "colour-dark-option", "dark"));
    const still = read(await shoot(made.page, COLOUR_REGION, "colour-light-after-option"));
    say({ id: "capture-theme-option", concern: "theme-tokens", verdict: near(dark.tokenString, td("accent")) && near(dark.surface, D.surface) && near(still.tokenString, tl("accent")) ? "ok" : "bug-render",
      summary: `iron.capture(page, { theme: 'dark' }) with the app light: @accent ${show(dark.tokenString)} (dark ${show(td("accent"))}), page ${show(dark.corner)}; the app stays light: ${show(still.tokenString)}` });
  }
  const ready = async (dark: boolean) => near(read(await shoot(made.page, COLOUR_REGION, "theme-check")).tokenString, dark ? td("accent") : tl("accent"));
  return { page: made.page as string, ready };
}

// ---- flex layout ------------------------------------------------------------------------
const LABELS = {
  short: { title: "Beam settings", slider: "Gap", field: "Width", b: ["Run", "Reset", "Save"], readout: "Spread", leg: ["model", "data"] },
  long: { title: "Optical bench alignment settings for the second interferometer arm", slider: "Mirror-to-detector working distance (calibrated)",
    field: "Substrate thickness at the centre", b: ["Run full calibration sweep", "Reset every manual override", "Save"], readout: "Peak-to-valley wavefront spread at 633 nm", leg: ["Gaussian beam propagation model", "Measured knife-edge profile"] },
} as const;
type LabelSet = keyof typeof LABELS;
const SPARK = "defineModel(({ w, h }, ui) => ({ scene: [ui.rect({ key: 'frame', x: 0.5, y: 0.5, width: () => Math.max(1, w() - 1), height: () => Math.max(1, h() - 1), fill: 'none', stroke: '#868e96', strokeWidth: 1 }), ui.polyline({ key: 'wave', points: () => Array.from({ length: 41 }, (_, i) => [i * w() / 40, h() / 2 + (h() / 2 - 4) * Math.sin(i / 40 * Math.PI * 2)]), stroke: '#2a78d6', strokeWidth: 2 })] }))";
const MODEL = "defineModel((i, ui) => ({ size: [320, 50], scene: [ui.rect({ key: 'box', x: 0, y: 0, width: 320, height: 50, fill: '#c3c2b7' }), ui.text({ key: 't', x: 8, y: 16, content: 'code model, size [320, 50]', fontSize: 13, fill: '#0b0b0b' })] }))";

async function layoutPage(W: number, set: LabelSet) {
  const T = LABELS[set], tag = `${W} ${set}`;
  const made = await run<any>(String.raw`
    const T = ${JSON.stringify(T)};
    const tx = await iron.tx();
    const page = tx.createComposition('Design layout ${tag}', '2d');
    const root = tx.stack(page, { x: 40, y: 60, width: ${W}, padding: 16, gap: 24, alignItems: 'stretch', name: 'root' });
    tx.createNode(root, 'text', { name: 'title', content: T.title, fontSize: 20, fontWeight: 600, fill: '@ink' });
    const row = tx.stack(root, { flexDirection: 'row', gap: 24, alignItems: 'start', name: 'row' });
    const controls = tx.stack(row, { flexGrow: 1, gap: 32, alignItems: 'stretch', name: 'controls' });
    tx.place('std:slider', controls, { name: 'slider', inputs: { label: T.slider, level: 12, min: 0, max: 20, unit: 1, readout: true, suffix: ' mm' } });
    tx.place('std:field', controls, { name: 'field', inputs: { label: T.field, value: 3.5 } });
    const buttons = tx.stack(controls, { flexDirection: 'row', gap: 8, name: 'buttons' });
    T.b.forEach((label, i) => tx.place('std:button', buttons, { name: 'b' + (i + 1), inputs: { label } }));
    const side = tx.stack(row, { width: 240, gap: 16, name: 'side' });
    tx.place('std:readout', side, { name: 'readout', inputs: { label: T.readout, value: 12.5, fontSize: 28, reference: 20 } });
    tx.place('std:legend', side, { name: 'legend', inputs: { entries: [{ label: T.leg[0], color: '#2a78d6' }, { label: T.leg[1], color: '#eb6834', style: 'dashed' }] } });
    tx.createNode(side, 'rect', { name: 'marker', width: 60, height: 12, fill: '@muted' });
    const spark = tx.defineComponent('Probe spark ${tag}', { width: 200, height: 60, build(c) { c.kernel({ inputs: { w: c.size.width, h: c.size.height }, source: ${JSON.stringify(SPARK)} }); } });
    tx.place(spark, root, { name: 'spark', height: 60, alignSelf: 'stretch' });
    const model = tx.createCodeModel(root, { name: 'probe model ${tag}', source: ${JSON.stringify(MODEL)} });
    tx.createNode(root, 'text', { name: 'footer', content: 'footer after the code model', fontSize: 13, fill: '@ink-2' });
    const r = await tx.commit('design probe: layout ${tag}');
    if (!r.ok) throw new Error(JSON.stringify(r.errors));
    const b = await settled(root.id);
    const items = await iron.sceneItems(model.id);
    return { page: page.id, root: root.id, model: model.id, layout: r.layout ?? null, boxes: b, modelItems: items.map(i => ({ key: i.key, bounds: i.bounds })) };
  `, `layout ${tag}`);
  return made;
}

async function soloPage(set: LabelSet) {
  const T = LABELS[set];
  return run<any>(String.raw`
    const T = ${JSON.stringify(T)};
    const tx = await iron.tx();
    const page = tx.createComposition('Design solo ${set}', '2d');
    // Start-aligned: each part at its own size, not stretched to its neighbours'.
    const col = tx.stack(page, { x: 120, y: 120, gap: 110, alignItems: 'start', name: 'solo' });
    tx.place('std:slider', col, { name: 'slider', width: 260, inputs: { label: T.slider, level: 12, min: 0, max: 20, unit: 1, readout: true, suffix: ' mm' } });
    tx.place('std:field', col, { name: 'field', width: 260, inputs: { label: T.field, value: 3.5 } });
    tx.place('std:button', col, { name: 'button', inputs: { label: T.b[0] } });
    tx.place('std:readout', col, { name: 'readout', inputs: { label: T.readout, value: 12.5, fontSize: 28, reference: 20 } });
    tx.place('std:legend', col, { name: 'legend', inputs: { entries: [{ label: T.leg[0], color: '#2a78d6' }, { label: T.leg[1], color: '#eb6834', style: 'dashed' }] } });
    // The labels as free text in the components' fonts: their natural widths.
    tx.createNode(col, 'text', { name: 'button text', content: T.b[0], fontSize: 14, fontWeight: 500 });
    tx.createNode(col, 'text', { name: 'field text', content: T.field, fontSize: 13 });
    const r = await tx.commit('design probe: solo ${set}');
    if (!r.ok) throw new Error(JSON.stringify(r.errors));
    return { page: page.id, layout: r.layout ?? null, boxes: await settled(col.id) };
  `, `solo ${set}`);
}

/** Layout box of a named node: the summed-leaf box when the marker check passed, else spatial bounds. */
function boxOf(b: Record<string, any>, name: string, leafOk: boolean): Box | null {
  const n = b[name];
  return (leafOk ? n?.box : n?.spatial) ?? n?.box ?? null;
}

async function layoutProbes() {
  const pages: Record<string, any> = {};
  for (const set of ["short", "long"] as LabelSet[]) {
    // Solo: each component alone, 110 px from the next, so ink outside its box is its own.
    const solo = await soloPage(set);
    const shot = await shoot(solo.page, [0, 0, 760, 1100], `solo-${set}-light`);
    const solo_ = Object.fromEntries(["slider", "field", "button", "readout", "legend"].map((name) => {
      const box = solo.boxes[name]?.box as Box | null;
      if (!box) return [name, { box: null }];
      const seen = ink(shot, grow(box, { left: 90, top: 50, right: 420, bottom: 50 }));
      return [name, { box: r1(box), spatial: r1(solo.boxes[name]?.spatial), ink: r1(seen), overflow: seen ? overflow(box, seen) : null }];
    }));
    pages[`solo ${set}`] = { ...solo, measured: solo_, shot: relative(OUT, shot.file) };
    // Labels that do not fit: compare each label's natural width with the room its component gives it.
    const natural = (n: string) => { const b = solo.boxes[n]?.spatial as Box | null; return b ? Math.round(b[2] - b[0]) : null; };
    const btn = (solo_ as any).button, fld = (solo_ as any).field;
    const bw = natural("button text"), fw = natural("field text");
    // A label fits its part when it fits on a line, or wraps and the part grows to hold it (no ink outside).
    const fit = (natural: number, room: number, o: { max: number } | null) => natural <= room ? "fits on one line" : o && o.max <= 2 ? "wraps inside its box" : null;
    if (btn.box && bw !== null) {
      const room = btn.box[2] - btn.box[0] - 28, how = fit(bw, room, btn.overflow);
      say({ id: `button-label-fit-${set}`, concern: "flex-sizing", verdict: how ? "ok" : "bug-component",
        summary: `std:button label "${LABELS[set].b[0]}" is ${bw} px wide; the button is ${Math.round(btn.box[2] - btn.box[0])} px (14 px padding each side): ${how ?? `drawn ${btn.overflow?.max ?? "?"} px outside the button`}` });
    }
    if (fld.box && fw !== null) {
      const room = fld.box[2] - fld.box[0], how = fit(fw, room, fld.overflow);
      say({ id: `field-label-fit-${set}`, concern: "flex-sizing", verdict: how ? "ok" : "bug-component",
        summary: `std:field label "${LABELS[set].field}" is ${fw} px wide above a ${Math.round(room)} px entry: ${how ?? `drawn ${fld.overflow?.max ?? "?"} px outside the field`}` });
    }
    for (const name of ["slider", "field", "button", "readout", "legend"]) {
      const m = (solo_ as any)[name];
      if (!m.box || !m.ink) { say({ id: `solo-${name}-${set}`, concern: "flex-sizing", verdict: "unmeasured", summary: `no ${m.box ? "ink" : "layout box"} for std:${name}` }); continue; }
      const o = m.overflow;
      say({ id: `solo-${name}-${set}`, concern: "flex-sizing", verdict: o.max > 2 ? "bug-component" : "ok",
        summary: `std:${name} (${set} labels) box ${JSON.stringify(m.box)}, ink ${JSON.stringify(m.ink)}: drawn ${o.max > 2 ? `outside its layout box by top ${o.top}, right ${o.right}, bottom ${o.bottom}, left ${o.left} px — a stack cannot reserve that room` : "inside its layout box"}` });
    }

    const byWidth: Record<number, any> = {};
    for (const W of [900, 560]) {
      const p = await layoutPage(W, set);
      const b = p.boxes;
      const right = 40 + W + 80;
      const bottom = Math.max(...Object.values(b).map((n: any) => (n.box ?? n.spatial ?? [0, 0, 0, 0])[3]), 400) + 60;
      const s = await shoot(p.page, [0, 0, Math.max(right, 1100), bottom], `layout-${W}-${set}-light`);
      // The marker rect validates summed leaves against spatial bounds.
      const mk = b.marker, leafOk = !!mk?.box && !!mk?.spatial && mk.box.every((v: number, i: number) => Math.abs(v - mk.spatial[i]) <= 1.5);
      const box = (n: string) => boxOf(b, n, leafOk);
      const root = box("root"), row = box("row"), controls = box("controls"), side = box("side"), slider = box("slider"), field = box("field"), spark = box("spark"), footer = box("footer");
      const m: Record<string, unknown> = { leafOk, marker: mk };
      // Flex allocation.
      const exp = row && side ? (row[2] - row[0]) - (side[2] - side[0]) - 24 : null;
      m.controlsWidth = controls && controls[2] - controls[0]; m.controlsExpected = exp;
      m.rowWidth = row && row[2] - row[0]; m.rowExpected = W - 32;
      m.sliderWidth = slider && slider[2] - slider[0]; m.fieldWidth = field && field[2] - field[0]; m.sparkWidth = spark && spark[2] - spark[0];
      // Pixels: does the slider track span its box; what it draws outside; does the spark fill its box.
      if (slider) {
        // The track is the bottom 24 px of the slider's box; sample a line across it, avoiding the thumb's height.
        const mid = slider[3] - 12;
        const track = ink(s, [slider[0] - 2, mid - 1, slider[2] + 2, mid + 1]);
        // Right of the box, up to the side column (whose own readout is not the slider's).
        const readout = ink(s, [slider[2] + 1, slider[1], side && side[0] > slider[2] + 3 ? side[0] - 1 : slider[2] + 400, slider[3]]);
        // Anything drawn in the 20 px above the box (inside the root's 24 px gap under the title) is the slider's own.
        const label = ink(s, [slider[0] - 2, slider[1] - 21, slider[0] + 900, slider[1] - 1]);
        Object.assign(m, { track: r1(track), readoutInk: r1(readout), labelInk: r1(label) });
        m.readoutIntoSide = readout && side ? r1(intersection(readout, side)) : null;
        m.labelPastControls = label && controls ? Math.max(0, Math.round(label[2] - controls[2])) : null;
      }
      if (spark) m.sparkInk = r1(ink(s, spark));
      const items = (p.modelItems as { key: string; bounds: Box | null }[]).map((i) => i.bounds).filter(Boolean) as Box[];
      const modelBox: Box | null = items.length ? [Math.min(...items.map((i) => i[0])), Math.min(...items.map((i) => i[1])), Math.max(...items.map((i) => i[2])), Math.max(...items.map((i) => i[3]))] : null;
      m.modelBox = r1(modelBox);
      m.modelOverlaps = overlaps([["spark", spark], ["model", modelBox], ["footer", footer]].filter(([, x]) => x).map(([id, x]) => ({ id: id as string, box: x as Box })), 1);
      // Buttons: ink in the 8 px gaps between them is a label escaping its box.
      const bs = ["b1", "b2", "b3"].map(box);
      m.buttons = bs.map(r1);
      // 2 px in from each edge: a 1 px outline at a fractional edge antialiases into the next pixel, a label does not stop there.
      m.buttonGapInk = bs.slice(0, -1).map((bx, i) => bx && bs[i + 1] ? r1(ink(s, [bx[2] + 2, bx[1] + 2, bs[i + 1]![0] - 2, bx[3] - 2])) : null);
      m.buttonsPastControls = bs.map((bx) => (bx && controls ? Math.max(0, bx[2] - controls[2]) : null));
      // Side column: auto-sized readout/legend against the fixed 240 px column and the root edge.
      const readoutBox = box("readout"), legendBox = box("legend");
      m.readoutBox = r1(readoutBox); m.legendBox = r1(legendBox);
      m.sidePastRoot = [readoutBox, legendBox].map((x) => (x && root ? Math.max(0, x[2] - root[2]) : null));
      m.layoutReport = p.layout;
      byWidth[W] = { p, m, shot: s };
      pages[`layout ${W} ${set}`] = { page: p.page, boxes: b, modelItems: p.modelItems, measured: m, shot: relative(OUT, s.file) };
      const where = `(${W} px, ${set} labels)`;
      const tol = 2;
      if (!leafOk) say({ id: `box-method-${W}-${set}`, concern: "flex-sizing", verdict: "unmeasured", summary: `summed transform2d/size leaves disagree with spatial bounds for a plain rect ${where}: ${JSON.stringify(mk)}; using spatial bounds, which include drawn overflow` });
      say({ id: `row-fill-${W}-${set}`, concern: "flex-sizing",
        verdict: exp === null || m.controlsWidth == null ? "unmeasured" : Math.abs((m.controlsWidth as number) - exp) <= tol && Math.abs((m.rowWidth as number) - (W - 32)) <= tol ? "ok" : "bug-layout",
        summary: `column with alignItems 'stretch' gives its row ${m.rowWidth} px (expect ${W - 32}); flexGrow: 1 controls get ${m.controlsWidth} px (expect ${exp}) ${where}` });
      say({ id: `stretch-use-${W}-${set}`, concern: "flex-sizing",
        verdict: !slider || !controls ? "unmeasured" : Math.abs((m.sliderWidth as number) - (controls[2] - controls[0])) <= tol && Math.abs((m.fieldWidth as number) - (controls[2] - controls[0])) <= tol ? "ok" : "bug-layout",
        summary: `placed std:slider / std:field in a stretch column: ${m.sliderWidth} / ${m.fieldWidth} px of ${controls ? controls[2] - controls[0] : "?"} ${where}` });
      if (slider) {
        const t = m.track as Box | null;
        say({ id: `slider-track-fills-${W}-${set}`, concern: "flex-sizing",
          verdict: !t ? "unmeasured" : t[0] <= slider[0] + 3 && t[2] >= slider[2] - 3 ? "ok" : "bug-component",
          summary: `slider track ink ${JSON.stringify(t)} vs box ${JSON.stringify(r1(slider))} ${where}` });
        say({ id: `slider-overflow-${W}-${set}`, concern: "flex-sizing",
          verdict: m.readoutIntoSide || (m.labelPastControls as number) > 2 ? "bug-component" : m.readoutInk || m.labelInk ? "observed" : "ok",
          summary: `slider draws outside its box: label ${JSON.stringify(m.labelInk)}, readout ${JSON.stringify(m.readoutInk)}${m.readoutIntoSide ? `; the readout overlaps the side column at ${JSON.stringify(m.readoutIntoSide)}` : ""}${(m.labelPastControls as number) > 2 ? `; the label runs ${m.labelPastControls} px past its column` : ""} ${where}` });
      }
      const gapInk = (m.buttonGapInk as (Box | null)[]).filter(Boolean);
      const past = (m.buttonsPastControls as (number | null)[]).filter((x) => (x ?? 0) > tol);
      say({ id: `button-labels-${W}-${set}`, concern: "flex-sizing", verdict: gapInk.length || past.length ? "bug-component" : "ok",
        summary: `button row: ${gapInk.length} label(s) spill into the 8 px gaps${past.length ? `, buttons run ${past.join(", ")} px past their column` : ""} ${where}` });
      const sp = m.sparkInk as Box | null;
      say({ id: `kernel-fills-${W}-${set}`, concern: "flex-sizing",
        verdict: !spark || !sp ? "unmeasured" : root && Math.abs((spark[2] - spark[0]) - (root[2] - root[0] - 32)) > tol ? "bug-layout" : Math.abs(sp[0] - spark[0]) <= 3 && Math.abs(sp[2] - spark[2]) <= 3 ? "ok" : "bug-component",
        summary: `defineComponent kernel reading c.size.width, placed with alignSelf 'stretch': box ${JSON.stringify(r1(spark))}, ink ${JSON.stringify(sp)} ${where}` });
      const mo = m.modelOverlaps as any[];
      const sceneBox = boxOf(b, `probe model ${W} ${set} scene`, leafOk);
      const fills = !!sceneBox && !!root && Math.abs((sceneBox[2] - sceneBox[0]) - (root[2] - root[0] - 32)) <= tol;
      say({ id: `code-model-in-stack-${W}-${set}`, concern: "flex-sizing", verdict: !modelBox ? "unmeasured" : mo.length ? "bug-layout" : fills ? "ok" : "bug-layout",
        summary: `code model returning size [320, 50] in a stretching column: its box ${JSON.stringify(r1(sceneBox))} (ui.size; the column's inner width is ${root ? root[2] - root[0] - 32 : "?"}), drawn at ${JSON.stringify(r1(modelBox))}${mo.length ? `, overlapping ${mo.map((o) => `${o.a}/${o.b}`).join(", ")}` : ", in flow"} ${where}` });
      const sp2 = (m.sidePastRoot as (number | null)[]).filter((x) => (x ?? 0) > tol);
      say({ id: `side-column-${W}-${set}`, concern: "flex-sizing", verdict: sp2.length ? "bug-component" : "ok",
        summary: `auto-sized readout ${JSON.stringify(m.readoutBox)} and legend ${JSON.stringify(m.legendBox)} in a 240 px column${sp2.length ? ` run ${sp2.join(", ")} px past the root's right edge` : " stay inside the root"} ${where}` });
      const rep = (p.layout?.[p.page] ?? p.layout?.[`Design layout ${W} ${set}`] ?? null) as any;
      say({ id: `layout-report-${W}-${set}`, concern: "flex-sizing", verdict: "observed",
        summary: rep ? `commit layout report: ${rep.overlapCount ?? 0} overlapping texts, ${rep.clippedCount ?? 0} clipped, past edge ${JSON.stringify(rep.pastEdge ?? [])} ${where}`
          : `commit layout report: nothing for this page${p.layout ? ` (pages reported: ${Object.keys(p.layout).join(", ")})` : ""} ${where}` });
    }
    // Width response: what fills should shrink by exactly the width removed.
    const [a, b] = [byWidth[900]?.m, byWidth[560]?.m];
    if (a && b) for (const k of ["sliderWidth", "sparkWidth"] as const) {
      const d = (a[k] ?? NaN) - (b[k] ?? NaN);
      say({ id: `width-response-${k}-${set}`, concern: "flex-sizing", verdict: !Number.isFinite(d) ? "unmeasured" : Math.abs(d - 340) <= 2 ? "ok" : "bug-layout",
        summary: `${k} 900 → 560 px root: ${a[k]} → ${b[k]} (Δ ${Number.isFinite(d) ? d : "?"}, expect 340, ${set} labels)` });
    }
  }
  return pages;
}

/** Dark pass: recapture every page, check the background and text contrast follow. */
async function darkPass(pages: Record<string, any>, ready: (dark: boolean) => Promise<boolean>) {
  const settled = await setTheme(true, () => ready(true));
  for (const [name, p] of Object.entries(pages)) {
    if (!p.shot) continue;
    const region: Box = name.startsWith("solo") ? [0, 0, 760, 1100] : [0, 0, Math.max(40 + Number(name.split(" ")[1]) + 80, 1100), Math.max(...Object.values(p.boxes).map((n: any) => (n.box ?? n.spatial ?? [0, 0, 0, 0])[3]), 400) + 60];
    const s = await shoot(p.page, region, `${name.replace(/ /g, "-")}-dark`);
    const title = p.boxes?.title?.box ?? p.boxes?.title?.spatial;
    const slider = p.boxes?.slider?.box;
    // A part that drew nothing visible against the page (text left in the light theme's ink) is 1:1.
    const textContrast = (b: Box | null) => { if (!b) return null; const c = textColour(s.img, pxBox(s, b), s.bg); return c ? Math.round(contrast(c, s.bg) * 10) / 10 : 1; };
    // The readout's headline and the legend's labels: parts that draw in @ink, on every page.
    const partBox = (n: string) => (p.boxes?.[n]?.box ?? p.boxes?.[n]?.spatial ?? null) as Box | null;
    p.dark = { shot: relative(OUT, s.file), background: hex(s.bg), titleContrast: textContrast(title), sliderLabelContrast: slider ? textContrast([slider[0], slider[1], slider[2], slider[1] + 16]) : null,
      readoutContrast: textContrast(partBox("readout")), legendContrast: textContrast(partBox("legend")) };
  }
  await setTheme(false, () => ready(false));
  const measured = (d: any) => [d.titleContrast, d.sliderLabelContrast, d.readoutContrast, d.legendContrast] as (number | null)[];
  const low = Object.entries(pages).filter(([, p]) => p.dark && measured(p.dark).some((c) => c !== null && c < 4.5));
  const blind = Object.entries(pages).filter(([, p]) => p.dark && measured(p.dark).every((c) => c === null)).map(([n]) => n);
  say({ id: "dark-text-contrast", concern: "theme-tokens", verdict: settled === null || blind.length ? "unmeasured" : low.length ? "bug-render" : "ok",
    summary: settled === null ? "an @accent rect never took its dark value after switching to dark" : `${blind.length ? `nothing measured on ${blind.join(", ")}; ` : ""}dark captures: ${Object.entries(pages).filter(([, p]) => p.dark).map(([n, p]) => `${n} bg ${p.dark.background} title ${p.dark.titleContrast ?? "-"}:1 label ${p.dark.sliderLabelContrast ?? "-"}:1 readout ${p.dark.readoutContrast ?? "-"}:1 legend ${p.dark.legendContrast ?? "-"}:1`).join("; ")}` });
}

function writeReport(api: Finding[], pages: unknown) {
  const all = [...api.map((f) => ({ ...f, source: "static" })), ...findings.map((f) => ({ ...f, source: "browser" }))];
  writeFileSync(join(OUT, "report.json"), JSON.stringify({ ...raw, findings: all, pages }, null, 2));
  const count = (v: Verdict) => all.filter((f) => f.verdict === v).length;
  const md = [
    `# Design probes · ${new Date().toISOString()} · ${DPR}×`, "",
    `${URL}`, "",
    (["ok", "gap-api", "gap-docs", "bug-layout", "bug-component", "bug-render", "observed", "unmeasured", "error"] as Verdict[]).map((v) => `${v}: ${count(v)}`).join(" · "), "",
    "| source | concern | verdict | id | summary |", "|---|---|---|---|---|",
    ...all.map((f) => `| ${f.source} | ${f.concern} | ${f.verdict} | ${f.id} | ${f.summary.replace(/\|/g, "\\|")} |`), "",
    "## Captures", "", ...["colour-light", "colour-dark", "colour-dark-option", "colour-restyled", "solo-short-light", "solo-long-light", "layout-900-long-light", "layout-560-long-light", "layout-560-long-dark"].map((n) => `![${n}](${n}.png)`),
  ].join("\n");
  writeFileSync(join(OUT, "report.md"), md);
}

// ---- main ----------------------------------------------------------------------------------
let exit = 0;
host = await PageHost.launch({ size: `1600x1000@${DPR}` });
try {
  await host.page.emulateMedia({ colorScheme: "light" });
  await host.goto(URL, "window.__iron?.code");
  await host.page.waitForFunction("!!window.__documentOpened && !!window.__iron.scope().current", null, { timeout: 60_000 });
  host.takeLogs();
  const api = survey();
  let colour: Awaited<ReturnType<typeof colourProbes>> | null = null;
  try { colour = await colourProbes(); } catch (e) { say({ id: "colour-probes", concern: "theme-tokens", verdict: "error", summary: String(e instanceof Error ? e.message : e).slice(0, 400) }); }
  let pages: Record<string, any> = {};
  try { pages = await layoutProbes(); } catch (e) { say({ id: "layout-probes", concern: "flex-sizing", verdict: "error", summary: String(e instanceof Error ? e.message : e).slice(0, 400) }); }
  if (colour && Object.keys(pages).length) {
    try { await darkPass(pages, colour.ready); } catch (e) { say({ id: "dark-pass", concern: "theme-tokens", verdict: "error", summary: String(e instanceof Error ? e.message : e).slice(0, 400) }); }
  }
  await host.shot(join(OUT, "app-light.png"));
  raw.pageErrors = host.takeLogs().errors;
  writeReport(api, pages);
  const bad = findings.filter((f) => f.verdict.startsWith("gap") || f.verdict.startsWith("bug"));
  const broken = findings.filter((f) => f.verdict === "error");
  console.log(`\n${findings.length} browser findings (${bad.length} gaps/bugs, ${broken.length} probe errors); report: ${relative(ROOT, join(OUT, "report.md"))}`);
  if (broken.length) exit = 2;
  else if (STRICT && bad.length) exit = 1;
} catch (e) {
  console.error("design smoke harness failed:", e);
  exit = 2;
} finally {
  await host.close();
}
process.exit(exit);
