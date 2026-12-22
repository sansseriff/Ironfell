import { describe, expect, test } from 'bun:test';
import { chmod, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { AGENT_PROTOCOL, type HostMessage, type ProviderStatus, type SetupState } from '../src-ui/agent/protocol';
import { startHost } from '../src-agent/host';
import { AuthManager, validClaudeSignInUrl, validSignInUrl } from '../src-agent/setup/auth';
import { InstallManager } from '../src-agent/setup/install';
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
    const env = { PATH: `${binDir}:${bunDir}:/usr/bin:/bin`, HOME: dir, CODEX_HOME: codexHome, IRON_CODEX_BIN: targetBin };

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

  test('setup hardening: prerelease Claude version, strict sign-in URLs, installer cancel/retry isolation, and auth error recovery', async () => {
    // Prerelease Claude version parses cleanly as supported.
    expect(checkCompatibility('claude', '2.1.347-beta.1').status).toBe('supported');
    // Codex/generic sign-in URL rejects cleartext http, credentials, and whitespace.
    expect(validSignInUrl('https://auth.openai.com/authorize?code=1')).toBe('https://auth.openai.com/authorize?code=1');
    expect(validSignInUrl('http://auth.openai.com/authorize')).toBeUndefined();
    expect(validSignInUrl('https://user:pass@auth.openai.com/')).toBeUndefined();
    expect(validSignInUrl('https://auth.openai.com/ bad')).toBeUndefined();

    // Installer cancel + immediate retry isolates old child exit and fails when CLI not detected.
    const states: any[] = [];
    const mgr = new InstallManager(
      (s) => { if (s) states.push(s); },
      async () => 'It installed, but Iron cannot find it.',
      { claude: 'sleep 2', codex: 'echo done' },
    );
    mgr.start('claude', process.env);
    mgr.cancel('claude');
    expect(mgr.current?.status).toBe('cancelled');
    mgr.start('codex', process.env);
    const deadline = Date.now() + 4000;
    while (Date.now() < deadline && mgr.current?.status === 'running') {
      await new Promise(r => setTimeout(r, 25));
    }
    expect(mgr.current?.provider).toBe('codex');
    expect(mgr.current?.status).toBe('failed');
    expect(mgr.current?.error).toContain('cannot find it');

    // Closing a failed install forgets it.
    void mgr.cancel('codex');
    expect(mgr.current).toBeNull();

    // A download that fails is not an install that worked: the pipe's shell reads nothing and exits 0.
    const offline = new InstallManager(() => {}, async () => null, { claude: 'curl -fsSL http://127.0.0.1:9/install.sh | bash' });
    offline.start('claude', process.env);
    while (Date.now() < deadline && offline.current?.status === 'running') await new Promise(r => setTimeout(r, 25));
    expect(offline.current?.status).toBe('failed');
    expect(offline.current?.error).toContain('Could not download the installer');

    // A stopped installer has ended before the next one starts.
    const log = join(tmpdir(), `iron-installers-${Date.now()}`);
    const turns = new InstallManager(() => {}, async () => null, {
      claude: `trap 'sleep 0.3; echo first-ended >> ${log}; exit 1' TERM; while :; do sleep 0.05; done`,
      codex: `echo second-started >> ${log}`,
    });
    turns.start('claude', process.env);
    await new Promise(r => setTimeout(r, 200));
    void turns.cancel('claude');
    turns.start('codex', process.env);
    while (Date.now() < deadline && turns.current?.status === 'running') await new Promise(r => setTimeout(r, 25));
    expect((await readFile(log, 'utf8')).trim().split('\n')).toEqual(['first-ended', 'second-started']);
    await rm(log);

    // AuthManager handles missing Claude binary (async ENOENT) without crashing host.
    const authStates: any[] = [];
    const auth = new AuthManager((s) => { if (s) authStates.push(s); }, async () => 'unknown');
    await auth.start('claude', 'claudeai', '/nonexistent/iron-missing-claude-bin', process.env);
    const authDeadline = Date.now() + 3000;
    while (Date.now() < authDeadline && auth.current?.status !== 'failed') {
      await new Promise(r => setTimeout(r, 20));
    }
    expect(auth.current?.status).toBe('failed');

    // AuthManager settles Codex login on abrupt process exit instead of hanging forever.
    const dir = await mkdtemp(join(tmpdir(), 'iron-auth-crash-'));
    const crashCodex = join(dir, 'crash-codex.js');
    await writeFile(crashCodex, `#!/usr/bin/env bun
let buf = '';
process.stdin.on('data', (chunk) => {
  buf += chunk.toString('utf8');
  let nl;
  while ((nl = buf.indexOf('\\n')) >= 0) {
    const line = buf.slice(0, nl).trim();
    buf = buf.slice(nl + 1);
    if (!line) continue;
    const msg = JSON.parse(line);
    if (msg.method === 'initialize') process.stdout.write(JSON.stringify({ id: msg.id, result: {} }) + '\\n');
    if (msg.method === 'account/login/start') {
      process.stdout.write(JSON.stringify({ id: msg.id, result: { type: 'chatgpt', loginId: 'l1', authUrl: 'https://auth.openai.com/start' } }) + '\\n');
      setTimeout(() => process.exit(1), 50);
    }
  }
});
`, 'utf8');
    await chmod(crashCodex, 0o755);
    try {
      await auth.start('codex', 'chatgpt', crashCodex, process.env);
      expect(auth.current?.status).toBe('failed');

      // Failed account/login/start (before awaiting completion) must NOT cause an unhandled rejection.
      const failStartCodex = join(dir, 'fail-start-codex.js');
      await writeFile(failStartCodex, `#!/usr/bin/env bun
let buf = '';
process.stdin.on('data', (chunk) => {
  buf += chunk.toString('utf8');
  let nl;
  while ((nl = buf.indexOf('\\n')) >= 0) {
    const line = buf.slice(0, nl).trim();
    buf = buf.slice(nl + 1);
    if (!line) continue;
    const msg = JSON.parse(line);
    if (msg.method === 'initialize') process.stdout.write(JSON.stringify({ id: msg.id, result: {} }) + '\\n');
    if (msg.method === 'account/login/start') {
      process.stdout.write(JSON.stringify({ id: msg.id, error: { code: -32000, message: 'device code login is not enabled' } }) + '\\n');
    }
  }
});
`, 'utf8');
      await chmod(failStartCodex, 0o755);
      await auth.start('codex', 'chatgptDeviceCode', failStartCodex, process.env);
      expect(auth.current?.status).toBe('failed');
      expect(auth.current?.error).toContain('device-code');
    } finally {
      await rm(dir, { recursive: true, force: true });
    }
  });
});
