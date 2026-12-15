<script lang="ts">
  import type { ViewSpec } from '../views';
  import AgentPanel from '../../agent/AgentPanel.svelte';

  let _props: { spec: ViewSpec } = $props();
  void _props;
</script>

<section class="html-view model-view">
  <AgentPanel />
</section>

<style>
  .model-view { padding: 0 !important; gap: 0 !important; }
</style>
