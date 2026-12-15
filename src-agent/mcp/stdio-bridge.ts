/**
 * Stdio-to-HTTP JSON-RPC bridge for ACP agents that only support stdio MCP
 * servers (plans/specs/native-agents.md §3, NA-6, TR-ACP-22).
 *
 * Ported from T3 Code's `apps/server/src/mcp/AcpMcpStdioBridge.ts`
 * (MIT License, Copyright (c) 2026 T3 Tools Inc.; see third-party-licenses/t3code.txt).
 *
 * Invoked as a fast-path subcommand of `iron-agent-host` (`--mcp-stdio-bridge`)
 * with `IRON_MCP_ENDPOINT` and `IRON_MCP_AUTHORIZATION` passed via env (never argv).
 */
import { fileURLToPath } from 'node:url';
import type { McpSessionConfig } from './registry';

export interface McpStdioBridgeOptions {
  endpoint: string;
  authorization: string;
  input: NodeJS.ReadableStream;
  output: { write(chunk: string): unknown };
  fetchImpl?: (url: string, init?: RequestInit) => Promise<Response>;
}

interface JsonRpcEnvelope {
  id?: unknown;
  method?: unknown;
  result?: unknown;
  error?: unknown;
}

function asEnvelope(value: unknown): JsonRpcEnvelope | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as JsonRpcEnvelope)
    : null;
}

function protocolVersionOf(entry: unknown): string | null {
  const result = asEnvelope(entry)?.result;
  const version = typeof result === 'object' && result !== null
    ? (result as { protocolVersion?: unknown }).protocolVersion
    : undefined;
  return typeof version === 'string' && version.length > 0 ? version : null;
}

/** Parse either `application/json` or `text/event-stream` (SSE) MCP HTTP responses. */
async function* parseHttpPayloads(response: Response): AsyncGenerator<unknown> {
  if (response.status === 202 || response.status === 204) {
    await response.body?.cancel().catch(() => {});
    return;
  }
  const contentType = (response.headers.get('content-type') ?? '').toLowerCase();
  if (contentType.includes('text/event-stream') && response.body) {
    const decoder = new TextDecoder();
    let buffer = '';
    let dataLines: string[] = [];
    const flushEvent = (): string | null => {
      if (!dataLines.length) return null;
      const joined = dataLines.join('\n').trim();
      dataLines = [];
      return joined || null;
    };
    const reader = response.body.getReader();
    try {
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        let nl: number;
        while ((nl = buffer.indexOf('\n')) >= 0) {
          const line = buffer.slice(0, nl).replace(/\r$/, '');
          buffer = buffer.slice(nl + 1);
          if (line === '') {
            const payload = flushEvent();
            if (payload) {
              try { yield JSON.parse(payload); } catch { /* ignore non-JSON SSE event */ }
            }
          } else if (line.startsWith('data:')) {
            dataLines.push(line.slice(5).trimStart());
          }
        }
      }
      buffer += decoder.decode();
      if (buffer.startsWith('data:')) dataLines.push(buffer.slice(5).trimStart());
      const tail = flushEvent();
      if (tail) {
        try { yield JSON.parse(tail); } catch { /* ignore */ }
      }
    } finally {
      reader.releaseLock();
    }
    return;
  }
  const text = await response.text();
  if (!text.trim()) return;
  yield JSON.parse(text);
}

/**
 * Relay newline-delimited JSON-RPC from `input` to `endpoint` over Streamable HTTP
 * and write replies to `output`. Splits strictly on `\n` (not `node:readline`,
 * which splits on U+2028/U+2029 inside JSON strings).
 */
export async function runMcpStdioBridge(options: McpStdioBridgeOptions): Promise<void> {
  const fetchImpl = options.fetchImpl ?? fetch;
  let sessionId: string | null = null;
  let protocolVersion: string | null = null;
  const inFlight = new Set<Promise<void>>();

  // Serialize `initialize` and `notifications/initialized` before concurrent requests.
  let handshakeBarrier: Promise<void> = Promise.resolve();
  let handshakePending = false;

  const writeMessage = (message: unknown) => {
    options.output.write(`${JSON.stringify(message)}\n`);
  };

  const respondError = (requestId: unknown, message: string, code = -32603) => {
    writeMessage({ jsonrpc: '2.0', id: requestId ?? null, error: { code, message } });
  };

  const forward = async (line: string, envelope: JsonRpcEnvelope): Promise<void> => {
    try {
      const headers: Record<string, string> = {
        'content-type': 'application/json',
        accept: 'application/json, text/event-stream',
        authorization: options.authorization,
      };
      if (sessionId !== null) headers['mcp-session-id'] = sessionId;
      if (protocolVersion !== null) headers['mcp-protocol-version'] = protocolVersion;
      const response = await fetchImpl(options.endpoint, {
        method: 'POST',
        headers,
        body: line,
      });
      sessionId = response.headers.get('mcp-session-id') ?? sessionId;
      if (!response.ok) {
        await response.body?.cancel().catch(() => {});
        if (envelope.id !== undefined) {
          respondError(envelope.id, `Iron MCP endpoint responded with HTTP ${response.status}.`);
        }
        return;
      }
      for await (const payload of parseHttpPayloads(response)) {
        for (const entry of Array.isArray(payload) ? payload : [payload]) {
          protocolVersion = protocolVersionOf(entry) ?? protocolVersion;
          writeMessage(entry);
        }
      }
    } catch (error) {
      if (envelope.id !== undefined) {
        respondError(
          envelope.id,
          `Iron MCP bridge request failed: ${error instanceof Error ? error.message : String(error)}`,
        );
      }
    }
  };

  const track = (task: Promise<void>) => {
    inFlight.add(task);
    void task.finally(() => inFlight.delete(task));
  };

  const dispatchLine = (rawLine: string) => {
    const line = rawLine.replace(/\r$/, '');
    if (!line.trim()) return;
    let parsed: unknown;
    try {
      parsed = JSON.parse(line);
    } catch {
      respondError(null, 'Parse error', -32700);
      return;
    }
    const envelope = asEnvelope(parsed);
    if (!envelope) return;

    const isResponse = envelope.id !== undefined && ('result' in envelope || 'error' in envelope);
    const isHandshake = envelope.method === 'initialize' || envelope.method === 'notifications/initialized';

    if (isResponse) {
      track(forward(line, envelope));
      return;
    }
    if (isHandshake) {
      const prior = handshakeBarrier;
      const next = prior.then(() => forward(line, envelope));
      handshakeBarrier = next;
      handshakePending = true;
      track(next.finally(() => {
        if (handshakeBarrier === next) handshakePending = false;
      }));
      return;
    }
    const task = handshakePending
      ? handshakeBarrier.then(() => forward(line, envelope))
      : forward(line, envelope);
    track(task);
  };

  const decoder = new TextDecoder();
  let pending = '';
  for await (const chunk of options.input) {
    const bytes = typeof chunk === 'string' ? Buffer.from(chunk, 'utf8') : chunk as Uint8Array;
    pending += decoder.decode(bytes, { stream: true });
    let nl: number;
    while ((nl = pending.indexOf('\n')) >= 0) {
      const line = pending.slice(0, nl);
      pending = pending.slice(nl + 1);
      dispatchLine(line);
    }
  }
  pending += decoder.decode();
  if (pending.trim()) dispatchLine(pending);

  await Promise.allSettled([...inFlight]);

  const finalSessionId = sessionId as string | null;
  const finalProtocolVersion = protocolVersion as string | null;
  if (finalSessionId !== null) {
    const deleteHeaders: Record<string, string> = {
      authorization: options.authorization,
      'mcp-session-id': finalSessionId,
    };
    if (finalProtocolVersion) deleteHeaders['mcp-protocol-version'] = finalProtocolVersion;
    await fetchImpl(options.endpoint, {
      method: 'DELETE',
      headers: deleteHeaders,
    }).then(r => r.body?.cancel()).catch(() => {});
  }
}

/** Build the ACP stdio `mcpServers` entry that re-invokes `iron-agent-host --mcp-stdio-bridge`. */
export function buildStdioBridgeServerConfig(mcp: McpSessionConfig): {
  name: string;
  command: string;
  args: string[];
  env: { name: string; value: string }[];
} {
  // In a compiled binary (`bun build --compile`), process.execPath IS iron-agent-host;
  // in dev/test (`bun ...`), invoke `bun <src-agent/main.ts> --mcp-stdio-bridge`.
  const isBunRuntime = /(?:^|[/\\])bun(?:\.exe)?$/i.test(process.execPath);
  const mainEntry = fileURLToPath(new URL('../main.ts', import.meta.url));
  const command = process.execPath;
  const args = isBunRuntime ? [mainEntry, '--mcp-stdio-bridge'] : ['--mcp-stdio-bridge'];
  return {
    name: 'iron',
    command,
    args,
    env: [
      { name: 'IRON_MCP_ENDPOINT', value: mcp.endpoint },
      { name: 'IRON_MCP_AUTHORIZATION', value: mcp.authorizationHeader },
    ],
  };
}
