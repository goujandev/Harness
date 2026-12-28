<script lang="ts">
  import { app, base } from '../lib/app.svelte';
  let q = $state(''), i = $state(0), box = $state<HTMLElement>();
  const cmds = $derived([
    { t: 'New chat', k: 'Ctrl N', run: () => app.newChat() }, { t: 'Open folder', k: 'Ctrl O', run: () => app.addFolder() },
    ...(app.running ? [{ t: 'Stop task', k: 'Ctrl .', run: () => app.stop() }] : []),
    { t: 'Show changes', k: 'Ctrl J', run: () => (app.panel = { kind: 'changes' }) }, { t: 'Show processes', k: '', run: () => (app.panel = { kind: 'procs' }) },
    { t: app.draft.plan ? 'Turn off plan mode' : 'Plan first', k: '', run: () => (app.draft.plan = !app.draft.plan) },
    { t: 'Toggle sidebar', k: 'Ctrl B', run: () => (app.sidebar = !app.sidebar) }, { t: 'Settings', k: 'Ctrl ,', run: () => (app.overlay = 'settings') },
    ...['instructions', 'permissions', 'mcp', 'web', 'limits', 'backup'].map((s) => ({ t: `Settings: ${s === 'mcp' ? 'MCP servers' : s === 'web' ? 'web search' : s}`, k: '', run: () => { app.section = s; app.overlay = 'settings'; } })),
    ...app.settings.models.map((m) => ({ t: `Use ${m.label}`, k: '', run: () => app.setModel(m.id, app.effort) })),
    ...app.folders.map((f) => ({ t: `Go to ${base(f)}`, k: '', run: () => app.newChat(f) })), ...app.chats.slice(0, 200).map((c) => ({ t: c.title, k: base(c.folder), run: () => app.openChat(c.id) })),
  ]);
  const hits = $derived(cmds.filter((c) => q.toLowerCase().split(/\s+/).every((w) => (c.t + ' ' + c.k).toLowerCase().includes(w))).slice(0, 50));
  function go(c: (typeof cmds)[number] | undefined) { if (!c) return; app.overlay = null; c.run(); }
  function key(e: KeyboardEvent) { if (e.key === 'ArrowDown') i = Math.min(i + 1, hits.length - 1); else if (e.key === 'ArrowUp') i = Math.max(i - 1, 0); else if (e.key === 'Enter') go(hits[i]); else return; e.preventDefault(); requestAnimationFrame(() => box?.children[i]?.scrollIntoView({ block: 'nearest' })); }
  const auto = (n: HTMLElement) => n.focus();
</script>
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="veil top" onclick={(e) => e.target === e.currentTarget && (app.overlay = null)}>
  <div class="pal" role="dialog" aria-modal="true" aria-label="Command palette">
    <input bind:value={q} oninput={() => (i = 0)} onkeydown={key} use:auto placeholder="Search actions, folders and chats" aria-label="Search actions" />
    <div class="hits" bind:this={box}>{#each hits as c, n}<button class:on={n === i} tabindex="-1" onclick={() => go(c)}><span class="clip grow">{c.t}</span><span class="faint">{c.k}</span></button>{/each}{#if !hits.length}<p class="faint">No matches</p>{/if}</div>
  </div>
</div>
<style>
  .top { align-items: start; padding-top: 14vh; } .pal { width: min(560px, calc(100vw - 48px)); border: 1px solid var(--line-strong); border-radius: var(--r3); background: var(--surface); overflow: hidden; } input { width: 100%; height: 48px; padding: 0 var(--s4); border: 0; border-bottom: 1px solid var(--line); background: none; font-size: var(--t-body); outline: none; }
  .hits { max-height: 380px; padding: var(--s2); overflow: auto; } button { display: flex; align-items: center; gap: var(--s3); width: 100%; height: 34px; padding: 0 var(--s2); border: 0; border-radius: var(--r2); background: none; text-align: left; } button:hover { background: var(--raised); } button.on { background: var(--accent); color: var(--ink); } .on .faint { color: var(--ink); } p { padding: var(--s2); }
</style>
