<script lang="ts">
  import { tick } from 'svelte';
  import { Archive, ClipboardList, Folders, FolderOpen, GitBranch, MessageSquare, PanelLeft, Power, Search, Settings, Square, SquarePen, Terminal, X, type LucideIcon } from '@lucide/svelte';
  import { app, base } from '../lib/app.svelte';
  import type { Model } from '../lib/types';
  import ModelLogo from './ModelLogo.svelte';

  interface Command { title: string; detail: string; icon?: LucideIcon; model?: Model; run: () => void }
  let query = $state(''), i = $state(0), box: HTMLElement;
  let found = $state.raw<number[]>([]);
  const q = $derived(query.trim().toLowerCase());
  const actions = $derived<Command[]>([
    { title: 'New chat', detail: 'Ctrl N', icon: SquarePen, run: () => app.newChat() },
    { title: 'Open folder', detail: 'Ctrl O', icon: FolderOpen, run: () => app.addFolder() },
    { title: 'Projects', detail: '', icon: Folders, run: () => { app.view = 'projects'; app.sidebar = true; } },
    { title: 'Archived chats', detail: '', icon: Archive, run: () => { app.view = 'archive'; app.sidebar = true; } },
    ...(app.running ? [{ title: 'Stop task', detail: 'Ctrl .', icon: Square, run: () => app.stop() }] : []),
    { title: 'Git changes', detail: 'Ctrl J', icon: GitBranch, run: () => app.showChanges() },
    { title: 'Show processes', detail: '', icon: Terminal, run: () => app.panel = { kind: 'procs' } },
    { title: app.draft.plan ? 'Turn off Plan' : 'Plan first', detail: 'Read-only', icon: ClipboardList, run: () => app.draft.plan = !app.draft.plan },
    { title: 'Toggle sidebar', detail: 'Ctrl B', icon: PanelLeft, run: () => app.sidebar = !app.sidebar },
    { title: 'Settings', detail: 'Ctrl ,', icon: Settings, run: () => app.settingsPage() },
    ...[['models', 'Connections and models'], ['instructions', 'Instructions'], ['permissions', 'Permissions'], ['mcp', 'MCP servers'], ['web', 'Web search'], ['limits', 'Limits'], ['backup', 'Backups'], ['profile', 'Profile'], ['appearance', 'Appearance']].map(([id, title]) =>
      ({ title, detail: 'Settings', icon: Settings, run: () => app.settingsPage(id) })),
    ...app.models.map(m => ({ title: 'Use ' + m.label, detail: app.settings.providers.find(p => p.id === m.provider)?.name ?? '', model: m, run: () => app.setModel(m.id) })),
    ...app.folders.map(f => ({ title: 'Go to ' + base(f), detail: f, icon: Folders, run: () => app.selectProject(f) })),
    { title: 'Quit Alloy', detail: '', icon: Power, run: () => app.quit() },
  ]);
  $effect(() => {
    const term = q;
    found = [];
    if (!term) return;
    const timer = setTimeout(async () => {
      const result = await app.do<number[]>('search_chats', { text: term });
      if (q === term) found = result ?? [];
    }, 140);
    return () => clearTimeout(timer);
  });
  const hits = $derived.by(() => {
    const includes = (t: string) => q.split(/\s+/).every(w => t.toLowerCase().includes(w));
    const matches = new Set(found);
    const chats: Command[] = app.chats.filter(c => !q || includes(c.title + ' ' + base(c.folder)) || matches.has(c.id)).slice(0, q ? 160 : 7).map(c => ({
      title: c.title, detail: base(c.folder), icon: app.archive.includes(c.id) ? Archive : MessageSquare, run: () => app.openChat(c.id),
    }));
    return [...chats, ...actions.filter(a => includes(a.title + ' ' + a.detail))];
  });
  function go(c?: Command) { if (c) { app.closeOverlay(); c.run(); } }
  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') i = Math.max(0, Math.min(i + 1, hits.length - 1));
    else if (e.key === 'ArrowUp') i = Math.max(i - 1, 0);
    else if (e.key === 'Enter' && !e.isComposing) go(hits[i]);
    else return;
    e.preventDefault();
    void tick().then(() => box?.children[i]?.scrollIntoView({ block: 'nearest' }));
  }
  const auto = (el: HTMLElement) => el.focus();
</script>
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (outside click supplements Escape and the close button) -->
<div class="veil top" onclick={e => { if (e.target === e.currentTarget) app.closeOverlay(); }}>
  <div class="palette sheet-glass" role="dialog" aria-modal="true" aria-label="Command palette">
    <div class="row find"><Search size={17} />
      <input class="grow" bind:value={query} oninput={() => { i = 0; box.scrollTop = 0; }} onkeydown={key} {@attach auto}
        placeholder="Search chats, projects and actions" aria-label="Search chats, projects and actions" />
      <button class="quiet icon" aria-label="Close search" onclick={() => app.closeOverlay()}><X size={15} /></button>
    </div>
    <div class="hits" bind:this={box}>
      {#each hits as c, n}
        <button class={['row', { on: n === i }]} tabindex="-1" onclick={() => go(c)}>
          {#if c.model}<ModelLogo model={c.model} size={15} />{:else if c.icon}<c.icon size={15} />{/if}
          <span class="clip grow">{c.title}</span><span class="faint clip">{c.detail}</span>
        </button>
      {:else}<p class="faint">No matches</p>{/each}
    </div>
  </div>
</div>
<style>
  .top { align-items: start; padding-top: min(14vh,130px); }
  .palette { width: min(530px,85vw); overflow: hidden; border-radius: 17px; animation: rise var(--fast); }
  .find { padding: 10px 12px 10px 18px; border-bottom: 1px solid var(--line); color: var(--faint); gap: 12px; }
  input { padding: 0; border: 0; background: none; font-size: var(--t-body); color: var(--text); outline: none; }
  .hits { padding: 6px; max-height: min(450px,61vh); overflow: auto; }
  .hits button { width: 100%; padding: 8px 11px; gap: 10px; text-align: left; }
  .hits button:hover { background: var(--hover); } .hits button.on { background: var(--accent-soft); }
  .hits button :global(svg) { color: var(--muted); } .hits button.on :global(svg) { color: var(--accent); }
  .hits .faint { font-size: var(--t-small); max-width: 40%; }
  p.faint { padding: 18px; }
</style>
