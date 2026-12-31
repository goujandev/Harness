<script lang="ts">
  import { ChevronDown } from '@lucide/svelte';
  import { highlight, langOf } from '../lib/markdown';
  import type { Diff } from '../lib/types';

  let { diff, max = 0 }: { diff: Diff; max?: number } = $props();
  let all = $state(false);
  const clipped = $derived(max > 0 && !all && diff.lines.length > max);
  const lines = $derived(clipped ? diff.lines.slice(0, max) : diff.lines);
  const lang = $derived(langOf(diff.path));
  // The backend can cap very large patches. Never imply that a partial preview is complete.
  const partial = $derived(diff.lines.filter(l => l.t === '+' || l.t === '-').length < diff.added + diff.removed);
</script>

{#if partial}<div class="partial warn">This change is too large to preview in full.</div>{/if}
<div class="diff mono" dir="ltr">
  <div class="in">
    {#each lines as l}
      {#if l.t === '@'}
        <div class="gap">{l.s || '⋯'}</div>
      {:else}
        <div class={['ln', { add: l.t === '+', del: l.t === '-' }]}>
          <i>{l.a ?? ''}</i><i>{l.b ?? ''}</i><b>{l.t}</b>
          <span>{@html highlight(l.s, lang)}</span>
        </div>
      {/if}
    {/each}
    {#if !diff.lines.length && !partial}<div class="gap">No text changes</div>{/if}
  </div>
</div>
{#if clipped}
  <button class="quiet" onclick={() => all = true}><ChevronDown size={14} />Show remaining lines</button>
{/if}

<style>
  .diff { overflow-x: auto; line-height: 1.65; }
  .in { min-width: max-content; padding: 5px 0; }
  .partial { padding: 6px 10px; }
  .ln { display: flex; white-space: pre; tab-size: 4; }
  .add { background: var(--good-soft); }
  .del { background: var(--bad-soft); }
  i, b { flex: none; user-select: none; color: var(--faint); }
  i { width: 5ch; font-style: normal; text-align: right; }
  b { width: 4ch; text-align: center; font-weight: 500; }
  .add b { color: var(--good); }
  .del b { color: var(--bad); }
  span { padding-right: 14px; user-select: text; }
  .gap { padding: 2px 14px; color: var(--faint); }
  button { margin: 3px 6px 7px; }
</style>
