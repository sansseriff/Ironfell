<script lang="ts">
  // Settings -> Agents (plans/specs/native-agents.md NA-4, NA-7):
  // a status card per agent (the three CLIs, extra accounts on them, and
  // ACP Registry agents) with probe, compatibility, install, sign in/out and
  // the wizard; Add account per CLI; and the ACP Registry browser.
  import { Dialog } from 'bits-ui';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Download from '@lucide/svelte/icons/download';
  import LogIn from '@lucide/svelte/icons/log-in';
  import LogOut from '@lucide/svelte/icons/log-out';
  import Settings from '@lucide/svelte/icons/settings';
  import X from '@lucide/svelte/icons/x';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import Trash from '@lucide/svelte/icons/trash-2';
  import PackagePlus from '@lucide/svelte/icons/package-plus';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import TextInput from '../lib/ui/TextInput.svelte';
  import Button from '../lib/ui/Button.svelte';
  import ProviderSetupWizard from './ProviderSetupWizard.svelte';
  import { agentClient } from './client.svelte';
  import type { BuiltinDriver, ProviderId, ProviderStatus } from './protocol';

  const agents = agentClient();
  let wizardOpen = $state(false);
  let wizardProvider = $state<ProviderId>('claude');
  let wizardStep = $state(0);

  function openWizard(provider: ProviderId, step: number) {
    wizardProvider = provider;
    wizardStep = step;
    wizardOpen = true;
  }

  // Add account: another login on the same CLI, kept apart by its own config folder.
  let accountFor = $state<BuiltinDriver | null>(null);
  let accountName = $state('');
  let accountDir = $state('');
  let accountError = $state('');
  const slug = (text: string) => text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40);
  const CONFIG_HINT: Record<BuiltinDriver, string> = { claude: '~/.claude-work', codex: '~/.codex-work', antigravity: '~/.gemini-work' };
  function openAccount(driver: BuiltinDriver) {
    accountFor = driver; accountName = ''; accountDir = ''; accountError = '';
  }
  async function addAccount() {
    if (!accountFor) return;
    const name = accountName.trim();
    const id = `${accountFor}-${slug(name)}`;
    if (!name || id === `${accountFor}-`) { accountError = 'Give the account a name.'; return; }
    if (!accountDir.trim()) { accountError = 'Choose a config folder so this login stays separate.'; return; }
    try {
      const base = agents.providers.find(p => p.id === accountFor)?.label ?? accountFor;
      await agents.createProvider(id, accountFor, { label: `${base} (${name})`, configDir: accountDir.trim() });
      accountFor = null;
    } catch (error) { accountError = error instanceof Error ? error.message : String(error); }
  }

  // ACP Registry: more agents, installed with a pinned version and checksum.
  let registryQuery = $state('');
  let registryError = $state('');
  let registryLoading = $state(false);
  const registryAgents = $derived((agents.acpRegistry?.agents ?? []).filter(agent => {
    const q = registryQuery.trim().toLowerCase();
    return !q || `${agent.id} ${agent.name} ${agent.description}`.toLowerCase().includes(q);
  }));
  async function loadRegistry(refresh = false) {
    registryLoading = true; registryError = '';
    try { await agents.fetchAcpRegistry(refresh); }
    catch (error) { registryError = error instanceof Error ? error.message : String(error); }
    finally { registryLoading = false; }
  }
  async function install(agentId: string) {
    registryError = '';
    try { await agents.installAcpAgent(agentId); await agents.fetchAcpRegistry(); }
    catch (error) { registryError = error instanceof Error ? error.message : String(error); }
  }
  const installing = $derived(agents.acpInstall?.status === 'running' ? agents.acpInstall.agentId : null);

  function statusLabel(p: ProviderStatus): { text: string; tone: 'ok' | 'warn' | 'danger' | 'muted' } {
    if (!p.installed) return { text: 'Not installed', tone: 'muted' };
    if (p.compatibility?.status === 'broken') return { text: 'Incompatible', tone: 'danger' };
    if (p.runtimeSupported === false) return { text: 'CLI ready (coming soon)', tone: 'muted' };
    if (p.auth?.status === 'signed-in') return { text: 'Ready', tone: 'ok' };
    if (p.auth?.status === 'signed-out') return { text: 'Sign in needed', tone: 'warn' };
    return { text: 'Installed', tone: 'ok' };
  }
</script>

<div class="agents-section">
  <div class="head-row">
    <div>
      <h2>Agents</h2>
      <p class="intro">Local CLI agents connected to Iron with your own logins and tools.</p>
    </div>
    <div class="head-actions">
      <Button small variant="outline" disabled={agents.connection.status !== 'connected'} onclick={() => agents.probeProviders()}>
        <RefreshCw size={13} strokeWidth={1.75} /> Re-check
      </Button>
      <Button small variant="primary" disabled={agents.connection.status !== 'connected'} onclick={() => openWizard('claude', 0)}>
        Set up agent
      </Button>
    </div>
  </div>

  {#if agents.connection.status !== 'connected'}
    <p class="offline">{agents.connection.status === 'connecting' ? 'Connecting to the agent host…' : agents.connection.reason}</p>
  {:else}
    <div class="cards">
      {#each agents.providers as item (item.id)}
        {@const badge = statusLabel(item)}
        <article class="provider-card" data-provider={item.id}>
          <div class="card-top">
            <div class="card-title">
              <h3>{item.label}</h3>
              <span class="ui-badge" class:is-ok={badge.tone === 'ok'} class:is-warning={badge.tone === 'warn'} class:is-danger={badge.tone === 'danger'}>{badge.text}</span>
              {#if item.version}<span class="version">v{item.version}</span>{/if}
            </div>
            <div class="card-actions">
              {#if item.driver === 'acp-registry'}
                {#if !item.installed && item.registryAgentId}
                  <Button small variant="primary" disabled={!!installing} onclick={() => install(item.registryAgentId!)}>
                    <Download size={13} strokeWidth={1.75} /> Reinstall
                  </Button>
                {/if}
              {:else if !item.installed}
                <Button small variant="primary" onclick={() => openWizard(item.id, 2)}>
                  <Download size={13} strokeWidth={1.75} /> Install
                </Button>
              {:else if item.auth?.status !== 'signed-in' && item.runtimeSupported !== false}
                <Button small variant="primary" onclick={() => openWizard(item.id, 3)}>
                  <LogIn size={13} strokeWidth={1.75} /> Sign in
                </Button>
              {:else if item.auth?.status === 'signed-in'}
                <Button small variant="outline" onclick={() => agents.logoutProvider(item.id)}>
                  <LogOut size={13} strokeWidth={1.75} /> Sign out
                </Button>
              {/if}
              {#if item.driver !== 'acp-registry'}
                <Button small variant="outline" onclick={() => openWizard(item.id, 1)}>
                  <Settings size={13} strokeWidth={1.75} /> Configure
                </Button>
              {/if}
              {#if item.builtin && item.driver !== 'acp-registry'}
                <Button small variant="outline" title="Another login on this CLI, with its own config folder" onclick={() => openAccount(item.driver as BuiltinDriver)}>
                  <UserPlus size={13} strokeWidth={1.75} /> Add account
                </Button>
              {:else if !item.builtin}
                <Button small variant="outline" onclick={() => { void agents.deleteProvider(item.id).catch(error => { registryError = error instanceof Error ? error.message : String(error); }); }}>
                  <Trash size={13} strokeWidth={1.75} /> Remove
                </Button>
              {/if}
            </div>
          </div>

          <dl class="meta">
            {#if item.path}<div><dt>Binary</dt><dd class="mono">{item.path}</dd></div>{/if}
            {#if item.auth?.detail}<div><dt>Account</dt><dd>{item.auth.detail}</dd></div>{/if}
            {#if item.config?.defaultModel}<div><dt>Model</dt><dd class="mono">{item.config.defaultModel}</dd></div>{/if}
          </dl>
          {#if item.compatibility?.message}
            <p class="warn" class:danger={item.compatibility.status === 'broken'}>{item.compatibility.message}</p>
          {/if}
          {#if item.error && !item.compatibility?.message}
            <p class="muted">{item.error}</p>
          {/if}
          {#if accountFor && item.id === accountFor}
            <form class="account-form" aria-label={`Add a ${item.label} account`} onsubmit={(event) => { event.preventDefault(); void addAccount(); }}>
              <div class="field"><label for="account-name">Name</label><TextInput id="account-name" bind:value={accountName} placeholder="Work" /></div>
              <div class="field"><label for="account-dir">Config folder</label><TextInput id="account-dir" class="mono" bind:value={accountDir} placeholder={CONFIG_HINT[accountFor]} /></div>
              {#if accountError}<p class="warn danger" role="alert">{accountError}</p>{/if}
              <div class="form-actions">
                <Button small variant="primary" type="submit">Add account</Button>
                <Button small variant="outline" type="button" onclick={() => (accountFor = null)}>Cancel</Button>
              </div>
              <p class="muted">Sign in to the new account from its card. Its chats use this folder's login and settings.</p>
            </form>
          {/if}
        </article>
      {/each}
    </div>

    <section class="registry" aria-label="ACP Registry">
      <div class="head-row">
        <div>
          <h3>More agents</h3>
          <p class="intro">Agents from the ACP Registry, such as Gemini CLI. Iron installs the exact version listed and checks its checksum.</p>
        </div>
        <div class="head-actions">
          <Button small variant="outline" disabled={registryLoading} onclick={() => loadRegistry(!!agents.acpRegistry)}>
            {#if registryLoading}<LoaderCircle class="spin" size={13} strokeWidth={1.75} />{:else}<RefreshCw size={13} strokeWidth={1.75} />{/if}
            {agents.acpRegistry ? 'Refresh' : 'Browse'}
          </Button>
        </div>
      </div>
      {#if registryError}<p class="warn danger" role="alert">{registryError}</p>{/if}
      {#if agents.acpRegistry}
        <TextInput aria-label="Search the ACP Registry" placeholder="Search agents" bind:value={registryQuery} />
        <ul class="registry-list">
          {#each registryAgents as agent (agent.id)}
            <li class="registry-row" data-agent={agent.id}>
              <div class="registry-text">
                <div class="card-title"><h4>{agent.name}</h4><span class="version">v{agent.version}</span>
                  <span class="kinds">{agent.distributions.map(d => d.kind).join(' · ')}</span></div>
                <p class="muted">{agent.description}</p>
              </div>
              {#if agent.installedInstanceId}
                <span class="ui-badge is-ok">Installed</span>
              {:else}
                <Button small variant="outline" disabled={!!installing} onclick={() => install(agent.id)}>
                  {#if installing === agent.id}<LoaderCircle class="spin" size={13} strokeWidth={1.75} /> Installing{:else}<PackagePlus size={13} strokeWidth={1.75} /> Install{/if}
                </Button>
              {/if}
            </li>
          {:else}
            <li class="muted">No agents match.</li>
          {/each}
        </ul>
        {#if agents.acpInstall && agents.acpInstall.status !== 'completed'}
          <pre class="install-log" class:failed={agents.acpInstall.status === 'failed'}>{agents.acpInstall.output}{agents.acpInstall.error ?? ''}</pre>
        {/if}
      {/if}
    </section>
  {/if}
</div>

<Dialog.Root bind:open={wizardOpen}>
  <Dialog.Portal>
    <Dialog.Overlay class="ui-dialog-overlay wizard-overlay" />
    <Dialog.Content class="ui-dialog wizard-dialog" aria-describedby={undefined}>
      <header class="wizard-head">
        <Dialog.Title class="wizard-title">Set up agent</Dialog.Title>
        <Dialog.Close class="ui-icon-button" aria-label="Close setup wizard"><X size={16} strokeWidth={1.75} /></Dialog.Close>
      </header>
      <ProviderSetupWizard initialProvider={wizardProvider} initialStep={wizardStep} onDone={() => (wizardOpen = false)} doneLabel="Done" />
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  .agents-section { display: flex; flex-direction: column; gap: 14px; }
  .head-row { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
  h2 { margin: 0; font-size: var(--text-xl); font-weight: 600; }
  .intro { margin: 2px 0 0; font-size: var(--text-md); color: var(--fg-muted); }
  .head-actions { display: flex; gap: 6px; flex: none; }
  .offline { margin: 12px 0; font-size: var(--text-md); color: var(--fg-muted); }

  .cards { display: flex; flex-direction: column; gap: 10px; }
  .provider-card { display: flex; flex-direction: column; gap: 8px; padding: 12px 14px; border: 1px solid var(--border); border-radius: var(--radius-lg); background: var(--bg-sunken); }
  .card-top { display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap; }
  .card-title { display: flex; align-items: center; gap: 8px; }
  .card-title h3 { margin: 0; font-size: var(--text-md); font-weight: 600; }
  .version { font-size: var(--text-xs); color: var(--fg-muted); font-family: var(--font-mono, ui-monospace, monospace); }
  .card-actions { display: flex; gap: 6px; flex-wrap: wrap; }

  .meta { display: flex; flex-direction: column; gap: 3px; margin: 0; font-size: var(--text-sm); }
  .meta > div { display: flex; gap: 8px; min-width: 0; }
  .meta dt { width: 64px; flex: none; color: var(--fg-faint); }
  .meta dd { margin: 0; color: var(--fg-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mono { font-family: var(--font-mono, ui-monospace, monospace); font-size: var(--text-xs); }
  .warn { margin: 0; font-size: var(--text-sm); color: var(--fg-muted); }
  .warn.danger { color: var(--danger); }
  .muted { margin: 0; font-size: var(--text-sm); color: var(--fg-muted); }

  .account-form { display: flex; flex-direction: column; gap: 8px; padding-top: 8px; border-top: 1px solid var(--border); }
  .field { display: flex; flex-direction: column; gap: 4px; }
  .field label { font-size: var(--text-sm); color: var(--fg-muted); }
  .form-actions { display: flex; gap: 6px; }
  .registry { display: flex; flex-direction: column; gap: 10px; padding-top: 6px; }
  .registry h3 { margin: 0; font-size: var(--text-lg); font-weight: 600; }
  .registry-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; max-height: 360px; overflow-y: auto; }
  .registry-row { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 8px 12px; border: 1px solid var(--border); border-radius: var(--radius-lg); }
  .registry-text { min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .registry-text h4 { margin: 0; font-size: var(--text-md); font-weight: 600; }
  .registry-text .muted { overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
  .kinds { font-size: var(--text-xs); color: var(--fg-faint); }
  .install-log { margin: 0; padding: 8px 10px; max-height: 160px; overflow: auto; background: var(--bg-sunken); border-radius: var(--radius); font-size: var(--text-xs); white-space: pre-wrap; }
  .install-log.failed { color: var(--danger); }
  .registry :global(.spin), .head-actions :global(.spin) { animation: spin 1s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .registry :global(.spin), .head-actions :global(.spin) { animation: none; } }

  :global(.wizard-overlay) { z-index: 1050; }
  :global(.wizard-dialog) { z-index: 1051; display: flex; flex-direction: column; gap: 16px; width: min(600px, calc(100vw - 40px)); max-width: none; max-height: calc(100dvh - 48px); overflow-y: auto; padding: 20px 22px; border-radius: 12px; background: var(--bg); }
  .wizard-head { display: flex; align-items: center; justify-content: space-between; }
  :global(.wizard-title) { margin: 0; font-size: var(--text-xl); font-weight: 600; }
</style>
