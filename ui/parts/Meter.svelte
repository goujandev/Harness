<script lang="ts">
  /* Cost, and how full the context is, shown as the holes of a belt. */
  import { app, base, money } from '../lib/app.svelte';
  let open = $state(false), root: HTMLElement;
  const max = $derived(app.model ? Math.min(app.model.context, app.settings.compact_at) : 1);
  const used = $derived(app.chat?.context ?? 0), pct = $derived(Math.min(100, (used / max) * 100)), holes = $derived(used ? Math.max(1, Math.round(pct / 12.5)) : 0);
  const cost = $derived(money(app.chat?.cost ?? 0)), sum = (f: (c: { folder: string }) => boolean) => money(app.chats.filter(f).reduce((t, c) => t + c.cost, 0));
</script>
<svelte:window onpointerdown={(e) => open && !root.contains(e.target as Node) && (open = false)} />
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="meter" bind:this={root} onkeydown={(e) => { if (open && e.key === 'Escape') { open = false; e.stopPropagation(); } }}>
  <button aria-expanded={open} aria-label="Cost {cost}, context {Math.round(pct)}% full" onclick={() => (open = !open)}>
    <span class="cost">{#key cost}<b>{cost}</b>{/key}</span><span class="belt">{#each { length: 8 } as _, i}<i class={[i < holes && 'full']}></i>{/each}</span>
  </button>
  {#if open}<dl><dt>This chat</dt><dd>{cost}</dd><dt>{app.folder ? base(app.folder) : ''}</dt><dd>{sum((c) => c.folder === app.folder)}</dd><dt>All chats</dt><dd>{sum(() => true)}</dd>
    <dt class="gap">Context</dt><dd class="gap">{used.toLocaleString()} of {max.toLocaleString()} tokens</dd><p>Costs include subagents. Stopped replies are estimated. When the belt is full, older messages are summarised.</p></dl>{/if}
</div>
<style>
  .meter { position: relative; } button { display: flex; align-items: center; gap: 9px; height: 28px; padding: 0 10px; border: 0; border-radius: var(--r2); background: var(--raised); } button:hover, button[aria-expanded='true'] { background: var(--line); }
  .cost { display: block; height: 20px; overflow: hidden; font: 700 15px/20px var(--display); font-variant-numeric: tabular-nums; } b { display: block; font-weight: inherit; animation: roll var(--slow) var(--ease); } @keyframes roll { from { transform: translateY(12px); opacity: 0; } }
  .belt { display: flex; gap: 3px; padding: 4px 5px; border-radius: 4px; background: var(--accent); } i { width: 4px; height: 4px; border-radius: 50%; background: color-mix(in oklab, var(--accent) 72%, black); } .full { background: var(--ink); }
  dl { position: absolute; z-index: 40; top: calc(100% + 6px); right: 0; display: grid; grid-template-columns: 1fr auto; gap: 6px var(--s5); width: 290px; margin: 0; padding: var(--s4); border: 1px solid var(--line-strong); border-radius: var(--r3); background: var(--raised); box-shadow: 0 12px 32px #0008; } dt { color: var(--muted); } dd { margin: 0; font-weight: 600; text-align: right; font-variant-numeric: tabular-nums; } .gap { margin-top: 6px; } p { grid-column: 1 / -1; margin-top: 4px; color: var(--faint); font-size: var(--t-small); }
</style>
