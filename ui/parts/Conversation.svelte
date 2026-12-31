<script lang="ts">
  import { app } from '../lib/app.svelte';
  import Thread from './Thread.svelte';
</script>

<div class="wrap">
  {#if app.loading}
    <span class="loading" role="status">Loading conversation…</span>
  {:else if app.loadError}
    <div class="failure" role="alert">
      <strong>Couldn’t load this conversation</strong>
      <span class="muted">{app.loadError}</span>
      <button class="btn" onclick={() => app.reload()}>Retry loading chat</button>
    </div>
  {:else if app.rows.length || app.live}
    {#key app.chatId}<div class="thread"><Thread /></div>{/key}
  {/if}
</div>

<style>
  .wrap { position: relative; flex: 1; min-height: 0; min-width: 0; }
  .thread { position: absolute; inset: 0; animation: enter var(--slow) var(--ease); }
  @keyframes enter { from { opacity: .46; transform: translateY(3px); } }
  .loading { position: absolute; inset: 0; display: grid; place-items: center; color: var(--faint); animation: appear .18s .24s both; }
  .failure { display: flex; flex-direction: column; align-items: center; justify-content: safe center; gap: 10px; height: 100%; max-width: 430px; margin: auto; padding: 18px; text-align: center; overflow: auto; overflow-wrap: anywhere; }
  @keyframes appear { from { opacity: 0; } }
</style>
