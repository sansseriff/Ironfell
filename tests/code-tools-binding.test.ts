// Integration recovery 4A-1 (SDK part) and 4A-3: a script run is bound to the installed
// document it began on, and keeps its own logs, pictures and the document's own history.
import { afterEach, describe, expect, test } from 'bun:test';
import { makeCodeTools, type CodeHost } from '../src-ui/model/code-tools';

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

type Box = [number, number, number, number];
type Created = { id: string; type: string; parent: string; page?: string };
/** One installed document: `instance` is new on every install, even of the same scope and version. */
interface Doc { instance: string; scope: string; version: number; writes: unknown[]; created?: Created[]; models?: string[]; bounds?: Record<string, Box> }
const doc = (instance: string, version: number, more: Partial<Doc> = {}): Doc => ({ instance, scope: 'scope-1', version, writes: [], ...more });

/** An engine whose document can be replaced, notifying the host's signal now or later. */
function engine(first: Doc) {
  let current = first;
  let life = new AbortController();
  const sent: any[] = [];
  const since: number[] = [];
  const undos: string[] = [];
  const before: Partial<Record<string, () => void | Promise<void>>> = {};
  const empty = () => ({ version: current.version, nodes: [], truncated: false, total: 0 });
  const host: CodeHost = {
    documentSignal: () => life.signal,
    view: async () => `<document instance="${current.instance}"/>`,
    command: (async (command: any) => {
      sent.push(command);
      await before[command.op]?.();
      const d = current;
      switch (command.op) {
        case 'version': return { version: d.version, instance: d.instance, scope: d.scope };
        case 'agent_undo': {
          if (command.instance !== d.instance) return { ok: false, error: 'the document was replaced' };
          undos.push(d.instance);
          return { ok: true, version: ++d.version, models: d.models ?? [] };
        }
        case 'tx_apply': {
          if (command.instance !== d.instance) return { ok: false, error: 'the document was replaced', version: d.version };
          d.writes.push(command.request);
          return { ok: true, version: ++d.version, layout_pages: {'#1': 'main'}, aliases: {}, models: d.models ?? [] };
        }
        case 'doc_changes':
          since.push(command.since);
          return { since: command.since, version: d.version, gap: false, leaves: [], created: d.created ?? [], deleted: [] };
        case 'doc_tree': {
          const scope = JSON.parse(command.query_json).scope;
          return { ...empty(), nodes: [{ id: scope, type: 'path', parent: '#2', childCount: 0, derivedCount: 0, leaves: {} }], total: 1 };
        }
        case 'spatial_query': {
          const q = command.query;
          return q.ids ? Object.fromEntries(q.ids.map((id: string) => [id, d.bounds?.[id] ?? null])) : [];
        }
        case 'scene_views': return [];
        case 'library_list': return [];
        default: return empty();
      }
    }) as CodeHost['command'],
    subscribe: (_, value) => { value({ done: true, seq: 1, models: [] }); return () => {}; },
    picture: async (source) => ({ name: source, mediaType: 'image/png', data: PNG, node: '#1' }),
    preview: async () => ({ ok: true, version: current.version, image: { name: 'preview', mediaType: 'image/png', data: PNG } }),
    selection: () => [],
  };
  return {
    host, sent, since, undos, before,
    /** Install `next`. `notify: false` models a replacement the host has not heard of yet. */
    replace(next: Doc, { notify = true } = {}) {
      current = next;
      if (notify) this.notify();
    },
    notify() { life.abort(new Error('replaced')); life = new AbortController(); },
    ops: () => sent.map((c) => c.op),
  };
}

function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>((r) => { resolve = r; });
  return { promise, resolve };
}
/** A script waits on `globalThis.gates[name]`. */
const gates = ((globalThis as any).gates = {} as Record<string, Promise<void>>);
afterEach(() => { for (const k of Object.keys(gates)) delete gates[k]; });
function gate(name: string) {
  const d = deferred();
  gates[name] = d.promise;
  return d.resolve;
}

const SET = `const tx = await iron.tx(); tx.setParam('#3', 2);`;

describe('a run writes only the document it began on (4A-1)', () => {
  test('a same-scope, same-version replacement before commit sends no write', async () => {
    const a = doc('A', 4), b = doc('B', 4);
    const e = engine(a);
    const open = gate('commit');
    const running = makeCodeTools(e.host).run(`${SET} await gates.commit; return await tx.commit();`);
    await Bun.sleep(1);
    e.replace(b);
    open();
    const r = await running;
    expect(r).toMatchObject({ ok: false, error: expect.stringMatching(/^DocumentReplaced: /) });
    expect(e.ops()).not.toContain('tx_apply');
    expect([a.writes, b.writes, b.version]).toEqual([[], [], 4]);
  });

  test('a replacement the host has not yet seen is refused by instance, and B stays unchanged', async () => {
    const a = doc('A', 4), b = doc('B', 4);
    const e = engine(a);
    const open = gate('commit');
    const running = makeCodeTools(e.host).run(`${SET} await gates.commit; return await tx.commit();`);
    await Bun.sleep(1);
    e.replace(b, { notify: false });
    open();
    const r = await running;
    expect(r).toMatchObject({ ok: true, returned: { ok: false, errors: ['the document was replaced'], version: 4 } });
    expect(e.sent.find((c) => c.op === 'tx_apply')).toMatchObject({ instance: 'A' });
    expect([a.writes, b.writes, b.version]).toEqual([[], [], 4]);
  });

  test('the run binds before its first read, so reads of the old document never reach the new one', async () => {
    const a = doc('A', 4), b = doc('B', 4);
    const e = engine(a);
    // Replaced while the transaction reads what it needs (txMeta).
    let once = false;
    e.before.doc_find = () => { if (!once) { once = true; e.replace(b); } };
    const r = await makeCodeTools(e.host).run(`${SET} return await tx.commit();`);
    expect(e.ops()[0]).toBe('version');
    expect(r).toMatchObject({ ok: false, error: expect.stringMatching(/^DocumentReplaced: /) });
    expect(e.ops()).not.toContain('tx_apply');
    expect(b.writes).toEqual([]);
  });

  test('a read the host has not seen replaced still binds the write to the first instance', async () => {
    const a = doc('A', 4), b = doc('B', 4);
    const e = engine(a);
    let once = false;
    e.before.doc_find = () => { if (!once) { once = true; e.replace(b, { notify: false }); } };
    const r = await makeCodeTools(e.host).run(`${SET} return await tx.commit();`);
    expect(r).toMatchObject({ ok: true, returned: { ok: false, errors: ['the document was replaced'] } });
    expect(b.writes).toEqual([]);
  });

  test('later reads and undo after a replacement throw without reaching the engine', async () => {
    const e = engine(doc('A', 4));
    const open = gate('read');
    const running = makeCodeTools(e.host).run(`await iron.find({ type: 'let' }); await gates.read;
      try { await iron.find({ type: 'let' }); } catch (e) { console.log(e.name); }
      try { await iron.undo(); } catch (e) { console.log(e.name); }
      try { await iron.capture('main'); } catch (e) { console.log(e.name); }`);
    await Bun.sleep(1);
    const sentBefore = e.sent.length;
    e.replace(doc('B', 4));
    open();
    const r = await running;
    expect(r).toMatchObject({ ok: true, logs: ['DocumentReplaced', 'DocumentReplaced', 'DocumentReplaced'] });
    expect([e.sent.length, e.undos]).toEqual([sentBefore, []]);
    expect(r.images).toBeUndefined();
  });

  test('a preview that resolves after a replacement attaches nothing', async () => {
    const e = engine(doc('A', 4));
    const host = { ...e.host, preview: async (r: any) => { const answer = await e.host.preview(r); e.replace(doc('B', 4)); return answer; } };
    const r = await makeCodeTools(host).run(`${SET} return await tx.preview({ composition: '#1' });`);
    expect(r).toMatchObject({ ok: false, error: expect.stringMatching(/^DocumentReplaced: /) });
    expect(r.images).toBeUndefined();
  });

  test('a successful write keeps its success when the document is replaced while it settles', async () => {
    const a = doc('A', 4), b = doc('B', 5);
    for (const notify of [true, false]) {
      const e = engine({ ...a, writes: [] });
      // Replaced after the write, while the layout report reads.
      e.before.tx_apply = () => { e.before.spatial_query = () => { e.before.spatial_query = undefined; e.replace({ ...b, writes: [] }, { notify }); }; };
      const r = await makeCodeTools(e.host).run(`${SET} return await tx.commit();`);
      expect(r).toMatchObject({ ok: true, returned: { ok: true, version: 5, stale: true, codeModels: [], timedOut: false } });
      expect(e.ops().filter((op) => op === 'tx_apply')).toHaveLength(1);
    }
  });

  test('a narrative is replaced only as it was read, also in a later run, and once', async () => {
    const e = engine(doc('A', 4));
    const host = { ...e.host, command: (async (c: any) => c.op === 'narrative_markdown' ? { ok: true, name: 'story', markdown: 'As read.' } : c.op === 'narrative_read' ? { ok: true, id: c.source === '#10' ? '#10' : '#9', name: c.source === '#10' ? 'other' : 'story', line: '#8', steps: [], changes: [] } : e.host.command(c)) as typeof e.host.command };
    const tools = makeCodeTools(host);
    await tools.run(`return (await iron.narrative('story')).markdown;`);
    const r = await tools.run(`const tx = await iron.tx(); tx.setNarrative('story', 'New.'); tx.setNarrative('#9', 'Newer.'); await tx.commit();
      const next = await iron.tx(); next.setNarrative('story', 'Newest.'); return await next.commit();`);
    expect(r).toMatchObject({ ok: true, returned: { ok: false, errors: [expect.stringMatching(/read it first/)] } });
    // Another with the same words is another text.
    expect((e.sent.find((c) => c.op === 'tx_apply') as any).request.intents.map((i: any) => i.narrative)).toEqual(['#9', '#9']);
    const both = await tools.run(`await iron.narrative('#9'); await iron.narrative('#10');
      for (const id of ['#9', '#10']) { const tx = await iron.tx(); tx.setNarrative(id, 'Other.'); await tx.commit(); }`);
    expect(both).toMatchObject({ ok: true });
    expect(e.sent.filter((c) => c.op === 'tx_apply').flatMap((c: any) => c.request.intents.map((i: any) => i.was))).toEqual(['As read.', undefined, 'As read.', 'As read.']);
  });

  test('a run reads the identity once to bind, and once to check what it committed', async () => {
    const e = engine(doc('A', 4));
    const r = await makeCodeTools(e.host).run(`${SET} return await tx.commit();`);
    expect(r).toMatchObject({ ok: true, returned: { ok: true, version: 5, observedVersion: 5 } });
    expect(r.returned).not.toHaveProperty('stale');
    expect(e.ops()[0]).toBe('version');
    expect(e.ops().filter((op) => op === 'version')).toHaveLength(2);
    expect(e.sent.find((c) => c.op === 'tx_apply')).toMatchObject({ instance: 'A' });
    // A view reads its version after the run's binding read, before the view.
    const v = engine(doc('A', 4));
    expect((await makeCodeTools(v.host).run(`return await iron.view()`)).returned).toEqual({ text: '<document instance="A"/>', version: 4 });
    expect(v.ops()).toEqual(['version', 'version']);
  });

  test('a run binds as it starts, before the script\'s first await', async () => {
    const a = doc('A', 4), b = doc('B', 4);
    const e = engine(a);
    const open = gate('start');
    const running = makeCodeTools(e.host).run(`await gates.start; ${SET} return await tx.commit();`);
    // Sent synchronously by run(), before the script has read anything.
    expect(e.ops()).toEqual(['version']);
    await Bun.sleep(1);
    // A replacement the host has not seen: the write still names A, so B is refused.
    e.replace(b, { notify: false });
    open();
    expect(await running).toMatchObject({ ok: true, returned: { ok: false, errors: ['the document was replaced'] } });
    expect(e.sent.find((c) => c.op === 'tx_apply')).toMatchObject({ instance: 'A' });
    expect(b.writes).toEqual([]);
  });

  test('undo is awaited and bound to the instance the run began on', async () => {
    const e = engine(doc('A', 4));
    expect(await makeCodeTools(e.host).run(`return await iron.undo();`)).toMatchObject({ ok: true, returned: { ok: true } });
    expect(e.sent.filter((c) => c.op === 'agent_undo')).toEqual([{ op: 'agent_undo', instance: 'A' }]);
    expect(e.undos).toEqual(['A']);

    // Called before any read and replaced unseen while the binding read is answered: the engine refuses it on B.
    const f = engine(doc('A', 4));
    f.before.version = () => { f.before.version = undefined; f.replace(doc('B', 4), { notify: false }); };
    const r = await makeCodeTools(f.host).run(`return await iron.undo();`);
    expect(r).toMatchObject({ ok: true, returned: { ok: true } });
    // The run bound to the identity it read, B; it never sees A.
    expect(f.undos).toEqual(['B']);
  });

  test('undo waits for the affected models and reports replacement without another write', async () => {
    for (const replace of [false, true]) {
      const e = engine(doc('A', 4, { models: ['#7'] }));
      const subscribed = deferred();
      let publish!: () => void;
      e.host.subscribe = (query, send) => {
        expect(query.nodes).toEqual(['#7']);
        send({ done: false, seq: 1, models: [{ id: '#7', busy: true }] } as any);
        publish = () => send({ done: true, seq: 1, models: [{ id: '#7', busy: false }] } as any);
        subscribed.resolve();
        return () => {};
      };
      const running = makeCodeTools(e.host).undo();
      await subscribed.promise;
      if (replace) e.replace(doc('B', 1));
      else publish();
      expect(await running).toEqual(replace ? { ok: true, stale: true } : { ok: true, timedOut: false });
      expect(e.undos).toEqual(['A']);
    }
  });

  test('an undo the host has not seen replaced is refused by instance', async () => {
    const e = engine(doc('A', 4));
    const open = gate('undo');
    const running = makeCodeTools(e.host).run(`await gates.undo; return await iron.undo();`);
    await Bun.sleep(1);
    e.replace(doc('B', 4), { notify: false });
    open();
    expect(await running).toMatchObject({ ok: true, returned: { ok: false, error: 'the document was replaced' } });
    expect(e.undos).toEqual([]);
  });

  test('a peer edit while a commit settles keeps its feedback, labelled with the version observed', async () => {
    const a = doc('A', 4, { models: ['#7'] });
    const e = engine(a);
    const settled = { done: true, seq: 2, models: [{ id: '#7', status: 'ready', busy: false, published: 2 }] };
    const host: CodeHost = { ...e.host, subscribe: (_, value) => { value(settled as any); return () => {}; } };
    // After the write, while the layout report reads, the person edits A twice.
    e.before.tx_apply = () => { e.before.spatial_query = () => { e.before.spatial_query = undefined; a.version += 2; }; };
    const r = await makeCodeTools(host).run(`${SET} return await tx.commit();`);
    expect(r).toMatchObject({ ok: true, returned: { ok: true, version: 5, observedVersion: 7, timedOut: false, codeModels: settled.models } });
    expect(r.returned).not.toHaveProperty('stale');
    expect(e.ops().filter((op) => op === 'tx_apply')).toHaveLength(1);
  });

  test('two concurrent scripts across a replacement each write only their own document', async () => {
    const a = doc('A', 4), b = doc('B', 4);
    const e = engine(a);
    const tools = makeCodeTools(e.host);
    const open = gate('first');
    const first = tools.run(`${SET} await gates.first; return await tx.commit();`);
    await Bun.sleep(1);
    e.replace(b);
    const second = await tools.run(`${SET} return await tx.commit();`);
    open();
    expect(second).toMatchObject({ ok: true, returned: { ok: true, version: 5 } });
    expect(await first).toMatchObject({ ok: false, error: expect.stringMatching(/^DocumentReplaced: /) });
    expect([a.writes.length, b.writes.length]).toEqual([0, 1]);
  });
});

describe('each run keeps its own output, and each document its own history (4A-3)', () => {
  test('interleaved scripts keep their own logs and pictures', async () => {
    const e = engine(doc('A', 4));
    const shots: Record<string, ReturnType<typeof deferred>> = { a: deferred(), b: deferred() };
    const host = { ...e.host, picture: async (source: string) => { await shots[source].promise; return { name: source, mediaType: 'image/png', data: PNG, node: '#1' }; } };
    const tools = makeCodeTools(host as CodeHost);
    const script = (name: string) => `console.log('${name} start'); const shot = await iron.capture('${name}'); console.log('${name}', shot.image); return shot.image;`;
    const a = tools.run(script('a'));
    const b = tools.run(script('b'));
    shots.b.resolve();
    const rb = await b;
    shots.a.resolve();
    const ra = await a;
    for (const [r, name] of [[ra, 'a'], [rb, 'b']] as const) {
      expect(r).toEqual({ ok: true, logs: [`${name} start`, `${name} "[${name}: image 1, attached]"`], returned: `[${name}: image 1, attached]`,
        images: [{ name, mediaType: 'image/png', data: PNG }] });
    }
  });

  test('mark, its baseline and reported marks belong to one installed document', async () => {
    const mark: Created = { id: '#9', type: 'path', parent: '#2', page: '#1' };
    const a = doc('A', 5, { bounds: { '#9': [0, 0, 10, 10] } });
    const e = engine(a);
    const tools = makeCodeTools(e.host);
    expect(await tools.mark()).toBe(5);
    // The person draws #9 on A.
    a.version = 7;
    a.created = [mark];
    const first = await tools.humanDelta();
    expect(first).toMatchObject({ sinceVersion: 5, annotations: [{ id: '#9' }], outstanding: [] });
    // On the same instance the mark stays outstanding.
    a.created = [];
    expect(await tools.humanDelta()).toMatchObject({ sinceVersion: 5, annotations: [], outstanding: [{ id: '#9' }] });
    // B: the same scope at the same version, with its own #9.
    e.replace(doc('B', 7, { bounds: { '#9': [0, 0, 10, 10] } }));
    expect(await tools.humanDelta()).toMatchObject({ sinceVersion: 7, annotations: [], outstanding: [] });
    expect(e.since).toEqual([5, 5, 7]);
    // A mark on B measures from B.
    expect(await tools.mark()).toBe(7);
  });

  test('a mark made inside a script is the document\'s, not the run\'s', async () => {
    const e = engine(doc('A', 5));
    const tools = makeCodeTools(e.host);
    expect((await tools.run('return await iron.humanDelta()')).returned).toMatchObject({ sinceVersion: 5 });
    await tools.mark();
    e.replace(doc('B', 9));
    expect((await tools.run('return await iron.humanDelta()')).returned).toMatchObject({ sinceVersion: 9 });
  });
});

test('one inventory per index and transaction, with no per-definition reads', async () => {
  const e = engine(doc('A'));
  const result = await makeCodeTools(e.host).run("await iron.index(); await iron.tx(); await iron.query({type:'rect'}); return true");
  expect(result.returned).toBe(true);
  const reads = e.sent.filter(c => c.op === 'doc_find').map(c => JSON.parse(c.query_json));
  expect(reads).toHaveLength(3);
  expect(reads.every(q => q.all && !q.limit)).toBe(true);
  expect(reads[0].pageChildren).toBe(true);
  expect(reads[1].types).toContain('port_spec');
  expect(reads[1].authoredFields).toEqual(['repeat.each']);
  expect(e.ops().filter(op => op === 'scene_views')).toHaveLength(1);
  expect(e.ops()).not.toContain('doc_tree');
});
