/**
 * Interactive provider sign-in and sign-out flows (plans/specs/native-agents.md
 * §2, NA-4). Ported from T3 Code's `ClaudeAuth.ts` and `CodexCliAuth.ts` (MIT
 * License, Copyright (c) 2026 T3 Tools Inc.; see third-party-licenses/t3code.txt).
 *
 * Iron never reads, stores, or transmits credentials itself: each CLI owns its
 * own login store (`claude auth login`, Codex `account/login/start`).
 */
import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { chmod, mkdtemp, readFile, rm, watch, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import type { AuthFlowState, BuiltinDriver, ProviderId } from '../../src-ui/agent/protocol';
import { CodexAppServerClient } from '../codex';

const CLAUDE_HOSTS = /(?:^|\.)(?:claude\.ai|claude\.com|anthropic\.com)$/i;
const DEVICE_CODE_DISABLED = /device code login is not enabled|device code request failed with status 40[34]/i;
const LOGIN_WAIT_TIMEOUT_MS = 10 * 60 * 1000;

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
    private readonly onChanged: (provider: ProviderId) => Promise<void>,
  ) {}

  get current(): AuthFlowState | null {
    return this.state;
  }

  private emit(next: AuthFlowState | null) {
    this.state = next;
    this.onUpdate(next);
  }

  cancel(provider?: ProviderId): Promise<void> {
    if (!this.active) {
      return provider ? Promise.resolve() : Promise.allSettled([...this.terminating]).then(() => {});
    }
    if (provider && this.active.provider !== provider) return Promise.resolve();
    const flow = this.active;
    this.active = null;
    this.activeId++;
    const done = Promise.resolve(flow.cancel()).catch(() => {});
    this.terminating.add(done);
    void done.finally(() => this.terminating.delete(done));
    if (this.state?.provider === flow.provider) {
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
    this.cancel();
    if (driver === 'claude') {
      await this.startClaude(methodId, executable, env, provider);
      return;
    }
    if (driver === 'codex') {
      await this.startCodex(methodId, executable, env, provider);
      return;
    }
    // Antigravity (`agy`): guide CLI sign-in until ACP runtime lands.
    this.emit({
      provider,
      methodId,
      status: 'waiting',
      message: 'Run `agy auth login` in a terminal to sign in to Antigravity, then click Re-check.',
    });
  }

  async logout(provider: ProviderId, executable: string, env: Record<string, string | undefined>, driver: BuiltinDriver = provider as BuiltinDriver): Promise<void> {
    this.cancel(provider);
    if (driver === 'claude') {
      const child = Bun.spawn([executable, 'auth', 'logout'], { stdout: 'ignore', stderr: 'ignore', env: env as Record<string, string> });
      await child.exited;
      await this.onChanged(provider);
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

  private async startClaude(methodId: string, executable: string, baseEnv: Record<string, string | undefined>, provider: ProviderId = 'claude') {
    const allowedMethods = new Set(['claudeai', 'console', 'sso']);
    const flag = allowedMethods.has(methodId) ? `--${methodId}` : '--claudeai';
    const flowId = ++this.activeId;
    this.emit({ provider, methodId, status: 'starting', message: 'Starting Claude Code sign-in…' });

    const dir = await mkdtemp(join(tmpdir(), 'iron-claude-login-'));
    const capturedPath = join(dir, 'url');
    const partialPath = join(dir, 'url.partial');
    const env: NodeJS.ProcessEnv = { ...baseEnv };
    const captureBrowser = process.platform !== 'win32';
    let watcher: AbortController | null = null;

    if (captureBrowser) {
      const helper = join(dir, 'browser');
      await writeFile(
        helper,
        `#!/bin/sh\nprintf '%s\\n' "$1" > ${quoteShell(partialPath)} && mv ${quoteShell(partialPath)} ${quoteShell(capturedPath)}\n`,
        'utf8',
      );
      await chmod(helper, 0o700);
      env.BROWSER = helper;
    } else {
      env.BROWSER = 'true';
    }

    if (this.activeId !== flowId) {
      await rm(dir, { recursive: true, force: true });
      return;
    }

    let child: ChildProcessWithoutNullStreams;
    try {
      child = spawn(executable, ['auth', 'login', flag], { cwd: dir, env, stdio: ['pipe', 'pipe', 'pipe'] });
      child.stdin.on('error', () => { /* ignore EPIPE if child exits during code submit */ });
    } catch (error) {
      await rm(dir, { recursive: true, force: true });
      this.emit({ provider, methodId, status: 'failed', error: `Could not start Claude Code: ${error instanceof Error ? error.message : String(error)}` });
      return;
    }

    let cancelled = false;
    let settled = false;
    let urlFound = false;
    let forceKillTimer: ReturnType<typeof setTimeout> | null = null;
    const terminateChild = (): Promise<void> => {
      try { child.kill('SIGTERM'); } catch { /* ignore */ }
      if (child.exitCode !== null || child.signalCode !== null) return Promise.resolve();
      return new Promise<void>(resolve => {
        const done = () => {
          if (forceKillTimer) { clearTimeout(forceKillTimer); forceKillTimer = null; }
          clearTimeout(cap);
          resolve();
        };
        child.once('exit', done);
        forceKillTimer = setTimeout(() => {
          forceKillTimer = null;
          try { child.kill('SIGKILL'); } catch { /* ignore */ }
        }, 2000);
        const cap = setTimeout(done, 2500);
      });
    };
    const cleanup = () => {
      clearTimeout(waitTimer);
      watcher?.abort();
      void rm(dir, { recursive: true, force: true });
    };
    const waitTimer = setTimeout(() => {
      if (settled || cancelled || this.activeId !== flowId) return;
      settled = true;
      cleanup();
      terminateChild();
      if (this.active === flow) this.active = null;
      this.emit({ provider, methodId, status: 'failed', error: 'Claude Code sign-in timed out. Try again.' });
    }, LOGIN_WAIT_TIMEOUT_MS);

    const flow: ActiveFlow = {
      id: flowId,
      provider,
      async submit(value) {
        const code = value.trim();
        if (!code || code.length > 4096 || /\s/.test(code)) throw new Error('Paste the one-time code from claude.ai.');
        child.stdin.write(`${code}\n`);
      },
      cancel() {
        cancelled = true;
        settled = true;
        cleanup();
        return terminateChild();
      },
    };
    this.active = flow;

    const showUrl = (url: string, acceptsCode: boolean) => {
      if (urlFound || cancelled || settled || this.activeId !== flowId) return;
      urlFound = true;
      this.emit({
        provider,
        methodId,
        status: 'waiting',
        url,
        acceptsCode,
        message: acceptsCode
          ? 'Open the sign-in page in your browser, then paste the one-time code below.'
          : 'Open the sign-in link in your browser to finish signing in to Claude Code.',
      });
    };

    if (captureBrowser) {
      watcher = new AbortController();
      void (async () => {
        try {
          for await (const _ev of watch(dir, { signal: watcher!.signal })) {
            const raw = await readFile(capturedPath, 'utf8').catch(() => '');
            const url = validClaudeSignInUrl(raw);
            if (url) { showUrl(url, false); break; }
          }
        } catch { /* watcher aborted */ }
      })();
    }

    let stdoutBuf = '';
    child.stdout.on('data', (chunk: Buffer) => {
      stdoutBuf += chunk.toString('utf8');
      let nl: number;
      while ((nl = stdoutBuf.indexOf('\n')) >= 0) {
        const line = stdoutBuf.slice(0, nl).trim();
        stdoutBuf = stdoutBuf.slice(nl + 1);
        const url = validClaudeSignInUrl(line);
        if (url) showUrl(url, true);
      }
    });
    child.stderr.resume();

    child.once('error', (error) => {
      if (settled) return;
      settled = true;
      cleanup();
      if (this.active === flow) this.active = null;
      if (cancelled || this.activeId !== flowId) return;
      this.emit({ provider, methodId, status: 'failed', error: `Could not start Claude Code: ${error.message}` });
    });

    child.once('exit', (code) => {
      if (settled) return;
      settled = true;
      cleanup();
      if (this.active === flow) this.active = null;
      if (cancelled || this.activeId !== flowId) return;
      void (async () => {
        try {
          this.emit({ provider, methodId, status: 'verifying', message: 'Verifying Claude Code sign-in…' });
          await this.onChanged(provider);
          if (cancelled || this.activeId !== flowId) return;
          if (code === 0) {
            this.emit({ provider, methodId, status: 'completed', message: 'Signed in to Claude Code.' });
          } else {
            this.emit({ provider, methodId, status: 'failed', error: 'Claude Code sign-in did not complete. Try again.' });
          }
        } catch (error) {
          if (cancelled || this.activeId !== flowId) return;
          this.emit({ provider, methodId, status: 'failed', error: error instanceof Error ? error.message : String(error) });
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
