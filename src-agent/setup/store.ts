/**
 * Persists first-run welcome completion and per-provider setup configuration
 * under `<dataDir>/setup.json` (NA-4).
 */
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import type { ProviderConfig, ProviderId } from '../../src-ui/agent/protocol';

export interface PersistedSetup {
  welcomeDone: boolean;
  providers: Partial<Record<ProviderId, ProviderConfig>>;
}

const DEFAULT_SETUP: PersistedSetup = { welcomeDone: false, providers: {} };

export class SetupStore {
  private readonly file: string;
  private data: PersistedSetup = { welcomeDone: false, providers: {} };

  constructor(private readonly dataDir: string) {
    this.file = join(dataDir, 'setup.json');
  }

  async load(): Promise<PersistedSetup> {
    try {
      const parsed = JSON.parse(await readFile(this.file, 'utf8')) as Partial<PersistedSetup>;
      this.data = {
        welcomeDone: parsed.welcomeDone === true,
        providers: parsed.providers && typeof parsed.providers === 'object' ? { ...parsed.providers } : {},
      };
    } catch {
      this.data = { ...DEFAULT_SETUP, providers: {} };
    }
    return this.data;
  }

  get current(): PersistedSetup {
    return this.data;
  }

  providerConfig(provider: ProviderId): ProviderConfig {
    return this.data.providers[provider] ?? {};
  }

  async setWelcomeDone(done: boolean): Promise<void> {
    this.data = { ...this.data, welcomeDone: done };
    await this.persist();
  }

  async saveProvider(provider: ProviderId, config: ProviderConfig): Promise<void> {
    const clean: ProviderConfig = {};
    if (config.label?.trim()) clean.label = config.label.trim();
    if (config.binaryPath?.trim()) clean.binaryPath = config.binaryPath.trim();
    if (config.configDir?.trim()) clean.configDir = config.configDir.trim();
    if (config.defaultModel?.trim()) clean.defaultModel = config.defaultModel.trim();
    if (config.enabled !== undefined) clean.enabled = config.enabled;
    this.data = {
      ...this.data,
      providers: { ...this.data.providers, [provider]: clean },
    };
    await this.persist();
  }

  private async persist(): Promise<void> {
    await mkdir(this.dataDir, { recursive: true });
    await writeFile(this.file, JSON.stringify(this.data, null, 2), 'utf8');
  }
}
