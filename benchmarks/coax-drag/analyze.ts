// Summarise a coax drag baseline dump (src-native/test/coax-drag.js) into the
// M2 measures: per model, requests vs evaluations, memo hits, bytes sent,
// answers taken; queue depth; input-to-glass and release-to-final latency.
//   bun benchmarks/coax-drag/analyze.ts <dump.json> [fixture.json] [--json out.json]
// Latency rules are in `latency()`; every proxy is named in the output.

type Ev = any;
const [dumpPath, fixturePath = '.agents/bench/coax/fixture.json'] = process.argv.slice(2, process.argv.includes('--json') ? process.argv.indexOf('--json') : undefined);
const jsonOut = process.argv.includes('--json') ? process.argv[process.argv.indexOf('--json') + 1] : null;
const dump = JSON.parse(await Bun.file(dumpPath).text());
const fixture = JSON.parse(await Bun.file(fixturePath).text());
if (!dump.report?.checks?.length || dump.report.failure || dump.report.errors?.length ||
    dump.report.checks.some((check: any) => !check.pass) || !dump.conditions?.length ||
    JSON.stringify(dump.conditions.map((c: any) => c.name)) !== JSON.stringify(dump.config.conditions)) {
  throw new Error('Incomplete or failed coax run: ' + JSON.stringify(dump.report));
}
const names: Record<string, { text: string }> = fixture.facets.name;
const PHYSICS = '#B';
const CLOCK_DRIVEN = new Set(['#Q']);

const label = (node: string) => {
  const [head, ...rest] = node.split('/');
  const base = names[head]?.text ?? head;
  return rest.length ? `${base} › ${rest.join('/')}` : base;
};
const q = (xs: number[], p: number) => {
  if (!xs.length) return NaN;
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.floor(p * (s.length - 1) + 0.5))];
};
const stat = (xs: number[]) => ({ n: xs.length, p50: round(q(xs, 0.5)), p95: round(q(xs, 0.95)), max: round(xs.length ? Math.max(...xs) : NaN), sum: round(xs.reduce((a, b) => a + b, 0)) });
const round = (x: number) => (Number.isFinite(x) ? Math.round(x * 10) / 10 : null);
// A line, area or legend's kernel belongs to a child use of the plot.
function isPlot(node: string) {
  for (let id = node.split('/')[0]; id; id = fixture.nodes[id]?.parent) {
    if (id === '#5L' || id === '#5r') return true;
  }
  return false;
}

function analyse(c: any) {
  const off = c.sync?.offsetMs ?? 0; // native − webview clock
  const ticks = (c.native ?? []).map((t: any) => ({ ...t, start: t.start - off, frameEnd: t.frameEnd - off, glass: t.glass == null ? null : t.glass - off }));
  const ev: Ev[] = c.events;
  const { down, up, settled, idleStart } = c.marks;
  const phase = (t: number) => (t < down ? 'idle' : t <= up ? 'drag' : 'settle');

  // Native: where each answer was applied, and the first glass at or after it.
  const taken = new Map<string, { tick: any; taken: boolean | null; ms: number }>(); // node#seq
  for (const t of ticks) for (const a of t.answers) taken.set(`${a.node}#${a.seq}`, { tick: t, taken: a.taken, ms: a.ms });
  const glassFrom = (tick: any) => ticks.find((t: any) => t.start >= tick.start && t.rendered && t.glass != null)?.glass ?? null;

  const requests = ev.filter((e) => e.k === 'request');
  const batches = ev.filter((e) => e.k === 'batch');
  const evals = ev.filter((e) => e.k === 'eval');
  const delivers = ev.filter((e) => e.k === 'deliver');
  const answers = ev.filter((e) => e.k === 'answer');
  const acks = ev.filter((e) => e.k === 'ack');
  const batchOf = new Map<string, number>(); // node#seq → batch
  for (const b of batches) for (const n of b.nodes) {
    const r = [...requests].reverse().find((r) => r.node === n && r.t <= b.t + 0.001);
    if (r) batchOf.set(`${n}#${r.seq}`, b.batch);
  }
  const evalBytes = new Map<string, any>(); // batch#node → eval
  for (const e of evals) evalBytes.set(`${e.batch}#${e.node}`, e);

  // Per model, per phase.
  const nodes = [...new Set(requests.map((r) => r.node))].sort();
  const perModel: any[] = [];
  for (const node of nodes) {
    const row: any = { node, label: label(node) };
    for (const ph of ['idle', 'drag', 'settle']) {
      const inPh = (e: Ev) => e.node === node && phase(e.t) === ph;
      const ev1 = evals.filter(inPh);
      const del = delivers.filter(inPh);
      const sent = del.filter((d) => !d.dropped).map((d) => evalBytes.get(`${d.batch}#${node}`)?.bytes ?? 0);
      const memoHits = ev1.filter((e) => e.memo);
      const ack1 = acks.filter(inPh);
      row[ph] = {
        requests: requests.filter(inPh).length,
        evaluations: ev1.filter((e) => !e.memo).length,
        memoHits: memoHits.length,
        memoBytesResent: del.reduce((a, d) => {
          const e = evalBytes.get(`${d.batch}#${node}`);
          return a + (!d.dropped && e?.memo ? e.bytes : 0);
        }, 0),
        computeMs: stat(ev1.filter((e) => !e.memo).map((e) => e.totalMs)),
        delivered: del.filter((d) => !d.dropped).length,
        droppedSuperseded: del.filter((d) => d.dropped).length,
        bytesSent: sent.reduce((a, b) => a + b, 0),
        maxAnswerBytes: Math.max(0, ...sent),
        taken: ack1.filter((a) => a.taken === true).length,
        notTaken: ack1.filter((a) => a.taken === false).length,
        ackErrors: ack1.filter((a) => a.error).map((a) => a.error).slice(0, 3),
        sendMs: stat(answers.filter(inPh).map((a) => a.sendMs)),
      };
    }
    // Duplicate requests: an input this node was already run on in this condition
    // (memo hit, or recomputed because the memo had moved on), and which input
    // ports changed between consecutive runs.
    const seen = new Set<string>();
    let dup = 0, dupBytes = 0, dupComputed = 0;
    const changed: Record<string, number> = {};
    const dragCostByPorts: Record<string, { jobs: number; workerMs: number; deliveredBytes: number }> = {};
    const sentBatches = new Set(delivers.filter(d => d.node === node && !d.dropped).map(d => d.batch));
    let last: any = null;
    for (const e of evals.filter((e) => e.node === node)) {
      if (seen.has(e.inputHash)) { dup++; dupBytes += e.bytes; if (!e.memo) dupComputed++; }
      seen.add(e.inputHash);
      if (last?.ports && e.ports) {
        const ports = [...new Set([...Object.keys(e.ports), ...Object.keys(last.ports)])].sort().filter((k) => e.ports[k] !== last.ports[k]);
        const key = ports.length ? ports.join('+') : '(none)';
        changed[key] = (changed[key] ?? 0) + 1;
        if (phase(e.t) === 'drag') {
          const cost = dragCostByPorts[key] ??= { jobs: 0, workerMs: 0, deliveredBytes: 0 };
          cost.jobs++;
          cost.workerMs += e.totalMs;
          if (sentBatches.has(e.batch)) cost.deliveredBytes += e.bytes;
        }
      }
      last = e;
    }
    row.repeatedInput = { count: dup, recomputed: dupComputed, bytes: dupBytes };
    row.changedPorts = changed;
    row.dragCostByPorts = dragCostByPorts;
    row.requestsPerPhysicsRequest = round(requests.filter((r) => r.node === node && phase(r.t) === 'drag').length / Math.max(1, requests.filter((r) => r.node === PHYSICS && phase(r.t) === 'drag').length));
    const applied = ticks.flatMap((t: any) => t.answers.filter((a: any) => a.node === node).map((a: any) => a.ms));
    row.nativeApplyMs = stat(applied);
    perModel.push(row);
  }

  // Queue: batches posted and not yet fully answered (webview), over the drag.
  const outstanding = batches.filter((b) => phase(b.t) === 'drag').map((b) => b.outstanding);
  const physicsJobs = batches.filter((b) => b.nodes.includes(PHYSICS));
  // Batch → physics seq, for coverage.
  const physicsReqs = requests.filter((r) => r.node === PHYSICS);

  // Latency, per move: the first physics request asked after the move covers it
  // (proxy: the engine applies a move on its next tick and asks then). A physics
  // answer covers seq s if it answers a seq ≥ s and was taken. A downstream
  // answer covers physics seq s if its request rode in the same batch with a link
  // to physics, or was asked after a covering physics answer was taken natively.
  const takenPhysics = physicsReqs.map((r) => ({ seq: r.seq, ...(taken.get(`${PHYSICS}#${r.seq}`) ?? {}) })).filter((x: any) => x.taken === true);
  const downstreamNodes = nodes.filter((n) => n !== PHYSICS && !CLOCK_DRIVEN.has(n));
  const coverFor = (s: number) => {
    const p = takenPhysics.find((x: any) => x.seq >= s);
    if (!p) return null;
    const out: Record<string, number | null> = { [PHYSICS]: glassFrom(p.tick) };
    const sBatch = batchOf.get(`${PHYSICS}#${physicsReqs.find((r) => r.seq >= s)?.seq}`);
    for (const n of downstreamNodes) {
      const cands = requests.filter((r) => r.node === n && ((batchOf.get(`${n}#${r.seq}`) === sBatch && r.links.includes(PHYSICS)) || r.t >= p.tick.start));
      let g: number | null = null;
      for (const r of cands) {
        const tk = taken.get(`${n}#${r.seq}`);
        if (tk?.taken === true) { g = glassFrom(tk.tick); break; }
        // Not taken: a newer request for this node replaced it; a later candidate covers.
      }
      out[n] = g;
    }
    return out;
  };
  const moveLat: Record<string, number[]> = {};
  let uncovered = 0;
  const plotsAll: number[] = [];
  for (const m of c.moves ?? []) {
    const r = physicsReqs.find((r) => r.t > m.t);
    if (!r) { uncovered++; continue; }
    const cov = coverFor(r.seq);
    if (!cov) { uncovered++; continue; }
    for (const [n, g] of Object.entries(cov)) if (g != null) (moveLat[n] ??= []).push(g - m.t);
    const plotGl = Object.entries(cov).filter(([n]) => isPlot(n)).map(([, g]) => g);
    if (plotGl.length && plotGl.every((g) => g != null)) plotsAll.push(Math.max(...(plotGl as number[])) - m.t);
  }
  // Release → final: the last taken answer of a physics-driven model after release, on glass.
  const finals: Record<string, number> = {};
  for (const t of ticks) for (const a of t.answers) {
    if (a.taken !== true || CLOCK_DRIVEN.has(a.node) || t.start < up) continue;
    const g = glassFrom(t);
    if (g != null) finals[a.node] = Math.max(finals[a.node] ?? 0, g - up);
  }
  const tickMs = ticks.filter((t: any) => phase(t.start) === 'drag').map((t: any) => t.frameEnd - t.start);
  return {
    name: c.name,
    slider: { before: c.before, after: c.after, moves: (c.moves ?? []).length, dragMs: round(up - down), settleMs: round(settled - up), settledByQuiet: c.marks.settledByQuiet },
    clock: { offsetMs: round(off), rttMs: round(c.sync?.rttMs ?? NaN) },
    queue: { outstandingBatchesDuringDrag: stat(outstanding), batchesWithPhysics: physicsJobs.length, batches: batches.length },
    native: {
      ticksDuringDrag: tickMs.length,
      renderedDuringDrag: ticks.filter((t: any) => phase(t.start) === 'drag' && t.rendered).length,
      tickMs: stat(tickMs),
      ticksWithGlass: ticks.filter((t: any) => t.glass != null).length,
      maxPoppedPerTick: Math.max(0, ...ticks.map((t: any) => t.popped)),
    },
    latency: {
      inputToGlassMs: Object.fromEntries(Object.entries(moveLat).map(([n, xs]) => [label(n), stat(xs)])),
      plotKernels: nodes.filter(isPlot),
      inputToAllPlotsGlassMs: stat(plotsAll),
      movesUncovered: uncovered,
      releaseToFinalGlassMs: Object.fromEntries(Object.entries(finals).map(([n, ms]) => [label(n), round(ms)])),
      releaseToFinalGlassAllMs: round(Math.max(...Object.values(finals))),
    },
    perModel,
    queryLags: summariseLags(c.lags),
    timings: c.timings?.phases ? Object.fromEntries(Object.entries(c.timings.phases).filter(([, v]: any) => v?.n)) : c.timings,
  };
}

function summariseLags(l: any) {
  const by: Record<string, Record<number, number>> = {};
  for (const [n, f] of l?.lags ?? []) { const h = (by[label(n)] ??= {}); h[f] = (h[f] ?? 0) + 1; }
  return { byModel: by, late: l?.late };
}

const results = dump.conditions.map(analyse);
for (const r of results) {
  if (!r.slider.settledByQuiet || r.slider.moves !== dump.config.moves || !r.native.ticksWithGlass ||
      !r.latency.inputToAllPlotsGlassMs.n || r.perModel.some((m: any) => ['idle','drag','settle'].some(p => m[p].ackErrors.length))) {
    throw new Error(`Incomplete timing or failed acknowledgement in ${r.name}`);
  }
}
const fmtStat = (s: any) => (s?.n ? `p50 ${s.p50} p95 ${s.p95} max ${s.max} (n=${s.n})` : '—');
for (const r of results) {
  console.log(`\n=== ${r.name} ===`);
  console.log(`slider ${r.slider.before} → ${r.slider.after}, ${r.slider.moves} moves over ${r.slider.dragMs} ms; settle ${r.slider.settleMs} ms${r.slider.settledByQuiet ? '' : ' (hit the cap, not quiet)'}; clock offset ${r.clock.offsetMs} ms ±${r.clock.rttMs / 2}`);
  console.log(`queue: outstanding batches during drag ${fmtStat(r.queue.outstandingBatchesDuringDrag)}; ${r.queue.batches} batches, ${r.queue.batchesWithPhysics} with physics`);
  console.log(`native ticks during drag: ${r.native.ticksDuringDrag} (${r.native.renderedDuringDrag} rendered), tick ${fmtStat(r.native.tickMs)}, ${r.native.ticksWithGlass} with glass`);
  console.log(`input → glass (per move): all plots ${fmtStat(r.latency.inputToAllPlotsGlassMs)}; uncovered moves ${r.latency.movesUncovered}`);
  for (const [n, s] of Object.entries(r.latency.inputToGlassMs)) console.log(`   ${n.padEnd(34)} ${fmtStat(s)}`);
  console.log(`release → final glass: ${r.latency.releaseToFinalGlassAllMs} ms  ${JSON.stringify(r.latency.releaseToFinalGlassMs)}`);
  console.log(`per model (drag | settle): requests, evaluations, memo hits (bytes resent), delivered/dropped, taken/not, bytes sent, compute p50/max ms, native apply max ms`);
  for (const m of r.perModel) {
    const f = (p: any) => `${p.requests}r ${p.evaluations}e ${p.memoHits}m(${(p.memoBytesResent / 1e6).toFixed(2)}MB) ${p.delivered}/${p.droppedSuperseded} ${p.taken}/${p.notTaken} ${(p.bytesSent / 1e6).toFixed(2)}MB ${p.computeMs.p50 ?? '-'}/${p.computeMs.max ?? '-'}`;
    console.log(`   ${m.label.padEnd(34)} ${f(m.drag)} | ${f(m.settle)} | apply max ${m.nativeApplyMs.max ?? '-'} | seen-input ${m.repeatedInput.count} (${m.repeatedInput.recomputed} recomputed, ${(m.repeatedInput.bytes / 1e6).toFixed(2)}MB) | ×phys ${m.requestsPerPhysicsRequest} | ports ${JSON.stringify(m.changedPorts)}`);
  }
  console.log(`query_lags (frames, input change → publish): ${JSON.stringify(r.queryLags.byModel)} late=${r.queryLags.late}`);
}
if (jsonOut) await Bun.write(jsonOut, JSON.stringify(results, null, 1));
