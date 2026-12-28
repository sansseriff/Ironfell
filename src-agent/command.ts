/**
 * `iron`, the command an agent has in its shell (plans/specs/agent-command.md):
 * scripts from files and pipes, and the document's code as files. It speaks to
 * the open document over the session's own MCP credentials, so what a person
 * must allow for `iron_run` they must allow here.
 */
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';
import type { McpContent, McpToolResult } from './mcp/iron-tools';

export const USAGE = `iron run FILE.ts | iron run -     run a script (iron and console in scope, top-level await and return), from a file or a pipe
iron checkout [DIR]               the document's code as files (default ./iron-code): library/, components/, pages/PAGE/
iron push [DIR] [-m LABEL]        what was changed in them, and new files in library/, as one undo step; refused if the document's code changed since
iron help [SYMBOL | WORDS]        the SDK: an overview, one symbol, or a search
--document ID                     another stored document than the open one
`;

/** What the app says of a script. */
type Ran = { ok: boolean; logs?: string[]; returned?: any; error?: string };
/** One of the document's sources, by its file. */
type Source = { id: string; name: string; kind: string; rev: string; folder: string; source: string };
type Manifest = { document: string | null; files: Record<string, { id: string; rev: string; hash: string }> };

const MANIFEST = '.iron.json';
const hash = (text: string) => createHash('sha256').update(text).digest('hex').slice(0, 16);
const fileName = (name: string) => name.trim().replace(/[/\\:\0]+/g, '-').replace(/^\.+/, '') || 'unnamed';

/** Every source that can be edited, and the revs of all, as the document has them. */
const LIST = `const all = []; for (let offset = 0; offset !== undefined;) { const r = await iron.source.list({ limit: 200, offset }); all.push(...r.sources); offset = r.next; }
const mine = all.filter((s) => s.editable), pages = new Map((await iron.index()).compositions.map((c) => [c.id, c.name]));
const folder = (s) => (s.kind === 'module' ? 'library' : s.owner.kind === 'definition' ? 'components' : 'pages/' + (pages.get(s.owner.composition) ?? s.owner.composition ?? 'none').replace(/[/\\\\:]+/g, '-'));
const named = (s) => (s.owner.kind === 'definition' && mine.filter((o) => o.owner.definition === s.owner.definition).length === 1 ? s.owner.name : s.name);
`;

export interface CommandHost {
  env: Record<string, string | undefined>;
  out(text: string): void;
  fail(text: string): void;
  stdin(): Promise<string>;
  fetchImpl?: (url: string, init?: RequestInit) => Promise<Response>;
}

export async function ironCommand(argv: string[], host: CommandHost): Promise<number> {
  const take = (flag: string) => { const i = argv.indexOf(flag); return i < 0 ? undefined : argv.splice(i, 2)[1]; };
  const document = take('--document'), label = take('-m'), [verb, ...rest] = argv;
  const wrong = (why: string) => { host.fail(why); return 1; };

  async function tool(name: string, args: Record<string, unknown>): Promise<McpToolResult> {
    const { IRON_MCP_ENDPOINT: endpoint, IRON_MCP_AUTHORIZATION: authorization } = host.env;
    if (!endpoint || !authorization) throw new Error('`iron` works in the shell of an agent that Iron started: IRON_MCP_ENDPOINT is not set.');
    const r = await (host.fetchImpl ?? fetch)(endpoint, {
      method: 'POST', headers: { 'content-type': 'application/json', authorization },
      body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }),
    }).catch(() => { throw new Error('Iron does not answer: is it still open?'); });
    if (r.status === 401) throw new Error('Iron does not know this session any more: start the chat again.');
    const reply = await r.json() as { result?: McpToolResult; error?: { message: string } };
    if (!reply.result) throw new Error(reply.error?.message ?? `Iron answered ${r.status}`);
    return reply.result;
  }
  const text = (parts: McpContent[]) => parts.flatMap((c) => (c.type === 'text' ? [c.text] : []));

  /** Run a script; `ran` is what it gave, when it ran at all. */
  async function run(script: string): Promise<{ ran: Ran; failed: boolean; draft?: any; pictures: string[] }> {
    const result = await tool('iron_run', { script, ...(document ? { document } : {}) });
    const [first, ...more] = text(result.content);
    const pictures = result.content.flatMap((c) => (c.type === 'image' ? [c] : []));
    const dir = pictures.length ? mkdtempSync(join(tmpdir(), 'iron-')) : '';
    const paths = pictures.map((p, i) => { const path = join(dir, `${i + 1}.${p.mimeType.split('/')[1]}`); writeFileSync(path, Buffer.from(p.data, 'base64')); return path; });
    let ran: Ran;
    try { ran = JSON.parse(first ?? ''); } catch { ran = { ok: false, error: [first, ...more].join('\n') }; }
    if (ran === null || typeof ran !== 'object' || !('ok' in ran)) ran = { ok: !result.isError, returned: ran };
    return { ran, failed: !!result.isError, draft: result.structuredContent, pictures: paths };
  }
  /** The value a script of our own gave, or why it gave none. */
  async function value<T>(script: string): Promise<T> {
    const { ran } = await run(script);
    if (!ran.ok) throw new Error(ran.error ?? 'the script failed');
    return ran.returned as T;
  }

  /** The files under `dir` that are code, by their path in it. */
  function files(dir: string): Map<string, string> {
    const found = new Map<string, string>();
    const walk = (at: string) => { for (const e of readdirSync(at).sort()) { const path = join(at, e); if (statSync(path).isDirectory()) walk(path); else if (e.endsWith('.js')) found.set(relative(dir, path), readFileSync(path, 'utf8')); } };
    if (existsSync(dir)) walk(dir);
    return found;
  }
  const manifest = (dir: string): Manifest | null => (existsSync(join(dir, MANIFEST)) ? JSON.parse(readFileSync(join(dir, MANIFEST), 'utf8')) : null);
  const changed = (dir: string, was: Manifest) => [...files(dir)].filter(([path, now]) => was.files[path]?.hash !== hash(now));

  try {
    switch (verb) {
      case 'run': {
        const file = rest[0];
        if (!file) return wrong(USAGE);
        const { ran, failed, draft, pictures } = await run(file === '-' ? await host.stdin() : readFileSync(file, 'utf8'));
        for (const line of ran.logs ?? []) host.out(line);
        if (ran.returned !== undefined) host.out(typeof ran.returned === 'string' ? ran.returned : JSON.stringify(ran.returned, null, 1));
        for (const path of pictures) host.out(`picture: ${path}`);
        if (!failed) return 0;
        const made = (draft?.commits ?? []).filter((c: { state: string }) => c.state !== 'rejected');
        return wrong([ran.error ?? draft?.error, draft?.at && `at ${file}: ${draft.at}`, made.length && `it had already committed: ${made.map((c: { label: string }) => c.label).join(', ')}. Take that out before you run it again.`].filter(Boolean).join('\n'));
      }
      case 'checkout': {
        const dir = rest[0] ?? 'iron-code', had = manifest(dir), own = had ? changed(dir, had) : [...files(dir)];
        if (own.length) return wrong(`${dir} has changes of yours that a checkout would write over: ${own.map((c) => c[0]).join(', ')}. Push them, or check out to another folder.`);
        const sources = await value<Source[]>(`${LIST} return Promise.all(mine.map(async (s) => ({ id: s.id, name: named(s), kind: s.kind, rev: s.rev, folder: folder(s), source: (await iron.get(s.id)).source })));`);
        const now: Manifest = { document: document ?? null, files: {} };
        for (const s of sources) {
          let path = join(s.folder.split('/').map(fileName).join('/'), `${fileName(s.name)}.js`);
          for (let n = 2; now.files[path]; n++) path = path.replace(/(~\d+)?\.js$/, `~${n}.js`);
          mkdirSync(dirname(join(dir, path)), { recursive: true });
          writeFileSync(join(dir, path), s.source);
          now.files[path] = { id: s.id, rev: s.rev, hash: hash(s.source) };
          host.out(`${join(dir, path)}  ${s.kind} ${s.id}`);
        }
        mkdirSync(dir, { recursive: true });
        writeFileSync(join(dir, MANIFEST), JSON.stringify(now, null, 1));
        if (!sources.length) host.out('The document has no code yet.');
        return 0;
      }
      case 'push': {
        const dir = rest[0] ?? 'iron-code', was = manifest(dir);
        if (!was) return wrong(`${dir} is no checkout: iron checkout ${dir}`);
        const mine = changed(dir, was), stray = mine.filter(([path]) => !was.files[path] && dirname(path) !== 'library');
        if (stray.length) return wrong(`A new file is a module, in library/. What is on a page is placed by a script (tx.createCodeModel, tx.defineComponent): ${stray.map((s) => s[0]).join(', ')}`);
        if (!mine.length) { host.out('Nothing has changed.'); return 0; }
        const edits = mine.map(([path, source]) => ({ path, source, ...(was.files[path] ?? { name: path.split('/').at(-1)!.replace(/\.js$/, '') }) }));
        const r = await value<{ ok: boolean; errors?: unknown[]; timedOut?: boolean; codeModels?: { id: string; error?: string }[]; revs: Record<string, string>; made: Record<string, string> }>(`const edits = ${JSON.stringify(edits)}, tx = await iron.tx(), made = {};
for (const e of edits) if (e.id) tx.setCodeModel(e.id, { source: e.source, rev: e.rev }); else made[e.path] = tx.createModule(e.name, e.source);
const r = await tx.commit(${JSON.stringify(label ?? `Code: ${mine.map(([p]) => p.split('/').at(-1)!.replace(/\.js$/, '')).join(', ')}`)});
${LIST} return { ...r, revs: Object.fromEntries(mine.map((s) => [s.id, s.rev])), made: Object.fromEntries(Object.entries(made).map(([k, v]) => [k, v.id])) };`);
        if (!r.ok) return wrong(`Not pushed. ${(r.errors ?? []).map((e) => (typeof e === 'string' ? e : JSON.stringify(e))).join('\n')}`);
        for (const [path, source] of mine) { const id = was.files[path]?.id ?? r.made[path]; was.files[path] = { id, rev: r.revs[id], hash: hash(source) }; }
        writeFileSync(join(dir, MANIFEST), JSON.stringify(was, null, 1));
        host.out(`Pushed as one step: ${mine.map((c) => c[0]).join(', ')}`);
        const broken = (r.codeModels ?? []).filter((m) => m.error);
        if (r.timedOut) host.out('Some programs have not answered yet.');
        return broken.length ? wrong(`It is in the document, and does not run:\n${broken.map((m) => `${Object.entries(was.files).find(([, f]) => f.id === m.id)?.[0] ?? m.id}: ${m.error}`).join('\n')}`) : 0;
      }
      case 'help': {
        const words = rest.join(' '), one = words && !words.includes(' ') ? await tool('iron_help', { name: words }) : null;
        const found = one && !one.isError && !/not found|no symbol|unknown/i.test(text(one.content)[0]?.slice(0, 200) ?? '') ? one : await tool('iron_help', words ? { query: words } : {});
        host.out(text(found.content).join('\n'));
        return found.isError ? 1 : 0;
      }
      default: return wrong(USAGE);
    }
  } catch (e) { return wrong(e instanceof Error ? e.message : String(e)); }
}
