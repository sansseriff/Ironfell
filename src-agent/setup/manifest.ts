/**
 * Provider compatibility manifest, default models, and vendor CLI install
 * scripts (plans/specs/native-agents.md §2–§3, NA-4).
 * Ported from T3 Code's `model-manifest.json`, `providerCompatibility.ts`, and
 * `vendorCliInstall.ts` (MIT License, Copyright (c) 2026 T3 Tools Inc.; see
 * third-party-licenses/t3code.txt).
 */
import { homedir } from 'node:os';
import { join } from 'node:path';
import type { BuiltinDriver, CompatibilityAdvisory, CompatibilityStatus, ProviderAuthMethod, ProviderModel } from '../../src-ui/agent/protocol';

interface CompatibilityPolicy {
  versionPattern?: RegExp;
  recommendedRange: string;
  ranges: { range: string; status: CompatibilityStatus }[];
}

export interface ProviderDefinition {
  id: BuiltinDriver;
  label: string;
  binary: string;
  description: string;
  runtimeSupported: boolean;
  configDirLabel: string;
  configDirEnv: string;
  install: { posix: string; windows: string };
  authMethods: ProviderAuthMethod[];
  compatibility: CompatibilityPolicy;
  models: ProviderModel[];
}

export const PROVIDER_DEFINITIONS: Record<BuiltinDriver, ProviderDefinition> = {
  claude: {
    id: 'claude',
    label: 'Claude Code',
    binary: 'claude',
    description: 'Anthropic Claude Code CLI with your Claude subscription or Console login.',
    runtimeSupported: true,
    configDirLabel: 'Claude config folder (CLAUDE_CONFIG_DIR)',
    configDirEnv: 'CLAUDE_CONFIG_DIR',
    install: {
      posix: 'curl -fsSL https://claude.ai/install.sh | bash',
      windows: 'irm https://claude.ai/install.ps1 | iex',
    },
    authMethods: [
      { id: 'claudeai', name: 'Claude subscription', description: 'Claude Pro, Max, Team, or Enterprise plan.', kind: 'browser' },
      { id: 'console', name: 'Anthropic Console', description: 'API usage billing from an Anthropic Console account.', kind: 'browser' },
      { id: 'sso', name: 'Single sign-on', description: "Your organization's SSO.", kind: 'browser' },
    ],
    compatibility: {
      versionPattern: /^(\d+\.\d+\.\d+)(?:-[0-9A-Za-z.-]+)?$/,
      recommendedRange: '>=2.1.301',
      ranges: [
        { range: '>=2.1.280', status: 'supported' },
        { range: '>=2.1.111 <2.1.280', status: 'graceful' },
        { range: '<2.1.111', status: 'unsupported' },
      ],
    },
    models: [
      { slug: 'claude-opus-5-6', name: 'Claude Opus 5.6' },
      { slug: 'claude-sonnet-5-6', name: 'Claude Sonnet 5.6' },
      { slug: 'claude-opus-5-5', name: 'Claude Opus 5.5' },
      { slug: 'claude-haiku-5-5', name: 'Claude Haiku 5.5' },
      { slug: 'claude-fable-5-2', name: 'Claude Fable 5.2' },
    ],
  },
  codex: {
    id: 'codex',
    label: 'Codex',
    binary: 'codex',
    description: 'OpenAI Codex CLI with your ChatGPT account or OpenAI API key.',
    runtimeSupported: true,
    configDirLabel: 'Codex home folder (CODEX_HOME)',
    configDirEnv: 'CODEX_HOME',
    install: {
      // CODEX_NON_INTERACTIVE skips the script's "Start Codex now?" prompt.
      posix: 'curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh',
      windows: "$env:CODEX_NON_INTERACTIVE='1'; irm https://chatgpt.com/codex/install.ps1 | iex",
    },
    authMethods: [
      { id: 'chatgpt', name: 'ChatGPT account', description: 'Sign in with ChatGPT in your browser.', kind: 'browser' },
      { id: 'chatgptDeviceCode', name: 'Device code', description: 'Sign in using a one-time code on another device.', kind: 'deviceCode' },
      { id: 'apiKey', name: 'OpenAI API key', description: 'Authenticate Codex with an OpenAI API key.', kind: 'apiKey' },
    ],
    compatibility: {
      versionPattern: /^(\d+\.\d+\.\d+)(?:-[0-9A-Za-z.-]+)?$/,
      recommendedRange: '>=0.159.0',
      ranges: [
        { range: '>=0.156.0', status: 'supported' },
        { range: '>=0.149.0 <0.156.0', status: 'unsupported' },
        { range: '<0.149.0', status: 'broken' },
      ],
    },
    models: [
      { slug: 'gpt-6.3-astra', name: 'GPT-6.3 Astra' },
      { slug: 'gpt-6.1-sol', name: 'GPT-6.1 Sol' },
      { slug: 'gpt-6-luna', name: 'GPT-6 Luna' },
    ],
  },
  antigravity: {
    id: 'antigravity',
    label: 'Antigravity',
    binary: 'agy',
    description: 'Google Antigravity CLI over ACP with your Google account.',
    runtimeSupported: true,
    configDirLabel: 'Antigravity profile folder (GEMINI_HOME)',
    configDirEnv: 'GEMINI_HOME',
    install: {
      posix: 'curl -fsSL https://antigravity.google/cli/install.sh | bash',
      windows: 'irm https://antigravity.google/cli/install.ps1 | iex',
    },
    authMethods: [
      { id: 'google', name: 'Google account', description: 'Sign in with Google, then paste the code it shows.', kind: 'browser' },
    ],
    compatibility: {
      versionPattern: /^(?:agy_acp_server_)?(\d+\.\d+\.\d+)(?:-[0-9A-Za-z.-]+)?$/,
      recommendedRange: '>=1.5.22 <2',
      ranges: [
        { range: '>=1.5.1 <2', status: 'supported' },
        { range: '<1.5.1', status: 'broken' },
      ],
    },
    models: [
      { slug: 'gemini-4-neon', name: 'Gemini Neon' },
      { slug: 'gemini-4-carbon', name: 'Gemini Carbon' },
      { slug: 'gemini-helium', name: 'Gemini Helium' },
      { slug: 'gemini-4-hydrogen', name: 'Gemini Hydrogen' },
    ],
  },
};

export const PROVIDER_ORDER: BuiltinDriver[] = ['claude', 'codex', 'antigravity'];

/** Whether a driver (or a built-in instance id) is one of the three first-party CLIs. */
export function isBuiltinDriver(value: unknown): value is BuiltinDriver {
  return value === 'claude' || value === 'codex' || value === 'antigravity';
}

export function vendorInstallCommand(provider: BuiltinDriver, platform: NodeJS.Platform = process.platform): string {
  const cmd = PROVIDER_DEFINITIONS[provider].install;
  return platform === 'win32' ? cmd.windows : cmd.posix;
}

/** Directories where install scripts and package managers place CLIs outside an already-running process's PATH. */
export function vendorInstallDirectories(home = homedir(), platform: NodeJS.Platform = process.platform): string[] {
  // Package managers' folders too: a slow login shell (main.ts) must not make an installed CLI look missing.
  if (platform !== 'win32') return [
    join(home, '.local', 'bin'), join(home, '.claude', 'local'),
    '/opt/homebrew/bin', '/usr/local/bin', join(home, '.bun', 'bin'), join(home, '.volta', 'bin'), join(home, '.npm-global', 'bin'),
  ];
  const localAppData = process.env.LOCALAPPDATA ?? join(home, 'AppData', 'Local');
  return [
    join(home, '.local', 'bin'),
    join(localAppData, 'Programs', 'OpenAI', 'Codex', 'bin'),
    join(localAppData, 'agy', 'bin'),
  ];
}

function parseSemverTuple(raw: string): [number, number, number] | null {
  const m = raw.replace(/^v/, '').match(/^(\d+)(?:\.(\d+))?(?:\.(\d+))?$/);
  if (!m) return null;
  return [Number(m[1]), Number(m[2] ?? 0), Number(m[3] ?? 0)];
}

export function compareSemver(a: [number, number, number], b: [number, number, number]): number {
  for (let i = 0; i < 3; i++) if (a[i]! !== b[i]!) return a[i]! - b[i]!;
  return 0;
}

export function satisfiesRange(version: string, range: string): boolean {
  const v = parseSemverTuple(version);
  if (!v) return false;
  return range.split('||').some(group => {
    const tokens = group.trim().split(/\s+/).filter(Boolean);
    return tokens.every(token => {
      const m = token.match(/^(>=|>|<=|<|=)?v?(\d+(?:\.\d+){0,2})$/);
      if (!m) return false;
      const op = m[1] ?? '=';
      const target = parseSemverTuple(m[2]!);
      if (!target) return false;
      const cmp = compareSemver(v, target);
      if (op === '>=') return cmp >= 0;
      if (op === '>') return cmp > 0;
      if (op === '<=') return cmp <= 0;
      if (op === '<') return cmp < 0;
      return cmp === 0;
    });
  });
}

export function checkCompatibility(provider: BuiltinDriver, rawVersion: string | undefined): CompatibilityAdvisory {
  const policy = PROVIDER_DEFINITIONS[provider].compatibility;
  const unprefixed = rawVersion?.trim().replace(/^v/, '');
  const extracted = unprefixed && policy.versionPattern ? unprefixed.match(policy.versionPattern)?.[1] : unprefixed;
  const status: CompatibilityStatus = extracted && /^\d+\.\d+\.\d+$/.test(extracted)
    ? (policy.ranges.find(r => satisfiesRange(extracted, r.range))?.status ?? 'unknown')
    : 'unknown';
  const base =
    status === 'broken' ? 'This CLI version is known to be incompatible with Iron.'
    : status === 'unsupported' ? 'This CLI version is outside the supported range.'
    : status === 'graceful' ? 'This CLI version has limited compatibility with Iron.'
    : undefined;
  return {
    status,
    message: base ? `${base} Recommended: ${policy.recommendedRange}.` : undefined,
    recommendedRange: policy.recommendedRange,
  };
}
