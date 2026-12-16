import { mkdirSync, appendFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { deepStrictEqual } from 'node:assert';
import { PageHost } from './page-host';
const seed = process.argv[2];
if (!seed) throw Error('Pass the saved document from run-a.ts --agent seed');

const dir = resolve('.agents/bench', 'optical-' + crypto.randomUUID());
const captures = resolve(dir, 'images');
mkdirSync(captures, { recursive: true });
const host = await PageHost.launch({ size: '2240x1100@1' });
const run = (script: string) => host.eval(`return await __iron.code.run(${JSON.stringify(script)})`) as Promise<any>;
const save = async (name: string) => {
  const text = await host.eval('return await __iron.save()') as string;
  writeFileSync(resolve(dir, name), text);
  return text;
};
try {
  // This is a local document. Leave Vite's reload socket disconnected for the trial.
  await host.page.routeWebSocket(/.*/, () => {});
  await host.goto(process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0', 'window.__iron?.code');
  await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current');
  await host.ironStudy();
  const initial = await Bun.file(seed).text();
  await host.eval(`await __iron.load(${JSON.stringify(initial)}); return true`);
  await host.page.waitForFunction(async () => {
    // A late installation notification can invalidate the first read after load.
    const index = await (window as any).__iron.code.index().catch((error: Error) => {
      if (error.name === 'DocumentReplaced') return null;
      throw error;
    });
    if (!index) return false;
    return index.codeModels.length && index.codeModels.every((model: any) => !model.composition || model.status === 'ready');
  }, null, { timeout: 15000 });
  // Opening a copy assigns a fresh scope. Everything authored must survive.
  const { scope: _original, ...expected } = JSON.parse(initial);
  const { scope: _copy, ...opened } = JSON.parse(await save('final.json'));
  deepStrictEqual(opened, expected, 'Opening the trial changed the seed');
  const start = Date.now();
  const limit = 35 * 60_000;
  let busy = false;
  let count = 0;
  const server = Bun.serve({
    hostname: '127.0.0.1', port: 0, idleTimeout: 90, maxRequestBodySize: 256 * 1024,
    async fetch(request) {
      if (request.method !== 'POST' || request.headers.has('origin') || request.headers.get('content-type') !== 'application/javascript')
        return new Response(null, { status: 403 });
      if (busy || Date.now() - start >= limit) return new Response(null, { status: 409 });
      busy = true;
      const number = ++count;
      const at = Date.now() - start;
      try {
        const script = await request.text();
        const result = await run(script);
        await save('final.json');
        const images = (result.images ?? []).map((image: any, index: number) => {
          const path = resolve(captures, 'capture-' + number + '-' + index + '.png');
          writeFileSync(path, Buffer.from(image.data, 'base64'));
          return path;
        });
        const response = { ...result, images };
        appendFileSync(resolve(dir, 'calls.jsonl'), JSON.stringify({ number, at, script, response, elapsed: Date.now() - start }) + '\n');
        return Response.json(response);
      } catch (error) {
        return Response.json({ ok: false, error: String(error) });
      } finally {
        busy = false;
      }
    },
  });
  console.log('READY', server.url.href, dir, 'deadline', new Date(start + limit).toISOString());
  await new Promise<void>(done => {
    const timeout = setTimeout(done, limit);
    process.once('SIGINT', () => { clearTimeout(timeout); done(); });
  });
  server.stop(true);
  console.log('CLOSED', count, Date.now() - start);
} finally {
  await host.close();
}
