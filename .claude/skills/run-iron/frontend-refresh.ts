// URL=... DPR=1|2 bun .claude/skills/run-iron/frontend-refresh.ts
import { chromium } from 'playwright-core';
import { mkdirSync } from 'node:fs';
import { resolve } from 'node:path';
const dpr = Number(process.env.DPR ?? 1);
const out = resolve(import.meta.dir, '../../../.agents/frontend-refresh', `dpr${dpr}`);
mkdirSync(out, { recursive: true });
const browser = await chromium.launch({ executablePath: process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', headless: true, args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', '--no-sandbox'] });
const page = await browser.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: dpr, colorScheme: 'light' });
const errors: string[] = [];
page.on('pageerror', e => errors.push(String(e)));
page.on('console', m => { if (m.text().includes('panicked at')) errors.push(m.text()); });
const assert = (ok: unknown, why: string) => { if (!ok) throw new Error(why); };
try {
  await page.goto(process.env.URL ?? 'http://localhost:5188/Ironfell/?gfx=webgl2&demo&showcase=0');
  await page.waitForFunction(async () => !!(window as any).__iron && (await (window as any).__iron.view({ fidelity: 'full' })).includes('name="square"'), { timeout: 180000 });
  await page.locator('.loading').waitFor({ state: 'detached' });
  await page.locator('[data-view-strip]').first().waitFor();
  await page.waitForTimeout(1000);
  const hidden = () => page.evaluate(() => ['layers', 'selection', 'timeline'].map(id => (window as any).__dock.getPanel(id).group.header.hidden));
  assert((await hidden()).every(Boolean), 'default side/timeline headers must be hidden');
  const settings = page.getByRole('button', { name: 'Settings', exact: true });
  assert(await settings.count() === 1, 'one app settings button');
  const box = (await settings.boundingBox())!;
  assert(box.x < 40 && box.y > 950, 'settings at foot of left strip');
  const rail = await page.locator('[data-view-strip]').first().evaluate(el => getComputedStyle(el).backgroundColor);
  assert(rail === 'rgb(255, 255, 255)', `light rail: ${rail}`);
  assert(await page.locator('[data-timeline-column]').evaluate(el => getComputedStyle(el).backgroundColor) === 'rgb(250, 250, 250)', 'light timeline column');
  await page.screenshot({ path: resolve(out, 'light.png') });
  // Hovering the gear shows the theme choices (2026-11-16, `2307fdc9`);
  // clicking it opens the settings dialog.
  const theme = async (name: string) => {
    await settings.hover();
    const choice = page.locator('.appearance-menu').getByRole('button', { name, exact: true });
    await choice.waitFor();
    await choice.click();
    // It closes when the pointer leaves it (a move in steps, so the leave
    // is seen) or on Escape.
    await page.mouse.move(800, 400, { steps: 8 });
    await page.locator('.appearance-menu').waitFor({ state: 'detached', timeout: 1500 }).catch(() => page.keyboard.press('Escape'));
    await page.locator('.appearance-menu').waitFor({ state: 'detached' });
  };
  await theme('Dark');
  await page.waitForTimeout(300);
  assert(await page.locator('html').getAttribute('data-theme') === 'dark', 'global theme choice');
  await page.screenshot({ path: resolve(out, 'dark.png') });
  await theme('Light');
  assert(await page.locator('html').getAttribute('data-theme') !== 'dark', 'back to light');
  await page.getByTitle('Select square', { exact: true }).click();
  await settings.click();
  const dialog = page.getByRole('dialog', { name: 'Settings', exact: true });
  await dialog.waitFor();
  const documentBefore = await page.evaluate(() => (window as any).__iron.save());
  const autokeyBefore = await page.evaluate(async () => (await (window as any).__iron.command({ op: 'clock_read' })).autokey);
  const dockBefore = await page.evaluate(() => JSON.stringify((window as any).__dock.toJSON()));
  await page.getByRole('button', { name: 'Theme', exact: true }).click();
  await page.getByRole('option', { name: 'Dark', exact: true }).click();
  await page.screenshot({ path: resolve(out, 'settings-dark.png') });
  await page.getByRole('button', { name: 'Theme', exact: true }).click();
  await page.getByRole('option', { name: 'Light', exact: true }).click();
  await page.screenshot({ path: resolve(out, 'settings-light.png') });
  await page.getByRole('tab', { name: 'Performance', exact: true }).click();
  await page.getByRole('button', { name: '2D renderer', exact: true }).waitFor();
  await page.getByLabel('Run in a worker', { exact: true }).waitFor();
  await page.screenshot({ path: resolve(out, 'settings-performance.png') });
  await page.getByRole('tab', { name: 'Workspace', exact: true }).click();
  await page.getByRole('button', { name: 'Reset layout', exact: true }).waitFor();
  await page.screenshot({ path: resolve(out, 'settings-workspace.png') });
  await page.getByRole('tab', { name: 'Developer', exact: true }).click();
  await page.getByLabel('Developer mode', { exact: true }).click();
  assert(await page.getByLabel('Developer mode', { exact: true }).getAttribute('data-state') === 'checked', 'developer toggle works');
  await page.getByLabel('Developer mode', { exact: true }).click();
  await page.screenshot({ path: resolve(out, 'settings-developer.png') });
  // The document's problems and the engine's log (handoff-render.md §11):
  // the demo has neither.
  await page.getByRole('tab', { name: 'Problems', exact: true }).click();
  await page.getByText('No problems', { exact: true }).waitFor();
  await page.screenshot({ path: resolve(out, 'settings-problems.png') });
  await page.getByRole('tab', { name: 'Log', exact: true }).click();
  await page.getByRole('heading', { name: 'Log', exact: true }).waitFor();
  await page.screenshot({ path: resolve(out, 'settings-log.png') });
  await page.keyboard.press('Shift+K');
  await page.keyboard.press('Backspace');
  assert(await page.evaluate(() => (window as any).__iron.save()) === documentBefore, 'modal keys must not edit the document');
  assert(await page.evaluate(async () => (await (window as any).__iron.command({ op: 'clock_read' })).autokey) === autokeyBefore, 'modal keys must not toggle auto-keyframe');
  // Vertical tabs support keyboard navigation; focus stays inside the modal.
  await page.getByRole('tab', { name: 'Appearance', exact: true }).focus();
  await page.keyboard.press('ArrowDown');
  await page.getByRole('tab', { name: 'Performance', exact: true }).waitFor();
  assert(await page.getByRole('tab', { name: 'Performance', exact: true }).getAttribute('aria-selected') === 'true', 'keyboard section navigation');
  await page.keyboard.press('Escape');
  await dialog.waitFor({ state: 'detached' });
  assert(await settings.evaluate(el => el === document.activeElement), 'Escape returns focus to settings');
  assert(await page.evaluate(() => JSON.stringify((window as any).__dock.toJSON())) === dockBefore, 'settings must not change the dock');
  await settings.click();
  await dialog.waitFor();
  assert(await dialog.count() === 1, 'one settings modal');
  await page.getByRole('tab', { name: 'Appearance', exact: true }).click();
  await page.setViewportSize({ width: 540, height: 640 });
  await page.screenshot({ path: resolve(out, 'settings-narrow.png') });
  assert(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth), 'narrow dialog must not overflow');
  await page.getByRole('button', { name: 'Close settings', exact: true }).click();
  await page.setViewportSize({ width: 1680, height: 1000 });
  await page.getByRole('button', { name: 'Model (the agent)', exact: true }).first().click();
  assert(await settings.isVisible(), 'settings remains available after switching left view');
  // Restore the timeline header with its existing accessible grab menu.
  await page.getByRole('button', { name: 'Timeline: views, show the tab bar, or drag to move', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Show tab bar', exact: true }).click();
  assert(!(await hidden())[2], 'grab menu restores timeline header');
  assert(errors.length === 0, errors.join('\n'));
  console.log(`PASS frontend refresh DPR ${dpr}: global settings, theme, sectioned modal, problems and log, keyboard dismissal, default headers and grab recovery; no page errors`);
} catch (e) { await page.screenshot({ path: resolve(out, 'failure.png') }); console.log(errors); throw e; } finally { await browser.close(); }
