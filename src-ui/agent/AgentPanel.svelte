<script lang="ts">
  // The agent panel (plans/specs/native-agents.md): chats with a CLI agent
  // that runs natively through the agent host. The header picks the chat; the
  // composer stands over the transcript's foot, which fades out above it, and
  // sends, stops, and picks the agent, model, permission mode and folder.
  // `compact` is the composer alone, under a document.
  import { AlertDialog, DropdownMenu, Popover } from 'bits-ui';
  import SquarePen from '@lucide/svelte/icons/square-pen';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import Folder from '@lucide/svelte/icons/folder';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import Square from '@lucide/svelte/icons/square';
  import Settings from '@lucide/svelte/icons/settings';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Check from '@lucide/svelte/icons/check';
  import LockOpen from '@lucide/svelte/icons/lock-open';
  import FilePen from '@lucide/svelte/icons/file-pen';
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import X from '@lucide/svelte/icons/x';
  import { tick } from 'svelte';
  import Button from '../lib/ui/Button.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import Select from '../lib/ui/Select.svelte';
  import TextInput from '../lib/ui/TextInput.svelte';
  import AgentItem from './AgentItem.svelte';
  import AgentPicker from './AgentPicker.svelte';
  import ProviderIcon from './ProviderIcon.svelte';
  import WorkGroup from './WorkGroup.svelte';
  import Working from './Working.svelte';
  import { agentClient } from './client.svelte';
  import { ago, duration, shortPath } from './labels';
  import { isReady, needsInstall, needsSetup } from './setup';
  import { PERMISSION_MODES, type Item, type PermissionMode, type ProviderId, type Turn } from './protocol';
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
  const runnable = $derived(agents.providers.filter(p => p.runtimeSupported !== false));
  const defaultProviderId = $derived<ProviderId>(
    (runnable.find(isReady) ?? runnable.find(p => !needsSetup(p)) ?? runnable.find(p => p.installed))?.id ?? 'claude',
  );
  const activeProviderId = $derived<ProviderId>(current?.thread.provider ?? defaultProviderId);
  const activeProvider = $derived(agents.providers.find(p => p.id === activeProviderId));
  const providerLabel = $derived(activeProvider?.label ?? 'the agent');
  const model = $derived((current ? current.thread.model : activeProvider?.config?.defaultModel) || undefined);
  const unready = $derived(connected && !!activeProvider && !activeProvider.checking && needsSetup(activeProvider));

  /** No agent can chat yet: setting one up is the only thing to do. */
  const noneReady = $derived(unready && runnable.every(needsSetup));
  const newHere = $derived(!compact && !current?.items.length);
  /** This chat's agent was removed in Settings. */
  const gone = $derived(connected && !!current && !!agents.providers.length && !activeProvider);
  const prompt = $derived(gone ? 'Choose an agent to go on' : unready ? (activeProvider && needsInstall(activeProvider) ? 'Set up an agent to chat' : `Sign in to ${providerLabel} to chat`)
    : busy ? 'Draft your next message' : current?.items.length ? 'Ask for a follow-up' : 'Ask for anything');

  const threadItems = $derived(agents.listed.map(t => ({ value: t.thread.id, label: t.thread.title, hint: ago(t.thread.updatedAt) })));
  const mode = $derived<PermissionMode>(current?.thread.mode ?? 'full-access');
  const MODE_ICONS = { 'full-access': LockOpen, 'auto-edit': FilePen, supervised: ShieldCheck };
  const cwd = $derived(current?.thread.cwd ?? agents.home);
  const shortCwd = $derived(shortPath(cwd, agents.home));

  // A draft belongs to its chat, so switching chats never sends it to another.
  let drafts: Record<string, string> = $state({});
  const draftKey = $derived(current?.thread.id ?? '');
  const draft = $derived(drafts[draftKey] ?? '');
  let fieldWidth = $state(0);
  let field = $state<HTMLTextAreaElement | HTMLInputElement>();
  const canSend = $derived(!!draft.trim() && !busy && connected && !!activeProvider && !needsSetup(activeProvider));

  /** Make a chat if there is none (or a different one is wanted), keeping what is typed. */
  function startChat(provider = activeProviderId, chosenModel?: string) {
    const text = draft;
    drafts[draftKey] = '';
    drafts[agents.create(provider, chosenModel)] = text;
  }
  function newChat() {
    // An empty chat is already new, and keeps what is typed in it.
    if (current?.items.length) agents.create(activeProvider ? activeProviderId : defaultProviderId);
    void tick().then(() => field?.focus());
  }
  function send() {
    if (!canSend) return;
    const text = draft.trim();
    const note = contextPrefix?.().trim();
    const key = draftKey;
    if (!agents.send(note ? `${text}\n\n${note}` : text, activeProviderId)) return;
    drafts[key] = '';
    pinned = true;
  }
  function choose(provider: ProviderId, chosenModel: string) {
    if (current?.thread.provider === provider) { agents.configure({ model: chosenModel }); return; }
    const empty = current && !current.turns.length ? current.thread.id : null;
    startChat(provider, chosenModel);
    if (empty) agents.remove(empty);
  }
  function setMode(next: PermissionMode) {
    if (!current) startChat();
    agents.configure({ mode: next });
  }
  let folderOpen = $state(false);
  let folder = $state('');
  function saveFolder() {
    folderOpen = false;
    const next = folder.trim();
    if (!next || next === cwd) return;
    if (!current) startChat();
    agents.configure({ cwd: next });
  }
  let deleting = $state(false);

  // The field grows with what is typed, to its CSS maximum.
  $effect(() => {
    void draft;
    void fieldWidth;
    const el = field;
    if (!el) return;
    el.style.height = 'auto';
    // Not laid out (a hidden tab): it is measured once it has a width.
    el.style.height = el.scrollHeight ? `${el.scrollHeight}px` : '';
  });

  type Block = { key: string; item: Item } | { key: string; steps: Item[] };
  /** A turn as its messages and, between them, its runs of steps. */
  function blocksOf(turn: Turn, items: Item[]): Block[] {
    const blocks: Block[] = [];
    for (const item of items) {
      if (item.turnId !== turn.id || (item.kind === 'reasoning' && !item.text)) continue;
      const step = item.kind === 'tool' || item.kind === 'reasoning' || (item.kind === 'assistant' && !!item.parentId);
      const last = blocks.at(-1);
      if (!step) blocks.push({ key: item.id, item });
      else if (last && 'steps' in last) last.steps.push(item);
      else blocks.push({ key: item.id, steps: [item] });
    }
    return blocks;
  }
  const waiting = $derived(current?.items.filter(item => item.kind === 'request' && item.status === 'pending') ?? []);
  const respond = (id: string, response: Parameters<typeof agents.respond>[1]) => agents.respond(id, response);

  // Follow the conversation while the reader is at the bottom. Opening a
  // folded step is reading, not new content, so it does not scroll.
  let scroller: HTMLElement | undefined = $state();
  let column: HTMLElement | undefined = $state();
  let composerHeight = $state(0);
  let pinned = $state(true);
  /** Something of the chat is under the composer. */
  let under = $state(false);
  let reading = 0;
  const atBottom = (el: HTMLElement) => el.scrollHeight - el.scrollTop - el.clientHeight < 48;
  const place = () => { if (scroller) under = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight > 4; };
  const toBottom = () => { if (scroller) scroller.scrollTop = scroller.scrollHeight; };
  $effect(() => {
    if (!column || !scroller) return;
    const observer = new ResizeObserver(() => {
      if (performance.now() - reading < 400) { if (scroller) pinned = atBottom(scroller); }
      else if (pinned) toBottom();
      place();
    });
    observer.observe(column);
    return () => observer.disconnect();
  });
  $effect(() => {
    void draftKey;
    void composerHeight;
    if (pinned) void tick().then(toBottom);
  });
  $effect(() => { void agents.currentId; pinned = true; });

  const STARTERS = [
    'Explain what is on this page',
    'Draw a labelled pendulum',
    'Add a slider that drives something',
  ];
</script>

{#snippet setupAction()}
  <Button small variant="outline" onclick={() => openSettings('agents')}>{activeProvider && needsInstall(activeProvider) ? 'Set up' : 'Sign in'}</Button>
{/snippet}

<section class="agent-panel" class:compact aria-label="Agent conversation" data-connection={agents.connection.status}>
  {#if !compact}
  <header class="bar" data-top-row>
    {#if threadItems.length}
      <Select variant="quiet" class="thread-select" label="Chats" value={agents.currentId} items={threadItems} onChange={(id) => agents.open(id)} />
    {:else}<span class="title">New chat</span>{/if}
    <span class="spacer"></span>
    <IconButton icon={SquarePen} label="New chat" disabled={!connected || noneReady} onclick={newChat} />
    <DropdownMenu.Root>
      <DropdownMenu.Trigger class="ui-icon-button" aria-label="Chat options" title="Chat options"><Ellipsis size={15} strokeWidth={1.75} /></DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content class="ui-menu" sideOffset={4} align="end">
          <DropdownMenu.Item class="ui-menu-item" onSelect={() => openSettings('agents')}><Settings size={14} strokeWidth={1.75} /><span>Agent settings</span></DropdownMenu.Item>
          {#if current}
            <DropdownMenu.Separator class="ui-menu-separator" />
            <DropdownMenu.Item class="ui-menu-item is-danger" disabled={busy} onSelect={() => { if (current.items.length) deleting = true; else agents.remove(agents.currentId); }}><Trash size={14} strokeWidth={1.75} /><span>Delete chat{current.items.length ? '…' : ''}</span></DropdownMenu.Item>
          {/if}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  </header>

  <div class="transcript" bind:this={scroller} style:padding-bottom="{(noneReady && newHere ? 0 : composerHeight) + 16}px" onscroll={() => { if (scroller) pinned = atBottom(scroller); place(); }}>
    {#if !current?.items.length}
      <div class="hero">
        {#if !connected}
          <h2>{agents.connection.status === 'connecting' ? 'Connecting…' : 'Agents are not running'}</h2>
          {#if agents.connection.status === 'unavailable'}<p>{agents.connection.reason}</p>{/if}
        {:else if unready && activeProvider}
          <div class="marks">{#each needsInstall(activeProvider) ? runnable.filter(p => p.driver !== 'acp-registry').slice(0, 3) : [activeProvider] as p (p.id)}<ProviderIcon driver={p.driver} size={26} />{/each}</div>
          <h2>{needsInstall(activeProvider) ? 'Set up an agent' : `Sign in to ${providerLabel}`}</h2>
          <p>{needsInstall(activeProvider) ? 'Claude Code, Codex and Antigravity can draw, edit and explain what is in your document.' : 'It is installed. Sign in with your own account to start chatting.'}</p>
          <Button variant="primary" onclick={() => openSettings('agents')}>{needsInstall(activeProvider) ? 'Set up agents' : 'Sign in'}</Button>
        {:else}
          <div class="greeting">
            <h2>What are we making?</h2>
            <p>{providerLabel} can draw, edit and explain anything in this document.</p>
          </div>
          <ul class="starters">
            {#each STARTERS as text (text)}
              <li><button type="button" onclick={() => { drafts[draftKey] = draft.trim() ? `${draft.trimEnd()}\n${text}` : text; field?.focus(); }}>{text}</button></li>
            {/each}
          </ul>
        {/if}
      </div>
    {:else}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="column" bind:this={column} onclickcapture={(event) => { if ((event.target as Element).closest('[data-collapsible-trigger]')) reading = performance.now(); }}>
        {#each current.turns as turn (turn.id)}
          {@const blocks = blocksOf(turn, current.items)}
          {@const runs = blocks.filter(block => 'steps' in block).length}
          {#each blocks as block, i (block.key)}
            {#if 'item' in block}<AgentItem item={block.item} {respond} />
            {:else}
              <WorkGroup items={block.steps} live={turn.status === 'running' && i === blocks.length - 1} {respond}
                took={runs === 1 && turn.endedAt ? duration(turn.endedAt - turn.startedAt) : ''} />
            {/if}
          {/each}
          {#if turn.status === 'running' && !waiting.length}
            <Working since={turn.startedAt} text={current.thread.status === 'starting' ? `${current.thread.phase === 'resume' ? 'Resuming' : 'Starting'} ${providerLabel}` : 'Working'} quiet={current.items.some(item => item.turnId === turn.id && item.kind === 'tool' && item.status === 'running')} />
          {:else if turn.status === 'interrupted'}<p class="turn-note">You stopped this turn.</p>
          {:else if turn.status === 'failed'}
            <div class="failure" role="alert">
              <CircleAlert size={15} strokeWidth={1.75} />
              <div><strong>{turn.reason === 'usage_limit' ? 'Usage limit reached' : 'This turn failed'}</strong><p>{turn.error ?? 'The agent stopped without saying why.'}</p></div>
            </div>
          {/if}
        {/each}
      </div>
    {/if}
  </div>
  {/if}

  {#if !(noneReady && newHere)}
  <form class="composer" class:under bind:clientHeight={composerHeight} onsubmit={(event) => { event.preventDefault(); send(); }}>
    <div class="lane">
      {#if !compact && !pinned && current?.items.length}
        <button type="button" class="latest" aria-label="Jump to the latest message" title="Jump to the latest message" onclick={() => { pinned = true; toBottom(); }}><ArrowDown size={15} strokeWidth={1.75} /></button>
      {/if}
      {#if compact}
        {#each waiting as item (item.id)}<AgentItem {item} {respond} />{/each}
        {#if busy && !waiting.length && current}<Working since={current.turns.at(-1)?.startedAt ?? Date.now()} />{/if}
      {/if}
      {#if agents.lastError}
        <div class="banner is-error" role="alert"><CircleAlert size={14} strokeWidth={1.75} /><span>{agents.lastError}</span><IconButton icon={X} size={13} label="Dismiss" type="button" onclick={() => agents.dismissError()} /></div>
      {:else if gone}
        <div class="banner"><span>This chat’s agent was removed. Choose another below to start a new chat.</span></div>
      {:else if unready && (compact || current?.items.length)}
        <div class="banner"><span>{providerLabel} {activeProvider && needsInstall(activeProvider) ? 'is not set up' : 'is signed out'}</span>{@render setupAction()}</div>
      {/if}
      <div class="surface" bind:clientWidth={fieldWidth}>
        <TextInput multiline rows={compact ? 1 : 2} aria-label="Message the agent" placeholder={prompt} bind:element={field}
          bind:value={() => draft, (text) => { drafts[draftKey] = text; }}
          onkeydown={(event: KeyboardEvent) => { if (shouldSubmit(event)) { event.preventDefault(); send(); } }} />
        <div class="footer">
          <AgentPicker providers={runnable} provider={activeProvider} {model} disabled={!connected || busy} onChoose={choose} onSetUp={() => openSettings('agents')} />
          <DropdownMenu.Root>
            {@const ModeIcon = MODE_ICONS[mode]}
            {@const modeLabel = PERMISSION_MODES.find(m => m.value === mode)?.label}
            <DropdownMenu.Trigger class="ui-quiet-trigger mode" disabled={!connected || busy} aria-label={`Permission mode: ${modeLabel}`} title={`Permission mode: ${modeLabel}`}>
              <ModeIcon size={13} strokeWidth={1.75} /><span class="mode-label">{modeLabel}</span><ChevronDown size={12} strokeWidth={1.75} />
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content class="ui-menu mode-menu" side="top" sideOffset={8} align="start">
                {#each PERMISSION_MODES as option (option.value)}
                  {@const Icon = MODE_ICONS[option.value]}
                  <DropdownMenu.Item class="ui-menu-item mode-item" onSelect={() => setMode(option.value)}>
                    <Icon size={15} strokeWidth={1.75} />
                    <span class="mode-text"><strong>{option.label}</strong><small>{option.hint}</small></span>
                    <span class="ui-menu-check">{#if option.value === mode}<Check size={14} strokeWidth={1.75} />{/if}</span>
                  </DropdownMenu.Item>
                {/each}
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
          <span class="spacer"></span>
          {#if busy}
            <IconButton icon={Square} size={11} large class="round stop" type="button" onclick={() => agents.interrupt()} label="Stop the agent" />
          {:else}
            <IconButton icon={ArrowUp} size={16} large class="round send" type="submit" disabled={!canSend} label="Send message" title="Send · Enter (Shift+Enter for a new line)" />
          {/if}
        </div>
      </div>
      <Popover.Root bind:open={folderOpen} onOpenChange={(open) => { if (open) folder = cwd; }}>
        <Popover.Trigger class="ui-quiet-trigger folder" disabled={!connected || busy} title={`Working folder: ${cwd}`} aria-label={`Working folder: ${cwd}`}><Folder size={13} strokeWidth={1.75} /><span>{shortCwd}</span></Popover.Trigger>
        <Popover.Portal>
          <Popover.Content class="ui-popover folder-popover" side="top" sideOffset={6} align="start">
            <form class="ui-popover-body" onsubmit={(event) => { event.preventDefault(); saveFolder(); }}>
              <div class="folder-copy"><label for="agent-folder">Working folder</label><p>Where the agent reads files and runs commands.</p></div>
              <TextInput id="agent-folder" bind:value={folder} spellcheck="false" autocomplete="off" />
              <div class="folder-actions"><Button small type="button" onclick={() => (folderOpen = false)}>Cancel</Button><Button small variant="primary" type="submit" disabled={!folder.trim()}>Use folder</Button></div>
            </form>
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
    </div>
  </form>
  {/if}
</section>

<AlertDialog.Root bind:open={deleting}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="ui-dialog-overlay" />
    <AlertDialog.Content class="ui-dialog">
      <AlertDialog.Title class="ui-dialog-title">Delete “{current?.thread.title}”?</AlertDialog.Title>
      <div class="ui-dialog-body"><AlertDialog.Description class="ui-dialog-description">The conversation is removed from this computer. What the agent made in your document stays.</AlertDialog.Description></div>
      <div class="ui-dialog-actions">
        <AlertDialog.Cancel class="ui-button is-outline">Cancel</AlertDialog.Cancel>
        <AlertDialog.Action class="ui-button is-danger is-primary" onclick={() => { deleting = false; agents.remove(agents.currentId); }}>Delete chat</AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<style>
  .agent-panel { position: relative; display: flex; flex-direction: column; height: 100%; min-height: 0; background: var(--bg); container-type: inline-size; }
  .agent-panel.compact { height: auto; }
  .bar { display: flex; align-items: center; gap: 2px; flex: none; height: var(--panel-header-h); padding: 0 calc(8px + var(--corner-inset-right, 0px)) 0 calc(8px + var(--corner-inset-left, 0px)); min-width: 0; border-bottom: 1px solid var(--border); }
  .bar :global(.thread-select) { min-width: 0; max-width: 75%; font-weight: 500; }
  .title { padding-left: 6px; font-size: var(--text-md); font-weight: 500; }
  .spacer { flex: 1; }
  .transcript { flex: 1; min-height: 0; display: flex; flex-direction: column; overflow-y: auto; overscroll-behavior: contain; padding: 0 16px; }
  .column { width: min(100%, 720px); margin: 0 auto; min-width: 0; }

  .hero { display: flex; flex-direction: column; align-items: center; justify-content: center; flex: 1; width: min(100%, 400px); margin: 0 auto; padding: 24px 0 4px; text-align: center; }
  .hero h2 { margin: 0; font-size: 18px; line-height: 1.3; font-weight: 600; letter-spacing: -0.015em; text-wrap: balance; }
  .marks { display: flex; gap: 14px; margin-bottom: 16px; }
  .greeting { display: flex; flex: 1; flex-direction: column; }
  .greeting::before { content: ''; flex: 3; }
  .greeting::after { content: ''; flex: 2; }
  .hero p { margin: 10px 0 0; color: var(--fg-muted); font-size: var(--text-lg); line-height: 1.5; text-wrap: pretty; }
  .hero > :global(.ui-button) { margin-top: 18px; }
  /* As wide as the composer under them. */
  .starters { display: grid; gap: 4px; width: calc(100% + 8px); }
  .starters button { width: 100%; padding: 8px 14px; border: 0; border-radius: var(--radius-lg); text-align: left; background: var(--bg-sunken); color: var(--fg-muted); font: inherit; font-size: var(--text-md); line-height: 1.4; cursor: pointer; transition: background-color 120ms ease, color 120ms ease; }
  .starters button:hover { background: var(--hover); color: var(--fg); }

  .turn-note { margin: 12px 0; font-size: var(--text-md); color: var(--fg-faint); }
  .failure { border: 1px solid color-mix(in srgb, var(--danger) 22%, transparent); display: flex; gap: 9px; margin: 12px 0; padding: 11px 12px; border-radius: var(--radius-lg); background: color-mix(in srgb, var(--danger) 8%, transparent); font-size: var(--text-md); line-height: 1.5; }
  .failure > :global(svg) { flex: none; margin-top: 1.5px; color: var(--danger); }
  .failure strong { font-weight: 600; }
  .failure p { margin: 1px 0 0; color: var(--fg-muted); white-space: pre-wrap; overflow-wrap: anywhere; }

  /* The composer stands over the transcript, which scrolls on beneath it. */
  .composer { position: absolute; left: 0; right: 0; bottom: 0; padding: 0 12px 8px; background: var(--bg); pointer-events: none; }
  /* Text goes out of sight before the box, never through its edge. At the end of the chat there is nothing beneath. */
  .composer::before { content: ''; position: absolute; inset: auto 0 100%; height: 60px; background: linear-gradient(transparent, var(--bg) 76%); opacity: 0; transition: opacity 160ms ease; }
  .composer.under::before { opacity: 1; }
  .compact .composer::before { content: none; }
  .compact .composer { position: static; padding-top: 4px; background: none; }
  .lane { position: relative; width: min(100%, 744px); margin: 0 auto; }
  .lane > :global(*) { pointer-events: auto; }
  .surface { border: 1px solid var(--edge); border-radius: var(--radius-xl); background: var(--bg-input); background-clip: padding-box; box-shadow: var(--composer-shadow); transition: border-color 150ms ease; }
  .surface:focus-within { border-color: color-mix(in srgb, var(--fg) 28%, transparent); }
  .surface :global(textarea.ui-input) {
    display: block; width: 100%; box-sizing: border-box; border: 0; border-radius: 0; box-shadow: none; outline: none; background: transparent; resize: none;
    max-height: 220px; padding: 12px 14px 4px; font-size: var(--text-lg); line-height: 1.55; color: var(--fg);
  }
  .footer { display: flex; gap: 2px; align-items: center; padding: 4px 6px 6px 7px; min-width: 0; }
  .footer :global(.ui-quiet-trigger) { flex: 0 1 auto; gap: 6px; color: var(--fg-muted); }
  .footer :global(.ui-quiet-trigger:hover:not(:disabled)), .footer :global(.ui-quiet-trigger[data-state='open']) { color: var(--fg); }
  .footer :global(.ui-quiet-trigger > svg:first-child), .footer :global(.ui-quiet-trigger > .mark) { flex: none; }
  .footer :global(.mode) { flex-shrink: 0; }
  .footer :global(.ui-quiet-trigger:disabled) { opacity: 0.6; }
  @container (max-width: 300px) { .mode-label { display: none; } }
  .footer :global(.round) { border-radius: 50%; }
  .footer :global(.round.send) { background: var(--accent); color: var(--accent-fg); box-shadow: var(--button-highlight); transition: background-color 120ms ease, color 120ms ease; }
  .footer :global(.round.send:hover:not(:disabled)) { background: var(--accent); color: var(--accent-fg); filter: brightness(1.1); }
  .footer :global(.round.send:disabled) { background: var(--active); color: var(--fg-faint); opacity: 1; box-shadow: none; }
  .footer :global(.round.stop) { background: var(--fg); color: var(--bg); }
  .footer :global(.round.stop:hover) { background: var(--fg); color: var(--bg); filter: opacity(0.85); }
  .footer :global(.round.stop svg) { fill: currentColor; }
  .lane :global(.folder) { gap: 6px; margin: 4px 0 0 7px; max-width: calc(100% - 14px); color: var(--fg-muted); font-size: var(--text-sm); }
  .lane :global(.folder:disabled) { opacity: 0.6; }
  .lane :global(.folder > svg) { flex: none; color: var(--fg-faint); }

  .banner { display: flex; align-items: center; gap: 8px; margin: 0 0 6px; padding: 6px 6px 6px 12px; border: 1px solid var(--edge); border-radius: var(--radius-lg); background: var(--bg-input); font-size: var(--text-md); color: var(--fg-muted); line-height: 1.4; }
  .banner > span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .banner > :global(svg) { flex: none; }
  .banner.is-error, .banner.is-error > :global(svg) { color: var(--danger); }
  .latest { position: absolute; left: 50%; top: -34px; display: grid; place-items: center; width: 28px; height: 28px; margin-left: -14px; border: 1px solid var(--border-strong); border-radius: 50%; background: var(--raised); box-shadow: var(--composer-shadow); color: var(--fg-muted); cursor: pointer; }
  .latest:hover { color: var(--fg); }

  :global(.mode-menu) { width: 268px; }
  :global(.ui-menu-item.mode-item) { align-items: flex-start; gap: 10px; padding: 7px 8px; }
  :global(.mode-item > svg) { flex: none; margin-top: 2px; color: var(--fg-muted); }
  .mode-text { flex: 1; display: flex; flex-direction: column; white-space: normal !important; line-height: 1.4; }
  .mode-text strong { font-weight: 500; }
  .mode-text small { color: var(--fg-muted); font-size: var(--text-sm); }
  :global(.mode-item .ui-menu-check) { margin-top: 2px; }
  .folder-copy label { font-size: var(--text-md); font-weight: 600; }
  .folder-copy p { margin: 2px 0 0; color: var(--fg-muted); line-height: 1.45; }
  .folder-actions { display: flex; justify-content: flex-end; gap: 6px; }
</style>
