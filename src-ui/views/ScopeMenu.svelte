<script lang="ts">
  // The open document, at the left of the top-left tab bar (scopes.md §6):
  // back to all scopes, then its name, whose menu acts on this document. A
  // badge appears only when something needs you: offline, signed out, open
  // in another tab. Other documents are the scopes page's, other people are
  // People.svelte's, and you are AccountButton.svelte's.
  import type { DockviewApi, DockviewGroupPanel } from "dockview-core";
  import { tick } from "svelte";
  import { AlertDialog, DropdownMenu, Popover } from "bits-ui";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Copy from "@lucide/svelte/icons/copy";
  import Download from "@lucide/svelte/icons/download";
  import House from "@lucide/svelte/icons/house";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Plus from "@lucide/svelte/icons/plus";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import Trash from "@lucide/svelte/icons/trash-2";
  import Upload from "@lucide/svelte/icons/upload";
  import { scopesUrl } from "../route";
  import { controllerManager } from "../controller-manager.svelte";
  import Button from "../lib/ui/Button.svelte";
  import IconButton from "../lib/ui/IconButton.svelte";
  import ProblemDialog from "../lib/ui/ProblemDialog.svelte";
  import TextInput from "../lib/ui/TextInput.svelte";
  import { signInUrl } from "../runtime/remote_scopes";
  import { OpfsScopeStorage } from "../runtime/scope_storage";
  import { ScopeLibrary, webLocks } from "../runtime/scopes";
  import { signedIn } from "../runtime/session.svelte";
  import { atTop } from "./top_group.svelte";

  let { api, group }: { api: DockviewApi; group: DockviewGroupPanel } = $props();
  const top = atTop(() => api, () => group, "left");
  const doc = controllerManager.docClient;

  let busy = $state(false);
  let problem = $state("");
  let statusOpen = $state(false);
  let deleting = $state(false);
  let name = $state("");
  /** The scope being renamed: a blur after a switch must not rename another. */
  let renaming: string | null = $state(null);
  let field: HTMLInputElement | HTMLTextAreaElement | undefined = $state();
  let fileInput: HTMLInputElement | undefined = $state();

  const current = $derived(doc.scope.current);
  const room = $derived(doc.scope.room);
  $effect(() => { if (room === "stopped" || room === "cached") void signedIn.refresh(); });

  type Status = { label: string; look: "is-warning" | "is-danger" | ""; action?: { label: string; run: () => void } };
  const status: Status | null = $derived.by(() => {
    const signIn = signedIn.user === null ? { label: "Sign in", run: () => location.assign(signInUrl()) } : undefined;
    switch (room) {
      case "offline": return { label: "Offline", look: "is-warning" };
      case "recovering": return { label: "Reconnecting", look: "is-warning" };
      case "cached": return { label: signIn ? "Signed out" : "Offline copy", look: "is-warning", action: signIn ?? { label: "Reconnect", run: () => void act(() => doc.scopes!.open(current!.id)) } };
      case "stopped": return { label: signIn ? "Signed out" : "Not syncing", look: "is-danger", action: signIn };
    }
    if (!doc.scope.readOnly) return null;
    if (room) return { label: "View only", look: "" };
    return { label: "Read only", look: "is-warning", action: { label: "Edit here instead", run: () => void act(() => doc.scopes!.takeOver()) } };
  });

  async function act(work: () => Promise<unknown>) {
    busy = true;
    statusOpen = false;
    try { await work(); } catch (e) { problem = e instanceof Error ? e.message : String(e); }
    busy = false;
  }

  /** Back to every scope. With edits not sent yet they stay in this browser,
   *  and the browser itself asks before leaving. */
  async function home() {
    busy = true;
    await doc.scopes!.close().catch(() => {});
    location.href = scopesUrl();
    busy = false;
  }

  async function rename() {
    name = current?.name ?? "";
    renaming = current?.id ?? null;
    await tick();
    field?.focus();
    field?.select();
  }
  function commitName() {
    const id = renaming;
    renaming = null;
    if (id && id === current?.id && name.trim() && name.trim() !== current.name) void act(() => doc.scopes!.rename(name));
  }

  async function onFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file) await act(() => doc.openFile(file));
  }

  const remove = () => act(async () => {
    const id = current!.id;
    await doc.scopes!.close();
    await new ScopeLibrary(new OpfsScopeStorage(), webLocks()).remove(id);
    location.href = scopesUrl();
  });
</script>

{#if top.shown}
  <div class="scope" data-room-state={room ?? "local"}>
    {#if !doc.scopes}
      <span class="unsaved" title="This page opened with ?demo, as a benchmark, or without browser storage. Remove demo from the address to keep work between reloads.">Unsaved demo</span>
    {:else}
      <IconButton icon={House} size={16} large label="All scopes" title="Back to all scopes" disabled={busy} onclick={home} data-action="all-scopes" />
      {#if renaming}
        <TextInput
          bind:element={field}
          class="scope-rename"
          aria-label="Scope name"
          bind:value={name}
          onkeydown={(e: KeyboardEvent) => {
            if (e.key === "Enter") commitName();
            if (e.key === "Escape") renaming = null;
            e.stopPropagation();
          }}
          onblur={commitName}
        />
      {:else}
        <DropdownMenu.Root>
          <DropdownMenu.Trigger class="ui-quiet-trigger scope-trigger" title={current?.name} disabled={!current} data-scope-menu>
            <span class="scope-name">{current?.name ?? "…"}</span>
            <ChevronDown size={12} strokeWidth={1.75} />
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content class="ui-menu scope-actions" align="start" sideOffset={4} onCloseAutoFocus={(e: Event) => { if (renaming) e.preventDefault(); }}>
              <DropdownMenu.Item class="ui-menu-item" disabled={busy || doc.scope.readOnly} onSelect={rename} data-action="rename"><Pencil size={14} strokeWidth={1.75} /><span>Rename</span></DropdownMenu.Item>
              <DropdownMenu.Item class="ui-menu-item" disabled={busy} onSelect={() => act(() => doc.scopes!.duplicate())} data-action="duplicate"><Copy size={14} strokeWidth={1.75} /><span>Duplicate</span></DropdownMenu.Item>
              <DropdownMenu.Item class="ui-menu-item" disabled={busy} onSelect={() => act(() => doc.download())} data-action="export"><Download size={14} strokeWidth={1.75} /><span>Export</span></DropdownMenu.Item>
              <DropdownMenu.Separator class="ui-menu-separator" />
              <DropdownMenu.Item class="ui-menu-item" disabled={busy} onSelect={() => act(() => doc.scopes!.create("empty"))} data-action="new-empty"><Plus size={14} strokeWidth={1.75} /><span>New</span></DropdownMenu.Item>
              <DropdownMenu.Item class="ui-menu-item" disabled={busy} onSelect={() => act(() => doc.scopes!.create("demo"))} data-action="new-demo"><Sparkles size={14} strokeWidth={1.75} /><span>New demo</span></DropdownMenu.Item>
              <DropdownMenu.Item class="ui-menu-item" disabled={busy} onSelect={() => fileInput?.click()} data-action="import"><Upload size={14} strokeWidth={1.75} /><span>Import…</span></DropdownMenu.Item>
              {#if !current?.remote}
                <DropdownMenu.Separator class="ui-menu-separator" />
                <DropdownMenu.Item class="ui-menu-item is-danger" disabled={busy || doc.scope.readOnly} onSelect={() => (deleting = true)} data-action="delete"><Trash size={14} strokeWidth={1.75} /><span>Delete…</span></DropdownMenu.Item>
              {/if}
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
      {/if}
      {#if status}
        <Popover.Root bind:open={statusOpen}>
          <Popover.Trigger class="ui-badge {status.look}" data-scope-status>{status.label}</Popover.Trigger>
          <Popover.Portal>
            <Popover.Content class="ui-popover" side="bottom" align="start" sideOffset={6} aria-label={status.label}>
              <div class="ui-popover-body">
                <p class="notice">{doc.scope.notice || (room ? "You can view this document and follow others, and not edit it." : "Changes here are not saved.")}</p>
                {#if status.action}<Button variant="primary" disabled={busy} onclick={status.action.run} data-action="status">{status.action.label}</Button>{/if}
              </div>
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>
      {/if}
      <input type="file" accept=".iron,.json,application/json" bind:this={fileInput} hidden onchange={onFile} />
    {/if}
  </div>
{/if}

<ProblemDialog bind:problem title="That did not work" />
<AlertDialog.Root bind:open={deleting}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="ui-dialog-overlay" />
    <AlertDialog.Content class="ui-dialog">
      <AlertDialog.Title class="ui-dialog-title">Delete “{current?.name}”?</AlertDialog.Title>
      <div class="ui-dialog-body"><AlertDialog.Description class="ui-dialog-description">Its document and history are removed from this browser. This cannot be undone.</AlertDialog.Description></div>
      <div class="ui-dialog-actions">
        <AlertDialog.Cancel class="ui-button is-outline">Cancel</AlertDialog.Cancel>
        <AlertDialog.Action class="ui-button is-danger is-outline" data-action="confirm-delete" onclick={() => { deleting = false; void remove(); }}>Delete</AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<style>
  .scope { flex: none; height: 100%; display: flex; align-items: center; gap: 2px; padding-left: 6px; pointer-events: auto; }
  .scope :global(.scope-trigger) { max-width: 220px; flex-shrink: 0; font-weight: 600; }
  .scope :global(.scope-rename) { width: 180px; height: var(--control-h-sm); min-height: var(--control-h-sm); font-weight: 600; }
  .scope :global(.ui-badge) { flex: none; margin-left: 4px; border: 0; }
  .scope-name { max-width: 180px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .unsaved { padding: 0 8px; color: var(--fg-muted); font-weight: 600; }
  :global(.scope-actions) { min-width: 180px; }
  .notice { margin: 0; line-height: 1.45; }
</style>
