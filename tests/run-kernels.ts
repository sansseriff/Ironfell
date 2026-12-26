// Runs code models for the Rust tests (core/iron_document/tests/kernels.rs): stdin is a JSON array of
// { source, input }, stdout the answers, in order, whole: { ok, payload: { data, scene, size? } }.
import { compile, wire } from '../src-ui/model/live';
const jobs = (await Bun.stdin.json()) as { source: string; input: Record<string, unknown> }[];
const answers = jobs.map(({ source, input }) => {
  try {
    const model = wire(compile(source), input), { errors } = model.flush();
    if (errors) throw new Error(errors[0]);
    const size = model.size.value;
    return { ok: true, payload: { data: model.outputs, scene: model.order().map((id) => model.records.get(id)), ...(size ? { size } : {}) } };
  } catch (e) {
    return { ok: false, payload: String(e) };
  }
});
process.stdout.write(JSON.stringify(answers, (_, x) => (ArrayBuffer.isView(x) ? Array.from(x as unknown as ArrayLike<number>) : x)));
