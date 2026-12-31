<script lang="ts">
  import { CircleAlert, Film, LoaderCircle, Play, RotateCcw, X } from '@lucide/svelte';
  import { app, img } from '../lib/app.svelte';
  import { description } from '../lib/media';
  import type { Video } from '../lib/types';

  let { clip, index }: { clip: Video; index?: number } = $props();
  const status = $derived(app.videoStatus[clip.id]);
  const vision = $derived(!!app.model?.images);
  const poster = $derived(clip.frames[Math.floor(clip.frames.length / 2)]);
  const ready = $derived(clip.duration > 0);
  const detail = $derived(ready ? description(clip, vision) : status?.progress ?? 'Preparing locally');
  const explanation = $derived(status?.error || (index === undefined ? clip.name :
    !ready ? 'Sampling pictures and transcribing audio on this PC' :
    vision && clip.frames.length ? 'Sends sampled frames and any speech transcript' :
    clip.transcript ? 'Only the speech transcript will be sent.' : 'Choose a vision model for a silent recording.'));
</script>

<div class="recording" class:problem={!!status?.error} title={explanation}>
  <button class="open" disabled={!ready && !status?.error}
    aria-label={(status?.error ? 'Retry ' : 'View video ') + clip.name}
    onclick={() => status?.error ? app.prepare(clip) : app.panel = {kind:'video',clip}}>
    <span class="poster">
      {#if poster}<img src={img(poster.id)} alt="" />{/if}
      {#if status?.error}<CircleAlert size={18}/>{:else if !ready}<LoaderCircle class="spin" size={17} />{:else if poster}<Play size={15} fill="currentColor"/>{:else}<Film size={17}/>{/if}
    </span>
    <span class="caption">
      <span class="clip">{clip.name}</span>
      <span class="state clip" role="status">{detail}{#if status?.error}<RotateCcw size={11}/>{/if}</span>
    </span>
  </button>
  {#if index !== undefined}
    <button class="remove quiet" aria-label={'Remove ' + clip.name} title="Remove video" onclick={() => app.removeVideo(index!)}><X size={14}/></button>
  {/if}
</div>
{#if status?.error}<div role="alert" class="issue">{status.error}</div>{/if}

<style>
  .recording { display: flex; align-items: center; max-width: 100%; background: #1014198f; border: 1px solid var(--line); border-radius: 12px; }
  .recording:has(.open:hover:not(:disabled)) { background: var(--hover); border-color: var(--line-strong); }
  .open { display: flex; align-items: center; text-align: left; min-width: 0; gap: 10px; height: 57px; padding: 5px 10px 5px 5px; }
  .open:disabled { opacity: 1; }
  .poster { width: 63px; height: 100%; display: grid; place-items: center; flex: none; isolation: isolate; position: relative; overflow: hidden; border-radius: 8px; background: var(--hover); }
  img { position: absolute; z-index: -1; width: 100%; height: 100%; object-fit: cover; filter: brightness(.55); }
  .poster :global(.spin) { animation: spin 1s linear infinite; color: var(--accent); }
  @keyframes spin { to { transform: rotate(360deg); } }
  .caption { max-width: min(185px, 42cqw); display: grid; gap: 1px; min-width: 0; font-size: var(--t-ui); }
  .state { font-size: var(--t-small); color: var(--muted); }
  .remove { margin-right: 5px; padding: 4px; }
  .problem .state, .issue { font-size: var(--t-small); color: var(--bad); }
  .issue { width: 100%; }
</style>
