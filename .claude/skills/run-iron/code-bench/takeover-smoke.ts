import assert from 'node:assert/strict';
import { PageHost } from './page-host';

const host = await PageHost.launch({ size: '1680x1000@1' });
const context = await host.browser.newContext({ viewport: { width: 1680, height: 1000 } });
const a = await context.newPage();
const run = (body: string) => a.evaluate("(async () => {" + body + "})()");
const b = await a.context().newPage();
const url = new URL(process.env.IRON_URL ?? 'http://localhost:5198/Ironfell/?gfx=webgl2');
url.searchParams.set('new', 'demo');
url.searchParams.set('showcase', '0');
const ready = '!!window.__documentOpened && !!window.__iron?.scope().current';
try {
  await a.goto(url.href);
  await a.waitForFunction(ready);
  const id = await run('return __iron.scope().current.id') as string;
  url.searchParams.delete('new');
  url.searchParams.set('scope', id);
  await b.goto(url.href);
  await b.waitForFunction(ready);
  assert.equal(await b.evaluate('__iron.scope().readOnly'), true);
  await a.bringToFront();
  // Delay OPFS writes so a takeover races a committed edit inside the batch window.
  await run(`
    const original = FileSystemFileHandle.prototype.createWritable;
    FileSystemFileHandle.prototype.createWritable = async function(...args) {
      await new Promise(resolve => setTimeout(resolve, 175));
      return original.apply(this, args);
    };
    __iron.snapping(false);
  `);
  const edit = `const tx = await iron.tx(); tx.createComposition('handoff', '2d'); return await tx.commit();`;
  const write = () => run('return __iron.code.run(' + JSON.stringify(edit) + ')') as Promise<any>;
  assert.ok((await write()).returned.ok);
  const saved = await run('return __iron.save()') as string;
  const panel = await a.locator('[data-panel-id="viewer"]').first().boundingBox();
  assert.ok(panel);
  await a.mouse.move(panel.x + 540, panel.y + 460);
  await a.mouse.down();
  await a.waitForTimeout(120);
  await a.mouse.move(panel.x + 640, panel.y + 400, { steps: 5 });
  await a.waitForFunction('async () => (await __iron.command({ op: "scope_info" })).busy', null, { timeout: 4000 });
  await b.evaluate('__iron.scopes.takeOver()');
  await a.mouse.up();
  assert.equal(await run('return __iron.scope().readOnly'), true);
  assert.equal(await b.evaluate('__iron.scope().readOnly'), false);
  assert.equal(await run('return (await __iron.command({ op: "scope_info" })).frozen'), true);
  assert.equal(await b.evaluate('__iron.save()') === saved, true, 'handoff lost committed edits or included drag preview');
  assert.equal((await write()).returned?.ok, false);
  await a.keyboard.press('Meta+z');
  await a.keyboard.press('Meta+Shift+z');
  await run('await __iron.flush()');
  assert.equal(await run('return __iron.save()') === saved, true, 'old tab still edits');
  await b.reload();
  await b.waitForFunction(ready);
  assert.equal(await b.evaluate('__iron.save()') === saved, true, 'late write after handoff');
  console.log('PASS: two-tab transfer drains delayed edits, cancels drag and refuses stale writes');
} finally {
  await host.browser.close();
}
