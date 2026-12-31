<script lang="ts" module>
  import type { LucideIcon } from '@lucide/svelte';
  import type { Model } from '../lib/types';
  export interface Choice {
    label: string; hint?: string; on?: boolean; danger?: boolean; icon?: LucideIcon; model?: Model;
    color?: string; disabled?: boolean; divide?: boolean; run: () => void;
  }
</script>
<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import { Check, Search } from '@lucide/svelte';
  import ModelLogo from './ModelLogo.svelte';

  let { items, label, children, up = false, right = false, icon = false, search = '', class: extra = '', disabled = false }:
    { items: Choice[]; label: string; children: Snippet; up?: boolean; right?: boolean; icon?: boolean; search?: string; class?: string; disabled?: boolean } = $props();
  let open = $state(false), anchor: HTMLButtonElement, pop = $state<HTMLElement>(null!), filter = $state('');
  const choices = $derived(items.filter(i => !filter || i.divide || (i.label + ' ' + (i.hint ?? '') + ' ' + (i.model?.remote_id || i.model?.id || '')).toLowerCase().includes(filter.trim().toLowerCase())));
  const selected = $derived(items.find(i => i.on));
  const descriptionId = $props.id();
  const options = () => [...pop.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
  function position() {
    const rect = anchor.getBoundingClientRect();
    const h = pop.offsetHeight, w = pop.offsetWidth;
    const top = up ? rect.top - h - 6 : rect.bottom + 6;
    const left = right ? rect.right - w : rect.left;
    const dy = top < 6 && rect.bottom + h + 6 < innerHeight ? rect.bottom + 6 : top + h > innerHeight - 6 ? rect.top - h - 6 : top;
    pop.style.left = Math.max(8, Math.min(innerWidth - w - 8, left)) + 'px';
    pop.style.top = Math.max(8, Math.min(innerHeight - h - 8, dy)) + 'px';
  }
  async function toggle() {
    if (open) { close(); return; }
    filter = ''; open = true;
    await tick();
    if (!pop) return;
    pop.showPopover();
    position();
    (pop.querySelector<HTMLElement>('input') ?? pop.querySelector<HTMLElement>('[aria-checked=true]') ?? options()[0])?.focus({ preventScroll: true });
    pop.querySelector<HTMLElement>('[aria-checked=true]')?.scrollIntoView({ block: 'nearest' });
  }
  function close(focus = true) {
    if (!open) return;
    open = false;
    pop?.hidePopover();
    if (focus) anchor?.focus({ preventScroll: true });
  }
  $effect(() => {
    if (!open) return;
    const outside = (e: Event) => { if (!anchor.contains(e.target as Node) && !pop.contains(e.target as Node)) close(false); };
    const observer = new ResizeObserver(position);
    observer.observe(pop);
    addEventListener('pointerdown', outside, true); addEventListener('focusin', outside); addEventListener('resize', position);
    return () => { observer.disconnect(); removeEventListener('pointerdown', outside, true); removeEventListener('focusin', outside); removeEventListener('resize', position); };
  });
  function key(e: KeyboardEvent) {
    const all = options(), i = all.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'ArrowDown') all[(i + 1) % all.length]?.focus();
    else if (e.key === 'ArrowUp') all[(i < 0 ? all.length - 1 : (i - 1 + all.length) % all.length)]?.focus();
    else if (e.key === 'Escape') close();
    else if (e.key === 'Enter' && e.target instanceof HTMLInputElement) all[0]?.click();
    else if (e.key === 'Tab') close();
    else return;
    e.preventDefault(); e.stopPropagation();
  }
</script>
<button class={['quiet', 'trigger', extra, { icon }]} type="button" bind:this={anchor} aria-label={label}
  aria-describedby={selected ? descriptionId : undefined}
  title={label} aria-haspopup="menu" aria-expanded={open} {disabled} onclick={toggle}>{@render children()}</button>
{#if selected}<span hidden id={descriptionId}>{[selected.label, selected.hint].filter(Boolean).join(' · ')}</span>{/if}
{#if open}
  <div popover="manual" role="menu" aria-label={label} tabindex="-1" bind:this={pop} onkeydown={key} class={['pop', { wide: search }]}>
    {#if search}<label class="find"><Search size={14} /><input type="search" bind:value={filter} placeholder={search} aria-label={search} /></label>{/if}
    {#if filter && !choices.some(i => !i.divide)}<p class="faint">No matching models</p>{/if}
    {#each choices as item}
      {#if item.divide}<hr />{/if}
      <button type="button" class={['choice', { bad: item.danger }]} role={item.on === undefined ? 'menuitem' : 'menuitemradio'} aria-checked={item.on} disabled={item.disabled}
        onclick={() => { close(); item.run(); }}>
        {#if item.model}<ModelLogo model={item.model} size={18} />
        {:else if item.icon}{const Glyph = $derived(item.icon)}<Glyph size={15} />{:else if item.color}<i style:background={item.color}></i>{/if}
        <span class="grow"><span class="clip">{item.label}</span>{#if item.hint}<small>{item.hint}</small>{/if}</span>
        {#if item.on}<Check size={15} color="var(--accent)" />{/if}
      </button>
    {/each}
  </div>
{/if}
<style>
  .trigger { min-width: 0; }
  .wide { width: min(320px, 85vw); }
  .choice { width: 100%; padding: 7px 10px; display: flex; align-items: center; gap: 10px; text-align: left; min-height: 32px; border-radius: 7px; }
  .choice:hover, .choice:focus-visible { background: var(--hover); }
  .choice[aria-checked=true] { background: var(--accent-soft); }
  .clip { display: block; }
  small { display: block; margin-top: 1px; color: var(--faint); font-size: var(--t-small); }
  hr { border: 0; border-top: 1px solid var(--line); margin: 4px; }
  i { width: 10px; height: 10px; border-radius: 50%; }
  .find { position: sticky; top: -5px; z-index: 1; background: #23292f; display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-bottom: 1px solid var(--line); margin: -2px 0 4px; color: var(--muted); }
  input { min-width: 0; width: 100%; color: var(--text); background: transparent; padding: 0; border: 0; outline: none; }
  p { padding: 6px 10px; }
</style>
