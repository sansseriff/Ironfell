// Documents of an account: found on a second device, shared with an
// organisation, viewed without editing, and refused to everyone else.
// Needs a server with accounts behind the page (IRON_ROOM_URL, vite.config.ts),
// and IRON_SERVER, its binary with DATABASE_URL set, to make the first admin.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { PageHost } from './page-host';

const base = process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/';
const app = (query: string) => new URL('?' + query, base).href;
const library = new URL('', base).href;
const run = Date.now().toString(36);
const [ana, bob] = [`ana${run}`, `bob${run}`];
const password = 'correct horse battery';
const [first, second, guest] = await Promise.all([PageHost.launch(), PageHost.launch(), PageHost.launch()]);

const send = (host: PageHost, method: string, path: string, body?: unknown) =>
  host.page.evaluate(async ([method, path, body]) => {
    const r = await fetch(path!, { method: method!, headers: { 'Content-Type': 'application/json' }, body: body ?? undefined });
    const text = await r.text();
    return { status: r.status, body: text ? (() => { try { return JSON.parse(text); } catch { return text; } })() : null };
  }, [method, path, body === undefined ? null : JSON.stringify(body)] as const) as Promise<{ status: number; body: any }>;
const opened = (host: PageHost) => host.page.waitForFunction('!!window.__documentOpened && !!window.__iron?.code && !!window.__iron.scope().current', null, { timeout: 15_000 });
const live = (host: PageHost) => host.page.waitForFunction(`window.__iron.scope().room === 'live'`, null, { timeout: 10_000 });
const param = (host: PageHost, name: string, value: number) => host.eval(`return await __iron.code.run(${JSON.stringify(
  `const tx = await iron.tx(), page = (await iron.index()).compositions.find(c => c.dims === '2d'); tx.createParam(page.id, '${name}', ${value}); return await tx.commit('${name}');`)})`) as Promise<any>;
const has = (host: PageHost, name: string) => host.page.waitForFunction(async name => (await (window as any).__iron.save()).includes(`"${name}"`), name, { timeout: 8000 });

try {
  // One document, shared from the menu under its name.
  await first.page.goto(library);
  await first.page.locator('[data-action="sign-in"]').waitFor({ timeout: 10_000 });
  assert.equal((await send(first, 'POST', '/auth/signup', { username: ana, password })).status, 200);
  await first.page.goto(app('new=empty'));
  await opened(first);
  await param(first, 'made on the first', 1);
  await first.eval('return await __iron.scopes.rename("Shared plan")');
  await first.page.locator('[data-share-menu]').click();
  await first.page.locator('[data-action="publish"]').click();
  await live(first);
  await first.page.locator('[data-scope-sharing]', { hasText: 'Only you can open' }).waitFor({ timeout: 5000 });
  const id = await first.eval('return __iron.scope().current.id') as string;
  await first.page.keyboard.press('Escape');

  // A second device knows it by signing in.
  await second.page.goto(library);
  assert.equal((await send(second, 'POST', '/auth/login', { username: ana, password })).status, 200);
  await second.page.goto(library);
  await second.page.locator(`[data-account="${ana}"]`).waitFor({ timeout: 10_000 });
  const row = second.page.locator(`[data-shared-scope="${id}"]`);
  assert.match(await row.innerText(), /Shared plan/);
  if (process.env.OUT) await second.page.screenshot({ path: process.env.OUT + '/library.png' });
  await row.locator('button').click();
  await opened(second);
  await live(second);
  assert.equal(await second.eval('return __iron.scope().current.name'), 'Shared plan');
  await has(second, 'made on the first');
  assert.ok((await param(second, 'made on the second', 2)).returned?.ok);
  await has(first, 'made on the second');
  // Each sees the other by name, and follows by clicking.
  const avatar = second.page.locator('[data-presence-peer]');
  await avatar.waitFor({ timeout: 8000 });
  await second.page.waitForFunction(name => document.querySelector('[data-presence-peer]')?.getAttribute('aria-label') === 'Follow ' + name, ana, { timeout: 5000 });
  await avatar.click();
  await second.page.locator('[data-presence-peer][aria-pressed=true]').waitFor({ timeout: 3000 });
  if (process.env.OUT) await second.page.screenshot({ path: process.env.OUT + '/together.png' });
  await second.page.keyboard.press('Escape');
  await second.eval('return await __iron.scopes.rename("Better plan")');
  assert.equal((await send(first, 'GET', '/api/scopes')).body.find((s: any) => s.id === id).name, 'Better plan');
  console.log('ok one account, two devices');

  // Not to someone else, signed in or not.
  await guest.page.goto(app('scope=' + id));
  await guest.page.waitForURL(url => url.pathname === '/login/' && url.searchParams.get('next')!.includes(id), { timeout: 15_000 });
  await guest.page.goto(library);
  assert.equal((await send(guest, 'POST', '/auth/signup', { username: bob, password })).status, 200);
  await guest.page.goto(app('scope=' + id));
  await guest.page.locator('[data-scopes-page]').waitFor({ timeout: 15_000 });
  assert.equal(await guest.page.locator(`[data-shared-scope="${id}"]`).count(), 0);
  console.log('ok refused to others');

  if (process.env.IRON_SERVER) {
    execFileSync(process.env.IRON_SERVER, ['admin', 'grant', ana], { stdio: 'pipe' });
    const made = await send(first, 'POST', '/api/admin/orgs', { name: 'Lab ' + run, owner: ana });
    assert.equal(made.status, 201, JSON.stringify(made));
    const org = made.body.id as string;
    await first.page.goto(app('new=empty'));
    await opened(first);
    await first.page.locator('[data-share-menu]').click();
    await first.page.locator('.share-org').click();
    await first.page.getByRole('option', { name: 'Lab ' + run }).click();
    if (process.env.OUT) await first.page.screenshot({ path: process.env.OUT + '/share.png' });
    await first.page.locator('[data-action="publish"]').click();
    await live(first);
    await first.page.keyboard.press('Escape');
    const lab = await first.eval('return __iron.scope().current.id') as string;

    const invite = await send(first, 'POST', `/api/orgs/${org}/invites`, { role: 'viewer', max_uses: 1 });
    assert.equal((await send(guest, 'POST', '/api/invites/accept', { token: invite.body.token })).status, 200);
    await guest.page.goto(app('scope=' + lab));
    await opened(guest);
    await live(guest);
    assert.equal(await guest.eval('return __iron.scope().readOnly'), true, 'a viewer cannot edit');
    const refused = await param(guest, 'by a viewer', 1);
    assert.ok(!refused.returned?.ok, JSON.stringify(refused));
    await param(first, 'seen by the viewer', 3);
    await has(guest, 'seen by the viewer');
    assert.equal(await guest.eval('return __iron.scope().room'), 'live');
    console.log('ok a viewer follows and cannot edit');

    // A new role ends the connection. Opening it again uses it.
    const member = (await send(first, 'GET', `/api/orgs/${org}/members`)).body.find((m: any) => m.username === bob);
    assert.equal((await send(first, 'PATCH', `/api/orgs/${org}/members/${member.user_id ?? member.id}`, { role: 'editor' })).status, 204);
    await guest.page.waitForFunction(`window.__iron.scope().room !== 'live'`, null, { timeout: 8000 });
    await guest.page.goto(app('scope=' + lab));
    await opened(guest);
    await live(guest);
    assert.ok((await param(guest, 'by an editor', 4)).returned?.ok);
    await has(first, 'by an editor');
    assert.ok((await send(first, 'DELETE', `/api/orgs/${org}/members/${member.user_id ?? member.id}`)).status < 300);
    await guest.page.waitForFunction(`window.__iron.scope().room === 'stopped'`, null, { timeout: 8000 });
    console.log('ok a role changes, and a member leaves');
  }
  // A session ended elsewhere stops the document and says why. Signing in brings
  // it back, with the edit made while offline.
  await second.page.goto(app('scope=' + id));
  await opened(second);
  await live(second);
  await second.page.context().setOffline(true);
  // The push that carries the edit finds the connection gone.
  await second.page.evaluate(() => {
    const send = WebSocket.prototype.send;
    WebSocket.prototype.send = function (data) {
      WebSocket.prototype.send = send;
      this.close();
      send.call(this, data);
    };
  });
  assert.ok((await param(second, 'made while offline', 5)).returned?.ok);
  await second.page.waitForFunction(`window.__iron.scope().room === 'offline'`, null, { timeout: 8000 });
  for (const s of (await send(first, 'GET', '/api/me/sessions')).body.filter((s: any) => !s.current))
    assert.equal((await send(first, 'DELETE', `/api/me/sessions/${s.id}`)).status, 204);
  await second.page.context().setOffline(false);
  await second.page.waitForFunction(`/signed out/.test(window.__iron.scope().notice)`, null, { timeout: 20_000 });
  await second.page.locator('[data-scope-status]', { hasText: 'Signed out' }).click();
  await second.page.locator('[data-action="status"]').waitFor();
  if (process.env.OUT) await second.page.screenshot({ path: process.env.OUT + '/signed-out.png' });
  await second.page.locator('[data-action="status"]').click();
  await second.page.waitForURL(url => url.pathname === '/login/' && url.searchParams.get('next')!.includes(id));
  await second.page.goto(library);
  assert.equal((await send(second, 'POST', '/auth/login', { username: ana, password })).status, 200);
  await second.page.goto(app('scope=' + id));
  await opened(second);
  await live(second);
  assert.match(JSON.stringify((await send(second, 'GET', `/api/scopes/${id}/snapshot`)).body), /made while offline/);

  // Signing out from an open document, then from the library.
  await second.page.locator('[data-scope-menu]').click();
  await second.page.locator('[data-action="export"]').waitFor();
  if (process.env.OUT) await second.page.screenshot({ path: process.env.OUT + '/document-menu.png' });
  await second.page.keyboard.press('Escape');
  await second.page.locator(`[data-account="${ana}"]`).click();
  await second.page.locator('[data-action="sign-out"]').waitFor();
  if (process.env.OUT) await second.page.screenshot({ path: process.env.OUT + '/menu.png' });
  await second.page.locator('[data-action="sign-out"]').click();
  await second.page.locator('[data-scopes-page] [data-action="sign-in"]').waitFor({ timeout: 10_000 });
  assert.equal((await send(second, 'GET', '/api/me')).status, 401);
  await first.page.goto(library);
  await first.page.locator(`[data-account="${ana}"]`).click();
  if (process.env.OUT) await first.page.screenshot({ path: process.env.OUT + '/library-menu.png' });
  await first.page.locator('[data-action="sign-out"]').click();
  await first.page.locator('[data-action="sign-in"]').waitFor({ timeout: 10_000 });
  assert.equal((await send(first, 'GET', '/api/me')).status, 401);
  console.log('ok signing out');

  const panics = [first, second, guest].flatMap(h => h.errors).filter(e => /panicked|TypeError|validation/i.test(e));
  assert.deepEqual(panics, []);
  console.log('PASS accounts');
} finally {
  await Promise.all([first, second, guest].map(h => h.close()));
}
