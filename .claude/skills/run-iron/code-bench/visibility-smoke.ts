import assert from 'node:assert/strict';
import { PageHost } from './page-host';
import { decodePng } from './png';

const host = await PageHost.launch();
try {
  await host.goto(process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0', 'window.__iron?.code');
  await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current');
  host.takeLogs();
  const script = `
    const tx = await iron.tx(), scene = tx.createComposition('Inspection', '3d');
    const position = [6,0,0];
    const camera = tx.camera(scene, { name:'Side', position, rotation:iron.lookAt(position,[0,0,0]), aspect:4/3 });
    tx.createCodeModel(scene, { name:'Assembly', inputs:{}, source:'function run(inputs, ui) { return { scene: [ui.mesh3d({key:"rear", shape:"box", pos:[0,0,0], color:"#0000ff", unlit:true}), ui.mesh3d({key:"front", shape:"box", pos:[2,0,0], color:"#ff0000", unlit:true})] }; }' });
    const done = await tx.commit('occlusion');
    if (!done.ok) throw Error(JSON.stringify(done));
    const picture = await iron.capture(camera.id);
    const view = { comp:scene.id, camera:camera.id, viewport:picture.frame.size };
    const point = await iron.project(view, [0,0,0]);
    const [front, rear] = await iron.pick(view, point.slice(0,2));
    const report = await iron.visibility(view, rear.id, { grid:3 });
    const source = await iron.explain(report.occluders[0].id);
    return { point, front:front.id, report, key:source.item.key, model:source.owner.name };
  `;
  const result = await host.eval(`return await __iron.code.run(${JSON.stringify(script)})`) as any;
  assert.ok(result.ok, JSON.stringify(result.error));
  const { point, front, report, key, model } = result.returned;
  assert.ok(Math.hypot(point[0] - 400, point[1] - 300) < 0.01);
  assert.equal(report.status, 'occluded');
  assert.equal(report.occluders[0].id, front);
  assert.equal(report.counts.occluded, 9);
  assert.deepEqual([key, model], ['front', 'Assembly']);
  const picture = decodePng(Buffer.from(result.images[0].data, 'base64'));
  const centre = (300 * picture.w + 400) * picture.bpp;
  assert.ok(picture.data[centre] > 150 && picture.data[centre + 2] < 80);
  assert.deepEqual(host.errors, []);
  console.log('PASS: look-at projection, occlusion evidence, generated identity and rendered front mesh');
} finally {
  await host.close();
}
