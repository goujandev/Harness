<script lang="ts">
  import { onMount } from 'svelte';
  import { duration, progress } from '../lib/entries';
  import type { Live } from '../lib/types';

  let { live }: { live: Live } = $props();
  let now = $state(Date.now());
  const line = $derived(progress(live));
  const elapsed = $derived(live.since ? Math.max(0, now - live.since) : 0);

  onMount(() => {
    const timer = setInterval(() => now = Date.now(), 1000);
    return () => clearInterval(timer);
  });
</script>

<div class={['line', { waiting: live.asks.length > 0 }]}>
  <i aria-hidden="true"></i>
  <span class="slot" role="status">{#key line}<span class="clip words">{line}</span>{/key}</span>
  {#if elapsed >= 2000}<span class="num" aria-hidden="true">{duration(elapsed)}</span>{/if}
</div>

<style>
  .line { display: flex; align-items: center; gap: 9px; height: 29px; font-size: var(--t-ui); color: var(--muted); }
  i { width: 7px; height: 7px; margin-inline: 3px; flex-shrink: 0; border-radius: 50%; background: var(--accent); animation: pulse 1.8s ease-in-out infinite; }
  .waiting { color: var(--text); }
  .waiting i { animation: none; box-shadow: 0 0 0 4px var(--accent-soft); }
  .slot { min-width: 0; }
  .words { display: block; animation: swap var(--slow) var(--ease); }
  .num { flex: none; color: var(--faint); font-size: var(--t-small); }
  @keyframes swap { from { opacity: 0; transform: translateY(3px); } }
  @keyframes pulse { 50% { opacity: .38; } }
  @media (prefers-reduced-motion: reduce) { i, .words { animation: none; } }
</style>
