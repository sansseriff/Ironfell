<script lang="ts">
  // A person as their initials in a circle, ringed in the colour their cursor
  // and selection have on the canvas (`color`; none for yourself).
  let { name, color = undefined, on = false, size = 24 }: { name: string; color?: string; on?: boolean; size?: number } = $props();
  const initials = $derived((name.match(/[\p{L}\p{N}]+/gu) ?? ["?"]).slice(0, 2).map((w) => [...w][0]).join("").toUpperCase());
</script>

<span class="avatar" class:on style:--ring={color ?? "transparent"} style:--size="{size}px" aria-hidden="true">{initials}</span>

<style>
  .avatar {
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--size);
    height: var(--size);
    border: 2px solid var(--ring);
    border-radius: var(--radius-full);
    background: color-mix(in srgb, var(--ring) 18%, var(--bg-sunken));
    color: var(--fg);
    font-size: 10px;
    font-weight: 600;
    line-height: 1;
    user-select: none;
  }
  .avatar.on { box-shadow: 0 0 0 2px var(--accent-soft), 0 0 0 1px var(--accent); }
</style>
