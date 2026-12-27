/** The inputs as a program sees them: `_kinds` marks the overrides records,
 *  which read `{}` until a drag writes one. `_ui` is Iron's, not the
 *  program's: the theme's token colours and the box layout gave the model,
 *  wired as an input so a theme switch or a resize reruns it. */
export function inputsOf(input: unknown, marked?: unknown): Record<string, unknown> {
  const rec = (input && typeof input === 'object' ? input : {}) as Record<string, unknown>;
  const kinds = (rec._kinds ?? marked ?? {}) as Record<string, string>;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(rec)) {
    if (k === '_kinds' || k === '_ui') continue;
    out[k] = kinds[k] === 'overrides' && (typeof v !== 'object' || v === null || Array.isArray(v)) ? {} : v;
  }
  return out;
}
