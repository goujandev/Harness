<script lang="ts">
  import { app } from '../lib/app.svelte';
  import type { Ask } from '../lib/types';
  import Diff from './Diff.svelte';
  import Mark from './Mark.svelte';
  let { ask }: { ask: Ask } = $props();
  let always = $state(false), why = $state(''), telling = $state(false);
  function key(e: KeyboardEvent) {
    if (!e.altKey || app.overlay || app.dialog) return;
    if (e.key === 'a') { e.preventDefault(); yes(); } else if (e.key === 'r') { e.preventDefault(); telling = true; }
  }
  // Ignore clicks for a moment after appearing, so one meant for something else can't approve this.
  const born = performance.now();
  const yes = () => performance.now() - born > 450 && app.answer(ask, always ? 'always' : 'allow');
  const auto = (n: HTMLElement) => n.focus();
</script>
<svelte:window onkeydown={key} />
<section class="ask" aria-label="Approval needed">
  <div class="row top"><Mark size={18} /><strong class="grow clip">{ask.title}</strong>{#if ask.diff}<span class="num mono"><span class="good">+{ask.diff.added}</span> <span class="bad">−{ask.diff.removed}</span></span>{/if}</div>
  {#if ask.diff}<div class="view"><Diff diff={ask.diff} max={300} /></div>{:else}<pre class="mono">{ask.detail}</pre>{/if}
  {#if ask.warn}<p class="warn">{ask.warn}</p>{/if}
  {#if telling}
    <form class="row" onsubmit={(e) => { e.preventDefault(); app.answer(ask, 'deny', why); }}><input class="field" bind:value={why} use:auto placeholder="Say what to do instead (optional)" onkeydown={(e) => e.key === 'Escape' && (telling = false)} /><button class="btn">Reject</button></form>
  {:else}
    <div class="row">
      {#if ask.always}<label class="row grow muted"><input type="checkbox" bind:checked={always} /><span class="clip">{ask.always}</span></label>{:else}<span class="grow"></span>{/if}
      <button class="btn" onclick={() => (telling = true)} title="Alt+R">Reject</button><button class="btn primary" onclick={yes} title="Alt+A">Approve</button>
    </div>
  {/if}
</section>
<style>
  .ask { display: flex; flex-direction: column; gap: 10px; margin-bottom: var(--s2); padding: 0 12px 12px; border-radius: var(--r3); background: var(--raised); overflow: hidden; animation: up .26s var(--snap); }
  .top { gap: 10px; height: 40px; margin: 0 -12px; padding: 0 14px; background: var(--accent); color: var(--ink); } .top .num, .top .num span { color: var(--ink); font-weight: 700; } strong { font: 700 16px var(--display); }
  pre { max-height: 180px; margin: 0; padding: var(--s2) var(--s3); overflow: auto; border-radius: var(--r2); background: var(--bg); white-space: pre-wrap; overflow-wrap: anywhere; } .view { max-height: min(340px, 40vh); overflow: auto; border-radius: var(--r2); background: var(--bg); }
  input[type='checkbox'] { accent-color: var(--accent); margin: 0; } @keyframes up { from { opacity: 0; transform: translateY(14px); } }
</style>
