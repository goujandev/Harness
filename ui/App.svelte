<script lang="ts">
  import { getCurrentWebview } from '@tauri-apps/api/webview';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { listen } from '@tauri-apps/api/event';
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import { app, type Attachment } from './lib/app.svelte';
  import { contrast } from './lib/models';
  import Artwork from './parts/Artwork.svelte';
  import Composer from './parts/Composer.svelte';
  import Conversation from './parts/Conversation.svelte';
  import Palette from './parts/Palette.svelte';
  import Panel from './parts/Panel.svelte';
  import MediaPanel from './parts/MediaPanel.svelte';
  import Settings from './parts/Settings.svelte';
  import Sidebar from './parts/Sidebar.svelte';
  import TitleBar from './parts/TitleBar.svelte';

  let drop = $state(false);
  onMount(() => {
    void app.start().then(() => requestAnimationFrame(() => { performance.mark('usable'); void invoke('show'); app.focus(); }));
    const off = getCurrentWebview().onDragDropEvent(async ({ payload: p }) => {
      if (app.overlay || app.dialog) { drop = false; return; }
      if (p.type === 'enter') drop = true;
      else if (p.type === 'leave') drop = false;
      else if (p.type === 'drop') {
        drop = false;
        const target = app.draft;
        app.add(await app.do<Attachment[]>('add_paths', { paths: p.paths }), target);
        app.focus();
      }
    });
    const close = getCurrentWindow().onCloseRequested(async e => {
      e.preventDefault();
      await app.closeWindow();
    });
    const quit = listen('desktop-quit', () => void app.quit());
    return () => { for (const handle of [off, close, quit]) void handle.then(f => f()); };
  });
  function key(e: KeyboardEvent) {
    if (app.updatePhase === 'installing') { e.preventDefault(); return; }
    if (e.isComposing || e.defaultPrevented) return;
    const c = e.ctrlKey && !e.altKey && !e.shiftKey, k = e.key.toLowerCase();
    if (e.ctrlKey && !e.altKey && ['+', '=', '-', '_', '0'].includes(k)) {
      e.preventDefault();
      void app.setZoom(k === '0' ? 100 : app.zoom + (k === '-' || k === '_' ? -10 : 10));
      return;
    }
    if (k === 'escape') {
      if (app.dialog) app.dialog.done(false);
      else if (app.overlay) app.closeOverlay();
      else if (app.drawer) { app.drawer = false; app.focus(); }
      else if (app.panel) { app.panel = null; app.focus(); }
      else return;
    } else if (app.dialog || app.overlay) {
      if (c && (k === 'k' && app.overlay === 'palette' || k === ',' && app.overlay === 'settings') && !app.dialog) app.closeOverlay();
      else if (!(c && ['r', 'p', 'f', 'g', 'u'].includes(k)) && k !== 'f5' && k !== 'f7') return;
    } else if (c && (k === 'k' || k === 'f')) app.overlay = 'palette';
    else if (c && k === 'n') void app.newChat();
    else if (c && k === 'o') void app.addFolder();
    else if (c && k === ',') app.settingsPage();
    else if (c && k === 'b') app.toggleSidebar();
    else if (c && k === 'j') app.showChanges();
    else if (c && k === '.') app.stop();
    else if ((e.altKey && k === 'arrowleft') || k === 'browserback') void app.navigateBy(-1);
    else if ((e.altKey && k === 'arrowright') || k === 'browserforward') void app.navigateBy(1);
    else if (!(c && ['r', 'p', 'g', 'u'].includes(k)) && k !== 'f5' && k !== 'f7') return;
    e.preventDefault();
  }
  function mouse(e: MouseEvent) {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    if (e.type === 'mouseup') void app.navigateBy(e.button === 3 ? -1 : 1);
  }
  const auto = (n: HTMLElement) => n.focus();
  $effect(() => { if (!app.compactNav) app.drawer = false; });
  $effect(() => {
    const d = app.draft;
    d.text; d.plan; d.images.length; d.files.length; d.videos?.length; d.editing; app.sidebar;
    app.changed();
  });
  $effect(() => {
    const style = document.documentElement.style, lum = contrast(app.accent);
    style.setProperty('--accent', lum < .22 ? 'color-mix(in srgb,' + app.accent + ',white 45%)' : app.accent);
    style.setProperty('--ink', '#071715');
    style.setProperty('--opacity', String(1 - (app.glass ? app.appearance.transparency / 100 : 0)));
  });
</script>

<svelte:window bind:innerWidth={app.width} onkeydown={key} onmousedown={mouse} onmouseup={mouse} onauxclick={mouse}
  oncontextmenu={e => { if (!(e.target as HTMLElement).closest('input, textarea, .md, pre, .txt, .selectable')) e.preventDefault(); }} />
{#if app.fatal}
  <div class="center">
    <h1>Alloy couldn’t start</h1><p class="muted">{app.fatal}</p>
    <button class="btn primary" onclick={() => location.reload()}>Try again</button>
  </div>
{:else if app.ready}
  <div class="workspace" inert={!!app.overlay || !!app.dialog || app.updatePhase === 'installing'}>
    <TitleBar />
    <div class="shell" class:viewing={app.viewing} class:drawer={app.drawer}>
      {#if app.drawer}<button class="dismiss" aria-label="Dismiss sidebar" onclick={() => { app.drawer = false; app.focus(); }}></button>{/if}
      {#if app.showSidebar}<Sidebar />{/if}
      <div class="content" inert={app.drawer}>
        <main class:reading={!!app.chatId} aria-label="Conversation" inert={app.covered}>
          <Artwork picture={app.appearance.artwork} tint={app.tint} faded={!!app.chatId} />
          <Conversation />
          <Composer />
        </main>
        {#if app.panel?.kind === 'image' || app.panel?.kind === 'video'}
          {#key app.panel}<MediaPanel item={app.panel}/>{/key}
        {:else if app.panel}
          {#key app.panel.kind}<Panel />{/key}
        {/if}
      </div>
    </div>
  </div>
  {#if app.overlay}
    <div inert={!!app.dialog}>
      {#if app.overlay === 'settings'}<Settings />{:else}<Palette />{/if}
    </div>
  {/if}
  {#if app.dialog}
    {const d = $derived(app.dialog)}
    <div class="veil">
      <div class="dlg sheet-glass" role="alertdialog" aria-modal="true" aria-label={d.title}>
        <h2>{d.title}</h2><p class="muted">{d.body}</p>
        <div class="row"><span class="grow"></span>
          <button class="btn" {@attach auto} onclick={() => d.done(false)}>Cancel</button>
          <button class={['btn', d.danger ? 'danger' : 'primary']} onclick={() => d.done(true)}>{d.action}</button>
        </div>
      </div>
    </div>
  {/if}
  {#if app.updatePhase === 'installing'}
    <div class="veil drop" role="status"><p>Installing Alloy {app.updateVersion}…</p></div>
  {:else if drop}<div class="veil drop"><p>Drop images, videos, text files or a folder</p></div>{/if}
{/if}
<div class="toast" aria-live="polite">
  {#if app.toast}<div class={['sheet-glass', { error: app.toast.bad }]}>{app.toast.text}</div>{/if}
</div>

<style>
  :global(#app) {
    isolation: isolate; position: relative; border-radius: 12px;
    box-shadow: inset 0 0 0 1px #e0ecfe24;
  }
  :global(#app)::before {
    content: ''; position: absolute; z-index: -1; inset: 0; pointer-events: none;
    opacity: var(--opacity, 1); transition: opacity var(--fast);
    background:
      radial-gradient(ellipse at 2% 14%, #1c2832 0%, transparent 53%),
      radial-gradient(ellipse at 93% 21%, #373836 0%, transparent 58%),
      linear-gradient(174deg, #282d30, #212626 50%, #181918 72%, #131515 99%);
  }
  :global(#app)::after {
    content: ''; position: absolute; inset: 0; z-index: 80; border-radius: inherit; pointer-events: none;
    border: 1px solid #d5e5f419;
  }
  :global(#app.maximized) { border-radius: 0; box-shadow: none; }
  :global(#app.maximized)::after { border: 0; }
  .workspace, main, .center { display: flex; flex-direction: column; min-height: 0; height: 100%; }
  .shell { display: flex; flex: 1; min-height: 0; position: relative; }
  .content { display: flex; min-width: 0; flex: 1; }
  main {
    container: pane / size; flex: 1; min-width: 0; overflow: hidden; position: relative;
    --thread-width: min(calc(100% - 32px), clamp(580px, 63.6cqw, 1080px));
  }
  main::before {
    content: ''; position: absolute; inset: 0; pointer-events: none; opacity: 0;
    background: linear-gradient(90deg, transparent, #070a0e3d 15%, #070a0e50 83%, #070a0e33);
    mask-image: linear-gradient(transparent, black 44px);
    transition: opacity var(--slow);
  }
  main.reading::before { opacity: 1; }
  .viewing main { --thread-width: min(calc(100% - 32px), 810px); }
  .dismiss { position: absolute; inset: 0; z-index: 19; border-radius: 0; background: #070b1047; animation: fade var(--fast); }
  .drawer :global(nav[aria-label=Workspace]) { position: absolute; inset: 0 auto 0 0; z-index: 20; background: var(--surface); box-shadow: 12px 0 40px #0006; animation: slide var(--fast) var(--ease); }
  @keyframes slide { from { opacity: 0; transform: translateX(-8px); } }
  .center { align-items: center; justify-content: center; gap: var(--s3); padding: var(--s6); text-align: center; }
  .center h1 { font-size: 24px; }
  .dlg { display: flex; flex-direction: column; gap: 12px; width: min(406px, calc(100vw - 48px)); max-height: calc(100vh - 24px); padding: 22px; border-radius: 18px; overflow-wrap: anywhere; }
  .dlg .row { flex-shrink: 0; }
  .dlg p { max-height: 50vh; overflow-y: auto; }
  .dlg h2 { font-size: var(--t-head); }
  .drop { pointer-events: none; } .drop p { font-size: var(--t-head); }
  .toast { position: fixed; z-index: 60; top: max(4px,calc((var(--strip) - 30px) / 2)); left: 50%; transform: translateX(-50%); pointer-events: none; }
  .toast > div { max-width: min(600px, 72vw); font-size: var(--t-small); max-height: 30vh; overflow: hidden; padding: 5px 12px; border-radius: 10px; animation: rise var(--fast); overflow-wrap: anywhere; }
  .toast .error { border-color: var(--bad); }
</style>
