// The web app's own runtime for programs, for the native test: a line of asks in, the length and the bytes of the answer out.
// SCAN_LOG keeps the asks, for `js.mjs` to play back where lines can be counted.
import { appendFileSync } from 'node:fs';
import { LiveModels } from '../../src-ui/runtime/live_models';
const models = new LiveModels(), log = process.env.SCAN_LOG;
let run = 0;
for await (const line of console) {
  if (!line) continue;
  if (log) appendFileSync(log, line + '\n');
  const e = JSON.parse(line), out = models.run({ run: ++run, asks: e.asks, rest: e.rest ?? [], back: e.back ?? [], owners: {} }) ?? new Uint8Array();
  process.stdout.write(`${out.length}\n`);
  process.stdout.write(out.slice());
}
