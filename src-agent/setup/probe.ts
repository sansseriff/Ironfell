/**
 * Passive CLI discovery, shim detection, version/compatibility evaluation, and
 * passive sign-in + model-list probing (plans/specs/native-agents.md §2, §6, NA-4).
 * Never starts a chat session or consumes inference quota.
 * Ported in part from T3 Code's `localBinaryProbe.ts` (MIT License).
 */
import { access, open, realpath, stat } from 'node:fs/promises';
import { constants } from 'node:fs';
import { homedir } from 'node:os';
import { basename, delimiter, isAbsolute, join, resolve } from 'node:path';
import type { ProviderConfig, ProviderId, ProviderModel, ProviderStatus } from '../../src-ui/agent/protocol';
import { CodexAppServerClient } from '../codex';
import { resolveClaude, resolveCodex } from '../resolve';
import { checkCompatibility, PROVIDER_DEFINITIONS, PROVIDER_ORDER, vendorInstallCommand, vendorInstallDirectories } from './manifest';

const PROBE_TIMEOUT_MS = 6_000;

async function isExecutable(path: string): Promise<boolean> {
  try {
    await access(path, constants.X_OK);
    return (await stat(path)).isFile();
  } catch {
    return false;
  }
}

/** Detect volta/mise/aqua shims or `#!` launcher scripts (from T3's `localBinaryProbe.ts`). */
export async function isLauncherShim(executablePath: string): Promise<boolean> {
  try {
    const resolved = await realpath(executablePath);
    if (/^(?:volta-shim|mise|aqua-proxy)(?:\.exe)?$/i.test(basename(resolved))) return true;
    if (process.platform === 'win32') return !resolved.toLowerCase().endsWith('.exe');
    const fh = await open(resolved, 'r');
    try {
      const buf = Buffer.alloc(2);
      const { bytesRead } = await fh.read(buf, 0, 2, 0);
      return bytesRead === 2 && buf[0] === 0x23 && buf[1] === 0x21; // `#!`
    } finally {
      await fh.close();
    }
  } catch {
    return false;
  }
}

/** Build the effective env for a provider, augmenting PATH with vendor install dirs and configDir. */
export function providerEnv(
  provider: ProviderId,
  baseEnv: Record<string, string | undefined>,
  config?: ProviderConfig,
): Record<string, string | undefined> {
  const env: Record<string, string | undefined> = { ...baseEnv };
  const dirs = vendorInstallDirectories();
  const existing = (env.PATH ?? '').split(delimiter).filter(Boolean);
  const missing = dirs.filter(d => !existing.includes(d));
  if (missing.length) env.PATH = [...existing, ...missing].join(delimiter);
  if (config?.configDir?.trim()) {
    const expanded = config.configDir.trim().replace(/^~(?=\/|$)/, homedir());
    env[PROVIDER_DEFINITIONS[provider].configDirEnv] = resolve(expanded);
  }
  return env;
}

/** Resolve the executable path for a provider given optional config override and env. */
export async function resolveProviderBinary(
  provider: ProviderId,
  env: Record<string, string | undefined>,
  config?: ProviderConfig,
): Promise<string | null> {
  const explicit = config?.binaryPath?.trim() || undefined;
  const searchPath = env.PATH ?? '';
  if (provider === 'claude') {
    return resolveClaude(explicit ?? env.IRON_CLAUDE_BIN, searchPath).catch(() => null);
  }
  if (provider === 'codex') {
    return resolveCodex(explicit ?? env.IRON_CODEX_BIN, searchPath).catch(() => null);
  }
  // Antigravity (`agy`): explicit override, IRON_AGY_BIN, PATH, or ~/.local/bin/agy.
  const override = explicit ?? env.IRON_AGY_BIN;
  const candidates = override
    ? (isAbsolute(override) || override.includes('/') ? [resolve(override)] : searchPath.split(delimiter).filter(Boolean).map(d => resolve(d, override)))
    : [...searchPath.split(delimiter).filter(Boolean).map(d => resolve(d, 'agy')), join(homedir(), '.local', 'bin', 'agy')];
  for (const candidate of candidates) {
    if (await isExecutable(candidate)) return candidate;
  }
  return null;
}

async function runQuick(executable: string, args: string[], env: Record<string, string | undefined>, timeoutMs = PROBE_TIMEOUT_MS): Promise<{ ok: boolean; stdout: string; exitCode: number }> {
  try {
    const child = Bun.spawn([executable, ...args], {
      stdout: 'pipe',
      stderr: 'ignore',
      env: env as Record<string, string>,
    });
    const timer = setTimeout(() => { try { child.kill(); } catch { /* ignore */ } }, timeoutMs);
    const [stdout, exitCode] = await Promise.all([new Response(child.stdout).text(), child.exited]);
    clearTimeout(timer);
    return { ok: exitCode === 0, stdout, exitCode };
  } catch {
    return { ok: false, stdout: '', exitCode: -1 };
  }
}

export async function probeVersion(executable: string, env: Record<string, string | undefined>): Promise<string | undefined> {
  const res = await runQuick(executable, ['--version'], env);
  if (!res.stdout.trim()) return undefined;
  const match = res.stdout.match(/\b\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?\b/);
  return match?.[0] ?? res.stdout.trim().split(/\s+/)[0] ?? undefined;
}

async function probeClaudeAuth(executable: string, env: Record<string, string | undefined>): Promise<{ status: 'signed-in' | 'signed-out' | 'unknown'; detail?: string }> {
  const res = await runQuick(executable, ['auth', 'status', '--json'], env, 8_000);
  if (!res.stdout.trim()) return { status: res.ok ? 'unknown' : 'signed-out' };
  try {
    const parsed = JSON.parse(res.stdout) as { loggedIn?: boolean; authMethod?: string; email?: string; subscriptionType?: string };
    if (parsed.loggedIn) {
      const bits = [parsed.email, parsed.subscriptionType ?? parsed.authMethod].filter(Boolean);
      return { status: 'signed-in', detail: bits.length ? bits.join(' · ') : 'Signed in' };
    }
    return { status: 'signed-out', detail: 'Not signed in' };
  } catch {
    return { status: 'unknown' };
  }
}

async function probeCodexPassive(executable: string, env: Record<string, string | undefined>): Promise<{
  auth: { status: 'signed-in' | 'signed-out' | 'unknown'; detail?: string };
  models?: ProviderModel[];
}> {
  const client = new CodexAppServerClient(executable, ['app-server', '--listen', 'stdio://'], homedir(), env);
  try {
    await client.request('initialize', {
      clientInfo: { name: 'iron-probe', title: 'Iron Probe', version: '0.1.0' },
      capabilities: { experimentalApi: true, optOutNotificationMethods: ['turn/diff/updated'] },
    }, 8_000);
    client.notify('initialized');
    const [accountRes, modelRes] = await Promise.all([
      client.request('account/read', { refreshToken: false }, 6_000).catch(() => null),
      client.request('model/list', {}, 6_000).catch(() => null),
    ]);
    let auth: { status: 'signed-in' | 'signed-out' | 'unknown'; detail?: string } = { status: 'unknown' };
    if (accountRes && typeof accountRes === 'object') {
      const acct = (accountRes as any).account;
      if (acct) {
        const detail = [acct.email, acct.planType ?? acct.type].filter(Boolean).join(' · ') || 'Signed in';
        auth = { status: 'signed-in', detail };
      } else {
        auth = { status: 'signed-out', detail: 'Not signed in' };
      }
    }
    const rawModels = Array.isArray((modelRes as any)?.data)
      ? (modelRes as any).data
      : Array.isArray((modelRes as any)?.models)
        ? (modelRes as any).models
        : [];
    const models: ProviderModel[] = rawModels
      .filter((m: any) => m && typeof (m.model ?? m.id ?? m.slug) === 'string')
      .map((m: any) => ({
        slug: String(m.model ?? m.id ?? m.slug),
        name: String(m.displayName ?? m.name ?? m.model ?? m.id ?? m.slug),
      }));
    return { auth, models: models.length ? models : undefined };
  } catch {
    return { auth: { status: 'unknown' } };
  } finally {
    client.close();
  }
}

export async function probeProvider(
  provider: ProviderId,
  baseEnv: Record<string, string | undefined>,
  config?: ProviderConfig,
  options: { skipAuthProbe?: boolean } = {},
): Promise<ProviderStatus> {
  const def = PROVIDER_DEFINITIONS[provider];
  const env = providerEnv(provider, baseEnv, config);
  const path = await resolveProviderBinary(provider, env, config);
  const installCommand = vendorInstallCommand(provider);

  if (!path) {
    return {
      id: provider,
      label: config?.label || def.label,
      installed: false,
      runtimeSupported: def.runtimeSupported,
      auth: { status: 'signed-out', detail: 'CLI not installed', methods: def.authMethods },
      models: def.models,
      installCommand,
      config,
      error: `${def.label} (${def.binary}) was not found on this computer.`,
    };
  }

  const [version, isShim] = await Promise.all([probeVersion(path, env), isLauncherShim(path)]);
  const compatibility = checkCompatibility(provider, version);

  let auth: { status: 'signed-in' | 'signed-out' | 'unknown'; detail?: string } = { status: 'unknown' };
  let models = def.models;
  if (!options.skipAuthProbe) {
    if (provider === 'claude') {
      auth = await probeClaudeAuth(path, env);
    } else if (provider === 'codex') {
      const codex = await probeCodexPassive(path, env);
      auth = codex.auth;
      if (codex.models?.length) models = codex.models;
    } else {
      auth = { status: 'unknown', detail: 'ACP runtime lands in NA-6' };
    }
  }

  return {
    id: provider,
    label: config?.label || def.label,
    installed: true,
    runtimeSupported: def.runtimeSupported,
    version,
    path,
    isShim,
    compatibility,
    auth: { ...auth, methods: def.authMethods },
    models,
    installCommand,
    config,
    error: compatibility.status === 'broken' ? compatibility.message : undefined,
  };
}

export async function probeAllProviders(
  baseEnv: Record<string, string | undefined>,
  configs: Partial<Record<ProviderId, ProviderConfig>>,
  options: { skipAuthProbe?: boolean } = {},
): Promise<ProviderStatus[]> {
  return Promise.all(PROVIDER_ORDER.map(id => probeProvider(id, baseEnv, configs[id], options)));
}
