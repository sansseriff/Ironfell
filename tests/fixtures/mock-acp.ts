/**
 * A mock ACP agent for tests: Antigravity mode (HTTP MCP) or generic mode
 * (stdio MCP bridge), chosen by MOCK_ACP_MODE. Used by the ACP driver tests
 * and installed from a fake ACP Registry by the registry tests.
 */
import { chmod, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

/** Mock ACP agent script supporting both Antigravity (HTTP MCP) and generic (stdio MCP bridge) modes. */
export const MOCK_ACP_SCRIPT = `#!/usr/bin/env bun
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

export async function writeMockAcp(dir: string): Promise<string> {
  const scriptPath = join(dir, 'mock-acp');
  await writeFile(scriptPath, MOCK_ACP_SCRIPT, 'utf8');
  await chmod(scriptPath, 0o755);
  return scriptPath;
}

