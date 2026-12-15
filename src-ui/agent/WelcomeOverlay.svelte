<script lang="ts">
  // First-launch welcome workflow (plans/specs/native-agents.md NA-4):
  // Side-by-side choice between "Start creating (set up AI later)" and
  // "Integrate your agents", which walks through Claude Code, Codex, or Antigravity.
  import { Dialog } from 'bits-ui';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Bot from '@lucide/svelte/icons/bot';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import ProviderSetupWizard from './ProviderSetupWizard.svelte';
  import { agentClient } from './client.svelte';
  import { isNativeHost } from '../runtime/native_host';

  const params = new URLSearchParams(location.search);
  const forced = params.has('welcome');
  const suppressed = !forced && (
    params.has('demo') ||
    Number(params.get('stress')) > 0 ||
    Number(params.get('meters')) > 0 ||
    params.get('latencyFilm') === '1'
  );
  const enabled = forced || isNativeHost() || params.has('agents');
  const agents = enabled ? agentClient() : null;

  let dismissedLocal = $state(false);
  let mode = $state<'choose' | 'setup'>('choose');

  const open = $derived(
    !dismissedLocal &&
    !suppressed &&
    (forced || (!!agents && agents.helloReceived && !agents.setup.welcomeDone)),
  );

  function finish() {
    dismissedLocal = true;
    agents?.dismissWelcome(true);
  }
</script>

{#if open}
  <Dialog.Root open={true} onOpenChange={(next) => { if (!next) finish(); }}>
    <Dialog.Portal>
      <Dialog.Overlay class="ui-dialog-overlay welcome-overlay" />
      <Dialog.Content class="ui-dialog welcome-dialog" aria-describedby={undefined}>
        {#if mode === 'choose'}
          <div class="welcome-head">
            <Dialog.Title class="welcome-title">Welcome to Iron</Dialog.Title>
            <p class="welcome-sub">Start drawing and simulating right away, or connect the CLI agents already on your computer.</p>
          </div>
          <div class="choices">
            <button type="button" class="choice-card" onclick={finish}>
              <span class="choice-icon"><Sparkles size={22} strokeWidth={1.75} /></span>
              <h3>Start creating</h3>
              <p>Jump straight into the editor and set up AI agents later from the Model panel or Settings.</p>
              <span class="choice-cta">Set up AI later <ArrowRight size={14} strokeWidth={1.75} /></span>
            </button>
            <button type="button" class="choice-card primary" onclick={() => { mode = 'setup'; agents?.probeProviders(); }}>
              <span class="choice-icon accent"><Bot size={22} strokeWidth={1.75} /></span>
              <h3>Integrate your agents</h3>
              <p>Connect Claude Code, Codex, or Antigravity using your own logins and full local computer access.</p>
              <span class="choice-cta">Set up agents <ArrowRight size={14} strokeWidth={1.75} /></span>
            </button>
          </div>
        {:else}
          <div class="welcome-head compact">
            <Dialog.Title class="welcome-title">Integrate your agents</Dialog.Title>
            <p class="welcome-sub">Configure one or more CLI agents, then open Iron.</p>
          </div>
          <ProviderSetupWizard onBack={() => (mode = 'choose')} onDone={finish} doneLabel="Open Iron" />
        {/if}
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>
{/if}

<style>
  :global(.welcome-overlay) { z-index: 1020; }
  :global(.welcome-dialog) {
    z-index: 1021;
    display: flex;
    flex-direction: column;
    gap: 20px;
    width: min(680px, calc(100vw - 40px));
    max-width: none;
    max-height: calc(100dvh - 48px);
    overflow-y: auto;
    padding: 28px;
    border-radius: 14px;
    background: var(--bg);
    color: var(--fg);
  }
  .welcome-head { display: flex; flex-direction: column; gap: 6px; }
  .welcome-head.compact { gap: 4px; }
  :global(.welcome-title) { margin: 0; font-size: 22px; font-weight: 600; letter-spacing: -0.3px; }
  .welcome-sub { margin: 0; font-size: var(--text-md); color: var(--fg-muted); line-height: 1.5; }

  .choices { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 14px; }
  .choice-card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 20px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-xl);
    background: var(--bg-input);
    text-align: left;
    font: inherit;
    color: var(--fg);
    cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease, transform 140ms ease;
  }
  .choice-card:hover { background: var(--hover); border-color: var(--fg-faint); transform: translateY(-1px); }
  .choice-card.primary { border-color: color-mix(in srgb, var(--accent) 55%, var(--border-strong)); }
  .choice-card.primary:hover { border-color: var(--accent); }
  .choice-card:focus-visible { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: 2px; }
  .choice-icon { display: inline-grid; place-items: center; width: 40px; height: 40px; border-radius: var(--radius-lg); background: var(--bg-sunken); color: var(--fg); }
  .choice-icon.accent { background: color-mix(in srgb, var(--accent) 16%, var(--bg)); color: var(--accent); }
  .choice-card h3 { margin: 0; font-size: var(--text-lg); font-weight: 600; }
  .choice-card p { margin: 0; flex: 1; font-size: var(--text-md); color: var(--fg-muted); line-height: 1.5; }
  .choice-cta { display: inline-flex; align-items: center; gap: 6px; font-size: var(--text-sm); font-weight: 600; color: var(--accent); }
</style>
