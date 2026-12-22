<script lang="ts">
  // The first launch (plans/specs/native-agents.md NA-4): one page that sets
  // up the agents on this computer, after T3 Code's Welcome page. Everything
  // is optional; Iron opens without an agent too.
  import { Dialog } from 'bits-ui';
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import Button from '../lib/ui/Button.svelte';
  import AgentSetupRow from './AgentSetupRow.svelte';
  import { agentClient } from './client.svelte';
  import { isReady, needsSetup, recheckOnFocus, settingUp } from './setup';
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
  // A sign-in or install already going (the page was reloaded) keeps its row open.
  let chosen = $state<string | null | undefined>(undefined);
  const setting = $derived(chosen !== undefined ? chosen : agents ? settingUp(agents) : null);

  const list = $derived((agents?.providers ?? []).filter(p => p.runtimeSupported !== false && p.driver !== 'acp-registry'));
  const readyOnes = $derived(list.filter(isReady));
  const ready = $derived(readyOnes.length);
  const checking = $derived(list.some(p => p.checking));
  const whoIsReady = $derived(ready === 1 ? `${readyOnes[0].label} is ready.` : `${ready} agents are ready.`);
  const first = $derived(list.find(needsSetup)?.id);

  const open = $derived(
    !dismissedLocal &&
    !suppressed &&
    (forced || (!!agents && agents.helloReceived && !agents.setup.welcomeDone)),
  );

  // On a computer that has not been set up before, the page under this one
  // waits for the agent host's first word, so it never shows and then goes.
  const SEEN = 'iron.welcome.done';
  let seen = $state(false);
  try { seen = localStorage.getItem(SEEN) === '1'; } catch { /* storage may be blocked */ }
  $effect(() => {
    if (!agents?.helloReceived || !agents.setup.welcomeDone) return;
    try { localStorage.setItem(SEEN, '1'); } catch { /* storage may be blocked */ }
  });
  // A host that is slow or never starts does not keep Iron shut.
  let waited = $state(false);
  $effect(() => {
    if (agents?.connection.status === 'unavailable') { waited = true; return; }
    const timer = setTimeout(() => (waited = true), 3000);
    return () => clearTimeout(timer);
  });
  const holding = $derived(!!agents && !waited && !seen && !suppressed && !dismissedLocal && !agents.helloReceived);

  function finish() {
    dismissedLocal = true;
    agents?.dismissWelcome(true);
  }
  $effect(() => { if (open && agents) return recheckOnFocus(agents); });
  let page = $state<HTMLElement | null>(null);
</script>

{#if holding && !open}<div class="welcome-wait" data-window-drag></div>{/if}
{#if open && agents}
  <Dialog.Root open={true} onOpenChange={(next) => { if (!next) finish(); }}>
    <Dialog.Portal>
      <Dialog.Content class="welcome" bind:ref={page} data-window-drag interactOutsideBehavior="ignore"
        onOpenAutoFocus={(event) => { event.preventDefault(); page?.focus(); }}
        onEscapeKeydown={(event) => { if (setting) event.preventDefault(); }}>
        <div class="column" data-window-drag>
          <header>
            <Dialog.Title class="welcome-title">
              {#if ready}{setting ? 'Add another agent.' : 'You’re set.'} <span>{whoIsReady}</span>
              {:else}Welcome to Iron. <span>Set up an agent to draw and build with you.</span>{/if}
            </Dialog.Title>
            <Dialog.Description class="welcome-sub">{ready && setting ? 'Each chat can use a different agent, through your own account with it.' : ready ? 'Ask for a drawing, a model or an explanation in the chat beside your document. You can change agents later in Settings.' : 'Iron works with the coding agents on this computer, through your own accounts. One is enough, and you can add more later.'}</Dialog.Description>
          </header>

          <section class="agents" aria-label="Agents">
            {#each list as provider (provider.id)}
              <AgentSetupRow {provider} open={setting === provider.id} primary={!ready && !setting && !checking && provider.id === first}
                onOpen={() => (chosen = provider.id)} onClose={() => { if (setting === provider.id) chosen = null; }} />
            {:else}
              <p class="checking" role="status">{agents.connection.status === 'unavailable' ? agents.connection.reason : 'Looking for agents on this computer…'}</p>
            {/each}
          </section>

          <footer>
            <p><ShieldCheck size={14} strokeWidth={1.75} />Each agent keeps its own login. Iron never sees your password.</p>
            {#if ready}<Button class="start" variant={setting ? 'outline' : 'primary'} onclick={finish}>Start creating</Button>
            {:else}<Button class="start skip" onclick={finish}>Continue without an agent</Button>{/if}
          </footer>
        </div>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>
{/if}

<style>
  /* A page, not a box over one: it covers the window, under its buttons. */
  :global(.welcome) { position: fixed; inset: 0; z-index: 1020; overflow-y: auto; background: var(--bg); color: var(--fg); outline: none; }
  .welcome-wait { position: fixed; inset: 0; z-index: 1019; background: var(--bg); }
  .column { animation: ui-fade-in 200ms ease-out; display: flex; flex-direction: column; width: min(100%, 688px); min-height: 100%; margin: 0 auto; padding: clamp(56px, 17vh, 176px) 24px 40px; }
  :global(.welcome-title) { margin: 0; font-size: var(--text-2xl); line-height: 1.25; font-weight: 600; letter-spacing: -0.022em; text-wrap: balance; }
  :global(.welcome-title span) { color: var(--fg-muted); }
  :global(.welcome-sub) { max-width: 54ch; margin: 10px 0 0; color: var(--fg-muted); font-size: 14px; line-height: 1.55; text-wrap: pretty; }
  .agents { margin-top: 32px; border-top: 1px solid var(--border); }
  .agents > :global(.agent) { border-bottom: 1px solid var(--border); }
  .checking { margin: 0; padding: 20px 0; border-bottom: 1px solid var(--border); color: var(--fg-muted); font-size: var(--text-lg); }
  footer { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 16px; margin-top: 24px; }
  footer p { display: flex; align-items: center; gap: 7px; margin: 0; color: var(--fg-muted); font-size: var(--text-md); }
  footer p :global(svg) { flex: none; color: var(--fg-faint); }
  /* Its text, not its box, ends where the rows end. */
  footer :global(.skip) { margin-right: -14px; color: var(--fg-muted); }
  footer :global(.skip:hover) { color: var(--fg); }
  footer :global(.start) { margin-left: auto; min-height: 32px; padding: 0 14px; font-size: var(--text-lg); }
</style>
