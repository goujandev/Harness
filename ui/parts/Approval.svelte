<script lang="ts">
  import { Check, FilePenLine, FolderOpen, Globe, Plug, ShieldCheck, Terminal, X } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import { app } from '../lib/app.svelte';
  import type { Ask } from '../lib/types';
  import Diff from './Diff.svelte';

  let { ask }: { ask: Ask } = $props();
  const icons = { command: Terminal, read: FolderOpen, mcp: Plug, edit: FilePenLine, search: Globe, fetch: Globe };
  const Icon = $derived(icons[ask.kind] ?? ShieldCheck);
  let always = $state(false), session = $state(false);
  let why = $state(''), telling = $state(false);
  const folder = $derived(ask.kind === 'read' && (app.mode === 'smart' || app.mode === 'ai_review') ? ask.read_folder : null);
  const remember = $derived(app.mode === 'ask' || app.mode === 'edits' ? ask.always : null);
  // Keep the requested file visible when it differs from the folder being offered.
  const warning = $derived(folder && !telling && ask.warn === 'Read only · ' + folder ? null : ask.warn);

  // Avoid accepting a new prompt with a click or shortcut meant for the previous one.
  const born = performance.now();
  let ready = $state(false);
  let approveButton = $state<HTMLButtonElement>();
  onMount(() => {
    const timer = setTimeout(() => { ready = true; }, 451);
    return () => clearTimeout(timer);
  });
  function covered() {
    if (app.panel || document.querySelector(':popover-open') || !approveButton) return true;
    // The file picker and other floating UI can overlap a prompt without
    // opening a modal. Never run a keyboard approval through another surface.
    const r = approveButton.getBoundingClientRect();
    return !approveButton.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
  }
  function yes(e?: MouseEvent) {
    if (performance.now() - born <= 450 || app.overlay || app.dialog || telling) return;
    if (e?.detail === 0 && covered()) return;
    app.answer(ask, folder && session ? 'session_read' : remember && always ? 'always' : 'allow');
  }
  function key(e: KeyboardEvent) {
    if (e.defaultPrevented || e.repeat || e.isComposing || !e.altKey || e.ctrlKey || e.metaKey || app.overlay || app.dialog || telling) return;
    if ((e.key !== 'a' && e.key !== 'r') || covered()) return;
    if (e.key === 'a') { e.preventDefault(); yes(); }
    else if (e.key === 'r') { e.preventDefault(); telling = true; }
  }
  function cancel(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    telling = false;
  }
  function focus(node: HTMLInputElement) { node.focus({ preventScroll: true }); }
</script>

<svelte:window onkeydown={key} />
<section class="ask" aria-label="Approval needed">
  <header>
    <Icon size={17} strokeWidth={1.8} />
    <strong role="status">{ask.diff ? ask.diff.created ? 'Create file' : 'Edit file' : ask.title}</strong>
  </header>
  <div class="body">
    {#if ask.diff}
      <bdi class="path mono" dir="ltr">{ask.diff.path}</bdi>
      <div class="view"><Diff diff={ask.diff} max={300} /></div>
    {:else}
      <pre class="mono" dir="ltr">{ask.detail}</pre>
    {/if}
    {#if warning}<p class={['warn', { read: ask.kind === 'read' }]} dir="ltr">{warning}</p>{/if}
    {#if !telling}
      {#if folder}
        <label class="grant">
          <input type="checkbox" bind:checked={session} onchange={(e) => e.currentTarget.labels?.[0]?.scrollIntoView({ block: 'nearest' })} />
          <span>
            Allow read access to this folder for this session
            <bdi class="mono" dir="ltr">{folder}</bdi>
            <small class="muted">Includes subfolders in this chat until you quit or change permission mode.</small>
          </span>
        </label>
      {:else if remember}
        <label class="remember">
          <input type="checkbox" bind:checked={always} />
          <span>{remember}</span>
        </label>
      {/if}
    {/if}
  </div>
  {#if telling}
    <form onsubmit={(e) => { e.preventDefault(); app.answer(ask, 'deny', why); }}>
      <input class="field grow" bind:value={why} {@attach focus} aria-label="Reason for rejecting (optional)" placeholder="Say what to do instead (optional)" onkeydown={cancel} />
      <button class="quiet icon" type="button" aria-label="Cancel rejection" title="Cancel (Esc)" onclick={() => telling = false}><X size={15} /></button>
      <button class="btn danger" type="submit">Reject</button>
    </form>
  {:else}
    <footer>
      <button class="btn" onclick={() => telling = true} title="Reject (Alt+R)">Reject</button>
      <button class="btn primary" bind:this={approveButton} disabled={!ready} onclick={yes} title="Approve (Alt+A)">
        <Check size={15} />{folder ? session ? 'Allow for session' : 'Allow once' : 'Approve'}
      </button>
    </footer>
  {/if}
</section>

<style>
  .ask {
    display: flex; flex-direction: column; min-height: 0; max-height: min(460px, 46vh); margin-bottom: 10px;
    background: color-mix(in srgb, var(--surface) 92%, var(--bg)); backdrop-filter: blur(26px);
    border: 1px solid color-mix(in srgb, var(--accent) 42%, var(--line)); border-radius: 17px;
    box-shadow: inset 0 1px 0 #ffffff09, 0 8px 26px #0002; overflow: hidden;
    animation: reveal var(--slow) var(--ease); font-size: var(--t-ui);
  }
  header, footer, form { display: flex; flex: none; align-items: center; gap: 9px; padding: 11px 14px; }
  header { color: var(--accent); background-image: linear-gradient(110deg, var(--accent-soft), transparent 76%); }
  header :global(svg) { flex-shrink: 0; }
  strong { font-size: var(--t-body); font-weight: 580; color: var(--text); overflow-wrap: anywhere; max-height: 3em; overflow-y: auto; }
  .body { display: flex; flex-direction: column; gap: 9px; padding: 10px 14px 0; margin-bottom: 2px; min-height: 0; overflow: auto; overscroll-behavior: contain; }
  .body > * { flex: none; margin: 0; }
  pre, .view { border-radius: 10px; background: #070a0e61; border: 1px solid var(--line); }
  pre, .path, .grant bdi, .warn { overflow-wrap: anywhere; user-select: text; }
  pre { padding: 9px 11px; white-space: pre-wrap; tab-size: 4; }
  .view { overflow: hidden; }
  .warn { font-size: var(--t-ui); }
  .read { color: var(--muted); }
  label { display: flex; align-items: flex-start; gap: 9px; width: fit-content; cursor: pointer; }
  label > span { min-width: 0; overflow-wrap: anywhere; }
  input[type='checkbox'] { accent-color: var(--accent); flex: none; width: 14px; height: 14px; margin: 3px 0 0; cursor: pointer; }
  .grant bdi { display: block; color: var(--accent); }
  small { display: block; font-size: var(--t-small); line-height: 1.35; }
  footer, form { justify-content: flex-end; }
  footer button { min-width: 78px; }
  form input { min-width: 0; }
  form { gap: 5px; }
  @keyframes reveal { from { opacity: 0; transform: translateY(6px); } }
  @media (max-height: 610px) {
    header, footer, form { padding-block: 6px; }
    .body { padding-top: 5px; gap: 6px; }
    pre { line-height: 1.38; padding-block: 5px; }
    label { line-height: 1.35; }
  }
  @media (prefers-reduced-motion: reduce) { .ask { animation: none; } }
  @media (max-height: 400px) {
    .ask { margin-bottom: 5px; max-height: calc(100vh - max(57px,18vh) - var(--strip) - 79px); }
    header, footer, form { padding-block: 4px; }
    strong { font-size: var(--t-ui); }
  }
</style>
