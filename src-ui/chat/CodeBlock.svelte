<script lang="ts">
  // A fenced code block: its language, a copy button and the code, which
  // scrolls sideways instead of wrapping.
  import Copy from '@lucide/svelte/icons/copy';
  import Check from '@lucide/svelte/icons/check';
  import IconButton from '../lib/ui/IconButton.svelte';

  let { text, lang = '' }: { text: string; lang?: string } = $props();
  let copied = $state(false);
  /** The code goes on past the right edge: it fades there. */
  let more = $state(false);
  let width = $state(0);
  let pre: HTMLElement | undefined = $state();
  const measure = () => { if (pre) more = pre.scrollWidth - pre.clientWidth - pre.scrollLeft > 2; };
  $effect(() => { void width; void text; measure(); });
  async function copy() {
    try { await navigator.clipboard.writeText(text); } catch { return; /* clipboard unavailable */ }
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<figure>
  <figcaption><span>{lang || 'text'}</span><IconButton icon={copied ? Check : Copy} size={13} label={copied ? 'Copied' : 'Copy code'} onclick={copy} /></figcaption>
  <pre bind:this={pre} bind:clientWidth={width} class:more onscroll={measure}><code>{text}</code></pre>
</figure>

<style>
  figure { margin: 12px 0; border: 1px solid var(--border); border-radius: var(--radius-lg); overflow: hidden; background: var(--bg-sunken); }
  figcaption { display: flex; align-items: center; justify-content: space-between; padding: 4px 6px 0 12px; color: var(--fg-faint); font-size: var(--text-sm); }
  pre { margin: 0; padding: 4px 12px 12px; overflow-x: auto; white-space: pre; font-family: var(--font-mono); font-size: var(--text-md); line-height: 1.55; }
  pre.more { -webkit-mask-image: linear-gradient(to left, transparent, #000 36px); mask-image: linear-gradient(to left, transparent, #000 36px); }
  code { font: inherit; }
</style>
