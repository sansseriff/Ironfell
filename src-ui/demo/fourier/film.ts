// The lesson as a film, at the film's own times: to watch the two side by side, and to hear the words of the one with the pictures of the other. Writes only into <FILM>/out.
//   BASE=… FILM=/tmp/fourier bun src-ui/demo/fourier/film.ts winding [RATE=12]     one chapter, or 'all'. Needs <FILM>/src/video.mp4, src/audio.m4a and <FILM>/venv/bin/ffmpeg.
// JOIN=1 only puts together what chapters are there. Stands at each moment in turn, as check.ts does: nothing is played, so a slow computer gives the same film.
import { spawn } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { chapters, make, placeAt } from './fourier';
declare const __iron: any;
const { chromium } = createRequire(new URL('../../../.claude/skills/run-iron/package.json', import.meta.url))('playwright-core');
const film = process.env.FILM || '/tmp/fourier', rate = +(process.env.RATE ?? 12), what = process.argv[2] ?? 'all', ffmpeg = `${film}/venv/bin/ffmpeg`; mkdirSync(`${film}/out`, { recursive: true });
const all = chapters(), chosen = what === 'all' ? all : all.filter((c) => what.split(',').some((w) => c.name.includes(w)));
const begins = (c: (typeof all)[number]) => c.times.find(Boolean)![0], END = +(process.env.END ?? 1181);
const run = (args: string[]) => new Promise<void>((done, fail) => spawn(ffmpeg, ['-loglevel', 'error', '-y', ...args], { stdio: ['ignore', 'inherit', 'inherit'] }).on('exit', (c) => c ? fail(new Error(`ffmpeg ${c}`)) : done()));
const browser = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
async function chapter(c: (typeof all)[number]) {
  const next = all[all.indexOf(c) + 1], from = all.indexOf(c) ? begins(c) : 0, to = next ? begins(next) : END, n = Math.round((to - from) * rate), out = `${film}/out/${c.name}.mp4`, started = Date.now(); if (process.env.JOIN) return { out, from, to };
  const p = await browser.newPage({ viewport: { width: 1000, height: 700 } }); await p.goto((process.env.BASE || 'http://localhost:5173/Ironfell/') + '?demo'); await p.waitForFunction(() => (globalThis as any).__documentOpened);
  const made = await make(p, [c.name]), enc = spawn(ffmpeg, ['-loglevel', 'error', '-y', '-f', 'image2pipe', '-framerate', `${rate}`, '-c:v', 'png', '-i', '-', '-pix_fmt', 'yuv420p', '-c:v', 'libx264', '-crf', '18', '-preset', 'veryfast', '-r', '30', out], { stdio: ['pipe', 'inherit', 'inherit'] });
  let last = '', png: Buffer = Buffer.alloc(0);
  for (let i = 0; i < n; i++) {
    const at = placeAt(made.steps, from + i / rate) ?? { step: made.steps[0].id, far: 0 }, here = `${at.step} ${at.far.toFixed(4)}`;
    if (here !== last) { last = here; png = Buffer.from(await p.evaluate(async ([source, step, far]: any) => { const r = await __iron.command({ op: 'narrative_at', source, step, far }); return (await __iron.code.capture(r.page, { region: [0, 0, 1600, 900], density: 0.8 })).data; }, [made.text, at.step, at.far]), 'base64'); }
    if (!enc.stdin.write(png)) await new Promise((r) => enc.stdin.once('drain', r));
  }
  enc.stdin.end(); await new Promise((r) => enc.on('exit', r)); await p.close(); console.log(`${c.name}: ${from} to ${to} s, ${n} pictures in ${((Date.now() - started) / 1000).toFixed(0)} s`); return { out, from, to };
}
try {
  const left = [...chosen], parts: { out: string; from: number; to: number }[] = [];
  await Promise.all([0, 1, 2].map(async () => { for (let c = left.shift(); c; c = left.shift()) parts.push(await chapter(c)); }));
  parts.sort((a, b) => a.from - b.from); const from = parts[0].from, to = parts.at(-1)!.to, name = `${film}/out/${what}`;
  const list = `${name}.txt`; await Bun.write(list, parts.map((x) => `file '${x.out}'`).join('\n'));
  await run(['-f', 'concat', '-safe', '0', '-i', list, '-ss', `${from}`, '-t', `${to - from}`, '-i', `${film}/src/audio.m4a`, '-map', '0:v', '-map', '1:a', '-c:v', 'copy', '-c:a', 'aac', `${name}-iron.mp4`]);
  await run(['-i', `${name}-iron.mp4`, '-ss', `${from}`, '-t', `${to - from}`, '-i', `${film}/src/video.mp4`, '-filter_complex', '[1:v]scale=960:540,fps=30[a];[0:v]scale=960:540,fps=30[b];[a][b]hstack=shortest=1[v]', '-map', '[v]', '-map', '0:a', '-c:a', 'copy', '-crf', '20', '-preset', 'veryfast', `${name}-beside.mp4`]);
  console.log(`${name}-iron.mp4, ${name}-beside.mp4`);
} finally { await browser.close(); }
