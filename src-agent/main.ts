/**
 * `iron-agent-host`: the sidecar the native app starts (src-native/src/agent.rs),
 * or a developer runs beside the Vite page with `--dev`.
 *
 * Native: the app passes IRON_AGENT_HOST_TOKEN and IRON_AGENT_DATA_DIR, keeps
 * our stdin open, and reads the `IRON_AGENT_HOST_READY {"port":…}` line. When
 * the app goes away its end of stdin closes and the host exits with it.
 */
import { randomBytes } from 'node:crypto';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { startHost } from './host';
import { resolveClaude, resolveCodex } from './resolve';

const dev = process.argv.includes('--dev');
const token = process.env.IRON_AGENT_HOST_TOKEN ?? (dev ? randomBytes(24).toString('hex') : '');
if (token.length < 32) {
  console.error('IRON_AGENT_HOST_TOKEN (32+ characters) is required outside --dev.');
  process.exit(2);
}
const native = ['tauri://localhost', 'http://tauri.localhost', 'https://tauri.localhost'];
const devPages = ['http://localhost:5173', 'http://127.0.0.1:5173', 'http://localhost:5185', 'http://127.0.0.1:5185'];

/** A passive probe: `--version` only, never a session (plans/specs/native-agents.md §6). */
async function version(executable: string): Promise<string | undefined> {
  try {
    const child = Bun.spawn([executable, '--version'], { stdout: 'pipe', stderr: 'ignore' });
    const timer = setTimeout(() => child.kill(), 5000);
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

const [claudePath, codexPath] = await Promise.all([
  resolveClaude().catch(() => null),
  resolveCodex().catch(() => null),
]);
const [claudeVersion, codexVersion] = await Promise.all([
  claudePath ? version(claudePath) : Promise.resolve(undefined),
  codexPath ? version(codexPath) : Promise.resolve(undefined),
]);
const host = await startHost({
  token,
  origins: process.env.IRON_AGENT_ORIGINS?.split(',') ?? (dev ? [...native, ...devPages] : native),
  dataDir: process.env.IRON_AGENT_DATA_DIR ?? join(homedir(), '.iron', 'agent-host'),
  claude: { executable: claudePath, version: claudeVersion, env },
  codex: { executable: codexPath, version: codexVersion, env },
  baseEnv: env,
  autoProbe: true,
  port: dev ? Number(process.env.IRON_AGENT_HOST_PORT ?? 4319) : 0,
  allowPairing: dev,
});
console.log(`IRON_AGENT_HOST_READY ${JSON.stringify({ port: host.port })}`);
if (dev) console.log(`Iron agent host (dev): ws://127.0.0.1:${host.port}/ws\nClaude Code: ${claudePath ?? 'not found'}\nCodex: ${codexPath ?? 'not found'}\nLoopback dev pages pair automatically.`);

const stop = () => { host.stop(); process.exit(0); };
for (const signal of ['SIGINT', 'SIGTERM'] as const) process.on(signal, stop);
if (process.env.IRON_AGENT_HOST_PARENT === 'stdin') {
  process.stdin.on('end', stop);
  process.stdin.on('close', stop);
  process.stdin.resume();
}
