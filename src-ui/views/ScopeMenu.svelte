<script lang="ts">
  // The scope menu (plans/specs/scopes.md §6), at the left of the top-left
  // tab group's header: the open scope's name, editable in place; New,
  // Duplicate, Import, Export; the stored scopes to open or delete; and the
  // storage used. Each action is a `Scopes` call (runtime/scopes.ts), also
  // reachable from the driver as `__iron.scopes.*`.
  import type { DockviewApi, DockviewGroupPanel } from "dockview-core";
  import { onMount } from "svelte";
  import { Button as BitsButton, Popover } from "bits-ui";
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Copy from "@lucide/svelte/icons/copy";
  import Trash from "@lucide/svelte/icons/trash-2";
  import Database from "@lucide/svelte/icons/database";
  import LayoutGrid from "@lucide/svelte/icons/layout-grid";
  import Upload from "@lucide/svelte/icons/upload";
  import CircleUser from "@lucide/svelte/icons/circle-user";
  import LogIn from "@lucide/svelte/icons/log-in";
  import LogOut from "@lucide/svelte/icons/log-out";
  import { scopesUrl } from "../route";
  import { controllerManager } from "../controller-manager.svelte";
  import Button from "../lib/ui/Button.svelte";
  import IconButton from "../lib/ui/IconButton.svelte";
  import Select from "../lib/ui/Select.svelte";
  import TextInput from "../lib/ui/TextInput.svelte";
  import { account, signInUrl, signOut, writableOrgs, type Org } from "../runtime/remote_scopes";
  import type { ScopeMeta } from "../runtime/scope_storage";

  import { dockState } from "./dock_state.svelte";
  let { api, group }: { api: DockviewApi; group: DockviewGroupPanel } = $props();

  const doc = controllerManager.docClient;
  let open = $state(false);
  let shown = $state(false);
  let scopes: (ScopeMeta & { bytes: number })[] = $state([]);
  let storage: { usage: number; quota: number } | null = $state(null);
  let name = $state("");
  /** The scope the name field was filled from: a rename applies only to it,
   *  so a blur after a switch does not rename the scope switched to. */
  let naming: string | null = null;
  let confirming: string | null = $state(null);
  let busy = $state(false);
  let error = $state("");
  let shareError = $state("");
  let joinId = $state("");
  let orgs: Org[] = $state([]);
  /** Who is signed in: null for nobody, undefined where there are no accounts. */
  let user: Awaited<ReturnType<typeof account>> = $state();
  let org = $state("");
  let copied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;
  let fileInput: HTMLInputElement | undefined = $state();

  // One per window: in the leftmost tab bar along the top that is showing
  // (a group with its tab bar hidden passes it on, panel-primitives.md).
  function place() {
    const top = api.groups
      .filter((g) => !g.header.hidden && g.element.getBoundingClientRect().top < 2)
      .sort((a, b) => a.element.getBoundingClientRect().left - b.element.getBoundingClientRect().left);
    shown = top[0]?.id === group.id;
  }
  onMount(() => {
    place();
    const d = api.onDidLayoutChange(place);
    return () => { d.dispose(); if (copyTimer) clearTimeout(copyTimer); };
  });
  $effect(() => {
    void dockState.hidden;
    place();
  });

  const current = $derived(doc.scope.current);
  const room = $derived(doc.scope.room);
  const roomBadge = $derived(room === "live" ? "is-ok" : room === "stopped" ? "is-danger" : "is-warning");
  const canShare = $derived(!!current && !doc.scope.readOnly && !room);
  const shareId = $derived(current?.remote ? current.id : "");

  async function refresh() {
    if (!doc.scopes) return;
    scopes = await doc.scopes.list();
    storage = await doc.scopes.estimate();
    user = await account();
    orgs = await writableOrgs().catch(() => []);
    if (!orgs.some((o) => o.id === org)) org = orgs[0]?.id ?? "";
  }

  async function opened(now: boolean) {
    confirming = null;
    error = "";
    shareError = "";
    copied = false;
    name = current?.name ?? "";
    naming = now ? (current?.id ?? null) : null;
    if (now) await refresh();
  }

  /** Run a menu action: busy while it runs, its error shown in the menu. */
  async function act(work: () => Promise<unknown>, close = true) {
    busy = true;
    error = "";
    shareError = "";
    try {
      await work();
      if (close) open = false;
      else await refresh();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
      confirming = null;
    }
  }

  async function shareAct(work: () => Promise<void>, close = false) {
    busy = true;
    error = shareError = "";
    try {
      await work();
      if (close) open = false;
    } catch (e) {
      shareError = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  function publish() {
    if (!doc.scopes || !canShare || !current) return;
    void shareAct(async () => {
      const { id, version } = await doc.scopes!.remote().publish(org || undefined);
      await doc.scopes!.remote().join(id, version);
      copied = false;
    });
  }

  function join() {
    const id = joinId.trim();
    if (!doc.scopes || !id) return;
    void shareAct(async () => {
      await doc.scopes!.remote().join(id);
      joinId = "";
    }, true);
  }

  async function copyId() {
    if (!shareId) return;
    shareError = "";
    try {
      await navigator.clipboard.writeText(shareId);
      copied = true;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copied = false), 1500);
    } catch (e) {
      shareError = e instanceof Error ? e.message : "Could not copy shareable ID";
    }
  }

  function commitName() {
    if (!doc.scopes || !current || current.id !== naming) return;
    if (name.trim() && name.trim() !== current.name) void act(() => doc.scopes!.rename(name), false);
  }

  async function onFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file) await act(() => doc.openFile(file));
  }

  function remove(id: string) {
    if (confirming !== id) {
      confirming = id;
      return;
    }
    // Deleting the open scope switches to another: close, as other switches do.
    void act(() => doc.scopes!.remove(id), id !== current?.id ? false : true);
  }

  const bytes = (n: number) => (n < 1024 ? `${n} B` : n < 1024 * 1024 ? `${(n / 1024).toFixed(0)} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`);
  function ago(ms: number) {
    const s = (Date.now() - ms) / 1000;
    if (s < 60) return "just now";
    if (s < 3600) return `${Math.floor(s / 60)} min ago`;
    if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
    return new Date(ms).toLocaleDateString();
  }
</script>

<div class="scope" class:hidden={!shown}>
  {#if shown}
    <Popover.Root bind:open onOpenChange={opened}>
      <Popover.Trigger class="ui-quiet-trigger scope-trigger" title="Scopes: open, new, share, import, export" data-scope-menu>
        <Database size={14} strokeWidth={1.75} />
        <span class="scope-name">{doc.scopes ? (current?.name ?? "…") : "Unsaved demo"}</span>
        {#if room}<span class="ui-badge {roomBadge}" data-room-state={room}>{room}</span>{:else if doc.scope.readOnly}<span class="ui-badge">read-only</span>{/if}
        <ChevronDown size={12} strokeWidth={1.75} />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content class="ui-popover scope-popover" side="bottom" align="start" sideOffset={4} aria-label="Scopes">
          {#if !doc.scopes}
            <div class="body">
              <p>This page is not saved: it opened with <code>?demo</code> (or as a benchmark, or without browser storage).</p>
              <p class="hint">Remove <code>demo</code> from the address to keep work between reloads.</p>
            </div>
          {:else}
            <div class="body">
              <Button
                variant="outline"
                small
                class="all-scopes"
                data-action="all-scopes"
                disabled={busy}
                title="Close this scope and go to the scopes page"
                onclick={() => act(async () => {
                  await doc.scopes!.close();
                  location.href = scopesUrl();
                })}><LayoutGrid size={14} strokeWidth={1.75} />All scopes</Button
              >
              <TextInput
                class="name"
                aria-label="Scope name"
                bind:value={name}
                disabled={!current || doc.scope.readOnly}
                onkeydown={(e: KeyboardEvent) => {
                  if (e.key === "Enter") commitName();
                  if (e.key === "Escape") name = current?.name ?? "";
                }}
                onblur={commitName}
              />
              {#if doc.scope.notice}
                <p class="notice">{doc.scope.notice}</p>
              {/if}
              {#if room && user === null}
                <Button variant="primary" class="take-over" onclick={() => location.assign(signInUrl())}><LogIn size={14} strokeWidth={1.75} />Sign in to sync</Button>
              {:else if room === "cached" && current}
                <Button variant="primary" class="take-over" disabled={busy} onclick={() => act(() => doc.scopes!.open(current!.id))}>Reconnect</Button>
              {:else if doc.scope.readOnly && !room}
                <Button variant="primary" class="take-over" disabled={busy} onclick={() => act(() => doc.scopes!.takeOver())}>Open here instead</Button>
              {/if}
              <div class="actions">
                <Button variant="outline" small disabled={busy} onclick={() => act(() => doc.scopes!.create("empty"))} data-action="new-empty">New</Button>
                <Button variant="outline" small disabled={busy} onclick={() => act(() => doc.scopes!.create("demo"))} data-action="new-demo">New demo</Button>
                <Button variant="outline" small disabled={busy || !current} onclick={() => act(() => doc.scopes!.duplicate())} data-action="duplicate">Duplicate</Button>
                <Button variant="outline" small disabled={busy} onclick={() => fileInput?.click()} data-action="import">Import…</Button>
                <Button variant="outline" small disabled={busy || !current} onclick={() => act(() => doc.download())} data-action="export">Export</Button>
              </div>
              <input type="file" accept=".iron,.json,application/json" bind:this={fileInput} hidden onchange={onFile} />
              {#if error}<p class="error">{error}</p>{/if}
            </div>
            <section class="share" aria-label="Sharing" data-scope-sharing>
              <div class="share-head">
                <span class="ui-subheading">Sharing</span>
                {#if room}<span class="ui-badge {roomBadge}" data-room-state={room}>{room}</span>{/if}
                <Button variant="outline" small class="publish" disabled={busy || !canShare} onclick={publish} title={canShare ? "Upload this scope and get a shareable ID" : "Open a writable local scope to publish"} data-action="publish"><Upload size={14} strokeWidth={1.75} />Publish</Button>
              </div>
              {#if orgs.length > 1 && canShare}
                <Select label="Share with" value={org} items={orgs.map((o) => ({ value: o.id, label: o.personal ? "Only me" : o.name }))} disabled={busy} onChange={(v) => (org = v)} class="share-org" />
              {/if}
              {#if shareId}
                <div class="share-id-row">
                  <code class="share-id" title={shareId} data-share-id>{shareId}</code>
                  <IconButton icon={copied ? Check : Copy} label={copied ? "Copied shareable ID" : "Copy shareable ID"} onclick={copyId} data-action="copy-share-id" />
                </div>
              {/if}
              <div class="join-row">
                <TextInput class="join-input" aria-label="Shareable scope ID" placeholder="Scope ID to join" bind:value={joinId} disabled={busy} data-join-id onkeydown={(e: KeyboardEvent) => { if (e.key === "Enter" && !busy && joinId.trim()) join(); }} />
                <Button variant="outline" small disabled={busy || !joinId.trim()} onclick={join} title="Open a shared scope by ID" data-action="join">Join</Button>
              </div>
              {#if shareError}<p class="error" role="alert" data-share-error>{shareError}</p>{/if}
            </section>
            <div class="list" role="list" aria-label="Stored scopes">
              {#each scopes as s (s.id)}
                <div class="item" role="listitem" class:current={s.id === current?.id}>
                  <BitsButton.Root class="open" disabled={busy || (s.id === current?.id)} onclick={() => act(() => doc.scopes!.open(s.id))} title={s.id}>
                    <span class="item-name">{s.name}</span>
                    <span class="meta">{bytes(s.bytes)} · {ago(s.modified)}</span>
                  </BitsButton.Root>
                  <!-- One element both ways, so focus stays on it for the second press. -->
                  <BitsButton.Root
                    class="ui-icon-button delete {confirming === s.id ? 'confirming' : ''}"
                    disabled={busy}
                    aria-label={confirming === s.id ? `Delete ${s.name}: cannot be undone` : `Delete ${s.name}`}
                    title={confirming === s.id ? "Click again to delete; this cannot be undone" : "Delete"}
                    onclick={() => remove(s.id)}
                  >
                    {#if confirming === s.id}Delete?{:else}<Trash size={14} strokeWidth={1.75} />{/if}
                  </BitsButton.Root>
                </div>
              {/each}
            </div>
            {#if user}
              <div class="account" data-account={user.username}>
                <span class="account-name" title={user.username}>{user.username}</span>
                <Button variant="outline" small disabled={busy} onclick={() => location.assign("/account/")} title="Your account, organisations and invitations" data-action="account"><CircleUser size={14} strokeWidth={1.75} />Account</Button>
                <Button
                  variant="outline"
                  small
                  disabled={busy}
                  title="Close this scope and sign out. Documents on this computer stay."
                  data-action="sign-out"
                  onclick={() => act(async () => {
                    await doc.scopes!.close();
                    await signOut();
                    location.href = scopesUrl();
                  })}><LogOut size={14} strokeWidth={1.75} />Sign out</Button
                >
              </div>
            {:else if user === null}
              <div class="account">
                <span class="account-name">Not signed in</span>
                <Button variant="outline" small onclick={() => location.assign(signInUrl())} data-action="sign-in"><LogIn size={14} strokeWidth={1.75} />Sign in</Button>
              </div>
            {/if}
            {#if storage}
              <p class="storage">{bytes(storage.usage)} used of {bytes(storage.quota)} available to this site</p>
            {/if}
          {/if}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  {/if}
</div>

<style>
  .scope {
    flex: none;
    height: 100%;
    display: flex;
    align-items: center;
    padding-left: 8px;
    pointer-events: auto;
  }
  .scope.hidden {
    display: none;
  }
  .scope :global(.scope-trigger) {
    max-width: 200px;
    flex-shrink: 0;
    font-weight: 600;
  }
  .scope :global(.scope-trigger > svg:first-child) {
    flex: none;
    color: var(--fg-muted);
  }
  .scope :global(.scope-trigger .ui-badge) { flex: none; }
  .scope-name {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.scope-popover) {
    width: 320px;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: var(--panel-pad);
    border-bottom: 1px solid var(--border);
  }
  .body :global(.name) {
    font-size: var(--text-lg);
    font-weight: 600;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .notice {
    margin: 0;
    color: var(--fg-muted);
  }
  .hint {
    color: var(--fg-muted);
  }
  .error {
    margin: 0;
    color: var(--danger);
  }
  .body :global(.all-scopes),
  .body :global(.take-over) {
    align-self: flex-start;
  }
  .share { display: flex; flex-direction: column; gap: 8px; padding: 12px var(--panel-pad); border-bottom: 1px solid var(--border); }
  .share-head, .join-row { display: flex; align-items: center; gap: 6px; }
  .share-head :global(.publish) { margin-left: auto; }
  .share-id-row { display: flex; align-items: center; gap: 4px; padding-left: 8px; border-radius: var(--radius); background: var(--bg-sunken); }
  .share-id { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; user-select: all; }
  .join-row :global(.join-input) { flex: 1; min-height: var(--control-h-sm); height: var(--control-h-sm); font-family: var(--font-mono); font-size: var(--text-sm); }
  .list {
    max-height: 260px;
    overflow: auto;
    padding: 4px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 4px;
    border-radius: var(--radius);
  }
  .item:hover {
    background: var(--hover);
  }
  .item.current {
    background: var(--accent-soft);
  }
  .item :global(.open) {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 4px 8px;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--fg);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .item :global(.open:disabled) {
    cursor: default;
  }
  .item-name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }
  .meta {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .item :global(.delete) {
    margin-right: 4px;
  }
  .item :global(.delete:hover) {
    color: var(--danger);
  }
  .item :global(.delete.confirming) {
    width: auto;
    padding: 0 8px;
    background: var(--danger);
    color: var(--accent-fg);
    font-size: var(--text-sm);
  }
  .account {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px var(--panel-pad);
    border-top: 1px solid var(--border);
  }
  .account-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-muted);
  }
  .storage {
    margin: 0;
    padding: 8px var(--panel-pad) 10px;
    border-top: 1px solid var(--border);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  code {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }
</style>
