<script lang="ts">
  // The scopes page (route.ts, plans/specs/scopes.md §10.2): every stored
  // scope, opened by a click. It reads browser storage only; the engine's
  // wasm and the app's code are fetched in the background once the page is
  // idle (warm_engine.ts), and opening a scope swaps to the app in place
  // (`openApp`, main.ts), so they are used as fetched. New, New demo, Duplicate and
  // Export open the app to do it.
  import { onMount } from "svelte";
  import { AlertDialog, Button as BitsButton, DropdownMenu } from "bits-ui";
  import Plus from "@lucide/svelte/icons/plus";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import Upload from "@lucide/svelte/icons/upload";
  import Download from "@lucide/svelte/icons/download";
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Copy from "@lucide/svelte/icons/copy";
  import Trash from "@lucide/svelte/icons/trash-2";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Database from "@lucide/svelte/icons/database";
  import Lock from "@lucide/svelte/icons/lock";
  import Users from "@lucide/svelte/icons/users";
  import LogIn from "@lucide/svelte/icons/log-in";
  import LogOut from "@lucide/svelte/icons/log-out";
  import CircleUser from "@lucide/svelte/icons/circle-user";
  import Button from "./lib/ui/Button.svelte";
  import EmptyState from "./lib/ui/EmptyState.svelte";
  import TextInput from "./lib/ui/TextInput.svelte";
  import { OpfsScopeStorage, type ScopeMeta } from "./runtime/scope_storage";
  import { ScopeLibrary, webLocks } from "./runtime/scopes";
  import { account, signInUrl, signOut, sharedScopes, type SharedScope } from "./runtime/remote_scopes";
  import { importUrl, newScopeUrl, scopeUrl } from "./route";
  import { warmEngine } from "./runtime/warm_engine";
  import WelcomeOverlay from "./agent/WelcomeOverlay.svelte";

  let { openApp }: { openApp: (url: string) => Promise<void> } = $props();

  type Row = ScopeMeta & { bytes: number; busy: boolean };

  const library = new ScopeLibrary(new OpfsScopeStorage(), webLocks());
  let rows: Row[] = $state([]);
  let loaded = $state(false);
  /** Who is signed in. Undefined where there are no accounts. */
  let user: Awaited<ReturnType<typeof account>> = $state();
  let shared: SharedScope[] = $state([]);
  const elsewhere = $derived(shared.filter((s) => !rows.some((r) => r.id === s.id)));
  const orgOf = (id: string) => shared.find((s) => s.id === id);
  let storage: { usage: number; quota: number } | null = $state(null);
  let error = $state("");
  let renaming: string | null = $state(null);
  let draft = $state("");
  let deleting: (Row & { discard: string | null }) | null = $state(null);
  let fileInput: HTMLInputElement | undefined = $state();

  async function refresh() {
    try {
      const list = await library.list();
      rows = await Promise.all(list.map(async (m) => ({ ...m, busy: await library.busy(m.id) })));
      storage = await library.estimate();
    } catch (e) {
      error = String(e);
    }
    loaded = true;
    try {
      user = await account();
      shared = user ? await sharedScopes() : [];
    } catch (e) {
      error = String(e);
    }
  }
  onMount(() => {
    document.title = "Scopes";
    void refresh();
    void warmEngine();
    // Another tab may open, close or change scopes meanwhile.
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  });

  async function act(work: () => Promise<unknown>) {
    error = "";
    try {
      await work();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    await refresh();
  }

  const open = (id: string) => void openApp(scopeUrl(id));
  const create = (kind: "empty" | "demo") => void openApp(newScopeUrl(kind));

  function startRename(r: Row) {
    renaming = r.id;
    draft = r.name;
  }
  function commitRename() {
    const id = renaming;
    renaming = null;
    if (id) void act(() => library.rename(id, draft));
  }

  async function onFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file) await openApp(importUrl(file));
  }

  function bytes(n: number) {
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
    if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
    return `${(n / 1024 / 1024 / 1024).toFixed(1)} GB`;
  }
  function describe(s?: SharedScope) {
    return s?.org ? `${s.org}${s.role === "viewer" ? " · view only" : ""}` : "shared";
  }
  function ago(ms: number) {
    const s = (Date.now() - ms) / 1000;
    if (s < 60) return "just now";
    if (s < 3600) return `${Math.floor(s / 60)} min ago`;
    if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
    return new Date(ms).toLocaleDateString();
  }
</script>

<main class="scopes-page" data-scopes-page data-window-drag>
  <header>
    <div>
      <h1>Scopes</h1>
      <p class="lede">{user ? "Your documents, on this computer and in your account." : "Your documents, kept on this computer."}</p>
    </div>
    <div class="actions">
      <Button variant="outline" onclick={() => fileInput?.click()} data-action="import"><Upload size={14} strokeWidth={1.75} />Import</Button>
      {#if rows.length || elsewhere.length}
        <Button variant="outline" onclick={() => create("demo")} data-action="new-demo"><Sparkles size={14} strokeWidth={1.75} />New demo</Button>
        <Button variant="primary" onclick={() => create("empty")} data-action="new-empty"><Plus size={14} strokeWidth={1.75} />New</Button>
      {/if}
      {#if user === null}
        <Button variant="outline" onclick={() => location.assign(signInUrl())} data-action="sign-in"><LogIn size={14} strokeWidth={1.75} />Sign in</Button>
      {:else if user}
        <DropdownMenu.Root>
          <DropdownMenu.Trigger class="ui-button is-outline" title="Your account" data-account={user.username}><CircleUser size={14} strokeWidth={1.75} />{user.username}</DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content class="ui-menu" sideOffset={4} align="end">
              <DropdownMenu.Item class="ui-menu-item" onSelect={() => location.assign("/account/")}><CircleUser size={14} strokeWidth={1.75} /><span>Account and organisations</span></DropdownMenu.Item>
              <DropdownMenu.Separator class="ui-menu-separator" />
              <DropdownMenu.Item class="ui-menu-item" onSelect={() => act(signOut)} data-action="sign-out"><LogOut size={14} strokeWidth={1.75} /><span>Sign out</span></DropdownMenu.Item>
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
      {/if}
    </div>
  </header>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if loaded && !rows.length && !elsewhere.length}
    <EmptyState icon={Database} title="No scopes yet" class="empty">
      A scope is one document, with its drawings, models and chats.
      {#snippet actions()}
        <Button variant="primary" onclick={() => create("empty")} data-action="new-empty"><Plus size={14} strokeWidth={1.75} />New scope</Button>
        <Button variant="outline" onclick={() => create("demo")} data-action="new-demo"><Sparkles size={14} strokeWidth={1.75} />Start from the demo</Button>
      {/snippet}
    </EmptyState>
  {:else if rows.length}
    <ul class="list" aria-label="Stored scopes">
      {#each rows as r (r.id)}
        <li class="row" data-scope={r.id}>
          {#if renaming === r.id}
            <div class="main">
              <!-- svelte-ignore a11y_autofocus -->
              <TextInput
                class="rename"
                aria-label="Scope name"
                autofocus
                bind:value={draft}
                onkeydown={(e: KeyboardEvent) => {
                  if (e.key === "Enter") commitRename();
                  if (e.key === "Escape") renaming = null;
                }}
                onblur={commitRename}
              />
            </div>
          {:else}
            <BitsButton.Root class="main open" title="Open {r.name}" onclick={() => open(r.id)}>
              <span class="name">{r.name}</span>
              <span class="meta">
                {#if r.remote}<span class="shared"><Users size={12} strokeWidth={1.75} />{describe(orgOf(r.id))}</span> ·{/if}
                {#if r.busy}<span class="busy"><Lock size={12} strokeWidth={1.75} />open in another tab</span> ·{/if}
                {bytes(r.bytes)} · {ago(r.modified)}
              </span>
            </BitsButton.Root>
          {/if}
          <DropdownMenu.Root>
            <DropdownMenu.Trigger class="ui-icon-button large" aria-label="More for {r.name}" title="More">
              <Ellipsis size={16} strokeWidth={1.75} />
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content class="ui-menu" sideOffset={4} align="end">
                <DropdownMenu.Item class="ui-menu-item" onSelect={() => open(r.id)}><FolderOpen size={14} strokeWidth={1.75} /><span>Open</span></DropdownMenu.Item>
                <DropdownMenu.Item class="ui-menu-item" onSelect={() => startRename(r)}><Pencil size={14} strokeWidth={1.75} /><span>Rename</span></DropdownMenu.Item>
                <DropdownMenu.Item class="ui-menu-item" onSelect={() => openApp(scopeUrl(r.id, "duplicate"))}><Copy size={14} strokeWidth={1.75} /><span>Duplicate</span></DropdownMenu.Item>
                <DropdownMenu.Item class="ui-menu-item" onSelect={() => openApp(scopeUrl(r.id, "export"))}><Download size={14} strokeWidth={1.75} /><span>Export</span></DropdownMenu.Item>
                <DropdownMenu.Separator class="ui-menu-separator" />
                <DropdownMenu.Item class="ui-menu-item is-danger" disabled={r.busy} onSelect={() => void act(async () => { deleting = { ...r, discard: await library.pendingDiscard(r.id) }; })}><Trash size={14} strokeWidth={1.75} /><span>Delete…</span></DropdownMenu.Item>
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        </li>
      {/each}
    </ul>
  {/if}

  {#if elsewhere.length}
    <h2>In your account</h2>
    <ul class="list" aria-label="Shared scopes" data-shared-scopes>
      {#each elsewhere as s (s.id)}
        <li class="row" data-shared-scope={s.id}>
          <BitsButton.Root class="main open" title="Open {s.name}" onclick={() => open(s.id)}>
            <span class="name">{s.name}</span>
            <span class="meta"><span class="shared"><Users size={12} strokeWidth={1.75} />{describe(s)}</span> · {ago(Date.parse(s.updated_at))}</span>
          </BitsButton.Root>
        </li>
      {/each}
    </ul>
  {/if}

  {#if storage && rows.length}
    <p class="storage">{bytes(storage.usage)} used of {bytes(storage.quota)} available</p>
  {/if}
  <input type="file" accept=".iron,.json,application/json" bind:this={fileInput} hidden onchange={onFile} />
</main>

<AlertDialog.Root open={!!deleting} onOpenChange={(o) => { if (!o) deleting = null; }}>
  <AlertDialog.Portal>
    <AlertDialog.Overlay class="ui-dialog-overlay" />
    <AlertDialog.Content class="ui-dialog">
      <AlertDialog.Title class="ui-dialog-title">Delete “{deleting?.name}”?</AlertDialog.Title>
      <div class="ui-dialog-body">
        <AlertDialog.Description class="ui-dialog-description">{#if deleting?.discard}This removes the local copy and permanently discards its unconfirmed edits. This does not delete the shared room.{:else}Its document and history are removed from this browser.{/if} This cannot be undone.</AlertDialog.Description>
      </div>
      <div class="ui-dialog-actions">
        <AlertDialog.Cancel class="ui-button is-outline">Cancel</AlertDialog.Cancel>
        <AlertDialog.Action
          class="ui-button is-danger is-outline"
          data-action="confirm-delete"
          onclick={() => {
            const r = deleting;
            deleting = null;
            if (r) void act(() => library.remove(r.id, r.discard));
          }}>{deleting?.discard ? "Discard edits and delete" : "Delete"}</AlertDialog.Action
        >
      </div>
    </AlertDialog.Content>
  </AlertDialog.Portal>
</AlertDialog.Root>

<WelcomeOverlay />

<style>
  .scopes-page {
    box-sizing: border-box;
    height: 100vh;
    overflow: auto;
    width: min(100%, 736px);
    margin: 0 auto;
    padding: clamp(56px, 11vh, 112px) 24px 40px;
    color: var(--fg);
    font-size: var(--text-lg);
  }
  :global(body:has(.scopes-page)) {
    background: var(--bg);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    margin-bottom: 28px;
  }
  h1 {
    margin: 0;
    font-size: var(--text-2xl);
    line-height: 1.25;
    font-weight: 600;
    letter-spacing: -0.022em;
  }
  .lede { margin: 4px 0 0; color: var(--fg-muted); font-size: 14px; line-height: 1.5; }
  .actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .error {
    margin: 0 0 12px;
    color: var(--danger);
  }
  .scopes-page :global(.empty) {
    padding-block: 72px;
    border-top: 1px solid var(--border);
  }
  .list {
    margin: 0;
    padding: 0;
    border-block: 1px solid var(--border);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    border-top: 1px solid var(--border);
    transition: background-color 120ms ease;
  }
  .row:first-child {
    border-top: none;
  }
  /* The highlight reaches past the text, which lines up with the page. */
  .row:hover {
    background: var(--hover);
    box-shadow: -8px 0 var(--hover), 8px 0 var(--hover);
  }
  .row :global(.main) {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 12px 0;
  }
  .row :global(.open) {
    border: none;
    background: transparent;
    color: var(--fg);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row :global(.rename) {
    width: 100%;
    font-size: var(--text-lg);
    font-weight: 600;
  }
  .name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-lg);
    font-weight: 500;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .busy {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--warning);
  }
  .shared {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  h2 {
    margin: 0 0 8px;
    font-size: var(--text-lg);
    font-weight: 600;
  }
  .list + h2 { margin-top: 32px; }
  .storage {
    margin: 14px 0 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
</style>
