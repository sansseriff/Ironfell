/**
 * Runs a provider's official vendor install script and streams its output to
 * the setup UI (plans/specs/native-agents.md §2–§3, NA-4).
 */
import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { homedir } from 'node:os';
import type { BuiltinDriver, InstallJobState, ProviderId } from '../../src-ui/agent/protocol';
import { vendorInstallCommand } from './manifest';

const MAX_OUTPUT_CHARS = 16_000;

function killProcessGroup(child: ChildProcessWithoutNullStreams, signal: NodeJS.Signals) {
  if (process.platform !== 'win32' && child.pid) {
    try { process.kill(-child.pid, signal); return; } catch { /* fall back to direct child */ }
  }
  try { child.kill(signal); } catch { /* ignore */ }
}

export class InstallManager {
  private child: ChildProcessWithoutNullStreams | null = null;
  private state: InstallJobState | null = null;
  private activeRunId = 0;
  private running = false;
  private terminating = new Set<Promise<void>>();

  constructor(
    private readonly onUpdate: (state: InstallJobState | null) => void,
    /** Re-probes the installed CLI and returns why it still cannot be used, or null when it can. */
    private readonly onCompleted: (provider: ProviderId) => Promise<string | null>,
    private readonly commandOverride?: Partial<Record<ProviderId, string>>,
  ) {}

  get current(): InstallJobState | null {
    return this.state;
  }

  private emit(next: InstallJobState | null) {
    this.state = next;
    this.onUpdate(next);
  }

  cancel(provider?: ProviderId): Promise<void> {
    if (!this.running || !this.state) {
      // Closing a failed install forgets it, so it is not shown again as under way.
      if (provider && this.state?.provider === provider && this.state.status === 'failed') this.emit(null);
      return provider ? Promise.resolve() : Promise.allSettled([...this.terminating]).then(() => {});
    }
    if (provider && this.state.provider !== provider) return Promise.resolve();
    // Bump activeRunId so any callbacks or pending onCompleted from the cancelled job are ignored.
    this.activeRunId++;
    this.running = false;
    const proc = this.child;
    this.child = null;
    this.emit({ ...this.state, status: 'cancelled', error: 'Installation cancelled.' });
    if (!proc || proc.exitCode !== null || proc.signalCode !== null) {
      return provider ? Promise.resolve() : Promise.allSettled([...this.terminating]).then(() => {});
    }
    const done = new Promise<void>(resolve => {
      const finish = () => { clearTimeout(force); clearTimeout(cap); resolve(); };
      proc.once('exit', finish);
      killProcessGroup(proc, 'SIGTERM');
      const force = setTimeout(() => { killProcessGroup(proc, 'SIGKILL'); }, 2000);
      const cap = setTimeout(finish, 2500);
    });
    this.terminating.add(done);
    void done.finally(() => this.terminating.delete(done));
    return provider ? done : Promise.allSettled([...this.terminating]).then(() => {});
  }

  start(provider: BuiltinDriver, env: Record<string, string | undefined>): void {
    if (this.running) throw new Error('Another installation is already running.');
    const command = this.commandOverride?.[provider] ?? vendorInstallCommand(provider);
    const runId = ++this.activeRunId;
    this.running = true;
    const job: InstallJobState = { provider, command, status: 'running', output: `$ ${command}\n` };
    this.emit(job);

    // A stopped installer still ending would write the same files.
    if (!this.terminating.size) { this.run(provider, command, runId, job, env); return; }
    void Promise.allSettled([...this.terminating]).then(() => { if (this.activeRunId === runId) this.run(provider, command, runId, job, env); });
  }

  private run(provider: BuiltinDriver, command: string, runId: number, job: InstallJobState, env: Record<string, string | undefined>): void {
    const shell = process.platform === 'win32' ? 'powershell.exe' : '/bin/bash';
    const args = process.platform === 'win32' ? ['-NoProfile', '-Command', command] : ['-o', 'pipefail', '-c', command]; // `curl … | bash` fails when curl does
    const child = spawn(shell, args, {
      cwd: homedir(),
      env: env as NodeJS.ProcessEnv,
      stdio: ['ignore', 'pipe', 'pipe'],
      detached: process.platform !== 'win32',
    }) as unknown as ChildProcessWithoutNullStreams;
    this.child = child;

    const append = (chunk: Buffer) => {
      if (this.activeRunId !== runId || !this.state || this.state.provider !== provider) return;
      const combined = this.state.output + chunk.toString('utf8');
      const output = combined.length > MAX_OUTPUT_CHARS ? combined.slice(-MAX_OUTPUT_CHARS) : combined;
      this.emit({ ...this.state, output });
    };

    child.stdout.on('data', append);
    child.stderr.on('data', append);
    child.once('error', (error) => {
      if (this.activeRunId !== runId) return;
      this.child = null;
      this.running = false;
      this.emit({ ...job, output: this.state?.output ?? job.output, status: 'failed', error: error.message });
    });
    child.once('exit', (code) => {
      if (this.activeRunId !== runId) return;
      this.child = null;
      const output = this.state?.output ?? job.output;
      if (code === 0) {
        void (async () => {
          try {
            const problem = await this.onCompleted(provider);
            if (this.activeRunId !== runId) return;
            this.running = false;
            if (!problem) {
              this.emit({ provider, command, status: 'completed', output });
            } else {
              this.emit({
                provider,
                command,
                status: 'failed',
                output,
                error: problem,
              });
            }
          } catch (error) {
            if (this.activeRunId !== runId) return;
            this.running = false;
            this.emit({
              provider,
              command,
              status: 'failed',
              output,
              error: error instanceof Error ? error.message : String(error),
            });
          }
        })();
      } else {
        this.running = false;
        const error = /^curl: \(\d+\)/m.test(output)
          ? 'Could not download the installer. Check your internet connection and try again.'
          : `The installer stopped with code ${code ?? 'unknown'}. Show details to see why.`;
        this.emit({ provider, command, status: 'failed', output, error });
      }
    });
  }
}
