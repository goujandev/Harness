<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { ArrowDown, ChevronRight } from '@lucide/svelte';
  import { app, money } from '../lib/app.svelte';
  import { build, publicText, type Entry as E } from '../lib/entries';
  import Entry from './Entry.svelte';
  import LiveLine from './LiveLine.svelte';
  import Markdown from './Markdown.svelte';

  // Conversation keys this component by chat. Measurements never cross into a different thread.
  const chat = untrack(() => app.chatId);
  const saved = untrack(() => app.scrollForChat());
  const entries = $derived(build(app.rows, app.running));
  const stream = $derived(publicText(app.liveText, true));
  const user = $derived(app.rows.findLast((r) => r.kind === 'user')?.id);
  const indices = $derived(new Map(entries.map((e, i) => [e.key, i])));
  const heights = new Map<string, number>();
  let version = $state(0);
  let box: HTMLDivElement, col: HTMLDivElement;
  let pinned = $state(saved?.pinned ?? true);
  let vh = $state(800);

  function estimate(e: E) {
    const height = e.type === 'user' ? 68 + Math.min(e.row.text.length / 3, 210) + (e.row.images.length ? 157 : 0)
      : e.type === 'text' ? 64 + e.text.length / 3.6 + (e.images?.length || e.paths?.length ? 280 : 0)
      : e.type === 'activity' ? 36 : e.type === 'gallery' ? 280 : 44;
    // Keep an unusually tall saved message in the first render. Otherwise the
    // saved offset can put this very row above the virtual window before we measure it.
    return !saved?.pinned && saved?.anchor === e.key ? Math.max(height, (saved.offset ?? 0) + 1) : height;
  }

  // Virtualize long chats, keeping enough rows either side to cover a page scroll.
  const starts = $derived.by(() => {
    void version;
    const y = new Float64Array(entries.length + 1);
    entries.forEach((e, i) => y[i + 1] = y[i] + (heights.get(e.key) ?? estimate(e)));
    return y;
  });
  const total = $derived(starts[entries.length]);
  function find(y: number) {
    let lo = 0, hi = entries.length;
    while (lo < hi) {
      const m = (lo + hi) >> 1;
      if (starts[m + 1] <= y) lo = m + 1;
      else hi = m;
    }
    return lo;
  }
  // Recover the visible message even if estimates above it have changed since the last visit.
  const anchor = untrack(() => saved?.anchor ? indices.get(saved.anchor) : undefined);
  let top = $state(untrack(() => anchor === undefined ? saved?.top ?? 0 : starts[anchor] + (saved?.offset ?? 0)));
  const view = $derived(pinned ? Math.max(0, total - vh) : top);
  // While reading a long stream, the viewport can extend past the estimated history.
  // Mount the reply (and any accompanying notices) immediately on completion so
  // the browser never clamps the reader's scroll before it can be measured.
  const tail = $derived(Math.max(0, entries.findLastIndex(e => e.type !== 'notice')));
  const from = $derived(Math.min(find(view - 900), tail));
  const to = $derived(Math.min(entries.length, find(view + vh + 900) + 1));

  function scrolled() {
    if (app.chatId !== chat || app.loading || !box) return;
    top = box.scrollTop;
    pinned = box.scrollHeight - top - box.clientHeight < 38;
    const i = Math.min(find(top), entries.length - 1);
    app.saveScroll({ top, pinned, anchor: entries[i]?.key, offset: i >= 0 ? top - starts[i] : 0 });
  }
  function follow() {
    if (pinned && box) box.scrollTop = box.scrollHeight;
  }
  function latest() {
    pinned = true;
    void tick().then(follow);
  }
  let previous = untrack(() => user);
  $effect(() => {
    if (user && user !== previous) latest();
    previous = user;
  });

  // Preserve the reader's position when a row above it is measured or an image finishes loading.
  const observer = new ResizeObserver((list) => {
    if (!box || app.chatId !== chat) return;
    let shift = 0, changed = false;
    for (const r of list) {
      const key = (r.target as HTMLElement).dataset.entry!;
      const i = indices.get(key);
      if (i === undefined) continue;
      const h = r.borderBoxSize[0].blockSize;
      const old = starts[i + 1] - starts[i];
      if (!h || (Math.abs(old - h) < 0.5 && heights.has(key))) continue;
      heights.set(key, h);
      if (starts[i + 1] <= top && (i < tail || stream)) shift += h - old;
      changed = true;
    }
    if (!changed) return;
    if (shift && !pinned) top = Math.max(0, top + shift);
    version++;
    void tick().then(() => {
      if (!box) return;
      if (pinned) follow();
      else if (shift) box.scrollTop = top;
      else scrolled();
    });
  });
  function measure(node: HTMLElement) {
    observer.observe(node);
    return () => observer.unobserve(node);
  }

  onMount(() => {
    // Opening a disclosure near the bottom should keep its header in view.
    let frame = 0;
    function inspect(event: MouseEvent) {
      if (!(event.target instanceof Element) || !event.target.closest('summary,[aria-expanded]')) return;
      pinned = false;
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(scrolled);
    }
    box.addEventListener('click', inspect, true);
    const resize = new ResizeObserver(follow);
    resize.observe(box);
    resize.observe(col);
    if (pinned) follow();
    else box.scrollTop = top;
    return () => {
      cancelAnimationFrame(frame);
      box?.removeEventListener('click', inspect, true);
      resize.disconnect();
      observer.disconnect();
    };
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (the keyboard must be able to page through the virtualized thread) -->
<div class="scroll" bind:this={box} bind:clientHeight={vh} onscroll={scrolled} role="region" aria-label="Conversation" tabindex="0">
  <div class="col" bind:this={col}>
    <div style:height="{starts[from]}px"></div>
    {#each entries.slice(from, to) as e (e.key)}
      <div class="slot" data-entry={e.key} {@attach measure}><Entry {e} /></div>
    {/each}
    <div style:height="{total - starts[to]}px"></div>

    {#if app.live}
      <div class="live">
        {#if !stream || app.live.asks.length}<LiveLine live={app.live} />{/if}
        {#if app.live.subs.length}
          <details class="subs">
            <summary><ChevronRight size={14} /> Investigations</summary>
            {#each app.live.subs as s (s.call)}
              <div class="sub">
                <span class="grow">{s.task}</span>
                <span class={['state', { warn: s.state === 'failed' }]}>{s.state}</span>
                {#if s.cost > 0}<span class="faint num">{money(s.cost)}</span>{/if}
              </div>
            {/each}
          </details>
        {/if}
        {#if stream}<div class="stream"><Markdown text={stream} streaming /></div>{/if}
        {#each app.live.queued as q}
          <div class="queued"><span class="clip">{q || 'Attachment'}</span><span class="faint">Queued for the next step</span></div>
        {/each}
      </div>
    {/if}
  </div>
</div>

{#if !pinned}
  <button class="jump" onclick={latest} title="Jump to latest" aria-label="Jump to latest"><ArrowDown size={16} /></button>
{/if}

<style>
  .scroll {
    height: 100%; overflow: hidden auto; overflow-anchor: none; scrollbar-gutter: stable both-edges;
    mask-image: linear-gradient(transparent, #000 10px, #000 calc(100% - 12px), transparent);
  }
  .scroll:focus-visible { outline: 1px solid var(--accent-soft); outline-offset: -2px; }
  .col {
    width: var(--thread-width, var(--measure)); max-width: calc(100% - 24px); min-height: 100%; margin-inline: auto;
    display: flow-root; padding-bottom: 20px;
  }
  .slot { display: flow-root; }
  .stream { padding-top: 4px; }
  .subs { margin: 4px 0 0; color: var(--muted); font-size: var(--t-ui); }
  summary { display: flex; gap: 7px; align-items: center; padding: 4px 0; width: fit-content; list-style: none; cursor: pointer; }
  summary :global(svg) { transition: transform var(--slow) var(--ease); }
  details[open] :global(svg) { transform: rotate(90deg); }
  summary:hover { color: var(--text); }
  .sub { display: flex; align-items: baseline; gap: 8px; padding: 4px 0 4px 20px; overflow-wrap: anywhere; }
  .state { text-transform: capitalize; }
  .state, .num { flex: none; }
  .queued { display: flex; align-items: center; gap: 12px; margin: 10px 0 0 auto; padding: 7px 12px; width: fit-content; max-width: 90%; border: 1px dashed var(--line-strong); border-radius: 12px; color: var(--muted); }
  .queued .faint { font-size: var(--t-small); flex: none; }
  .jump {
    position: absolute; left: 50%; bottom: 12px; transform: translateX(-50%); display: grid; place-items: center;
    width: 35px; height: 35px; border-radius: 50%; border: 1px solid var(--line-strong); background: var(--raised);
    color: var(--text); backdrop-filter: blur(18px); box-shadow: 0 4px 14px #0004; cursor: pointer;
    transition: background var(--slow) var(--ease);
  }
  .jump:hover { background: var(--surface); color: var(--accent); }
</style>
