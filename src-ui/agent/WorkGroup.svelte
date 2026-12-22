<script lang="ts">
  // A run of steps between an agent's messages (tool calls, reasoning, a
  // subagent's words). While it is happening the steps are listed; afterwards
  // they fold to one line, so a finished chat reads as the conversation.
  import { Collapsible } from 'bits-ui';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import AgentItem from './AgentItem.svelte';
  import type { Item, RequestResponse } from './protocol';

  let { items, live, took = '', respond }: {
    items: Item[];
    /** Still running: the steps stay listed. */
    live: boolean;
    /** The whole turn's duration, when this is its only run of steps. */
    took?: string;
    respond: (requestId: string, response: RequestResponse) => void;
  } = $props();

  let chosen = $state<boolean | null>(null);
  const open = $derived(chosen ?? live);
  const tools = $derived(items.filter(item => item.kind === 'tool'));
  const failed = $derived(tools.filter(item => item.status === 'failed').length);
  const steps = $derived(`${items.length} ${items.length === 1 ? 'step' : 'steps'}`);
</script>

{#snippet rows()}
  {#each items as item (item.id)}<AgentItem {item} {respond} />{/each}
{/snippet}

<!-- `data-tools`: which tools ran, for the native self-test, since folded steps are not in the page. -->
<div class="work" data-tools={tools.map(item => item.name).join(' ')}>
  {#if live}
    {@render rows()}
  {:else}
    <Collapsible.Root {open} onOpenChange={(next) => (chosen = next)}>
      <Collapsible.Trigger class="work-trigger">
        <span>{took ? `Worked for ${took}` : steps}</span>
        {#if took}<span class="faint">{steps}</span>{/if}
        {#if failed}<span class="faint failed">{failed} failed</span>{/if}
        <ChevronRight size={13} strokeWidth={1.75} />
      </Collapsible.Trigger>
      <Collapsible.Content><div class="rows">{@render rows()}</div></Collapsible.Content>
    </Collapsible.Root>
  {/if}
</div>

<style>
  .work { margin: 10px 0; }
  .work :global(.work-trigger) {
    display: inline-flex; align-items: center; gap: 6px; max-width: 100%; min-height: 24px; margin-left: -6px; padding: 0 6px;
    border: 0; border-radius: var(--radius); background: none; color: var(--fg-muted); font: inherit; font-size: var(--text-md); cursor: pointer;
  }
  .work :global(.work-trigger:hover) { background: var(--hover); color: var(--fg); }
  .work :global(.work-trigger > svg) { flex: none; transition: transform 160ms var(--ease-out); }
  .work :global(.work-trigger[data-state='open'] > svg) { transform: rotate(90deg); }
  .faint { color: var(--fg-faint); }
  .faint.failed { color: var(--danger); }
  .faint::before { content: '·'; margin-right: 6px; color: var(--fg-faint); }
  .rows { margin: 4px 0 0; }
</style>
