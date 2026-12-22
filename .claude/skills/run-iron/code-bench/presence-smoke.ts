import assert from 'node:assert/strict';
import { decodePng } from './png';
import { PageHost } from './page-host';

const url = process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0';
const [leader, follower] = await Promise.all(['1440x980@1', '1280x890@2'].map(size => PageHost.launch({ size })));
const layer = '[data-panel-id="viewer"]';
const camera = (host: PageHost) => host.eval('return await __iron.command({ op: "view_camera", panel: "viewer" })') as Promise<{x:number;y:number;zoom:number;composition:string}>;
const snapshot = (host: PageHost) => host.eval('return [await __iron.save(), __iron.protocolState().canUndo, __iron.protocolState().canRedo]');
try {
  await Promise.all([leader, follower].map(async host => {
    await host.page.route('**/pair', route => route.fulfill({ status: 200, json: {} }));
    await host.goto(url, 'window.__iron?.code');
    await host.signIn();
    await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current');
  }));
  const created = await leader.eval(`return await __iron.code.run(\`
    const tx = await iron.tx();
    const page = (await iron.index()).compositions.find(c => c.dims === "2d");
    const rect = tx.createNode(page.id, "rect", { name:"Shared", x:240, y:200, width:100, height:60, fill:"#e02020" });
    const hidden = tx.createComposition("Hidden", "2d");
    const other = tx.createNode(hidden, "rect", { x:240, y:200, width:80, height:60 });
    await tx.commit("fixture");
    return { visible: rect.id, hidden: other.id };
  \`)`) as any;
  assert.ok(created.ok && created.returned, JSON.stringify(created));
  const room = await leader.eval('return await __iron.scopes.remote().publish()') as {id:string; version:number};
  const join = (host: PageHost) => host.eval(`return await __iron.scopes.remote().join("${room.id}")`) as Promise<{client:number}>;
  const first = await join(leader);
  await join(follower);
  const before = await Promise.all([leader,follower].map(snapshot));
  const leaderPanel = leader.page.locator(layer);
  const followerPanel = follower.page.locator(layer);
  const peer = follower.page.locator(`[data-presence-peer="${first.client}"]`);
  await peer.waitFor({ timeout: 8000 });
  const bounds = await leaderPanel.boundingBox();
  const target = await followerPanel.boundingBox();
  assert.ok(bounds && target);
  const {visible} = created.returned;
  const selected = await leader.eval(`return await __iron.command({ op: "select", items_json: JSON.stringify([{node:"${visible}",panel:"viewer"}]), mode: "replace" })`) as any;
  assert.ok(selected.ok, JSON.stringify(selected));
  const from = await camera(leader), to = await camera(follower);
  const expectedX = target.x + target.width / 2 + (from.x + (291 - bounds.width / 2) / from.zoom - to.x) * to.zoom;
  const expectedY = target.y + target.height / 2 + (from.y + (225 - bounds.height / 2) / from.zoom - to.y) * to.zoom;
  const clip = { x: Math.round(expectedX) - 4, y: Math.round(expectedY) - 4, width: 36, height: 36 };
  const pixels = async () => decodePng(await follower.page.screenshot({ clip, scale: 'css' })).data;
  const baseline = await pixels();
  await leader.page.mouse.move(bounds.x + 291, bounds.y + 225);
  const until = Date.now() + 5000;
  while (true) {
    const now = await pixels();
    if (now.filter((c, i) => Math.abs(c - baseline[i]) > 25).length > 60) break;
    assert.ok(Date.now() < until, 'No peer cursor at ' + JSON.stringify(clip));
  }
  await peer.click({ timeout: 5000 });
  await follower.page.waitForFunction(async goal => {
    const current = await (window as any).__iron.command({ op: 'view_camera', panel: 'viewer' });
    return Math.hypot(current.x - goal.x, current.y - goal.y) < 1 && current.zoom === goal.zoom;
  }, from, { timeout: 5000 });
  await follower.page.keyboard.press('Escape');
  await follower.page.locator('[data-presence-peer][aria-pressed=true]').waitFor({ state:'detached', timeout:3000 });
  assert.deepEqual(await Promise.all([leader,follower].map(snapshot)), before);
  const server = await leader.get(new URL('/api/scopes/' + room.id + '/snapshot', url));
  assert.equal((await server.json()).version, room.version);
  await leader.eval('return await __iron.scopes.duplicate()');
  await peer.waitFor({ state:'detached', timeout:3000 });
  assert.deepEqual([...leader.errors, ...follower.errors], []);
  console.log('PASS: 1x/2x room cursors, selection, follow, Escape and departure without document or undo changes');
} finally {
  await Promise.all([leader.close(), follower.close()]);
}
