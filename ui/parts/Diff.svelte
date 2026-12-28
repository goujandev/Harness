<script lang="ts">
  import { highlight, langOf } from '../lib/markdown';
  import type { Diff } from '../lib/types';
  let { diff, max = 0 }: { diff: Diff; max?: number } = $props();
  let all = $state(false);
  const lines = $derived(!all && max && diff.lines.length > max ? diff.lines.slice(0, max) : diff.lines.slice(0, 3000));
  const lang = $derived(langOf(diff.path));
</script>
<div class="diff mono">
  <div class="in">
    {#each lines as l}
      {#if l.t === '@'}<div class="gap">{l.s || '⋯'}</div>
      {:else}<div class="ln" class:add={l.t === '+'} class:del={l.t === '-'}><i>{l.b ?? l.a ?? ''}</i><b>{l.t}</b><span>{@html highlight(l.s, lang)}</span></div>{/if}
    {/each}
    {#if !diff.lines.length}<div class="gap">No text changes</div>{/if}
  </div>
</div>
{#if max && !all && diff.lines.length > max}<button class="quiet" onclick={() => (all = true)}>Show all {diff.lines.length} lines</button>{/if}
<style>
  .diff { overflow: auto; line-height: 1.6; } .in { min-width: max-content; padding: var(--s1) 0; }
  .ln { display: flex; white-space: pre; tab-size: 4; } .add { background: var(--good-soft); } .del { background: var(--bad-soft); }
  i { width: 44px; padding-right: var(--s2); color: var(--faint); font-style: normal; text-align: right; user-select: none; } b { width: 18px; color: var(--faint); font-weight: 400; user-select: none; }
  .add b { color: var(--good); } .del b { color: var(--bad); } span { padding-right: var(--s4); }
  .gap { padding: 2px var(--s4); color: var(--faint); }
</style>
