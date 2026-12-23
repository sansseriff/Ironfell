// Compare the packaged native demo report with Chrome at the same revision.
import assert from 'node:assert/strict';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { chromium } from 'playwright-core';

const { BASE = 'http://localhost:5173/Ironfell/', CHROME, OUT = '../../../.agents/native-demo' } = process.env;
const native = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const script = readFileSync(new URL('../../../src-native/test/demo.js', import.meta.url), 'utf8');
const browser = await chromium.launch({
  executablePath: CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'],
});
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 850 }, deviceScaleFactor: 2, colorScheme: native.theme });
  const errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  await page.goto(new URL('?demo&layout=default&runtime=worker', BASE).href);
  const web = await page.evaluate(script);
  assert.deepEqual(errors, []);
  assert.equal(web.theme, native.theme);
  assert.deepEqual(Object.keys(web.pictures).sort(), Object.keys(native.pictures).sort());
  console.log('iron_engine Chrome', browser.version(), 'vs native Metal', native.theme);
  for (const [host, report] of Object.entries({ native, web })) {
    const dir = OUT + '/' + host + '/' + report.theme;
    mkdirSync(dir, { recursive: true });
    for (const [name, data] of Object.entries(report.pictures)) {
      assert.match(name, /^[a-z+ -]+$/);
      writeFileSync(dir + '/' + name + '.png', Buffer.from(data, 'base64'));
    }
    const work = {};
    for (const k of ['asks', 'projections', 'placements', 'presents']) work[k] = report.after[k] - report.before[k];
    console.log(host, work);
  }
  for (const name of Object.keys(web.pictures)) {
    const result = await page.evaluate(async data => {
      const pixels = await Promise.all(data.map(async png => {
        const img = new Image();
        img.src = 'data:image/png;base64,' + png;
        await img.decode();
        if (img.width !== 1440 || img.height !== 900) throw Error('wrong frame size');
        const canvas = document.createElement('canvas');
        canvas.width = img.width;
        canvas.height = img.height;
        const ctx = canvas.getContext('2d');
        ctx.drawImage(img, 0, 0);
        return ctx.getImageData(0, 0, img.width, img.height).data;
      }));
      const [a, b] = pixels;
      let different = 0, max = 0, ink = 0;
      for (let i = 0; i < a.length; i += 4) {
        if (a[i] !== a[0] || a[i+1] !== a[1] || a[i+2] !== a[2]) ink++;
        const d = Math.max(...[0, 1, 2, 3].map(c => Math.abs(a[i+c] - b[i+c])));
        if (d) different++;
        max = Math.max(max, d);
      }
      return { different, max, ink };
    }, [web.pictures[name], native.pictures[name]]);
    console.log(name, result);
    assert.ok(result.ink > 0 && result.max <= 1, name);
  }
  for (const [name, events] of Object.entries({ reload: native.events, live: native.live })) {
    const requests = events.filter(e => e.k === 'request');
    const acks = events.filter(e => e.k === 'ack');
    const accepted = acks.filter(e => e.taken);
    assert.ok(accepted.length && events.every(e => !e.error && e.ok !== false));
    const dropped = events.filter(e => e.dropped).length;
    console.log(name, { requests: requests.length, dropped, acknowledged: acks.length, accepted: accepted.length });
    if (name === 'reload') {
      // A later batch supersedes earlier jobs. Every final request must land.
      assert.equal(acks.length + dropped, requests.length);
      const latest = new Map(requests.map(e => [e.node, e.seq]));
      for (const [node, seq] of latest) assert.ok(accepted.some(a => a.node === node && a.seq === seq), node);
    }
    for (const k of ['request', 'answer']) {
      const ms = accepted.map(a => a.t - events.find(e => e.k === k && e.node === a.node && e.seq === a.seq).t).sort((a,b) => a-b);
      console.log(k, 'to ack', ms.length, 'p50/p95 ms', ...[0.5, 0.95].map(q => ms[Math.ceil(ms.length*q)-1].toFixed(2)));
    }
  }
} finally {
  await browser.close();
}
