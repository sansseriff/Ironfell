/**
 * Frame modes across browser sessions (plans/rendering/worker-frame-hold.md
 * §6g): does the worker canvas stay in early mode whenever early can work,
 * fall back to late only when it cannot, and come back to early once it can
 * again, whatever the browser remembers?
 *
 *   bunx vite --port 5185 --strictPort      # from the repo root, cross-origin isolated
 *   bun run frame-modes.ts                  # every scenario, ~6 min, hands off, both displays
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
 * `workout` runs ordinary use in one session (composition tabs, typing in the
 * agent chat and the Lesson, the 3D view, drags, wheel zoom, panels, a live
 * resize, focus away, playback) and `screens` moves the window to another
 * display (screens.swift finds it; a different refresh rate and pixel ratio
 * if it has them) and back. Each of their steps passes with no fallback, at
 * most 250 ms of interaction in late mode, and at most 15% of early frames
 * out of sync (plans/rendering/worker-frame-hold.md §6i).
 *
 * Settings: URL (default http://localhost:5185/Ironfell/?demo=gallery), INTERACTIONS
 * (per scenario, default 6), INTERACT_MS (default 1500), WORKER_BUSY (default
 * 14), ONLY / SKIP (comma lists of scenario names), STEPS (workout and
 * screens steps to run), PARAMS (URL parameters for every load), TRACE_MAX=1
 * (screens: the hold's counts every 500 ms after maximising there).
 */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { BrowserContext, Page, CDPSession } from 'playwright-core';
import { launchChrome, powerState } from './latency-chrome';

const base = process.env.URL ?? 'http://localhost:5185/Ironfell/?demo=gallery';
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
  if (graph) await openGraph();
}

/**
 * GRAPH=1: the FPS readout's frame timeline open while measuring (developer
 * mode, Show FPS, the chart button), to check that showing it changes
 * nothing it shows.
 */
const graph = !!process.env.GRAPH;
async function openGraph(): Promise<void> {
  await page.evaluate(() => { const s = JSON.parse(localStorage.getItem('iron.settings.v1') ?? '{}'); if (!s.developer) { s.developer = true; localStorage.setItem('iron.settings.v1', JSON.stringify(s)); return true; } return false; })
    .then(async (changed) => { if (changed) { await page.reload(); await page.waitForFunction(() => !!(window as any).__frameHold, undefined, { timeout: 60_000 }); await page.waitForTimeout(1500); } });
  if (!(await page.locator('[data-fps]').count())) {
    await page.locator('button[aria-label="Composition settings"]').first().click();
    await page.locator('[data-show-fps]').first().click();
  }
  if (!(await page.locator('[data-frame-graph]').count())) await page.locator('[data-frame-graph-toggle]').first().click();
  await page.locator('[data-frame-graph]').waitFor({ timeout: 5000 });
  await page.mouse.move(5, 5);
}

async function closeBrowser(): Promise<void> {
  await browser?.close();
  browser = null;
}

/**
 * Move, resize or change the window's state. Chrome opens maximised, and a
 * maximised window ignores new bounds (or clamps them to its display), so a
 * move or resize leaves the maximised state first.
 */
async function windowBounds(bounds: Record<string, unknown>): Promise<void> {
  const { windowId } = await cdp.send('Browser.getWindowForTarget');
  if (!('windowState' in bounds)) {
    const { bounds: now } = await cdp.send('Browser.getWindowBounds', { windowId });
    if (now.windowState !== 'normal') { await cdp.send('Browser.setWindowBounds', { windowId, bounds: { windowState: 'normal' } }); await Bun.sleep(300); }
  }
  await cdp.send('Browser.setWindowBounds', { windowId, bounds: bounds as any });
}
/** Where the page is: its window's left edge, pixel ratio and rAF rate (Hz over 30 frames). */
const where = () => page.evaluate(() => new Promise<{ x: number; dpr: number; hz: number; w: number }>((res) => {
  const ts: number[] = [];
  const f = (t: number) => { ts.push(t); if (ts.length < 31) requestAnimationFrame(f); else res({ x: screenX, dpr: devicePixelRatio, hz: Math.round(30000 / (ts[30] - ts[0])), w: innerWidth }); };
  requestAnimationFrame(f);
}));

/**
 * The 2D view, in CSS px: the dock group holding the composition tabs (the
 * canvas spans the window under the panels), else the largest canvas.
 */
async function viewBox(): Promise<{ x: number; y: number; w: number; h: number }> {
  return page.evaluate(() => {
    const tab = [...document.querySelectorAll('.dv-tab')].find((t) => t.textContent?.trim() === 'Oscillator');
    const group = tab?.closest('.dv-groupview')?.querySelector('.dv-content-container') ?? null;
    if (group) { const r = group.getBoundingClientRect(); if (r.width > 100 && r.height > 100) return { x: r.left, y: r.top, w: r.width, h: r.height }; }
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
    const sync = s.judged ? s.outOfSync / s.judged : 0;
    pass = laterEarly >= 0.85 && missed <= 0.03 && sync <= 0.15;
    why = pass ? '' : laterEarly < 0.85 ? `early ${(laterEarly * 100).toFixed(0)}% < 85% after the first interaction` : missed > 0.03 ? `missed ${(missed * 100).toFixed(1)}% > 3%` : `${(sync * 100).toFixed(0)}% of early frames out of sync`;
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
  console.log(`${verdict.padEnd(4)} ${name.padEnd(16)} [${bar}] early ${(row.early * 100).toFixed(0)}% (${s.judged ? (100 * s.outOfSync / s.judged).toFixed(0) : '–'}% out of sync) · missed ${(missed * 100).toFixed(1)}% · fallbacks ${s.fallbacks} · ${hz} Hz · cooldown ${(s.cooldownLeftMs / 1000).toFixed(0)}/${(s.cooldownMs / 1000).toFixed(0)} s · limit ${s.limitMs} · after p90 ${s.afterMs?.p90}${s.graphMs ? ` · graph ${s.graphMs.p50}/${s.graphMs.p90} ms` : ''}${why ? `\n     ${why}` : ''}`);
  console.log(`     hold: pending ${s.pending}, held ${s.held} (released ${s.released}, timed out ${s.timedOut}), skipped ${s.skipped}, no room ${s.noRoom}; hold p50 ${s.holdMs.p50} p90 ${s.holdMs.p90} ms`);
  if (s.failSinceInput?.length) console.log(`     failed frames, ms since input: ${s.failSinceInput.join(' ')}`);
  const recent = (s.events as string[]).filter((e) => e.includes('late')).slice(-2);
  for (const e of recent) console.log(`     ${e.slice(0, 220)}`);
  return row;
}

/**
 * One step of a workout: reset the counts, do `action` (which may hover or
 * drag itself), then two hover interactions to see where it left the mode.
 * Passes when early mode did not fall back: none of these steps makes early
 * mode unworkable, so a fallback is the controller mistaking a moment's
 * disturbance for a worker that cannot keep up. Also reported: the longest
 * stretch of interaction time in late mode, and the early share.
 */
const onlySteps = process.env.STEPS?.split(',');
async function step(name: string, action: () => Promise<void>, expect: Expect = 'good'): Promise<void> {
  if (onlySteps && !onlySteps.includes(name)) return;
  await page.evaluate(() => (window as any).__frameHold.reset());
  const startLimit = (await stats()).limitMs;
  const t0 = Date.now();
  await action();
  for (let i = 0; i < 2; i++) { await interact(1000); await page.waitForTimeout(300); }
  const s = await stats();
  const early = s.interactionFrames ? s.earlyFrames / s.interactionFrames : 0;
  const missed = s.interactionFrames ? s.interactionMissed / s.interactionFrames : 0;
  // Staying early is right only while it is smooth: at most 15% of early frames without the worker's frame.
  const sync = s.judged ? s.outOfSync / s.judged : 0;
  const pass = expect === 'info' ? null : s.fallbacks === 0 && s.maxLateRunMs <= 250 && sync <= 0.15;
  const why = pass === false ? [s.fallbacks ? `${s.fallbacks} fallback(s)` : '', s.maxLateRunMs > 250 ? `late for ${Math.round(s.maxLateRunMs)} ms of interaction` : '', sync > 0.15 ? `${(sync * 100).toFixed(0)}% of early frames out of sync` : ''].filter(Boolean).join(', ') : '';
  const hz = s.intervalMs ? Math.round(1000 / s.intervalMs) : 0;
  rows.push({ name, expect, pass, why, perInteraction: [], early, missed, fallbacks: s.fallbacks, interactions: s.interactions, hz, cooldownMs: s.cooldownMs, cooldownLeftMs: s.cooldownLeftMs, events: s.events, skips: s.skips, limitMs: s.limitMs, afterP90: s.afterMs?.p90, maxLateRunMs: s.maxLateRunMs, failSinceInput: s.failSinceInput, outOfSync: s.judged ? s.outOfSync / s.judged : null, graphMs: s.graphMs, lateWrites: s.lateWrites, afterP75: null, counts: { pending: s.pending, held: s.held, released: s.released, timedOut: s.timedOut, skipped: s.skipped, noRoom: s.noRoom, backoffs: s.backoffs, missedAfterHold: s.missedAfterHold } } as Row);
  const verdict = pass === null ? 'info' : pass ? 'PASS' : 'FAIL';
  console.log(`${verdict.padEnd(4)} ${name.padEnd(20)} early ${(early * 100).toFixed(0).padStart(3)}% (${s.judged ? (100 * s.outOfSync / s.judged).toFixed(0) : '–'}% out of sync) · longest late ${Math.round(s.maxLateRunMs).toString().padStart(5)} ms · fallbacks ${s.fallbacks} · missed ${(missed * 100).toFixed(1)}% (${s.missedAfterHold} after a hold, ${s.missedBlamed} blamed) · ${hz} Hz · limit ${s.limitMs} ms${s.graphMs ? ` · graph ${s.graphMs.p50}/${s.graphMs.p90} ms` : ''} · ${((Date.now() - t0) / 1000).toFixed(1)} s${why ? ` · ${why}` : ''}`);
  if (s.fallbacks) {
    console.log(`     hold: pending ${s.pending}, held ${s.held} (released ${s.released}, timed out ${s.timedOut}), skipped ${s.skipped}, no room ${s.noRoom}; limit ${startLimit} → ${s.limitMs} ms, page after p50 ${s.afterMs.p50} p90 ${s.afterMs.p90} ms, layout p90 ${s.layoutMs.p90} ms, hold p90 ${s.holdMs.p90} ms; skips ${s.skips.slice(-3).join(' | ')}`);
    if (s.timeouts?.length) console.log(`     timed out: ${s.timeouts.slice(-8).join(' | ')}`);
    for (const e of (s.events as string[]).filter((e) => e.includes('late')).slice(-s.fallbacks)) console.log(`     ${e.slice(0, 240)}`);
  }
}

const tabs = ['Oscillator', 'Refraction', 'Interference', 'Wave packet', 'Fourier', 'Main'];
/** Switch the view to a composition tab; a tab scrolled out of the bar is pressed from script. */
const tab = (name: string) => ({
  click: async () => {
    const el = page.locator(`.dv-tab[aria-label="${name}"]`).first();
    try { await el.click({ timeout: 2000 }); }
    catch { await el.evaluate((t) => { for (const type of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click']) t.dispatchEvent(new (type.startsWith('pointer') ? PointerEvent : MouseEvent)(type, { bubbles: true, button: 0 })); }); }
    await page.waitForFunction((n) => document.querySelector(`.dv-tab[aria-label="${n}"]`)?.getAttribute('aria-selected') === 'true', name, { timeout: 3000 }).catch(() => console.log(`     (tab ${name} did not open)`));
  },
});
/** Hover the view for `ms` while `during` runs (a resize, a screen move). */
async function hoverWhile(during: () => Promise<void>, ms = 1500): Promise<void> {
  const hovering = interact(ms);
  await Bun.sleep(150);
  await during();
  await hovering;
}
/** A press-drag in the view: from (fx, fy) of the view, round a circle of radius r px. */
async function drag(fx: number, fy: number, r: number, ms: number): Promise<void> {
  const b = await viewBox();
  const x = b.x + fx * b.w, y = b.y + fy * b.h;
  await page.mouse.move(x, y); await page.mouse.down();
  const t0 = Date.now();
  while (Date.now() - t0 < ms) {
    const a = (Date.now() - t0) / 300;
    await page.mouse.move(x + r * Math.sin(a), y + r * (1 - Math.cos(a)));
    await Bun.sleep(8);
  }
  await page.mouse.up();
}
/** The displays (screens.swift): global top-left, size, refresh rate. */
function screens(): { x: number; y: number; w: number; h: number; hz: number; scale: number; name: string }[] {
  const r = spawnSync('swift', ['screens.swift'], { encoding: 'utf8' });
  return (r.stdout ?? '').trim().split('\n').filter(Boolean).map((l) => { const [x, y, w, h, hz, scale, name] = l.split('\t'); return { x: +x, y: +y, w: +w, h: +h, hz: +hz, scale: +scale, name }; });
}

async function workout(): Promise<void> {
  await step('hover', async () => {});
  await step('tabs', async () => { for (const t of tabs) { await tab(t).click(); await interact(700); await page.waitForTimeout(150); } });
  await step('tabs-fast', async () => { for (const t of [...tabs, ...tabs]) { await tab(t).click(); await interact(120); } });
  const chat = page.getByRole('textbox', { name: 'Agent instruction' });
  await step('chat-typing', async () => {
    for (let i = 0; i < 3; i++) {
      await chat.click();
      await page.keyboard.type('make the circle twice as large ', { delay: 60 });
      await interact(500);
    }
    await chat.fill('');
  });
  await step('chat-then-view', async () => {
    // Typing straight into hovering and back, no pause.
    for (let i = 0; i < 6; i++) { await chat.click(); await page.keyboard.type('abc def', { delay: 40 }); await interact(250); }
    await chat.fill('');
  });
  await step('lesson-typing', async () => {
    // A plain paragraph: a view block's header would open its composition.
    const para = page.locator('[contenteditable="true"] p', { hasText: 'This lesson is a' }).first();
    for (let i = 0; i < 2; i++) {
      await para.scrollIntoViewIfNeeded(); await para.click(); await page.keyboard.press('End');
      await page.keyboard.type(' typed while testing', { delay: 70 }); await interact(400);
    }
    for (let i = 0; i < 2; i++) await page.keyboard.press('Meta+z');
  });
  await step('3d-view', async () => { await tab('Assembly').click(); await interact(1500); await drag(0.3, 0.3, 80, 1200); await tab('Main').click(); });
  await step('marquee', async () => { for (let i = 0; i < 3; i++) { await drag(0.62, 0.15, 80, 1200); await page.waitForTimeout(200); } await page.keyboard.press('Escape'); });
  await step('drag-shape', async () => {
    // The orange circle in Main, at 1710×1080 (left of the pendulum).
    await tab('Main').click(); await page.waitForTimeout(300);
    for (let i = 0; i < 3; i++) { await drag(0.145, 0.42, 60, 1200); await page.waitForTimeout(200); }
    for (let i = 0; i < 3; i++) await page.keyboard.press('Meta+z');
    await page.keyboard.press('Escape');
  });
  await step('wheel-zoom', async () => {
    const b = await viewBox();
    await page.mouse.move(b.x + b.w / 2, b.y + b.h / 2);
    for (const dir of [1, -1]) for (let i = 0; i < 30; i++) { await page.mouse.wheel(0, dir * 40); await Bun.sleep(16); }
  });
  await step('side-panels', async () => {
    for (const name of ['Layers', 'Entities', 'Library', 'lesson']) {
      const button = page.getByRole('button', { name, exact: true }).first();
      if (await button.count()) { await button.click(); await interact(500); }
    }
  });
  await step('resize-live', async () => {
    await hoverWhile(async () => { for (const [w, h] of [[1500, 1000], [1300, 900], [1100, 800], [1300, 900], [1500, 1000], [1710, 1080]]) { await windowBounds({ width: w, height: h }); await Bun.sleep(120); } }, 2000);
  });
  await step('focus-away', async () => {
    for (let i = 0; i < 3; i++) {
      const other = await page.context().newPage(); await other.goto('about:blank'); await other.bringToFront(); await other.waitForTimeout(300);
      await page.bringToFront(); await other.close(); await interact(400);
    }
  });
  await step('minimize-quick', async () => {
    await windowBounds({ windowState: 'minimized' }); await page.waitForTimeout(600);
    await windowBounds({ windowState: 'normal' }); await page.bringToFront();
  });
  const play = page.getByRole('button', { name: /^Play/ }).first();
  if (await play.count()) {
    await step('playback', async () => { await play.click(); await interact(2500); await page.keyboard.press('Escape'); const pause = page.getByRole('button', { name: /^Pause/ }).first(); if (await pause.count()) await pause.click(); });
  }
}

async function screenMoves(): Promise<void> {
  const all = screens();
  const home = all[0], other = all.find((d) => d !== home);
  if (!other) { console.log('skip screens: one display'); return; }
  console.log(`     displays: ${all.map((d) => `${d.name} ${d.w}×${d.h} at ${d.x},${d.y}, ${d.hz} Hz, ${d.scale}×`).join(' · ')}`);
  const there = { left: other.x + 20, top: other.y + 20, width: Math.min(1710, other.w - 40), height: Math.min(1080, other.h - 40) };
  const back = { left: 0, top: 0, width: 1710, height: 1080 };
  await step(`to ${other.hz} Hz`, async () => { await windowBounds(there); await page.waitForTimeout(500); });
  const at = await where();
  const moved = at.x >= other.x && at.x < other.x + other.w;
  console.log(`${moved ? 'PASS' : 'FAIL'} window on ${other.name.padEnd(9)} page at x ${at.x}, ${at.dpr}×, rAF ${at.hz} Hz`);
  rows.push({ name: 'moved to other display', expect: 'good', pass: moved, why: moved ? '' : 'the window did not move' } as Row);
  await step(`on ${other.hz} Hz`, async () => { await interact(1500); });
  await step(`tabs on ${other.hz} Hz`, async () => { for (const t of tabs) { await tab(t).click(); await interact(400); } });
  await step(`back to ${home.hz} Hz`, async () => { await windowBounds(back); await page.waitForTimeout(500); });
  await step(`moving, hovering`, async () => { await hoverWhile(async () => { await windowBounds(there); await Bun.sleep(700); await windowBounds(back); }, 2000); });
  for (let i = 0; i < 3; i++) await step(`round trip ${i + 1}`, async () => { await windowBounds(there); await interact(500); await windowBounds(back); });
  if (process.env.TRACE_MAX) {
    await windowBounds(there); await windowBounds({ windowState: 'maximized' });
    const t0 = Date.now();
    const tracing = (async () => { let p: Stats | null = null; while (Date.now() - t0 < 8000) { const s = await stats(); console.log(`     ${Date.now() - t0} ms: est ${s.tickEstimateMs} · ${Math.round(1000 / s.intervalMs)} Hz · limit ${s.limitMs} · mode ${s.mode} · held +${s.held - (p?.held ?? 0)} released +${s.released - (p?.released ?? 0)} timed out +${s.timedOut - (p?.timedOut ?? 0)} · grace misses ${s.graceMisses} · ${s.events.at(-1)?.slice(0, 60)}`); p = s; await Bun.sleep(500); } })();
    await Bun.sleep(300); await interact(7500); await tracing;
    await windowBounds({ windowState: 'normal' }); await windowBounds(back);
  }
  await step(`maximised on ${other.hz} Hz`, async () => { await windowBounds(there); await windowBounds({ windowState: 'maximized' }); await page.waitForTimeout(500); });
  await step(`restored, back`, async () => { await windowBounds({ windowState: 'normal' }); await windowBounds(back); await page.waitForTimeout(500); });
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
    console.log(`     window now ${(await where()).w} CSS px wide`);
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
  { name: 'workout', run: async () => { await open(); await workout(); } },
  { name: 'screens', run: async () => { await open(); await screenMoves(); } },
  { name: 'incognito', run: async () => {
    await closeBrowser(); rmSync(profile, { recursive: true, force: true });
    profile = mkdtempSync(join(tmpdir(), 'iron-frame-modes-'));
    await open(); await measure('incognito', 'good');
  } },
];

console.log(`frame modes · ${base} · ${interactions}×${interactMs} ms per scenario${graph ? ' · timeline open' : ''} · ${powerState()}`);
const started = Date.now();
try {
  for (const s of scenarios) {
    if ((only && !only.includes(s.name)) || skip.includes(s.name)) continue;
    try { await s.run(); } catch (e) { console.log(`FAIL ${s.name}: ${(e as Error).message.split('\n').slice(0, 6).join(' / ')}`); await page?.screenshot({ path: `${out}/fail-${s.name}.png` }).catch(() => {}); rows.push({ name: s.name, expect: 'good', pass: false, why: (e as Error).message } as Row); }
  }
} finally {
  await closeBrowser();
  rmSync(profile, { recursive: true, force: true });
}
const failed = rows.filter((r) => r.pass === false);
const file = `${out}/${new Date().toISOString().replace(/[:.]/g, '-')}.json`;
writeFileSync(file, JSON.stringify({ base, interactions, interactMs, busy, graph, power: powerState(), rows }, null, 2));
console.log(`${rows.filter((r) => r.pass).length} passed, ${failed.length} failed, ${rows.filter((r) => r.pass === null).length} info · ${((Date.now() - started) / 1000).toFixed(0)} s · ${file}`);
process.exit(failed.length ? 1 : 0);
