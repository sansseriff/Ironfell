<script lang="ts">
  import { LinkPreview } from "bits-ui";
  import Settings from "@lucide/svelte/icons/settings";
  import Check from "@lucide/svelte/icons/check";
  import AccountButton from "./AccountButton.svelte";
  import SettingsDialog from "./SettingsDialog.svelte";
  import { settings, type Appearance } from "../runtime/settings.svelte";
  import { setAppearance } from "../runtime/theme.svelte";
  import { openSettings } from "../runtime/settings_dialog.svelte";
  import { problems } from "../runtime/problems.svelte";

  let hoverOpen = $state(false);
  const label = $derived(problems.causes ? `Settings: ${problems.causes} ${problems.causes === 1 ? "problem" : "problems"} in this document` : "Settings");

  const appearances: { value: Appearance; label: string }[] = [
    { value: "system", label: "System" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];
</script>

<!-- Click opens the settings dialog; hovering the gear shows the appearance
     choices, which need no label of their own. -->
<div class="global-settings canvas-ui">
  <AccountButton />
  <LinkPreview.Root bind:open={hoverOpen} openDelay={250} closeDelay={150}>
    <LinkPreview.Trigger>
      {#snippet child({ props })}
        <button
          {...props}
          type="button"
          class="ui-icon-button is-nav"
          aria-label={label}
          title={label}
          onclick={() => { hoverOpen = false; openSettings(); }}
        >
          <Settings size={16} strokeWidth={1.75} />
          {#if problems.causes}<span class="problem-dot" aria-hidden="true"></span>{/if}
        </button>
      {/snippet}
    </LinkPreview.Trigger>
    <LinkPreview.Portal>
      <LinkPreview.Content class="ui-menu appearance-menu" side="right" align="end" sideOffset={8}>
        {#each appearances as item (item.value)}
          <button
            type="button"
            class="ui-menu-item"
            aria-pressed={settings.appearance === item.value}
            onclick={() => setAppearance(item.value)}
          >
            <span class="ui-menu-check">{#if settings.appearance === item.value}<Check size={14} strokeWidth={1.75} />{/if}</span>
            <span>{item.label}</span>
          </button>
        {/each}
      </LinkPreview.Content>
    </LinkPreview.Portal>
  </LinkPreview.Root>
</div>
<SettingsDialog />

<style>
  /* You and the app, at the foot of the left view selector. They
     remain reachable even when that group's tabs are hidden or closed. */
  .global-settings { position: absolute; left: 0; bottom: 0; width: 40px; padding: 6px 0; display: flex; flex-direction: column; align-items: center; gap: 4px; box-sizing: border-box; border-right: 1px solid var(--border); background: var(--bg-rail); pointer-events: auto; z-index: 6; }
  .global-settings :global(.is-nav) { position: relative; width: 32px; height: 32px; border-radius: var(--radius-lg); }
  .problem-dot { position: absolute; top: 6px; right: 6px; width: 7px; height: 7px; border-radius: var(--radius-full); background: var(--danger); box-shadow: 0 0 0 2px var(--bg-rail); }
  .global-settings :global(.is-nav:hover), .global-settings :global(.is-nav[aria-expanded="true"]) { background: var(--hover); color: var(--fg); }
  /* Plain buttons, not menu items, so they take the menu's highlight on hover
     and focus themselves. */
  :global(.appearance-menu) { min-width: 140px; }
  :global(.appearance-menu .ui-menu-item) { width: 100%; border: 0; background: none; color: inherit; font: inherit; text-align: left; }
  :global(.appearance-menu .ui-menu-item:hover),
  :global(.appearance-menu .ui-menu-item:focus-visible) { background: var(--hover); }
</style>
