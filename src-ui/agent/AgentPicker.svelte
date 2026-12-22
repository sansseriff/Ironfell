<script lang="ts">
  // Which agent and model a chat runs on: one quiet trigger in the composer,
  // and a menu of every agent with its models. An agent that is not ready
  // offers its setup in the same place.
  import { DropdownMenu } from 'bits-ui';
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ProviderIcon from './ProviderIcon.svelte';
  import { needsSetup } from './setup';
  import type { ProviderId, ProviderStatus } from './protocol';

  let { providers, provider, model, disabled = false, onChoose, onSetUp }: {
    providers: ProviderStatus[];
    provider: ProviderStatus | undefined;
    model: string | undefined;
    disabled?: boolean;
    onChoose: (provider: ProviderId, model: string) => void;
    onSetUp: () => void;
  } = $props();

  const modelName = $derived(provider?.models?.find(m => m.slug === model)?.name ?? model);
  // Under an agent's own mark, its vendor's name in the model is noise.
  const short = $derived(modelName?.replace(/^(Claude|Gemini) /, '') ?? provider?.label ?? 'Choose an agent');
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger class="ui-quiet-trigger agent-picker" {disabled} aria-label={`Agent and model: ${provider?.label ?? 'none'}${modelName ? `, ${modelName}` : ''}`} title="Agent and model">
    <ProviderIcon driver={provider?.driver} size={14} />
    <span>{short}</span>
    <ChevronDown size={12} strokeWidth={1.75} />
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content class="ui-menu agent-menu" side="top" sideOffset={8} align="start">
      {#each providers as item, i (item.id)}
        {#if i}<DropdownMenu.Separator class="ui-menu-separator" />{/if}
        <DropdownMenu.Group>
          <DropdownMenu.GroupHeading class="agent-menu-heading"><ProviderIcon driver={item.driver} size={14} /><span>{item.label}</span></DropdownMenu.GroupHeading>
          {#if needsSetup(item)}
            <DropdownMenu.Item class="ui-menu-item" onSelect={onSetUp}><span class="ui-menu-check"></span><span>{item.installed ? 'Sign in…' : 'Set up…'}</span></DropdownMenu.Item>
          {:else}
            {#each [{ slug: '', name: 'Default model' }, ...(item.models ?? [])] as choice (choice.slug)}
              <DropdownMenu.Item class="ui-menu-item" onSelect={() => onChoose(item.id, choice.slug)}>
                <span class="ui-menu-check">{#if item.id === provider?.id && (model ?? '') === choice.slug}<Check size={14} strokeWidth={1.75} />{/if}</span>
                <span>{choice.name}</span>
              </DropdownMenu.Item>
            {/each}
          {/if}
        </DropdownMenu.Group>
      {/each}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

<style>
  :global(.agent-menu) { min-width: 220px; }
  :global(.agent-menu-heading) { display: flex; align-items: center; gap: 8px; padding: 6px 8px 4px; font-size: var(--text-sm); font-weight: 500; color: var(--fg-muted); }
</style>
