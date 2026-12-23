<script lang="ts">
  import { Dialog } from "bits-ui";
  import Button from "./ui/Button.svelte";
  import Disclosure from "./ui/Disclosure.svelte";

  let { backend, onDismiss }: { backend: "WebGPU" | null; onDismiss: () => void } = $props();

  const mobile = /android|webos|iphone|ipad|ipod|blackberry|iemobile|opera mini/i.test(navigator.userAgent);
</script>

<Dialog.Root open={!!backend} onOpenChange={(open) => { if (!open) onDismiss(); }}>
  <Dialog.Portal>
    <Dialog.Overlay class="ui-dialog-overlay" />
    <Dialog.Content class="ui-dialog backend-warning">
      <Dialog.Title class="ui-dialog-title">{backend} not available</Dialog.Title>
      <div class="ui-dialog-body">
        <Dialog.Description class="ui-dialog-description">
          This build needs a WebGPU adapter. Open Iron over HTTPS or localhost in a browser with WebGPU enabled.
        </Dialog.Description>
        <div>
          <p class="ui-subheading">How to fix this</p>
          <ol>
            <li>Turn on hardware acceleration in the browser's settings.</li>
            <li>Update the browser to its latest version.</li>
            <li>Update the graphics drivers, then restart the browser.</li>
          </ol>
        </div>
        <Disclosure label="More information">
          <ul>
            <li>Check the browser's GPU status page (chrome://gpu, or about:support in Firefox) for a blocklisted or disabled driver.</li>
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
  .detected { margin: 0; color: var(--fg-muted); font-size: var(--text-sm); }
</style>
