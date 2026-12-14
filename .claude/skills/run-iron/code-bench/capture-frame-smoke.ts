import assert from 'node:assert/strict';
import { PageHost } from './page-host';
import { decodePng } from './png';

const url = process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0';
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
    for (const width of [120, 2500]) {
      const { returned: fixture } = await run(`
        const tx = await iron.tx(), page = tx.createComposition('Card ${width}', '2d');
        const rect = tx.createNode(page, 'rect', { x:-73, y:41, width:${width}, height:100, fill:'#ff0000' });
        await tx.commit('pixel fixture');
        return { page: page.id, rect: rect.id };
      `);
      const shot = await run(`
        const { frame, pixels } = await iron.capture('${fixture.page}');
        return { frame, pixels, corner: iron.toPixel(frame, [-73, 41]) };
      `);
      const { frame, corner } = shot.returned;
      const { w, h, bpp, data } = decodePng(Buffer.from(shot.images[0].data, 'base64'));
      assert.deepEqual(frame.size, [w, h]);
      assert.equal(frame.density < 1, width > 1568);
      let first = -1, count = 0, x0 = w, y0 = h, x1 = 0, y1 = 0;
      for (let offset = 0; offset < data.length; offset += bpp) {
        if (data[offset] !== data[0] || data[offset+1] !== data[1] || data[offset+2] !== data[2]) {
          const x = offset / bpp % w, y = Math.floor(offset / bpp / w);
          x0 = Math.min(x0, x); y0 = Math.min(y0, y);
          x1 = Math.max(x1, x+1); y1 = Math.max(y1, y+1);
          count++;
        }
        if (first < 0 && data[offset] > 200 && data[offset + 1] < 50 && data[offset + 2] < 50 && (bpp === 3 || data[offset + 3] > 180)) {
          first = offset / bpp;
        }
      }
      const { pixels } = shot.returned;
      assert.equal(pixels.uniform, false);
      assert.deepEqual(pixels.corner, Array.from(data.slice(0, 3)));
      assert.deepEqual(pixels.differsBounds, [x0, y0, x1, y1]);
      assert.ok(Math.abs(pixels.differs - count / (w*h)) < 1e-12);
      const blank = await run(`return (await iron.capture('${fixture.page}', { region:[-100,-100,-90,-90] })).pixels;`);
      assert.deepEqual(blank.returned, { uniform:true, corner:[255,255,255], transparent:1, differs:0, differsBounds:null });
      assert.ok(first >= 0, 'missing rendered red card');
      const left = first % w, top = Math.floor(first / w);
      assert.ok(Math.abs(left - corner[0]) <= 1 && Math.abs(top - corner[1]) <= 1, JSON.stringify({ left, top, corner }));
      const picked = await run(`
        const frame = ${JSON.stringify(frame)}, pixel = [${left + 4.5}, ${top + 4.5}];
        const point = iron.fromPixel(frame, pixel);
        return { ids: (await iron.atPoint(frame.composition, point)).map(hit => hit.id), back: iron.toPixel(frame, point) };
      `);
      assert.ok(picked.returned.ids.includes(fixture.rect), JSON.stringify(picked.returned));
      const [backX, backY] = picked.returned.back;
      assert.ok(Math.hypot(backX - left - 4.5, backY - top - 4.5) < 1e-6);
      const crop = await run(`return (await iron.capture('${fixture.page}', { region:[-83,31,17,81], density:2 })).frame;`);
      assert.deepEqual(crop.returned.origin, [-83,31]);
      assert.deepEqual(crop.returned.size, [200,100]);
      const image = decodePng(Buffer.from(crop.images[0].data, 'base64'));
      const offset = (21 * image.w + 21) * image.bpp;
      assert.ok(image.data[offset] > 200 && image.data[offset + 1] < 50);
    }
    const camera = await host.eval('return await __iron.command({ op: "view_camera", panel: "viewer" })') as any;
    const panel = await run(`return (await iron.capture('${camera.composition}', { panel:"viewer" })).frame;`);
    const [left, top, right, bottom] = panel.returned.region;
    assert.ok(Math.hypot((left + right) / 2 - camera.x, (top + bottom) / 2 - camera.y) <= 1);
    assert.equal(panel.returned.density, Math.min(camera.zoom * dpr, 1568 / Math.max(right - left, bottom - top)));
    assert.deepEqual(host.errors, []);
  } finally {
    await host.close();
  }
}
console.log('PASS: 1x/2x PNG pixels map to authored rectangles at full and reduced density');
