/**
 * The 2026-12-01 vias/polyimide-cable chat, replayed, then timed.
 *
 * `vias-chat/steps.json` (built by `vias-chat/build-steps.py` from the agent
 * log) holds the agent's 25 applied edits in order, with the user's own work
 * between turns (via drags as the overrides they left, the red line, the X
 * marks) as edits too. Ids are a per-client counter, so a step that must mint
 * a known id (`pad`) first moves the counter there through save/load; every
 * later `#id` in the agent's edits then names the node it named in the chat.
 *
 * Then it compares the replayed document with the one the agent was last sent
 * (`vias-chat/final-v200.xml`) and times the interactions the user did at the
 * end: dragging signal and ground vias in both figures, and panning.
 *
 *   URL='http://localhost:5185/Ironfell/?gfx=webgl2&showcase=0' bun vias-chat.ts
 *
 * Env: SAVE=out.json writes the replayed document; ONLY_REPLAY=1 skips timing;
 * LOAD=doc.json skips the replay and times that document; SIZE=WxH@dpr;
 * HEADED=1 shows the browser.
 */
import { chromium, type Page } from 'playwright-core';
import { readFile, writeFile, mkdir } from 'node:fs/promises';

const here = new URL('./', import.meta.url).pathname;
const base = process.env.URL ?? 'http://localhost:5185/Ironfell/?gfx=webgl2&showcase=0';
const url = (() => { const u = new URL(base); u.searchParams.delete('demo'); u.searchParams.set('new', 'empty'); return u.toString(); })();
const [w, h, dpr] = (process.env.SIZE ?? '1680x1000@1').split(/[x@]/).map(Number);
const MOVE_MS = Number(process.env.MOVE_MS ?? 8);
type Step = { kind: 'agent' | 'user'; label: string; pad: string | null; xml: string };

const A = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz';
const dec = (id: string) => [...id.replace(/^#/, '')].reduce((n, c) => n * 62 + A.indexOf(c), 0);

const browser = await chromium.launch({
  executablePath: process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  headless: !process.env.HEADED, args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', '--enable-unsafe-webgpu'],
});
let failures = 0;
try {
  const page = await browser.newPage({ viewport: { width: w, height: h }, deviceScaleFactor: dpr || 1 });
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(String(e)));
  // LOGS=<regex>: print matching console lines (with &bevy=debuglog in URL).
  const logs = process.env.LOGS ? new RegExp(process.env.LOGS) : null;
  if (logs) page.on('console', m => { if (logs.test(m.text())) console.log(`  [console] ${m.text().slice(0, 300)}`); });
  await page.goto(url);
  await page.waitForSelector('.loading', { state: 'detached', timeout: 60000 });
  await page.waitForFunction(async () => {
    try { return !!(await (window as any).__iron.command({ op: 'schema' })).types; } catch { return false; }
  }, undefined, { timeout: 30000 });
  // The overlay leaves before the scope's document is in.
  await page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, undefined, { timeout: 60000 }).catch(() => {});
  await page.waitForFunction(async () => {
    try { await (window as any).__iron.save(); return true; } catch { return false; }
  }, undefined, { timeout: 30000, polling: 250 });
  await page.waitForTimeout(1000);

  if (process.env.LOAD) {
    await page.evaluate(t => (window as any).__iron.load(t), await readFile(process.env.LOAD, 'utf8'));
  } else {
    failures += await replay(page);
  }
  // PRE_EDIT='<edit>…</edit>': an experiment on the replayed document before timing.
  if (process.env.PRE_EDIT) console.log(`pre-edit: ${JSON.stringify(await page.evaluate(x => (window as any).__iron.edit(x), process.env.PRE_EDIT)).slice(0, 200)}`);
  if (process.env.SAVE) await writeFile(process.env.SAVE, await page.evaluate(() => (window as any).__iron.save() as Promise<string>));
  if (!process.env.ONLY_REPLAY) await timeInteractions(page);
  if (errors.length) { console.log(`page errors:\n  ${errors.join('\n  ')}`); failures++; }
} finally {
  await browser.close();
}
console.log(failures ? `${failures} problem(s)` : 'vias chat: replay and timings done');
process.exit(failures ? 1 : 0);

/** Move the id counter to `target` so the next create mints it. */
async function padTo(page: Page, target: string): Promise<string | null> {
  const text: string = await page.evaluate(() => (window as any).__iron.save());
  const doc = JSON.parse(text);
  const now = doc.next_ids['0'] ?? 0;
  const want = dec(target);
  if (now > want) return `counter is at ${now}, past ${target} (${want})`;
  if (now === want) return null;
  // Loading recounts from the live nodes, so mint throwaway nodes instead:
  // deleting them leaves the counter where they took it.
  const n = want - now;
  const made = `<edit>${Array.from({ length: n }, (_, i) => `<let in="#1" id="$pad${i}" value="0"/>`).join('')}</edit>`;
  const r = await page.evaluate(x => (window as any).__iron.edit(x), made);
  const ids = Object.values(r.aliases ?? {}) as string[];
  await page.evaluate(x => (window as any).__iron.edit(x), `<edit>${ids.map(id => `<delete id="${id}"/>`).join('')}</edit>`);
  const after = JSON.parse(await page.evaluate(() => (window as any).__iron.save())).next_ids['0'];
  return after === want ? null : `padding left the counter at ${after}, not ${want}`;
}

async function replay(page: Page): Promise<number> {
  const steps: Step[] = JSON.parse(await readFile(`${here}vias-chat/steps.json`, 'utf8'));
  let bad = 0;
  const t0 = performance.now();
  for (const [i, s] of steps.entries()) {
    if (s.pad) {
      const problem = await padTo(page, s.pad);
      if (problem) { console.log(`step ${i + 1} (${s.label}): ${problem}`); bad++; }
    }
    const started = performance.now();
    const r = await page.evaluate(x => (window as any).__iron.edit(x), s.xml);
    const ms = performance.now() - started;
    const ok = r?.ok ?? !/edit-failed|error/.test(JSON.stringify(r));
    const created = [...JSON.stringify(r).matchAll(/created alias=\\"[^"\\]+\\" id=\\"(#[0-9A-Za-z]+)\\"/g)].map(m => m[1]);
    if (!ok) bad++;
    console.log(`${String(i + 1).padStart(2)} ${s.kind.padEnd(5)} ${ok ? 'ok  ' : 'FAIL'} ${ms.toFixed(0).padStart(5)} ms  ${s.label}${created.length ? `  [${created.sort((a, b) => dec(a) - dec(b))[0]}…]` : ''}${ok ? '' : `\n      ${JSON.stringify(r).slice(0, 400)}`}`);
  }
  console.log(`replayed ${steps.length} steps in ${((performance.now() - t0) / 1000).toFixed(1)} s`);
  // Compare with what the agent was last sent: element ids, tags and names.
  const final = await readFile(`${here}vias-chat/final-v200.xml`, 'utf8');
  const view = await page.evaluate(() => (window as any).__iron.view({ fidelity: 'full' }));
  const text = typeof view === 'string' ? view : JSON.stringify(view);
  // The index's rows (library, model, palette, tokens) are not the drawing.
  const sig = (t: string) => new Set([...t.matchAll(/<([a-z]+) id="(#[^"]+)"(?: name="([^"]*)")?/g)].filter(m => !['library', 'model', 'palette', 'token'].includes(m[1])).map(m => `${m[1]} ${m[2]} ${m[3] ?? ''}`));
  const want = sig(final), got = sig(text.replace(/\\"/g, '"'));
  const missing = [...want].filter(x => !got.has(x)), extra = [...got].filter(x => !want.has(x));
  console.log(`final document: ${want.size} elements expected, ${missing.length} missing, ${extra.length} extra`);
  if (missing.length) console.log(`  missing: ${missing.slice(0, 20).join('; ')}`);
  if (extra.length) console.log(`  extra: ${extra.slice(0, 20).join('; ')}`);
  if (missing.length) bad++;
  return bad;
}

async function timeInteractions(page: Page) {
  // Wait for things to settle, then time the scenarios.
  await page.waitForTimeout(1500);
  await mkdir(`${here}screenshots`, { recursive: true });
  await page.screenshot({ path: `${here}screenshots/vias-chat.png` });
  const timings = (reset: boolean) => page.evaluate(r => (window as any).__iron.timings(r), reset);
  const report = (name: string, t: any, ms: number) => {
    const p = t.phases;
    const fps = (p.frame.n / (ms / 1000)).toFixed(1);
    console.log(`${name}: ${p.frame.n} frames in ${(ms / 1000).toFixed(1)} s (${fps} fps); frame p50 ${p.frame.p50} p95 ${p.frame.p95} max ${p.frame.max} ms; ` +
      `advance p50 ${p.advance.p50} p95 ${p.advance.p95}; propagate p50 ${p.propagate.p50}; action p50 ${p.action.p50}; display_list p50 ${p.display_list.p50}; encode p50 ${p.encode.p50}; render p50 ${p.render.p50}; drawn ${t.drawn}; commands ${t.commands}; culled ${t.culled}`);
  };
  await timings(true);
  const t0 = performance.now();
  await page.waitForTimeout(2000);
  report('at rest, zoom 1', await timings(true), performance.now() - t0);

  // The whole drawing, as the user worked on it: both figures in view.
  const panels = await page.evaluate(() => [...document.querySelectorAll('[data-panel-id]')].map(el => {
    const r = el.getBoundingClientRect();
    return { id: el.getAttribute('data-panel-id'), x: r.left, y: r.top, width: r.width, height: r.height };
  }));
  // The Main tab's view: the largest panel showing a composition.
  const viewer = panels.filter(p => p.width > 0).sort((a, b) => b.width * b.height - a.width * a.height)[0];
  console.log(`viewer: ${JSON.stringify(viewer)}`);
  await page.mouse.move(viewer.x + viewer.width / 2, viewer.y + viewer.height / 2);
  await page.keyboard.press('Shift+1');
  await page.waitForTimeout(1000);
  // Zoom-fit frames the content's bounds with 5% margins each side: the
  // background rects, (-76.43, -160) to (3140.86, 1940).
  const [bx0, by0, bx1, by1] = [-76.4289, -160, 1650 - 76.4289 + 1567.29, 1940];
  const s = Math.min(viewer.width / ((bx1 - bx0) * 1.1), viewer.height / ((by1 - by0) * 1.1));
  const cx = viewer.x + viewer.width / 2 - ((bx0 + bx1) / 2) * s, cy = viewer.y + viewer.height / 2 - ((by0 + by1) / 2) * s;
  const screen = (x: number, y: number) => ({ x: cx + x * s, y: cy + y * s });
  await page.screenshot({ path: `${here}screenshots/vias-chat-fit.png` });
  await timings(true);
  let t = performance.now();
  await page.waitForTimeout(2000);
  report(`at rest, fit (zoom ${s.toFixed(3)})`, await timings(true), performance.now() - t);
  if (process.env.RASTER_REPORT) console.log(`  chunks at rest: ${JSON.stringify(await page.evaluate(() => (window as any).__iron.command({ op: 'render_inspector', panel: 'viewer' }))).slice(0, 1500)}`);

  // A drag the user's way: press, then the pointer moving every 16 ms for
  // `ms`, along `path(f)` (f from 0 to 1), in document coordinates.
  const drag = async (name: string, from: { x: number; y: number }, path: (f: number) => { x: number; y: number }, expect: string, ms = 3000) => {
    const a = screen(from.x, from.y);
    await page.mouse.move(a.x, a.y);
    await page.waitForTimeout(300);
    const hovered = await page.evaluate(() => (window as any).__iron.hovered());
    if (!hovered.includes(expect)) console.log(`  ${name}: expected to press on ${expect}, hovering ${JSON.stringify(hovered)}`);
    await page.mouse.down();
    await page.waitForTimeout(100);
    await timings(true);
    const started = performance.now();
    let moves = 0;
    for (let el = 0; el < ms; el = performance.now() - started) {
      const p = screen(...Object.values(path(el / ms)) as [number, number]);
      await page.mouse.move(p.x, p.y);
      moves++;
      // A mouse reports at 60–125 Hz; one move per rendered frame or more,
      // so content changes on consecutive frames as in a hand drag.
      await page.waitForTimeout(MOVE_MS);
    }
    if (process.env.RASTER_REPORT) console.log(`  chunks mid-drag: ${JSON.stringify(await page.evaluate(() => (window as any).__iron.command({ op: 'render_inspector', panel: 'viewer' }))).slice(0, 3000)}`);
    const r = await timings(true);
    const took = performance.now() - started;
    await page.mouse.up();
    await page.waitForTimeout(500);
    report(`${name} (${moves} moves)`, r, took);
    if (process.env.RASTER_REPORT) console.log(`  raster: ${JSON.stringify(r.raster)}`);
    if (process.env.PHASES) console.log(`  phases: ${Object.entries(r.phases).filter(([, v]: any) => v.n).map(([k, v]: any) => `${k} n${v.n} p50 ${v.p50} p95 ${v.p95} max ${v.max} total ${v.total}`).join('; ')}`);
    return r;
  };
  const arc = (px: number, py: number, r: number, a0: number, a1: number) => (f: number) => {
    const a = a0 + (a1 - a0) * (0.5 - 0.5 * Math.cos(f * 2 * Math.PI));
    return { x: px + r * Math.cos(a), y: py + r * Math.sin(a) };
  };
  const V = 1650; // the 7-row variant's x offset
  // PIXELS=1: tiles against live drawing, mid-drag and after it, as pairs
  // screenshots/vc-<name>-raster.png and -live.png for raster-pixels.py.
  if (process.env.PIXELS) {
    const pair = async (name: string) => {
      await page.waitForTimeout(400);
      await page.screenshot({ path: `${here}screenshots/vc-${name}-raster.png` });
      await page.evaluate(() => (window as any).__iron.raster(false));
      await page.waitForTimeout(400);
      await page.screenshot({ path: `${here}screenshots/vc-${name}-live.png` });
      await page.evaluate(() => (window as any).__iron.raster(true));
      await page.waitForTimeout(400);
    };
    const a = screen(V + 138.2858, 391.5);
    await page.mouse.move(a.x, a.y);
    await page.waitForTimeout(300);
    await page.mouse.down();
    for (let i = 1; i <= 20; i++) {
      const p = screen(V + 80 + 100 * Math.cos(-0.9 - i * 0.05), 436 + 100 * Math.sin(-0.9 - i * 0.05));
      await page.mouse.move(p.x, p.y);
      await page.waitForTimeout(16);
    }
    await pair('mid-drag');
    await page.mouse.up();
    await pair('after-drag');
    await page.keyboard.press('Meta+z');
    console.log(`pixel pairs: screenshots/vc-*-{raster,live}.png; viewer at ${viewer.x},${viewer.y} ${viewer.width}x${viewer.height} css px`);
  }
  // 7-row variant, pad 41 (column 1, row -1): via at its optimised (138.29, 391.5).
  await drag('variant: rotate and stretch a signal via', { x: V + 138.2858, y: 391.5 }, arc(V + 80, 436, 100, Math.atan2(391.5 - 436, 138.2858 - 80), -2.6), '#2w');
  // 7-row variant, the ground via beside pad 41 at (148, 475.41).
  await drag('variant: move a ground via', { x: V + 148, y: 475.4068 }, f => ({ x: V + 148 + 60 * Math.sin(f * 2 * Math.PI), y: 475.4068 + 40 * Math.sin(f * 4 * Math.PI) }), '#2w');
  // 5-row figure, pad 25 (id 81) at (80, 672): its via straight up at (80, 590.4), dragged by the user to -0.0130 rad.
  await drag('5-row: rotate and stretch a signal via', { x: 80, y: 590.4 }, arc(80, 672, 85, -Math.PI / 2, -0.6), '#E');
  // Pan: scroll the view about.
  await timings(true);
  t = performance.now();
  for (let i = 0; i < 120; i++) { await page.mouse.wheel(4 * Math.sin(i / 10), 3 * Math.cos(i / 10)); await page.waitForTimeout(16); }
  report('pan', await timings(true), performance.now() - t);
}
