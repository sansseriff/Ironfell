<script lang="ts">
  import { controllerManager } from '../../controller-manager.svelte';
  import type { ViewSpec } from '../views';
  import ChatPanel from '../../chat/ChatPanel.svelte';
  import { panelHistory } from '../../chat/sessions.svelte';
  import AgentPanel from '../../agent/AgentPanel.svelte';
  import { isNativeHost } from '../../runtime/native_host';

  let { spec }: { spec: ViewSpec } = $props();
  const doc = controllerManager.docClient;
  // This panel's chats, saved with the scope (chat/sessions.svelte.ts).
  const history = $derived(panelHistory(`model:${spec.source}`));
  const session = $derived(history.current);
  // Native runs CLI agents through the agent host (plans/specs/native-agents.md);
  // `?agents` tries it from a dev page beside `bun run agent:dev`. NA-5 removes
  // the enclosed chat below.
  const native = isNativeHost() || new URLSearchParams(location.search).has('agents');
</script>

<section class="html-view model-view">
  {#if native}<AgentPanel />{:else}<ChatPanel {session} {history} target="Document and compositions" send={(text, history, turn, live) => doc.ask(text, { history, allowTextReply: true, turnId: turn.id, images: turn.images }, live)} />{/if}
</section>

<style>
  .model-view { padding: 0 !important; gap: 0 !important; }
</style>
