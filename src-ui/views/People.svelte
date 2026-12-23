<script lang="ts">
  // Who else is in this document, and Share (scopes.md §6): at the right of
  // the top-right tab bar. An avatar per person here now, ringed in their
  // cursor's colour; click one to follow their view, again (or Esc) to stop.
  import type { DockviewApi, DockviewGroupPanel } from "dockview-core";
  import { DropdownMenu, Popover } from "bits-ui";
  import Check from "@lucide/svelte/icons/check";
  import Link from "@lucide/svelte/icons/link";
  import Avatar from "../lib/ui/Avatar.svelte";
  import Button from "../lib/ui/Button.svelte";
  import Select from "../lib/ui/Select.svelte";
  import { controllerManager } from "../controller-manager.svelte";
  import { peopleIn, sharedScopes, signInUrl, writableOrgs, type Org, type Person, type SharedScope } from "../runtime/remote_scopes";
  import { signedIn } from "../runtime/session.svelte";
  import { scopeUrl } from "../route";
  import { atTop } from "./top_group.svelte";

  let { api, group }: { api: DockviewApi; group: DockviewGroupPanel } = $props();
  const top = atTop(() => api, () => group, "right");
  const doc = controllerManager.docClient;
  const SHOWN = 4;

  let known: Record<number, Person | null> = $state({});
  let knownIn = "";
  let open = $state(false);
  let busy = $state(false);
  let error = $state("");
  let copied = $state(false);
  let orgs: Org[] = $state([]);
  let org = $state("");
  /** The open document as the server lists it: null when it does not, and
   *  undefined until it answers. */
  let shared: SharedScope | null | undefined = $state();

  const current = $derived(doc.scope.current);
  const remote = $derived(!!current?.remote);
  const clients = $derived(doc.peers.clients);
  const personal = $derived(!!orgs.find((o) => o.id === shared?.org_id)?.personal);
  // A document of this computer needs an account to go to. A site without
  // accounts has nowhere to share.
  const sharable = $derived(!!current && (remote || (signedIn.user !== undefined && !doc.scope.readOnly)));

  // Presence names connections by number; the server knows whose they are.
  $effect(() => {
    const id = current?.id;
    if (!id || !top.shown) return;
    if (knownIn !== id) { known = {}; knownIn = id; }
    if (!clients.some((c) => !(c in known))) return;
    const asked = clients;
    void peopleIn(id).catch(() => []).then((list) => {
      if (knownIn !== id) return;
      known = { ...Object.fromEntries(asked.map((c) => [c, null])), ...known, ...Object.fromEntries(list.map((p) => [p.client, p])) };
    });
  });
  const nameOf = (c: number) => known[c]?.name || known[c]?.username || `Guest ${c}`;
  /** `color` in engine/rooms.rs. */
  const colorOf = (c: number) => `hsl(${(c * 137.508) % 360} 80% 50%)`;
  const follow = (c: number) => void doc.command({ op: "follow_peer", client: doc.peers.following === c ? 0 : c });

  async function opened(now: boolean) {
    error = "";
    copied = false;
    if (!now) return;
    shared = undefined;
    await signedIn.refresh();
    if (!signedIn.user) return;
    try {
      orgs = await writableOrgs();
      if (remote) await look();
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    if (!orgs.some((o) => o.id === org)) org = (orgs.find((o) => !o.personal) ?? orgs[0])?.id ?? "";
  }

  async function look() {
    const id = current?.id;
    shared = (await sharedScopes()).find((s) => s.id === id) ?? null;
  }

  async function act(work: () => Promise<unknown>) {
    busy = true;
    error = "";
    try { await work(); } catch (e) { error = e instanceof Error ? e.message : String(e); }
    busy = false;
  }
  const share = () => act(async () => {
    const { id, version } = await doc.scopes!.remote().publish(org || undefined);
    await doc.scopes!.remote().join(id, version);
    await look();
  });
  const copyLink = () => act(async () => {
    await navigator.clipboard.writeText(new URL(scopeUrl(current!.id), location.href).href);
    copied = true;
  });
</script>

{#snippet person(c: number)}
  {@const on = doc.peers.following === c}
  <button class="person" aria-pressed={on} aria-label="{on ? 'Stop following' : 'Follow'} {nameOf(c)}" title={on ? `Following ${nameOf(c)}. Click or press Esc to stop` : `${nameOf(c)}. Click to follow`} data-presence-peer={c} data-following={on} onclick={() => follow(c)}>
    <Avatar name={nameOf(c)} color={colorOf(c)} {on} />
  </button>
{/snippet}

{#if top.shown && doc.scopes}
  <div class="people">
    {#if clients.length}
      <div class="here" role="group" aria-label="Here now" data-presence-peers>
        {#each clients.slice(0, SHOWN) as c (c)}{@render person(c)}{/each}
        {#if clients.length > SHOWN}
          <DropdownMenu.Root>
            <DropdownMenu.Trigger class="ui-button is-small more" aria-label="{clients.length - SHOWN} more people">+{clients.length - SHOWN}</DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content class="ui-menu" align="end" sideOffset={4}>
                {#each clients.slice(SHOWN) as c (c)}
                  <DropdownMenu.Item class="ui-menu-item" onSelect={() => follow(c)}><Avatar name={nameOf(c)} color={colorOf(c)} size={18} /><span>{nameOf(c)}</span>{#if doc.peers.following === c}<span class="ui-hint">following</span>{/if}</DropdownMenu.Item>
                {/each}
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        {/if}
      </div>
    {/if}
    {#if sharable}
      <Popover.Root bind:open onOpenChange={opened}>
        <Popover.Trigger class="ui-button is-small is-primary" data-share-menu>Share</Popover.Trigger>
        <Popover.Portal>
          <Popover.Content class="ui-popover" side="bottom" align="end" sideOffset={6} aria-label="Share" data-scope-sharing>
            <div class="ui-popover-body share">
              {#if remote}
                <p>{#if !signedIn.user}Sign in to see who can open this document.{:else if shared === undefined}Checking who can open this document…{:else if shared === null}You can no longer open this document on the server.{:else if personal || shared.org === signedIn.user.username}Only you can open this document, on any computer you sign in to.{:else}Everyone in <strong>{shared.org}</strong> can open this document.{/if}</p>
                {#if shared?.role === "viewer"}<p class="muted">You can view it and follow others, and not edit it.</p>{/if}
                <Button variant="primary" block disabled={busy} onclick={copyLink} data-action="copy-link">{#if copied}<Check size={14} strokeWidth={1.75} />Copied{:else}<Link size={14} strokeWidth={1.75} />Copy link{/if}</Button>
              {:else if signedIn.user}
                <p>This document is only on this computer. Share it to edit together, or to open it elsewhere.</p>
                {#if orgs.length > 1}
                  <Select label="Who can open it" value={org} items={orgs.map((o) => ({ value: o.id, label: o.personal ? "Only me" : `Everyone in ${o.name}` }))} disabled={busy} onChange={(v) => (org = v)} class="share-org" />
                {:else}
                  <p class="muted">Only you will be able to open it. To work with others, join or make an organisation on <a href="/account/">your account page</a>.</p>
                {/if}
                <Button variant="primary" block disabled={busy || !orgs.length} onclick={share} data-action="publish">{busy ? "Sharing…" : "Share"}</Button>
              {:else}
                <p>This document is only on this computer. Sign in to share it.</p>
                <Button variant="primary" block onclick={() => location.assign(signInUrl())}>Sign in</Button>
              {/if}
              {#if error}<p class="error" role="alert" data-share-error>{error}</p>{/if}
            </div>
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
    {/if}
  </div>
{/if}

<style>
  .people { display: flex; align-items: center; gap: 8px; height: 100%; padding: 0 4px 0 8px; }
  .here { display: flex; align-items: center; }
  .person { display: inline-flex; padding: 0; border: 0; border-radius: var(--radius-full); background: var(--bg-chrome); cursor: pointer; }
  .person + .person { margin-left: -4px; }
  .person:hover, .person:focus-visible, .person[aria-pressed="true"] { z-index: 1; }
  .here :global(.more) { margin-left: 2px; padding: 0 6px; }
  .share p { margin: 0; line-height: 1.45; }
  .share .muted { color: var(--fg-muted); }
  .share .error { color: var(--danger); }
</style>
