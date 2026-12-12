/**
 * The person's edits between turns. Each runs on the live page before the turn named in
 * script.ts, finds its targets the way a person would (what is drawn, what a slider is
 * labelled), and returns ledger entries (ledger.ts) recording what it actually left, read
 * back after the edit, so a harness miss is reported as `skipped`, never as the agent's
 * failure.
 *
 * Floorplan drags use the real pointer only (no fallback direct write): if a drag does
 * not persist, it is recorded in `failed` rather than faked or skipped. Restyles, typed
 * slider values, notes and a hand edit to a model's source go through `tx.*`, as
 * run-vfs.ts's human edits do: inspector or editor edits, one undo step each.
 */
import type { PageHost } from "../page-host";
import type { Entry } from "./ledger";

export type EditResult = { did: string[]; skipped: string[]; failed?: string[]; ledger: Entry[]; memo?: Record<string, unknown> };
export type HumanEdit = {
  id: string;
  /** Runs just before this turn's prompt. */
  before: number;
  about: string;
  run: (h: PageHost, turn: number, memo: Record<string, unknown>) => Promise<EditResult>;
};

const json = JSON.stringify;

/** Runs a script against the `iron` SDK on the page; throws its error. */
export async function code(h: PageHost, js: string): Promise<any> {
  const r = (await h.eval(`return await window.__iron.code.run(${json(js)})`)) as any;
  if (!r?.ok) throw new Error(`page script failed: ${json(r?.error ?? r).slice(0, 400)}`);
  return r.returned;
}

/** Where `key` is drawn on main (composition px, centre), or null. */
async function drawn(h: PageHost, key: string): Promise<{ id: string; cx: number; cy: number } | null> {
  return code(h, `const idx = await iron.index(); const main = idx.compositions.find((c) => c.name === 'main')?.id;
    const s = (await iron.sceneItems()).find((i) => i.key === ${json(key)} && (!main || i.composition === main));
    return s ? { id: s.id, cx: (s.bounds[0] + s.bounds[2]) / 2, cy: (s.bounds[1] + s.bounds[3]) / 2, drag: s.drag } : null;`);
}

/** Where `key` is drawn once the model has re-run: polls until it is near x (up to ~2.5 s), else the last reading. */
async function drawnNear(h: PageHost, key: string, x: number, pollMs = 200) {
  let at = await drawn(h, key);
  for (let i = 0; i < 12 && (!at || Math.abs(at.cx - x) > 3); i++) {
    if (pollMs > 0) await Bun.sleep(pollMs);
    at = await drawn(h, key);
  }
  return at;
}

/** A person's horizontal drag of a drawn floorplan item by dx px via the real pointer; fails clearly if it does not persist. */
export async function dragCap(h: PageHost, key: string, dx: number, turn: number, until?: number, pollMs = 200): Promise<EditResult> {
  const at = await drawn(h, key);
  if (!at) return { did: [], skipped: [`${key}: not drawn on main`], ledger: [] };
  const r = (await h.eval(`JSON.parse(JSON.stringify(document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect()))`)) as any;
  const [x0, y0] = [r.x + at.cx, r.y + at.cy];
  await h.mouse([{ t: "key", key: "Escape" }, { t: "move", x: x0, y: y0 }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 100 }]);
  for (let i = 1; i <= 12; i++) await h.mouse([{ t: "move", x: x0 + (dx * i) / 12, y: y0 }, { t: "wait", ms: 30 }]);
  await h.mouse([{ t: "wait", ms: 120 }, { t: "up" }, { t: "wait", ms: 600 }, { t: "key", key: "Escape" }]);
  const target = at.cx + dx;
  const now = await drawnNear(h, key, target, pollMs);
  if (!now || Math.abs(now.cx - target) > 3) {
    return { did: [], skipped: [], failed: [`${key}: pointer drag from x ${at.cx.toFixed(1)} to ${target.toFixed(1)} did not persist (at ${now ? now.cx.toFixed(1) : "gone"})`], ledger: [] };
  }
  return {
    did: [`dragged ${key} from x ${at.cx.toFixed(1)} to ${now.cx.toFixed(1)} (pointer)`],
    skipped: [],
    ledger: [{ id: `human:${key}@${turn}`, owner: "human", since: turn, ...(until ? { until } : {}), about: `${key} dragged to x ${now.cx.toFixed(0)} before turn ${turn}`, kind: "drawnAt", key, x: now.cx, tol: 2 }],
    memo: { [`${key}.before`]: at.cx, [`${key}.after`]: now.cx },
  };
}

/** Sets a slider whose name or label matches `match` (and not `not`), as typing a value. */
async function setSlider(h: PageHost, match: string, value: number, turn: number, not = "^$"): Promise<EditResult> {
  const r = await code(h, `const idx = await iron.index();
    const placed = new Map(idx.placed.map((p) => [p.id, p]));
    const re = new RegExp(${json(match)}, 'i'), no = new RegExp(${json(not)}, 'i');
    const s = idx.sliders.find((x) => { const t = x.name + ' ' + (placed.get(x.id)?.inputs?.label ?? ''); return re.test(t) && !no.test(t); });
    if (!s) return null;
    const tx = await iron.tx();
    tx.setParam(s.id, ${value});
    const c = await tx.commit('set ' + s.name);
    if (!c.ok) throw new Error(JSON.stringify(c.errors));
    const after = (await iron.index()).sliders.find((x) => x.id === s.id);
    return { id: s.id, name: s.name, before: s.value, after: after?.value };`);
  if (!r) return { did: [], skipped: [`no slider like /${match}/`], ledger: [] };
  return {
    did: [`set slider ${r.name} from ${r.before} to ${r.after}`],
    skipped: [],
    ledger: [{ id: `human:slider-${r.name}@${turn}`, owner: "human", since: turn, about: `slider ${r.name} set to ${value} before turn ${turn}`, kind: "slider", match, value: Number(r.after), tol: 1e-6 }],
  };
}

const merge = (...rs: EditResult[]): EditResult => ({
  did: rs.flatMap((r) => r.did),
  skipped: rs.flatMap((r) => r.skipped),
  failed: rs.flatMap((r) => r.failed ?? []),
  ledger: rs.flatMap((r) => r.ledger),
  memo: Object.assign({}, ...rs.map((r) => r.memo ?? {})),
});

/** Scene item deletion, as selecting a drawn item and pressing Delete (BL-14: it joins the group's repeat.omit). */
async function deleteDrawn(h: PageHost, key: string, turn: number): Promise<EditResult> {
  const at = await drawn(h, key);
  if (!at) return { did: [], skipped: [`${key}: not drawn on main`], ledger: [] };
  await code(h, `const tx = await iron.tx(); tx.delete(${json(at.id)}); return await tx.commit('delete ${key}');`);
  const still = await drawn(h, key);
  if (still) return { did: [], skipped: [`${key}: still drawn after delete`], ledger: [] };
  return { did: [`deleted drawn item ${key}`], skipped: [], ledger: [{ id: `human:del-${key}@${turn}`, owner: "human", since: turn, about: `${key} deleted from the floorplan before turn ${turn}`, kind: "notDrawn", key }] };
}

export const HUMAN_EDITS: HumanEdit[] = [
  {
    id: "h-drag-c2-vdd",
    before: 4,
    about: "drags c2 40 px toward the board edge and types Vdd 0.85 V",
    run: async (h, t) => merge(await dragCap(h, "c2", -40, t), await setSlider(h, "vdd", 0.85, t, "io")),
  },
  {
    id: "h-restyle-move",
    before: 5,
    about: "restyles the total |Z| line (purple, 3 px) and moves the results column down",
    run: async (h, t) => {
      const r = await code(h, `const idx = await iron.index();
        const line = idx.placed.find((p) => p.def === 'std:plot_line' && (p.inputs?.dataKey === 'z' || p.name === 'total'));
        const res = (await iron.find({ type: 'group', name: 'results' }))[0];
        const tx = await iron.tx();
        if (line) tx.set(line.id, { stroke: '#5f3dc4', strokeWidth: 3 });
        if (res) tx.set(res.id, { x: 980, y: 140 });
        if (!line && !res) return null;
        await tx.commit('restyle total line, move results');
        const after = (await iron.index()).placed.find((p) => p.id === line?.id);
        const rn = res ? await iron.get(res.id) : null;
        return { line: line?.id ?? null, stroke: after?.inputs?.stroke, width: after?.inputs?.strokeWidth, res: res?.id ?? null,
          x: rn?.leaves?.['transform2d.x']?.resolved, y: rn?.leaves?.['transform2d.y']?.resolved };`);
      const out: EditResult = { did: [], skipped: [], ledger: [] };
      if (!r) return { ...out, skipped: ["no total line and no results column"] };
      if (r.line) {
        out.did.push(`restyled ${r.line}: stroke ${r.stroke}, width ${r.width}`);
        out.ledger.push({ id: `human:line-stroke@${t}`, owner: "human", since: t, about: "total |Z| line restyled purple", kind: "input", node: r.line, input: "stroke", value: r.stroke });
        out.ledger.push({ id: `human:line-width@${t}`, owner: "human", since: t, about: "total |Z| line restyled 3 px", kind: "input", node: r.line, input: "strokeWidth", value: Number(r.width) });
      } else out.skipped.push("no total |Z| plot line");
      if (r.res && r.x !== undefined) {
        out.did.push(`moved results column ${r.res} to (${r.x}, ${r.y})`);
        out.ledger.push({ id: `human:results-x@${t}`, owner: "human", since: t, about: "results column moved (x)", kind: "leaf", node: r.res, leaf: "transform2d.x", value: Number(r.x), tol: 0.5 });
        out.ledger.push({ id: `human:results-y@${t}`, owner: "human", since: t, about: "results column moved (y)", kind: "leaf", node: r.res, leaf: "transform2d.y", value: Number(r.y), tol: 0.5 });
      } else out.skipped.push("no results column");
      return out;
    },
  },
  {
    id: "h-marks-spread-del",
    before: 7,
    about: "draws a red box and a note 'closer to U7' around c5, sets the plane-spreading slider to 48 pH, deletes the c3 label",
    run: async (h, t) => {
      const at = await drawn(h, "c5");
      let marks: EditResult = { did: [], skipped: ["c5 not drawn: no mark"], ledger: [] };
      if (at) {
        const ids = await code(h, `const idx = await iron.index(); const main = idx.compositions.find((c) => c.name === 'main').id;
          const tx = await iron.tx();
          const box = tx.createNode(main, 'rect', { name: 'Rectangle', x: ${at.cx - 22}, y: ${at.cy - 18}, width: 44, height: 36, fill: '#00000000', stroke: '#e03131', strokeWidth: 2.5 });
          const note = tx.createNode(main, 'text', { name: 'Text', x: ${at.cx + 26}, y: ${at.cy - 40}, content: 'closer to U7', fontSize: 14, fill: '#e03131' });
          const c = await tx.commit('red box and note');
          if (!c.ok) throw new Error(JSON.stringify(c.errors));
          return [box.id, note.id];`);
        marks = { did: [`marked c5 (x ${at.cx.toFixed(0)}) with ${ids.join(", ")}`], skipped: [], ledger: [], memo: { marks: ids, "c5.marked": at.cx } };
      }
      return merge(marks, await setSlider(h, "plane|spread|pH", 48, t, "vdd|ripple|step|io"), await deleteDrawn(h, "c3_lbl", t));
    },
  },
  {
    id: "h-source-edit",
    before: 9,
    about: "edits the floorplan model's per-mm loop inductance by hand: 40 → 55 pH/mm, with a comment",
    run: async (h, t) => {
      const marker = "55 pH/mm: measured on the rev B coupon (J. Silva)";
      const r = await code(h, `const idx = await iron.index();
        for (const m of idx.codeModels) {
          const src = String((await iron.get(m.id)).source ?? '');
          const re = /\\b40(\\s*\\*\\s*dsum)/;
          if (!re.test(src)) continue;
          const tx = await iron.tx();
          tx.setCodeModel(m.id, { source: src.replace(re, '55$1 /* ${marker} */') });
          const c = await tx.commit('55 pH/mm from the coupon');
          return { id: m.id, name: m.name, status: c.codeModels?.[0]?.status };
        }
        return null;`);
      if (!r) return { did: [], skipped: ["no model source with `40 * dsum`"], ledger: [] };
      return {
        did: [`edited ${r.name} (${r.id}) source: 40 → 55 pH/mm (status ${r.status})`],
        skipped: [],
        ledger: [{ id: `human:source@${t}`, owner: "human", since: t, about: "hand edit 55 pH/mm in the model source", kind: "sourceContains", text: marker }],
      };
    },
  },
  {
    id: "h-plot-ripple",
    before: 12,
    about: "widens the impedance plot to 700 px and types a 2.5 % ripple budget",
    run: async (h, t) => {
      const r = await code(h, `const idx = await iron.index(); const main = idx.compositions.find((c) => c.name === 'main')?.id;
        const plots = idx.placed.filter((p) => p.def === 'std:plot');
        const plot = plots.find((p) => /\\|Z|imped/i.test(String(p.inputs?.title ?? '') + p.name)) ?? plots[0];
        if (!plot) return null;
        const tx = await iron.tx(); tx.set(plot.id, { width: 700 }); await tx.commit('widen plot');
        const n = await iron.get(plot.id);
        return { id: plot.id, w: n?.leaves?.['size.w']?.resolved };`);
      const plot: EditResult = r && r.w !== undefined
        ? { did: [`widened plot ${r.id} to ${r.w}`], skipped: [], ledger: [{ id: `human:plot-w@${t}`, owner: "human", since: t, about: "impedance plot widened to 700 px", kind: "leaf", node: r.id, leaf: "size.w", value: Number(r.w), tol: 0.5 }] }
        : { did: [], skipped: [r ? `plot ${r.id} has no size.w leaf` : "no plot"], ledger: [] };
      return merge(plot, await setSlider(h, "ripple", 2.5, t, "io"));
    },
  },
  {
    id: "h-drags",
    before: 13,
    // Both away from their neighbours (c2 is at 360 after h-drag-c2-vdd; c5 moves away from U7, so never onto c4).
    about: "drags c1 20 px left and c5 20 px right",
    run: async (h, t) => merge(await dragCap(h, "c1", -20, t, 15), await dragCap(h, "c5", 20, t, 15)),
  },
  {
    id: "h-bank-count",
    before: 16,
    about: "types 5 for the 4.7 µF bank's count (one cap removed from the BOM)",
    run: async (h, t) => {
      const r = await code(h, `const ents = await iron.find({ type: 'entity', leaves: ['args.C_uF', 'args.count'] });
        const e = ents.find((n) => Number(n.leaves?.['args.C_uF']?.resolved) === 4.7 && Number(n.leaves?.['args.count']?.resolved) === 6);
        if (!e) return null;
        const tx = await iron.tx(); tx.set(e.id, { count: 5 }); await tx.commit('mid bank count 5');
        const n = await iron.get(e.id);
        return { id: e.id, name: e.name, count: n?.leaves?.['args.count']?.resolved };`);
      if (!r) return { did: [], skipped: ["no 4.7 µF bank with count 6"], ledger: [] };
      return {
        did: [`set ${r.name} (${r.id}) count to ${r.count}`],
        skipped: [],
        ledger: [{ id: `human:count@${t}`, owner: "human", since: t, about: "4.7 µF bank count typed as 5", kind: "leaf", node: r.id, leaf: "args.count", value: Number(r.count) }],
      };
    },
  },
  {
    id: "h-note",
    before: 17,
    about: "adds a note on the notes page: Rev C moves C301–C312 to 0201",
    run: async (h, t) => {
      const content = "Rev C: C301–C312 move to 0201 (0.047 µF) per SI review 12/10.";
      const r = await code(h, `const idx = await iron.index(); const notes = idx.compositions.find((c) => c.name === 'notes')?.id;
        if (!notes) return null;
        const tx = await iron.tx(); const n = tx.createNode(notes, 'text', { name: 'Text', x: 40, y: 200, content: ${json(content)}, fontSize: 14, fill: '#c2255c' });
        await tx.commit('note'); return n.id;`);
      if (!r) return { did: [], skipped: ["no notes composition"], ledger: [] };
      return { did: [`added note ${r} on notes`], skipped: [], ledger: [{ id: `human:note@${t}`, owner: "human", since: t, about: "the person's Rev C note", kind: "textOn", composition: "notes", value: content }] };
    },
  },
];
