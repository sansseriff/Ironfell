/**
 * The agent host against the real Claude Code (paid inference, so opt-in):
 *   IRON_LIVE_AGENT=1 IRON_CLAUDE_CONFIG_DIR=~/.claude_2nd bun test tests/agent-host.live.test.ts
 * NA-1's exit check without the window: a supervised edit waits for an
 * approval and lands after it; Stop ends a running command's turn.
 */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdtemp, readFile, realpath } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { startHost } from '../src-agent/host';
import { resolveClaude } from '../src-agent/resolve';
import { AGENT_PROTOCOL, type ClientMessage, type HostMessage, type Item, type Turn } from '../src-ui/agent/protocol';

const live = process.env.IRON_LIVE_AGENT === '1';
const token = 'x'.repeat(40);
let host: Awaited<ReturnType<typeof startHost>>;
let socket: WebSocket;
let workdir: string;
const items = new Map<string, Item>();
const turns = new Map<string, Turn>();
const waiters: (() => void)[] = [];

function until<T>(find: () => T | undefined, timeoutMs = 180_000): Promise<T> {
  return new Promise((resolvePromise, reject) => {
    const timer = setTimeout(() => reject(new Error('Timed out')), timeoutMs);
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

beforeAll(async () => {
  if (!live) return;
  workdir = await realpath(await mkdtemp(join(tmpdir(), 'iron-agent-')));
  const env: Record<string, string | undefined> = { ...process.env };
  if (process.env.IRON_CLAUDE_CONFIG_DIR) env.CLAUDE_CONFIG_DIR = resolve(process.env.IRON_CLAUDE_CONFIG_DIR.replace(/^~/, process.env.HOME!));
  host = await startHost({ token, origins: [], dataDir: join(workdir, '.host'), claude: { executable: await resolveClaude(), env } });
  socket = new WebSocket(`ws://127.0.0.1:${host.port}/ws`, [AGENT_PROTOCOL, token]);
  socket.onmessage = event => {
    const message = JSON.parse(String(event.data)) as HostMessage;
    if (message.type === 'item') items.set(message.item.id, message.item);
    if (message.type === 'turn') turns.set(message.turn.id, message.turn);
    if (message.type === 'tool_call') {
      const result = message.tool === 'iron_capture'
        ? { node: '#1', frame: { composition: '#1' }, pixels: { uniform: false }, data: 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', mediaType: 'image/png' }
        : { ok: true, logs: ['relayed'], returned: { tool: message.tool, version: 1 } };
      send({ type: 'tool_result', callId: message.callId, ok: true, result });
    }
    for (const wake of waiters.splice(0)) wake();
  };
  await new Promise(r => { socket.onopen = r; });
});
afterAll(() => { socket?.close(); host?.stop(); });

test.skipIf(!live)('a supervised edit waits for approval, then lands', async () => {
  send({ type: 'create', thread: { id: 't1', provider: 'claude', cwd: workdir, mode: 'supervised', model: 'haiku' } });
  send({ type: 'send', threadId: 't1', text: 'Use the Write tool to create hello.txt in the current directory containing exactly: iron. Do nothing else.' });
  const request = await until(() => [...items.values()].find((item): item is Extract<Item, { kind: 'request' }> => item.kind === 'request' && item.status === 'pending'));
  expect(request.body.type).toBe('approval');
  send({ type: 'respond', threadId: 't1', requestId: request.id, response: { decision: 'allow' } });
  const turn = await until(() => [...turns.values()].find(t => t.status !== 'running'));
  expect(turn.status).toBe('completed');
  expect((await readFile(join(workdir, 'hello.txt'), 'utf8')).trim()).toBe('iron');
}, 240_000);

test.skipIf(!live)('Stop interrupts a running command', async () => {
  turns.clear();
  send({ type: 'configure', threadId: 't1', mode: 'full-access' });
  send({ type: 'send', threadId: 't1', text: 'Run this exact Bash command and wait for it: sleep 60' });
  await until(() => [...items.values()].find(item => item.kind === 'tool' && item.status === 'running' && item.name === 'Bash'));
  send({ type: 'interrupt', threadId: 't1' });
  const turn = await until(() => [...turns.values()].find(t => t.status !== 'running'), 30_000);
  expect(turn.status).toBe('interrupted');
}, 240_000);

test.skipIf(!live)('Claude connects to the iron MCP server and calls iron_run and iron_capture', async () => {
  turns.clear();
  items.clear();
  send({ type: 'create', thread: { id: 't-mcp', provider: 'claude', cwd: workdir, mode: 'full-access', model: 'haiku' } });
  send({ type: 'send', threadId: 't-mcp', text: 'Call the iron_run tool with script "return 42;", then call the iron_capture tool with composition "Main", then reply with the word DONE.' });
  const turn = await until(() => [...turns.values()].find(t => t.status !== 'running'), 120_000);
  expect(turn.status).toBe('completed');
  const tools = [...items.values()].filter((i): i is Extract<Item, { kind: 'tool' }> => i.kind === 'tool');
  expect(tools.some(t => t.name.includes('iron_run') && t.status === 'completed')).toBe(true);
  expect(tools.some(t => t.name.includes('iron_capture') && t.status === 'completed')).toBe(true);
}, 240_000);
