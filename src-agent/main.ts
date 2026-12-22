/**
 * `iron-agent-host`: the sidecar the native app starts (src-native/src/agent_host.rs),
 * or a developer runs beside the Vite page with `--dev`.
 *
 * Native: the app passes IRON_AGENT_HOST_TOKEN and IRON_AGENT_DATA_DIR, keeps
 * our stdin open, and reads the `IRON_AGENT_HOST_READY {"port":…}` line. When
 * the app goes away its end of stdin closes and the host exits with it.
 */
import { randomBytes } from 'node:crypto';
import { homedir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import { startHost } from './host';
import { runMcpStdioBridge } from './mcp/stdio-bridge';
import { resolveAgy, resolveClaude, resolveCodex } from './resolve';

// Fast-path subcommand: stdio-to-HTTP MCP relay for ACP agents without HTTP MCP (TR-ACP-22).
if (process.argv.includes('--mcp-stdio-bridge')) {
  const endpoint = process.env.IRON_MCP_ENDPOINT ?? '';
  const authorization = process.env.IRON_MCP_AUTHORIZATION ?? '';
  if (!endpoint || !authorization) {
    process.stderr.write('--mcp-stdio-bridge requires IRON_MCP_ENDPOINT and IRON_MCP_AUTHORIZATION.\n');
    process.exit(2);
  }
  await runMcpStdioBridge({ endpoint, authorization, input: process.stdin, output: process.stdout });
  process.exit(0);
}

const dev = process.argv.includes('--dev');
const token = process.env.IRON_AGENT_HOST_TOKEN ?? (dev ? randomBytes(24).toString('hex') : '');
// Remove immediately so no child process (`--version`, probes, CLIs) inherits the WS token.
delete process.env.IRON_AGENT_HOST_TOKEN;
if (token.length < 32) {
  console.error('IRON_AGENT_HOST_TOKEN (32+ characters) is required outside --dev.');
  process.exit(2);
}
const native = ['tauri://localhost', 'http://tauri.localhost', 'https://tauri.localhost'];
const devPages = ['http://localhost:5173', 'http://127.0.0.1:5173', 'http://localhost:5185', 'http://127.0.0.1:5185'];

/** When launched from Finder/launchd on macOS, inherit the user's login-shell PATH so Homebrew/npm CLIs and node resolve. */
async function resolveLoginShellPath(currentPath: string | undefined): Promise<string | undefined> {
  if (process.platform !== 'darwin') return currentPath;
  const existing = (currentPath ?? '').split(delimiter).filter(Boolean);
  const minimal = existing.length <= 4 && existing.every(d => /^\/(?:usr\/)?s?bin$/.test(d));
  if (!minimal) return currentPath;
  const shell = process.env.SHELL || '/bin/zsh';
  try {
    const child = Bun.spawn([shell, '-ilc', 'printf "__IRON_PATH__%s__IRON_PATH__" "$PATH"'], {
      stdout: 'pipe',
      stderr: 'ignore',
      stdin: 'ignore',
      env: { ...process.env, TERM: 'dumb' } as Record<string, string>,
    });
    let timer: ReturnType<typeof setTimeout> | undefined;
    const out = await Promise.race([
      new Response(child.stdout).text(),
      new Promise<string>(resolve => {
        timer = setTimeout(() => {
          try { child.kill(); } catch { /* ignore */ }
          resolve('');
        }, 5000);
      }),
    ]);
    clearTimeout(timer);
    const match = out.match(/__IRON_PATH__([\s\S]*?)__IRON_PATH__/);
    if (!match?.[1]) return currentPath;
    const merged = [...new Set([...match[1].split(delimiter), ...existing].filter(Boolean))];
    return merged.join(delimiter);
  } catch {
    return currentPath;
  }
}

/** A passive probe: `--version` only, never a session (plans/specs/native-agents.md §6). */
async function version(executable: string, env: Record<string, string | undefined>): Promise<string | undefined> {
  try {
    const child = Bun.spawn([executable, '--version'], { stdout: 'pipe', stderr: 'ignore', env: env as Record<string, string> });
    const timer = setTimeout(() => { try { child.kill(); } catch { /* ignore */ } }, 5000);
    const text = await new Response(child.stdout).text();
    clearTimeout(timer);
    const match = text.match(/\b\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?\b/);
    return match?.[0] ?? text.trim().split(/\s+/)[0] ?? undefined;
  } catch { return undefined; }
}

const env: Record<string, string | undefined> = { ...process.env };
delete env.IRON_AGENT_HOST_TOKEN;
// A host started from inside a Claude Code session must not join it (TR-CL-38).
for (const name of ['CLAUDECODE', 'CLAUDE_CODE_SESSION_ID', 'CLAUDE_CODE_MESSAGING_SOCKET', 'CLAUDE_CODE_MESSAGING_TOKEN', 'CLAUDE_EFFORT', 'CLAUDE_PID', 'CLAUDE_AGENT_SDK_VERSION', 'ELECTRON_RUN_AS_NODE', 'CLAUDE_CODE_ENTRYPOINT']) delete env[name];
// Iron's Claude may use its own profile (as `bun run native:agent` did).
if (process.env.IRON_CLAUDE_CONFIG_DIR) env.CLAUDE_CONFIG_DIR = resolve(process.env.IRON_CLAUDE_CONFIG_DIR);
env.PATH = await resolveLoginShellPath(env.PATH);

const [claudePath, codexPath, agyPath] = await Promise.all([
  resolveClaude(env.IRON_CLAUDE_BIN, env.PATH).catch(() => null),
  resolveCodex(env.IRON_CODEX_BIN, env.PATH).catch(() => null),
  resolveAgy(env.IRON_AGY_BIN, env.PATH).catch(() => null),
]);
const [claudeVersion, codexVersion, agyVersion] = await Promise.all([
  claudePath ? version(claudePath, env) : Promise.resolve(undefined),
  codexPath ? version(codexPath, env) : Promise.resolve(undefined),
  agyPath ? version(agyPath, env) : Promise.resolve(undefined),
]);
const host = await startHost({
  token,
  origins: process.env.IRON_AGENT_ORIGINS?.split(',') ?? (dev ? [...native, ...devPages] : native),
  dataDir: process.env.IRON_AGENT_DATA_DIR ?? join(homedir(), '.iron', 'agent-host'),
  claude: { executable: claudePath, version: claudeVersion, env },
  codex: { executable: codexPath, version: codexVersion, env },
  antigravity: { executable: agyPath, version: agyVersion, env },
  baseEnv: env,
  autoProbe: true,
  port: dev ? Number(process.env.IRON_AGENT_HOST_PORT ?? 4319) : 0,
  allowPairing: dev,
});
console.log(`IRON_AGENT_HOST_READY ${JSON.stringify({ port: host.port })}`);
if (dev) console.log(`Iron agent host (dev): ws://127.0.0.1:${host.port}/ws\nClaude Code: ${claudePath ?? 'not found'}\nCodex: ${codexPath ?? 'not found'}\nAntigravity: ${agyPath ?? 'not found'}\nLoopback dev pages pair automatically.`);

let stopping = false;
const stop = () => {
  if (stopping) return;
  stopping = true;
  void Promise.race([
    host.stop(),
    new Promise<void>(resolve => setTimeout(resolve, 2600)),
  ]).finally(() => process.exit(0));
};
for (const signal of ['SIGINT', 'SIGTERM'] as const) process.on(signal, stop);
if (process.env.IRON_AGENT_HOST_PARENT === 'stdin') {
  process.stdin.on('end', stop);
  process.stdin.on('close', stop);
  process.stdin.resume();
}
