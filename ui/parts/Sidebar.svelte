<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { Archive, ArchiveRestore, ArrowLeft, Check, ChevronDown, Ellipsis, Folder, FolderPlus, Folders, MessageSquareText, Pencil, Pin, PinOff, Plus, Settings, SquarePen, Trash2, X } from '@lucide/svelte';
  import { Download, RefreshCw, RotateCw } from '@lucide/svelte';
  import mark from '../../src-tauri/icons/128x128.png';
  import { app, base, STRAPS, statusLabel, type Status } from '../lib/app.svelte';
  import type { Chat } from '../lib/types';
  import { projectLocations } from '../lib/projects';
  import Menu, { type Choice } from './Menu.svelte';
  import ModelLogo from './ModelLogo.svelte';
  import Avatar from './Avatar.svelte';
  import ProjectFolder from './ProjectFolder.svelte';

  let naming = $state<number | null>(null), name = $state(''), now = $state(Date.now()), list: HTMLElement;
  let color = $state<string | null>(null);
  const projects = $derived(app.view === 'projects');
  const archived = $derived(app.view === 'archive');
  const local = $derived(app.chats.filter(c => c.folder === app.folder));
  const others = $derived(app.groupStatus(app.chats.filter(c => c.folder !== app.folder)));
  const current = $derived(app.groupStatus(local.filter(c => c.id !== app.chatId)));
  const archivedStatus = $derived(app.groupStatus(local.filter(c => app.archive.includes(c.id))));
  const chats = $derived(local.filter(c => app.archive.includes(c.id) === archived)
    .sort((a, b) => Number(app.pins.includes(b.id)) - Number(app.pins.includes(a.id)) || b.updated - a.updated || b.id - a.id));
  const heading = $derived(projects ? 'Projects' : archived ? 'Archive' : app.folder ? base(app.folder) : 'Alloy');
  const locations = $derived(projectLocations(app.folders));
  const sticky = new Map<string, number>();
  let previousView = '';
  $effect(() => {
    const view = app.view, previous = previousView;
    previousView = view;
    if (!previous || !list || previous === view || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const offset = view === 'projects' || previous === 'archive' ? -6 : 6;
    const entering = list.animate([{ transform: 'translateX(' + offset + 'px)' }, { transform: 'none' }],
      { duration: 180, easing: 'cubic-bezier(.2,.7,.25,1)' });
    return () => entering.cancel();
  });
  onMount(() => {
    const interval = setInterval(() => now = Date.now(), 30_000);
    return () => clearInterval(interval);
  });
  $effect(() => {
    const view = app.view + (projects ? '' : app.folder);
    const id = app.chatId;
    void tick().then(() => {
      if (!list) return;
      list.scrollTop = sticky.get(view) ?? 0;
      const active = list.querySelector<HTMLElement>('[aria-current=true]');
      if (id && active) active.scrollIntoView({ block: 'nearest' });
    });
    return () => { if (list) sticky.set(view, list.scrollTop); };
  });
  const relative = (at: number) => {
    const mins = Math.max(0, Math.floor((now - at) / 60_000));
    if (mins < 1) return 'Now';
    if (mins < 60) return mins + 'm';
    if (mins < 1440) return Math.floor(mins / 60) + 'h';
    if (mins < 2880) return 'Yesterday';
    if (mins < 10080) return Math.floor(mins / 1440) + 'd';
    return new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short' });
  };
  async function rename(c: Chat) {
    if (naming !== c.id) return;
    const t = name.trim();
    naming = null;
    if (t && t !== c.title && await app.do('rename', { chat: c.id, title: t }) !== undefined) {
      app.chats = app.chats.map(x => x.id === c.id ? { ...x, title: t } : x);
    }
  }
  function options(c: Chat): Choice[] {
    const pinned = app.pins.includes(c.id);
    return [
      ...(!archived ? [{ label: pinned ? 'Unpin' : 'Pin', icon: pinned ? PinOff : Pin, run: () => app.togglePin(c.id) }] : []),
      { label: 'Rename', icon: Pencil, run: () => { naming = c.id; name = c.title; } },
      { label: archived ? 'Unarchive' : 'Archive', icon: archived ? ArchiveRestore : Archive, run: () => app.toggleArchive(c), disabled: c.running && !archived },
      { label: 'Delete chat', icon: Trash2, danger: true, disabled: c.running, divide: true, run: () => app.removeChat(c) },
    ];
  }
  function projectOptions(folder: string): Choice[] {
    return [
      { label: 'New chat', icon: SquarePen, run: () => app.newChat(folder) },
      { label: 'Project colour', icon: Folder, run: () => { color = color === folder ? null : folder; } },
      { label: 'Remove project', icon: Trash2, danger: true, divide: true, run: () => app.forget(folder) },
    ];
  }
  const headerOptions = $derived([
    { label: 'Switch project', icon: Folders, run: () => { app.view = 'projects'; } },
    { label: 'Open folder', icon: FolderPlus, run: () => app.addFolder() },
    { label: 'Archived chats', icon: Archive, divide: true, run: () => { app.view = 'archive'; } },
  ]);
  const auto = (el: HTMLInputElement) => { el.focus(); el.select(); };
  const profile = $derived(app.appearance.name || 'Local profile');
</script>
{#snippet dot(s: Status)}
  {#if s}<span class={['dot', s]} role="img" aria-label={statusLabel[s]} title={statusLabel[s]}></span>{/if}
{/snippet}
<nav aria-label="Workspace">
  <div class="rail">
    <button class="tool" aria-label="Conversations" aria-describedby={current ? 'conversation-status' : undefined} title="Conversations" aria-pressed={!projects} onclick={() => (app.view = 'chats')}>
      <MessageSquareText size={17} />{@render dot(current)}
    </button>
    <button class="tool" aria-label="Projects" aria-describedby={others ? 'project-status' : undefined} title="Projects" aria-pressed={projects} onclick={() => (app.view = 'projects')}>
      <Folders size={18} />{@render dot(others)}
    </button>
    <span hidden id="conversation-status">{statusLabel[current]}</span>
    <span hidden id="project-status">{statusLabel[others]}</span>
    <span class="grow"></span>
    <button class="tool update" class:ready={app.updatePhase === 'ready'}
      class:spinning={app.updatePhase === 'checking' || app.updatePhase === 'installing'}
      aria-label={app.updateLabel} title={app.updateLabel} disabled={app.updatePhase === 'installing'}
      onclick={() => app.updateAction()}>
      {#if app.updatePhase === 'ready'}
        <RotateCw size={17} /><span class="dot" aria-hidden="true"></span>
      {:else if app.updatePhase === 'downloading'}
        <Download size={17} />
        {#if app.updateProgress >= 0}<span class="update-progress" style:width={app.updateProgress + '%'}></span>{/if}
      {:else}
        <RefreshCw size={17} />
      {/if}
    </button>
    <button class="tool" aria-label="Settings" title="Settings (Ctrl+,)" onclick={() => app.settingsPage()}><Settings size={17} /></button>
    <button class="tool profile" aria-label="Local profile" title={profile} onclick={() => app.settingsPage('profile')}><Avatar /></button>
  </div>
  <div class="column" class:projects>
    <div class="head">
      {#if archived}
        <button class="quiet icon" aria-label="Back to conversations" title="Conversations" onclick={() => (app.view = 'chats')}><ArrowLeft size={15} /></button>
        <strong class="clip">{heading}</strong>
      {:else if projects}<strong class="clip">{heading}</strong>
      {:else}
        <Menu items={headerOptions} label="Project options" class="project-menu">
          {#if app.folder}<ProjectFolder color={STRAPS[app.strap(app.folder)][1]} open />{:else}<img src={mark} width="21" height="21" alt="" />{/if}<strong class="clip" title={app.folder ?? 'Alloy'}>{heading}</strong><ChevronDown size={12} />
          {@render dot(archivedStatus)}
        </Menu>
      {/if}
      <span class="grow"></span>
      {#if projects && app.folders.length}<button class="quiet icon compose" title="Open folder (Ctrl+O)" aria-label="Open folder" onclick={() => app.addFolder()}><Plus size={17} /></button>
      {:else if !projects && app.folder}<button class="quiet icon compose" title="New chat (Ctrl+N)" aria-label="New chat" onclick={() => app.newChat()}><SquarePen size={15} /></button>{/if}
    </div>

    <div class="list" bind:this={list} aria-label={projects ? 'Projects' : archived ? 'Archived chats' : 'Chats'}>
      {#if projects}
        {#each app.folders as f (f)}
          {const state = $derived(app.groupStatus(app.chats.filter(c => c.folder === f)))}
          {const active = $derived(f === app.folder)}
          <div class="item project-row" class:active class:busy={!!state}>
            <button class="project entry" title={f} aria-label={base(f) + ', ' + f + (state ? ', ' + statusLabel[state] : '')}
              aria-current={active} onclick={() => app.selectProject(f)}>
              <ProjectFolder color={STRAPS[app.strap(f)][1]} open={active} />
              <span class="grow details">
                <span class="title clip">{base(f)}</span>
                {#if state}
                  <span class={['meta', 'activity', state]}>{@render dot(state)}{statusLabel[state]}</span>
                {:else if locations.get(f)}
                  <span class="meta clip path"><bdi dir="ltr">{locations.get(f)}</bdi></span>
                {/if}
              </span>
              {#if active}<span class="current" aria-hidden="true"><Check size={16} /></span>{/if}
            </button>
            <Menu right icon label={'Options for ' + base(f)} items={projectOptions(f)} class="more"><Ellipsis size={15} /></Menu>
          </div>
          {#if color === f}<div class="swatches" role="group" aria-label={'Colour for ' + base(f)}>
            {#each STRAPS as [label, hex], index}<button aria-label={label} title={label} style:background-color={hex} aria-pressed={app.strap(f) === index} onclick={() => { void app.save({ colors: { ...app.settings.colors, [f]: index } }); color = null; }}></button>{/each}
            <button aria-label="Close colours" onclick={() => (color = null)}><X size={12} /></button>
          </div>{/if}
        {/each}
        <button class="quiet open-folder" onclick={() => app.addFolder()}><FolderPlus size={17} />Open folder</button>
      {:else}
        {#each chats as c (c.id)}
          {const m = $derived(app.settings.models.find(x => x.id === c.model))}
          {const state = $derived(app.status(c))}
          <div class="item" class:active={app.chatId === c.id}>
            {#if naming === c.id}
              <input class="field" aria-label="Chat title" {@attach auto} bind:value={name} onblur={() => rename(c)}
                onkeydown={e => { if (e.key === 'Enter') void rename(c); if (e.key === 'Escape') { e.stopPropagation(); naming = null; } }} />
            {:else}
              <button class="entry chat" title={c.title} aria-current={app.chatId === c.id} onclick={() => app.openChat(c.id)}
                ondblclick={() => { name = c.title; naming = c.id; }}>
                <span class="title">
                  {#if app.pins.includes(c.id)}<Pin size={11} color="var(--muted)" aria-label="Pinned" />{/if}
                  <span class="clip grow">{c.title || 'New chat'}</span>
                  {@render dot(state)}
                  <time title={new Date(c.updated).toLocaleString()}>{relative(c.updated)}</time>
                </span>
                <span class="meta">
                  <ModelLogo model={m} size={13} /><span class="clip">{m?.label || 'Model unavailable'}</span>
                  {#if state && state !== 'unread'}<span class={['state', state]}>{statusLabel[state]}</span>{/if}
                </span>
              </button>
              <Menu icon right label={'Options for ' + c.title} items={options(c)} class="more"><Ellipsis size={15} /></Menu>
            {/if}
          </div>
        {:else}
          <div class="empty">
            {#if archived}No archived chats
            {:else if !app.folder}<button class="quiet" onclick={() => app.addFolder()}><FolderPlus size={15} />Open folder</button>
            {:else}No conversations yet{/if}
          </div>
        {/each}
      {/if}
    </div>
  </div>
</nav>
<style>
  nav {
    display: flex; width: var(--side); flex-shrink: 0; min-height: 0; overflow: hidden;
    --faint: #a7b0bc; --muted: #c4cbd4;
    background: var(--sidebar-glass); box-shadow: var(--sidebar-edge);
  }
  .rail { position: relative; width: var(--rail); padding: 4px 0 9px; display: flex; flex-direction: column; align-items: center; gap: 5px; flex-shrink: 0; }
  .rail::after { content: ''; pointer-events: none; position: absolute; width: 1px; inset: 0 0 0 auto; background: linear-gradient(transparent,#ffffff11 45px,#ffffff0a 85%,transparent); }
  .tool { display: grid; place-items: center; position: relative; width: calc(var(--rail) * .78); aspect-ratio: 1; border-radius: 9px; color: var(--muted); }
  .tool:hover { background: var(--hover); color: var(--text); }
  .tool[aria-pressed=true] { color: var(--accent); background: color-mix(in srgb, var(--accent) 15%, transparent); }
  .tool .dot { position: absolute; top: 5px; right: 5px; box-shadow: 0 0 0 1px #171d25; }
  .update.ready { color: var(--accent); background: var(--accent-soft); }
  .update.ready:hover { background: color-mix(in srgb, var(--accent) 23%, transparent); }
  .update.ready .dot { background: var(--accent); }
  .update-progress { position: absolute; bottom: 1px; left: 0; height: 2px; border-radius: 2px; background: var(--accent); transition: width 150ms ease; }
  @media (prefers-reduced-motion: no-preference) { .update.spinning :global(svg) { animation: spin 1.2s linear infinite; } }
  .profile, .profile:hover { border-radius: 50%; }
  .profile:hover { box-shadow: 0 0 0 1px var(--accent); }
  .dot { display: inline-block; flex: none; width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
  .waiting, .paused { color: var(--warn); } .error { color: var(--bad); } .unread { color: var(--info); } .running { color: var(--accent); }
  .dot.running { background: transparent; border: 1.5px solid currentColor; border-left-color: transparent; width: 8px; height: 8px; animation: spin 1.3s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .column { flex: 1; display: flex; flex-direction: column; min-width: 0; }
  .head { display: flex; align-items: center; height: clamp(36px,2.77vw,50px); padding: 0 9px 0 11px; gap: 4px; flex-shrink: 0; }
  .head :global(.project-menu) { --folder-size: clamp(18px, 1.18vw, 23px); color: var(--faint); max-width: calc(100% - 34px); flex-shrink: 1; margin-left: -5px; padding: 0 5px; }
  .head strong { font-size: calc(var(--t-ui) + .5px); font-weight: 550; color: var(--text); }
  .head .compose { color: var(--accent); background: #d3e2f30e; height: 25px; width: 25px; }
  .head .compose:hover { color: var(--accent); background: var(--accent-soft); }
  .list { flex: 1; overflow: auto; overflow-x: hidden; min-height: 0; padding: 1px 5px 10px 3px; scrollbar-gutter: stable; }
  .item { border-radius: 9px; display: flex; align-items: center; position: relative; margin: 0 0 1px; min-height: 45px; transition: background var(--fast); }
  .item:hover, .item:focus-within { background: var(--hover); }
  .item.active { background: #cddbec21; }
  .entry { flex: 1; width: 100%; display: flex; flex-direction: column; justify-content: center; text-align: left; gap: 2px; padding: 7px 8px; color: #dce1e8; min-height: clamp(48px,3.35vw,65px); min-width: 0; }
  .entry:hover, .active .entry { color: #fafbfd; }
  .title, .meta { display: flex; align-items: center; gap: 6px; width: 100%; min-width: 0; }
  .title { line-height: 1.35; font-size: calc(var(--t-ui) + .35px); letter-spacing: -.08px; }
  .active .title { font-weight: 520; }
  .meta, time { font-weight: 400; font-size: var(--t-small); color: var(--faint); line-height: 1.35; }
  .meta { gap: 5px; }
  .meta :global(img), .meta :global(.logo) { opacity: .84; }
  time { flex: none; white-space: nowrap; font-size: calc(var(--t-small) - .5px); }
  .state { flex-shrink: 0; margin-left: auto; font-size: calc(var(--t-small) - .5px); }
  .item :global(.more) { position: absolute; right: 5px; top: 4px; width: 23px; height: 23px; opacity: 0; color: var(--muted); }
  .item:is(:hover, :focus-within) :global(.more), .item :global(.more[aria-expanded=true]) { opacity: 1; }
  .item:is(:hover, :focus-within) time, .item:has(:global(.more[aria-expanded=true])) time { opacity: 0; min-width: 24px; }
  .empty { color: var(--faint); padding: 10px 9px; font-size: var(--t-small); }
  @media (min-width: 1450px) {
    .entry { padding-inline: clamp(10px,.8vw,16px); min-height: clamp(52px,3.24vw,65px); }
    .head { padding-inline: 16px; }
    .head strong, .title { font-size: clamp(15px,.955vw,19px); }
    .title { font-weight: 380; }
    .tool :global(svg) { width: 22px; height: 22px; }
    .meta, time { font-size: clamp(13px,.78vw,15.5px); }
    .meta :global(img), .meta :global(.logo) { scale: 1.12; }
    .head .compose { width: 31px; height: 31px; }
    .head .compose :global(svg) { width: 19px; height: 19px; }
    .profile :global(.avatar) { scale: 1.28; }
    .tool .dot { top: 8px; right: 7px; width: 8px; height: 8px; }
    .rail { padding-top: 8px; }
  }

  .projects {
    --pad: clamp(10px, .75vw, 15px);
    --folder-size: clamp(20px, 1.3vw, 26px);
    --action: clamp(27px, 1.85vw, 34px);
    --tint: color-mix(in srgb, var(--accent) 80%, #d7efff);
    --gutter: clamp(4px, .3vw, 6px);
  }
  .projects .head { margin: 0 calc(var(--gutter) + 10px) 5px var(--gutter); padding-inline: var(--pad); height: clamp(39px, 2.8vw, 55px); }
  .projects .head strong { font-size: clamp(14px, .95vw, 19px); letter-spacing: -.025em; color: #f3f6fa; font-weight: 580; }
  .projects .head .compose { width: var(--action); height: var(--action); margin-right: -6px; border-radius: 9px; color: #d3dae2; background: #e3f2ff0d; box-shadow: inset 0 0 0 1px #daecff12; }
  .projects .head .compose:hover { color: white; background: var(--hover); box-shadow: inset 0 0 0 1px var(--line-strong); }
  .projects .list { padding-inline: var(--gutter); container-type: inline-size; }
  .project-row { border-radius: clamp(9px,.6vw,12px); margin-bottom: 2px; min-height: 0; }
  .project-row.active {
    background: linear-gradient(105deg, color-mix(in srgb, var(--accent) 16%, transparent), color-mix(in srgb, var(--accent) 6%, transparent)), #bacfe80a;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 17%, transparent);
  }
  .project-row .project {
    flex-direction: row; align-items: center; gap: clamp(10px, .7vw, 14px);
    padding: 6px calc(var(--action) + 9px) 6px var(--pad); border-radius: inherit;
    min-height: clamp(40px, 2.55vw, 52px); color: #e3e9f1;
  }
  .project .details { display: flex; align-items: center; gap: 8px; }
  .project .title { flex: 1; display: block; color: inherit; font-size: clamp(13.5px, .88vw, 17px); letter-spacing: -.012em; font-weight: 450; line-height: 1.35; }
  .project .meta { width: auto; font-size: clamp(11.5px, .73vw, 14px); line-height: 1.35; }
  .project .path { color: #9daaba; display: block; max-width: 43%; direction: rtl; text-align: right; }
  .project-row.active .project .title { color: #fff; font-weight: 560; }
  .project-row.active .path { color: #c0cdd8; }
  .project-row:hover .project { color: #fff; }
  .project .activity { flex: none; color: #cbd6e3; gap: 6px; white-space: nowrap; }
  .activity.waiting, .activity.paused { color: var(--warn); }
  .activity.error { color: var(--bad); }
  .activity.running { color: var(--tint); }
  .project-row .current, .project-row :global(.more) {
    position: absolute; right: 6px; top: 50%; transform: translateY(-50%);
    display: grid; place-items: center; width: var(--action); height: var(--action);
    transition: opacity 120ms var(--ease), background var(--fast);
  }
  .project-row .current { color: var(--tint); }
  .current :global(svg) { stroke-width: 2.4; }
  .project-row :global(.more svg) { width: 17px; height: 17px; }
  .project-row:is(:hover, :focus-within) .current, .project-row:has(:global(.more[aria-expanded=true])) .current { opacity: 0; }
  .swatches { display: flex; align-items: center; justify-content: space-between; max-width: 244px; margin: 2px 6px 6px; padding: 4px; background: #0002; border-radius: 9px; }
  .swatches button { display: grid; place-items: center; width: clamp(17px, 10.5%, 26px); height: 24px; background-clip: content-box; border-radius: 50%; }
  .swatches button:not(:last-child) { aspect-ratio: 1; height: auto; border: 3px solid transparent; }
  .swatches button[aria-pressed=true] { outline: 1px solid var(--text); outline-offset: -1px; }
  .swatches button:hover { box-shadow: 0 0 0 1px var(--muted); }
  .projects .open-folder { position: relative; width: 100%; justify-content: flex-start; margin-top: 13px; gap: clamp(10px,.7vw,14px); height: clamp(35px, 2.3vw, 43px); padding-inline: var(--pad); font-weight: 450; color: #b7c3d0; }
  .open-folder:not(:first-child)::before { content: ''; position: absolute; top: -7px; height: 1px; left: var(--pad); right: var(--pad); background: var(--line); }
  .open-folder :global(svg) { width: var(--folder-size); height: clamp(16px,1vw,20px); }
  .open-folder:hover { color: #fff; }
  @container (max-width: 226px) {
    .project .details { flex-direction: column; align-items: start; gap: 1px; }
    .project .title, .project .path { flex: none; width: 100%; max-width: 100%; text-align: left; }
  }
  @container (min-width: 227px) and (max-width: 284px) {
    .project-row .project { gap: 8px; }
    .project .details { gap: 6px; }
    .project-row.busy .project { padding-block: 3px; }
    .busy .project .details { flex-direction: column; align-items: start; gap: 0; }
    .busy .project .title { flex: none; width: 100%; }
    .busy .project .meta, .busy .project .title { line-height: 1.28; }
  }
  @media (max-width: 980px) {
    .projects { --pad: 7px; --folder-size: 19px; --action: 22px; }
    .project-row .project { gap: 7px; padding-right: 28px; }
    .project .title { font-size: 12.5px; }
    .project .meta { font-size: 11px; }
    .project-row .current, .project-row :global(.more) { right: 3px; }
    .projects .open-folder { gap: 7px; }
  }
</style>
