<script lang="ts">
  // An approval or question the agent is waiting on (protocol.ts `request`).
  // Every request can be declined (plans/specs/native-agents.md §6). Once
  // answered or withdrawn it collapses to one line saying what happened.
  import ShieldAlert from '@lucide/svelte/icons/shield-alert';
  import Button from '../lib/ui/Button.svelte';
  import TextInput from '../lib/ui/TextInput.svelte';
  import type { Item, RequestResponse } from './protocol';

  let { item, respond }: { item: Extract<Item, { kind: 'request' }>; respond: (requestId: string, response: RequestResponse) => void } = $props();
  const body = $derived(item.body);
  let answers: Record<string, string> = $state({});
  let other: Record<string, string> = $state({});

  const pretty = (value: unknown) => typeof value === 'string' ? value : JSON.stringify(value, null, 2);
  function toggle(question: string, label: string, multi: boolean) {
    if (!multi) { answers[question] = label; return; }
    const chosen = new Set((answers[question] ?? '').split(', ').filter(Boolean));
    if (chosen.has(label)) chosen.delete(label); else chosen.add(label);
    answers[question] = [...chosen].join(', ');
  }
  const ready = $derived(body.type === 'question' && body.questions.every(q => (other[q.question]?.trim() || answers[q.question])));
  function submit() {
    if (body.type !== 'question') return;
    respond(item.id, { answers: Object.fromEntries(body.questions.map(q => [q.question, other[q.question]?.trim() || answers[q.question] || ''])) });
  }
</script>

{#if item.status !== 'pending'}
  <p class="settled">{body.type === 'approval' ? body.tool : 'Question'} · {item.status === 'cancelled' ? 'withdrawn' : (item.answer ?? 'answered')}</p>
{:else if body.type === 'approval'}
  <section class="card" aria-label="Approval needed">
    <header><ShieldAlert size={14} strokeWidth={1.75} /><span>Allow <strong>{body.tool}</strong>?</span></header>
    {#if body.reason}<p class="reason">{body.reason}</p>{/if}
    <pre class="input">{pretty(body.input)}</pre>
    <div class="actions">
      <Button small variant="primary" onclick={() => respond(item.id, { decision: 'allow' })}>Allow</Button>
      {#if body.canRemember}<Button small variant="outline" onclick={() => respond(item.id, { decision: 'allow-session' })}>Allow for this chat</Button>{/if}
      <Button small variant="outline" onclick={() => respond(item.id, { decision: 'deny' })}>Deny</Button>
    </div>
  </section>
{:else}
  <section class="card" aria-label="Question from the agent">
    {#each body.questions as question (question.question)}
      <div class="question">
        {#if question.header}<span class="chip">{question.header}</span>{/if}
        <p>{question.question}</p>
        <div class="options">
          {#each question.options as option (option.label)}
            {@const chosen = (answers[question.question] ?? '').split(', ').includes(option.label)}
            <Button small variant={chosen ? 'primary' : 'outline'} title={option.description} aria-pressed={chosen} onclick={() => toggle(question.question, option.label, !!question.multiSelect)}>{option.label}</Button>
          {/each}
        </div>
        <TextInput placeholder="Or type an answer" bind:value={() => other[question.question] ?? '', (text) => { other[question.question] = text; }} aria-label={`Other answer to: ${question.question}`} />
      </div>
    {/each}
    <div class="actions">
      <Button small variant="primary" disabled={!ready} onclick={submit}>Answer</Button>
      <Button small variant="outline" onclick={() => respond(item.id, { decision: 'deny' })}>Skip</Button>
    </div>
  </section>
{/if}

<style>
  .card { margin: 8px 0; padding: 10px 12px; border: 1px solid var(--border-strong); border-radius: var(--radius-lg); background: var(--bg-input); display: flex; flex-direction: column; gap: 8px; }
  header { display: flex; align-items: center; gap: 6px; font-size: var(--text-md); }
  header :global(svg) { color: var(--accent); flex: none; }
  .reason { margin: 0; font-size: var(--text-sm); color: var(--fg-muted); }
  .input { margin: 0; padding: 8px 10px; max-height: 200px; overflow: auto; background: var(--bg-sunken); border-radius: var(--radius); font-size: var(--text-xs); white-space: pre-wrap; overflow-wrap: anywhere; }
  .actions { display: flex; gap: 6px; flex-wrap: wrap; }
  .question { display: flex; flex-direction: column; gap: 6px; }
  .question p { margin: 0; font-size: var(--text-md); }
  .chip { align-self: flex-start; padding: 1px 6px; border-radius: var(--radius); background: var(--bg-sunken); color: var(--fg-muted); font-size: var(--text-xs); }
  .options { display: flex; gap: 6px; flex-wrap: wrap; }
  .settled { margin: 2px 4px; font-size: var(--text-sm); color: var(--fg-faint); }
</style>
