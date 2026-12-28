<script lang="ts">
  import { getCurrentWebview } from '@tauri-apps/api/webview';
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import { app, STRAPS } from './lib/app.svelte';
  import Composer from './parts/Composer.svelte';
  import Conversation from './parts/Conversation.svelte';
  import Palette from './parts/Palette.svelte';
  import Panel from './parts/Panel.svelte';
  import Settings from './parts/Settings.svelte';
  import Sidebar from './parts/Sidebar.svelte';
  import TitleBar from './parts/TitleBar.svelte';
  import Mark from './parts/Mark.svelte';
  let drop = $state(false);
  onMount(() => {
    void app.start().then(() => requestAnimationFrame(() => { performance.mark('usable'); void invoke('show'); app.focus(); }));
    const off = getCurrentWebview().onDragDropEvent(async ({ payload: p }) => {
      if (p.type === 'enter') drop = true; else if (p.type === 'leave') drop = false;
      else if (p.type === 'drop') { drop = false; app.add(await app.do('add_paths', { paths: p.paths })); app.focus(); }
    });
    return () => void off.then((f) => f());
  });
  function key(e: KeyboardEvent) {
    const c = e.ctrlKey && !e.altKey && !e.shiftKey, k = e.key.toLowerCase();
    if (c && k === 'k') app.overlay = app.overlay === 'palette' ? null : 'palette';
    else if (c && k === 'n') app.newChat(); else if (c && k === 'o') void app.addFolder(); else if (c && k === ',') app.overlay = 'settings';
    else if (c && k === 'b') app.sidebar = !app.sidebar; else if (c && k === 'j') app.panel = app.panel ? null : { kind: 'changes' }; else if (c && k === '.') app.stop();
    else if (k === 'escape') { if (app.dialog) app.dialog.done(false); else if (app.overlay) app.overlay = null; else if (app.panel) app.panel = null; else return; app.focus(); }
    // Browser shortcuts that make no sense in an app.
    else if ((c && ['r', 'p', 'f', 'g', 'u'].includes(k)) || k === 'f5' || k === 'f7') { /* swallowed */ } else return;
    e.preventDefault();
  }
  const auto = (n: HTMLElement) => n.focus();
  // The open folder's strap colour tints everything.
  $effect(() => { document.documentElement.style.setProperty('--accent', STRAPS[app.strap(app.folder)][1]); });
</script>
<svelte:window onkeydown={key} oncontextmenu={(e) => !(e.target as HTMLElement).closest('input, textarea, .md, pre, .txt') && e.preventDefault()} />
{#if app.fatal}<div class="center"><h1>Harness couldn’t start</h1><p class="muted">{app.fatal}</p><button class="btn primary" onclick={() => location.reload()}>Try again</button></div>
{:else if app.ready}
  <TitleBar />
  <div class="shell">
    {#if app.sidebar && app.folders.length}<Sidebar />{/if}
    <main class={[!(app.sidebar && app.folders.length) && 'alone']}>
      {#if !app.folder}
        <div class="center"><div class="badge"><Mark size={72} /></div><h1>Strap in.</h1><p class="muted">Pick a folder. Harness reads, edits and runs commands inside it, and asks before changing anything.</p><button class="btn primary big" onclick={() => app.addFolder()}>Open a folder</button></div>
      {:else}
        <Conversation /><Composer />
      {/if}
    </main>
    {#if app.panel}<Panel />{/if}
  </div>
  {#if app.overlay === 'settings'}<Settings />{:else if app.overlay === 'palette'}<Palette />{/if}
  {#if app.dialog}{@const d = app.dialog}<div class="veil"><div class="dlg" role="alertdialog" aria-modal="true" aria-label={d.title}><h2>{d.title}</h2><p class="muted">{d.body}</p><div class="row"><span class="grow"></span><button class="btn" use:auto onclick={() => d.done(false)}>Cancel</button><button class="btn" class:primary={!d.danger} class:danger={d.danger} onclick={() => d.done(true)}>{d.action}</button></div></div></div>{/if}
  {#if drop}<div class="veil drop"><p>Drop images, text files or a folder</p></div>{/if}
{/if}
<div class="toast" aria-live="polite">{#if app.toast}<div class:bad={app.toast.bad}>{app.toast.text}</div>{/if}</div>
<style>
  :global(#app) { display: flex; flex-direction: column; } .shell { display: flex; flex: 1; min-height: 0; padding: 0 8px 8px 0; gap: 8px; } main { display: flex; flex: 1; flex-direction: column; min-width: 0; border-radius: var(--r3); background: var(--bg); overflow: hidden; } .alone { margin-left: 8px; }
  .badge { display: grid; place-items: center; width: 132px; height: 132px; margin-bottom: var(--s3); border-radius: 34px; background: var(--accent); color: var(--ink); } .big { height: 42px; padding: 0 22px; font-size: 16px; }
  .center { display: flex; flex: 1; height: 100%; flex-direction: column; align-items: center; justify-content: center; gap: var(--s3); padding: var(--s6); text-align: center; } .center h1 { font: 780 46px/1.05 var(--display); letter-spacing: -.025em; } .center p { max-width: 420px; margin-bottom: var(--s2); }
  :global(.veil) { position: fixed; z-index: 50; inset: 0; display: grid; place-items: center; background: #0a0b0ccc; animation: fade var(--fast); } @keyframes fade { from { opacity: 0; } }
  .dlg { display: flex; flex-direction: column; gap: var(--s3); width: min(420px, calc(100vw - 48px)); padding: var(--s5); border: 1px solid var(--line-strong); border-radius: var(--r3); background: var(--surface); overflow-wrap: anywhere; } .dlg h2 { font: 600 var(--t-head) var(--display); }
  .drop { pointer-events: none; } .drop p { font-size: var(--t-head); } .toast { position: fixed; z-index: 60; left: 50%; bottom: 120px; transform: translateX(-50%); pointer-events: none; } .toast > div { max-width: 560px; padding: var(--s2) var(--s4); border: 1px solid var(--line-strong); border-radius: var(--r2); background: var(--raised); box-shadow: 0 6px 20px #0007; animation: fade var(--fast); } .toast .bad { border-color: var(--bad); color: var(--text); }
</style>
