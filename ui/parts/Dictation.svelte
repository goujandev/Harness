<script lang="ts">
  import { Channel, invoke } from '@tauri-apps/api/core';
  import { onDestroy } from 'svelte';
  import { app } from '../lib/app.svelte';

  type Progress = { transcribing: boolean; seconds: number; level: number };
  type Phase = 'idle' | 'opening' | 'recording' | 'transcribing' | 'cancelling';
  let { ontext, onbusy }: { ontext: (text: string, send: boolean) => void; onbusy?: (busy: boolean) => void } = $props();
  let sendAfter = false;
  export function recording() { return phase === 'recording'; }
  export function finishAndSend() {
    if (!recording() || covered) return;
    sendAfter = true;
    void toggle();
  }
  let phase = $state<Phase>('idle'), seconds = $state(0), levels = $state([0, 0, 0, 0, 0]);
  let current = '', disposed = false;
  const covered = $derived(!!app.overlay || !!app.dialog || app.drawer || app.covered);
  const canStart = $derived(!app.sending && !covered);
  const label = $derived({
    idle: 'Dictate offline in English', opening: 'Starting microphone…', recording: 'Stop and insert dictation',
    transcribing: 'Transcribing on this device…', cancelling: 'Cancelling dictation…',
  }[phase]);
  const elapsed = $derived(`${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`);

  function end(id: string, discard: boolean) {
    void invoke('end_dictation', { id, discard }).catch((e) => {
      if (!disposed && id === current) app.say(String(e), true);
    });
  }
  function cancel() {
    if (!current || phase === 'cancelling') return;
    phase = 'cancelling';
    end(current, true);
  }
  // The workspace becomes inert while a modal is open, including the stop button.
  $effect(() => { if (covered) cancel(); });
  function visibility() {
    if (document.hidden) cancel();
  }
  function shortcut(e: KeyboardEvent) {
    if (!current || e.key !== 'Escape' || covered) return;
    e.preventDefault();
    e.stopPropagation();
    cancel();
  }
  onDestroy(() => {
    disposed = true;
    if (current) { end(current, true); onbusy?.(false); }
  });

  async function toggle() {
    if (phase === 'recording') {
      phase = 'transcribing';
      end(current, false);
      return;
    }
    if (phase !== 'idle' || !canStart) return;
    const id = crypto.randomUUID(), draft = app.draft;
    current = id;
    sendAfter = false;
    phase = 'opening';
    seconds = 0;
    levels = levels.map(() => 0);
    onbusy?.(true);
    const active = () => !disposed && !covered && current === id && app.draft === draft && phase !== 'cancelling';
    const events = new Channel<Progress>();
    events.onmessage = (p) => {
      if (!active()) {
        end(id, true);
        return;
      }
      if (p.transcribing) phase = 'transcribing';
      else if (phase === 'opening') phase = 'recording';
      seconds = p.seconds;
      levels = [...levels.slice(1), p.level];
    };
    try {
      const text = await invoke<string>('dictate', { id, events });
      if (active() && text.trim()) ontext(text.trim(), sendAfter);
    } catch (e) {
      if (active()) app.say(String(e), true);
    } finally {
      if (!disposed && current === id) { current = ''; phase = 'idle'; onbusy?.(false); }
    }
  }
</script>

<svelte:window onkeydowncapture={shortcut} onpagehide={cancel} />
<svelte:document onvisibilitychange={visibility} />
<div class="dictation" class:live={phase === 'recording'}>
  {#if phase !== 'idle'}
    <button class="cancel" type="button" aria-label="Discard dictation" title="Discard dictation (Esc)" onclick={cancel} disabled={phase === 'cancelling'}>
      <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 4.5l7 7m0-7l-7 7" /></svg>
    </button>
  {/if}
  <button class="mic" type="button" aria-label={label} title={label} aria-pressed={phase === 'recording'}
    disabled={phase === 'idle' ? !canStart : phase !== 'recording'} onclick={toggle}>
    {#if phase === 'recording'}
      <span class="meter" aria-hidden="true">{#each levels as level}<i style:height={`${3 + 13 * level}px`}></i>{/each}</span>
      <span class="time">{elapsed}</span>
      <span class="stop" aria-hidden="true"></span>
    {:else if phase !== 'idle'}
      <span class="spinner" aria-hidden="true"></span>
    {:else}
      <svg width="17" height="17" viewBox="0 0 24 24" aria-hidden="true">
        <rect x="8.5" y="2.5" width="7" height="12" rx="3.5" />
        <path d="M5 10.5v.7a7 7 0 0 0 14 0v-.7M12 18.5V22" />
      </svg>
    {/if}
  </button>
  <span class="sr" role="status">{phase === 'recording' ? 'Recording locally' : phase === 'idle' ? '' : label}</span>
</div>
<style>
  .dictation { display: inline-flex; flex: none; align-items: center; gap: 2px; }
  button { display: inline-flex; align-items: center; justify-content: center; border: 0; border-radius: 100px; width: 30px; height: 30px; padding: 0; color: var(--muted); background: transparent; transition: background .18s, color .18s; }
  .mic { width: var(--circle,30px); height: var(--circle,30px); color: var(--text); background: #ffffff0f; }
  button:not(:disabled):hover { color: var(--text); background: #ffffff1a; }
  svg { fill: none; stroke: currentColor; stroke-width: 1.85; stroke-linecap: round; stroke-linejoin: round; }
  .cancel { width: 24px; height: 24px; }
  .live .mic { width: auto; gap: 8px; padding: 0 11px; color: #ff9a94; background: #fa726316; }
  .live .mic:hover { background: #fa726325; }
  .meter { display: flex; align-items: center; gap: 2px; }
  .meter i { width: 2px; border-radius: 1px; background: currentColor; transition: height 90ms; }
  .time { font-size: 12px; font-variant-numeric: tabular-nums; }
  .stop { width: 9px; height: 9px; border-radius: 2px; background: currentColor; }
  .spinner { width: 16px; height: 16px; border: 1.5px solid #ffffff35; border-top-color: var(--accent); border-radius: 50%; animation: spin .8s linear infinite; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spinner { animation: none; } }
</style>
