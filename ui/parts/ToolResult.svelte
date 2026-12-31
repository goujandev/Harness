<script lang="ts">
  import { Search, FileText, FilePenLine, Terminal, Activity, Globe, Network, ListChecks, Plug, ChevronRight, ExternalLink, CircleAlert } from '@lucide/svelte';
  import { app, img, money } from '../lib/app.svelte';
  import { duration, groupNames, publicText, type Family, type Tool, type ToolSummary } from '../lib/entries';
  import Diff from './Diff.svelte';

  let { tool, family }: { tool: ToolSummary; family: Family } = $props();
  const icons = {
    read: FileText, search: Search, edit: FilePenLine, command: Terminal, process: Activity,
    web: Globe, agent: Network, checklist: ListChecks, external: Plug,
  };
  const Icon = $derived(icons[family]);
  let open = $state(false);
  let result = $state.raw<Promise<Tool | undefined>>();

  function toggle() {
    open = !open;
    // Keep large outputs out of the webview until the user actually asks for one.
    if (open && !result) result = app.do<Tool>('item', { id: tool.id });
  }
  function input(row: Tool) {
    if (!row.args || !Object.keys(row.args).length) return '';
    if (row.name === 'run_command' && typeof row.args.command === 'string') return row.args.command;
    if (row.diff) return '';
    return JSON.stringify(row.args, null, 2);
  }
</script>

<div class="tool">
  <button class="head" aria-expanded={open} onclick={toggle} title={tool.label}>
    <ChevronRight class="caret" size={13} />
    <Icon size={14} strokeWidth={1.7} />
    <span class="clip">{tool.label || groupNames[family]}</span>
    {#if !tool.ok}<span class="warn"><CircleAlert size={13} /> Failed</span>{/if}
    {#if tool.ms >= 1000}<span class="num faint">{duration(tool.ms)}</span>{/if}
    {#if tool.cost > 0}<span class="num faint">{money(tool.cost)}</span>{/if}
  </button>
  {#if open && result}
    <div class="output">
      {#await result}
        <p role="status">Loading result…</p>
      {:then row}
        {#if row?.kind === 'tool' && row.id === tool.id}
          {const args = $derived(input(row))}
          {#if args}<pre class="mono input">{args}</pre>{/if}
          {#if row.diff}
            <div class="path">
              <span class="mono">{row.diff.path}</span>
              {#if row.ok}
                <button class="quiet" onclick={() => row.diff && app.openFile(row.diff.path)}><ExternalLink size={14} />Open file</button>
              {/if}
            </div>
            <div class="review"><Diff diff={row.diff} max={160} /></div>
          {/if}
          {#if row.images.length}
            <div class="images">
              {#each row.images as i}
                <button onclick={() => app.panel = { kind: 'image', id: i }}><img src={img(i)} alt="View tool attachment" /></button>
              {/each}
            </div>
          {/if}
          {#if row.text && (!row.diff || !row.ok)}
            <pre class={['mono', { error: !row.ok }]}>{family === 'agent' ? publicText(row.text) : row.text}</pre>
          {:else if !row.images.length && !row.diff}
            <p>No output</p>
          {/if}
        {:else}
          <p>Result unavailable. <button class="quiet" onclick={() => result = app.do<Tool>('item', { id: tool.id })}>Retry</button></p>
        {/if}
      {/await}
    </div>
  {/if}
</div>

<style>
  .head {
    display: flex; align-items: center; gap: 8px; max-width: 100%; min-height: 29px; padding: 2px 0; border: 0;
    border-radius: 5px; background: none; color: var(--muted); text-align: left; cursor: pointer;
    transition: color var(--slow) var(--ease);
  }
  .head:hover, .head[aria-expanded='true'] { color: var(--text); }
  .head :global(svg), .num, .warn { flex-shrink: 0; }
  .head[aria-expanded='true'] :global(.caret) { transform: rotate(90deg); }
  .warn { display: inline-flex; gap: 4px; align-items: center; }
  .num, .warn { font-size: var(--t-small); }
  .output { margin: 4px 0 10px 20px; background: #0c11175c; border: 1px solid var(--line); border-radius: 11px; overflow: hidden; }
  .output p { padding: 8px 12px; }
  .review, pre { max-height: min(40vh, 360px); overflow: auto; }
  pre { margin: 0; padding: 10px 12px; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  pre.input { max-height: 160px; color: var(--text); border-bottom: 1px solid var(--line); }
  pre.error { color: var(--bad); }
  .path { padding: 5px 7px 5px 12px; display: flex; justify-content: space-between; align-items: center; gap: 6px; flex-wrap: wrap; border-bottom: 1px solid var(--line); }
  .path span { min-width: 0; overflow-wrap: anywhere; }
  .images { display: flex; gap: 7px; flex-wrap: wrap; padding: 10px; }
  .images button { padding: 0; border: 0; background: none; cursor: zoom-in; }
  .images img { display: block; max-width: 100%; max-height: 175px; border-radius: 6px; }
</style>
