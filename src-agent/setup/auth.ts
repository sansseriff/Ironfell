/**
 * Interactive provider sign-in and sign-out flows (plans/specs/native-agents.md
 * §2, NA-4). Ported from T3 Code's `ClaudeAuth.ts` and `CodexCliAuth.ts` (MIT
 * License, Copyright (c) 2026 T3 Tools Inc.; see third-party-licenses/t3code.txt).
 *
 * Iron never reads, stores, or transmits credentials itself: each CLI owns its
 * own login store (`claude auth login`, Codex `account/login/start`).
 */
import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { chmod, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import type { AuthFlowState, BuiltinDriver, ProviderId } from '../../src-ui/agent/protocol';
import { CodexAppServerClient } from '../codex';

const CLAUDE_HOSTS = /(?:^|\.)(?:claude\.ai|claude\.com|anthropic\.com)$/i;
const DEVICE_CODE_DISABLED = /device code login is not enabled|device code request failed with status 40[34]/i;
const LOGIN_WAIT_TIMEOUT_MS = 10 * 60 * 1000;
const CODE_CHECK_TIMEOUT_MS = 60 * 1000;

export function validSignInUrl(raw: string): string | undefined {
  const text = raw.trim();
  if (!text || text.length > 16_384 || /[\s\x00-\x1f\x7f]/.test(text)) return undefined;
  try {
    const u = new URL(text);
    return u.protocol === 'https:' && !u.username && !u.password && !!u.hostname ? text : undefined;
  } catch {
    return undefined;
  }
}

export function validClaudeSignInUrl(raw: string): string | undefined {
  const safe = validSignInUrl(raw);
  if (!safe) return undefined;
  try {
    return CLAUDE_HOSTS.test(new URL(safe).hostname) ? safe : undefined;
  } catch {
    return undefined;
  }
}

function quoteShell(value: string): string {
  return `'${value.replaceAll("'", `'"'"'`)}'`;
}

type LoginStatus = 'signed-in' | 'signed-out' | 'unknown';

interface ActiveFlow {
  id: number;
  provider: ProviderId;
  submit(value: string): Promise<void>;
  cancel(): Promise<void> | void;
}

export class AuthManager {
  private active: ActiveFlow | null = null;
  private activeId = 0;
  private state: AuthFlowState | null = null;
  private terminating = new Set<Promise<void>>();

  constructor(
    private readonly onUpdate: (state: AuthFlowState | null) => void,
    /** Re-probes the provider and returns what it now says about its login. */
    private readonly onChanged: (provider: ProviderId) => Promise<LoginStatus>,
  ) {}

  get current(): AuthFlowState | null {
    return this.state;
  }

  private emit(next: AuthFlowState | null) {
    this.state = next;
    this.onUpdate(next);
  }

  cancel(provider?: ProviderId): Promise<void> {
    return this.stop(provider, true);
  }

  /** `tell` is false when another sign-in takes over at once: what is shown goes straight to that one. */
  private stop(provider: ProviderId | undefined, tell: boolean): Promise<void> {
    if (!this.active) {
      // Asked to stop before its CLI has even been started.
      if (this.state?.status === 'starting' && (!provider || this.state.provider === provider)) {
        this.activeId++;
        if (tell) this.emit({ ...this.state, status: 'cancelled' });
      }
      return provider ? Promise.resolve() : Promise.allSettled([...this.terminating]).then(() => {});
    }
    if (provider && this.active.provider !== provider) return Promise.resolve();
    const flow = this.active;
    this.active = null;
    this.activeId++;
    const done = Promise.resolve(flow.cancel()).catch(() => {});
    this.terminating.add(done);
    void done.finally(() => this.terminating.delete(done));
    if (tell && this.state?.provider === flow.provider) {
      this.emit({ ...this.state, status: 'cancelled', message: 'Sign-in cancelled.' });
    }
    return provider ? done : Promise.allSettled([...this.terminating]).then(() => {});
  }

  async submit(provider: ProviderId, value: string): Promise<void> {
    if (!this.active || this.active.provider !== provider) {
      throw new Error('No sign-in flow is waiting for input.');
    }
    await this.active.submit(value);
  }

  async start(
    provider: ProviderId,
    methodId: string,
    executable: string,
    env: Record<string, string | undefined>,
    /** The CLI behind this instance (an extra account shares its driver's flow). */
    driver: BuiltinDriver = provider as BuiltinDriver,
  ): Promise<void> {
    // The last sign-in's CLI is gone before the next one starts, so they never
    // share a callback port. Stopping meanwhile supersedes this one.
    const stopped = this.stop(undefined, false);
    const id = ++this.activeId;
    this.emit({ provider, methodId, status: 'starting' });
    await stopped;
    if (this.activeId !== id) return;
    try {
      if (driver === 'claude') await this.startClaude(methodId, executable, env, provider);
      else if (driver === 'codex') await this.startCodex(methodId, executable, env, provider);
      else await this.startAntigravity(methodId, executable, env, provider);
    } catch (error) {
      // Before its CLI ran (no room for its temporary folder, say).
      if (this.state?.provider === provider && this.state.status === 'starting') this.emit({ provider, methodId, status: 'failed', error: `Could not start signing in: ${error instanceof Error ? error.message : String(error)}` });
    }
  }

  async logout(provider: ProviderId, executable: string, env: Record<string, string | undefined>, driver: BuiltinDriver = provider as BuiltinDriver): Promise<void> {
    await this.cancel(provider);
    if (driver === 'claude' || driver === 'antigravity') {
      const args = driver === 'claude' ? ['auth', 'logout'] : ['logout'];
      const child = Bun.spawn([executable, ...args], { stdin: 'ignore', stdout: 'ignore', stderr: 'ignore', env: env as Record<string, string>, timeout: 15_000 });
      const code = await child.exited;
      if (await this.onChanged(provider) === 'signed-in' || code !== 0) throw new Error('Could not sign out. Try again, or sign out in a terminal.');
      return;
    }
    if (driver === 'codex') {
      const client = new CodexAppServerClient(executable, ['app-server', '--listen', 'stdio://'], homedir(), env);
      try {
        await client.request('initialize', { clientInfo: { name: 'iron-auth', title: 'Iron', version: '0.1.0' }, capabilities: { experimentalApi: true } }, 10_000);
        client.notify('initialized');
        await client.request('account/logout', {}, 15_000);
      } finally {
        client.close();
      }
      await this.onChanged(provider);
    }
  }

  /**
   * Claude Code. A stand-in browser records the link the CLI wants to open, so
   * the page opens only when the person presses the button. That link returns to
   * the CLI by itself; the one it prints ends in a code to paste, and is used
   * only when no link was recorded (Windows, or a CLI that ignores BROWSER).
   */
  private async startClaude(methodId: string, executable: string, baseEnv: Record<string, string | undefined>, provider: ProviderId) {
    const allowedMethods = new Set(['claudeai', 'console', 'sso']);
    const flag = allowedMethods.has(methodId) ? `--${methodId}` : '--claudeai';
    const dir = await this.begin(provider, methodId);
    if (!dir) return;
    const id = this.activeId;
    const recordsBrowser = process.platform !== 'win32';
    const recorded = join(dir, 'url');
    const env: NodeJS.ProcessEnv = { ...baseEnv, BROWSER: 'true' };
    if (recordsBrowser) {
      const helper = join(dir, 'browser');
      const partial = join(dir, 'url.partial');
      await writeFile(helper, `#!/bin/sh\nprintf '%s\\n' "$1" > ${quoteShell(partial)} && mv ${quoteShell(partial)} ${quoteShell(recorded)}\n`, 'utf8');
      await chmod(helper, 0o700);
      env.BROWSER = helper;
    }
    if (this.activeId !== id) { await rm(dir, { recursive: true, force: true }); return; }
    this.runLogin({
      provider, methodId, name: 'Claude Code', executable, args: ['auth', 'login', flag], env, dir,
      linkIn: validClaudeSignInUrl,
      recorded: recordsBrowser ? async () => validClaudeSignInUrl(await readFile(recorded, 'utf8').catch(() => '')) : undefined,
    });
  }

  /** Antigravity: `agy login --no-browser` prints a Google link and reads the code its page shows. */
  private async startAntigravity(methodId: string, executable: string, env: Record<string, string | undefined>, provider: ProviderId) {
    const dir = await this.begin(provider, methodId);
    if (!dir) return;
    this.runLogin({
      provider, methodId, name: 'Antigravity', executable, args: ['login', '--no-browser'], env, dir,
      linkIn: (line) => { const url = validSignInUrl(line); return url && new URL(url).hostname === 'accounts.google.com' ? url : undefined; },
    });
  }

  /** Say the sign-in is starting and make its folder; null when it was cancelled meanwhile. */
  private async begin(provider: ProviderId, methodId: string): Promise<string | null> {
    const id = ++this.activeId;
    this.emit({ provider, methodId, status: 'starting' });
    const dir = await mkdtemp(join(tmpdir(), 'iron-login-'));
    if (this.activeId === id) return dir;
    await rm(dir, { recursive: true, force: true });
    return null;
  }

  /** Run a CLI's own login command: show its link, pass on a pasted code, and confirm the account once it ends. */
  private runLogin({ provider, methodId, name, executable, args, env, dir, linkIn, recorded }: {
    provider: ProviderId;
    methodId: string;
    name: string;
    executable: string;
    args: string[];
    env: Record<string, string | undefined>;
    /** A temporary folder of this run's own, removed when it ends. */
    dir: string;
    /** The sign-in link in a line the CLI printed. */
    linkIn: (line: string) => string | undefined;
    /** The link the CLI asked a browser to open, once it has. */
    recorded?: () => Promise<string | undefined>;
  }) {
    const flowId = ++this.activeId;
    const live = () => this.activeId === flowId;
    const emit = (state: Omit<AuthFlowState, 'provider' | 'methodId'>) => { if (live()) this.emit({ provider, methodId, ...state }); };
    let child: ChildProcessWithoutNullStreams;
    try {
      child = spawn(executable, args, { cwd: dir, env: env as NodeJS.ProcessEnv, stdio: ['pipe', 'pipe', 'pipe'] });
    } catch (error) {
      void rm(dir, { recursive: true, force: true });
      emit({ status: 'failed', error: `Could not start ${name}: ${error instanceof Error ? error.message : String(error)}` });
      return;
    }
    child.stdin.on('error', () => { /* the CLI may exit while a code is being sent */ });
    child.stderr.resume();

    let settled = false;
    let shown: { url: string; acceptsCode: boolean } | null = null;
    let fallback: ReturnType<typeof setTimeout> | undefined;
    let checking: ReturnType<typeof setTimeout> | undefined;
    let poll: ReturnType<typeof setInterval> | undefined;
    const settle = () => {
      if (settled) return false;
      settled = true;
      clearTimeout(limit);
      clearTimeout(fallback);
      clearTimeout(checking);
      clearInterval(poll);
      void rm(dir, { recursive: true, force: true });
      if (this.active === flow) this.active = null;
      return true;
    };
    const stop = (): Promise<void> => {
      try { child.kill('SIGTERM'); } catch { /* ignore */ }
      if (child.exitCode !== null || child.signalCode !== null) return Promise.resolve();
      return new Promise<void>(resolve => {
        const done = () => { clearTimeout(force); clearTimeout(cap); resolve(); };
        child.once('exit', done);
        const force = setTimeout(() => { try { child.kill('SIGKILL'); } catch { /* ignore */ } }, 2000);
        const cap = setTimeout(done, 2500);
      });
    };
    const flow: ActiveFlow = {
      id: flowId,
      provider,
      async submit(value) {
        const code = value.trim();
        if (!code || code.length > 4096 || /\s/.test(code)) throw new Error('That does not look like the code. Copy it again and paste it here.');
        child.stdin.write(`${code}\n`);
        emit({ status: 'verifying', ...shown });
        // A CLI that asks again after a wrong code would leave this checking for good.
        checking = setTimeout(() => {
          if (settle()) { void stop(); emit({ status: 'failed', error: 'The code was not accepted. Try again with a new one.' }); }
        }, CODE_CHECK_TIMEOUT_MS);
      },
      cancel() { settle(); return stop(); },
    };
    const limit = setTimeout(() => {
      if (settle()) { void stop(); emit({ status: 'failed', error: 'Sign-in took too long and was stopped. Try again.' }); }
    }, LOGIN_WAIT_TIMEOUT_MS);
    this.active = flow;

    const show = (url: string, acceptsCode: boolean) => {
      if (shown || settled) return;
      shown = { url, acceptsCode };
      clearTimeout(fallback);
      clearInterval(poll);
      emit({ status: 'waiting', ...shown });
    };
    if (recorded) poll = setInterval(() => { void recorded().then(url => { if (url) show(url, false); }); }, 100);

    let printed = '';
    child.stdout.on('data', (chunk: Buffer) => {
      printed += chunk.toString('utf8');
      let nl: number;
      while ((nl = printed.indexOf('\n')) >= 0) {
        const url = linkIn(printed.slice(0, nl).trim());
        printed = printed.slice(nl + 1);
        if (!url || shown) continue;
        if (recorded) fallback ??= setTimeout(() => show(url, true), 1500);
        else show(url, true);
      }
    });
    child.once('error', (error) => {
      if (settle()) emit({ status: 'failed', error: `Could not start ${name}: ${error.message}` });
    });
    child.once('exit', (code) => {
      if (!settle()) return;
      void (async () => {
        try {
          emit({ status: 'verifying', ...shown });
          const login = await this.onChanged(provider);
          if (code === 0 && login !== 'signed-out') emit({ status: 'completed' });
          else emit({ status: 'failed', error: shown ? `${name} did not finish signing in. Try again.` : `${name} stopped before it showed a sign-in page. Try again.` });
        } catch (error) {
          emit({ status: 'failed', error: error instanceof Error ? error.message : String(error) });
        }
      })();
    });
  }

  private async startCodex(methodId: string, executable: string, env: Record<string, string | undefined>, provider: ProviderId = 'codex') {
    const flowId = ++this.activeId;
    this.emit({ provider, methodId, status: 'starting', message: 'Starting Codex sign-in…' });
    const client = new CodexAppServerClient(executable, ['app-server', '--listen', 'stdio://'], homedir(), env);
    let cancelled = false;
    let pendingLoginId: string | null = null;
    let apiKeyWait: { resolve(key: string): void; reject(err: Error): void; timer: ReturnType<typeof setTimeout> } | null = null;
    let completionWait: { resolve(notif: { loginId?: string; success?: boolean; error?: string }): void; reject(err: Error): void; timer: ReturnType<typeof setTimeout> } | null = null;

    const rejectWaits = (err: Error) => {
      if (apiKeyWait) {
        const w = apiKeyWait;
        apiKeyWait = null;
        clearTimeout(w.timer);
        w.reject(err);
      }
      if (completionWait) {
        const w = completionWait;
        completionWait = null;
        clearTimeout(w.timer);
        w.reject(err);
      }
    };

    const flow: ActiveFlow = {
      id: flowId,
      provider,
      async submit(value) {
        const key = value.trim();
        if (!key) throw new Error('Enter an OpenAI API key.');
        if (!apiKeyWait) throw new Error('Codex sign-in is not waiting for an API key.');
        const w = apiKeyWait;
        apiKeyWait = null;
        clearTimeout(w.timer);
        w.resolve(key);
      },
      cancel() {
        cancelled = true;
        rejectWaits(new Error('Sign-in cancelled.'));
        if (pendingLoginId) {
          void client.request('account/login/cancel', { loginId: pendingLoginId }, 3_000).catch(() => {});
        }
        return client.close();
      },
    };
    this.active = flow;

    client.onFailure = (error) => {
      rejectWaits(error);
    };
    client.onNotification = (method, params) => {
      if (method === 'account/login/completed' && completionWait) {
        if (!pendingLoginId || params?.loginId === pendingLoginId) {
          const w = completionWait;
          completionWait = null;
          clearTimeout(w.timer);
          w.resolve(params ?? {});
        }
      }
    };

    try {
      await client.request('initialize', {
        clientInfo: { name: 'iron-auth', title: 'Iron', version: '0.1.0' },
        capabilities: { experimentalApi: true },
      }, 15_000);
      client.notify('initialized');

      if (methodId === 'apiKey') {
        const keyPromise = new Promise<string>((resolve, reject) => {
          const timer = setTimeout(() => {
            apiKeyWait = null;
            reject(new Error('Codex sign-in timed out waiting for an API key.'));
          }, LOGIN_WAIT_TIMEOUT_MS);
          apiKeyWait = { resolve, reject, timer };
        });
        keyPromise.catch(() => {});
        this.emit({
          provider,
          methodId,
          status: 'waiting',
          acceptsApiKey: true,
          message: 'Enter your OpenAI API key to authenticate Codex.',
        });
        const apiKey = await keyPromise;
        if (cancelled || this.activeId !== flowId) return;
        this.emit({ provider, methodId, status: 'verifying', message: 'Verifying API key…' });
        await client.request('account/login/start', { type: 'apiKey', apiKey }, 20_000);
      } else {
        const loginType = methodId === 'chatgptDeviceCode' ? 'chatgptDeviceCode' : 'chatgpt';
        const completion = new Promise<{ loginId?: string; success?: boolean; error?: string }>((resolve, reject) => {
          const timer = setTimeout(() => {
            completionWait = null;
            reject(new Error('Codex sign-in timed out. Try again.'));
          }, LOGIN_WAIT_TIMEOUT_MS);
          completionWait = { resolve, reject, timer };
        });
        // Prevent unhandled rejection if account/login/start fails or cancels before await completion.
        completion.catch(() => {});
        const started = await client.request('account/login/start', { type: loginType }, 20_000);
        if (cancelled || this.activeId !== flowId) return;
        pendingLoginId = started?.loginId ?? null;
        const rawUrl = started?.type === 'chatgpt' ? started.authUrl : started?.verificationUrl;
        const url = typeof rawUrl === 'string' ? validSignInUrl(rawUrl) : undefined;
        if (!url) throw new Error('Codex returned an invalid sign-in link.');
        this.emit({
          provider,
          methodId,
          status: 'waiting',
          url,
          userCode: typeof started?.userCode === 'string' ? started.userCode.trim() : undefined,
          message: started?.userCode
            ? 'Open the link and enter the one-time device code shown below.'
            : 'Open the sign-in link in your browser to connect your ChatGPT account.',
        });
        const done = await completion;
        pendingLoginId = null;
        if (cancelled || this.activeId !== flowId) return;
        if (!done.success) {
          const msg = done.error && DEVICE_CODE_DISABLED.test(done.error)
            ? 'ChatGPT refused device-code sign-in. Enable it in ChatGPT security settings or use ChatGPT browser sign-in / API key.'
            : done.error || 'Codex sign-in did not complete.';
          throw new Error(msg);
        }
      }

      this.emit({ provider, methodId, status: 'verifying', message: 'Confirming Codex account…' });
      const read = await client.request('account/read', { refreshToken: false }, 10_000);
      if (!read?.account) throw new Error('Codex did not report a signed-in account.');
      await this.onChanged(provider);
      if (!cancelled && this.activeId === flowId) {
        this.emit({ provider, methodId, status: 'completed', message: 'Signed in to Codex.' });
      }
    } catch (error) {
      if (!cancelled && this.activeId === flowId) {
        const msg = error instanceof Error ? error.message : String(error);
        const friendly = DEVICE_CODE_DISABLED.test(msg)
          ? 'ChatGPT refused device-code sign-in. Enable it in ChatGPT security settings or use ChatGPT browser sign-in / API key.'
          : msg;
        this.emit({ provider, methodId, status: 'failed', error: friendly });
      }
    } finally {
      rejectWaits(new Error('Sign-in ended.'));
      if (this.active === flow) this.active = null;
      client.close();
    }
  }
}
