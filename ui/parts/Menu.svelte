<script lang="ts" module>
  export interface Choice { label: string; hint?: string; on?: boolean; danger?: boolean; run: () => void }
</script>
<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  let { items, label, children, up = false, right = false, icon = false }: { items: Choice[]; label: string; children: Snippet; up?: boolean; right?: boolean; icon?: boolean } = $props();
  let open = $state(false), root: HTMLElement, list = $state<HTMLElement>();
  async function toggle() {
    open = !open;
    if (!open) return;
    await tick();
    (list?.querySelector<HTMLElement>('[aria-checked=true]') ?? list?.querySelector<HTMLElement>('button'))?.focus();
  }
  function key(e: KeyboardEvent) {
    if (!open) return;
    const all = [...list!.querySelectorAll<HTMLElement>('button')], i = all.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') all[(i + 1) % all.length].focus();
    else if (e.key === 'ArrowUp') all[(i - 1 + all.length) % all.length].focus();
    else if (e.key === 'Escape') { open = false; root.querySelector('button')?.focus(); } else return;
    e.preventDefault(); e.stopPropagation();
  }
</script>
<svelte:window onpointerdown={(e) => open && !root.contains(e.target as Node) && (open = false)} />
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="menu" bind:this={root} onkeydown={key} onfocusout={(e) => e.relatedTarget && !root.contains(e.relatedTarget as Node) && (open = false)}>
  <button class="quiet" class:icon aria-haspopup="menu" aria-expanded={open} aria-label={label} title={label} onclick={toggle}>{@render children()}</button>
  {#if open}
    <div class="list" class:up class:right role="menu" bind:this={list}>
      {#each items as it}
        <button role={it.on === undefined ? 'menuitem' : 'menuitemradio'} aria-checked={it.on} class:bad={it.danger} onclick={() => { open = false; it.run(); }}>
          <span class="grow">{it.label}{#if it.hint}<small>{it.hint}</small>{/if}</span>{#if it.on}<Icon name="check" size={14} />{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>
<style>
  .menu { position: relative; }
  .list { position: absolute; z-index: 30; top: calc(100% + 4px); left: 0; min-width: 180px; padding: 4px; border: 1px solid var(--line-strong); border-radius: var(--r2); background: var(--raised); box-shadow: 0 8px 24px #0007; animation: in var(--fast) var(--ease); }
  .list.up { top: auto; bottom: calc(100% + 4px); } .list.right { left: auto; right: 0; }
  .list button { display: flex; align-items: center; gap: var(--s3); width: 100%; min-height: 30px; padding: 5px var(--s2); border: 0; border-radius: var(--r1); background: none; text-align: left; white-space: nowrap; }
  .list button:hover, .list button:focus-visible { background: var(--line); outline: none; }
  small { display: block; color: var(--faint); font-size: var(--t-small); }
  @keyframes in { from { opacity: 0; } }
</style>
