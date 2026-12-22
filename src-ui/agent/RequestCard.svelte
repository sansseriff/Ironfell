<script lang="ts">
  // An approval or question the agent is waiting on (protocol.ts `request`).
  // Every request can be declined (plans/specs/native-agents.md §6). Once
  // answered or withdrawn it collapses to one line saying what happened.
  import Folder from '@lucide/svelte/icons/folder';
  import Check from '@lucide/svelte/icons/check';
  import Button from '../lib/ui/Button.svelte';
  import TextInput from '../lib/ui/TextInput.svelte';
  import { agentClient } from './client.svelte';
  import { shortPath, toolInput, toolLabel } from './labels';
  import type { Item, RequestResponse } from './protocol';

  let { item, respond }: { item: Extract<Item, { kind: 'request' }>; respond: (requestId: string, response: RequestResponse) => void } = $props();
  const body = $derived(item.body);
  // Key selections by question index and store chosen option labels as arrays so duplicate
  // question text or labels containing ", " never collide or corrupt selection state.
  let selected: Record<number, string[]> = $state({});
  let other: Record<number, string> = $state({});

  function toggle(index: number, label: string, multi: boolean) {
    other[index] = '';
    if (!multi) { selected[index] = [label]; return; }
    const current = selected[index] ?? [];
    selected[index] = current.includes(label) ? current.filter(v => v !== label) : [...current, label];
  }
  const ready = $derived(body.type === 'question' && body.questions.every((_q, i) => !!(other[i]?.trim() || (selected[i]?.length ?? 0) > 0)));
  function submit() {
    if (body.type !== 'question') return;
    const answers: Record<string, string> = {};
    body.questions.forEach((q, i) => {
      const value = other[i]?.trim() || (selected[i] ?? []).join(', ');
      const baseKey = q.id || q.question;
      const key = baseKey in answers ? `${baseKey} (#${i + 1})` : baseKey;
      answers[key] = value;
    });
    respond(item.id, { answers });
  }

  const ASKS: Record<string, string> = { Bash: 'Run this command?', Edit: 'Edit this file?', MultiEdit: 'Edit this file?', Write: 'Write this file?', 'iron:iron_run': 'Change this document?', 'iron:iron_undo': 'Undo the last change?' };
  const tool = $derived(body.type === 'approval' ? body.tool : '');
  const ask = $derived(ASKS[tool] ?? ASKS[tool.replace(/^mcp__iron__/, 'iron:')] ?? `Allow ${toolLabel(tool, {}, false).verb}?`);
  const remembers = $derived(tool === 'Bash' ? 'Stop asking before commands in this chat' : tool === 'Edit' ? 'Stop asking before edits in this chat' : 'Stop asking about this in this chat');
  /** Where a command would run, when the agent says. */
  const cwd = $derived.by(() => {
    const at = body.type === 'approval' && (body.input as { cwd?: unknown } | null)?.cwd;
    return typeof at === 'string' && at ? shortPath(at, agentClient().home) : '';
  });
</script>

{#if item.status !== 'pending'}
  <p class="settled">{body.type === 'approval' ? ask : (body.questions[0]?.question ?? 'Question')} <span>{item.status === 'cancelled' ? 'Withdrawn' : (item.answer ?? 'Answered')}</span></p>
{:else if body.type === 'approval'}
  <section class="card" aria-label="Approval needed">
    <header>
      <h4>{ask}</h4>
      {#if body.reason}<p>{body.reason}</p>{/if}
    </header>
    <div class="call">
      <pre class="input">{toolInput(body.input)}</pre>
      {#if cwd}<p class="where"><Folder size={12} strokeWidth={1.75} /><span>{cwd}</span></p>{/if}
    </div>
    <div class="actions">
      <Button variant="primary" onclick={() => respond(item.id, { decision: 'allow' })}>Allow</Button>
      <Button variant="outline" onclick={() => respond(item.id, { decision: 'deny' })}>Deny</Button>
      {#if body.canRemember}<Button class="quiet" title={remembers} onclick={() => respond(item.id, { decision: 'allow-session' })}>Allow for this chat</Button>{/if}
    </div>
  </section>
{:else}
  <section class="card" aria-label="Question from the agent">
    {#each body.questions as question, qi (qi)}
      <div class="question">
        <h4>{question.question}</h4>
        {#if question.multiSelect}<p class="multi">Choose any that apply.</p>{/if}
        <div class="options">
          {#each question.options as option, oi (`${oi}:${option.label}`)}
            {@const chosen = (selected[qi] ?? []).includes(option.label)}
            <button type="button" class="option" class:chosen aria-pressed={chosen} onclick={() => toggle(qi, option.label, !!question.multiSelect)}>
              <span class="tick" class:square={question.multiSelect}>{#if chosen}<Check size={11} strokeWidth={2.75} />{/if}</span>
              <span class="option-text"><strong>{option.label}</strong>{#if option.description}<span>{option.description}</span>{/if}</span>
            </button>
          {/each}
        </div>
        <TextInput placeholder={question.options.length ? 'Something else…' : 'Your answer'} bind:value={() => other[qi] ?? '', (text) => { other[qi] = text; if (text.trim()) selected[qi] = []; }}
          aria-label={`Other answer to: ${question.question}`} onkeydown={(event: KeyboardEvent) => { if (event.key === 'Enter' && !event.isComposing && ready) { event.preventDefault(); submit(); } }} />
      </div>
    {/each}
    <div class="actions">
      <Button variant="primary" disabled={!ready} onclick={submit}>Answer</Button>
      <Button class="quiet" onclick={() => respond(item.id, { decision: 'deny' })}>Skip</Button>
    </div>
  </section>
{/if}

<style>
  .card { margin: 12px 0; padding: 14px; border: 1px solid var(--border-strong); border-radius: var(--radius-lg); background: var(--bg-input); box-shadow: var(--composer-shadow); display: flex; flex-direction: column; gap: 12px; }
  h4 { margin: 0; font-size: var(--text-lg); line-height: 1.4; font-weight: 600; }
  header p, .multi { margin: 2px 0 0; font-size: var(--text-md); color: var(--fg-muted); line-height: 1.45; }
  .input { margin: 0; padding: 9px 11px; max-height: 200px; overflow: auto; background: var(--bg-sunken); border-radius: var(--radius); font-family: var(--font-mono); font-size: var(--text-md); line-height: 1.5; white-space: pre-wrap; overflow-wrap: anywhere; }
  .where { display: flex; align-items: center; gap: 6px; margin: 7px 0 0; color: var(--fg-muted); font-size: var(--text-sm); }
  .where :global(svg) { flex: none; color: var(--fg-faint); }
  .where span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .question :global(.ui-input:not(:focus)) { border-color: var(--border-strong); }
  .question :global(.ui-input) { background: var(--bg-input); }
  .actions { display: flex; gap: 6px; flex-wrap: wrap; }
  .actions :global(.quiet) { color: var(--fg-muted); }
  .question { display: flex; flex-direction: column; gap: 8px; }
  .options { display: flex; flex-direction: column; gap: 6px; }
  .option { display: flex; align-items: flex-start; gap: 10px; width: 100%; padding: 9px 11px; border: 1px solid var(--border-strong); border-radius: var(--radius); background: transparent; color: var(--fg); font: inherit; font-size: var(--text-md); text-align: left; cursor: pointer; transition: background-color 120ms ease, border-color 120ms ease; }
  .option:hover { background: var(--hover); }
  .option.chosen { border-color: var(--accent); background: var(--accent-soft); }
  .tick { display: grid; place-items: center; flex: none; width: 16px; height: 16px; margin-top: 1px; border: 1px solid var(--fg-faint); border-radius: 50%; color: var(--accent-fg); }
  .tick.square { border-radius: var(--radius-sm); }
  .chosen .tick { border-color: var(--accent); background: var(--accent); }
  .option-text { display: flex; flex-direction: column; gap: 1px; min-width: 0; line-height: 1.45; }
  .option-text strong { font-weight: 500; }
  .option-text span { color: var(--fg-muted); }
  .settled { margin: 8px 0; font-size: var(--text-md); color: var(--fg-faint); }
  .settled span { color: var(--fg-muted); }
</style>
