<script lang="ts">
  import { app, money } from '../lib/app.svelte';
  import { priced } from '../lib/models';
  import type { Limit } from '../lib/types';

  const provider = $derived(app.provider);
  const api = $derived(provider?.kind === 'api');
  const u = $derived(app.usage);
  const max = $derived(u?.context_window || app.model?.context || 0);
  const used = $derived(app.chat?.context ?? 0);
  const hasContext = $derived(!app.chatId || used > 0 && !u?.missing_context);
  const configured = $derived(app.model?.context || 0);
  const threshold = $derived(configured ? Math.min(app.settings.compact_at, Math.floor(configured * .75)) : app.settings.compact_at);
  const percent = $derived(max && hasContext ? Math.min(100, used * 100 / max) : null);
  const formatted = $derived(percent === null ? '—' : (percent < 1 && percent > 0 ? '<1' : Math.round(percent)) + '%');
  const hasPrice = $derived(!!app.model && priced(app.model));
  const knownCost = $derived(!!app.chat?.cost || hasPrice && (!app.chatId || u?.known && !u.missing_price && !u.estimated));
  const cost = $derived(knownCost ? money(app.chat?.cost ?? 0) : 'Cost —');
  const sources = $derived(u?.providers?.length
    ? u.providers.map(id => app.settings.providers.find(p => p.id === id)?.name ?? id)
    : [provider?.name]);
  function sum(folder?: string | null) {
    const total = app.chats.filter(c => !folder || c.folder === folder).reduce((n, c) => n + c.cost, 0);
    return total > 0 ? money(total) : '—';
  }
  let now = $state(Date.now()), root: HTMLElement;
  let hover = $state(''), pinned = $state('');
  const showing = $derived(hover || pinned);
  $effect(() => {
    if (!provider || provider.kind === 'api') return;
    const measured = app.limitTimes[provider.id], windows = app.limits[provider.id];
    if (!measured || !windows?.length) return;
    let timer: number | undefined;
    function schedule() {
      const current = Date.now();
      now = current;
      const resets = windows.flatMap(l => l.resets_at && l.resets_at > current ? [l.resets_at] : []);
      const next = Math.min(measured + 60_000, ...resets);
      if (next > current) timer = window.setTimeout(schedule, next - current + 1);
    }
    schedule();
    return () => clearTimeout(timer);
  });
  const limits = $derived((provider && now - app.limitTimes[provider.id] < 60_000 && app.limits[provider.id] || []).filter(l => isValid(l, now)));
  function isValid(l: Limit, time: number) {
    return Number.isFinite(l.remaining_percent) && l.remaining_percent >= 0 && l.remaining_percent <= 100 && (!l.resets_at || l.resets_at > time);
  }
  function reset(ms: number) {
    const day = new Date(ms).toDateString() === new Date(now).toDateString();
    return new Date(ms).toLocaleString(undefined, { ...(day ? {} : { weekday: 'short' }), hour: 'numeric', minute: '2-digit' });
  }
  function peek(view: string) { hover = view; if (!api) void app.refreshLimits(); }
  function pin(view: string) { pinned = pinned === view ? '' : view; }
  function dismiss() { pinned = ''; hover = ''; }
  function position(tip: HTMLElement) {
    const box = root.closest('.box') as HTMLElement;
    const measure = () => {
      const active = root.querySelector('[aria-expanded=true]');
      if (!active) return;
      const bounds = root.getBoundingClientRect(), anchor = active.getBoundingClientRect();
      const send = box.querySelector('.controls .send')?.getBoundingClientRect();
      const target = active.classList.contains('allowance') ? anchor.left + 7 : (anchor.left + anchor.right) / 2;
      const toRight = bounds.right - (send ? Math.min(target, send.left - 4) : target);
      const offset = Math.max(-6, toRight - tip.offsetWidth * .6);
      const space = bounds.top - tip.offsetHeight - 12;
      const gap = box.closest('.pending') ? 9 : Math.min(space, bounds.top - box.getBoundingClientRect().top + 13);
      tip.style.setProperty('--gap', Math.max(9, gap) + 'px');
      tip.style.setProperty('--pin', (toRight - offset) + 'px');
      tip.style.right = offset + 'px';
    };
    const observer = new ResizeObserver(measure);
    observer.observe(tip);
    observer.observe(box);
    observer.observe(root);
    measure();
    return () => observer.disconnect();
  }
  $effect(() => {
    if (provider?.kind === 'codex' && app.model?.enabled) void app.refreshLimits();
    app.chatId;
    dismiss();
  });
</script>
{#snippet ring(n: number, colour: string)}
  <svg width="17" height="17" viewBox="0 0 20 20" fill="none" stroke-width="2.4" aria-hidden="true">
    <circle cx="10" cy="10" r="8" stroke="#e0eafa32" />
    {#if n > 0}<circle cx="10" cy="10" r="8" pathLength="100" stroke={colour} stroke-dasharray={n + ' 100'} stroke-linecap="round" transform="rotate(-90 10 10)" />{/if}
  </svg>
{/snippet}
<svelte:window onpointerdown={e => { if (!root?.contains(e.target as Node)) dismiss(); }} onblur={dismiss} />
<!-- svelte-ignore a11y_no_noninteractive_element_interactions (the group delegates dismissal from its two buttons) -->
<div class="meter" role="group" aria-label="Usage" bind:this={root} onmouseleave={() => hover = ''} onfocusout={dismiss}
  onkeydown={e => { if (showing && e.key === 'Escape') { e.stopPropagation(); dismiss(); } }}>
  <button class="readout" aria-label={percent === null ? 'Context usage unavailable' : formatted + ' context used'} aria-expanded={showing === 'context'}
    onmouseenter={() => peek('context')} onfocus={() => peek('context')} onclick={() => pin('context')}>
    {@render ring(percent ?? 0, percent && percent >= 90 ? 'var(--warn)' : '#56b1f8')}
    <span>{formatted}<span class="extra">&nbsp;context</span></span>
  </button>
  {#if api || u?.providers?.length || app.chat?.cost}
    <i></i><button class="readout cost" aria-label={'Estimated chat cost ' + cost} aria-expanded={showing === 'cost'} onmouseenter={() => peek('cost')} onfocus={() => peek('cost')} onclick={() => pin('cost')}>{cost}</button>
  {/if}
  {#if !api && limits.length}
    <i></i><button class="readout allowance" aria-label={'Subscription allowance ' + Math.round(limits[0].remaining_percent) + '% remaining'} aria-expanded={showing === 'allowance'} onmouseenter={() => peek('allowance')} onfocus={() => peek('allowance')} onclick={() => pin('allowance')}>
      {@render ring(limits[0].remaining_percent, 'var(--good)')}<span>{Math.round(limits[0].remaining_percent)}%<span class="extra">&nbsp;left</span></span>
    </button>
  {/if}
  {#if showing && (showing !== 'allowance' || limits.length)}
    {#key showing}
    <aside class={['sheet-glass', showing]} role="tooltip" {@attach position}>
      {#if showing === 'context'}
        <strong>Context window</strong>
        {#if hasContext}<p>{used.toLocaleString()} {max ? 'of ' + max.toLocaleString() : ''} tokens</p>
        {:else}<p>Current token count unavailable.</p>{#if max}<p>Capacity · {max.toLocaleString()} tokens</p>{/if}{/if}
        {#if !max}<p class="faint">The model’s capacity is unknown.</p>{/if}
        {#if threshold && (!max || threshold < max)}<p class="faint">Older messages are summarised around {threshold.toLocaleString()} tokens.</p>{/if}
      {:else if showing === 'cost'}
        <strong>{knownCost ? 'Estimated chat cost' : hasPrice ? 'Estimate unavailable' : 'Pricing unavailable'}</strong>
        <p>{knownCost ? cost + ' · ' : ''}{sources.join(' + ')}</p>
        {#if !api}<p class="faint">Cost covers API requests. Token totals include the working subscription.</p>
        {:else if sources.length > 1}<p class="faint">Combined API costs across these connections.</p>{/if}
        {#if api && !hasPrice}<p class="faint">Enter token prices in Connections to track future costs.</p>
        {:else if u?.missing_price}<p class="faint">Some requests had no recorded price.</p>{/if}
        {#if u?.known}
          <dl><dt>Input tokens</dt><dd>{u.prompt.toLocaleString()}</dd>
            {#if !u.missing_cache || u.cached}<dt>Cached input</dt><dd>{u.cached.toLocaleString()}{u.missing_cache ? '+' : ''}</dd>{/if}
            <dt>Output tokens</dt><dd>{u.completion.toLocaleString()}</dd></dl>
          {#if u.estimated}<p class="faint">Some usage is estimated or missing.</p>{/if}
          {#if u.missing_cache && hasPrice}<p class="faint">Unreported cache hits use the full input price.</p>{/if}
        {:else if app.chatId}<p class="faint">No token breakdown available.</p>{/if}
        {#if app.chats.some(c => c.cost > 0)}<dl><dt>Project estimate</dt><dd>{sum(app.folder)}</dd><dt>All recorded costs</dt><dd>{sum()}</dd></dl>{/if}
      {:else if showing === 'allowance'}
        {#each limits as limit}
          <strong>{Math.round(limit.remaining_percent)}% remaining · {limit.label}</strong>
          {#if limit.resets_at}<p>Resets at {reset(limit.resets_at)}</p>{/if}
        {/each}
      {/if}
    </aside>
    {/key}
  {/if}
</div>
<style>
  .meter, .readout { display: flex; align-items: center; flex-shrink: 0; gap: 6px; }
  .meter { position: relative; font-size: var(--t-small); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .readout { height: 26px; padding: 0 4px; color: #d7dce2; }
  .readout:hover { background: var(--hover); }
  button.cost { color: var(--good); font-weight: 500; font-size: calc(var(--t-small) + .5px); }
  i { width: 1px; height: 15px; background: var(--line-strong); }
  aside {
    position: absolute; z-index: 20; bottom: calc(100% + var(--gap,9px)); right: -3px; width: max-content;
    max-width: min(250px, 60vw); white-space: normal; overflow-wrap: anywhere; border-radius: 12px; padding: 10px 13px;
    line-height: 1.5; pointer-events: none; animation: rise var(--fast) var(--ease);
  }
  aside::before { content: ''; position: absolute; right: var(--pin,25px); top: calc(100% + 6px); width: 1px; height: calc(var(--gap,9px) - 7px); background: linear-gradient(var(--line-strong),#b0c9e449 50%,#b0c9e42e); }
  aside::after { content: ''; position: absolute; right: calc(var(--pin,25px) - 4px); bottom: -5px; background: #1c2126; width: 8px; height: 8px; transform: rotate(45deg); border: solid var(--line-strong); border-width: 0 1px 1px 0; }
  strong { display: block; font-size: var(--t-ui); }
  strong:not(:first-child) { margin-top: 8px; }
  p:not(.faint) { color: var(--muted); } p.faint { margin-top: 6px; }
  dl { display: grid; grid-template-columns: 1fr auto; gap: 3px 20px; margin: 8px 0 0; border-top: 1px solid var(--line); padding-top: 6px; }
  dt { color: var(--muted); } dd { margin: 0; text-align: right; }
  @container composer (width < 560px) { .extra { display: none; } .meter { gap: 4px; } .readout { gap: 4px; } }
  @container composer (width < 395px) { .meter i { display: none; } .readout { padding-inline: 1px; } }
</style>
