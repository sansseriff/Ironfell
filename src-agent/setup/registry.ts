/**
 * ACP Registry catalog client and verified installer (`binary` + SHA-256,
 * `npx`, `uvx`) (plans/specs/native-agents.md §3, NA-7).
 *
 * Ported from T3 Code's `packages/provider-acp-registry/src/server/AcpRegistrySupport.ts`
 * (MIT License, Copyright (c) 2026 T3 Tools Inc.; see third-party-licenses/t3code.txt).
 */
import { createHash } from 'node:crypto';
import { chmod, mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { delimiter, isAbsolute, join, normalize, relative, resolve, sep } from 'node:path';
import type { AcpRegistryDistributionKind, AcpRegistryDistributionSummary, AcpRegistryEntry } from '../../src-ui/agent/protocol';

export const DEFAULT_ACP_REGISTRY_URL = 'https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json';

const MAX_REGISTRY_BYTES = 2 * 1024 * 1024;
const MAX_ARCHIVE_BYTES = 512 * 1024 * 1024;
const CACHE_TTL_MS = 5 * 60 * 1000;

const SAFE_AGENT_ID = /^[a-z0-9][a-z0-9._-]{0,127}$/;
const SAFE_VERSION = /^[A-Za-z0-9][A-Za-z0-9._+-]{0,127}$/;
const SAFE_SHA256 = /^[a-f0-9]{64}$/i;
const EXACT_SEMVER = 'v?[0-9]+\\.[0-9]+\\.[0-9]+(?:-[0-9A-Za-z.-]+)?(?:\\+[0-9A-Za-z.-]+)?';
const EXACT_NPX_PACKAGE = new RegExp(`^(?:@[^/@\\s]+/[^@\\s]+|[a-z0-9][a-z0-9._-]*)@${EXACT_SEMVER}$`, 'i');
const EXACT_UVX_PACKAGE = new RegExp(`^[a-z0-9][a-z0-9._-]*(?:@|==)${EXACT_SEMVER}$`, 'i');

export type AcpRegistryPlatformTarget =
  | 'darwin-aarch64'
  | 'darwin-x86_64'
  | 'linux-aarch64'
  | 'linux-x86_64'
  | 'windows-aarch64'
  | 'windows-x86_64';

export interface AcpRegistryBinaryTarget {
  archive: string;
  cmd: string;
  sha256?: string;
  args?: string[];
  env?: Record<string, string>;
}

export interface AcpRegistryPackageDistribution {
  package: string;
  args?: string[];
  env?: Record<string, string>;
}

export interface AcpRegistryAgent {
  id: string;
  name: string;
  version: string;
  description: string;
  website?: string;
  repository?: string;
  distribution: {
    binary?: Record<string, AcpRegistryBinaryTarget>;
    npx?: AcpRegistryPackageDistribution;
    uvx?: AcpRegistryPackageDistribution;
  };
}

export interface AcpRegistryIndex {
  version: string;
  agents: AcpRegistryAgent[];
}

export interface InstalledRegistryAgent {
  agentId: string;
  name: string;
  version: string;
  distribution: AcpRegistryDistributionKind;
  binaryPath: string;
  args: string[];
  env: Record<string, string>;
}

export function platformTargetFor(
  platform: NodeJS.Platform = process.platform,
  arch: NodeJS.Architecture = process.arch,
): AcpRegistryPlatformTarget | undefined {
  const os = platform === 'darwin' ? 'darwin' : platform === 'linux' ? 'linux' : platform === 'win32' ? 'windows' : undefined;
  const cpu = arch === 'arm64' ? 'aarch64' : arch === 'x64' ? 'x86_64' : undefined;
  return os && cpu ? (`${os}-${cpu}` as AcpRegistryPlatformTarget) : undefined;
}

function isAllowedUrl(raw: unknown, allowLoopbackHttp: boolean): raw is string {
  if (typeof raw !== 'string' || !raw || raw.length > 2048) return false;
  try {
    const u = new URL(raw);
    if (u.username || u.password) return false;
    if (u.protocol === 'https:') return true;
    if (allowLoopbackHttp && u.protocol === 'http:' && (u.hostname === '127.0.0.1' || u.hostname === 'localhost')) {
      return true;
    }
    return false;
  } catch {
    return false;
  }
}

function parseEnvRecord(raw: unknown): Record<string, string> | undefined {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return undefined;
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof v === 'string' && k.length > 0 && k.length <= 256 && v.length <= 1024) {
      out[k] = v;
    }
  }
  return Object.keys(out).length ? out : undefined;
}

function parseArgs(raw: unknown): string[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const out = raw.filter((v): v is string => typeof v === 'string' && v.length <= 1024).slice(0, 64);
  return out.length ? out : undefined;
}

/** Validate a relative command path inside an extracted binary archive (no traversal or absolute escape). */
export function normalizeRegistryCmdPath(raw: string): string | null {
  if (!raw || raw.includes('\0') || isAbsolute(raw)) return null;
  const cleaned = raw.replace(/^\.\//, '');
  const norm = normalize(cleaned);
  if (!norm || norm === '.' || norm === '..' || norm.startsWith(`..${sep}`) || isAbsolute(norm)) return null;
  return norm;
}

/** Parse and validate a raw ACP Registry JSON payload, silently dropping malformed agent entries. */
export function parseAcpRegistryIndex(raw: unknown, allowLoopbackHttp = false): AcpRegistryIndex {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    throw new Error('ACP Registry payload must be a JSON object.');
  }
  const obj = raw as Record<string, unknown>;
  const version = typeof obj.version === 'string' && SAFE_VERSION.test(obj.version.trim()) ? obj.version.trim() : '1.0.0';
  if (!Array.isArray(obj.agents)) throw new Error('ACP Registry payload is missing an agents array.');

  const agents: AcpRegistryAgent[] = [];
  for (const item of obj.agents.slice(0, 500)) {
    if (!item || typeof item !== 'object' || Array.isArray(item)) continue;
    const rec = item as Record<string, unknown>;
    if (typeof rec.id !== 'string' || !SAFE_AGENT_ID.test(rec.id)) continue;
    if (typeof rec.name !== 'string' || !rec.name.trim()) continue;
    if (typeof rec.version !== 'string' || !SAFE_VERSION.test(rec.version.trim())) continue;
    const distRaw = rec.distribution && typeof rec.distribution === 'object' ? rec.distribution as Record<string, unknown> : null;
    if (!distRaw) continue;

    const distribution: AcpRegistryAgent['distribution'] = {};
    if (distRaw.binary && typeof distRaw.binary === 'object' && !Array.isArray(distRaw.binary)) {
      const bins: Record<string, AcpRegistryBinaryTarget> = {};
      for (const [target, rawTarget] of Object.entries(distRaw.binary as Record<string, unknown>)) {
        if (!rawTarget || typeof rawTarget !== 'object') continue;
        const t = rawTarget as Record<string, unknown>;
        if (!isAllowedUrl(t.archive, allowLoopbackHttp)) continue;
        if (typeof t.cmd !== 'string' || !normalizeRegistryCmdPath(t.cmd)) continue;
        if (t.sha256 !== undefined && (typeof t.sha256 !== 'string' || !SAFE_SHA256.test(t.sha256))) continue;
        bins[target] = {
          archive: t.archive,
          cmd: t.cmd,
          ...(typeof t.sha256 === 'string' ? { sha256: t.sha256.toLowerCase() } : {}),
          ...(parseArgs(t.args) ? { args: parseArgs(t.args) } : {}),
          ...(parseEnvRecord(t.env) ? { env: parseEnvRecord(t.env) } : {}),
        };
      }
      if (Object.keys(bins).length) distribution.binary = bins;
    }

    if (distRaw.npx && typeof distRaw.npx === 'object') {
      const n = distRaw.npx as Record<string, unknown>;
      if (typeof n.package === 'string' && EXACT_NPX_PACKAGE.test(n.package)) {
        distribution.npx = {
          package: n.package,
          ...(parseArgs(n.args) ? { args: parseArgs(n.args) } : {}),
          ...(parseEnvRecord(n.env) ? { env: parseEnvRecord(n.env) } : {}),
        };
      }
    }

    if (distRaw.uvx && typeof distRaw.uvx === 'object') {
      const u = distRaw.uvx as Record<string, unknown>;
      if (typeof u.package === 'string' && EXACT_UVX_PACKAGE.test(u.package)) {
        distribution.uvx = {
          package: u.package,
          ...(parseArgs(u.args) ? { args: parseArgs(u.args) } : {}),
          ...(parseEnvRecord(u.env) ? { env: parseEnvRecord(u.env) } : {}),
        };
      }
    }

    if (!distribution.binary && !distribution.npx && !distribution.uvx) continue;
    agents.push({
      id: rec.id,
      name: rec.name.trim().slice(0, 160),
      version: rec.version.trim(),
      description: typeof rec.description === 'string' ? rec.description.slice(0, 1024) : '',
      ...(isAllowedUrl(rec.website, allowLoopbackHttp) ? { website: rec.website } : {}),
      ...(isAllowedUrl(rec.repository, allowLoopbackHttp) ? { repository: rec.repository } : {}),
      distribution,
    });
  }
  return { version, agents };
}

export function summarizeRegistryEntry(
  agent: AcpRegistryAgent,
  target: AcpRegistryPlatformTarget | undefined = platformTargetFor(),
  installedInstanceId?: string,
): AcpRegistryEntry {
  const distributions: AcpRegistryDistributionSummary[] = [];
  const bin = target ? agent.distribution.binary?.[target] : undefined;
  if (bin) {
    distributions.push({ kind: 'binary', archive: bin.archive, sha256: bin.sha256 });
  }
  if (agent.distribution.npx) {
    distributions.push({ kind: 'npx', packageSpec: agent.distribution.npx.package });
  }
  if (agent.distribution.uvx) {
    distributions.push({ kind: 'uvx', packageSpec: agent.distribution.uvx.package });
  }
  return {
    id: agent.id,
    name: agent.name,
    version: agent.version,
    description: agent.description,
    website: agent.website,
    repository: agent.repository,
    distributions,
    ...(installedInstanceId ? { installedInstanceId } : {}),
  };
}

function findInPath(bin: string, env: Record<string, string | undefined>): string | null {
  for (const dir of (env.PATH ?? '').split(delimiter).filter(Boolean)) {
    const candidate = join(dir, bin);
    if (Bun.which(candidate)) return candidate;
  }
  return Bun.which(bin) ?? null;
}

async function runChecked(cmd: string[], env: Record<string, string | undefined>, cwd?: string): Promise<string> {
  const proc = Bun.spawn(cmd, {
    cwd,
    env: env as Record<string, string>,
    stdout: 'pipe',
    stderr: 'pipe',
  });
  const [stdout, stderr, exitCode] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ]);
  if (exitCode !== 0) {
    throw new Error(`${cmd[0]} failed (exit ${exitCode}): ${(stderr || stdout).trim().slice(-600)}`);
  }
  return stdout;
}

/** Reject archive entries that contain `..` traversal or absolute paths before extraction. */
function assertSafeArchiveEntries(listing: string) {
  for (const rawLine of listing.split(/\r?\n/)) {
    const entry = rawLine.trim();
    if (!entry) continue;
    if (isAbsolute(entry) || entry.startsWith('/') || entry.startsWith('\\')) {
      throw new Error(`Archive contains unsafe absolute entry: ${entry}`);
    }
    const parts = entry.split(/[/\\]+/);
    if (parts.includes('..')) {
      throw new Error(`Archive contains path traversal entry: ${entry}`);
    }
  }
}

export interface AcpRegistryClientOptions {
  dataDir: string;
  registryUrl?: string;
  allowLoopbackHttp?: boolean;
  fetchImpl?: (url: string, init?: RequestInit) => Promise<Response>;
}

export class AcpRegistryClient {
  private readonly registryUrl: string;
  private readonly allowLoopbackHttp: boolean;
  private readonly fetchImpl: (url: string, init?: RequestInit) => Promise<Response>;
  private readonly cacheFile: string;
  private readonly agentsDir: string;
  private cached: { index: AcpRegistryIndex; fetchedAt: number } | null = null;

  constructor(options: AcpRegistryClientOptions) {
    this.registryUrl = options.registryUrl ?? DEFAULT_ACP_REGISTRY_URL;
    this.allowLoopbackHttp = options.allowLoopbackHttp ?? false;
    this.fetchImpl = options.fetchImpl ?? fetch;
    this.cacheFile = join(options.dataDir, 'acp-registry', 'registry.json');
    this.agentsDir = join(options.dataDir, 'acp-agents');
  }

  async fetchIndex(forceRefresh = false): Promise<AcpRegistryIndex> {
    if (!forceRefresh && this.cached && Date.now() - this.cached.fetchedAt < CACHE_TTL_MS) {
      return this.cached.index;
    }
    try {
      const response = await this.fetchImpl(this.registryUrl, {
        headers: { accept: 'application/json' },
        signal: AbortSignal.timeout(30_000),
      });
      if (!response.ok) throw new Error(`ACP Registry returned HTTP ${response.status}.`);
      const text = await response.text();
      if (Buffer.byteLength(text, 'utf8') > MAX_REGISTRY_BYTES) {
        throw new Error('ACP Registry response exceeded 2 MiB limit.');
      }
      const parsed = parseAcpRegistryIndex(JSON.parse(text), this.allowLoopbackHttp);
      this.cached = { index: parsed, fetchedAt: Date.now() };
      await mkdir(join(this.cacheFile, '..'), { recursive: true });
      await writeFile(this.cacheFile, text, 'utf8').catch(() => {});
      return parsed;
    } catch (error) {
      if (!forceRefresh) {
        try {
          const disk = await readFile(this.cacheFile, 'utf8');
          const parsed = parseAcpRegistryIndex(JSON.parse(disk), this.allowLoopbackHttp);
          this.cached = { index: parsed, fetchedAt: Date.now() };
          return parsed;
        } catch { /* fall through */ }
      }
      throw error;
    }
  }

  async installAgent(
    agentId: string,
    env: Record<string, string | undefined>,
    options: {
      preference?: 'auto' | AcpRegistryDistributionKind;
      platform?: NodeJS.Platform;
      arch?: NodeJS.Architecture;
      onProgress?: (line: string) => void;
    } = {},
  ): Promise<InstalledRegistryAgent> {
    const index = await this.fetchIndex(true);
    const agent = index.agents.find(a => a.id === agentId);
    if (!agent) throw new Error(`ACP Registry agent '${agentId}' was not found.`);

    const target = platformTargetFor(options.platform, options.arch);
    const pref = options.preference ?? 'auto';
    const order: AcpRegistryDistributionKind[] = pref === 'auto' ? ['binary', 'npx', 'uvx'] : [pref];

    for (const kind of order) {
      if (kind === 'binary' && target && agent.distribution.binary?.[target]) {
        return this.installBinary(agent, target, agent.distribution.binary[target]!, env, options.onProgress);
      }
      if (kind === 'npx' && agent.distribution.npx) {
        return this.installNpx(agent, agent.distribution.npx, env, options.onProgress);
      }
      if (kind === 'uvx' && agent.distribution.uvx) {
        return this.installUvx(agent, agent.distribution.uvx, env, options.onProgress);
      }
    }
    throw new Error(`No compatible distribution (${pref}) is available for '${agent.name}' on ${target ?? process.platform}.`);
  }

  private async installBinary(
    agent: AcpRegistryAgent,
    target: AcpRegistryPlatformTarget,
    bin: AcpRegistryBinaryTarget,
    env: Record<string, string | undefined>,
    onProgress?: (line: string) => void,
  ): Promise<InstalledRegistryAgent> {
    const relCmd = normalizeRegistryCmdPath(bin.cmd);
    if (!relCmd) throw new Error(`Unsafe binary command path in registry: ${bin.cmd}`);

    onProgress?.(`Downloading ${agent.name} v${agent.version} (${target})…`);
    const response = await this.fetchImpl(bin.archive, { signal: AbortSignal.timeout(5 * 60_000) });
    if (!response.ok) throw new Error(`Download failed with HTTP ${response.status}.`);
    const data = new Uint8Array(await response.arrayBuffer());
    if (data.byteLength > MAX_ARCHIVE_BYTES) throw new Error('Downloaded archive exceeds 512 MiB limit.');

    if (bin.sha256) {
      const actual = createHash('sha256').update(data).digest('hex');
      if (actual !== bin.sha256.toLowerCase()) {
        throw new Error(`SHA-256 verification failed for ${agent.name}: expected ${bin.sha256}, got ${actual}.`);
      }
      onProgress?.(`Verified SHA-256 checksum (${actual.slice(0, 12)}…).`);
    }

    const installRoot = join(this.agentsDir, agent.id, encodeURIComponent(agent.version), target);
    const stagingDir = `${installRoot}.staging-${Date.now()}`;
    const archivePath = join(stagingDir, 'archive');
    await mkdir(stagingDir, { recursive: true });
    try {
      await writeFile(archivePath, data);
      const urlPath = new URL(bin.archive).pathname.toLowerCase();
      const extractDir = join(stagingDir, 'out');
      await mkdir(extractDir, { recursive: true });

      if (urlPath.endsWith('.zip')) {
        onProgress?.('Inspecting and extracting zip archive…');
        const listing = await runChecked(['unzip', '-Z1', archivePath], env);
        assertSafeArchiveEntries(listing);
        await runChecked(['unzip', '-oq', archivePath, '-d', extractDir], env);
      } else if (urlPath.endsWith('.tar.gz') || urlPath.endsWith('.tgz') || urlPath.endsWith('.tar.xz') || urlPath.endsWith('.tar')) {
        onProgress?.('Inspecting and extracting tar archive…');
        const listing = await runChecked(['tar', '-tf', archivePath], env);
        assertSafeArchiveEntries(listing);
        await runChecked(['tar', '-xf', archivePath, '-C', extractDir], env);
      } else {
        // Standalone executable binary.
        const dest = join(extractDir, relCmd);
        await mkdir(join(dest, '..'), { recursive: true });
        await writeFile(dest, data);
      }

      const candidate = resolve(extractDir, relCmd);
      const relCheck = relative(extractDir, candidate);
      if (!relCheck || relCheck.startsWith('..') || isAbsolute(relCheck)) {
        throw new Error(`Binary path escapes install root: ${bin.cmd}`);
      }
      await stat(candidate);
      await chmod(candidate, 0o755).catch(() => {});

      await rm(installRoot, { recursive: true, force: true });
      await mkdir(join(installRoot, '..'), { recursive: true });
      const { rename } = await import('node:fs/promises');
      await rename(extractDir, installRoot);

      const finalBin = resolve(installRoot, relCmd);
      const installed: InstalledRegistryAgent = {
        agentId: agent.id,
        name: agent.name,
        version: agent.version,
        distribution: 'binary',
        binaryPath: finalBin,
        args: bin.args ?? [],
        env: bin.env ?? {},
      };
      await writeFile(join(installRoot, '.iron-receipt.json'), JSON.stringify(installed, null, 2), 'utf8');
      onProgress?.(`Installed ${agent.name} v${agent.version}.`);
      return installed;
    } finally {
      await rm(stagingDir, { recursive: true, force: true }).catch(() => {});
    }
  }

  private async installNpx(
    agent: AcpRegistryAgent,
    npx: AcpRegistryPackageDistribution,
    env: Record<string, string | undefined>,
    onProgress?: (line: string) => void,
  ): Promise<InstalledRegistryAgent> {
    const runner = findInPath('npx', env) ?? findInPath('bunx', env);
    if (!runner) throw new Error('Neither `npx` nor `bunx` was found on PATH.');
    onProgress?.(`Configured ${agent.name} v${agent.version} via ${npx.package}.`);
    const args = runner.endsWith('bunx')
      ? [npx.package, ...(npx.args ?? [])]
      : ['-y', npx.package, ...(npx.args ?? [])];
    return {
      agentId: agent.id,
      name: agent.name,
      version: agent.version,
      distribution: 'npx',
      binaryPath: runner,
      args,
      env: npx.env ?? {},
    };
  }

  private async installUvx(
    agent: AcpRegistryAgent,
    uvx: AcpRegistryPackageDistribution,
    env: Record<string, string | undefined>,
    onProgress?: (line: string) => void,
  ): Promise<InstalledRegistryAgent> {
    const runner = findInPath('uvx', env);
    if (!runner) throw new Error('`uvx` (from uv) was not found on PATH.');
    onProgress?.(`Configured ${agent.name} v${agent.version} via ${uvx.package}.`);
    return {
      agentId: agent.id,
      name: agent.name,
      version: agent.version,
      distribution: 'uvx',
      binaryPath: runner,
      args: [uvx.package, ...(uvx.args ?? [])],
      env: uvx.env ?? {},
    };
  }
}
