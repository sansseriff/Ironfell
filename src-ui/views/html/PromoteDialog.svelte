<script lang="ts">
  // "Make it a behaviour" (plans/notes/promotion-to-behaviour.md, `EN-22`):
  // the clips on one instance's parts become a machine on its component,
  // with a state at each stop and the keyed motion as its transition; the
  // page keys the new state instead, so it plays the same. Each change of
  // the fields asks the engine for a dry run, which says what it would do
  // or why it cannot; Make behaviour applies it as one undoable step.
  import { untrack } from "svelte";
  import { Dialog } from "bits-ui";
  import Button from "../../lib/ui/Button.svelte";
  import Checkbox from "../../lib/ui/Checkbox.svelte";
  import TextInput from "../../lib/ui/TextInput.svelte";
  import { controllerManager } from "../../controller-manager.svelte";
  import { machines } from "../../lib/machines.svelte";

  let { entity, label = "", onClose }: { entity: string | null; label?: string; onClose: () => void } = $props();

  type Clip = { id: string; name: string; prop: string | null };
  type Answer = { ok: boolean; error?: string; instance?: string; clips?: Clip[]; definition?: string; component?: string; states?: string[]; stops?: number[]; changes?: string[] };

  const doc = controllerManager.docClient;
  let name = $state("motion");
  let states = $state("start end");
  let at = $state("");
  let off = $state(new Set<string>());
  let answer: Answer | null = $state(null);
  let busy = $state(false);

  const ask = (dry: boolean, clips: Clip[] | null) =>
    doc.command<Answer>({ op: "author", verb: "promote", args: JSON.stringify({ entity, machine: name.trim(), states, at, dry, ...(clips ? { clips: clips.filter((c) => !off.has(c.id)).map((c) => c.id) } : {}) }) });

  // A fresh dialog starts from every clip on the instance.
  $effect(() => {
    if (!entity) return;
    untrack(() => {
      name = "motion";
      states = "start end";
      at = "";
      off = new Set();
      answer = null;
      void ask(true, null).then((r) => (answer = r));
    });
  });
  // Then each edit plans again.
  const clipsSeen = $derived.by(() => answer?.clips ?? []);
  async function replan() {
    if (entity) answer = await ask(true, clipsSeen);
  }

  const secs = (t: number) => `${Math.round(t * 100) / 100} s`;
  const summary = $derived.by(() => {
    const a = answer;
    if (!a || a.error || !a.states) return "";
    const legs = a.states.map((s, i) => `${s} at ${secs(a.stops![i])}`).join(", ");
    return `Adds an input “${name.trim()}” to ${a.component} with states ${legs}. The page keys “${name.trim()}” instead of these clips, and plays the same.`;
  });

  async function promote(e?: Event) {
    e?.preventDefault();
    if (!entity || busy || !answer || answer.error) return;
    busy = true;
    try {
      const r = await ask(false, clipsSeen);
      if (!r.ok) {
        answer = { ...answer, error: r.error ?? "It could not be made a behaviour." };
        return;
      }
      onClose();
      if (r.definition) void machines.open(r.definition, undefined, undefined, r.instance ?? (label || null));
    } finally {
      busy = false;
    }
  }
</script>

<Dialog.Root open={!!entity} onOpenChange={(o) => { if (!o) onClose(); }}>
  <Dialog.Portal>
    <Dialog.Overlay class="ui-dialog-overlay" />
    <Dialog.Content class="ui-dialog">
      <Dialog.Title class="ui-dialog-title">Make {answer?.instance ?? "this instance"}'s animation a behaviour</Dialog.Title>
      <form onsubmit={promote}>
        <div class="ui-dialog-body">
          <Dialog.Description class="ui-dialog-description">Its component gains states and a transition from these clips, so every page and lesson can trigger the same motion by setting one input.</Dialog.Description>
          <label class="field">
            <span>Input</span>
            <TextInput bind:value={name} aria-label="Name of the behaviour's input" spellcheck="false" autocomplete="off" onchange={replan} />
          </label>
          <label class="field">
            <span>States</span>
            <TextInput bind:value={states} aria-label="Names of the states, separated by spaces" spellcheck="false" autocomplete="off" onchange={replan} />
          </label>
          <label class="field">
            <span>Stops</span>
            <TextInput bind:value={at} placeholder="first and last keys" aria-label="Times of the stops in seconds, separated by spaces" spellcheck="false" autocomplete="off" onchange={replan} />
          </label>
          {#if clipsSeen.length}
            <div class="clips" role="group" aria-label="Clips to promote">
              {#each clipsSeen as c (c.id)}
                <Checkbox label="{c.name} · {c.prop ?? ''}" checked={!off.has(c.id)} onChange={(on) => { const s = new Set(off); if (on) s.delete(c.id); else s.add(c.id); off = s; void replan(); }} />
              {/each}
            </div>
          {/if}
          {#if answer?.error}
            <p class="message">{answer.error}</p>
          {:else if summary}
            <p class="ui-dialog-description">{summary}</p>
            {#if answer?.changes?.length}<p class="warn">Also changes how {answer.changes.join(", ")} look{answer.changes.length === 1 ? "s" : ""}: {answer.changes.length === 1 ? "it starts" : "they start"} in the first state.</p>{/if}
          {/if}
        </div>
        <div class="ui-dialog-actions">
          <Dialog.Close>
            {#snippet child({ props })}
              <Button variant="outline" {...props}>Cancel</Button>
            {/snippet}
          </Dialog.Close>
          <Button variant="primary" type="submit" disabled={busy || !answer || !!answer.error}>Make behaviour</Button>
        </div>
      </form>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  .field {
    display: grid;
    grid-template-columns: 56px 1fr;
    align-items: center;
    gap: 8px;
    color: var(--fg-muted);
  }
  .clips {
    display: grid;
    gap: 4px;
    margin-left: 64px;
  }
  .message {
    margin: 0 0 0 64px;
    color: var(--danger);
  }
  .warn {
    margin: 0;
    color: var(--warning);
  }
</style>
