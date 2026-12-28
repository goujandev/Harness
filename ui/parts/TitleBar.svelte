<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount } from 'svelte';
  import { app } from '../lib/app.svelte';
  import Icon from './Icon.svelte';
  import Mark from './Mark.svelte';
  import Meter from './Meter.svelte';
  const win = getCurrentWindow();
  let big = $state(false);
  onMount(() => { const see = async () => (big = await win.isMaximized()); void see(); const off = win.onResized(see); return () => void off.then((f) => f()); });
  const wide = $derived(app.sidebar && app.folders.length > 0);
</script>
<header data-tauri-drag-region>
  <div class={['left', wide && 'wide']} data-tauri-drag-region>
    <button class="logo" title="Commands (Ctrl+K)" aria-label="Open command palette" onclick={() => (app.overlay = 'palette')}><Mark busy={app.running} clicks={app.clicks} />{#if wide || !app.folders.length}<span>Harness</span>{/if}</button>
    {#if app.folders.length}<button class="quiet icon" title="Toggle sidebar (Ctrl+B)" aria-label="Toggle sidebar" onclick={() => (app.sidebar = !app.sidebar)}><Icon name="side" /></button>{/if}
  </div>
  <div class="title clip" data-tauri-drag-region>{app.folder ? (app.chat?.title ?? 'New chat') : ''}</div>
  {#if app.folder}
    {#if app.agents || app.settings.instructions.trim()}<button class="quiet" title="Instructions are active. Click to edit." onclick={() => { app.section = 'instructions'; app.overlay = 'settings'; }}><Icon name="doc" size={14} />{app.agents ? 'AGENTS.md' : 'Instructions'}</button>{/if}
    {#if app.badServers.length}<button class="quiet bad" onclick={() => { app.section = 'mcp'; app.overlay = 'settings'; }}>{app.badServers.length === 1 ? `${app.badServers[0].name} stopped` : `${app.badServers.length} servers stopped`}</button>{/if}
    {#if app.activeProcs.length}<button class="quiet" onclick={() => (app.panel = { kind: 'procs' })}><Icon name="term" /><span class="num">{app.activeProcs.length} running</span></button>{/if}
    {#if app.git.repo}<button class="quiet" aria-expanded={app.panel?.kind === 'changes'} title="Changes (Ctrl+J)" onclick={() => (app.panel = app.panel?.kind === 'changes' ? null : { kind: 'changes' })}><Icon name="branch" /><span class="clip br">{app.git.branch}</span>{#if app.git.files.length}<span class="count num">{app.git.files.length}</span>{/if}</button>{/if}
    <Meter />
  {/if}
  <div class="win"><button aria-label="Minimise" onclick={() => win.minimize()}><svg viewBox="0 0 10 10"><path d="M0 5h10" /></svg></button><button aria-label={big ? 'Restore' : 'Maximise'} onclick={() => win.toggleMaximize()}><svg viewBox="0 0 10 10">{#if big}<path d="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" />{:else}<path d="M.5.5h9v9h-9z" />{/if}</svg></button><button class="close" aria-label="Close" onclick={() => win.close()}><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" /></svg></button></div>
</header>
<style>
  header { position: relative; z-index: 45; display: flex; align-items: center; gap: 6px; height: 44px; flex: none; user-select: none; } .left { display: flex; align-items: center; justify-content: space-between; gap: 4px; padding-left: 10px; } .wide { width: 260px; padding-right: 8px; }
  .logo { display: flex; align-items: center; gap: 9px; height: 32px; padding: 0 8px; border: 0; border-radius: var(--r2); background: none; color: var(--accent); } .logo:hover { background: var(--raised); } .logo span { color: var(--text); font: 750 17px var(--display); letter-spacing: -.01em; }
  .title { flex: 1; align-self: stretch; padding: 0 8px; color: var(--muted); font-weight: 500; line-height: 44px; } .br { max-width: 150px; } .count { min-width: 18px; padding: 0 5px; border-radius: 9px; background: var(--accent); color: var(--ink); font: 700 11.5px/18px var(--display); text-align: center; }
  .win { display: flex; align-self: stretch; margin-left: 4px; } .win button { display: grid; place-items: center; width: 44px; height: 100%; padding: 0; border: 0; background: none; color: var(--muted); } .win button:hover { background: var(--raised); color: var(--text); } .win .close:hover { background: #c42b1c; color: #fff; } .win svg { width: 10px; height: 10px; fill: none; stroke: currentColor; }
</style>
