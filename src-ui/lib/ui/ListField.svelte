<script lang="ts">
  // A component input typed `list(record(…))` (bitter-lesson plan 1, BL-2):
  // one row per item with the record's fields, and add, remove and reorder.
  // Each edit is one `inspect_list` call, checked against the port's type and
  // applied as one undo step. A list written as a formula is left to
  // PropertyField's formula field.
  import Plus from "@lucide/svelte/icons/plus";
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Trash from "@lucide/svelte/icons/trash";
  import IconButton from "./IconButton.svelte";
  import TextInput from "./TextInput.svelte";
  import Select from "./Select.svelte";
  import { controllerManager } from "../../controller-manager.svelte";

  export type ListSpec = {
    fields: { name: string; datatype: string; options: string[] | null; optional: boolean }[];
    items: Record<string, string>[];
  };
  let { node, input, label, list, locked = false, onRefresh, onError }: {
    node: string; input: string; label: string; list: ListSpec; locked?: boolean;
    onRefresh: () => void; onError: (error: string) => void;
  } = $props();
  const doc = controllerManager.docClient;

  async function edit(e: Record<string, unknown>) {
    onError("");
    const r = await doc.command({ op: "inspect_list", node, input, edit: JSON.stringify(e) });
    if (!r.ok) onError(r.error);
    onRefresh();
  }
</script>

<div class="list-field" data-leaf={`args.${input}`}>
  <div class="head">
    <span class="label">{label}</span>
    <span class="count">{list.items.length}</span>
    {#if !locked}<IconButton icon={Plus} label={`Add to ${label}`} title="Add an item" onclick={() => edit({ verb: "add" })} />{/if}
  </div>
  {#each list.items as item, i (i)}
    <div class="item">
      <div class="item-head">
        <span class="index">{i + 1}</span>
        {#if !locked}
          <IconButton icon={ChevronUp} size={12} label={`Move item ${i + 1} up`} disabled={i === 0} onclick={() => edit({ verb: "move", index: i, to: i - 1 })} />
          <IconButton icon={ChevronDown} size={12} label={`Move item ${i + 1} down`} disabled={i === list.items.length - 1} onclick={() => edit({ verb: "move", index: i, to: i + 1 })} />
          <IconButton icon={Trash} size={12} label={`Remove item ${i + 1}`} onclick={() => edit({ verb: "remove", index: i })} />
        {/if}
      </div>
      <div class="fields">
        {#each list.fields as f (f.name)}
          <label class="sub" title={f.datatype}>
            <span class="name">{f.name.replaceAll("_", " ")}</span>
            {#if f.options}
              <Select label={f.name} value={item[f.name] === "auto" ? "" : item[f.name]} placeholder={f.datatype.endsWith("| auto") ? "Auto" : ""} disabled={locked}
                items={f.options.map((v) => ({ value: v, label: v[0].toUpperCase() + v.slice(1) }))}
                onChange={(v: string) => edit({ verb: "set", index: i, field: f.name, text: v })} />
            {:else}
              <TextInput class="mono" value={item[f.name] === "auto" ? "" : item[f.name]} placeholder={f.datatype.endsWith("| auto") ? "Auto" : ""} disabled={locked}
                onchange={(e: Event) => edit({ verb: "set", index: i, field: f.name, text: (e.currentTarget as HTMLInputElement).value })} />
            {/if}
          </label>
        {/each}
      </div>
    </div>
  {/each}
</div>

<style>
  .list-field { grid-column: 1 / -1; display: flex; flex-direction: column; gap: 6px; font-size: var(--text-sm); }
  .head { display: flex; align-items: center; gap: 6px; }
  .label { color: var(--fg-muted); }
  .label::first-letter { text-transform: uppercase; }
  .count { flex: 1; color: var(--fg-faint); font-variant-numeric: tabular-nums; }
  .item { display: flex; flex-direction: column; gap: 4px; padding: 6px; border: 1px solid var(--border); border-radius: var(--radius-sm); }
  .item-head { display: flex; align-items: center; gap: 2px; }
  .index { flex: 1; color: var(--fg-faint); font-variant-numeric: tabular-nums; }
  .fields { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 4px 8px; }
  .sub { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .name { color: var(--fg-muted); font-size: var(--text-xs); }
  .sub :global(.ui-input) { width: 100%; min-width: 0; }
</style>
