<script lang="ts">
  // Who you are, at the foot of the left rail above Settings (scopes.md §6):
  // your account and Sign out, or Sign in. Absent on a site without accounts.
  import { onMount } from "svelte";
  import { DropdownMenu } from "bits-ui";
  import CircleUser from "@lucide/svelte/icons/circle-user";
  import LogIn from "@lucide/svelte/icons/log-in";
  import LogOut from "@lucide/svelte/icons/log-out";
  import Avatar from "../lib/ui/Avatar.svelte";
  import ProblemDialog from "../lib/ui/ProblemDialog.svelte";
  import { controllerManager } from "../controller-manager.svelte";
  import { signInUrl, signOut } from "../runtime/remote_scopes";
  import { signedIn } from "../runtime/session.svelte";
  import { scopesUrl } from "../route";

  const doc = controllerManager.docClient;
  let problem = $state("");
  onMount(() => {
    void signedIn.refresh();
    // Signing in or out may have happened in another tab.
    window.addEventListener("focus", signedIn.refresh);
    return () => window.removeEventListener("focus", signedIn.refresh);
  });

  async function leave() {
    try {
      await doc.scopes?.close();
      await signOut();
      location.href = scopesUrl();
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e);
    }
  }
</script>

{#if signedIn.user}
  {@const user = signedIn.user}
  <DropdownMenu.Root>
    <DropdownMenu.Trigger class="account-button" title="Signed in as {user.username}" aria-label="Your account, {user.username}" data-account={user.username}>
      <Avatar name={user.name || user.username} />
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content class="ui-menu" side="right" align="end" sideOffset={8}>
        <DropdownMenu.Group>
          <DropdownMenu.GroupHeading class="ui-menu-heading">{user.name ? `${user.name} · ${user.username}` : user.username}</DropdownMenu.GroupHeading>
          <DropdownMenu.Item class="ui-menu-item" onSelect={() => location.assign("/account/")}><CircleUser size={14} strokeWidth={1.75} /><span>Account and organisations</span></DropdownMenu.Item>
          <DropdownMenu.Item class="ui-menu-item" onSelect={leave} data-action="sign-out"><LogOut size={14} strokeWidth={1.75} /><span>Sign out</span></DropdownMenu.Item>
        </DropdownMenu.Group>
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>
{:else if signedIn.user === null}
  <a class="ui-icon-button is-nav" href={signInUrl()} title="Sign in" aria-label="Sign in" data-action="sign-in"><LogIn size={16} strokeWidth={1.75} /></a>
{/if}
<ProblemDialog bind:problem title="Not signed out" />

<style>
  :global(.account-button) { display: inline-flex; align-items: center; justify-content: center; width: 32px; height: 32px; padding: 0; border: 0; border-radius: var(--radius-lg); background: transparent; cursor: pointer; }
  :global(.account-button:hover), :global(.account-button[data-state="open"]) { background: var(--hover); }
</style>
