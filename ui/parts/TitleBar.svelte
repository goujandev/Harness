<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount } from 'svelte';
  import { ArrowLeft, ArrowRight, Command, Ellipsis, FileText, FolderOpen, GitBranch, Minus, PanelLeft, Power, Search, Settings, SquarePen, Terminal, X } from '@lucide/svelte';
  import { app } from '../lib/app.svelte';
  import Menu from './Menu.svelte';
  const win = getCurrentWindow();
  let big = $state(false);
  onMount(() => {
    let revision = 0;
    const see = async () => {
      const request = ++revision;
      const maximized = await win.isMaximized();
      if (revision !== request) return;
      big = maximized;
      document.getElementById('app')?.classList.toggle('maximized', big);
    };
    void see();
    const off = win.onResized(see);
    return () => void off.then(f => f());
  });
  async function close() { await app.closeWindow(); }
  const tools = $derived([
    { label: 'Command palette', icon: Command, run: () => { app.overlay = 'palette'; } },
    { label: 'New chat', icon: SquarePen, run: () => app.newChat() },
    { label: 'Open folder', icon: FolderOpen, run: () => app.addFolder() },
    { label: 'Project instructions', icon: FileText, run: () => app.settingsPage('instructions') },
    { label: 'Git changes', icon: GitBranch, disabled: !app.folder, divide: true, run: () => app.showChanges() },
    { label: 'Processes', icon: Terminal, run: () => { app.panel = { kind: 'procs' }; } },
    { label: 'Settings', icon: Settings, divide: true, run: () => app.settingsPage() },
    { label: 'Quit Alloy', icon: Power, run: () => app.quit() },
  ]);
</script>
<header data-tauri-drag-region>
  <div class={['nav', { compact: !app.showSidebar }]} data-tauri-drag-region>
    <div class="lights">
      <button class="red" title="Close" aria-label="Close" onclick={close}><X size={9} /></button>
      <button class="yellow" title="Minimise" aria-label="Minimise" onclick={() => win.minimize()}><Minus size={10} /></button>
      <button class="green" title={big ? 'Restore' : 'Maximise'} aria-label={big ? 'Restore' : 'Maximise'} onclick={() => win.toggleMaximize()}><i></i></button>
    </div>
    <button class="quiet icon" title="Toggle sidebar (Ctrl+B)" aria-label="Toggle sidebar" aria-pressed={app.showSidebar} onclick={() => app.toggleSidebar()}><PanelLeft size={15} /></button>
    <button class="quiet icon" title="Back (Alt+Left)" aria-label="Back" disabled={!app.canBack} onclick={() => app.navigateBy(-1)}><ArrowLeft size={16} /></button>
    <button class="quiet icon" title="Forward (Alt+Right)" aria-label="Forward" disabled={!app.canForward} onclick={() => app.navigateBy(1)}><ArrowRight size={16} /></button>
    <div class="grow" data-tauri-drag-region></div>
    {#if !app.showSidebar}<button class="quiet icon" title="New chat (Ctrl+N)" aria-label="New chat" onclick={() => app.newChat()}><SquarePen size={15} /></button>{/if}
    <button class="quiet icon" title="Search chats (Ctrl+K)" aria-label="Search chats" onclick={() => (app.overlay = 'palette')}><Search size={16} /></button>
  </div>
  <div class="grow" data-tauri-drag-region></div>
  {#if app.zoom !== 100}<button class="quiet zoom" title="Reset zoom (Ctrl+0)" aria-label="Reset zoom" onclick={() => app.setZoom(100)}>{app.zoom}%</button>{/if}
  {#if app.badServers.length}<button class="quiet" title="Check MCP connections" onclick={() => app.settingsPage('mcp')}><span class="warn">Server unavailable</span></button>{/if}
  {#if app.activeProcs.length}<button class="quiet" title="Running processes" aria-label="Running processes" onclick={() => (app.panel = { kind: 'procs' })}><Terminal size={14} /><span class="dot"></span></button>{/if}
  <Menu label="Alloy menu" items={tools} right icon><Ellipsis size={17} /></Menu>
</header>
<style>
  header, .nav, .lights { display: flex; align-items: center; }
  header { height: var(--strip); padding-right: 9px; flex: none; }
  .nav { width: var(--side); height: 100%; padding-inline: clamp(13px,1.15vw,23px) 7px; }
  .compact { width: 260px; }
  .nav:not(.compact) { background: var(--sidebar-glass); box-shadow: var(--sidebar-edge); }
  .zoom { font-size: var(--t-small); font-variant-numeric: tabular-nums; }
  .grow { height: 100%; }
  header :global(.quiet.icon) { width: clamp(26px,2.1vw,39px); height: 26px; color: var(--faint); }
  .lights { gap: clamp(7px,.54vw,11px); margin-right: clamp(9px,.83vw,17px); }
  .lights button {
    display: grid; place-items: center; width: clamp(12px,.93vw,18px); aspect-ratio: 1; border-radius: 50%;
    box-shadow: inset 0 0 0 1px #ffffff38, inset 0 1px 2px #ffffff28, 0 1px 3px #0005; color: #271f1db8;
  }
  .red { background: #fa635c; } .yellow { background: #fbbc31; } .green { background: #35c749; }
  .lights :global(svg), i { opacity: 0; }
  .lights:hover :global(svg), .lights:hover i, button:focus-visible :global(svg), button:focus-visible i { opacity: 1; }
  i { width: 6px; height: 6px; background: linear-gradient(45deg, currentColor 42%, transparent 42% 58%, currentColor 58%); }
  .dot { width: 5px; height: 5px; border-radius: 50%; background: var(--accent); }
  @media (min-width: 1650px) {
    .nav { padding-inline: 23px 7px; }
    .nav .quiet :global(svg) { width: 19px; height: 19px; }
    .lights { margin-right: 12px; }
  }
</style>
