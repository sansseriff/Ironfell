<script lang="ts">
  // Settings -> Agents (plans/specs/native-agents.md NA-4, NA-7): a row per
  // agent (the three CLIs, extra accounts on them, and ACP Registry agents)
  // that sets itself up in place, with its options, extra accounts and sign
  // out in a menu; and the ACP Registry browser.
  import { DropdownMenu } from 'bits-ui';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import LogOut from '@lucide/svelte/icons/log-out';
  import Settings from '@lucide/svelte/icons/settings';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Check from '@lucide/svelte/icons/check';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import TextInput from '../lib/ui/TextInput.svelte';
  import Button from '../lib/ui/Button.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import Select from '../lib/ui/Select.svelte';
  import AgentSetupRow from './AgentSetupRow.svelte';
  import { agentClient } from './client.svelte';
  import { recheckOnFocus, settingUp } from './setup';
  import type { BuiltinDriver, ProviderId, ProviderStatus } from './protocol';

  const agents = agentClient();
  let checking = $state(false);
  async function recheck() { checking = true; await agents.probeProviders(); checking = false; }
  // One agent is set up at a time (AgentSetupRow), and one shows its options.
  let chosen = $state<ProviderId | null | undefined>(undefined);
  const setting = $derived(chosen !== undefined ? chosen : settingUp(agents));
  $effect(() => recheckOnFocus(agents));
  let optionsFor = $state<ProviderId | null>(null);
  let label = $state('');
  let defaultModel = $state('');
  let binaryPath = $state('');
  let configDir = $state('');
  let saving = $state(false);
  let saveError = $state('');
  const CONFIG_ENV: Record<string, string> = { claude: 'CLAUDE_CONFIG_DIR', codex: 'CODEX_HOME', antigravity: 'GEMINI_HOME' };

  function openOptions(item: ProviderStatus) {
    label = item.config?.label ?? item.label;
    defaultModel = item.config?.defaultModel ?? '';
    binaryPath = item.config?.binaryPath ?? '';
    configDir = item.config?.configDir ?? '';
    saveError = '';
    accountFor = null;
    optionsFor = item.id;
  }
  async function saveOptions(id: ProviderId) {
    saving = true;
    saveError = '';
    try {
      await agents.saveProvider(id, {
        label: label.trim() || undefined,
        defaultModel: defaultModel || undefined,
        // Empty clears a chosen program; leaving it out would keep it.
        binaryPath: binaryPath.trim(),
        configDir: configDir.trim() || undefined,
      });
      optionsFor = null;
    } catch (error) { saveError = error instanceof Error ? error.message : String(error); }
    finally { saving = false; }
  }

  // Add account: another login on the same CLI, kept apart by its own config folder.
  let accountFor = $state<BuiltinDriver | null>(null);
  let accountName = $state('');
  let accountDir = $state('');
  let accountError = $state('');
  const slug = (text: string) => text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40);
  const CONFIG_HINT: Record<BuiltinDriver, string> = { claude: '~/.claude-work', codex: '~/.codex-work', antigravity: '~/.gemini-work' };
  function openAccount(driver: BuiltinDriver) {
    optionsFor = null; accountFor = driver; accountName = ''; accountDir = ''; accountError = '';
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
</script>

<div class="agents-section">
  <div class="head-row">
    <div>
      <h2>Agents</h2>
      <p class="intro">Coding agents on this computer, used through your own accounts.</p>
    </div>
    <IconButton icon={RefreshCw} label="Check agents again" class={checking ? 'spinning' : ''} disabled={checking || agents.connection.status !== 'connected'} onclick={recheck} />
  </div>

  {#if agents.connection.status !== 'connected'}
    <p class="offline">{agents.connection.status === 'connecting' ? 'Connecting to the agent host…' : agents.connection.reason}</p>
  {:else}
    <div class="agents">
      {#each agents.providers as item (item.id)}
        <AgentSetupRow provider={item} open={setting === item.id} onOpen={() => { chosen = item.id; optionsFor = accountFor = null; }} onClose={() => { if (setting === item.id) chosen = null; }}>
          {#snippet actions()}
            {#if item.driver === 'acp-registry' && !item.installed && item.registryAgentId}
              <Button small variant="outline" disabled={!!installing} onclick={() => install(item.registryAgentId!)}>Reinstall</Button>
            {/if}
            {#if setting !== item.id}
              <DropdownMenu.Root>
                <DropdownMenu.Trigger class="ui-icon-button" aria-label="More for {item.label}" title="More"><Ellipsis size={15} strokeWidth={1.75} /></DropdownMenu.Trigger>
                <DropdownMenu.Portal>
                  <DropdownMenu.Content class="ui-menu" sideOffset={4} align="end">
                    {#if item.driver !== 'acp-registry'}
                      <DropdownMenu.Item class="ui-menu-item" onSelect={() => openOptions(item)}><Settings size={14} strokeWidth={1.75} /><span>Options</span></DropdownMenu.Item>
                    {/if}
                    {#if item.builtin && item.driver !== 'acp-registry' && item.driver !== 'antigravity'}<!-- Antigravity keeps one login for the whole computer (the OS keyring). -->
                      <DropdownMenu.Item class="ui-menu-item" onSelect={() => openAccount(item.driver as BuiltinDriver)}><UserPlus size={14} strokeWidth={1.75} /><span>Add another account</span></DropdownMenu.Item>
                    {/if}
                    {#if item.auth?.status === 'signed-in' && item.driver !== 'acp-registry'}
                      <DropdownMenu.Item class="ui-menu-item" onSelect={() => { agents.dismissError(); agents.logoutProvider(item.id); }}><LogOut size={14} strokeWidth={1.75} /><span>Sign out</span></DropdownMenu.Item>
                    {/if}
                    {#if !item.builtin}
                      <DropdownMenu.Item class="ui-menu-item is-danger" onSelect={() => { void agents.deleteProvider(item.id).catch(error => { registryError = error instanceof Error ? error.message : String(error); }); }}><Trash size={14} strokeWidth={1.75} /><span>Remove</span></DropdownMenu.Item>
                    {/if}
                  </DropdownMenu.Content>
                </DropdownMenu.Portal>
              </DropdownMenu.Root>
            {/if}
          {/snippet}

          {#if optionsFor === item.id}
            <form class="options" aria-label={`${item.label} options`} onsubmit={(event) => { event.preventDefault(); void saveOptions(item.id); }}>
              <div class="field"><label for="agent-label">Name</label><TextInput id="agent-label" bind:value={label} placeholder={item.label} /></div>
              <div class="field"><span class="field-label">Model for new chats</span><Select label="Model for new chats" value={defaultModel} items={[{ value: '', label: 'Default model' }, ...(item.models ?? []).map(m => ({ value: m.slug, label: m.name }))]} onChange={(v) => (defaultModel = v)} /></div>
              <div class="field"><label for="agent-bin">Program</label><TextInput id="agent-bin" bind:value={binaryPath} placeholder={item.path ?? 'Found automatically'} spellcheck="false" /></div>
              <div class="field"><label for="agent-dir">Config folder <span>{CONFIG_ENV[item.driver] ?? ''}</span></label><TextInput id="agent-dir" bind:value={configDir} placeholder="The agent's own default" spellcheck="false" /></div>
              {#if saveError}<p class="error" role="alert">{saveError}</p>{/if}
              <div class="form-actions"><Button small type="button" onclick={() => (optionsFor = null)}>Cancel</Button><Button small variant="primary" type="submit" disabled={saving}>{saving ? 'Saving…' : 'Save'}</Button></div>
            </form>
          {:else if accountFor && item.id === accountFor}
            <form class="options" aria-label={`Add a ${item.label} account`} onsubmit={(event) => { event.preventDefault(); void addAccount(); }}>
              <p class="muted wide">A second login on the same agent, kept apart by its own config folder. Sign in from its row once it is added.</p>
              <div class="field"><label for="account-name">Name</label><TextInput id="account-name" bind:value={accountName} placeholder="Work" /></div>
              <div class="field"><label for="account-dir">Config folder</label><TextInput id="account-dir" bind:value={accountDir} placeholder={CONFIG_HINT[accountFor]} spellcheck="false" /></div>
              {#if accountError}<p class="error" role="alert">{accountError}</p>{/if}
              <div class="form-actions"><Button small type="button" onclick={() => (accountFor = null)}>Cancel</Button><Button small variant="primary" type="submit">Add account</Button></div>
            </form>
          {/if}
        </AgentSetupRow>
      {/each}
    </div>

    {#if agents.lastError && !setting}<p class="error" role="alert">{agents.lastError}</p>{/if}
    <section class="registry" aria-label="ACP Registry">
      <div class="head-row">
        <div>
          <h3>More agents</h3>
          <p class="intro">Gemini CLI and others from the ACP Registry, at the exact version it lists.</p>
        </div>
        <Button small variant="outline" disabled={registryLoading} onclick={() => loadRegistry(!!agents.acpRegistry)}>
          {#if registryLoading}<LoaderCircle class="spin" size={13} strokeWidth={1.75} />{/if}{agents.acpRegistry ? 'Refresh' : 'Browse'}
        </Button>
      </div>
      {#if registryError}<p class="error" role="alert">{registryError}</p>{/if}
      {#if agents.acpRegistry}
        <TextInput aria-label="Search the ACP Registry" placeholder="Search agents" bind:value={registryQuery} />
        <ul class="registry-list">
          {#each registryAgents as agent (agent.id)}
            <li class="registry-row" data-agent={agent.id}>
              <div class="registry-text">
                <h4>{agent.name}<span>v{agent.version}</span></h4>
                <p class="muted">{agent.description}</p>
              </div>
              {#if agent.installedInstanceId}<span class="installed"><Check size={14} strokeWidth={2} />Installed</span>
              {:else}
                <Button small variant="outline" disabled={!!installing} onclick={() => install(agent.id)}>
                  {#if installing === agent.id}<LoaderCircle class="spin" size={13} strokeWidth={1.75} />Installing{:else}Install{/if}
                </Button>
              {/if}
            </li>
          {:else}
            <li class="registry-row muted">No agents match.</li>
          {/each}
        </ul>
        {#if agents.acpInstall && agents.acpInstall.status !== 'completed'}
          <pre class="install-log" class:failed={agents.acpInstall.status === 'failed'}>{agents.acpInstall.output}{agents.acpInstall.error ?? ''}</pre>
        {/if}
      {/if}
    </section>
  {/if}
</div>

<style>
  .agents-section { display: flex; flex-direction: column; }
  .head-row { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
  h2 { margin: 0; font-size: 20px; line-height: 28px; font-weight: 600; letter-spacing: -0.3px; }
  .intro { margin: 5px 0 0; font-size: var(--text-lg); line-height: 20px; color: var(--fg-muted); text-wrap: pretty; }
  .offline { margin: 20px 0; font-size: var(--text-lg); color: var(--fg-muted); }
  .agents { margin-top: 16px; border-top: 1px solid var(--border); }
  .agents > :global(.agent) { border-bottom: 1px solid var(--border); }
  .muted { margin: 0; font-size: var(--text-md); line-height: 1.5; color: var(--fg-muted); }
  .agents + .error { margin-top: 10px; }
  .error { margin: 0; font-size: var(--text-md); color: var(--danger); }

  .options { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 14px 12px; margin: 6px 0 12px; padding: 14px; border-radius: var(--radius-lg); background: var(--bg-sunken); }
  .options > :is(.error, .form-actions, .wide) { grid-column: 1 / -1; }
  .options :global(:is(.ui-input, .ui-select-trigger)) { border-color: var(--border-strong); background: var(--bg-input); }
  .field { display: flex; flex-direction: column; gap: 5px; min-width: 0; }
  .field label, .field-label { font-size: var(--text-md); font-weight: 500; }
  .field label span { margin-left: 4px; color: var(--fg-faint); font-family: var(--font-mono); font-size: var(--text-xs); font-weight: 400; }
  .form-actions { display: flex; justify-content: flex-end; gap: 6px; }

  .registry { display: flex; flex-direction: column; gap: 12px; margin-top: 28px; }
  .registry h3 { margin: 0; font-size: 14px; line-height: 20px; font-weight: 600; }
  .registry .intro { margin-top: 2px; }
  .registry .head-row :global(.ui-button) { flex: none; }
  .registry-list { margin: 0; padding: 0; border-top: 1px solid var(--border); }
  .registry-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 10px 0; border-bottom: 1px solid var(--border); }
  .registry-text { min-width: 0; }
  .registry-text h4 { margin: 0; font-size: var(--text-lg); font-weight: 500; }
  .registry-text h4 span { margin-left: 6px; color: var(--fg-faint); font-size: var(--text-md); font-weight: 400; }
  .registry-text .muted { display: -webkit-box; overflow: hidden; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
  .installed { display: inline-flex; align-items: center; gap: 5px; flex: none; color: var(--ok); font-size: var(--text-md); font-weight: 500; }
  .install-log { margin: 0; padding: 8px 11px; max-height: 160px; overflow: auto; background: var(--bg-sunken); border-radius: var(--radius); font-family: var(--font-mono); font-size: var(--text-sm); white-space: pre-wrap; }
  .install-log.failed { color: var(--danger); }
  .agents-section :global(.spin), .agents-section :global(.spinning svg) { animation: spin 1s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
