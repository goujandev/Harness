<script lang="ts">
  import { ChevronDown, ChevronRight, RotateCcw, Check } from '@lucide/svelte';
  import { app, money } from '../lib/app.svelte';
  import { groupNames, type Work } from '../lib/entries';
  import ToolResult from './ToolResult.svelte';
  import Markdown from './Markdown.svelte';

  let { work }: { work: Work } = $props();
  let open = $state(false);
  const recent = $derived(work.active && !open && !app.liveText ? work.items.findLast((i) => i.kind === 'update') : undefined);
  const preview = $derived(recent?.kind === 'update' ? recent.text.trim().split(/\n\s*\n/, 1)[0] : '');
</script>

<div class="activity">
  {#if preview && preview.length <= 220 && !preview.includes('\n')}
    <div class="recent"><Markdown text={preview} /></div>
  {/if}
  <button class="toggle" aria-expanded={open} onclick={() => open = !open}>
    <ChevronDown class="caret" size={16} />
    <span class="num">{work.title}</span>
  </button>
  {#if open}
    <div class="trail">
      {#each work.items as item (item.id)}
        {#if item.kind === 'update'}
          <div class="update"><Markdown text={item.text} /></div>
        {:else if item.kind === 'summary'}
          <details>
            <summary><ChevronRight class="caret" size={13} />Earlier conversation summary</summary>
            <div class="update"><Markdown text={item.text} /></div>
          </details>
        {:else if item.kind === 'review'}
          <details class="review">
            <summary>
              <ChevronRight class="caret" size={13} />
              <span>AI Review</span>
              <span class={item.decision}>{item.decision === 'approve' ? 'Approved' : item.decision === 'deny' ? 'Denied' : 'Asked you'}</span>
              <bdi class="clip">{item.action}</bdi>
            </summary>
            <div class="review-body">
              <div>{item.reason}</div>
              <small class="faint">
                {item.model || 'Local safety check'}{item.effort ? ' · ' + item.effort : ''} · {new Date(item.at).toLocaleTimeString()}
                {#if item.model} · {(item.ms / 1000).toFixed(1)}s{/if}
                {#if item.usage} · {item.usage.prompt.toLocaleString()} in · {item.usage.completion.toLocaleString()} out{/if}
                {#if item.cost !== null} · {money(item.cost)}{/if}
              </small>
            </div>
          </details>
        {:else if item.kind === 'tools'}
          {#if item.calls.length === 1}
            <ToolResult tool={item.calls[0]} family={item.family} />
          {:else}
            <details class="group">
              <summary>
                <ChevronRight class="caret" size={13} />{groupNames[item.family]}
                {#if item.calls.some(c => !c.ok)}<span class="warn">Issue</span>{/if}
              </summary>
              <div class="children">
                {#each item.calls as call (call.id)}<ToolResult tool={call} family={item.family} />{/each}
              </div>
            </details>
          {/if}
        {/if}
      {/each}
      {#if work.undo}
        {#if work.undo.undone}
          <div class="undone"><Check size={14} /> File edits undone</div>
        {:else if !app.running}
          <button class="quiet undo" title="Restore files edited by Alloy. Effects of commands and external tools remain." onclick={() => work.undo && app.undo(work.undo.task)}>
            <RotateCcw size={14} /> Undo task
          </button>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .activity { padding-block: 0 6px; font-size: var(--t-ui); }
  .recent { margin-block: 1px 8px; }
  .toggle, summary {
    display: flex; align-items: center; gap: 7px; width: fit-content; max-width: 100%; padding: 3px 0;
    min-height: 28px; border: 0; border-radius: 6px; list-style: none; text-align: left;
    background: none; color: var(--muted); font-weight: 400; cursor: pointer;
    transition: color var(--slow) var(--ease);
  }
  .toggle:hover, .toggle[aria-expanded='true'], summary:hover, details[open] > summary { color: var(--text); }
  .activity :global(.caret) { color: var(--faint); transition: transform var(--slow) var(--ease); flex: none; }
  .toggle[aria-expanded='true'] :global(.caret) { transform: rotate(180deg); }
  details[open] > summary :global(.caret) { transform: rotate(90deg); }
  .trail { margin: 4px 0 7px 3px; border-left: 1px solid var(--line-strong); padding-left: 14px; color: var(--muted); }
  summary { gap: 8px; }
  .children { margin-left: 20px; }
  .review summary span { flex-shrink: 0; }
  .review .approve { color: var(--good); }
  .review .deny { color: var(--bad); }
  .review .ask { color: var(--warn); }
  .review-body { margin: 2px 0 8px 21px; overflow-wrap: anywhere; user-select: text; line-height: 1.55; }
  .review-body small { font-size: var(--t-small); font-variant-numeric: tabular-nums; }
  .update { padding: 6px 0; }
  .update :global(.md) { font-size: var(--t-ui); color: var(--muted); }
  .warn { color: var(--warn); font-size: var(--t-small); }
  .undo { margin: 5px 0 0 -7px; color: var(--text); }
  .undone { display: flex; align-items: center; gap: 7px; padding: 6px 0; color: var(--faint); }
</style>
