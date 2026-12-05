/**
 * Frame modes across browser sessions (plans/rendering/worker-frame-hold.md
 * §6g): does the worker canvas stay in early mode whenever early can work,
 * fall back to late only when it cannot, and come back to early once it can
 * again, whatever the browser remembers?
 *
 *   bunx vite --port 5185 --strictPort      # from the repo root, cross-origin isolated
 *   bun run frame-modes.ts                  # every scenario, ~3–4 min, hands off
 *   ONLY=fresh,busy,recover bun run frame-modes.ts
 *
 * One headed Chrome profile is kept across scenarios (reload, close and
 * reopen, resize, minimise, another tab, typing in a text field, a slow
 * worker and the recovery after it), so `localStorage` carries over the way
 * it does in a person's browser; `fresh` and `incognito` start a new profile.
 * Each scenario hovers the pointer over the 2D view in short interactions
 * (pointer moves every 8 ms for INTERACT_MS, then 400 ms still) and reads
 * `__frameHold.stats()` after each: the share of interaction frames in early
 * mode, fallbacks and their reasons, frames the page missed.
 *
 * Expectations: `good` scenarios (early can work) have early in ≥ 85% of the
 * interaction frames from the second interaction on and miss ≤ 3% of frames;
 * `late` (a worker tick of WORKER_BUSY ms, early cannot work) falls back and
 * stays smooth; `info` is reported, not judged. Exit code 1 if any fails.
 * Results: .agents/frame-modes/<time>.json.
 *
 * Settings: URL (default http://localhost:5185/Ironfell/?demo), INTERACTIONS
 * (per scenario, default 6), INTERACT_MS (default 1500), WORKER_BUSY (default
 * 14), SECOND_SCREEN=x,y (global top-left points of another display: adds a
 * `screen` scenario, which also changes the refresh rate when that display's
 * differs), ONLY / SKIP (comma lists of scenario names).
 */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { BrowserContext, Page, CDPSession } from 'playwright-core';
import { launchChrome, powerState } from './latency-chrome';

const base = process.env.URL ?? 'http://localhost:5185/Ironfell/?demo';
const interactions = Number(process.env.INTERACTIONS ?? 6);
const interactMs = Number(process.env.INTERACT_MS ?? 1500);
const busy = Number(process.env.WORKER_BUSY ?? 14);
const only = process.env.ONLY?.split(',');
const skip = process.env.SKIP?.split(',') ?? [];
const out = '../../../.agents/frame-modes';
mkdirSync(out, { recursive: true });

type Stats = Record<string, any>;
type Expect = 'good' | 'late' | 'info';
type Row = {
  name: string; expect: Expect; pass: boolean | null; why: string;
  perInteraction: number[]; early: number; missed: number; fallbacks: number; interactions: number;
  hz: number; cooldownMs: number; cooldownLeftMs: number; events: string[]; skips: string[]; limitMs: number; afterP90: number;
};
const rows: Row[] = [];

let profile = mkdtempSync(join(tmpdir(), 'iron-frame-modes-'));
let browser: { context: BrowserContext; close: () => Promise<void> } | null = null;
let page: Page;
let cdp: CDPSession;

async function open(params = ''): Promise<void> {
  if (!browser) {
    browser = await launchChrome(profile);
    page = browser.context.pages()[0] ?? await browser.context.newPage();
    page.on('pageerror', (e) => console.log(`  page error: ${e.message}`));
  }
  const u = new URL(base);
  for (const [k, v] of new URLSearchParams(process.env.PARAMS ?? '')) u.searchParams.set(k, v);
  for (const [k, v] of new URLSearchParams(params)) u.searchParams.set(k, v);
  await page.goto(u.toString());
  await ready();
}

async function ready(): Promise<void> {
  await page.waitForFunction(() => !!(window as any).__frameHold, undefined, { timeout: 60_000 });
  await page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, undefined, { timeout: 60_000 }).catch(() => {});
  await page.bringToFront();
  cdp = await page.context().newCDPSession(page);
  await page.waitForTimeout(1500);
}

async function closeBrowser(): Promise<void> {
  await browser?.close();
  browser = null;
}

async function windowBounds(bounds: Record<string, unknown>): Promise<void> {
  const { windowId } = await cdp.send('Browser.getWindowForTarget');
  await cdp.send('Browser.setWindowBounds', { windowId, bounds: bounds as any });
}

/** The 2D view: the largest canvas on the page, in CSS px. */
async function viewBox(): Promise<{ x: number; y: number; w: number; h: number }> {
  return page.evaluate(() => {
    let best = { x: 0, y: 0, w: 0, h: 0 };
    for (const c of document.querySelectorAll('canvas')) {
      const r = c.getBoundingClientRect();
      if (r.width * r.height > best.w * best.h) best = { x: r.left, y: r.top, w: r.width, h: r.height };
    }
    return best;
  });
}

const stats = (): Promise<Stats> => page.evaluate(() => (window as any).__frameHold.stats());

/** One interaction: the pointer circles over the middle of the view, a move every 8 ms. */
async function interact(ms = interactMs): Promise<void> {
  const b = await viewBox();
  const cx = b.x + b.w / 2, cy = b.y + b.h / 2, r = Math.min(b.w, b.h) / 5;
  const t0 = Date.now();
  while (Date.now() - t0 < ms) {
    const a = (Date.now() - t0) / 400;
    await page.mouse.move(cx + r * Math.cos(a), cy + r * Math.sin(a));
    await Bun.sleep(8);
  }
}

/** INTERACTIONS interactions; each one's share of frames in early mode. */
async function measure(name: string, expect: Expect): Promise<Row> {
  await page.evaluate(() => (window as any).__frameHold.reset());
  const shares: number[] = [];
  let prev = await stats();
  for (let i = 0; i < interactions; i++) {
    await interact();
    await page.waitForTimeout(400);
    const s = await stats();
    const frames = s.interactionFrames - prev.interactionFrames;
    shares.push(frames ? (s.earlyFrames - prev.earlyFrames) / frames : NaN);
    prev = s;
  }
  const s = prev;
  const later = shares.slice(1).filter((x) => !Number.isNaN(x));
  const laterEarly = later.length ? later.reduce((a, b) => a + b, 0) / later.length : 0;
  const missed = s.interactionFrames ? s.interactionMissed / s.interactionFrames : 0;
  let pass: boolean | null = null, why = '';
  if (expect === 'good') {
    pass = laterEarly >= 0.85 && missed <= 0.03;
    why = pass ? '' : laterEarly < 0.85 ? `early ${(laterEarly * 100).toFixed(0)}% < 85% after the first interaction` : `missed ${(missed * 100).toFixed(1)}% > 3%`;
  } else if (expect === 'late') {
    const early = s.interactionFrames ? s.earlyFrames / s.interactionFrames : 0;
    pass = early <= 0.35 && missed <= 0.05;
    why = pass ? '' : early > 0.35 ? `early ${(early * 100).toFixed(0)}% with a worker that cannot make it` : `missed ${(missed * 100).toFixed(1)}% > 5%`;
  }
  const hz = s.intervalMs ? Math.round(1000 / s.intervalMs) : 0;
  const row: Row = {
    name, expect, pass, why, perInteraction: shares, early: s.interactionFrames ? s.earlyFrames / s.interactionFrames : 0,
    missed, fallbacks: s.fallbacks, interactions: s.interactions, hz, cooldownMs: s.cooldownMs, cooldownLeftMs: s.cooldownLeftMs,
    events: s.events, skips: s.skips, limitMs: s.limitMs, afterP90: s.afterMs?.p90,
  };
  rows.push(row);
  const bar = shares.map((x) => Number.isNaN(x) ? '?' : x >= 0.8 ? 'E' : x <= 0.2 ? 'L' : 'e').join('');
  const verdict = pass === null ? 'info' : pass ? 'PASS' : 'FAIL';
  console.log(`${verdict.padEnd(4)} ${name.padEnd(16)} [${bar}] early ${(row.early * 100).toFixed(0)}% · missed ${(missed * 100).toFixed(1)}% · fallbacks ${s.fallbacks} · ${hz} Hz · cooldown ${(s.cooldownLeftMs / 1000).toFixed(0)}/${(s.cooldownMs / 1000).toFixed(0)} s · limit ${s.limitMs} · after p90 ${s.afterMs?.p90}${why ? `\n     ${why}` : ''}`);
  console.log(`     hold: pending ${s.pending}, held ${s.held} (released ${s.released}, timed out ${s.timedOut}), skipped ${s.skipped}, no room ${s.noRoom}; hold p50 ${s.holdMs.p50} p90 ${s.holdMs.p90} ms`);
  if (s.failSinceInput?.length) console.log(`     failed frames, ms since input: ${s.failSinceInput.join(' ')}`);
  const recent = (s.events as string[]).filter((e) => e.includes('late')).slice(-2);
  for (const e of recent) console.log(`     ${e.slice(0, 220)}`);
  return row;
}

type Scenario = { name: string; run: () => Promise<void> };
const scenarios: Scenario[] = [
  { name: 'fresh', run: async () => { await open(); await measure('fresh', 'good'); } },
  { name: 'reload', run: async () => { await open(); await measure('reload', 'good'); } },
  { name: 'busy', run: async () => { await open(`workerTickBusy=${busy}`); await measure('busy', 'late'); } },
  // The case a person meets: the machine was busy last time, not now.
  { name: 'recover', run: async () => { await open(); await measure('recover', 'good'); } },
  { name: 'busy-reopen', run: async () => { await open(`workerTickBusy=${busy}`); await measure('busy-again', 'late'); await closeBrowser(); await open(); await measure('reopen-after-busy', 'good'); } },
  { name: 'reopen', run: async () => { await closeBrowser(); await open(); await measure('reopen', 'good'); } },
  { name: 'tab', run: async () => {
    await open();
    const other = await page.context().newPage();
    await other.goto('about:blank'); await other.bringToFront(); await other.waitForTimeout(3000);
    await page.bringToFront(); await other.close(); await page.waitForTimeout(500);
    await measure('other-tab', 'good');
  } },
  { name: 'minimize', run: async () => {
    await open();
    await windowBounds({ windowState: 'minimized' }); await page.waitForTimeout(3000);
    await windowBounds({ windowState: 'normal' }); await page.bringToFront(); await page.waitForTimeout(1000);
    await measure('minimize', 'good');
  } },
  { name: 'resize', run: async () => {
    await open();
    await windowBounds({ width: 1200, height: 800 }); await page.waitForTimeout(1500);
    await measure('resize-small', 'good');
    await windowBounds({ width: 1710, height: 1080 }); await page.waitForTimeout(1500);
    await measure('resize-back', 'good');
  } },
  { name: 'typing', run: async () => {
    await open();
    const field = page.locator('textarea:visible, [contenteditable="true"]:visible, input[type="text"]:visible, input:not([type]):visible').first();
    if (!(await field.count())) { console.log('skip typing: no visible text field'); return; }
    await field.click();
    await page.waitForTimeout(300);
    await page.evaluate(() => (window as any).__frameHold.reset());
    await page.keyboard.type('the quick brown fox jumps over the lazy dog', { delay: 120 });
    const s = await stats();
    // Keys typed into a text field are not input to the canvas: no interactions, no fallbacks.
    const ok = s.interactions === 0 && s.fallbacks === 0;
    console.log(`${ok ? 'PASS' : 'FAIL'} typing           ${s.interactions} interactions, ${s.fallbacks} fallbacks from typing in a text field`);
    rows.push({ name: 'typing', expect: 'good', pass: ok, why: ok ? '' : 'typing started interactions' } as Row);
    await page.keyboard.press(process.platform === 'darwin' ? 'Meta+A' : 'Control+A'); await page.keyboard.press('Backspace');
    await page.mouse.move(5, 5);
    await measure('after-typing', 'good');
  } },
  { name: 'layout', run: async () => { await open('pageLayout=2-4'); await measure('heavy-layout', 'info'); } },
  ...(process.env.SECOND_SCREEN ? [{ name: 'screen', run: async () => {
    await open();
    const [x, y] = process.env.SECOND_SCREEN!.split(',').map(Number);
    await windowBounds({ left: x, top: y }); await page.waitForTimeout(2000);
    await measure('other-screen', 'good');
    await windowBounds({ left: 0, top: 0 }); await page.waitForTimeout(2000);
    await measure('screen-back', 'good');
  } }] : []),
  { name: 'incognito', run: async () => {
    await closeBrowser(); rmSync(profile, { recursive: true, force: true });
    profile = mkdtempSync(join(tmpdir(), 'iron-frame-modes-'));
    await open(); await measure('incognito', 'good');
  } },
];

console.log(`frame modes · ${base} · ${interactions}×${interactMs} ms per scenario · ${powerState()}`);
const started = Date.now();
try {
  for (const s of scenarios) {
    if ((only && !only.includes(s.name)) || skip.includes(s.name)) continue;
    try { await s.run(); } catch (e) { console.log(`FAIL ${s.name}: ${(e as Error).message.split('\n')[0]}`); rows.push({ name: s.name, expect: 'good', pass: false, why: (e as Error).message } as Row); }
  }
} finally {
  await closeBrowser();
  rmSync(profile, { recursive: true, force: true });
}
const failed = rows.filter((r) => r.pass === false);
const file = `${out}/${new Date().toISOString().replace(/[:.]/g, '-')}.json`;
writeFileSync(file, JSON.stringify({ base, interactions, interactMs, busy, power: powerState(), rows }, null, 2));
console.log(`${rows.filter((r) => r.pass).length} passed, ${failed.length} failed, ${rows.filter((r) => r.pass === null).length} info · ${((Date.now() - started) / 1000).toFixed(0)} s · ${file}`);
process.exit(failed.length ? 1 : 0);
