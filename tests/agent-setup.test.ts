import { describe, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { AGENT_PROTOCOL, type HostMessage, type ProviderStatus, type SetupState } from '../src-ui/agent/protocol';
import { startHost } from '../src-agent/host';
import { validClaudeSignInUrl } from '../src-agent/setup/auth';
import { checkCompatibility, satisfiesRange, vendorInstallCommand } from '../src-agent/setup/manifest';
import { SetupStore } from '../src-agent/setup/store';

describe('NA-4 manifest & compatibility', () => {
  test('semver ranges and compatibility policies classify supported, graceful, unsupported, and broken versions', () => {
    expect(satisfiesRange('2.1.347', '>=2.1.280')).toBe(true);
    expect(satisfiesRange('0.148.0', '<0.149.0')).toBe(true);
    expect(checkCompatibility('claude', '2.1.347').status).toBe('supported');
    expect(checkCompatibility('claude', '2.1.200').status).toBe('graceful');
    expect(checkCompatibility('claude', '2.0.0').status).toBe('unsupported');
    expect(checkCompatibility('codex', '0.178.0-alpha.5').status).toBe('supported');
    expect(checkCompatibility('codex', '0.145.0').status).toBe('broken');
    expect(checkCompatibility('antigravity', 'agy_acp_server_1.5.30').status).toBe('supported');
    expect(checkCompatibility('antigravity', '1.4.5').status).toBe('broken');
  });

  test('vendor install commands match official non-interactive scripts', () => {
    expect(vendorInstallCommand('claude', 'darwin')).toContain('claude.ai/install.sh');
    expect(vendorInstallCommand('codex', 'darwin')).toContain('CODEX_NON_INTERACTIVE=1');
    expect(vendorInstallCommand('antigravity', 'darwin')).toContain('antigravity.google/cli/install.sh');
  });

  test('validClaudeSignInUrl accepts only HTTPS Anthropic/Claude hosts', () => {
    expect(validClaudeSignInUrl('https://claude.ai/oauth/authorize?code=1')).toBeTruthy();
    expect(validClaudeSignInUrl('https://console.anthropic.com/login')).toBeTruthy();
    expect(validClaudeSignInUrl('http://claude.ai/login')).toBeUndefined();
    expect(validClaudeSignInUrl('https://evil.example/claude.ai')).toBeUndefined();
  });
});

describe('NA-4 SetupStore', () => {
  test('persists welcomeDone and provider config across reloads', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'iron-setup-store-'));
    try {
      const a = new SetupStore(dir);
      await a.load();
      expect(a.current.welcomeDone).toBe(false);
      await a.setWelcomeDone(true);
      await a.saveProvider('codex', { label: 'Work Codex', defaultModel: 'gpt-6.3-astra', configDir: '~/.codex-work' });

      const b = new SetupStore(dir);
      await b.load();
      expect(b.current.welcomeDone).toBe(true);
      expect(b.providerConfig('codex')).toEqual({
        label: 'Work Codex',
        defaultModel: 'gpt-6.3-astra',
        configDir: '~/.codex-work',
      });
    } finally {
      await rm(dir, { recursive: true, force: true });
    }
  });
});

/** Mock Codex binary installed by the simulated vendor installer: supports --version and app-server auth/login/start. */
const FAKE_INSTALLED_CODEX = `#!/usr/bin/env bun
if (process.argv.includes('--version')) {
  console.log('codex-cli 0.178.0');
  process.exit(0);
}
const fs = require('node:fs');
const path = require('node:path');
const stateFile = path.join(process.env.CODEX_HOME, 'logged-in.json');
const decoder = new TextDecoder();
let buf = '';
const write = (m) => process.stdout.write(JSON.stringify(m) + '\\n');
for await (const chunk of Bun.stdin.stream()) {
  buf += decoder.decode(chunk, { stream: true });
  let nl;
  while ((nl = buf.indexOf('\\n')) >= 0) {
    const line = buf.slice(0, nl).trim();
    buf = buf.slice(nl + 1);
    if (!line) continue;
    const msg = JSON.parse(line);
    if (msg.method === 'initialize') write({ id: msg.id, result: { userAgent: 'codex-cli/0.178.0' } });
    else if (msg.method === 'account/read') {
      const acct = fs.existsSync(stateFile) ? JSON.parse(fs.readFileSync(stateFile, 'utf8')) : null;
      write({ id: msg.id, result: { account: acct } });
    } else if (msg.method === 'model/list') {
      write({ id: msg.id, result: { data: [{ model: 'gpt-6.3-astra', displayName: 'GPT-6.3 Astra' }] } });
    } else if (msg.method === 'account/login/start') {
      if (msg.params?.type === 'apiKey' && msg.params?.apiKey === 'sk-test-valid') {
        fs.mkdirSync(process.env.CODEX_HOME, { recursive: true });
        fs.writeFileSync(stateFile, JSON.stringify({ email: 'dev@iron.test', planType: 'api' }));
        write({ id: msg.id, result: { type: 'apiKey' } });
      } else {
        write({ id: msg.id, error: { code: -32000, message: 'bad key' } });
      }
    } else if (msg.method === 'account/logout') {
      fs.rmSync(stateFile, { force: true });
      write({ id: msg.id, result: {} });
    } else if (msg.id !== undefined) {
      write({ id: msg.id, result: {} });
    }
  }
}
`;

describe('NA-4 exit flow: machine without codex installs and signs in from Iron', () => {
  test('installs missing codex via installer, re-probes version/models, signs in via API key, and dismisses welcome', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'iron-na4-exit-'));
    const binDir = join(dir, 'bin');
    const codexHome = join(dir, 'codex-home');
    const targetBin = join(binDir, 'codex');
    const encodedScript = Buffer.from(FAKE_INSTALLED_CODEX, 'utf8').toString('base64');
    // Simulated vendor installer script drops the executable into binDir/codex.
    const installCmd = `mkdir -p '${binDir}' && printf '%s' '${encodedScript}' | base64 -d > '${targetBin}' && chmod +x '${targetBin}' && echo 'Installed codex 0.178.0'`;
    const bunDir = join(process.execPath, '..');
    // Isolated PATH with bun + system utilities, NO codex installed initially.
    const env = { PATH: `${binDir}:${bunDir}:/usr/bin:/bin`, HOME: dir, CODEX_HOME: codexHome };

    const token = 's'.repeat(48);
    const host = await startHost({
      token,
      origins: [],
      dataDir: join(dir, 'data'),
      claude: { executable: null, env },
      codex: { executable: null, env },
      baseEnv: env,
      installCommands: { codex: installCmd },
    });

    let latestProviders: ProviderStatus[] = [];
    let latestSetup: SetupState | null = null;
    const waiters: (() => void)[] = [];

    const ws = new WebSocket(`ws://127.0.0.1:${host.port}/ws`, [AGENT_PROTOCOL, token]);
    await new Promise<void>((resolve, reject) => {
      ws.onopen = () => resolve();
      ws.onerror = () => reject(new Error('WS failed'));
    });
    ws.onmessage = (ev) => {
      const msg = JSON.parse(String(ev.data)) as HostMessage;
      if (msg.type === 'hello') { latestProviders = msg.providers; latestSetup = msg.setup; }
      if (msg.type === 'providers') latestProviders = msg.providers;
      if (msg.type === 'setup') latestSetup = msg.setup;
      for (const wake of waiters.splice(0)) wake();
    };

    const until = <T>(pred: () => T | undefined, timeoutMs = 15_000): Promise<T> =>
      new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('Timed out waiting for setup state')), timeoutMs);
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
      // 1. Initially welcomeDone is false and codex is NOT installed.
      await until(() => (latestSetup ? true : undefined));
      expect(latestSetup!.welcomeDone).toBe(false);
      expect(latestProviders.find(p => p.id === 'codex')?.installed).toBe(false);

      // 2. Run vendor installer for codex -> streams output, installs binary, auto-reprobes.
      ws.send(JSON.stringify({ type: 'install_provider', provider: 'codex' }));
      await until(() => (latestSetup?.installJob?.status === 'completed' ? true : undefined));
      const afterInstall = await until(() => {
        const c = latestProviders.find(p => p.id === 'codex');
        return c?.installed ? c : undefined;
      });
      expect(afterInstall.version).toBe('0.178.0');
      expect(afterInstall.compatibility?.status).toBe('supported');
      expect(afterInstall.auth?.status).toBe('signed-out');

      // 3. Sign in to Codex via API key flow -> confirms account via account/read -> status becomes signed-in.
      ws.send(JSON.stringify({ type: 'start_login', provider: 'codex', methodId: 'apiKey' }));
      await until(() => (latestSetup?.authFlow?.status === 'waiting' && latestSetup.authFlow.acceptsApiKey ? true : undefined));
      ws.send(JSON.stringify({ type: 'submit_login', provider: 'codex', value: 'sk-test-valid' }));
      await until(() => (latestSetup?.authFlow?.status === 'completed' ? true : undefined));
      const signedIn = latestProviders.find(p => p.id === 'codex');
      expect(signedIn?.auth?.status).toBe('signed-in');
      expect(signedIn?.auth?.detail).toContain('dev@iron.test');

      // 4. Dismiss welcome persists welcomeDone = true.
      ws.send(JSON.stringify({ type: 'dismiss_welcome', done: true }));
      await until(() => (latestSetup?.welcomeDone === true ? true : undefined));
      expect(latestSetup!.welcomeDone).toBe(true);
    } finally {
      ws.close();
      host.stop();
      await rm(dir, { recursive: true, force: true });
    }
  });
});
