import { describe, expect, test } from 'bun:test';
import { McpRegistry } from '../src-agent/mcp/registry';
import { createMcpHandler } from '../src-agent/mcp/server';
import { applyEdits, compile, excerpt, takeLedger, withLedger } from '../src-agent/mcp/drafts';

/** A fake Iron: runs relayed scripts like `code.run`, with a document that counts commits. */
function fakeIron() {
  const state = { instance: "A", version: 1, commits: [] as string[], runs: [] as { document?: string }[], hang: false, rejectNext: false };
  const iron = {
    log: (...a: unknown[]) => logs.push(a.map(x => (typeof x === 'string' ? x : JSON.stringify(x))).join(' ')),
    async tx() {
      const intents: string[] = [];
      return {
        add: (name: string) => { intents.push(name); },
        async commit(label = 'agent script') {
          if (state.rejectNext) { state.rejectNext = false; return { ok: false, errors: [{ message: 'bad intent' }], version: state.version }; }
          state.version += 1;
          state.commits.push(`${label}:${intents.join(',')}`);
          return { ok: true, version: state.version };
        },
      };
    },
    async undo() { state.commits.pop(); return { ok: true }; },
    async runIdentity() { return { instance: state.instance, version: state.version }; },
  };
  let logs: string[] = [];
  async function relay(_thread: string, tool: string, args: Record<string, unknown>) {
    expect(tool).toBe('iron_run');
    state.runs.push({ document: args.document as string | undefined });
    if (state.hang) throw new Error('Tool iron_run timed out after 120s.');
    logs = [];
    const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
    try {
      const value = await new AsyncFunction('iron', 'console', args.script as string)(iron, { log: iron.log });
      return { ok: true, logs, returned: value };
    } catch (e) {
      return { ok: false, logs, error: e instanceof Error ? `${e.name}: ${e.message}` : String(e) };
    }
  }
  return { state, relay };
}

function setup(boundDocument: string | null = 'doc-a') {
  const registry = new McpRegistry(() => 'http://127.0.0.1:1/mcp');
  const iron = fakeIron();
  const handle = createMcpHandler({
    registry,
    dataDir: '/tmp',
    relay: iron.relay,
    sendCard() {},
    askUser: async () => ({ cancelled: true, reason: 'n/a' }),
    showHtml() {},
    boundDocument: () => boundDocument ?? undefined,
  });
  let id = 0;
  const call = async (auth: string, name: string, args: Record<string, unknown>) => {
    const res = await handle(new Request('http://127.0.0.1:1/mcp', {
      method: 'POST',
      headers: { host: '127.0.0.1:1', authorization: auth, 'content-type': 'application/json' },
      body: JSON.stringify({ jsonrpc: '2.0', id: ++id, method: 'tools/call', params: { name, arguments: args } }),
    }));
    return (await res.json()).result as { content: { type: string; text: string }[]; structuredContent?: any; isError?: boolean };
  };
  const session = (threadId = 't1') => registry.issue({ threadId, provider: 'claude' }).authorizationHeader;
  return { iron, call, session, registry };
}

const text = (r: { content: { text: string }[] }) => r.content.map(c => c.text).join('\n');

const BIG = Array.from({ length: 200 }, (_, i) => `const v${i} = ${i};`).join('\n');

describe('draft helpers', () => {
  test('parse diagnostics point at the source line, not the wrapper', () => {
    const r = compile('const a = 1;\nconst b = ;\nreturn a;');
    expect('error' in r && r.at).toEqual({ line: 2, column: 11 });
    expect(excerpt('a\nb\nc', 2)).toContain('> 2 | b');
  });

  test('edits are all-or-none, exact and unique', () => {
    expect(applyEdits('x = 1; y = 1;', [{ old: '= 1', new: '= 2' }])).toEqual({ error: expect.stringContaining('more than once') });
    expect(applyEdits('abc', [{ old: 'b', new: 'B' }, { old: 'zz', new: '' }])).toEqual({ error: expect.stringContaining('Edit 2') });
    const ok = applyEdits('a\nb\nc', [{ old: 'b', new: 'B' }, { old: 'B\nc', new: 'B\nC' }]);
    expect('source' in ok && ok.source).toBe('a\nB\nC');
    expect('diff' in ok && ok.diff).toContain('@@ line 2');
    expect(applyEdits('a', [{ old: 'a', new: 'x'.repeat(40_000) }])).toEqual({ error: expect.stringContaining('at most') });
  });

  test('the ledger keeps top-level return, and is stripped from the logs', async () => {
    const compiled = compile('const t = await iron.tx(); await t.commit("one"); return 7;');
    if (!('js' in compiled)) throw new Error(compiled.error);
    const js = withLedger(compiled.js);
    const logs: string[] = [];
    let version = 2;
    const iron = { log: (s: string) => logs.push(s), runIdentity: async () => ({ instance: 'A', version }), tx: async () => ({ commit: async () => ({ ok: true, version: ++version }) }), undo: async () => ({}) };
    const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
    expect(await new AsyncFunction('iron', js)(iron)).toBe(7);
    const result = { logs };
    expect(takeLedger(result)).toEqual({ instance: 'A', entries: [{ label: 'one', state: 'committed', version: 3 }], start: 2, end: 3 });
    expect(result.logs).toEqual([]);
    // With an expected version, nothing in the script runs once the document moved on.
    const guarded = withLedger(compiled.js, 2);
    await expect(new AsyncFunction('iron', guarded)(iron)).rejects.toThrow('DraftStale: the document changed since the last attempt (version 2 → 3)');
    expect(version).toBe(3);
    expect(takeLedger({ logs })).toEqual({ instance: 'A', entries: [], start: 3, end: 3, stale: true });
  });
});

describe('iron_run drafts over MCP', () => {
  test('a parse failure keeps a draft; a one-line patch retries it without resending', async () => {
    const { iron, call, session } = setup();
    const auth = session();
    const script = `${BIG}\nconst t = await iron.tx();\nt.add("box")\nawait t.commit("build";\nreturn "done";`;
    const failed = await call(auth, 'iron_run', { script });
    expect(failed.isError).toBe(true);
    const d = failed.structuredContent;
    expect(d).toMatchObject({ revision: 1, document: 'doc-a', failure: 'parse', committed: 'none', attempts: 1 });
    expect(d.at).toStartWith('line 203');
    expect(d.excerpt).toContain('> 203 | await t.commit("build";');
    expect(iron.state.runs).toHaveLength(0);
    expect(text(failed).length).toBeLessThan(2000);

    const shown = await call(auth, 'iron_draft', { draft: d.draft, action: 'show', lines: [202, 204] });
    expect(text(shown)).toContain('203 | await t.commit("build";');

    // Stale revision and ambiguous edits change nothing.
    expect((await call(auth, 'iron_draft', { draft: d.draft, action: 'patch', revision: 7, edits: [{ old: '"build";', new: '"build");' }] })).isError).toBe(true);
    expect((await call(auth, 'iron_draft', { draft: d.draft, action: 'patch', revision: 1, edits: [{ old: 'const', new: 'let' }] })).isError).toBe(true);

    const fixed = await call(auth, 'iron_draft', { draft: d.draft, action: 'patch', revision: 1, retry: true, edits: [{ old: '"build";', new: '"build");' }] });
    expect(fixed.isError).toBe(false);
    expect(text(fixed)).toContain('"succeeded": true');
    expect(iron.state.commits).toEqual(['build:box']);
    // The retry is pinned to the draft's document.
    expect(iron.state.runs).toEqual([{ document: 'doc-a' }]);
    // A successful retry removes the draft.
    expect((await call(auth, 'iron_draft', { draft: d.draft, action: 'show' })).isError).toBe(true);
  });

  test('a script that committed before throwing is never replayed without confirmReplay', async () => {
    const { iron, call, session } = setup();
    const auth = session();
    const script = 'const a = await iron.tx(); a.add("first"); await a.commit("first");\nconst b = await iron.tx(); b.add("second"); await b.commit("second");\nthrow new Error("boom");';
    const failed = await call(auth, 'iron_run', { script });
    expect(failed.isError).toBe(true);
    const d = failed.structuredContent;
    expect(d).toMatchObject({ failure: 'runtime', committed: 'some', commits: [{ label: 'first', state: 'committed' }, { label: 'second', state: 'committed' }] });
    expect(d.error).toContain('boom');
    // The ledger marker never reaches the agent.
    expect(text(failed)).not.toContain('iron-draft-ledger');
    expect(iron.state.commits).toHaveLength(2);

    const refused = await call(auth, 'iron_draft', { draft: d.draft, action: 'retry', revision: 1 });
    expect(refused.isError).toBe(true);
    expect(text(refused)).toContain('confirmReplay');
    expect(iron.state.runs).toHaveLength(1);

    // A patch alone does not clear the guard.
    const patched = await call(auth, 'iron_draft', { draft: d.draft, action: 'patch', revision: 1, retry: true, edits: [{ old: 'throw new Error("boom");', new: 'return "ok";' }] });
    expect(patched.isError).toBe(true);
    expect(iron.state.runs).toHaveLength(1);

    // Patch out the committed work, then an explicit confirmed replay.
    const trimmed = await call(auth, 'iron_draft', {
      draft: d.draft, action: 'patch', revision: 2,
      edits: [{ old: 'const a = await iron.tx(); a.add("first"); await a.commit("first");\nconst b = await iron.tx(); b.add("second"); await b.commit("second");\n', new: 'const c = await iron.tx(); c.add("third"); await c.commit("third");\n' }],
    });
    expect(trimmed.isError).toBeFalsy();
    expect(text(trimmed)).toContain('"parses": true');
    const ok = await call(auth, 'iron_draft', { draft: d.draft, action: 'retry', revision: 3, confirmReplay: true });
    expect(ok.isError).toBe(false);
    expect(iron.state.commits).toEqual(['first:first', 'second:second', 'third:third']);
  });

  test('a peer edit after a failed attempt refuses the retry until the agent accepts it', async () => {
    const { iron, call, session } = setup();
    const auth = session();
    iron.state.rejectNext = true;
    const failed = await call(auth, 'iron_run', { script: 'const t = await iron.tx(); t.add("bars"); return await t.commit("bars");' });
    expect(failed.structuredContent).toMatchObject({ failure: 'rejected', committed: 'none', documentVersion: 1 });
    const { draft } = failed.structuredContent;
    // The person edits between the agent reading the failure and retrying it.
    iron.state.version = 4;
    iron.state.commits.push('person:drag');
    const refused = await call(auth, 'iron_draft', { draft, action: 'patch', revision: 1, retry: true, edits: [{ old: 'commit("bars")', new: 'commit("bars v2")' }] });
    expect(refused.isError, text(refused)).toBe(true);
    expect(refused.structuredContent, text(refused)).toMatchObject({ stale: true, documentVersion: 1, now: 4, attempts: 1, committed: 'none', revision: 2 });
    expect(text(refused)).toContain('acceptChanges');
    expect(iron.state.commits).toEqual(['person:drag']);
    // The patch stuck; the guard holds until the agent accepts the change.
    expect((await call(auth, 'iron_draft', { draft, action: 'retry', revision: 2 })).isError).toBe(true);
    const ok = await call(auth, 'iron_draft', { draft, action: 'retry', revision: 2, acceptChanges: true });
    expect(ok.isError).toBe(false);
    expect(iron.state.commits).toEqual(['person:drag', 'bars v2:bars']);
  });

  test('a returned preview rejection is repairable even when no commit ran', async () => {
    const { call, session, iron } = setup();
    const auth = session();
    const rejected = await call(auth, 'iron_run', { script: 'return {ok:false, errors:["token: no node"]};' });
    expect(rejected.structuredContent).toMatchObject({ failure: 'rejected', committed: 'none' });
    const { draft, revision } = rejected.structuredContent;
    const patched = await call(auth, 'iron_draft', {
      draft, revision, action: 'patch', retry: true, edits: [{ old: 'ok:false', new: 'ok:true' }],
    });
    expect(patched.isError).toBe(false);
    expect(iron.state.commits).toHaveLength(0);
  });

  test('a rejected commit keeps a draft that a retry may run again; a relay failure counts as maybe committed', async () => {
    const { iron, call, session } = setup();
    const auth = session();
    iron.state.rejectNext = true;
    const rejected = await call(auth, 'iron_run', { script: 'const t = await iron.tx(); t.add("x"); return await t.commit("try");' });
    expect(rejected.isError).toBe(true);
    expect(rejected.structuredContent).toMatchObject({ failure: 'rejected', committed: 'none' });
    expect(iron.state.version).toBe(1);

    iron.state.hang = true;
    const draft = rejected.structuredContent.draft;
    const lost = await call(auth, 'iron_draft', { draft, action: 'retry', revision: 1 });
    expect(lost.structuredContent).toMatchObject({ failure: 'relay', committed: 'unknown', attempts: 2 });
    iron.state.hang = false;
    expect((await call(auth, 'iron_draft', { draft, action: 'retry', revision: 1 })).isError).toBe(true);
    expect(iron.state.runs).toHaveLength(2);
    expect((await call(auth, 'iron_draft', { draft, action: 'retry', revision: 1, confirmReplay: true })).isError).toBe(false);
    expect(iron.state.commits).toEqual(['try:x']);
  });

  test('a parse failure after a committing attempt keeps the replay guard', async () => {
    const { call, session } = setup();
    const auth = session();
    const failed = await call(auth, 'iron_run', { script: 'const t = await iron.tx(); await t.commit("one");\nthrow new Error("later");' });
    const draft = failed.structuredContent.draft;
    const broken = await call(auth, 'iron_draft', { draft, action: 'patch', revision: 1, retry: true, edits: [{ old: 'throw new Error("later");', new: 'return (;' }] });
    expect(broken.isError).toBe(true);
    const fixed = await call(auth, 'iron_draft', { draft, action: 'patch', revision: 2, retry: true, edits: [{ old: 'return (;', new: 'return 1;' }] });
    expect(fixed.isError).toBe(true);
    expect(text(fixed)).toContain('already committed');
  });

  test('drafts are scoped to the session; drafts without a document cannot retry', async () => {
    const { call, session } = setup(null);
    const mine = session('t1');
    const other = session('t2');
    const sibling = session('t1');
    const failed = await call(mine, 'iron_run', { script: 'return (;' });
    const draft = failed.structuredContent.draft;
    expect(failed.structuredContent.document).toBeNull();
    expect((await call(other, 'iron_draft', { draft, action: 'show' })).isError).toBe(true);
    expect((await call(sibling, 'iron_draft', { draft, action: 'show' })).isError).toBe(true);
    await call(mine, 'iron_draft', { draft, action: 'patch', revision: 1, edits: [{ old: '(;', new: '1;' }] });
    const refused = await call(mine, 'iron_draft', { draft, action: 'retry', revision: 2 });
    expect(refused.isError).toBe(true);
    expect(text(refused)).toContain('explicit `document`');

    // An explicit document pins the draft even when the thread has none.
    const pinned = await call(mine, 'iron_run', { script: 'return (;', document: 'doc-z' });
    expect(pinned.structuredContent.document).toBe('doc-z');
    expect((await call(mine, 'iron_draft', { draft, action: 'discard' })).isError).toBeFalsy();
    expect((await call(mine, 'iron_draft', { draft, action: 'show' })).isError).toBe(true);
  });

  test('a successful first run is unchanged and keeps no draft', async () => {
    const { call, session } = setup();
    const r = await call(session(), 'iron_run', { script: 'console.log("hi"); const t = await iron.tx(); await t.commit("x"); return 2;' });
    expect(r.isError).toBe(false);
    expect(r.structuredContent).toBeUndefined();
    expect(JSON.parse(r.content[0].text)).toEqual({ ok: true, logs: ['hi'], returned: 2 });
  });
});
