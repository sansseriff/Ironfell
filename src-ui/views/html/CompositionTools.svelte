<script lang="ts">
  // The tools, Figma's way: a toolbar floating at the bottom of a 2D
  // composition view. Which tools, in what order, and their keys are context
  // data (plans/specs/contexts.md §2.7): the engine resolves this view's
  // palette and keymap from its focus (its world's notation, the container
  // the selection is open in, editing states) and reports them per panel.
  // By default (`std:free-2d`): Move (V); the shapes, rectangle (R),
  // ellipse (O), table and empty (and port, where a component's main is),
  // behind one button that remembers the last one used; the pen (P); text
  // (T). A tool's icon and label are the shell's, by tool id. The engine
  // reports which tool is active. A 3D view has no 2D tool palette and
  // shows its 3D toolbar (Import image).
  import { DropdownMenu } from "bits-ui";
  import ArrowDownToLine from "@lucide/svelte/icons/arrow-down-to-line";
  import AudioWaveform from "@lucide/svelte/icons/audio-waveform";
  import BatteryMedium from "@lucide/svelte/icons/battery-medium";
  import Cable from "@lucide/svelte/icons/cable";
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Circle from "@lucide/svelte/icons/circle";
  import CircleDot from "@lucide/svelte/icons/circle-dot";
  import CircleArrowUp from "@lucide/svelte/icons/circle-arrow-up";
  import Crosshair from "@lucide/svelte/icons/crosshair";
  import Gauge from "@lucide/svelte/icons/gauge";
  import ImagePlus from "@lucide/svelte/icons/image-plus";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import MousePointer2 from "@lucide/svelte/icons/mouse-pointer-2";
  import Pause from "@lucide/svelte/icons/pause";
  import PenTool from "@lucide/svelte/icons/pen-tool";
  import RectangleHorizontal from "@lucide/svelte/icons/rectangle-horizontal";
  import Square from "@lucide/svelte/icons/square";
  import Table from "@lucide/svelte/icons/table";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import Type from "@lucide/svelte/icons/type";
  import X from "@lucide/svelte/icons/x";
  import { controllerManager } from "../../controller-manager.svelte";
  import type { Tool } from "../../runtime/document_client.svelte";
  import { importImagePlane } from "../../runtime/image_plane";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import type { ViewSpec } from "../views";
  import TimelinePanel from "./TimelinePanel.svelte";
  import StatesBar from "./StatesBar.svelte";
  import { onDestroy } from "svelte";
  import { machines } from "../../lib/machines.svelte";

  let { spec, panel = "" }: { spec: ViewSpec; panel?: string } = $props();

  const doc = controllerManager.docClient;

  const TOOLS: Record<string, { label: string; icon: typeof Square }> = {
    select: { label: "Move", icon: MousePointer2 },
    pen: { label: "Pen", icon: PenTool },
    rect: { label: "Rectangle", icon: Square },
    ellipse: { label: "Ellipse", icon: Circle },
    text: { label: "Text", icon: Type },
    table: { label: "Table", icon: Table },
    port: { label: "Port", icon: CircleDot },
    empty: { label: "Control", icon: Crosshair },
    // The schematic's (schematic.md §3): the wire, and placing each
    // standard part (`place:<key>`).
    wire: { label: "Wire", icon: Cable },
    "place:resistor": { label: "Resistor", icon: RectangleHorizontal },
    "place:capacitor": { label: "Capacitor", icon: Pause },
    "place:inductor": { label: "Inductor", icon: AudioWaveform },
    "place:vsource": { label: "Voltage source", icon: BatteryMedium },
    "place:isource": { label: "Current source", icon: CircleArrowUp },
    "place:ground": { label: "Ground", icon: ArrowDownToLine },
    "place:probe": { label: "Probe", icon: Gauge },
  };

  const offer = $derived(doc.focus[panel]);
  // The library and the timeline show their own content,
  // not a world to draw in. The timeline has its DOM column instead
  // (TimelinePanel.svelte, timeline.md §12.3).
  const timeline = $derived(spec.source === "timeline");
  const composition = $derived(
    doc.compositions.find((c) => c.id === spec.source || c.name === spec.source) ?? null,
  );
  const is3d = $derived(
    !!composition && !composition.session && composition.dims === "3d" && spec.source !== "library" && !timeline,
  );
  const shown = $derived(!!offer?.palette && spec.source !== "library" && !timeline);
  const slots = $derived((offer?.palette ?? "").split(/\s+/).filter(Boolean).map((slot) => slot.split("|").filter((t) => t in TOOLS)).filter((s) => s.length));
  // `key:tool`, where a tool may hold colons itself (`r:place:resistor`).
  const keyOf = $derived(Object.fromEntries((offer?.keys ?? "").split(/\s+/).filter(Boolean).map((p) => [p.slice(p.indexOf(":") + 1), p.slice(0, p.indexOf(":")).toUpperCase()])));
  const title = (tool: string) => (keyOf[tool] ? `${TOOLS[tool].label} (${keyOf[tool]})` : TOOLS[tool].label);

  // A shared slot shows the tool last used from it.
  let last: Record<string, string> = $state({});
  $effect(() => {
    for (const slot of slots) if (slot.length > 1 && slot.includes(doc.tool)) last[slot.join("|")] = doc.tool;
  });
  const current = (slot: string[]) => (slot.includes(last[slot.join("|")]) ? last[slot.join("|")] : slot[0]);
  let menu: Record<string, boolean> = $state({});

  // 3D image plane import: hidden PNG/JPEG/WebP file picker driven from the 3D
  // viewer's floating toolbar; selects the created mesh on success.
  let imageInput = $state<HTMLInputElement | undefined>(undefined);
  let importing = $state(false);
  let importError = $state("");
  let importSeq = 0;
  let destroyed = false;

  $effect(() => {
    void spec.source;
    void doc.generation;
    importError = "";
  });

  // A component's states show on the canvas (StatesBar; machines.md §6).
  const stopMachines = machines.use();
  onDestroy(() => {
    destroyed = true;
    importSeq++;
    stopMachines();
  });

  function pick(tool: string, slot?: string[]) {
    if (slot) menu[slot.join("|")] = false;
    doc.setTool(tool as Tool);
  }

  function openImagePicker() {
    if (importing || !composition) return;
    importError = "";
    imageInput?.click();
  }

  async function onImportImageFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file || importing || !composition) return;
    const targetComposition = composition.id;
    const targetPanel = panel;
    const seq = ++importSeq;
    importing = true;
    importError = "";
    try {
      const nodeId = await importImagePlane(targetComposition, file);
      if (!nodeId) throw new Error("Image import did not return a node id.");
      const item = targetPanel ? { node: nodeId, panel: targetPanel } : { node: nodeId };
      const sel = await doc.command<{ ok: boolean; error?: string }>({
        op: "select",
        items_json: JSON.stringify([item]),
        mode: "replace",
      });
      if (!sel?.ok) throw new Error(sel?.error ?? "Could not select the imported image.");
    } catch (err) {
      if (!destroyed && seq === importSeq) {
        const msg = err instanceof Error ? err.message : String(err);
        importError = msg.trim() || "Could not import image.";
      }
    } finally {
      if (!destroyed && seq === importSeq) importing = false;
    }
  }
</script>

{#if timeline}
  <TimelinePanel {panel} />
{/if}

{#if shown}
  <StatesBar />
{/if}

{#if is3d && importError}
  <div class="import-error canvas-ui" role="alert" data-import-image-error>
    <TriangleAlert size={14} strokeWidth={1.75} aria-hidden="true" />
    <span class="import-error-text">{importError}</span>
    <IconButton icon={X} label="Dismiss import error" onclick={() => (importError = "")} />
  </div>
{/if}

{#if shown || is3d}
  <div class="toolbar canvas-ui" role="toolbar" aria-label={is3d && !shown ? "3D viewer tools" : "Tools"} data-toolbar={is3d ? "3d" : "2d"}>
    {#if shown}
      {#each slots as slot (slot.join("|"))}
        {#if slot.length === 1}
          {@const t = TOOLS[slot[0]]}
          <button class="ui-icon-button is-tool tool" aria-pressed={doc.tool === slot[0]} title={title(slot[0])} aria-label={t.label} onclick={() => pick(slot[0])}>
            <t.icon size={18} strokeWidth={1.75} />
          </button>
        {:else}
          {@const id = current(slot)}
          {@const t = TOOLS[id]}
          <div class="group">
            <button class="ui-icon-button is-tool tool" aria-pressed={doc.tool === id} title={title(id)} aria-label={t.label} onclick={() => pick(id)}>
              <t.icon size={18} strokeWidth={1.75} />
            </button>
            <DropdownMenu.Root bind:open={() => menu[slot.join("|")] ?? false, (v) => (menu[slot.join("|")] = v)}>
              <DropdownMenu.Trigger class="ui-icon-button is-tool-menu" title="Shape tools" aria-label="Shape tools">
                <ChevronDown size={12} strokeWidth={1.75} />
              </DropdownMenu.Trigger>
              <DropdownMenu.Portal>
                <DropdownMenu.Content class="ui-menu" side="top" sideOffset={8} align="start">
                  {#each slot as s (s)}
                    {@const m = TOOLS[s]}
                    <DropdownMenu.Item class="ui-menu-item" onSelect={() => pick(s, slot)}>
                      <span class="ui-menu-check">{#if doc.tool === s}<Check size={14} strokeWidth={1.75} />{/if}</span>
                      <m.icon size={14} strokeWidth={1.75} />
                      <span>{m.label}</span>
                      <span class="ui-hint">{keyOf[s] ?? ""}</span>
                    </DropdownMenu.Item>
                  {/each}
                </DropdownMenu.Content>
              </DropdownMenu.Portal>
            </DropdownMenu.Root>
          </div>
        {/if}
      {/each}
    {/if}
    {#if is3d}
      {#if shown && slots.length}<span class="toolbar-sep" aria-hidden="true"></span>{/if}
      <input
        bind:this={imageInput}
        type="file"
        accept="image/png,image/jpeg,image/webp,.png,.jpg,.jpeg,.webp"
        hidden
        tabindex="-1"
        aria-hidden="true"
        data-import-image-input
        onchange={onImportImageFile}
      />
      <Button
        class="import-image"
        data-action="import-image"
        disabled={importing}
        onclick={openImagePicker}
        title="Import a PNG, JPEG, or WebP image into this 3D scene"
      >
        {#if importing}
          <LoaderCircle size={16} strokeWidth={1.75} class="spin" aria-hidden="true" />Importing…
        {:else}
          <ImagePlus size={16} strokeWidth={1.75} aria-hidden="true" />Import image
        {/if}
      </Button>
    {/if}
  </div>
{/if}

<style>
  /* The floating tool palette: the tool buttons (`.ui-icon-button.is-tool`,
     36 px, larger than a panel's) on a raised bar with the composer's radius. */
  .toolbar {
    position: absolute;
    left: 50%;
    bottom: 16px;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 6px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-xl);
    background: var(--raised);
    box-shadow: var(--menu-shadow);
    user-select: none;
  }
  .group {
    display: flex;
    align-items: center;
  }
  .toolbar-sep {
    width: 1px;
    height: 20px;
    margin: 0 2px;
    background: var(--border-raised);
  }
  .toolbar :global(.import-image) {
    height: 36px;
    min-height: 36px;
    padding: 0 12px;
    gap: 6px;
    border-radius: var(--radius-lg);
    font-weight: 500;
  }
  .import-error {
    position: absolute;
    left: 50%;
    bottom: 68px;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: min(380px, calc(100% - 32px));
    padding: 6px 8px 6px 10px;
    border: 1px solid color-mix(in srgb, var(--danger) 45%, var(--border-strong));
    border-radius: var(--radius-lg);
    background: var(--raised);
    color: var(--danger);
    box-shadow: var(--menu-shadow);
    font-size: var(--text-md);
    line-height: 1.4;
  }
  .import-error > :global(svg) {
    flex: none;
  }
  .import-error-text {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .toolbar :global(.spin) {
    animation: iron-import-spin 900ms linear infinite;
  }
  @keyframes iron-import-spin {
    to { transform: rotate(360deg); }
  }
</style>
