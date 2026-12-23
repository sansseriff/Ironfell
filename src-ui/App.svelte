<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import Workspace from "./views/Workspace.svelte";
  import BackendWarning from "./lib/BackendWarning.svelte";
  import ConvertDialog from "./lib/ConvertDialog.svelte";
  import LinkPopover from "./lib/LinkPopover.svelte";
  import { controllerManager } from "./controller-manager.svelte";
  import CanvasMenu from "./lib/CanvasMenu.svelte";
  import WelcomeOverlay from "./agent/WelcomeOverlay.svelte";
  import { isNativeHost } from "./runtime/native_host";
  import { agentClient } from "./agent/client.svelte";
  import ProblemDialog from "./lib/ui/ProblemDialog.svelte";
  import { scopesUrl } from "./route";

  let canvasEl: HTMLCanvasElement;

  const agentsEnabled = isNativeHost() || new URLSearchParams(location.search).has('agents');

  $effect(() => {
    if (!agentsEnabled) return;
    agentClient().setDocumentId(controllerManager.docClient.scope.current?.id);
  });

  // With no document behind the dialog there is nothing to edit: go to the list.
  const leaveFailedOpen = () => {
    if (!controllerManager.docClient.scope.current) location.replace(scopesUrl());
  };

  onMount(() => {
    controllerManager.boot(canvasEl);
    if (agentsEnabled) {
      agentClient();
    }
  });

  onDestroy(() => {
    controllerManager.dispose();
  });
</script>

<!-- One canvas under a dock of views (src-ui/views): every tab or split is a
     view onto a composition, drawn by the canvas, by HTML, or both. -->

<div class="stage">
  <!-- The one canvas: full window, never resized during pane drags -->
  <canvas
    bind:this={canvasEl}
    id="engine-canvas"
    tabindex="0"
  ></canvas>

  <!-- HTML UI layer floats above; only interactive elements re-enable pointer events -->
  <div class="ui-layer">
    <Workspace />
  </div>

  <ConvertDialog />
  <LinkPopover />
  <CanvasMenu />
  <WelcomeOverlay />

  <ProblemDialog bind:problem={controllerManager.docClient.openProblem} title="This document did not open" onClose={leaveFailedOpen} />

  <BackendWarning
    backend={controllerManager.showBackendWarning}
    onDismiss={() => controllerManager.dismissBackendWarning()}
  />

  {#if controllerManager.loadingInProgress}
    <div class="loading">
      <div class="spinner"></div>
      <p>Loading...</p>
    </div>
  {/if}
</div>

<style>
  .stage {
    position: fixed;
    inset: 0;
    overflow: hidden;
  }

  #engine-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    z-index: 0;
  }

  #engine-canvas:focus {
    outline: none;
  }

  .ui-layer {
    position: absolute;
    inset: 0;
    z-index: 1;
    /* Input falls through to the canvas except where children opt back in */
    pointer-events: none;

  }



  .loading {
    position: absolute;
    inset: 0;
    z-index: 10;
    background-color: var(--overlay);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    font-size: var(--text-lg);
    color: var(--fg-muted);
    pointer-events: none;
  }
</style>
