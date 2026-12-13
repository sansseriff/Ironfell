<script lang="ts">
  import Eye from "@lucide/svelte/icons/eye";
  import LocateFixed from "@lucide/svelte/icons/locate-fixed";
  import { controllerManager } from "../../controller-manager.svelte";
  import Button from "../../lib/ui/Button.svelte";

  const doc = controllerManager.docClient;
</script>

{#if doc.peers.clients.length}
  <div class="peers canvas-ui" data-presence-peers>
    {#each doc.peers.clients as client (client)}
      {@const on = doc.peers.following === client}
      <Button small variant="outline" class="peer" aria-pressed={on} data-presence-peer={client} data-following={on}
        title={on ? "Stop following (Esc)" : "Follow this guest’s view"}
        onclick={() => doc.command({ op: "follow_peer", client: on ? 0 : client })}>
        Guest {client}
        {#if on}<LocateFixed size={14} />{:else}<Eye size={14} />{/if}
      </Button>
    {/each}
  </div>
{/if}

<style>
  .peers { position: absolute; left: 8px; bottom: 8px; display: flex; flex-wrap: wrap; gap: 4px; }
  .peers :global(.peer) { background: var(--bg); }
  .peers :global(.peer[aria-pressed="true"]) { border-color: var(--accent); }

</style>
