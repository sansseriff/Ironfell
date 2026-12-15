<script lang="ts">
  // The Model view is the agent panel (plans/specs/native-agents.md); its spec is unused.
  import type { ViewSpec } from '../views';
  import AgentPanel from '../../agent/AgentPanel.svelte';

  let {}: { spec: ViewSpec } = $props();
</script>

<section class="html-view model-view">
  <AgentPanel />
</section>

<style>
  .model-view { padding: 0 !important; gap: 0 !important; }
</style>
