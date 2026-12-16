/**
 * Presentation-frame smoke: a generated drawing that runs past the 1600 × 1000 page (as the
 * side view did in optical trial A) is flagged by the commit's run status, by a content-framed
 * capture's frame.presentation, and by iron.verify(), which captures exactly the presentation
 * frame and names the code model and key of what runs past it. Correcting the model and
 * verifying again passes, and only then does the run report presentation.verified.
 *
 *   IRON_URL=http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0 \
 *     bun .claude/skills/run-iron/code-bench/presentation-smoke.ts
 */
import assert from 'node:assert/strict';
import { PageHost } from './page-host';
import { decodePng } from './png';

const url = process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0';
const model = (bottom: number) => `function run(inputs, ui) {
  return { scene: [
    ui.text({ key: 'title', x: 260, y: ${bottom - 400}, content: 'Side view', fontSize: 14, fill: '#212529' }),
    ui.rect({ key: 'panel', x: 260, y: ${bottom - 380}, width: 1100, height: 340, fill: '#e7f5ff', stroke: '#1c7ed6', strokeWidth: 1 }),
    ui.text({ key: 'note', x: 260, y: ${bottom - 16}, content: 'As found: L2 sat 0.4 mm high', fontSize: 12, fill: '#495057' }),
  ] };
}`;

for (const dpr of [1, 2]) {
  const host = await PageHost.launch({ size: '1300x900@' + dpr });
  try {
    await host.goto(url, 'window.__iron?.code');
    await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current');
    host.takeLogs();
    const run = async (body: string) => {
      const result = await host.eval(`return await __iron.code.run(${JSON.stringify(body)})`) as any;
      assert.ok(result.ok, JSON.stringify(result.error));
      return result;
    };

    // An edit that draws past the bottom edge: the run says it is unverified, with the commit's report.
    const made = await run(`
      const tx = await iron.tx(), page = tx.createComposition('Presentation ${dpr}', '2d');
      const side = tx.createCodeModel(page, { name: 'side_view', source: ${JSON.stringify(model(1304))} });
      await tx.commit('off-page side view');
      return { page: page.id, side: side.id };
    `);
    const { page, side } = made.returned;
    assert.equal(made.presentation?.verified, false, JSON.stringify(made.presentation));
    assert.match(made.presentation.next, /iron\.verify\(\)/);
    const report = Object.values(made.presentation.layout ?? {}).find((r: any) => r.pastEdge?.some((p: any) => p.side === 'bottom')) as any;
    assert.ok(report, 'the commit layout reports the bottom edge: ' + JSON.stringify(made.presentation.layout));

    // A default capture frames the content, so it shows the whole drawing; its frame says the person does not.
    const content = await run(`return (await iron.capture('${page}')).frame.presentation;`);
    assert.equal(content.returned.matches, false);
    const bottom = content.returned.contentPast.find((p: any) => p.side === 'bottom');
    assert.ok(bottom && bottom.by > 290 && bottom.by < 320, JSON.stringify(content.returned));
    assert.equal(content.presentation, undefined, 'a read-only run carries no status');

    // The final check fails, with the image at exactly the presentation frame and the items located.
    const failed = await run(`return await iron.verify('${page}');`);
    const shot = failed.returned.pages[0];
    assert.equal(failed.returned.ok, false);
    assert.deepEqual(shot.frame.region, [0, 0, 1600, 1000]);
    assert.equal(shot.frame.presentation.matches, true);
    const png = decodePng(Buffer.from(failed.images[0].data, 'base64'));
    assert.deepEqual([png.w, png.h], shot.frame.size);
    assert.deepEqual(shot.frame.size, [1568, 980]);
    const edge = shot.outside.find((p: any) => p.side === 'bottom');
    assert.ok(edge, JSON.stringify(shot));
    assert.ok(edge.examples.some((e: any) => e.model === side && ['panel', 'note'].includes(e.key) && e.bounds?.[3] > 1000), JSON.stringify(edge.examples));
    assert.deepEqual(failed.presentation, { verified: true, version: failed.returned.version, ok: false, failing: [`Presentation ${dpr}`], next: 'Fix what iron.verify() reported, then verify again.' });

    // The correction is an edit: unverified again until checked, then the check passes.
    const fixed = await run(`const tx = await iron.tx(); tx.setCodeModel('${side}', { source: ${JSON.stringify(model(990))} }); await tx.commit('fit the side view');`);
    assert.equal(fixed.presentation.verified, false);
    const passed = await run(`return await iron.verify('${page}');`);
    assert.equal(passed.returned.ok, true, JSON.stringify(passed.returned.pages[0]));
    assert.deepEqual(passed.returned.pages[0].frame.presentation.contentPast, []);
    assert.deepEqual(passed.presentation, { verified: true, version: passed.returned.version, ok: true });
    assert.deepEqual(host.errors, []);
  } finally {
    await host.close();
  }
}
console.log('PASS: off-page generated items flagged by commit status, capture frame and iron.verify at 1x/2x; corrected page verifies');
