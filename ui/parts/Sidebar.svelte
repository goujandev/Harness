<script lang="ts">
  import { app, base, STRAPS } from '../lib/app.svelte';
  import type { Chat } from '../lib/types';
  import Icon from './Icon.svelte';
  import Menu from './Menu.svelte';
  import Stitch from './Stitch.svelte';
  let q = $state(''), found = $state.raw<Set<number> | null>(null), naming = $state<number | null>(null), name = $state(''), more = $state<Record<string, boolean>>({}), timer = 0;
  function search() { clearTimeout(timer); timer = window.setTimeout(async () => { found = q.trim() ? new Set((await app.do<number[]>('search_chats', { text: q.trim() })) ?? []) : null; }, 160); }
  const groups = $derived.by(() => {
    const all = [...new Set([...app.folders, ...app.chats.map((c) => c.folder)])];
    return all.map((f) => ({ f, chats: app.chats.filter((c) => c.folder === f && (!found || found.has(c.id))) })).filter((g) => !found || g.chats.length);
  });
  async function rename(c: Chat) { const t = name.trim(); naming = null; if (t && t !== c.title && (await app.do('rename', { chat: c.id, title: t })) !== undefined) app.chats = app.chats.map((x) => (x.id === c.id ? { ...x, title: t } : x)); }
  async function forget(f: string) {
    if (!(await app.confirm('Remove this folder?', `${base(f)} and its chats are removed from Harness. Files on disk are not touched.`, 'Remove', true))) return;
    if ((await app.do('forget_folder', { path: f })) === undefined) return;
    app.folders = app.folders.filter((x) => x !== f); app.chats = app.chats.filter((c) => c.folder !== f);
    if (app.folder === f) app.newChat(app.folders[0] ?? null);
  }
  const auto = (n: HTMLInputElement) => { n.focus(); n.select(); };
</script>
<nav aria-label="Folders and chats">
  <div class="top"><div class="find"><Icon name="search" size={14} /><input bind:value={q} oninput={search} placeholder="Search chats" aria-label="Search chats" onkeydown={(e) => e.key === 'Escape' && ((q = ''), (found = null))} /></div></div>
  <div class="list">
    {#each groups as g (g.f)}
      {@const cap = more[g.f] || found ? 9999 : 6}
      <section>
        <div class="folder" class:now={g.f === app.folder} style:--accent={STRAPS[app.strap(g.f)][1]}><span class="tag"><i></i></span><button class="fname clip" title={g.f} onclick={() => app.newChat(g.f)}>{base(g.f)}</button>
          <Menu icon right label="Folder options" items={[...STRAPS.map(([name], n) => ({ label: name, on: app.strap(g.f) === n, run: () => app.save({ colors: { ...app.settings.colors, [g.f]: n } }) })), { label: 'Remove folder', danger: true, run: () => forget(g.f) }]}><Icon name="dots" /></Menu>
          <button class="quiet icon" title="New chat" aria-label="New chat in {base(g.f)}" onclick={() => app.newChat(g.f)}><Icon name="plus" /></button></div>
        {#each g.chats.slice(0, cap) as c (c.id)}
          {#if naming === c.id}<input class="field name" bind:value={name} use:auto onblur={() => rename(c)} onkeydown={(e) => { if (e.key === 'Enter') rename(c); if (e.key === 'Escape') naming = null; }} />
          {:else}
            <div class="chat" class:on={c.id === app.chatId} style:--accent={STRAPS[app.strap(g.f)][1]}><button class="open" onclick={() => app.openChat(c.id)} ondblclick={() => { naming = c.id; name = c.title; }} aria-current={c.id === app.chatId ? 'page' : undefined}><span class="clip grow">{c.title}</span>{#if c.waiting}<span class="need">Needs you</span>{:else if c.running}<Stitch width={22} />{/if}</button>
              <Menu icon right label="Chat options" items={[{ label: 'Rename', run: () => { naming = c.id; name = c.title; } }, { label: 'Delete', danger: true, run: () => app.removeChat(c) }]}><Icon name="dots" /></Menu></div>
          {/if}
        {/each}
        {#if g.chats.length > cap}<button class="quiet all" onclick={() => (more[g.f] = true)}>Show {g.chats.length - cap} more</button>{/if}
      </section>
    {/each}
    {#if found && !groups.length}<p class="faint none">No chats match “{q}”.</p>{/if}
  </div>
  <div class="foot"><button class="quiet grow" onclick={() => app.addFolder()}><Icon name="folder" />Open folder</button><button class="quiet icon" title="Settings (Ctrl+,)" aria-label="Settings" onclick={() => (app.overlay = 'settings')}><Icon name="gear" /></button></div>
</nav>
<style>
  nav { display: flex; flex-direction: column; width: 252px; margin-right: -8px; flex: none; }
  .top { padding: var(--s2); } .find { display: flex; align-items: center; gap: var(--s2); height: 32px; padding: 0 var(--s2); border-radius: var(--r2); color: var(--faint); } .find:focus-within, .find:hover { background: var(--bg); } .find input { width: 100%; border: 0; background: none; outline: none; color: var(--text); } .find input::placeholder { color: var(--faint); }
  .list { flex: 1; padding: 0 var(--s2); overflow-y: auto; } section { margin-bottom: var(--s4); }
  .folder { display: flex; align-items: center; height: 34px; } .fname { flex: 1; height: 100%; padding: 0 var(--s2); border: 0; border-radius: var(--r2); background: none; color: var(--muted); font: 700 15px var(--display); text-align: left; } .fname:hover { color: var(--text); } .tag { display: flex; justify-content: center; width: 8px; height: 20px; margin-left: 8px; border-radius: 3px; background: var(--accent); flex: none; } .tag i { height: 100%; border-left: 2px dashed var(--ink); opacity: .55; } .now .fname { color: var(--text); }
  .chat { display: flex; align-items: center; border-radius: var(--r2); } .chat:hover { background: var(--hover); } .chat.on { background: var(--raised); } .open { display: flex; flex: 1; align-items: center; gap: var(--s2); min-width: 0; height: 30px; padding: 0 var(--s2); border: 0; border-radius: var(--r2); background: none; color: var(--muted); text-align: left; } .on .open { color: var(--text); }
  .chat :global(.menu), .folder :global(.menu), .folder .icon { opacity: 0; } .chat :global(.menu) { width: 0; overflow: hidden; } .chat:hover :global(.menu), .chat:focus-within :global(.menu), .folder:hover :global(.menu), .folder:focus-within :global(.menu), .folder:hover .icon, .folder:focus-within .icon { opacity: 1; width: auto; overflow: visible; }
  .need { padding: 0 7px; border-radius: 9px; background: var(--accent); color: var(--ink); font: 700 11.5px/18px var(--display); flex: none; }
  .name { height: 30px; } .all { font-size: var(--t-small); color: var(--faint); } .none { padding: var(--s2); } .foot { display: flex; padding: var(--s2); }
</style>
