// Runs code models for the Rust tests (src/iron_document/tests/plot.rs):
// stdin is a JSON array of { source, input }, stdout the answers, in order,
// as the web host's worker gives them ({ ok, payload: { data, scene } }).
// Kernels draw data, not scene items, so the scene is passed through as is.
const jobs = (await Bun.stdin.json()) as { source: string; input: Record<string, unknown> }[];
const answers = jobs.map(({ source, input }) => {
  try {
    let model: unknown;
    const defineModel = (m: unknown) => (model = m);
    const run = new Function('defineModel', `"use strict"; ${source}\n; return typeof run === 'function' ? run : undefined;`)(defineModel) ?? (model as { run?: unknown })?.run;
    if (typeof run !== 'function') throw new Error('no run()');
    const out = run(input, {}, {}) ?? {};
    return { ok: true, payload: JSON.parse(JSON.stringify({ data: out.data ?? {}, scene: out.scene ?? [] })) };
  } catch (e) {
    return { ok: false, payload: String(e) };
  }
});
process.stdout.write(JSON.stringify(answers));
