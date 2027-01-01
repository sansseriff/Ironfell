// The lesson beside the film. Needs a dev server and the film's frames, which are not in the repository: FILM=<folder> with a video and frames made from it.
//   BASE=http://localhost:5385/Ironfell/ FILM=/tmp/fourier bun src-ui/demo/fourier/check.ts winding 160 476 4     chapter, from, to, every so many seconds
// Writes <FILM>/out/<chapter>-<from>.jpg (the film above, Iron below, in pairs) and says how alike they are, the least alike first. AT=168,220.5 picks seconds. BIG=1 one pair a sheet at full size.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { make, placeAt } from './fourier';
declare const __iron: any;
const { chromium } = createRequire(new URL('../../../.claude/skills/run-iron/package.json', import.meta.url))('playwright-core');
const [what, a = '0', b = '1181', every = '4'] = process.argv.slice(2), film = process.env.FILM || '/tmp/fourier', out = `${film}/out`, shots = `${out}/shots-${what}`; mkdirSync(shots, { recursive: true });
const seconds = process.env.AT ? process.env.AT.split(',').map(Number) : Array.from({ length: Math.floor((+b - +a) / +every) + 1 }, (_, i) => +a + i * +every);
const browser = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
try {
  const p = await browser.newPage({ viewport: { width: 1200, height: 800 } }); p.on('pageerror', (e: Error) => console.log('page error', e.message));
  await p.goto((process.env.BASE || 'http://localhost:5173/Ironfell/') + '?demo'); await p.waitForFunction(() => (globalThis as any).__documentOpened);
  const made = await make(p, what === 'all' ? undefined : what.split(',')), began = Date.now();
  for (const t of seconds) {
    const at = placeAt(made.steps, t); if (!at) { console.log(`nothing is told by ${t}`); continue; }
    const png = await p.evaluate(async ([source, step, far]: any) => {
      const here = await __iron.command({ op: 'narrative_at', source, step, far }); if (!here.ok || here.errors?.length) throw new Error(JSON.stringify(here));
      return (await __iron.code.capture(here.page, { region: [0, 0, 1600, 900], density: 0.6 })).data;
    }, [made.text, at.step, at.far]);
    const wrong = await p.evaluate(async () => { const r = await __iron.code.run(`const i = await iron.index(); return (await Promise.all(i.codeModels.filter((m) => m.name === 'picture').map((m) => iron.get(m.id)))).filter((m) => m.error).map((m) => m.error)`); return r.returned; });
    if (wrong?.length) console.log(`${t} s: ${JSON.stringify(wrong).slice(0, 600)}`);
    writeFileSync(`${shots}/${t.toFixed(2)}.png`, Buffer.from(png, 'base64'));
  }
  console.log(`${seconds.length} pictures in ${((Date.now() - began) / 1000).toFixed(1)} s`);
} finally { await browser.close(); }
if (existsSync(`${film}/beside.py`)) console.log(execFileSync(`${film}/venv/bin/python`, [`${film}/beside.py`, film, shots, `${out}/${what}-${seconds[0]}`, process.env.BIG ?? '', ...seconds.map((t) => t.toFixed(2))], { encoding: 'utf8' }));
