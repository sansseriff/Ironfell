import { describe, expect, test } from 'bun:test';
import { chmod, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { AGENT_PROTOCOL, type HostMessage, type Item, type Turn } from '../src-ui/agent/protocol';
import { CodexAppServerClient, codexTurnPolicy, sanitizeCodexText } from '../src-agent/codex';
import { startHost } from '../src-agent/host';
import { resolveCodex } from '../src-agent/resolve';

describe('Codex helpers', () => {
  test('sanitizeCodexText replaces lone surrogates while keeping valid surrogate pairs (TR-CX-28)', () => {
    expect(sanitizeCodexText('a\uD800b')).toBe('a\uFFFDb');
    expect(sanitizeCodexText('a\uDC00b')).toBe('a\uFFFDb');
    expect(sanitizeCodexText('rocket 🚀 ok')).toBe('rocket 🚀 ok');
  });

  test('codexTurnPolicy maps modes to native approval & sandbox policies (TR-CX-18)', () => {
    expect(codexTurnPolicy('supervised')).toEqual({ approvalPolicy: 'untrusted', sandboxPolicy: { type: 'readOnly' } });
    expect(codexTurnPolicy('auto-edit')).toEqual({ approvalPolicy: 'on-request', sandboxPolicy: { type: 'workspaceWrite' } });
    const full = codexTurnPolicy('full-access');
    expect(full.sandboxPolicy).toEqual({ type: 'dangerFullAccess' });
    expect((full.approvalPolicy as any).granular.mcp_elicitations).toBe(true);
  });
});

/** A runnable mock `codex` CLI implementing `app-server` over stdio JSON-RPC. */
const MOCK_CODEX_SCRIPT = `#!/usr/bin/env bun
const decoder = new TextDecoder();
let buf = '';
let mcpConfig = null;
let threadSeq = 0;
let turnSeq = 0;
let nextServerId = 1000;
const serverReplies = new Map();

const write = (msg) => process.stdout.write(JSON.stringify(msg) + '\\n');
const requestClient = (method, params) =>
  new Promise((resolve) => {
    const id = ++nextServerId;
    serverReplies.set(id, resolve);
    write({ id, method, params });
  });

async function handle(msg) {
  if (msg.id !== undefined && !msg.method) {
    const cb = serverReplies.get(msg.id);
    if (cb) { serverReplies.delete(msg.id); cb(msg.result ?? msg.error); }
    return;
  }
  switch (msg.method) {
    case 'initialize':
      // Emit a stray non-JSON launcher line first to verify TR-CX-1 tolerance.
      process.stdout.write('warning: shim notice before json\\n');
      write({ id: msg.id, result: { userAgent: 'codex-cli/0.178.0-alpha.5 (macOS)' } });
      return;
    case 'initialized':
      return;
    case 'thread/start': {
      const id = 'codex-thread-' + (++threadSeq);
      mcpConfig = msg.params?.config?.['mcp_servers.iron'] ?? null;
      write({ id: msg.id, result: { thread: { id }, model: msg.params?.model ?? 'gpt-6.3-astra' } });
      return;
    }
    case 'turn/start': {
      const turnId = 'codex-turn-' + (++turnSeq);
      const threadId = msg.params.threadId;
      const text = msg.params?.input?.[0]?.text ?? '';
      const hasContext = !!msg.params?.additionalContext?.iron?.value;
      write({ id: msg.id, result: { turn: { id: turnId, status: 'inProgress' } } });
      write({ method: 'turn/started', params: { threadId, turn: { id: turnId, status: 'inProgress' } } });

      if (text.includes('CALL_MCP')) {
        // Call Iron's real loopback /mcp server using the injected bearer token.
        const mcpRes = await fetch(mcpConfig.url, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', ...(mcpConfig.http_headers ?? {}) },
          body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'iron_run', arguments: { script: 'return 123;' } } }),
        }).then(r => r.json());
        const capRes = await fetch(mcpConfig.url, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', ...(mcpConfig.http_headers ?? {}) },
          body: JSON.stringify({ jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'iron_capture', arguments: { composition: 'Main' } } }),
        }).then(r => r.json());
        write({ method: 'item/started', params: { threadId, turnId, item: { id: 'mcp-1', type: 'mcpToolCall', server: 'iron', tool: 'iron_run', arguments: { script: 'return 123;' } } } });
        write({ method: 'item/completed', params: { threadId, turnId, item: { id: 'mcp-1', type: 'mcpToolCall', server: 'iron', tool: 'iron_run', arguments: { script: 'return 123;' }, status: 'completed', result: mcpRes.result } } });
        write({ method: 'item/started', params: { threadId, turnId, item: { id: 'mcp-2', type: 'mcpToolCall', server: 'iron', tool: 'iron_capture', arguments: { composition: 'Main' } } } });
        write({ method: 'item/completed', params: { threadId, turnId, item: { id: 'mcp-2', type: 'mcpToolCall', server: 'iron', tool: 'iron_capture', arguments: { composition: 'Main' }, status: 'completed', result: capRes.result } } });
        write({ method: 'error', params: { threadId, turnId, willRetry: true, error: { message: 'transient blip' } } });
        write({ method: 'item/agentMessage/delta', params: { threadId, turnId, itemId: 'msg-1', delta: 'MCP ' } });
        write({ method: 'item/agentMessage/delta', params: { threadId, turnId, itemId: 'msg-1', delta: hasContext ? 'OK' : 'NO_CTX' } });
        write({ method: 'item/completed', params: { threadId, turnId, item: { id: 'msg-1', type: 'agentMessage', text: hasContext ? 'MCP OK' : 'MCP NO_CTX' } } });
        write({ method: 'turn/completed', params: { threadId, turn: { id: turnId, status: 'completed' } } });
        return;
      }

      if (text.includes('ASK_AND_APPROVE')) {
        const approval1 = await requestClient('item/commandExecution/requestApproval', { threadId, turnId, itemId: 'cmd-1', approvalId: 'app-1', command: 'echo hi', cwd: '.' });
        // Second call verifies acceptForSession is remembered without prompting again (TR-CX-19).
        const approval2 = await requestClient('item/commandExecution/requestApproval', { threadId, turnId, itemId: 'cmd-2', approvalId: 'app-2', command: 'echo hi2', cwd: '.' });
        const input = await requestClient('item/tool/requestUserInput', { threadId, turnId, itemId: 'q-1', questions: [{ id: 'color', header: 'Color', question: 'Favorite color?', options: [{ label: 'Blue' }, { label: 'Red' }] }] });
        const chosen = input?.answers?.color?.answers?.[0] ?? 'none';
        write({ method: 'item/completed', params: { threadId, turnId, item: { id: 'msg-2', type: 'agentMessage', text: \`approved=\${approval1.decision}/\${approval2.decision} color=\${chosen}\` } } });
        write({ method: 'turn/completed', params: { threadId, turn: { id: turnId, status: 'completed' } } });
        return;
      }

      if (text.includes('QUOTA_ERROR')) {
        write({ method: 'item/started', params: { threadId, turnId, item: { id: 'cmd-hang', type: 'commandExecution', command: 'sleep 10' } } });
        write({ method: 'turn/completed', params: { threadId, turn: { id: turnId, status: 'failed', error: { message: 'Usage limit reached', codexErrorInfo: 'usageLimitExceeded' } } } });
        return;
      }

      if (text.includes('WAIT_INTERRUPT')) {
        write({ method: 'item/started', params: { threadId, turnId, item: { id: 'cmd-wait', type: 'commandExecution', command: 'sleep 60' } } });
        return;
      }
      return;
    }
    case 'turn/interrupt':
      write({ id: msg.id, result: {} });
      write({ method: 'turn/completed', params: { threadId: msg.params.threadId, turn: { id: msg.params.turnId, status: 'interrupted' } } });
      return;
    case 'thread/backgroundTerminals/list':
      write({ id: msg.id, result: { terminals: [] } });
      return;
    default:
      if (msg.id !== undefined) write({ id: msg.id, result: {} });
  }
}

for await (const chunk of Bun.stdin.stream()) {
  buf += decoder.decode(chunk, { stream: true });
  let nl;
  while ((nl = buf.indexOf('\\n')) >= 0) {
    const line = buf.slice(0, nl).trim();
    buf = buf.slice(nl + 1);
    if (!line) continue;
    void handle(JSON.parse(line));
  }
}
`;

describe('Codex driver end-to-end with mock app-server + real iron MCP', () => {
  test('drives MCP calls, approvals, questions, quota classification, and interrupt', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'iron-codex-test-'));
    const fakeCodex = join(dir, 'codex.js');
    await writeFile(fakeCodex, MOCK_CODEX_SCRIPT, 'utf8');
    await chmod(fakeCodex, 0o755);

    const token = 'c'.repeat(48);
    const host = await startHost({
      token,
      origins: [],
      dataDir: join(dir, 'data'),
      claude: { executable: null, env: {} },
      codex: { executable: fakeCodex, version: '0.178.0-alpha.5', env: { ...process.env } },
    });

    const items = new Map<string, Item>();
    const turns = new Map<string, Turn>();
    const waiters: (() => void)[] = [];
    const relayedTools: string[] = [];

    const ws = new WebSocket(`ws://127.0.0.1:${host.port}/ws`, [AGENT_PROTOCOL, token]);
    await new Promise<void>((resolve, reject) => {
      ws.onopen = () => resolve();
      ws.onerror = () => reject(new Error('WS failed'));
    });
    ws.onmessage = (ev) => {
      const msg = JSON.parse(String(ev.data)) as HostMessage;
      if (msg.type === 'item') items.set(msg.item.id, msg.item);
      if (msg.type === 'delta') {
        const it = items.get(msg.itemId);
        if (it && (it.kind === 'assistant' || it.kind === 'reasoning')) it.text += msg.text;
      }
      if (msg.type === 'turn') turns.set(msg.turn.id, msg.turn);
      if (msg.type === 'tool_call') {
        relayedTools.push(msg.tool);
        const result = msg.tool === 'iron_capture'
          ? { node: '#1', pixels: { uniform: false }, data: 'iVBORw0KGgo=', mediaType: 'image/png' }
          : { ok: true, logs: [], returned: 123 };
        ws.send(JSON.stringify({ type: 'tool_result', callId: msg.callId, ok: true, result }));
      }
      for (const wake of waiters.splice(0)) wake();
    };

    const until = <T>(pred: () => T | undefined, timeoutMs = 10_000): Promise<T> =>
      new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('Timed out')), timeoutMs);
        const check = () => {
          const hit = pred();
          if (hit === undefined) return false;
          clearTimeout(timer);
          resolve(hit);
          return true;
        };
        if (!check()) waiters.push(function again() { if (!check()) waiters.push(again); });
      });

    try {
      // 1. Full access + MCP calls + lone surrogate sanitization + willRetry notice.
      ws.send(JSON.stringify({ type: 'create', thread: { id: 'cx-1', provider: 'codex', cwd: dir, mode: 'full-access' } }));
      ws.send(JSON.stringify({ type: 'send', threadId: 'cx-1', text: 'CALL_MCP with surrogate \uD800' }));
      const turn1 = await until(() => [...turns.values()].find(t => t.status !== 'running'));
      expect(turn1.error).toBeUndefined();
      expect(turn1.status).toBe('completed');
      expect(relayedTools).toEqual(['iron_run', 'iron_capture']);
      const msg1 = [...items.values()].find(i => i.kind === 'assistant' && i.text.includes('MCP OK'));
      expect(msg1).toBeDefined();

      // 2. Supervised approval (allow-session remembered) + requestUserInput.
      turns.clear();
      ws.send(JSON.stringify({ type: 'configure', threadId: 'cx-1', mode: 'supervised' }));
      ws.send(JSON.stringify({ type: 'send', threadId: 'cx-1', text: 'ASK_AND_APPROVE' }));
      const approvalReq = await until(() => [...items.values()].find((i): i is Extract<Item, { kind: 'request' }> => i.kind === 'request' && i.status === 'pending' && i.body.type === 'approval'));
      ws.send(JSON.stringify({ type: 'respond', threadId: 'cx-1', requestId: approvalReq.id, response: { decision: 'allow-session' } }));
      const questionReq = await until(() => [...items.values()].find((i): i is Extract<Item, { kind: 'request' }> => i.kind === 'request' && i.status === 'pending' && i.body.type === 'question'));
      ws.send(JSON.stringify({ type: 'respond', threadId: 'cx-1', requestId: questionReq.id, response: { answers: { 'Favorite color?': 'Blue' } } }));
      const turn2 = await until(() => [...turns.values()].find(t => t.status !== 'running'));
      expect(turn2.status).toBe('completed');
      const msg2 = [...items.values()].find(i => i.kind === 'assistant' && i.text.includes('approved=acceptForSession/acceptForSession color=Blue'));
      expect(msg2).toBeDefined();

      // 3. Quota error classification + open tool settlement (TR-CX-26).
      turns.clear();
      ws.send(JSON.stringify({ type: 'send', threadId: 'cx-1', text: 'QUOTA_ERROR' }));
      const turn3 = await until(() => [...turns.values()].find(t => t.status !== 'running'));
      expect(turn3.status).toBe('failed');
      expect(turn3.reason).toBe('usage_limit');
      expect((items.get('cmd-hang') as any)?.status).toBe('failed');

      // 4. Interrupt mid-turn.
      turns.clear();
      ws.send(JSON.stringify({ type: 'send', threadId: 'cx-1', text: 'WAIT_INTERRUPT' }));
      await until(() => items.get('cmd-wait'));
      ws.send(JSON.stringify({ type: 'interrupt', threadId: 'cx-1' }));
      const turn4 = await until(() => [...turns.values()].find(t => t.status !== 'running'));
      expect(turn4.status).toBe('interrupted');
      expect((items.get('cmd-wait') as any)?.status).toBe('failed');
    } finally {
      ws.close();
      host.stop();
      await rm(dir, { recursive: true, force: true });
    }
  });

  test('real installed codex app-server completes initialize, account/read, and model/list without inference', async () => {
    const codexPath = await resolveCodex().catch(() => null);
    if (!codexPath) return;
    const client = new CodexAppServerClient(
      codexPath,
      ['app-server', '--listen', 'stdio://', '-c', 'thread_unload_delay_secs=0'],
      tmpdir(),
      { ...process.env },
    );
    try {
      const init = await client.request('initialize', {
        clientInfo: { name: 'iron-test', title: 'Iron Test', version: '0.1.0' },
        capabilities: { experimentalApi: true, optOutNotificationMethods: ['turn/diff/updated'] },
      }, 20_000);
      expect(init).toBeDefined();
      client.notify('initialized');
      const account = await client.request('account/read', { refreshToken: false }, 15_000);
      expect(account).toBeDefined();
      const models = await client.request('model/list', {}, 15_000);
      expect(Array.isArray(models?.data) || Array.isArray(models?.models)).toBe(true);
    } finally {
      client.close();
    }
  }, 30_000);
});
