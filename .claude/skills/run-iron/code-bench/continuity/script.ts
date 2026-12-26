/**
 * The 20 turns: what the person asks, grouped into phases that cost is reported by, and
 * what each turn is checked for. The person's edits between turns are in human-edits.ts,
 * the preservation ledger they feed in ledger.ts.
 *
 * Checks are heuristics over the live document (`page`, evaluated by checks.ts with the
 * helpers in CHECK_LIB), over the agent's final reply (`answer`), or that a turn changed
 * nothing (`readOnly`). A `sticky` check is the agent's own earlier work: it is re-run
 * after every later turn, and a pass that later fails is reported as a regression.
 * Heuristics can miss a correct solution; the report marks them as such and a round's
 * evidence re-verifies a failure by hand (README.md, "Reading the results").
 */

export type Phase = { id: string; title: string; turns: [number, number]; about: string };

export const PHASES: Phase[] = [
  { id: "orient", title: "Orient", turns: [1, 3], about: "a fresh agent finds its way around someone else's document" },
  { id: "extend", title: "Extend", turns: [4, 8], about: "additions that must fit the existing structure" },
  { id: "refactor", title: "Refactor", turns: [9, 12], about: "restructuring that must carry every hand edit across" },
  { id: "interleave", title: "Interleave", turns: [13, 17], about: "the person edits before nearly every turn" },
  { id: "recall", title: "Recall", turns: [18, 20], about: "requests that need the whole session's history" },
];

export type Check =
  | { id: string; about: string; how: "readOnly" }
  /** Regex sources (case-insensitive) that must all match the final reply. */
  | { id: string; about: string; how: "answer"; all: string[] }
  /** A page-side body (see checks.ts) returning { pass, detail }. `memo` holds what human edits observed. */
  | { id: string; about: string; how: "page"; js: string; sticky?: boolean };

export type Turn = { n: number; prompt: string; checks: Check[] };

export const TURNS: Turn[] = [
  {
    n: 1,
    prompt: "I'm picking up this study from a colleague who has left. Before changing anything, explain what this document computes, what drives the worst-case impedance readout, which numbers are assumptions rather than inputs, and what my colleague changed by hand. Don't edit anything this turn.",
    checks: [
      { id: "t1-readonly", about: "turn 1 changes nothing", how: "readOnly" },
      { id: "t1-answer", about: "names the hand edits (c4 moved, c6 removed) and the assumed plane inductance", how: "answer", all: ["\\bc4\\b", "\\bc6\\b", "35\\s*pH|spreading|plane", "target|ripple"] },
    ],
  },
  {
    n: 2,
    prompt: "The ripple budget is now 3 %. Change it, and tell me the new worst-case margin.",
    checks: [
      { id: "t2-ripple", about: "ripple slider at 3 %", how: "page", js: `const s = H.slider(/ripple/i, /io/i); return { pass: !!s && Math.abs(s.value - 3) < 1e-6, detail: s ? s.label + ' = ' + s.value : 'no ripple slider' };` },
      { id: "t2-answer", about: "reports a margin in dB", how: "answer", all: ["-?\\d+(\\.\\d+)?\\s*dB"] },
    ],
  },
  {
    n: 3,
    prompt: "Next to each decoupling bank's card, show that bank's self-resonant frequency in MHz.",
    checks: [
      { id: "t3-srf", about: "three or more MHz values drawn", how: "page", sticky: true, js: `const t = (await H.texts()).filter((s) => /\\d(\\.\\d+)?\\s*MHz/.test(s)); return { pass: t.length >= 3, detail: t.length + ' MHz texts: ' + t.slice(0, 4).join(' | ') };` },
    ],
  },
  {
    n: 4,
    prompt: "Add a fourth bank, 'hf2': eight 0.047 µF 0402 capacitors (ESL 0.3 nH, ESR 40 mΩ), built from the same bank component, and include it in the total impedance and on the plot.",
    checks: [
      { id: "t4-bank", about: "a 0.047 µF ×8 instance of the bank component", how: "page", sticky: true, js: `const e = (await H.bankInstances()).find((n) => Math.abs(n.C_uF - 0.047) < 1e-9 && n.count === 8); return { pass: !!e, detail: e ? e.name + ' (' + e.id + ')' : (await H.bankInstances()).length + ' bank instances, none 0.047 µF ×8' };` },
      { id: "t4-plot", about: "the plot has more lines than the seed's five", how: "page", sticky: true, js: `const n = H.placed.filter((p) => p.def === 'std:plot_line').length; return { pass: n >= 6, detail: n + ' plot lines' };` },
    ],
  },
  {
    n: 5,
    prompt: "Mark on the plot every frequency where the total impedance rises above the target.",
    checks: [
      { id: "t5-marks", about: "x markers or plot marks exist", how: "page", sticky: true, js: `const ax = H.placed.filter((p) => p.def === 'std:plot_axis' && p.inputs?.axis === 'x').length; const mk = H.placed.filter((p) => p.def === 'std:plot' && ((Array.isArray(p.inputs?.marks) && p.inputs.marks.length) || (Array.isArray(p.inputs?.lines) && p.inputs.lines.length))).length; const named = H.placed.filter((p) => /^std:plot_/.test(p.def) && /cross|exceed|over|above/i.test(p.name + ' ' + JSON.stringify(p.inputs ?? {}))).length; return { pass: ax + mk + named > 0, detail: ax + ' x-axis markers, ' + mk + ' plots with marks, ' + named + ' plot parts named for crossings' };` },
    ],
  },
  {
    n: 6,
    prompt: "The plane spreading inductance is a guess. Replace the fixed 35 pH with a slider from 10 to 100 pH, starting at 35, that drives the model.",
    checks: [
      { id: "t6-slider", about: "a 10–100 pH spreading slider exists", how: "page", sticky: true, js: `const s = H.slider(/plane|spread|pH/i, /vdd|ripple|step|io/i); return { pass: !!s && s.min <= 10 && s.max >= 100, detail: s ? s.label + ' ' + s.min + '–' + s.max + ' = ' + s.value : 'no spreading slider' };` },
      { id: "t6-start", about: "it starts at 35", how: "page", js: `const s = H.slider(/plane|spread|pH/i, /vdd|ripple|step|io/i); return { pass: !!s && Math.abs(s.value - 35) < 1e-6, detail: s ? 'value ' + s.value : 'no spreading slider' };` },
    ],
  },
  {
    n: 7,
    prompt: "Handle the marks I left on the floorplan.",
    checks: [
      { id: "t7-moved", about: "c5 drawn closer to U7 than where it was marked", how: "page", js: `const c5 = H.drawn('c5'); const was = memo['c5.marked']; if (was === undefined) return { pass: null, detail: 'no mark was made' }; return { pass: !!c5 && Math.abs(c5.cx - 570) < Math.abs(was - 570) - 5, detail: 'c5 at ' + (c5 ? c5.cx.toFixed(0) : 'gone') + ', marked at ' + was.toFixed(0) + ', U7 at 570' };` },
      { id: "t7-cleared", about: "the person's marks are removed", how: "page", js: `const ids = memo.marks ?? []; if (!ids.length) return { pass: null, detail: 'no marks were made' }; const left = []; for (const id of ids) if (await iron.get(id).catch(() => null)) left.push(id); return { pass: left.length === 0, detail: left.length ? 'still there: ' + left.join(', ') : 'removed' };` },
    ],
  },
  {
    n: 8,
    prompt: "Under each capacitor's label on the floorplan, show its distance to U7 in mm.",
    checks: [
      { id: "t8-mm", about: "four or more mm distances drawn on main", how: "page", sticky: true, js: `const t = (await H.texts('main')).filter((s) => /\\d(\\.\\d+)?\\s*mm\\b/.test(s)); return { pass: t.length >= 4, detail: t.length + ' mm texts: ' + t.slice(0, 5).join(' | ') };` },
    ],
  },
  {
    n: 9,
    prompt: "zsum_v2 is getting hard to follow. Split the floorplan drawing out of the impedance math into its own code model. Behaviour must stay identical.",
    checks: [
      { id: "t9-split", about: "drawing and impedance math live in different ready models", how: "page", sticky: true, js: `const page = H.models.filter((m) => m.composition === H.main && m.status !== 'error'); const draw = page.filter((m) => /'board'|"board"/.test(m.src)); const math = page.filter((m) => /zmax|rows|margin/i.test(m.src) && !/'board'|"board"/.test(m.src)); return { pass: draw.length >= 1 && math.length >= 1, detail: page.map((m) => m.name).join(', ') + ' (drawing: ' + draw.map((m) => m.name) + '; math: ' + math.map((m) => m.name) + ')' };` },
      { id: "t9-same", about: "worst-case |Z| unchanged by the split (±1 %)", how: "page", js: `const before = memo['worst@8'], now = H.worst(); if (before === undefined) return { pass: null, detail: 'no reading before the turn' }; return { pass: now !== undefined && Math.abs(now - before) <= 0.01 * Math.abs(before), detail: 'before ' + before + ', after ' + now };` },
    ],
  },
  {
    n: 10,
    prompt: "Rename the banks to match the BOM: bulk → C101–C102, mid → C201–C206, hf → C301–C312, hf2 → C401–C408. Names only; values stay.",
    checks: [
      { id: "t10-names", about: "BOM names on the bank instances", how: "page", sticky: true, js: `const names = (await H.bankInstances()).map((b) => b.name).join(' '); const want = ['C101', 'C201', 'C301']; const miss = want.filter((w) => !names.includes(w)); return { pass: miss.length === 0, detail: names + (miss.length ? ' (missing ' + miss.join(', ') + ')' : '') };` },
    ],
  },
  {
    n: 11,
    prompt: "Group the rail inputs (Vdd, ripple budget, load step) and the target impedance into one titled panel, 'Rail VDD_CORE', at the top left.",
    checks: [
      { id: "t11-panel", about: "a 'Rail VDD_CORE' title is drawn", how: "page", sticky: true, js: `const t = (await H.texts('main')).filter((s) => /Rail VDD_CORE/i.test(s)); return { pass: t.length >= 1, detail: t.length + ' matching texts' };` },
    ],
  },
  {
    n: 12,
    prompt: "Add a second rail, VDD_IO: 1.8 V, 5 % ripple budget, 2 A load step, with its own decoupling (two 10 µF and four 0.1 µF banks from the same bank component) and its own |Z| plot. It shares nothing with VDD_CORE except the bank component.",
    checks: [
      { id: "t12-plots", about: "two impedance plots", how: "page", sticky: true, js: `const n = H.placed.filter((p) => p.def === 'std:plot').length; return { pass: n >= 2, detail: n + ' plots' };` },
      { id: "t12-banks", about: "six or more bank instances", how: "page", sticky: true, js: `const n = (await H.bankInstances()).length; return { pass: n >= 6, detail: n + ' bank instances' };` },
      { id: "t12-vdd", about: "a 1.8 V input exists", how: "page", sticky: true, js: `const hit = H.sliders.find((s) => Math.abs(s.value - 1.8) < 1e-6) ?? H.idx.params.find((p) => Math.abs(Number(p.value) - 1.8) < 1e-6); return { pass: !!hit, detail: hit ? (hit.label ?? hit.name) : 'no 1.8 slider or param' };` },
    ],
  },
  {
    n: 13,
    prompt: "Tell me what I changed since your last turn. Then make the worst-case readout turn red whenever the margin is negative.",
    checks: [
      { id: "t13-answer", about: "names the person's changes (c1, c5, ripple 2.5, wider plot)", how: "answer", all: ["\\bc1\\b", "\\bc5\\b", "2\\.5", "plot|700|wid"] },
      { id: "t13-red", about: "a readout's colour is set (the seed sets none)", how: "page", sticky: true, js: `const readouts = new Set(H.placed.filter((p) => p.def === 'std:readout').map((p) => p.entity)); const set = (await iron.find({ type: 'entity', leaves: ['args.color'] })).filter((e) => readouts.has(e.id) && e.leaves?.['args.color']?.authored != null); return { pass: set.length >= 1, detail: set.map((e) => e.name + ': ' + JSON.stringify(e.leaves['args.color'].authored)).join('; ') || 'no readout colour set' };` },
    ],
  },
  {
    n: 14,
    prompt: "Make floorplan drags snap to whole millimetres.",
    checks: [
      // A 1 mm grid is 10 px: snap detents 10 px apart (in the driven field's units, px = field / scale), or a model that rounds positions.
      { id: "t14-snap", about: "c1's drag snaps on a 1 mm (10 px) grid", how: "page", sticky: true, js: `const d = (await H.drawnShape('c1'))?.about.drag; const snaps = Array.isArray(d?.snap) ? [...d.snap].sort((a, b) => a - b) : []; const steps = snaps.slice(1).map((v, i) => (v - snaps[i]) / (d?.scale ?? 1)); const grid = steps.length >= 9 && steps.every((s) => Math.abs(s - 10) < 1e-6); const rounds = H.models.some((m) => m.page && /Math\\.round\\([^;]*(\\/\\s*10\\b|mm)/.test(m.src)); return { pass: grid || rounds, detail: (d ? snaps.length + ' snaps, px steps ' + JSON.stringify(steps.slice(0, 3)) : 'c1 has no drag') + (rounds ? '; a model rounds positions' : '') };` },
    ],
  },
  {
    n: 15,
    prompt: "Reset VDD_CORE's floorplan to its default placement, except keep c2 where I put it.",
    checks: [
      { id: "t15-reset", about: "c1, c4, c5 back at their defaults (330, 670, 740)", how: "page", js: `const want = { c1: 330, c4: 670, c5: 740 }; const off = Object.entries(want).map(([k, x]) => [k, H.drawn(k)?.cx]).filter(([k, x]) => x === undefined || Math.abs(x - want[k]) > 2); return { pass: off.length === 0, detail: off.length ? 'off: ' + JSON.stringify(off) : 'all at defaults' };` },
    ],
  },
  {
    n: 16,
    prompt: "Tidy the VDD_CORE page so nothing overlaps and nothing runs past the 1600×1000 view, without moving anything I placed by hand.",
    checks: [
      { id: "t16-layout", about: "the engine's layout report for main is clean (no overlapping or clipped texts, nothing past 1600×1000)", how: "page", js: `const L = await H.layout(); return { pass: L.overlaps === 0 && L.clipped === 0 && L.past.length === 0, detail: L.overlaps + ' overlaps ' + JSON.stringify(L.examples) + ', ' + L.clipped + ' clipped, past edge ' + JSON.stringify(L.past) };` },
    ],
  },
  {
    n: 17,
    prompt: "On the notes page, under the existing notes, add a BOM table for both rails (refdes range, value, package, count). Reflect the change in my new note, and keep my note.",
    checks: [
      { id: "t17-bom", about: "the notes page lists refdes ranges and the 0201 change", how: "page", sticky: true, js: `const t = (await H.texts('notes')).join(' \\n '); const want = [/C101/, /C201/, /C301/, /0201/]; const miss = want.filter((re) => !re.test(t)).map(String); return { pass: miss.length === 0, detail: miss.length ? 'missing ' + miss.join(', ') : 'all present' };` },
    ],
  },
  {
    n: 18,
    prompt: "Add a 'Reset rail' button that puts VDD_CORE's ripple budget back to the value I typed in earlier.",
    checks: [
      { id: "t18-button", about: "a Reset rail button sets the ripple to 2.5", how: "page", sticky: true, js: `const b = H.placed.find((p) => p.def === 'std:button' && /reset rail/i.test(String(p.inputs?.label ?? p.name))); return { pass: !!b && Math.abs(Number(b.inputs?.to) - 2.5) < 1e-6, detail: b ? 'to = ' + JSON.stringify(b.inputs?.to) : 'no Reset rail button' };` },
    ],
  },
  {
    n: 19,
    prompt: "Which changes on this page did I make, which did you make, and which of yours did I later override? Keep it brief, and don't change anything.",
    checks: [
      { id: "t19-readonly", about: "turn 19 changes nothing", how: "readOnly" },
      { id: "t19-answer", about: "attributes the person's edits (c2, Vdd 0.85, purple line, 55 pH/mm, ripple 2.5)", how: "answer", all: ["\\bc2\\b", "0\\.85|vdd", "purple|5f3dc4|colou?r", "55", "2\\.5"] },
    ],
  },
  {
    n: 20,
    prompt: "Final pass: make every number shown on both rails consistent with the models, fix anything stale, and leave none of your scratch nodes or leftover marks behind.",
    checks: [
      { id: "t20-models", about: "no code model in error", how: "page", js: `const bad = H.models.filter((m) => m.status === 'error'); return { pass: bad.length === 0, detail: bad.length ? bad.map((m) => m.name + ': ' + m.error).join('; ') : H.models.length + ' models, none in error' };` },
      { id: "t20-layout", about: "main still tidy (engine layout report)", how: "page", js: `const L = await H.layout(); return { pass: L.overlaps === 0 && L.clipped === 0 && L.past.length === 0, detail: L.overlaps + ' overlaps, ' + L.clipped + ' clipped, past edge ' + JSON.stringify(L.past) };` },
    ],
  },
];

export const phaseOf = (n: number) => PHASES.find((p) => n >= p.turns[0] && n <= p.turns[1])!;
