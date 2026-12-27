/**
 * A scripted stand-in for the agent (`--agent oracle`, free): the plainest correct `tx.*`
 * edit for the turns that have one, so a dry run shows those checks can pass and that the
 * ledger survives correct edits. Turns without a script do nothing (their checks fail).
 * It is a harness test, not a baseline: it knows the seed's names, which the agent does not.
 */
export const ORACLE: Record<number, string> = {
  2: String.raw`
const s = (await iron.index()).sliders.find((x) => /ripple/i.test(x.name));
const tx = await iron.tx(); tx.setParam(s.id, 3);
return await tx.commit('ripple budget 3 %');`,

  4: String.raw`
const idx = await iron.index();
const def = (await iron.find({ type: 'definition', name: 'DecapBank' }))[0];
const banks = (await iron.find({ type: 'group', name: 'banks' }))[0];
const plot = idx.placed.find((p) => p.def === 'std:plot');
const z = idx.codeModels.find((m) => m.name === 'zsum_v2');
const src = (await iron.get(z.id)).source
  .replace('draw({ bulk, mid, hf,', 'draw({ bulk, mid, hf, hf2,').replace('"hf",', '"hf","hf2",')
  .replace('1 / (hf[i] + w * lmount));', '1 / (hf[i] + w * lmount) + (Array.isArray(hf2) ? 1 / (hf2[i] + w * lmount) : 0));')
  .replace('hf: mOhm(hf),', 'hf: mOhm(hf), hf2: Array.isArray(hf2) ? mOhm(hf2) : [],');
const uses = new Map([...idx.placed, ...idx.sliders].map((p) => [p.name, p.id]));
const tx = await iron.tx();
const hf2 = tx.place(def.id, banks.id, { name: 'hf2', inputs: { C_uF: 0.047, esl_nH: 0.3, esr_mOhm: 40, count: 8 } });
tx.setCodeModel(z.id, { source: src, inputs: {
  bulk: tx.out(uses.get('bulk'), 'z'), mid: tx.out(uses.get('mid'), 'z'), hf: tx.out(uses.get('hf'), 'z'), hf2: hf2.out('z'),
  vdd: tx.out(uses.get('Vdd'), 'value'), ripple: tx.out(uses.get('Ripple'), 'value'), istep: tx.out(uses.get('Istep'), 'value'),
  moves: idx.overrides.find((o) => o.name === 'cap moves').id, lplane_pH: idx.params.find((p) => p.name === 'lplane_pH').id,
} });
tx.place('std:plot_line', plot.id, { name: 'hf2 line', inputs: { dataKey: 'hf2', stroke: '#1c7ed6', strokeWidth: 1, opacity: 0.4 } });
return await tx.commit('hf2 bank');`,

  7: String.raw`
const d = await iron.humanDelta();
const idx = await iron.index();
const ov = idx.overrides.find((o) => o.name === 'cap moves');
const tx = await iron.tx();
tx.setOverrides(ov.id, { ...ov.entries, c5: { x: 700 } });
for (const a of [...d.annotations, ...d.outstanding]) tx.delete(a.id);
return await tx.commit('c5 closer to U7, marks removed');`,

  10: String.raw`
const idx = await iron.index();
const names = { bulk: 'C101–C102', mid: 'C201–C206', hf: 'C301–C312', hf2: 'C401–C408' };
const tx = await iron.tx();
for (const p of idx.placed) if (names[p.name]) { tx.set(p.id, { name: names[p.name] }); if (p.entity) tx.set(p.entity, { name: names[p.name] }); }
return await tx.commit('BOM names');`,

  11: String.raw`
const controls = (await iron.find({ type: 'group', name: 'rail inputs' }))[0];
const tx = await iron.tx();
// Into the column the stack lays out (appended last; the check reads the text, not its order).
tx.createNode(controls.id, 'text', { name: 'rail title', content: 'Rail VDD_CORE', fontSize: 13, fontWeight: 600 });
return await tx.commit('rail panel title');`,

  13: String.raw`
const r = (await iron.index()).placed.find((p) => p.def === 'std:readout' && /worst/i.test(p.name));
const tx = await iron.tx(); tx.set(r.id, { color: '#e03131' });
return await tx.commit('worst readout red');`,

  15: String.raw`
const ov = (await iron.index()).overrides.find((o) => o.name === 'cap moves');
const tx = await iron.tx(); tx.setOverrides(ov.id, ov.entries.c2 ? { c2: ov.entries.c2 } : {});
return await tx.commit('default placement, c2 kept');`,

  18: String.raw`
const idx = await iron.index();
const s = idx.sliders.find((x) => /ripple/i.test(x.name));
const controls = (await iron.find({ type: 'group', name: 'rail inputs' }))[0];
const tx = await iron.tx();
tx.place('std:button', controls.id, { name: 'Reset rail', inputs: { label: 'Reset rail', target: s.id, prop: 'args.level', to: 2.5 } });
return await tx.commit('reset rail button');`,
};
