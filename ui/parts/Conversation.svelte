<script lang="ts">
  import { app, base, money } from '../lib/app.svelte';
  import { build, type Entry as E } from '../lib/entries';
  import Entry from './Entry.svelte';
  import Icon from './Icon.svelte';
  import LiveLine from './LiveLine.svelte';
  import Markdown from './Markdown.svelte';
  import Mark from './Mark.svelte';
  const STARTS = [['search', 'Get my bearings', 'Explain what this project does and how it fits together.'], ['bug', 'Hunt a bug', 'Something is broken: '], ['term', 'Run it', 'Work out how to run this project, then run it.']] as const;

  const entries = $derived(build(app.rows, app.running));
  let box = $state<HTMLElement>(), top = $state(0), vh = $state(800), version = $state(0), pinned = $state(true);
  // Only entries near the viewport exist in the page. Heights are measured once drawn, estimated before.
  const heights = new Map<string, number>();
  const guess = (e: E) => e.type === 'activity' ? 28 : e.type === 'text' ? 80 + e.row.text.length / 3.6 : e.type === 'user' ? 92 : e.type === 'changes' ? 60 + e.files.length * 26 : 40;
  const starts = $derived.by(() => {
    void version;
    const y = new Float64Array(entries.length + 1);
    entries.forEach((e, i) => (y[i + 1] = y[i] + (heights.get(e.key) ?? guess(e))));
    return y;
  });
  const find = (y: number) => { let lo = 0, hi = entries.length; while (lo < hi) { const m = (lo + hi) >> 1; if (starts[m + 1] <= y) lo = m + 1; else hi = m; } return lo; };
  const from = $derived(Math.max(0, find(top - 900)));
  const to = $derived(Math.min(entries.length, find(top + vh + 900) + 1));

  const seen = new WeakMap<Element, string>();
  const ro = new ResizeObserver((list) => {
    let shift = 0, changed = false;
    for (const r of list) {
      const key = seen.get(r.target);
      if (!key) continue;
      const h = r.borderBoxSize[0].blockSize, i = entries.findIndex((e) => e.key === key);
      if (i < 0 || h === 0) continue;
      const old = heights.get(key) ?? guess(entries[i]);
      if (Math.abs(old - h) < 0.5 && heights.has(key)) continue;
      heights.set(key, h);
      changed = true;
      if (box && starts[i] + old <= box.scrollTop) shift += h - old;
    }
    if (!changed) return;
    version++;
    // Keep what you are reading still when something above it changes size.
    if (shift && !pinned) requestAnimationFrame(() => box && (box.scrollTop += shift));
  });
  function measure(node: HTMLElement, key: string) { seen.set(node, key); ro.observe(node); return { update(k: string) { seen.set(node, k); }, destroy() { ro.unobserve(node); } }; }

  const toEnd = () => { if (box) box.scrollTop = box.scrollHeight; };
  function stick(node: HTMLElement) { const o = new ResizeObserver(() => pinned && toEnd()); o.observe(node); return { destroy: () => o.disconnect() }; }
  function scrolled() { top = box!.scrollTop; pinned = box!.scrollHeight - box!.scrollTop - box!.clientHeight < 48; }
  $effect(() => { void app.chatId; pinned = true; requestAnimationFrame(toEnd); });
  // Sending a message always brings you to it.
  let sent = 0;
  $effect(() => { const n = app.rows.findLast((r) => r.kind === 'user')?.id ?? 0; if (n > sent) { pinned = true; requestAnimationFrame(toEnd); } sent = n; });
</script>
<div class="wrap">
  <div class="scroll" bind:this={box} bind:clientHeight={vh} onscroll={scrolled} tabindex="-1">
    <div class="col" use:stick>
      {#if app.loading}<div class="state faint">Loading chat</div>
      {:else if !app.rows.length && !app.live}
        <div class="hero">
          <div class="band"><i class="stitch"></i><h1 class="clip">{base(app.folder!)}</h1><i class="stitch"></i><span class="hw"><Mark size={92} /></span></div>
          <div class="starts">{#each STARTS as [name, icon, text]}<button onclick={() => { app.draft.text = text; app.focus(); }}><Icon {name} size={18} /><span><b>{icon}</b><small>{text}</small></span></button>{/each}</div>
        </div>
      {:else}
        <div style:height="{starts[from]}px"></div>
        {#each entries.slice(from, to) as e (e.key)}<div use:measure={e.key}><Entry {e} /></div>{/each}
        <div style:height="{starts[entries.length] - starts[to]}px"></div>
        {#if app.live && (app.rows.length || app.live.text)}
          <div class="live">
            {#if app.live.phase !== 'writing' || app.live.think_ms > 400}<LiveLine live={app.live} />{/if}
            {#each app.live.subs as s (s.call)}
              <details class="sub"><summary><span class="clip grow">{s.task}</span><span class="clip grow faint">{s.line}</span><span class="faint num">{money(s.cost)}</span></summary><p class="muted">{s.task}</p></details>
            {/each}
            {#if app.liveText}<div class="stream"><Markdown text={app.liveText} streaming /></div>{/if}
            {#each app.live.queued as q}<div class="queued"><span class="clip">{q || 'Attachment'}</span><span class="faint">Sends at the next step</span></div>{/each}
          </div>
        {/if}
      {/if}
    </div>
  </div>
  {#if !pinned && !app.loading}<button class="btn jump" onclick={() => { pinned = true; toEnd(); }}><Icon name="down" size={14} />Latest</button>{/if}
</div>
<style>
  .wrap { position: relative; flex: 1; min-height: 0; } .scroll { height: 100%; overflow: hidden auto; overflow-anchor: none; }
  .col { width: 100%; max-width: calc(var(--measure) + 2 * var(--s5)); min-height: 100%; margin: 0 auto; padding: var(--s4) var(--s5) var(--s5); display: flow-root; }
  .state { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: var(--s2); min-height: 56vh; text-align: center; } .state h1 { font: 600 var(--t-title)/1.2 var(--display); } .state p { max-width: 100%; }
  .hero { display: flex; flex-direction: column; justify-content: center; gap: var(--s6); min-height: 60vh; } .band { position: relative; display: flex; flex-direction: column; gap: 14px; margin: 0 -50vw; padding: 12px 50vw; background: var(--accent); color: var(--ink); animation: pull .38s var(--ease); } .band h1 { padding-right: 130px; font: 800 var(--t-hero)/1.12 var(--display); letter-spacing: -.035em; } .band .stitch { margin: 0 -50vw; border-top-width: 3px; }
  .hw { position: absolute; right: calc(50vw + 4px); top: 50%; display: grid; place-items: center; width: 116px; height: 156px; border-radius: 18px; background: var(--bg); color: var(--accent); transform: translateY(-50%); animation: lock .45s var(--snap); } @keyframes pull { from { transform: translateX(-60px); opacity: 0; } } @keyframes lock { from { transform: translate(40px, -50%); } }
  .starts { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--s3); } .starts button { display: flex; gap: var(--s3); padding: 14px; border: 1px solid var(--line); border-radius: var(--r3); background: var(--surface); text-align: left; transition: transform var(--fast), border-color var(--fast); } .starts button:hover { border-color: var(--accent); transform: translateY(-2px); } .starts :global(svg) { margin-top: 2px; color: var(--accent); } .starts b { display: block; font: 700 15.5px/1.35 var(--display); } .starts small { display: block; margin-top: 2px; color: var(--muted); font-size: 12.5px; line-height: 1.45; }
  .stream { padding-top: var(--s2); }
  .sub summary { display: flex; gap: var(--s3); height: 28px; align-items: center; padding-left: 17px; color: var(--muted); list-style: none; } .sub p { padding: 0 0 var(--s2) 17px; }
  .queued { display: flex; justify-content: flex-end; gap: var(--s3); margin-top: var(--s3); color: var(--muted); }
  .jump { position: absolute; left: 50%; bottom: var(--s3); transform: translateX(-50%); box-shadow: 0 4px 14px #0006; }
</style>
