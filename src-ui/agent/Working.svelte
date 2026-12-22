<script lang="ts">
  // The line under a running turn: that the agent is at work, and for how long.
  import { duration } from './labels';

  let { text = 'Working', since, quiet = false }: { text?: string; since: number; /** A step above already shows that it is running. */ quiet?: boolean } = $props();
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });
</script>

<p class="working" class:quiet role="status">{#if !quiet}<span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>{/if}<span>{text}</span><span class="time" aria-hidden="true">{duration(now - since)}</span></p>

<style>
  .working { display: flex; align-items: center; gap: 8px; margin: 12px 0; font-size: var(--text-md); color: var(--fg-muted); }
  /* Under a running step, in line with its words. */
  .working.quiet { padding-left: 22px; }
  .dots { display: inline-flex; gap: 3px; width: 14px; justify-content: center; }
  .dots i { width: 3px; height: 3px; border-radius: 50%; background: currentColor; animation: working 1.2s ease-in-out infinite; }
  .dots i:nth-child(2) { animation-delay: 150ms; }
  .dots i:nth-child(3) { animation-delay: 300ms; }
  .time { color: var(--fg-faint); font-variant-numeric: tabular-nums; }
  @keyframes working { 0%, 60%, 100% { opacity: 0.3; } 30% { opacity: 1; } }
</style>
