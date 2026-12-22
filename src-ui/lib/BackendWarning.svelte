<script lang="ts">
  import { Dialog } from "bits-ui";
  import Button from "./ui/Button.svelte";
  import Disclosure from "./ui/Disclosure.svelte";

  let { backend, onDismiss }: { backend: "WebGPU" | "WebGL2" | null; onDismiss: () => void } = $props();

  const mobile = /android|webos|iphone|ipad|ipod|blackberry|iemobile|opera mini/i.test(navigator.userAgent);
</script>

<Dialog.Root open={!!backend} onOpenChange={(open) => { if (!open) onDismiss(); }}>
  <Dialog.Portal>
    <Dialog.Overlay class="ui-dialog-overlay" />
    <Dialog.Content class="ui-dialog backend-warning">
      <Dialog.Title class="ui-dialog-title">{backend} not available</Dialog.Title>
      <div class="ui-dialog-body">
        <Dialog.Description class="ui-dialog-description">
          {#if backend === "WebGPU"}
            This build needs a WebGPU adapter. Open Ironfell over HTTPS or localhost in a browser with WebGPU enabled.
          {:else}
            The browser could not create a WebGL2 context.
          {/if}
        </Dialog.Description>
        <div>
          <p class="ui-subheading">How to fix this</p>
          <ol>
            <li>Turn on hardware acceleration in the browser's settings.</li>
            <li>Update the browser to its latest version.</li>
            <li>Update the graphics drivers, then restart the browser.</li>
            {#if mobile && backend === "WebGL2"}<li>On mobile, close other tabs: WebGL2 contexts are limited and can be dropped under memory pressure.</li>{/if}
          </ol>
        </div>
        <Disclosure label="More information">
          <ul>
            <li>Check the browser's GPU status page (chrome://gpu, or about:support in Firefox) for a blocklisted or disabled driver.</li>
            {#if backend === "WebGL2"}<li>Confirm WebGL2 on its own at <a href="https://get.webgl.org/webgl2/" target="_blank" rel="noopener noreferrer">get.webgl.org/webgl2</a>.</li>{/if}
            <li>This build runs the renderer in a worker on an OffscreenCanvas; a browser with OffscreenCanvas turned off fails here too.</li>
          </ul>
        </Disclosure>
        <p class="detected">Detected: {mobile ? "mobile" : "desktop"}</p>
      </div>
      <div class="ui-dialog-actions">
        <Dialog.Close>{#snippet child({ props })}<Button variant="primary" {...props}>Dismiss</Button>{/snippet}</Dialog.Close>
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  :global(.ui-dialog.backend-warning) { width: min(480px, calc(100vw - 32px)); }
  ol, ul { margin: 4px 0 0; padding-left: 18px; color: var(--fg); line-height: 1.5; }
  ul { margin-top: 6px; color: var(--fg-muted); font-size: var(--text-sm); }
  li + li { margin-top: 2px; }
  a { color: var(--accent); }
  .detected { margin: 0; color: var(--fg-muted); font-size: var(--text-sm); }
</style>
