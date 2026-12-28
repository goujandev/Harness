<script lang="ts">
  import { app, img, money, secs } from '../lib/app.svelte';
  import type { Bit } from '../lib/entries';
  import type { Diff as D } from '../lib/types';
  import Diff from './Diff.svelte';
  import Icon from './Icon.svelte';
  let { bits, title, failed }: { bits: Bit[]; title: string; failed: number } = $props();
  let open = $state(false);
  let shown = $state.raw<Record<number, any>>({});
  const KIND: Record<string, string> = { read_file: 'eye', view_image: 'eye', list_files: 'search', search_text: 'search', edit_file: 'pen', write_file: 'pen', run_command: 'term', read_process: 'term', stop_process: 'term' };
  const kinds = $derived([...new Set(bits.flatMap((b) => (b.type === 'tool' ? [KIND[b.row.name] ?? 'gear'] : [])))].slice(0, 4));
  const idOf = (b: Bit) => (b.type === 'tool' ? b.row.id : b.id);
  async function toggle(id: number) {
    if (shown[id]) { const { [id]: _, ...rest } = shown; shown = rest; return; }
    const r = await app.do<any>('item', { id });
    if (r) shown = { ...shown, [id]: r };
  }
  // A lone thought or call opens straight to its detail.
  function head() { open = !open; if (open && bits.length === 1 && !shown[idOf(bits[0])]) void toggle(idOf(bits[0])); }
  const input = (r: any) => r.name === 'run_command' ? r.args.command : r.name === 'investigate' ? r.args.task : r.name === 'fetch_page' ? r.args.url : r.name.startsWith('mcp__') ? JSON.stringify(r.args, null, 2) : '';
</script>
{#snippet detail(r: any)}
  {#if r.kind === 'assistant'}<div class="think">{r.reasoning}</div>
  {:else}
    <div class="out">
      {#if input(r)}<pre class="mono in">{input(r)}</pre>{/if}
      {#if r.diff}<Diff diff={r.diff as D} max={200} />{:else if r.images.length}{#each r.images as i}<button class="pic" onclick={() => (app.panel = { kind: 'image', id: i })}><img src={img(i)} alt="Opened by the agent" /></button>{/each}
      {:else}<pre class="mono">{r.text}</pre>{/if}
      {#if r.diff && !r.ok}<pre class="mono bad">{r.text}</pre>{/if}
    </div>
  {/if}
{/snippet}
<div class="activity">
  <button class="head" aria-expanded={open} onclick={head}><span class="tw" class:open><Icon name="chevron" size={12} /></span>{#each kinds as k}<span class="kind"><Icon name={k} size={14} /></span>{/each}<span class="clip">{title}</span>{#if failed}<span class="bad">{failed} failed</span>{/if}</button>
  {#if open}
    <div class="body">
      {#if bits.length === 1}{#if shown[idOf(bits[0])]}{@render detail(shown[idOf(bits[0])])}{/if}
      {:else}
        {#each bits as b (idOf(b))}
          {const id = $derived(idOf(b))}
          <button class="head" aria-expanded={!!shown[id]} onclick={() => toggle(id)}>
            <span class="tw" class:open={!!shown[id]}><Icon name="chevron" size={12} /></span>
            {#if b.type === 'thought'}<span>Thought for {secs(b.ms)}</span>
            {:else}<span class="clip">{b.row.label}</span>{#if b.row.diff}<span class="num"><span class="good">+{b.row.diff.added}</span> <span class="bad">−{b.row.diff.removed}</span></span>{/if}
              {#if !b.row.ok}<span class="bad clip">{b.row.text?.split('\n')[0].replace(/^Command finished with exit code (\d+)\.$/, 'Exit code $1')}</span>{:else if b.row.ms > 2000 && b.row.name !== 'run_command'}<span class="faint num">{secs(b.row.ms)}</span>{/if}{#if b.row.cost}<span class="faint num">{money(b.row.cost)}</span>{/if}{/if}
          </button>
          {#if shown[id]}{@render detail(shown[id])}{/if}
        {/each}
      {/if}
    </div>
  {/if}
</div>
<style>
  .head { display: flex; align-items: center; gap: var(--s2); max-width: 100%; height: 28px; padding: 0; border: 0; border-radius: var(--r1); background: none; color: var(--faint); text-align: left; }
  .head:hover, .head[aria-expanded='true'] { color: var(--muted); } .head > span:not(.clip) { flex: none; white-space: nowrap; }
  .kind { display: flex; color: var(--accent); opacity: .8; } .head > .kind + .kind { margin-left: -2px; }
  .tw { display: flex; transition: transform var(--fast); } .tw.open { transform: rotate(90deg); }
  .body { padding-left: 20px; }
  .out { margin: 2px 0 var(--s2); border: 1px solid var(--line); border-radius: var(--r2); background: var(--surface); overflow: hidden; }
  pre { max-height: 320px; margin: 0; padding: var(--s2) var(--s3); overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; color: var(--muted); } pre.in { max-height: 140px; border-bottom: 1px solid var(--line); color: var(--text); } pre.bad { color: var(--bad); }
  .pic { padding: var(--s2); border: 0; background: none; cursor: zoom-in; } .pic img { display: block; max-height: 180px; max-width: 100%; border-radius: var(--r1); }
  :global(.think) { max-height: 280px; margin: 4px 0 var(--s2); padding: var(--s3); overflow: auto; border: 1px solid var(--line); border-radius: var(--r2); background: var(--surface); color: var(--muted); font-size: var(--t-ui); line-height: 1.6; white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
