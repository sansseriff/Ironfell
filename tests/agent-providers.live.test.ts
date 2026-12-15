/**
 * Every harness against its real CLI (paid inference, so opt-in):
 *   IRON_LIVE_AGENT=1 IRON_CLAUDE_CONFIG_DIR=~/.claude_2nd bun test tests/agent-providers.live.test.ts
 * `IRON_LIVE_PROVIDERS=claude,codex,antigravity` picks which run (default all
 * three); `IRON_LIVE_AGY_MODEL` picks Antigravity's model (default
 * `claude-opus-5-5`, so Gemini quota is not needed). For each: in full access
 * the agent writes a file with its own tools and calls Iron's `iron_run`; in
 * supervised mode a shell command waits for an approval card and runs after it.
 */
import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { mkdtemp, readFile, realpath, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { startHost } from '../src-agent/host';
import { resolveAgy, resolveClaude, resolveCodex } from '../src-agent/resolve';
import { AGENT_PROTOCOL, type ClientMessage, type HostMessage, type Item, type Turn } from '../src-ui/agent/protocol';

const live = process.env.IRON_LIVE_AGENT === '1';
const chosen = (process.env.IRON_LIVE_PROVIDERS ?? 'claude,codex,antigravity').split(',').map(s => s.trim());
const MODELS: Record<string, string | undefined> = {
  claude: 'haiku',
  codex: process.env.IRON_LIVE_CODEX_MODEL,
  antigravity: process.env.IRON_LIVE_AGY_MODEL ?? 'claude-opus-5-5',
};
const token = 'p'.repeat(40);
let host: Awaited<ReturnType<typeof startHost>>;
let socket: WebSocket;
let workdir: string;
const events: HostMessage[] = [];
const relayed: string[] = [];
const waiters: (() => void)[] = [];

function until<T>(find: () => T | undefined, timeoutMs = 240_000): Promise<T> {
  return new Promise((resolvePromise, reject) => {
    const timer = setTimeout(() => {
      // What each chat was doing when it stalled.
      const threads = [...new Set(events.flatMap(e => e.type === 'item' ? [e.threadId] : []))];
      const dump = threads.map(t => `${t}: ` + itemsOf(t).map(i => i.kind === 'tool' ? `tool ${i.name} ${i.status}` : i.kind === 'request' ? `request ${i.body.type} ${i.status} ${JSON.stringify(i.body).slice(0, 200)}` : `${i.kind} ${'text' in i ? i.text.slice(0, 120) : ''}`).join(' | '));
      reject(new Error(`Timed out\n${dump.join('\n')}`));
    }, timeoutMs);
    const check = () => {
      const found = find();
      if (found === undefined) return false;
      clearTimeout(timer);
      resolvePromise(found);
      return true;
    };
    if (!check()) waiters.push(function again() { if (!check()) waiters.push(again); });
  });
}
const send = (message: ClientMessage) => socket.send(JSON.stringify(message));
const itemsOf = (threadId: string) => {
  const latest = new Map<string, Item>();
  for (const e of events) if (e.type === 'item' && e.threadId === threadId) latest.set(e.item.id, e.item);
  return [...latest.values()];
};
const endedTurn = (threadId: string, after: number) =>
  events.slice(after).findLast((e): e is Extract<HostMessage, { type: 'turn' }> => e.type === 'turn' && e.threadId === threadId && e.turn.status !== 'running')?.turn;
/** The turn's outcome, with its error and the last notice when it did not complete. */
const describeTurn = (threadId: string, turn: Turn) =>
  turn.status === 'completed' ? 'completed' : `${turn.status}: ${turn.error ?? ''} ${itemsOf(threadId).filter(i => i.kind === 'notice').map(i => i.kind === 'notice' ? i.text : '').join(' | ')}`;

beforeAll(async () => {
  if (!live) return;
  workdir = await realpath(await mkdtemp(join(tmpdir(), 'iron-live-')));
  const env: Record<string, string | undefined> = { ...process.env };
  for (const name of ['CLAUDECODE', 'CLAUDE_CODE_SESSION_ID', 'CLAUDE_CODE_ENTRYPOINT']) delete env[name];
  if (process.env.IRON_CLAUDE_CONFIG_DIR) env.CLAUDE_CONFIG_DIR = resolve(process.env.IRON_CLAUDE_CONFIG_DIR.replace(/^~/, process.env.HOME!));
  host = await startHost({
    token,
    origins: [],
    dataDir: join(workdir, '.host'),
    claude: { executable: await resolveClaude().catch(() => null), env },
    codex: { executable: await resolveCodex().catch(() => null), env },
    antigravity: { executable: await resolveAgy().catch(() => null), env },
    baseEnv: env,
    autoProbe: false,
  });
  socket = new WebSocket(`ws://127.0.0.1:${host.port}/ws`, [AGENT_PROTOCOL, token]);
  socket.onmessage = event => {
    const message = JSON.parse(String(event.data)) as HostMessage;
    events.push(message);
    // The editor's side of Iron's tools: answer as an open document would.
    if (message.type === 'tool_call') {
      relayed.push(message.tool);
      send({ type: 'tool_result', callId: message.callId, ok: true, result: { ok: true, logs: [], returned: 42, version: 1 } });
    }
    for (const wake of waiters.splice(0)) wake();
  };
  await new Promise(r => { socket.onopen = r; });
});
afterAll(async () => {
  socket?.close();
  await host?.stop();
  if (workdir) await rm(workdir, { recursive: true, force: true });
});

for (const provider of ['claude', 'codex', 'antigravity'] as const) {
  describe.skipIf(!live || !chosen.includes(provider))(provider, () => {
    test('full access: writes a file with its own tools and calls iron_run', async () => {
      const id = `${provider}-full`;
      const file = `${provider}-full.txt`;
      send({ type: 'create', thread: { id, provider, cwd: workdir, mode: 'full-access', model: MODELS[provider] } });
      const before = events.length;
      relayed.length = 0;
      send({ type: 'send', threadId: id, text: `Do exactly these two things, then reply with the word DONE. 1) Create the file ${file} in the current directory whose whole content is the four letters "iron" (no punctuation). 2) Call the iron_run tool with the script "return 42;".` });
      const turn = await until(() => endedTurn(id, before));
      expect(describeTurn(id, turn)).toBe('completed');
      expect((await readFile(join(workdir, file), 'utf8')).trim()).toBe('iron');
      expect(relayed).toContain('iron_run');
    }, 300_000);

    test('supervised: a shell command waits for approval, then runs', async () => {
      const id = `${provider}-supervised`;
      const file = `${provider}-approved.txt`;
      send({ type: 'create', thread: { id, provider, cwd: workdir, mode: 'supervised', model: MODELS[provider] } });
      const before = events.length;
      // A shell command: every harness asks before one in supervised mode (an edit can go
      // through a tool the CLI's own config trusts, such as Codex's bundled node_repl).
      send({ type: 'send', threadId: id, text: `Use your shell / terminal command tool (not a file-writing tool, not a REPL) to run exactly this command, then stop: printf approved > ${file}` });
      // Approve every approval card this turn raises until it ends.
      const approved = new Set<string>();
      const turn = await until(() => {
        for (const item of itemsOf(id)) {
          if (item.kind === 'request' && item.status === 'pending' && !approved.has(item.id) && item.body.type === 'approval') {
            approved.add(item.id);
            send({ type: 'respond', threadId: id, requestId: item.id, response: { decision: 'allow' } });
          }
        }
        return endedTurn(id, before);
      });
      expect(describeTurn(id, turn)).toBe('completed');
      if (!approved.size) console.log(`${id} raised no approval:`, itemsOf(id).map(i => i.kind === 'tool' ? `tool ${i.name} ${i.status} ${JSON.stringify(i.input).slice(0, 160)} -> ${(i.output ?? '').slice(0, 160)}` : `${i.kind} ${'text' in i ? i.text.slice(0, 160) : ''}`));
      expect(approved.size).toBeGreaterThan(0);
      expect((await readFile(join(workdir, file), 'utf8')).trim()).toBe('approved');
    }, 300_000);
  });
}
