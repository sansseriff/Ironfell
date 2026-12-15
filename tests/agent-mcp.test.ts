import { describe, expect, test } from 'bun:test';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { AGENT_PROTOCOL, type HostMessage } from '../src-ui/agent/protocol';
import { startHost } from '../src-agent/host';
import { instructions } from '../src-agent/instructions';
import { McpRegistry } from '../src-agent/mcp/registry';
import { transpileScript } from '../src-agent/mcp/server';

describe('McpRegistry', () => {
  test('issues SHA-256 hashed tokens, expires when idle, refreshes on touch, and revokes', () => {
    let clock = 1_000;
    const registry = new McpRegistry(() => 'http://127.0.0.1:9999/mcp', {
      livenessWindowMs: 5_000,
      now: () => clock,
    });
    const issued = registry.issue({ threadId: 't1', provider: 'claude' });
    const rawToken = issued.authorizationHeader.replace(/^Bearer /, '');
    expect(issued.endpoint).toBe('http://127.0.0.1:9999/mcp');
    expect(registry.resolve(rawToken)?.threadId).toBe('t1');
    expect(registry.resolve('wrong-token')).toBeUndefined();

    // Advance past liveness window -> expires permanently until touch.
    clock += 6_000;
    expect(registry.resolve(rawToken)).toBeUndefined();

    // Touching refreshes the expired token.
    registry.touch('t1');
    expect(registry.resolve(rawToken)?.sessionId).toBe(issued.sessionId);

    // Revoking session invalidates it even after touch.
    registry.revokeSession(issued.sessionId);
    registry.touch('t1');
    expect(registry.resolve(rawToken)).toBeUndefined();
  });

  test('revokes by thread without affecting other threads', () => {
    const registry = new McpRegistry(() => 'http://127.0.0.1:1/mcp');
    const a = registry.issue({ threadId: 'a', provider: 'claude' });
    const b = registry.issue({ threadId: 'b', provider: 'claude' });
    registry.revokeThread('a');
    expect(registry.resolve(a.authorizationHeader.slice(7))).toBeUndefined();
    expect(registry.resolve(b.authorizationHeader.slice(7))?.threadId).toBe('b');
  });
});

describe('instructions & transpiler', () => {
  test('instructions with iron MCP stay under Codex 4 KB additionalContext budget (TR-CX-35)', () => {
    const text = instructions({ hasIronMcp: true });
    expect(text).toContain('iron_run');
    expect(text).toContain('iron_capture');
    expect(text).toContain('iron_undo');
    expect(Buffer.byteLength(text, 'utf8')).toBeLessThan(4000);
    expect(instructions({ hasIronMcp: false })).not.toContain('iron_run');
  });

  test('transpileScript strips TypeScript annotations and preserves top-level await/return', () => {
    const js = transpileScript('const x: number = await Promise.resolve(41); return x + 1;');
    expect(js).not.toContain(': number');
    expect(js).toContain('await Promise.resolve(41)');
    expect(js).toContain('return x + 1');
  });
});

describe('iron MCP HTTP server + WebSocket tool relay', () => {
  async function rpc(port: number, auth: string, body: unknown, extraHeaders: Record<string, string> = {}) {
    return fetch(`http://127.0.0.1:${port}/mcp`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        ...(auth ? { Authorization: auth } : {}),
        ...extraHeaders,
      },
      body: JSON.stringify(body),
    });
  }

  test('auth, Origin rejection, tools/list, webview relay, cards, show_html, and blocking ask_user', async () => {
    const dataDir = await mkdtemp(join(tmpdir(), 'iron-mcp-test-'));
    const token = 'a'.repeat(48);
    const host = await startHost({
      token,
      origins: ['http://localhost:5173'],
      dataDir,
      claude: { executable: null, env: {} },
    });

    const events: HostMessage[] = [];
    const ws = new WebSocket(`ws://127.0.0.1:${host.port}/ws`, [AGENT_PROTOCOL, token]);
    await new Promise<void>((resolve, reject) => {
      ws.onopen = () => resolve();
      ws.onerror = () => reject(new Error('WS failed'));
    });

    const waitFor = <T extends HostMessage>(pred: (m: HostMessage) => m is T, timeout = 3000) =>
      new Promise<T>((resolve, reject) => {
        const hit = events.find(pred);
        if (hit) { resolve(hit); return; }
        const timer = setTimeout(() => reject(new Error('Timed out waiting for WS event')), timeout);
        const orig = ws.onmessage;
        ws.onmessage = (ev) => {
          orig?.call(ws, ev);
          const found = events.find(pred);
          if (found) { clearTimeout(timer); resolve(found); }
        };
      });

    ws.onmessage = (ev) => {
      const msg = JSON.parse(String(ev.data)) as HostMessage;
      events.push(msg);
      if (msg.type === 'tool_call') {
        if (msg.tool === 'iron_run') {
          ws.send(JSON.stringify({
            type: 'tool_result',
            callId: msg.callId,
            ok: true,
            result: { ok: true, logs: ['built'], returned: { version: 2 }, images: [{ name: 'preview', mediaType: 'image/png', data: 'iVBORw0KGgo=' }] },
          }));
        } else if (msg.tool === 'iron_capture') {
          ws.send(JSON.stringify({
            type: 'tool_result',
            callId: msg.callId,
            ok: true,
            result: { node: '#1', frame: { composition: '#1' }, pixels: { uniform: false }, data: 'iVBORw0KGgo=', mediaType: 'image/png' },
          }));
        } else if (msg.tool === 'iron_undo') {
          ws.send(JSON.stringify({ type: 'tool_result', callId: msg.callId, ok: true, result: { ok: true } }));
        } else if (msg.tool === 'iron_help') {
          ws.send(JSON.stringify({ type: 'tool_result', callId: msg.callId, ok: true, result: 'tx.rect(...)' }));
        }
      }
    };

    try {
      // Create a thread and issue an MCP credential for it.
      ws.send(JSON.stringify({ type: 'create', thread: { id: 'thread-1', provider: 'claude', cwd: dataDir, mode: 'full-access' } }));
      await waitFor((m): m is Extract<HostMessage, { type: 'thread' }> => m.type === 'thread' && m.thread.id === 'thread-1');

      const cred = host.mcpRegistry.issue({ threadId: 'thread-1', provider: 'claude' });

      // Security: reject Origin header even with valid token, and reject missing/bad token.
      expect((await rpc(host.port, cred.authorizationHeader, { jsonrpc: '2.0', id: 1, method: 'ping' }, { Origin: 'http://evil.example' })).status).toBe(403);
      expect((await rpc(host.port, '', { jsonrpc: '2.0', id: 1, method: 'ping' })).status).toBe(401);
      expect((await rpc(host.port, 'Bearer bad', { jsonrpc: '2.0', id: 1, method: 'ping' })).status).toBe(401);

      // Initialize + notification 202 + tools/list.
      const initRes = await rpc(host.port, cred.authorizationHeader, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18' } });
      expect(initRes.status).toBe(200);
      expect(initRes.headers.get('mcp-session-id')).toBe(cred.sessionId);
      expect((await initRes.json()).result.serverInfo.name).toBe('iron');

      const notifRes = await rpc(host.port, cred.authorizationHeader, { jsonrpc: '2.0', method: 'notifications/initialized' });
      expect(notifRes.status).toBe(202);

      const listBody = await (await rpc(host.port, cred.authorizationHeader, { jsonrpc: '2.0', id: 2, method: 'tools/list' })).json();
      const names = listBody.result.tools.map((t: { name: string }) => t.name);
      expect(names).toEqual(['iron_run', 'iron_capture', 'iron_help', 'iron_undo', 'send_to_user', 'ask_user', 'show_html']);

      // iron_run transpiles TS, relays to WS, and separates images.
      const runBody = await (await rpc(host.port, cred.authorizationHeader, {
        jsonrpc: '2.0', id: 3, method: 'tools/call',
        params: { name: 'iron_run', arguments: { script: 'const n: number = 1; return n;' } },
      })).json();
      expect(runBody.result.isError).toBe(false);
      expect(runBody.result.content[0].type).toBe('text');
      expect(runBody.result.content[1]).toEqual({ type: 'image', data: 'iVBORw0KGgo=', mimeType: 'image/png' });

      // iron_capture returns metadata text + image.
      const capBody = await (await rpc(host.port, cred.authorizationHeader, {
        jsonrpc: '2.0', id: 4, method: 'tools/call',
        params: { name: 'iron_capture', arguments: { composition: 'Main' } },
      })).json();
      expect(capBody.result.content[1].type).toBe('image');

      // iron_undo & iron_help.
      const undoBody = await (await rpc(host.port, cred.authorizationHeader, {
        jsonrpc: '2.0', id: 5, method: 'tools/call', params: { name: 'iron_undo', arguments: {} },
      })).json();
      expect(undoBody.result.isError).toBe(false);

      // send_to_user emits a card item on thread-1.
      await rpc(host.port, cred.authorizationHeader, {
        jsonrpc: '2.0', id: 6, method: 'tools/call',
        params: { name: 'send_to_user', arguments: { title: 'Summary', markdown: '**Done**' } },
      });
      const cardEvent = await waitFor((m): m is Extract<HostMessage, { type: 'item' }> => m.type === 'item' && m.item.kind === 'card');
      expect(cardEvent.item.kind === 'card' && cardEvent.item.title).toBe('Summary');

      // show_html writes attachment file and returns structuredContent.attachmentId.
      const htmlBody = await (await rpc(host.port, cred.authorizationHeader, {
        jsonrpc: '2.0', id: 7, method: 'tools/call',
        params: { name: 'show_html', arguments: { title: 'Chart', html: '<h1>Hello</h1>', height: 220 } },
      })).json();
      const attachmentId = htmlBody.result.structuredContent.attachmentId as string;
      expect(attachmentId).toBeTruthy();
      expect(await readFile(join(dataDir, 'attachments', `${attachmentId}.html`), 'utf8')).toBe('<h1>Hello</h1>');
      const htmlEvent = await waitFor((m): m is Extract<HostMessage, { type: 'item' }> => m.type === 'item' && m.item.kind === 'html');
      expect(htmlEvent.item.kind === 'html' && htmlEvent.item.height).toBe(220);

      // ask_user blocks until panel answers.
      const askPromise = rpc(host.port, cred.authorizationHeader, {
        jsonrpc: '2.0', id: 8, method: 'tools/call',
        params: { name: 'ask_user', arguments: { questions: [{ question: 'Pick a color', options: [{ label: 'Teal' }, { label: 'Amber' }] }] } },
      }).then(r => r.json());
      const reqEvent = await waitFor((m): m is Extract<HostMessage, { type: 'item' }> => m.type === 'item' && m.item.kind === 'request' && m.item.status === 'pending');
      ws.send(JSON.stringify({ type: 'respond', threadId: 'thread-1', requestId: reqEvent.item.id, response: { answers: { 'Pick a color': 'Teal' } } }));
      const askBody = await askPromise;
      expect(askBody.result.structuredContent).toEqual({ answers: { 'Pick a color': 'Teal' } });

      // ask_user cancels pending card if HTTP client aborts.
      const ac = new AbortController();
      const abortedReq = fetch(`http://127.0.0.1:${host.port}/mcp`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Authorization: cred.authorizationHeader },
        body: JSON.stringify({ jsonrpc: '2.0', id: 9, method: 'tools/call', params: { name: 'ask_user', arguments: { questions: [{ question: 'Wait forever?' }] } } }),
        signal: ac.signal,
      }).catch(() => null);
      const req2 = await waitFor((m): m is Extract<HostMessage, { type: 'item' }> => m.type === 'item' && m.item.kind === 'request' && m.item.id !== reqEvent.item.id && m.item.status === 'pending');
      ac.abort();
      await abortedReq;
      const cancelled = await waitFor((m): m is Extract<HostMessage, { type: 'item' }> => m.type === 'item' && m.item.id === req2.item.id && m.item.status === 'cancelled');
      expect(cancelled.item.kind === 'request' && cancelled.item.status).toBe('cancelled');
    } finally {
      ws.close();
      host.stop();
      await rm(dataDir, { recursive: true, force: true });
    }
  });
});
