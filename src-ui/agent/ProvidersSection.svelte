<script lang="ts">
  // Settings -> Agents (plans/specs/native-agents.md NA-4):
  // Status cards per CLI provider (Claude Code, Codex, Antigravity) with
  // probe, compatibility badge, install, sign in/out, and wizard dialog.
  import { Dialog } from 'bits-ui';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Download from '@lucide/svelte/icons/download';
  import LogIn from '@lucide/svelte/icons/log-in';
  import LogOut from '@lucide/svelte/icons/log-out';
  import Settings from '@lucide/svelte/icons/settings';
  import X from '@lucide/svelte/icons/x';
  import Button from '../lib/ui/Button.svelte';
  import ProviderSetupWizard from './ProviderSetupWizard.svelte';
  import { agentClient } from './client.svelte';
  import type { ProviderId, ProviderStatus } from './protocol';

  const agents = agentClient();
  let wizardOpen = $state(false);
  let wizardProvider = $state<ProviderId>('claude');
  let wizardStep = $state(0);

  function openWizard(provider: ProviderId, step: number) {
    wizardProvider = provider;
    wizardStep = step;
    wizardOpen = true;
  }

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
              {#if !item.installed}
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
              <Button small variant="outline" onclick={() => openWizard(item.id, 1)}>
                <Settings size={13} strokeWidth={1.75} /> Configure
              </Button>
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
        </article>
      {/each}
    </div>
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

  :global(.wizard-overlay) { z-index: 1050; }
  :global(.wizard-dialog) { z-index: 1051; display: flex; flex-direction: column; gap: 16px; width: min(600px, calc(100vw - 40px)); max-width: none; max-height: calc(100dvh - 48px); overflow-y: auto; padding: 20px 22px; border-radius: 12px; background: var(--bg); }
  .wizard-head { display: flex; align-items: center; justify-content: space-between; }
  :global(.wizard-title) { margin: 0; font-size: var(--text-xl); font-weight: 600; }
</style>
