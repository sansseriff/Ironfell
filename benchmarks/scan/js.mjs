// Lines of the programs' side that ran more often on the larger page. js.mjs <dir> <page> <small> <large> [least extra runs a step]
// The asks a page's test logged are played back in Chrome, which counts every block; the last ten are counted.
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
const root = new URL('../../', import.meta.url).pathname, { chromium } = createRequire(root + '.claude/skills/run-iron/')('playwright-core');
const [dir, page, small, large, least = '20'] = process.argv.slice(2);
const built = await Bun.build({ entrypoints: [root + 'src-ui/runtime/live_models.ts'], format: 'esm', target: 'browser' }), code = await built.outputs[0].text();
const b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' });
async function count(n) {
  const p = await b.newPage(), cdp = await p.context().newCDPSession(p), lines = readFileSync(`${dir}/${page}-${n}.asks`, 'utf8').trim().split('\n');
  await p.goto('about:blank');
  await cdp.send('Profiler.enable');
  await cdp.send('Profiler.startPreciseCoverage', { callCount: true, detailed: true });
  await p.evaluate(async ([code, lines]) => {
    const { LiveModels } = await import(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
    const models = new LiveModels(); let run = 0;
    globalThis.play = (some) => { for (const line of some) { const e = JSON.parse(line); models.run({ run: ++run, asks: e.asks, rest: e.rest ?? [], back: e.back ?? [], owners: {} }); } };
    play(lines);
  }, [code, lines.slice(0, -10)]);
  await cdp.send('Profiler.takePreciseCoverage');
  await p.evaluate((lines) => play(lines), lines.slice(-10));
  const { result } = await cdp.send('Profiler.takePreciseCoverage'), runs = new Map();
  for (const f of result.filter((s) => s.url.startsWith('blob:')).flatMap((s) => s.functions))
    for (const r of f.ranges) { const k = `${r.startOffset}:${r.endOffset}`; runs.set(k, { at: r.startOffset, name: f.functionName, n: (runs.get(k)?.n ?? 0) + r.count / 10 }); }
  await p.close();
  return runs;
}
const [a, z] = await Promise.all([count(small), count(large)]);
await b.close();
console.log(`\n== ${page} ${small} -> ${large}: blocks run at least ${least} times more a step`);
const found = [];
for (const [k, r] of z) if (r.n - (a.get(k)?.n ?? 0) >= +least) found.push([a.get(k)?.n ?? 0, r.n, r.name, code.slice(r.at, r.at + 90).replace(/\s+/g, ' '), code.slice(0, r.at).match(/\/\/ (src-ui\S+)(?![\s\S]*\n\/\/ src-ui)/)?.[1]]);
for (const [x, y, name, text, file] of found.sort((p, q) => q[1] - p[1])) console.log(`${x.toFixed(1).padStart(9)} ${y.toFixed(1).padStart(9)}  ${file} ${name || '(inner)'}  | ${text}`);
