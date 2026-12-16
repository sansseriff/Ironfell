/**
 * NA-7 (plans/specs/native-agents.md): ACP Registry installs and provider
 * instances, through the host's WebSocket and without the network. A loopback
 * registry lists the mock ACP agent (correct SHA-256), a tampered copy and an
 * npx agent; a fake `claude` reports the config folder each account runs with.
 */
import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { createHash } from 'node:crypto';
import { chmod, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startHost } from '../src-agent/host';
import { parseAcpRegistryIndex, platformTargetFor } from '../src-agent/setup/registry';
import { AGENT_PROTOCOL, type HostMessage, type ProviderStatus } from '../src-ui/agent/protocol';
import { MOCK_ACP_SCRIPT } from './fixtures/mock-acp';

const FAKE_CLAUDE = `#!/bin/sh
case "$1" in
  --version) echo "2.1.347 (Claude Code)" ;;
  auth) printf '{"loggedIn":true,"email":"%s","subscriptionType":"max"}\\n' "\${CLAUDE_CONFIG_DIR:-default}" ;;
esac
`;

let dir: string;
let registryServer: ReturnType<typeof Bun.serve>;
let host: Awaited<ReturnType<typeof startHost>>;
let ws: WebSocket;
const events: HostMessage[] = [];
const token = 'r'.repeat(40);

function waitFor<T>(cond: () => T | undefined | false, timeoutMs = 10_000): Promise<T> {
  return new Promise((resolve, reject) => {
    const start = Date.now();
    const tick = () => {
      const value = cond();
      if (value) return resolve(value);
      if (Date.now() - start > timeoutMs) return reject(new Error('Timed out waiting for condition'));
      setTimeout(tick, 20);
    };
    tick();
  });
}
const send = (message: unknown) => ws.send(JSON.stringify(message));
/** The reply to a request: its own message, or an error carrying its id. */
const reply = (requestId: string) => waitFor(() => events.find(e => 'requestId' in e && e.requestId === requestId), 20_000);
const latestProviders = () => events.findLast((e): e is Extract<HostMessage, { type: 'providers' }> => e.type === 'providers')?.providers ?? [];
const provider = (id: string): ProviderStatus | undefined => latestProviders().find(p => p.id === id);

beforeAll(async () => {
  dir = await mkdtemp(join(tmpdir(), 'iron-registry-'));
  const fakeClaude = join(dir, 'claude');
  await writeFile(fakeClaude, FAKE_CLAUDE, 'utf8');
  await chmod(fakeClaude, 0o755);

  const agentBytes = Buffer.from(MOCK_ACP_SCRIPT, 'utf8');
  const sha = createHash('sha256').update(agentBytes).digest('hex');
  const target = platformTargetFor()!;
  registryServer = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch(request) {
      const { pathname } = new URL(request.url);
      const base = `http://127.0.0.1:${registryServer.port}`;
      if (pathname === '/mock-acp') return new Response(agentBytes);
      if (pathname === '/registry.json') {
        return Response.json({
          version: '1.0.0',
          agents: [
            { id: 'mock-acp', name: 'Mock ACP', version: '1.0.0', description: 'A test agent.', distribution: { binary: { [target]: { archive: `${base}/mock-acp`, cmd: './mock-acp', sha256: sha, env: { MOCK_ACP_MODE: 'generic' } } } } },
            { id: 'tampered', name: 'Tampered', version: '1.0.0', description: 'Checksum does not match.', distribution: { binary: { [target]: { archive: `${base}/mock-acp`, cmd: './mock-acp', sha256: '0'.repeat(64) } } } },
            { id: 'npx-agent', name: 'Npx Agent', version: '1.2.3', description: 'Runs through npx.', distribution: { npx: { package: '@example/agent@1.2.3', args: ['--acp'] } } },
          ],
        });
      }
      return new Response('Not found', { status: 404 });
    },
  });

  host = await startHost({
    token,
    origins: [],
    dataDir: join(dir, 'data'),
    claude: { executable: fakeClaude, env: { ...process.env, IRON_CLAUDE_BIN: fakeClaude } },
    baseEnv: { ...process.env, IRON_CLAUDE_BIN: fakeClaude },
    autoProbe: false,
    acpRegistry: { url: `http://127.0.0.1:${registryServer.port}/registry.json`, allowLoopbackHttp: true },
  });
  ws = new WebSocket(`ws://127.0.0.1:${host.port}/ws`, [AGENT_PROTOCOL, token]);
  ws.onmessage = event => {
    const message = JSON.parse(String(event.data)) as HostMessage;
    events.push(message);
    // The editor's side of Iron's MCP tools.
    if (message.type === 'tool_call') send({ type: 'tool_result', callId: message.callId, ok: true, result: { relayed: message.tool } });
  };
  await waitFor(() => events.find(e => e.type === 'hello'));
});

afterAll(async () => {
  ws?.close();
  await host?.stop();
  registryServer?.stop(true);
  await rm(dir, { recursive: true, force: true });
});

describe('ACP Registry', () => {
  test('the parser keeps pinned agents and drops unsafe ones', () => {
    const index = parseAcpRegistryIndex({
      version: '1',
      agents: [
        { id: 'ok', name: 'Ok', version: '1.0.0', description: '', distribution: { npx: { package: 'ok-agent@1.0.0' } } },
        { id: 'floating', name: 'Floating', version: '1.0.0', description: '', distribution: { npx: { package: 'ok-agent@latest' } } },
        { id: '../escape', name: 'Escape', version: '1.0.0', description: '', distribution: { npx: { package: 'x@1.0.0' } } },
      ],
    });
    expect(index.agents.map(a => a.id)).toEqual(['ok']);
  });

  test('lists the catalogue', async () => {
    send({ type: 'fetch_acp_registry', requestId: 'list-1' });
    const message = await reply('list-1');
    expect(message.type).toBe('acp_registry');
    if (message.type !== 'acp_registry') return;
    expect(message.agents.map(a => a.id)).toEqual(['mock-acp', 'tampered', 'npx-agent']);
    expect(message.agents.find(a => a.id === 'npx-agent')?.distributions[0]?.kind).toBe('npx');
  });

  test('refuses an archive whose checksum does not match, and adds nothing', async () => {
    send({ type: 'install_acp_registry_agent', agentId: 'tampered', requestId: 'bad-1' });
    const message = await reply('bad-1');
    expect(message.type).toBe('error');
    expect(message.type === 'error' && message.error).toContain('SHA-256');
    expect(provider('acp-tampered')).toBeUndefined();
  });

  test('installs a verified agent and chats with it through Iron’s tools', async () => {
    send({ type: 'install_acp_registry_agent', agentId: 'mock-acp', requestId: 'install-1' });
    const message = await reply('install-1');
    expect(message.type).toBe('providers');
    const installed = provider('acp-mock-acp');
    expect(installed).toMatchObject({ driver: 'acp-registry', installed: true, version: '1.0.0', registryAgentId: 'mock-acp', label: 'Mock ACP' });
    expect(await readFile(installed!.path!, 'utf8')).toBe(MOCK_ACP_SCRIPT);

    send({ type: 'fetch_acp_registry', requestId: 'list-2' });
    const listed = await reply('list-2');
    expect(listed.type === 'acp_registry' && listed.agents.find(a => a.id === 'mock-acp')?.installedInstanceId).toBe('acp-mock-acp');

    // The registry's env (MOCK_ACP_MODE=generic) reaches the agent, which then
    // reaches Iron's tools through the stdio MCP bridge.
    send({ type: 'create', thread: { id: 'reg-thread', provider: 'acp-mock-acp', cwd: dir, mode: 'full-access' } });
    await waitFor(() => events.find(e => e.type === 'thread' && e.thread.id === 'reg-thread'));
    send({ type: 'send', threadId: 'reg-thread', text: 'USE_MCP' });
    const turn = await waitFor(() => events.findLast(e => e.type === 'turn' && e.threadId === 'reg-thread' && e.turn.status !== 'running'), 20_000);
    expect(turn.type === 'turn' && turn.turn.status).toBe('completed');
    const items = events.filter((e): e is Extract<HostMessage, { type: 'item' }> => e.type === 'item' && e.threadId === 'reg-thread');
    const assistant = items.find(e => e.item.kind === 'assistant')?.item;
    const deltas = events.filter((e): e is Extract<HostMessage, { type: 'delta' }> => e.type === 'delta' && e.itemId === assistant?.id).map(d => d.text).join('');
    expect((assistant?.kind === 'assistant' ? assistant.text : '') + deltas).toContain('relayed');
  }, 30_000);
});

describe('Provider instances', () => {
  test('a second Claude account runs with its own config folder', async () => {
    const work = join(dir, 'claude-work');
    send({ type: 'create_provider', id: 'claude-work', driver: 'claude', config: { label: 'Claude Code (Work)', configDir: work }, requestId: 'acct-1' });
    expect((await reply('acct-1')).type).toBe('providers');
    send({ type: 'probe_providers', requestId: 'probe-1' });
    await reply('probe-1');
    expect(provider('claude-work')).toMatchObject({ driver: 'claude', builtin: false, label: 'Claude Code (Work)', installed: true });
    expect(provider('claude-work')?.auth?.detail).toContain(work);
    expect(provider('claude')?.auth?.detail).not.toContain(work);
    expect(provider('claude')?.builtin).toBe(true);
  });

  test('an extra account can be removed; a built-in cannot', async () => {
    send({ type: 'delete_provider', provider: 'claude-work', requestId: 'del-1' });
    expect((await reply('del-1')).type).toBe('providers');
    expect(provider('claude-work')).toBeUndefined();
    send({ type: 'delete_provider', provider: 'claude', requestId: 'del-2' });
    const refused = await reply('del-2');
    expect(refused.type === 'error' && refused.error).toContain('Built-in');
  });

  test('ids are validated and a chat must name an agent that exists', async () => {
    send({ type: 'create_provider', id: 'Bad Id', driver: 'claude', config: {}, requestId: 'bad-id' });
    expect((await reply('bad-id')).type).toBe('error');
    send({ type: 'create', thread: { id: 'ghost', provider: 'no-such-agent', cwd: dir, mode: 'full-access' } });
    await waitFor(() => events.find(e => e.type === 'error' && e.error.includes('no-such-agent')));
  });
});
