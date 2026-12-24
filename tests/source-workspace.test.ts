// AF-48 step 2: the source workspace. Bounded listing, numbered reads, search with context,
// and guarded edits across models and properties through one transaction, bound to one document.
import { describe, expect, test } from 'bun:test';
import { makeCodeTools, type CodeHost } from '../src-ui/model/code-tools';
import { checkEdits, readLines, search, sourceRev, MAX_READ_LINES, type SourceEntry } from '../src-ui/model/source-workspace';

const entry = (id: string, source: string, more: Partial<SourceEntry> = {}): SourceEntry =>
  ({ id, name: id, kind: 'model', owner: { kind: 'page', composition: '#1' }, editable: true, source, ...more });

describe('source workspace helpers', () => {
  test('revisions match the Rust planner (edit::source_rev)', () => {
    expect(sourceRev('')).toBe('0-811c9dc5');
    expect(sourceRev('a')).toBe('1-e40c292c');
    expect(sourceRev('const scale = 2; // é')).toBe('m-dd4ef39a');
  });

  test('reads are numbered and bounded', () => {
    const source = Array.from({ length: 500 }, (_, i) => `line ${i + 1}`).join('\n');
    const first = readLines(source);
    expect([first.from, first.to, first.lines, first.more]).toEqual([1, MAX_READ_LINES, 500, true]);
    expect(first.text.split('\n')[0]).toBe('   1 | line 1');
    const around = readLines(source, { around: 250 });
    expect([around.from, around.to]).toEqual([230, 270]);
    expect(around.text).toContain('>250 | line 250');
    expect(readLines(source, { from: 490, to: 900 }).to).toBe(500);
    expect(readLines('x\ny', { from: 9 }).text).toBe('(the source has 2 lines)');
    expect(() => readLines(source, { from: Number.NaN })).toThrow('line number');
  });

  test('search is literal for strings, regex for RegExp, with context and a limit', () => {
    const entries = [entry('#5', 'const a = 1;\nconst scale = 2;\nreturn a;'), entry('#6', 'const scale = 30; const scale = 4;')];
    expect(() => search(entries, 'scale', { limit: NaN })).toThrow('finite');
    const dense = search([entry('#7', 'x'.repeat(10000))], /x/, { limit: 2 });
    expect([dense.matches.length, dense.total, dense.truncated]).toEqual([2, 10000, true]);
    const literal = search(entries, 'scale = ');
    expect(literal.total).toBe(3);
    expect(literal.matches.map((m) => [m.id, m.line, m.column])).toEqual([['#5', 2, 7], ['#6', 1, 7], ['#6', 1, 25]]);
    expect(literal.matches[0].text).toBe(' 1 | const a = 1;\n>2 | const scale = 2;\n 3 | return a;');
    expect(literal.matches[0].rev).toBe(sourceRev(entries[0].source));
    const re = search(entries, /scale = (\d+)/, { context: 0, limit: 2, ids: ['#6'] });
    expect(re).toMatchObject({ total: 2, truncated: false });
    expect(re.matches.map((m) => m.match)).toEqual(['scale = 30', 'scale = 4']);
    expect(search(entries, /x*/, { limit: 1 }).truncated).toBe(true);
    expect(() => search(entries, '')).toThrow('non-empty');
  });

  test('edits apply in order, with diffs, or every problem with its line', () => {
    const entries = new Map([
      ['#5', entry('#5', 'a\nconst k = 1;\nb\nconst k = 1;')],
      ['#6', entry('#6', 'x = 1')],
      ['#7', entry('#7', 'run', { kind: 'kernel', editable: false, why: '#7 is the kernel of imported std:plot: fork it' })],
    ]);
    const call = 'editModel';
    const ok = checkEdits([
      { kind: 'edit', id: '#6', old: 'x = 1', new: 'x = 2', call },
      { kind: 'edit', id: '#6', old: 'x = 2', new: 'x = 3\ny = 4', call },
    ], entries);
    expect(ok).toEqual({ diffs: [{ id: '#6', name: '#6', rev: sourceRev('x = 3\ny = 4'), diff: '@@ line 1\n- x = 1\n+ x = 2\n@@ line 1\n- x = 2\n+ x = 3\n+ y = 4' }] });
    const bad = checkEdits([
      { kind: 'edit', id: '#5', old: 'const k = 1;', new: 'const k = 2;', call: 'editModel #5' },
      { kind: 'edit', id: '#6', old: 'x = 9', new: 'x', call: 'editModel #6' },
      { kind: 'edit', id: '#6', old: 'x = 1', new: 'x', rev: 'stale', call: 'editModel #6' },
      { kind: 'edit', id: '#7', old: 'run', new: 'go', call: 'editModel #7' },
      { kind: 'edit', id: '#9', old: 'a', new: 'b', call: 'editModel #9' },
    ], entries) as { errors: string[] };
    expect(bad.errors).toHaveLength(5);
    expect(bad.errors[0]).toContain('more than once (lines 2 and 4)');
    expect(bad.errors[1]).toContain('not found in #6');
    expect(bad.errors[2]).toContain('changed since it was read (rev stale');
    expect(bad.errors[3]).toContain('fork');
    expect(bad.errors[4]).toContain('#9 is not a code model');
  });
});

// ---- Through the SDK, against a fake engine that plans `editModel` and `sourceRev` as Rust does ----

interface Model { id: string; name: string; parent: string; page: string | null; source: string }
function engine() {
  let instance = 'i1';
  let life = new AbortController();
  let version = 10;
  const models = new Map<string, Model>([
    ['#5', { id: '#5', name: 'Bar 1', parent: '#1', page: '#1', source: 'function run({ n }) {\n  const scale = 1;\n  return { data: { w: scale * n } };\n}' }],
    ['#6', { id: '#6', name: 'Bar 2', parent: '#1', page: '#1', source: 'function run({ n }) {\n  const scale = 2;\n  return { data: { w: scale * n } };\n}' }],
    ['#9', { id: '#9', name: 'kernel', parent: '#8', page: null, source: 'function run() { return {}; }' }],
  ]);
  const params = new Map([['#3', 5]]);
  const applied: any[] = [];
  /** Plan intents as `edit::plan_intents`: guards check the source before the transaction. */
  function plan(intents: any[]) {
    const next = new Map([...models].map(([id, m]) => [id, m.source]));
    for (const [op, it] of intents.entries()) {
      if (it.op === 'sourceRev') {
        if (sourceRev(models.get(it.id)!.source) !== it.rev) return { error: { op, message: `${it.id}: source changed since it was read` } };
      } else if (it.op === 'editModel') {
        const text = next.get(it.id)!;
        const at = text.indexOf(it.old);
        if (at < 0 || text.indexOf(it.old, at + 1) >= 0) return { error: { op, message: `${it.id}: expected a nonempty, changed source match; reread the model` } };
        next.set(it.id, text.slice(0, at) + it.new + text.slice(at + it.old.length));
      }
    }
    return { next };
  }
  const host: CodeHost = {
    documentSignal: () => life.signal,
    view: async () => '',
    command: (async (c: any) => {
      switch (c.op) {
        case 'version': return { version, instance, scope: 's' };
        case 'doc_tree': {
          const q = JSON.parse(c.query_json);
          expect(q.depth).toBe(0);
          const m = models.get(q.scope)!;
          return { version, nodes: [{ id: m.id, name: m.name, type: 'code_model',
            leaves: { 'query.source': { authored: m.source }, 'query.model': { resolved: 'code:js' } } }] };
        }
        case 'doc_find': {
          const q = JSON.parse(c.query_json);
          const nodes = q.types?.includes('code_model') ? [
            { id: '#7', type: 'definition', name: 'Gauge', parent: '#0', childCount: 1, derivedCount: 0, leaves: {} },
            { id: '#8', type: 'template', name: '', parent: '#7', childCount: 1, derivedCount: 0, leaves: {} },
            ...[...models.values()].map((m) => ({ id: m.id, type: 'code_model', name: m.name, parent: m.parent, page: m.page, childCount: 0, derivedCount: 0,
              leaves: { 'query.source': { authored: m.source, resolved: m.source }, 'query.model': { authored: 'code:js', resolved: 'code:js' } } })),
          ] : [];
          return { version, nodes, truncated: false, total: nodes.length };
        }
        case 'model_status': return { done: true, seq: 1, models: c.nodes.map((id: string) => ({ id, busy: false, published: 1, status: 'ready', sceneItems: 0, dataKeys: ['w'] })) };
        case 'tokens': return { tokens: [] };
        case 'tx_apply': {
          if (c.instance !== instance) return { ok: false, error: 'the document was replaced', version };
          const r = plan(c.request.intents);
          if (r.error) return { ok: false, errors: [r.error], version };
          for (const [id, source] of r.next!) models.get(id)!.source = source;
          for (const it of c.request.intents) {
            if (it.op === 'set' && 'let.value' in it.props) params.set(it.id, it.props['let.value']);
            if (it.op === 'set' && typeof it.props.source === 'string') models.get(it.id)!.source = it.props.source;
          }
          applied.push(c.request);
          return { ok: true, version: ++version, layout_pages: {}, aliases: {}, models: ['#5', '#6'] };
        }
        case 'spatial_query': return [];
        case 'scene_views': return [];
        default: return { version, nodes: [], truncated: false, total: 0 };
      }
    }) as CodeHost['command'],
    subscribe: (_, value) => { value({ done: true, seq: 1, models: [] } as any); return () => {}; },
    picture: async () => { throw new Error('no pictures'); },
    preview: async () => ({ ok: true, version }),
    selection: () => [],
  };
  return {
    host, models, params, applied,
    /** A peer (the person, another script) edits a source: a new version of the same document. */
    peerEdit(id: string, old: string, replacement: string) { const m = models.get(id)!; m.source = m.source.replace(old, replacement); version++; },
    replace() { instance = 'i2'; version = 1; life.abort(new Error('replaced')); life = new AbortController(); },
  };
}

describe('iron.source in a script', () => {
  test('list names owners and editability; read and search are bounded and carry revisions', async () => {
    const e = engine();
    const tools = makeCodeTools(e.host);
    const r = await tools.run(`
      const list = await iron.source.list();
      const read = await iron.source.read('#6', { around: 2 });
      const found = await iron.source.search('const scale', { context: 0 });
      return { list, read, found };`);
    expect(r.ok).toBe(true);
    const { list, read, found } = r.returned as any;
    expect(list.version).toBe(10);
    const first = await tools.source.list({ limit: 1 });
    expect(first).toMatchObject({ total: 3, next: 1 });
    expect(first.sources).toHaveLength(1);
    expect((await tools.source.list({ offset: first.next })).sources.map(s => s.id)).toEqual(['#6', '#9']);
    expect(list.sources.map((s: any) => [s.id, s.kind, s.editable, s.status ?? null])).toEqual([['#5', 'model', true, 'ready'], ['#6', 'model', true, 'ready'], ['#9', 'kernel', true, null]]);
    expect(list.sources[2].owner).toEqual({ kind: 'definition', definition: '#7', name: 'Gauge' });
    expect(read).toMatchObject({ id: '#6', rev: sourceRev(e.models.get('#6')!.source), lines: 4, from: 1, to: 4 });
    expect(read.text).toContain('>2 |   const scale = 2;');
    expect(found.matches.map((m: any) => [m.id, m.line, m.text])).toEqual([['#5', 2, '>2 |   const scale = 1;'], ['#6', 2, '>2 |   const scale = 2;']]);
  });

  test('two models and a param change in one commit with diffs; a peer edit between read and commit refuses the whole batch', async () => {
    const e = engine();
    const tools = makeCodeTools(e.host);
    const batch = `
      const { matches } = await iron.source.search(/const scale = \\d+/);
      if (typeof peer === "function") peer();
      const tx = await iron.tx();
      for (const m of matches) tx.editModel(m.id, m.match, m.match + '0', { rev: m.rev });
      tx.setParam('#3', 7);
      return await tx.commit('Scale both bars');`;
    // The peer changes #6 after the agent's search: the local check names it and nothing is sent.
    (globalThis as any).peer = () => e.peerEdit('#6', 'return {', 'return /* peer */ {');
    const refused = (await tools.run(batch)).returned as any;
    delete (globalThis as any).peer;
    expect(refused.ok).toBe(false);
    expect(refused.errors.join('\n')).toContain('#6 changed since it was read');
    expect(e.applied).toEqual([]);
    expect(e.params.get('#3')).toBe(5);
    expect(e.models.get('#5')!.source).toContain('scale = 1;');
    // Rerun from a fresh read: one transaction, guards first, the peer's edit kept.
    const done = (await tools.run(batch)).returned as any;
    expect(done.ok).toBe(true);
    expect(e.applied).toHaveLength(1);
    expect(e.applied[0].intents.map((i: any) => i.op)).toEqual(['sourceRev', 'editModel', 'sourceRev', 'editModel', 'set']);
    expect(done.sources.map((s: any) => [s.id, s.diff])).toEqual([
      ['#5', '@@ line 2\n-   const scale = 1;\n+   const scale = 10;'],
      ['#6', '@@ line 2\n-   const scale = 2;\n+   const scale = 20;'],
    ]);
    expect(e.models.get('#6')!.source).toContain('const scale = 20;\n  return /* peer */ {');
    expect(e.params.get('#3')).toBe(7);
  });

  test('the planner guard holds when the peer edit lands after the local check', async () => {
    const e = engine();
    const rev = sourceRev(e.models.get('#5')!.source);
    // Simulate the race: the peer edits between the SDK's check and tx_apply.
    const command = e.host.command;
    e.host.command = (async (c: any) => {
      if (c.op === 'tx_apply') e.peerEdit('#5', 'return {', 'return /* late */ {');
      return command(c);
    }) as CodeHost['command'];
    const r = await makeCodeTools(e.host).run(`
      const tx = await iron.tx();
      tx.editModel('#5', 'scale = 1', 'scale = 9', { rev: ${JSON.stringify(rev)} });
      tx.setParam('#3', 8);
      return await tx.commit('late peer');`);
    const answer = r.returned as any;
    expect(answer.ok).toBe(false);
    expect(answer.errors[0]).toContain('editModel #5: #5: source changed since it was read');
    expect(e.models.get('#5')!.source).toContain('scale = 1;');
    expect(e.params.get('#3')).toBe(5);
  });

  test('a replaced document cannot receive an edit built from the old one', async () => {
    const e = engine();
    (globalThis as any).replaceDoc = async () => e.replace();
    const again = await makeCodeTools(e.host).run(`
      const { matches } = await iron.source.search('scale = 1');
      const tx = await iron.tx();
      tx.editModel(matches[0].id, 'scale = 1', 'scale = 5', { rev: matches[0].rev });
      await replaceDoc();
      return await tx.commit('after replacement');`);
    delete (globalThis as any).replaceDoc;
    expect(again.ok).toBe(false);
    expect(again.error).toContain('DocumentReplaced');
    expect(e.applied).toEqual([]);
    expect(e.models.get('#5')!.source).toContain('scale = 1;');
  });

  test('a guarded replacement needs a source and a fresh revision', async () => {
    const e = engine();
    const tools = makeCodeTools(e.host);
    const bad = await tools.run(`const tx = await iron.tx(); tx.setCodeModel('#5', { rev: 'x' });`);
    expect(bad.error).toContain('rev guards a source replacement');
    const stale = (await tools.run(`const tx = await iron.tx(); tx.setCodeModel('#5', { source: 'new', rev: '0-0' }); return await tx.commit();`)).returned as any;
    expect(stale.errors[0]).toContain('#5 changed since it was read');
    const { rev } = (await tools.source.read('#5'));
    const ok = (await tools.run(`const tx = await iron.tx(); tx.setCodeModel('#5', { source: 'new', rev: ${JSON.stringify(rev)} }); return await tx.commit();`)).returned as any;
    expect(ok.ok).toBe(true);
    expect(ok.sources[0].diff).toBe('@@ replaced: 4 → 1 lines');
    expect(e.models.get('#5')!.source).toBe('new');
  });
});
