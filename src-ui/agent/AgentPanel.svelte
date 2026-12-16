<script lang="ts">
  // The agent panel (plans/specs/native-agents.md): chats with a CLI agent
  // that runs natively through the agent host. The header picks the chat;
  // the composer sends, stops, and sets the folder and permission mode.
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash-2';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Square from '@lucide/svelte/icons/square';
  import Settings from '@lucide/svelte/icons/settings';
  import Button from '../lib/ui/Button.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import Select from '../lib/ui/Select.svelte';
  import TextInput from '../lib/ui/TextInput.svelte';
  import AgentItem from './AgentItem.svelte';
  import { agentClient } from './client.svelte';
  import { PERMISSION_MODES, type PermissionMode, type ProviderId } from './protocol';
  import { shouldSubmit } from '../chat/conversation';
  import { openSettings } from '../runtime/settings_dialog.svelte';

  let {
    compact = false,
    contextPrefix,
  }: {
    compact?: boolean;
    /** Optional contextual note appended to outgoing messages (e.g. NarrativeView cursor location). */
    contextPrefix?: () => string;
  } = $props();

  const agents = agentClient();
  const current = $derived(agents.current);
  const busy = $derived(agents.running());
  const connected = $derived(agents.connection.status === 'connected');
  let chosenProvider = $state<ProviderId | null>(null);
  const defaultProviderId = $derived<ProviderId>(
    agents.providers.find(p => p.runtimeSupported !== false && p.installed)?.id ?? 'claude',
  );
  const activeProviderId = $derived<ProviderId>(current?.thread.provider ?? chosenProvider ?? defaultProviderId);
  const activeProvider = $derived(agents.providers.find(p => p.id === activeProviderId));
  const providerItems = $derived(
    agents.providers
      .filter(p => p.runtimeSupported !== false)
      .map(p => ({ value: p.id, label: p.label, hint: p.installed ? (p.version ?? '') : 'Not installed' })),
  );
  let draft = $state('');
  let editingFolder = $state(false);
  let folder = $state('');
  let scroller: HTMLElement | undefined = $state();

  const threadItems = $derived(agents.listed.map(t => ({ value: t.thread.id, label: t.thread.title })));
  const mode = $derived<PermissionMode>(current?.thread.mode ?? 'full-access');
  const cwd = $derived(current?.thread.cwd ?? agents.home);
  const shortCwd = $derived(agents.home && cwd.startsWith(agents.home) ? `~${cwd.slice(agents.home.length)}` : cwd);
  const providerLabel = $derived(
    activeProvider?.label ?? (activeProviderId === 'codex' ? 'Codex' : activeProviderId === 'antigravity' ? 'Antigravity' : 'Claude Code'),
  );
  const status = $derived.by(() => {
    const thread = current?.thread;
    if (!thread || !busy) return '';
    if (thread.status === 'starting') return thread.phase === 'resume' ? `Resuming ${providerLabel}…` : `Starting ${providerLabel}…`;
    return 'Working…';
  });

  function send() {
    const text = draft.trim();
    if (!text || busy || !connected || !activeProvider?.installed) return;
    const note = contextPrefix?.().trim();
    agents.send(note ? `${text}\n\n${note}` : text, activeProviderId);
    draft = '';
  }
  function setProvider(next: ProviderId) {
    chosenProvider = next;
    if (!current || current.turns.length > 0) agents.create(next);
    else {
      agents.remove(current.thread.id);
      agents.create(next);
    }
  }
  function setMode(next: PermissionMode) {
    if (!current) agents.create(activeProviderId);
    agents.configure({ mode: next });
  }
  function saveFolder() {
    editingFolder = false;
    const next = folder.trim();
    if (!next || next === cwd) return;
    if (!current) agents.create(activeProviderId);
    agents.configure({ cwd: next });
  }

  // Follow the conversation while the reader is at the bottom.
  $effect(() => {
    void current?.items.length;
    void current?.items.at(-1);
    const el = scroller;
    if (!el) return;
    if (el.scrollHeight - el.scrollTop - el.clientHeight < 120) queueMicrotask(() => { el.scrollTop = el.scrollHeight; });
  });
</script>

<section class="agent-panel" class:compact aria-label="Agent conversation" data-connection={agents.connection.status}>
  {#if !compact}
  <header class="bar" data-top-row>
    {#if threadItems.length}
      <Select variant="quiet" class="thread-select" label="Chats" value={agents.currentId} items={threadItems} onChange={(id) => agents.open(id)} />
    {:else}<span class="title">New chat</span>{/if}
    <span class="spacer"></span>
    {#if current}<IconButton icon={Trash} label="Delete this chat" disabled={busy} onclick={() => agents.remove(agents.currentId)} />{/if}
    <IconButton icon={Settings} label="Agent settings" onclick={() => openSettings('agents')} />
    <IconButton icon={Plus} label="New chat" disabled={!connected} onclick={() => agents.create(activeProviderId)} />
  </header>

  <div class="transcript" bind:this={scroller}>
    {#if agents.connection.status !== 'connected'}
      <p class="empty">{agents.connection.status === 'connecting' ? 'Connecting to the agent host…' : agents.connection.reason}</p>
    {:else if activeProvider && !activeProvider.installed}
      <div class="empty-block">
        <p class="empty">{activeProvider.error}</p>
        <Button small variant="primary" onclick={() => openSettings('agents')}>Set up {providerLabel}</Button>
      </div>
    {:else if !current?.items.length}
      <p class="empty">{providerLabel} {activeProvider?.version ?? ''} works in {shortCwd} with your own login and tools.</p>
    {/if}
    {#if current}
      <div class="column">
        {#each current.turns as turn (turn.id)}
          {#each current.items.filter(item => item.turnId === turn.id) as item (item.id)}
            <AgentItem {item} respond={(id, response) => agents.respond(id, response)} />
          {/each}
          {#if turn.status === 'interrupted'}<p class="turn-note">Stopped.</p>
          {:else if turn.status === 'failed'}<p class="turn-note error" role="alert">{turn.reason === 'usage_limit' ? 'Usage limit reached. ' : ''}{turn.error ?? 'The turn failed.'}</p>{/if}
        {/each}
        {#if status}<p class="turn-note working"><span class="pulse"></span>{status}</p>{/if}
      </div>
    {/if}
  </div>
  {/if}

  <form class="composer" onsubmit={(event) => { event.preventDefault(); send(); }}>
    <div class="surface">
      {#if agents.lastError}<p class="notice" role="alert">{agents.lastError}</p>{/if}
      <TextInput multiline rows={2} aria-label="Message the agent" placeholder={`Ask ${providerLabel} to do something…`} bind:value={draft}
        onkeydown={(event: KeyboardEvent) => { if (shouldSubmit(event)) { event.preventDefault(); send(); } }} />
      <div class="footer">
        {#if providerItems.length > 1}
          <Select variant="quiet" label="Provider" value={activeProviderId} items={providerItems} onChange={setProvider} disabled={!connected || busy} />
        {/if}
        <Select variant="quiet" label="Permission mode" value={mode} items={PERMISSION_MODES} onChange={setMode} disabled={!connected || busy} />
        {#if editingFolder}
          <TextInput class="folder-input" aria-label="Working folder" bind:value={folder} autofocus
            onkeydown={(event: KeyboardEvent) => { if (event.key === 'Enter') { event.preventDefault(); saveFolder(); } if (event.key === 'Escape') editingFolder = false; }} onblur={saveFolder} />
        {:else}
          <button type="button" class="folder" title={`Working folder: ${cwd}`} disabled={busy} onclick={() => { folder = cwd; editingFolder = true; }}><FolderOpen size={13} strokeWidth={1.75} /><span>{shortCwd}</span></button>
        {/if}
        <span class="spacer"></span>
        {#if busy}
          <IconButton icon={Square} large class="round stop" type="button" onclick={() => agents.interrupt()} label="Stop the agent" />
        {:else}
          <IconButton icon={ArrowUp} size={16} large class="round send" type="submit" disabled={!draft.trim() || !connected || !activeProvider?.installed} label="Send message" title="Send · Enter (Shift+Enter for a new line)" />
        {/if}
      </div>
    </div>
  </form>
</section>

<style>
  .agent-panel { display: flex; flex-direction: column; height: 100%; min-height: 0; background: var(--bg); }
  .agent-panel.compact { height: auto; }
  .bar { display: flex; align-items: center; gap: 2px; padding: 6px calc(10px + var(--corner-inset-right, 0px)) 2px calc(12px + var(--corner-inset-left, 0px)); min-width: 0; }
  .bar :global(.thread-select) { min-width: 0; max-width: 70%; color: var(--fg); }
  .title { font-size: var(--text-md); color: var(--fg-muted); }
  .spacer { flex: 1; }
  .transcript { flex: 1; min-height: 0; overflow-y: auto; padding: 8px 15px; }
  .column { width: min(100%, 736px); margin: 0 auto; min-width: 0; }
  .empty { margin: 24px auto; max-width: 420px; text-align: center; color: var(--fg-muted); font-size: var(--text-md); line-height: 1.5; }
  .empty-block { display: flex; flex-direction: column; align-items: center; gap: 10px; margin: 24px auto; }
  .empty-block .empty { margin: 0; }
  .turn-note { margin: 6px 4px 14px; font-size: var(--text-md); color: var(--fg-muted); }
  .turn-note.error { color: var(--danger); white-space: pre-wrap; overflow-wrap: anywhere; }
  .working { display: flex; align-items: center; gap: 8px; }
  .pulse { width: 6px; height: 6px; border-radius: 50%; background: var(--accent); animation: pulse 1.2s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: 0.3; } }
  .composer { flex: none; padding: 7.5px 15px 15px; }
  .surface { max-width: 736px; margin: 0 auto; border: 1px solid var(--border-strong); border-radius: var(--radius-xl); background: var(--bg-input); overflow: hidden; transition: border-color 150ms ease; }
  .surface:focus-within { border-color: var(--fg-faint); }
  .notice { margin: 0; padding: 9px 16px 0; font-size: var(--text-sm); color: var(--danger); }
  .surface :global(textarea.ui-input) {
    display: block; width: 100%; box-sizing: border-box; border: 0; border-radius: 0; box-shadow: none; outline: none; background: transparent; resize: none;
    min-height: calc(var(--text-lg) * 1.6 + 14px); max-height: 208px; padding: 8px 16px 6px; font-size: var(--text-lg); line-height: 1.6; color: var(--fg);
  }
  .footer { display: flex; gap: 4px; align-items: center; padding: 2px 6px 6px; min-width: 0; }
  .footer :global(.ui-select-trigger.is-quiet) { flex: 0 1 auto; color: var(--fg-muted); }
  .folder { display: inline-flex; align-items: center; gap: 5px; min-width: 0; max-width: 50%; height: 24px; padding: 0 6px; border: 0; border-radius: var(--radius); background: transparent; color: var(--fg-muted); font: inherit; font-size: var(--text-sm); cursor: pointer; }
  .folder span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; }
  .folder:hover:not(:disabled) { background: var(--hover); color: var(--fg); }
  .folder:focus-visible { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: -2px; }
  .folder:disabled { opacity: 0.5; cursor: default; }
  .footer :global(.folder-input) { flex: 1; min-width: 0; height: 24px; font-size: var(--text-sm); }
  .footer :global(.round) { border-radius: 50%; }
  .footer :global(.round.send) { background: var(--accent); color: var(--accent-fg); }
  .footer :global(.round.send:hover:not(:disabled)) { background: var(--accent); color: var(--accent-fg); filter: brightness(1.1); }
  .footer :global(.round.send:disabled) { background: var(--active); color: var(--fg-faint); opacity: 1; }
  .footer :global(.round.stop) { background: var(--fg); color: var(--bg); }
  .footer :global(.round.stop svg) { fill: currentColor; }
  @media (prefers-reduced-motion: reduce) { .pulse { animation: none; } .surface { transition: none; } }
</style>
