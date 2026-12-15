/**
 * Runs a provider's official vendor install script and streams its output to
 * the setup UI (plans/specs/native-agents.md §2–§3, NA-4).
 */
import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { homedir } from 'node:os';
import type { InstallJobState, ProviderId } from '../../src-ui/agent/protocol';
import { vendorInstallCommand } from './manifest';

const MAX_OUTPUT_CHARS = 16_000;

export class InstallManager {
  private child: ChildProcessWithoutNullStreams | null = null;
  private state: InstallJobState | null = null;
  private cancelled = false;

  constructor(
    private readonly onUpdate: (state: InstallJobState | null) => void,
    private readonly onCompleted: (provider: ProviderId) => Promise<void>,
    private readonly commandOverride?: Partial<Record<ProviderId, string>>,
  ) {}

  get current(): InstallJobState | null {
    return this.state;
  }

  private emit(next: InstallJobState | null) {
    this.state = next;
    this.onUpdate(next);
  }

  cancel(provider?: ProviderId) {
    if (!this.child || !this.state) return;
    if (provider && this.state.provider !== provider) return;
    this.cancelled = true;
    const proc = this.child;
    this.child = null;
    try { proc.kill('SIGTERM'); } catch { /* ignore */ }
    setTimeout(() => { try { proc.kill('SIGKILL'); } catch { /* ignore */ } }, 2000);
    this.emit({ ...this.state, status: 'cancelled', error: 'Installation cancelled.' });
  }

  start(provider: ProviderId, env: Record<string, string | undefined>): void {
    if (this.child) throw new Error('Another installation is already running.');
    const command = this.commandOverride?.[provider] ?? vendorInstallCommand(provider);
    this.cancelled = false;
    const job: InstallJobState = { provider, command, status: 'running', output: `$ ${command}\n` };
    this.emit(job);

    const shell = process.platform === 'win32' ? 'powershell.exe' : '/bin/sh';
    const args = process.platform === 'win32' ? ['-NoProfile', '-Command', command] : ['-c', command];
    const child = spawn(shell, args, { cwd: homedir(), env: env as NodeJS.ProcessEnv, stdio: ['ignore', 'pipe', 'pipe'] });
    this.child = child as unknown as ChildProcessWithoutNullStreams;

    const append = (chunk: Buffer) => {
      if (!this.state || this.state.provider !== provider) return;
      const combined = this.state.output + chunk.toString('utf8');
      const output = combined.length > MAX_OUTPUT_CHARS ? combined.slice(-MAX_OUTPUT_CHARS) : combined;
      this.emit({ ...this.state, output });
    };

    child.stdout.on('data', append);
    child.stderr.on('data', append);
    child.on('error', (error) => {
      this.child = null;
      if (this.cancelled) return;
      this.emit({ ...job, output: this.state?.output ?? job.output, status: 'failed', error: error.message });
    });
    child.once('exit', (code) => {
      this.child = null;
      if (this.cancelled) return;
      const output = this.state?.output ?? job.output;
      if (code === 0) {
        void (async () => {
          await this.onCompleted(provider);
          this.emit({ provider, command, status: 'completed', output });
        })();
      } else {
        this.emit({ provider, command, status: 'failed', output, error: `Installer exited with code ${code ?? 'unknown'}.` });
      }
    });
  }
}
