import { afterEach, describe, expect, test } from 'bun:test';
import { chmod, mkdtemp, mkdir, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { PassThrough } from 'node:stream';
import { startHost } from '../src-agent/host';
import { AcpStdioClient, acpSession, parseAcpVersion } from '../src-agent/acp/driver';
import { acpChangedPathsOfToolCall, acpPermissionDisposition } from '../src-agent/acp/policy';
import { runMcpStdioBridge } from '../src-agent/mcp/stdio-bridge';
import { McpRegistry } from '../src-agent/mcp/registry';
import { createMcpHandler } from '../src-agent/mcp/server';
import { resolveAgy } from '../src-agent/resolve';
import { AGENT_PROTOCOL, type HostMessage, type Item, type ThreadInfo, type Turn } from '../src-ui/agent/protocol';

const dirs: string[] = [];
async function makeTempDir(prefix: string): Promise<string> {
  const dir = await mkdtemp(join(tmpdir(), prefix));
  dirs.push(dir);
  return dir;
}

afterEach(async () => {
  while (dirs.length) {
    const dir = dirs.pop()!;
    await rm(dir, { recursive: true, force: true });
  }
});

describe('ACP clientPolicy (symlink-safe workspace containment)', () => {
  test('enforces read/edit/execute rules and blocks symlink escapes & dangling links', async () => {
    const root = await makeTempDir('iron-acp-policy-');
    const ws = join(root, 'workspace');
    const outside = join(root, 'outside');
    await mkdir(ws, { recursive: true });
    await mkdir(outside, { recursive: true });
    await writeFile(join(ws, 'a.txt'), 'ok');
    await writeFile(join(outside, 'secret.txt'), 'nope');
    await symlink(outside, join(ws, 'escape-link'));
    await symlink(join(outside, 'missing-target'), join(ws, 'dangling-link'));

    // Reads always allow in every mode.
    expect(acpPermissionDisposition('supervised', ws, { kind: 'read', rawInput: { path: '../outside/secret.txt' } })).toBe('allow');
    expect(acpPermissionDisposition('supervised', ws, { kind: 'search' })).toBe('allow');

    // Full access allows edits & commands; supervised asks for both.
    expect(acpPermissionDisposition('full-access', ws, { kind: 'execute' })).toBe('allow');
    expect(acpPermissionDisposition('supervised', ws, { kind: 'edit', rawInput: { path: 'a.txt' } })).toBe('ask');

    // auto-edit allows verified in-workspace edits (existing & new files) and asks for everything else.
    expect(acpPermissionDisposition('auto-edit', ws, { kind: 'edit', rawInput: { path: 'a.txt' } })).toBe('allow');
    expect(acpPermissionDisposition('auto-edit', ws, { kind: 'edit', rawInput: { path: 'nested/new-file.ts' } })).toBe('allow');
    expect(acpPermissionDisposition('auto-edit', ws, { kind: 'execute', rawInput: { path: 'a.txt' } })).toBe('ask');
    expect(acpPermissionDisposition('auto-edit', ws, { kind: 'edit', rawInput: { path: '../outside/secret.txt' } })).toBe('ask');
    expect(acpPermissionDisposition('auto-edit', ws, { kind: 'edit', rawInput: { path: 'escape-link/secret.txt' } })).toBe('ask');
    expect(acpPermissionDisposition('auto-edit', ws, { kind: 'edit', rawInput: { path: 'dangling-link' } })).toBe('ask');
    expect(acpPermissionDisposition('auto-edit', ws, { kind: 'edit', rawInput: { path: '~/outside.txt' } })).toBe('ask');
    expect(acpPermissionDisposition('auto-edit', ws, { kind: 'edit', rawInput: { path: 'bad\0path.txt' } })).toBe('ask');

    // Diff content checks move/add/modify/unknown operations.
    expect(acpChangedPathsOfToolCall({
      content: [{ type: 'diff', changes: [{ operation: 'move', oldPath: 'a.txt', path: 'b.txt' }] }],
    })).toEqual(['a.txt', 'b.txt']);
    expect(acpChangedPathsOfToolCall({
      content: [{ type: 'diff', changes: [{ operation: 'unknown_op', path: 'a.txt' }] }],
    })).toBe('unknown');
  });

  test('parseAcpVersion handles agy_acp_server_ prefix (TR-AG-2)', () => {
    expect(parseAcpVersion('agy_acp_server_1.5.30')).toEqual([1, 5, 30]);
    expect(parseAcpVersion('v2.0.1')).toEqual([2, 0, 1]);
    expect(parseAcpVersion('invalid')).toBeUndefined();
  });
});

describe('Stdio-to-HTTP MCP bridge (TR-ACP-22)', () => {
  test('relays initialize, tools/list, tools/call (with U+2028/U+2029) and sends DELETE on EOF', async () => {
    const dataDir = await makeTempDir('iron-mcp-bridge-');
    let port = 0;
    const registry = new McpRegistry(() => `http://127.0.0.1:${port}/mcp`);
    let deleteSeen = false;
    const handler = createMcpHandler({
      registry,
      dataDir,
      relay: async (_tid, tool, args) => ({ echoed: tool, args }),
      sendCard: () => {},
      askUser: async () => ({ answers: {} }),
      showHtml: () => {},
    });
    const server = Bun.serve({
      port: 0,
      hostname: '127.0.0.1',
      fetch(req) {
        if (req.method === 'DELETE') deleteSeen = true;
        return handler(req);
      },
    });
    port = server.port ?? 0;

    try {
      const issued = registry.issue({ threadId: 't-bridge', provider: 'antigravity' });
      const input = new PassThrough();
      const lines: string[] = [];
      const output = { write(chunk: string) { lines.push(chunk); return true; } };

      const bridgeDone = runMcpStdioBridge({
        endpoint: issued.endpoint,
        authorization: issued.authorizationHeader,
        input,
        output,
      });

      input.write(`${JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18' } })}\n`);
      input.write(`${JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' })}\n`);
      // Send a tool call containing raw U+2028/U+2029 which node:readline would corrupt.
      input.write(`${JSON.stringify({ jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'iron_help', arguments: { query: 'line\u2028sep\u2029ok' } } })}\n`);
      input.write(`${JSON.stringify({ jsonrpc: '2.0', id: 3, method: 'tools/list', params: {} })}\n`);
      input.end();

      await bridgeDone;
      const replies = lines.join('').trim().split('\n').map(l => JSON.parse(l));
      const initReply = replies.find(r => r.id === 1);
      const helpReply = replies.find(r => r.id === 2);
      const listReply = replies.find(r => r.id === 3);

      expect(initReply?.result?.serverInfo?.name).toBe('iron');
      expect(helpReply?.result?.content?.[0]?.text).toContain('line\\u2028sep\\u2029ok'.replace('\\u2028', '\u2028').replace('\\u2029', '\u2029'));
      expect(listReply?.result?.tools?.some((t: any) => t.name === 'iron_run')).toBe(true);
      expect(deleteSeen).toBe(true);
    } finally {
      server.stop(true);
    }
  });
});

/** Mock ACP agent script supporting both Antigravity (HTTP MCP) and generic (stdio MCP bridge) modes. */
const MOCK_ACP_SCRIPT = `#!/usr/bin/env bun
import { spawn } from 'node:child_process';

const MODE = process.env.MOCK_ACP_MODE ?? 'antigravity';
let mcpHttp = null;
let mcpStdio = null;
let activePromptId = null;
let cancelSeen = false;
let nextServerReq = 500;
const pendingClientReplies = new Map();

function send(obj) { process.stdout.write(JSON.stringify(obj) + '\\n'); }
function notify(method, params) { send({ jsonrpc: '2.0', method, params }); }
function requestClient(method, params) {
  const id = nextServerReq++;
  return new Promise((resolve, reject) => {
    pendingClientReplies.set(id, { resolve, reject });
    send({ jsonrpc: '2.0', id, method, params });
  });
}

async function callHttpMcp(name, args) {
  const headers = { 'content-type': 'application/json' };
  for (const h of mcpHttp.headers ?? []) headers[h.name] = h.value;
  const r = await fetch(mcpHttp.url, {
    method: 'POST',
    headers,
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }),
  });
  return r.json();
}

async function callStdioMcp(name, args) {
  const env = { ...process.env };
  for (const entry of mcpStdio.env ?? []) env[entry.name] = entry.value;
  const child = spawn(mcpStdio.command, mcpStdio.args ?? [], { env, stdio: ['pipe', 'pipe', 'pipe'] });
  const out = [];
  let buf = '';
  const got = new Promise((resolve, reject) => {
    child.stdout.on('data', chunk => {
      buf += chunk.toString('utf8');
      let nl;
      while ((nl = buf.indexOf('\\n')) >= 0) {
        const line = buf.slice(0, nl).trim();
        buf = buf.slice(nl + 1);
        if (!line) continue;
        const msg = JSON.parse(line);
        out.push(msg);
        if (msg.id === 2) resolve(msg);
      }
    });
    child.on('error', reject);
    setTimeout(() => reject(new Error('stdio mcp timeout')), 8000);
  });
  child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18' } }) + '\\n');
  child.stdin.write(JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' }) + '\\n');
  child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name, arguments: args } }) + '\\n');
  child.stdin.end();
  const reply = await got;
  child.kill();
  return reply;
}

let buf = '';
process.stdin.on('data', chunk => {
  buf += chunk.toString('utf8');
  let nl;
  while ((nl = buf.indexOf('\\n')) >= 0) {
    const line = buf.slice(0, nl).trim();
    buf = buf.slice(nl + 1);
    if (!line) continue;
    const msg = JSON.parse(line);
    void handle(msg);
  }
});

async function handle(msg) {
  if (msg.id !== undefined && msg.method === undefined) {
    const p = pendingClientReplies.get(msg.id);
    if (p) { pendingClientReplies.delete(msg.id); p.resolve(msg.result); }
    return;
  }
  const { id, method, params } = msg;

  if (method === 'initialize') {
    // Emit a stray non-JSON line and blank line (TR-ACP-3).
    process.stdout.write('\\nwarning: mock acp banner\\n');
    send({
      jsonrpc: '2.0',
      id,
      result: {
        protocolVersion: 1,
        agentInfo: { name: MODE === 'antigravity' ? 'agy_acp_server' : 'generic-acp', version: MODE === 'antigravity' ? 'agy_acp_server_1.5.30' : '1.0.0' },
        agentCapabilities: MODE === 'antigravity'
          ? { _meta: { antigravity: { systemPrompt: { append: true } } } } // TR-AG-6: no mcpCapabilities advertised
          : { mcpCapabilities: { http: false } },
      },
    });
    return;
  }

  if (method === 'authenticate') {
    send({ jsonrpc: '2.0', id, result: {} });
    return;
  }

  if (method === 'session/new') {
    const servers = params?.mcpServers ?? [];
    for (const s of servers) {
      if (s.type === 'http') mcpHttp = s;
      else if (s.command) mcpStdio = s;
    }
    if (MODE === 'antigravity') {
      if (process.env.AGY_CLI_DISABLE_AUTO_UPDATE !== 'true') throw new Error('Missing AGY_CLI_DISABLE_AUTO_UPDATE=true');
      if (!params?._meta?.antigravity?.eagerMcpServers?.includes('iron')) throw new Error('Missing eagerMcpServers');
      if (!params?._meta?.antigravity?.systemPrompt?.append) throw new Error('Missing systemPrompt.append');
    }
    send({ jsonrpc: '2.0', id, result: { sessionId: 'acp-sess-1' } });
    return;
  }

  if (method === 'session/cancel') {
    // TR-ACP-2: notification must NOT carry an id!
    if ('id' in msg) throw new Error('session/cancel carried an id');
    cancelSeen = true;
    if (activePromptId !== null) {
      const pid = activePromptId;
      activePromptId = null;
      send({ jsonrpc: '2.0', id: pid, result: { stopReason: 'cancelled' } });
    }
    return;
  }

  if (method === 'session/prompt') {
    const text = params?.prompt?.[0]?.text ?? '';
    activePromptId = id;
    // TR-ACP-15: echo user message (must be swallowed by driver).
    notify('session/update', { sessionId: 'acp-sess-1', update: { sessionUpdate: 'user_message', content: { type: 'text', text } } });

    if (text.includes('USE_MCP')) {
      notify('session/update', { sessionId: 'acp-sess-1', update: { sessionUpdate: 'agent_thought_chunk', content: { type: 'text', text: 'Checking Iron SDK...' } } });
      notify('session/update', { sessionId: 'acp-sess-1', update: { sessionUpdate: 'tool_call', toolCallId: 'tc-1', kind: 'execute', title: 'run_command', rawInput: { cmd: 'false' }, status: 'inProgress' } });
      // TR-ACP-17: empty rawInput preserves previous; TR-AG-14: exit_code 1 flips completed to failed.
      notify('session/update', { sessionId: 'acp-sess-1', update: { sessionUpdate: 'tool_call_update', toolCallId: 'tc-1', rawInput: {}, status: 'completed', rawOutput: { exit_code: 1, text: 'failed cmd' } } });
      const mcpRes = mcpHttp
        ? await callHttpMcp('iron_help', { query: 'tx' })
        : await callStdioMcp('iron_help', { query: 'tx' });
      const summary = mcpRes?.result?.content?.[0]?.text ?? JSON.stringify(mcpRes);
      notify('session/update', { sessionId: 'acp-sess-1', update: { sessionUpdate: 'agent_message_chunk', messageId: 'm1', content: { type: 'text', text: 'MCP=' } } });
      notify('session/update', { sessionId: 'acp-sess-1', update: { sessionUpdate: 'agent_message_chunk', messageId: 'm1', content: { type: 'text', text: summary } } });
      activePromptId = null;
      send({ jsonrpc: '2.0', id, result: { stopReason: 'end_turn' } });
      return;
    }

    if (text.includes('ASK_AND_APPROVE')) {
      // 1) TR-AG-12: ask_question with q10 before q2 to verify numeric sorting.
      const qRes = await requestClient('session/request_permission', {
        sessionId: 'acp-sess-1',
        toolCall: {
          toolCallId: 'interaction_42',
          kind: 'other',
          title: 'ask_question',
          rawInput: {
            questions: [
              { id: 'q10', question: 'Tenth?', options: ['Ten'] },
              { id: 'q2', question: 'Second?', options: ['Two'] },
            ],
          },
        },
        options: [{ optionId: 'opt-answer', kind: 'allow_once', name: 'Submit' }],
      });
      // 2) Supervised command approval with only allow_once offered (TR-ACP-18 fallback on allow-session).
      const p1 = await requestClient('session/request_permission', {
        sessionId: 'acp-sess-1',
        toolCall: { toolCallId: 'cmd-1', kind: 'execute', title: 'Run shell', rawInput: { cmd: 'echo hi' } },
        options: [
          { optionId: 'only-once-id', kind: 'allow_once', name: 'Allow once' },
          { optionId: 'reject-id', kind: 'reject_once', name: 'Reject' },
        ],
      });
      // 3) Second command of same kind should auto-allow via sessionAllowances!
      const p2 = await requestClient('session/request_permission', {
        sessionId: 'acp-sess-1',
        toolCall: { toolCallId: 'cmd-2', kind: 'execute', title: 'Run shell 2', rawInput: { cmd: 'echo two' } },
        options: [{ optionId: 'second-once-id', kind: 'allow_once', name: 'Allow once' }],
      });
      notify('session/update', {
        sessionId: 'acp-sess-1',
        update: {
          sessionUpdate: 'agent_message_chunk',
          content: { type: 'text', text: JSON.stringify({ q: qRes?.answers, p1: p1?.outcome?.optionId, p2: p2?.outcome?.optionId }) },
        },
      });
      activePromptId = null;
      send({ jsonrpc: '2.0', id, result: { stopReason: 'end_turn' } });
      return;
    }

    if (text.includes('QUOTA_ERROR')) {
      notify('session/update', { sessionId: 'acp-sess-1', update: { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: 'QUOTA_EXHAUSTED: try again later' } } });
      activePromptId = null;
      send({ jsonrpc: '2.0', id, result: { stopReason: 'refusal' } });
      return;
    }

    if (text.includes('WAIT_FOR_STOP')) {
      notify('session/update', { sessionId: 'acp-sess-1', update: { sessionUpdate: 'tool_call', toolCallId: 'slow-1', kind: 'execute', title: 'sleep', status: 'in_progress' } });
      // Wait for session/cancel notification.
      setTimeout(() => {
        if (activePromptId === id) {
          activePromptId = null;
          send({ jsonrpc: '2.0', id, result: { stopReason: 'end_turn' } });
        }
      }, 5000);
      return;
    }

    activePromptId = null;
    send({ jsonrpc: '2.0', id, result: { stopReason: 'end_turn' } });
  }
}
`;

async function writeMockAcp(dir: string): Promise<string> {
  const scriptPath = join(dir, 'mock-acp');
  await writeFile(scriptPath, MOCK_ACP_SCRIPT, 'utf8');
  await chmod(scriptPath, 0o755);
  return scriptPath;
}

function waitFor<T>(cond: () => T | undefined | false, timeoutMs = 8000): Promise<T> {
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

describe('ACP driver end-to-end (Antigravity HTTP MCP + Generic stdio MCP bridge)', () => {
  test('Antigravity ACP drives HTTP /mcp relay, numeric questions, approvals, quota, and interrupt', async () => {
    const dir = await makeTempDir('iron-acp-agy-');
    const mockAcp = await writeMockAcp(dir);
    const token = 'a'.repeat(40);
    const host = await startHost({
      token,
      origins: ['http://localhost:5185'],
      dataDir: join(dir, 'data'),
      claude: { executable: null, env: process.env },
      antigravity: { executable: mockAcp, version: '1.5.30', env: { ...process.env, MOCK_ACP_MODE: 'antigravity' } },
      autoProbe: false,
      port: 0,
    });

    const events: HostMessage[] = [];
    const ws = new WebSocket(`ws://127.0.0.1:${host.port}/ws`, [AGENT_PROTOCOL, token]);
    ws.onmessage = (ev) => {
      const msg = JSON.parse(String(ev.data)) as HostMessage;
      events.push(msg);
      if (msg.type === 'tool_call') {
        ws.send(JSON.stringify({ type: 'tool_result', callId: msg.callId, ok: true, result: `help:${msg.args.query}` }));
      }
    };

    try {
      await waitFor(() => events.find(e => e.type === 'hello'));
      const tid = 'thread-agy-1';
      ws.send(JSON.stringify({ type: 'create', thread: { id: tid, provider: 'antigravity', cwd: dir, mode: 'supervised' } }));
      await waitFor(() => events.find(e => e.type === 'thread' && e.thread.id === tid));

      // Turn 1: HTTP MCP call + tool_call_update merge + exit_code failure + swallowed user_message echo.
      ws.send(JSON.stringify({ type: 'send', threadId: tid, text: 'USE_MCP' }));
      const turn1 = await waitFor(() => events.findLast(e => e.type === 'turn' && e.threadId === tid && e.turn.status !== 'running'));
      expect(turn1).toMatchObject({ type: 'turn', turn: { status: 'completed' } });
      const items1 = events.filter((e): e is Extract<HostMessage, { type: 'item' }> => e.type === 'item' && e.threadId === tid);
      const deltas1 = events.filter((e): e is Extract<HostMessage, { type: 'delta' }> => e.type === 'delta' && e.threadId === tid);
      // Only 1 user item (from host), echoed user_message swallowed.
      expect(items1.filter(e => e.item.kind === 'user')).toHaveLength(1);
      // Tool call preserved rawInput and failed on exit_code: 1.
      const toolUpdates = items1.filter(e => e.item.kind === 'tool' && e.item.name === 'run_command');
      const finalTool = toolUpdates.at(-1)?.item;
      expect(finalTool?.kind === 'tool' && finalTool.status).toBe('failed');
      expect(finalTool?.kind === 'tool' && finalTool.input).toEqual({ cmd: 'false' });
      // Assistant text received MCP relay output.
      const assistantStart = items1.find(e => e.item.kind === 'assistant');
      const fullAssistant = (assistantStart?.item.kind === 'assistant' ? assistantStart.item.text : '')
        + deltas1.filter(d => d.itemId === assistantStart?.item.id).map(d => d.text).join('');
      expect(fullAssistant).toContain('help:tx');

      // Turn 2: numeric-sorted ask_question (q2 before q10) + supervised approval allow-session fallback.
      const before2 = events.length;
      ws.send(JSON.stringify({ type: 'send', threadId: tid, text: 'ASK_AND_APPROVE' }));
      const qCard = await waitFor(() =>
        events.slice(before2).find(e => e.type === 'item' && e.item.kind === 'request' && e.item.body.type === 'question' && e.item.status === 'pending'),
      );
      expect(qCard.type === 'item' && qCard.item.kind === 'request' && qCard.item.body.type === 'question' && qCard.item.body.questions.map(q => q.id)).toEqual(['q2', 'q10']);
      if (qCard.type === 'item') {
        ws.send(JSON.stringify({ type: 'respond', threadId: tid, requestId: qCard.item.id, response: { answers: { q2: 'Two', q10: 'Ten' } } }));
      }
      const pCard = await waitFor(() =>
        events.slice(before2).find(e => e.type === 'item' && e.item.kind === 'request' && e.item.body.type === 'approval' && e.item.status === 'pending'),
      );
      if (pCard.type === 'item') {
        ws.send(JSON.stringify({ type: 'respond', threadId: tid, requestId: pCard.item.id, response: { decision: 'allow-session' } }));
      }
      const turn2 = await waitFor(() =>
        events.slice(before2).findLast(e => e.type === 'turn' && e.threadId === tid && e.turn.status !== 'running'),
      );
      expect(turn2.type === 'turn' && turn2.turn.status).toBe('completed');
      const a2 = events.slice(before2).find(e => e.type === 'item' && e.item.kind === 'assistant');
      const payload2 = JSON.parse(a2?.type === 'item' && a2.item.kind === 'assistant' ? a2.item.text : '{}');
      expect(payload2).toEqual({ q: { q2: 'Two', q10: 'Ten' }, p1: 'only-once-id', p2: 'second-once-id' });

      // Turn 3: quota refusal classified as usage_limit.
      const before3 = events.length;
      ws.send(JSON.stringify({ type: 'send', threadId: tid, text: 'QUOTA_ERROR' }));
      const turn3 = await waitFor(() =>
        events.slice(before3).findLast(e => e.type === 'turn' && e.threadId === tid && e.turn.status !== 'running'),
      );
      expect(turn3.type === 'turn' && turn3.turn.status).toBe('failed');
      expect(turn3.type === 'turn' && turn3.turn.reason).toBe('usage_limit');

      // Turn 4: interrupt sends session/cancel without id and settles open tool.
      const before4 = events.length;
      ws.send(JSON.stringify({ type: 'send', threadId: tid, text: 'WAIT_FOR_STOP' }));
      await waitFor(() => events.slice(before4).find(e => e.type === 'item' && e.item.kind === 'tool' && e.item.status === 'running'));
      ws.send(JSON.stringify({ type: 'interrupt', threadId: tid }));
      const turn4 = await waitFor(() =>
        events.slice(before4).findLast(e => e.type === 'turn' && e.threadId === tid && e.turn.status !== 'running'),
      );
      expect(turn4.type === 'turn' && turn4.turn.status).toBe('interrupted');
      const settledTool = events.slice(before4).findLast(e => e.type === 'item' && e.item.kind === 'tool' && e.item.name === 'sleep');
      expect(settledTool?.type === 'item' && settledTool.item.kind === 'tool' && settledTool.item.status).toBe('failed');
    } finally {
      ws.close();
      await host.stop();
    }
  });

  test('Generic ACP agent without HTTP MCP uses iron-agent-host --mcp-stdio-bridge end-to-end', async () => {
    const dir = await makeTempDir('iron-acp-generic-');
    const mockAcp = await writeMockAcp(dir);
    let port = 0;
    const registry = new McpRegistry(() => `http://127.0.0.1:${port}/mcp`);
    const handler = createMcpHandler({
      registry,
      dataDir: dir,
      relay: async (_tid, tool, args) => ({ viaStdioBridge: true, tool, args }),
      sendCard: () => {},
      askUser: async () => ({ answers: {} }),
      showHtml: () => {},
    });
    const server = Bun.serve({ port: 0, hostname: '127.0.0.1', fetch: handler });
    port = server.port ?? 0;

    const thread: ThreadInfo = {
      id: 't-gen',
      provider: 'antigravity',
      cwd: dir,
      mode: 'full-access',
      title: 'Generic',
      createdAt: Date.now(),
      updatedAt: Date.now(),
      status: 'idle',
    };
    const items: Item[] = [];
    const deltas: { id: string; text: string }[] = [];
    const turns: Turn[] = [];
    const issued = registry.issue({ threadId: 't-gen', provider: 'antigravity' });

    const session = acpSession(thread, {
      item: i => items.push(i),
      delta: (id, text) => deltas.push({ id, text }),
      turn: t => turns.push(t),
      thread: () => {},
    }, {
      executable: mockAcp,
      args: [],
      env: { ...process.env, MOCK_ACP_MODE: 'generic' },
      instructions: 'Iron test',
      mcp: issued,
      flavor: 'generic',
      acceptsUnadvertisedHttpMcp: false,
    });

    try {
      session.send({ id: 'turn-gen-1', status: 'running', startedAt: Date.now() }, 'USE_MCP');
      const done = await waitFor(() => turns.find(t => t.status !== 'running'), 10_000);
      expect(done.status).toBe('completed');
      const a = items.find(i => i.kind === 'assistant');
      const text = (a?.kind === 'assistant' ? a.text : '') + deltas.filter(d => d.id === a?.id).map(d => d.text).join('');
      expect(text).toContain('"viaStdioBridge": true');
    } finally {
      await session.close();
      server.stop(true);
    }
  });

  test('Real installed agy acp responds to passive initialize handshake (zero quota)', async () => {
    const agy = await resolveAgy().catch(() => null);
    if (!agy) return;
    const dir = await makeTempDir('iron-agy-live-init-');
    const client = new AcpStdioClient(agy, ['acp'], dir, {
      ...process.env,
      AGY_CLI_DISABLE_AUTO_UPDATE: 'true',
    });
    try {
      const res = await client.request('initialize', {
        protocolVersion: 1,
        clientInfo: { name: 'iron-test', title: 'Iron Test', version: '0.1.0' },
        clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false },
      }, 20_000) as Record<string, unknown>;
      expect(res).toBeTruthy();
      expect(typeof res.protocolVersion).toBe('number');
    } finally {
      await client.close();
    }
  });
});
