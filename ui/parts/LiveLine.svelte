<script lang="ts">
  /* The one live line. Fixed height: a new thought replaces the last and nothing ever moves. */
  import { app, secs } from '../lib/app.svelte';
  import type { Live } from '../lib/types';
  import Stitch from './Stitch.svelte';
  let { live }: { live: Live } = $props();
  let open = $state(false), text = $state(''), box = $state<HTMLElement>();
  const writing = $derived(live.phase === 'writing');
  const line = $derived(writing ? (live.think_ms > 400 ? `Thought for ${secs(live.think_ms)}` : '') : live.line || 'Thinking');
  $effect(() => {
    if (!open) return;
    const chat = app.chatId;
    const load = async () => { text = (await app.do<string>('live_reasoning', { chat })) ?? ''; requestAnimationFrame(() => box && box.scrollHeight - box.scrollTop - box.clientHeight < 80 && (box.scrollTop = box.scrollHeight)); };
    void load();
    const t = setInterval(load, 400);
    return () => clearInterval(t);
  });
</script>
<button class="line" class:writing aria-expanded={open} onclick={() => (open = !open)} title="Show full reasoning">
  <Stitch still={writing} />
  <span class="slot">{#key line}<span class="clip words">{line}</span>{/key}</span>
</button>
{#if open}<div class="think" bind:this={box}>{text || 'No reasoning yet.'}</div>{/if}
<style>
  .line { display: flex; align-items: center; gap: 10px; width: 100%; height: 28px; padding: 0; border: 0; border-radius: var(--r1); background: none; color: var(--muted); text-align: left; }
  .line:hover { color: var(--text); } .writing { color: var(--faint); }
  .slot { position: relative; flex: 1; height: 20px; overflow: hidden; } .words { position: absolute; inset: 0; animation: swap var(--slow) var(--ease); }
  @keyframes swap { from { opacity: 0; transform: translateY(4px); } }
</style>
