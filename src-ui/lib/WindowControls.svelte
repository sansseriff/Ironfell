<script lang="ts">
  // Windows and Linux: the window has no decorations, so Iron draws its
  // minimize, maximize/restore and close buttons in the top row's right
  // corner, the corner `window_chrome.ts` keeps clear (macOS draws its own
  // traffic lights instead, and this is not mounted there).
  import { onDestroy } from "svelte";
  import Minus from "@lucide/svelte/icons/minus";
  import Square from "@lucide/svelte/icons/square";
  import Copy from "@lucide/svelte/icons/copy";
  import X from "@lucide/svelte/icons/x";
  import { nativeWindow } from "../runtime/window_chrome";

  const win = nativeWindow();
  let maximized = $state(false);
  let stop: (() => void) | null = null;

  async function sync() {
    maximized = win ? await win.isMaximized() : false;
  }
  if (win) {
    void sync();
    void win.onResized(() => void sync()).then((unlisten: () => void) => (stop = unlisten));
  }
  onDestroy(() => stop?.());
</script>

<div class="window-controls" role="group" aria-label="Window">
  <button class="ui-icon-button is-window" aria-label="Minimize" title="Minimize" onclick={() => win?.minimize()}>
    <Minus size={16} strokeWidth={1.5} />
  </button>
  <button class="ui-icon-button is-window" aria-label={maximized ? "Restore" : "Maximize"} title={maximized ? "Restore" : "Maximize"} onclick={() => win?.toggleMaximize()}>
    {#if maximized}<Copy size={13} strokeWidth={1.5} />{:else}<Square size={13} strokeWidth={1.5} />{/if}
  </button>
  <button class="ui-icon-button is-window is-close" aria-label="Close" title="Close" onclick={() => win?.close()}>
    <X size={16} strokeWidth={1.5} />
  </button>
</div>

<style>
  .window-controls {
    position: fixed;
    top: 0;
    right: 0;
    z-index: 1010;
    display: flex;
    width: var(--chrome-right);
    height: var(--panel-header-h);
  }
</style>
