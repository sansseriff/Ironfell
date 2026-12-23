// Runs code models for the Rust tests (core/iron_document/tests/plot.rs):
// stdin is a JSON array of { source, input }, stdout the answers, in order,
// as the web host's worker gives them ({ ok, payload: { data, scene, size? } }).
// A scene kernel needs the same normalization and palette as the browser.
import { ui, normaliseScene, tokensOf } from '../src-ui/model/scene';
const jobs = (await Bun.stdin.json()) as { source: string; input: Record<string, unknown> }[];
const answers = jobs.map(({ source, input }) => {
  try {
    let model: unknown;
    const defineModel = (m: unknown) => (model = m);
    const run = new Function('defineModel', `"use strict"; ${source}\n; return typeof run === 'function' ? run : undefined;`)(defineModel) ?? (model as { run?: unknown })?.run;
    if (typeof run !== 'function') throw new Error('no run()');
    const out = (run(input, ui, {}) ?? {}) as { data?: unknown; scene?: unknown; size?: unknown };
    const raw = out.size;
    const size = Array.isArray(raw) && raw.length >= 2 && Number.isFinite(raw[0]) && Number.isFinite(raw[1]) && raw[0] > 0 && raw[1] > 0
      ? { w: Number(raw[0]), h: Number(raw[1]) }
      : raw && typeof raw === 'object' && Number.isFinite((raw as any).width) && Number.isFinite((raw as any).height) && (raw as any).width > 0 && (raw as any).height > 0
        ? { w: Number((raw as any).width), h: Number((raw as any).height) }
        : undefined;
    return { ok: true, payload: JSON.parse(JSON.stringify({ data: out.data ?? {}, scene: normaliseScene(out.scene, Object.keys(input), {}, tokensOf((input._ui as {tokens?: unknown})?.tokens)).scene, ...(size ? { size } : {}) })) };
  } catch (e) {
    return { ok: false, payload: String(e) };
  }
});
process.stdout.write(JSON.stringify(answers));
