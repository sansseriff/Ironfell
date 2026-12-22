/**
 * Persists first-run welcome completion and provider instances under
 * `<dataDir>/setup.json` (NA-4, NA-7). The three built-in CLIs always exist;
 * extra instances (a second account on a driver, or an ACP Registry agent)
 * carry their `driver` in their config.
 */
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import type { ProviderConfig, ProviderDriver, ProviderId } from '../../src-ui/agent/protocol';
import { isBuiltinDriver, PROVIDER_ORDER } from './manifest';

export interface ProviderInstance { id: ProviderId; driver: ProviderDriver; config: ProviderConfig }

/** Instance ids: lowercase slugs, so they are safe in file names and MCP labels. */
export const SAFE_INSTANCE_ID = /^[a-z0-9][a-z0-9-]{0,62}$/;
const DRIVERS: ProviderDriver[] = ['claude', 'codex', 'antigravity', 'acp-registry'];

export interface PersistedSetup {
  welcomeDone: boolean;
  providers: Partial<Record<ProviderId, ProviderConfig>>;
}

const DEFAULT_SETUP: PersistedSetup = { welcomeDone: false, providers: {} };

export class SetupStore {
  private readonly file: string;
  private data: PersistedSetup = { welcomeDone: false, providers: {} };
  private writing: Promise<void> = Promise.resolve();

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

  /** Built-ins first, in their usual order, then extra instances in the order they were added. */
  instances(): ProviderInstance[] {
    const extras = Object.entries(this.data.providers)
      .filter(([id, cfg]) => !isBuiltinDriver(id) && cfg?.driver && DRIVERS.includes(cfg.driver))
      .map(([id, cfg]) => ({ id, driver: cfg!.driver!, config: cfg! }));
    return [...PROVIDER_ORDER.map(id => ({ id, driver: id, config: this.providerConfig(id) })), ...extras];
  }

  instance(id: ProviderId): ProviderInstance | undefined {
    return this.instances().find(entry => entry.id === id);
  }

  /** Add an instance (never a built-in id). */
  async createProvider(id: ProviderId, driver: ProviderDriver, config: ProviderConfig): Promise<void> {
    if (!SAFE_INSTANCE_ID.test(id)) throw new Error('Use lowercase letters, digits and dashes for the agent id.');
    if (isBuiltinDriver(id) || this.data.providers[id]) throw new Error(`An agent named ${id} already exists.`);
    if (!DRIVERS.includes(driver)) throw new Error(`Unknown agent driver: ${driver}.`);
    await this.saveProvider(id, { ...config, driver });
  }

  async deleteProvider(id: ProviderId): Promise<void> {
    if (isBuiltinDriver(id)) throw new Error('Built-in agents cannot be removed.');
    if (!this.data.providers[id]) return;
    const providers = { ...this.data.providers };
    delete providers[id];
    this.data = { ...this.data, providers };
    await this.persist();
  }

  async saveProvider(provider: ProviderId, config: ProviderConfig): Promise<void> {
    const clean: ProviderConfig = {};
    // An instance's driver and registry identity are fixed when it is created.
    const prior = this.data.providers[provider];
    const driver = prior?.driver ?? config.driver;
    if (driver && !isBuiltinDriver(provider)) clean.driver = driver;
    if (config.label?.trim()) clean.label = config.label.trim();
    // Undefined keeps the saved path (a registry install's); an empty string clears it.
    const binaryPath = config.binaryPath ?? prior?.binaryPath;
    if (binaryPath?.trim()) clean.binaryPath = binaryPath.trim();
    if (config.configDir?.trim()) clean.configDir = config.configDir.trim();
    if (config.defaultModel?.trim()) clean.defaultModel = config.defaultModel.trim();
    if (config.enabled !== undefined) clean.enabled = config.enabled;
    const args = config.args ?? prior?.args;
    if (args?.length) clean.args = args.map(String);
    const env = config.env ?? prior?.env;
    if (env && Object.keys(env).length) clean.env = Object.fromEntries(Object.entries(env).map(([k, v]) => [k, String(v)]));
    // The registry agent an instance runs is fixed; a reinstall may change its version and distribution.
    const agentId = prior?.registryAgentId ?? config.registryAgentId;
    if (agentId) clean.registryAgentId = agentId;
    const version = config.registryVersion ?? prior?.registryVersion;
    if (version) clean.registryVersion = version;
    const distribution = config.registryDistribution ?? prior?.registryDistribution;
    if (distribution) clean.registryDistribution = distribution;
    this.data = {
      ...this.data,
      providers: { ...this.data.providers, [provider]: clean },
    };
    await this.persist();
  }

  /** One write at a time, each replacing the file whole: a half-written file would lose every agent and show the first-run page again. */
  private persist(): Promise<void> {
    const write = this.writing.catch(() => {}).then(async () => {
      await mkdir(this.dataDir, { recursive: true });
      await writeFile(`${this.file}.tmp`, JSON.stringify(this.data, null, 2), 'utf8');
      await rename(`${this.file}.tmp`, this.file);
    });
    this.writing = write;
    return write;
  }
}
