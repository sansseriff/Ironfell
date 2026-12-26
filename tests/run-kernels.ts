// Runs code models for the Rust tests (core/iron_document/tests/kernels.rs): stdin is a JSON array of
// { source, input }, stdout the answers, in order, whole: { ok, payload }, a packet (`pack.ts`) in hexadecimal digits that says no node, or an error.
import { compile, wire } from '../src-ui/model/live';
import { Packer } from '../src-ui/runtime/pack';
const pack = new Packer();
const jobs = (await Bun.stdin.json()) as { source: string; input: Record<string, unknown> }[];
const answers = jobs.map(({ source, input }) => {
  try {
    const model = wire(compile(source), input), f = model.flush();
    if (f.errors) throw new Error(f.errors[0]);
    const [w, h] = (model.size.value ?? []) as number[];
    pack.start();
    pack.model({ node: '', seq: 0, fresh: true, change: f, outputs: model.outputs, size: w > 0 && h > 0 ? { w, h } : undefined });
    return { ok: true, payload: Buffer.from(pack.taken()).toString('hex') };
  } catch (e) {
    return { ok: false, payload: String(e) };
  }
});
process.stdout.write(JSON.stringify(answers));
