<script lang="ts">
  import { ArchiveRestore, CircleUserRound, DatabaseBackup, Gauge, Globe, ListChecks, Palette, Plug, RadioTower, ShieldCheck, X } from '@lucide/svelte';
  import { app, base } from '../lib/app.svelte';
  import { effortFor, enabled, providerLabel, remote } from '../lib/models';
  import logo from '../../src-tauri/icons/128x128.png';
  import wordmark from '../../src-tauri/icons/wordmark.svg';
  import Appearance from './Appearance.svelte';
  import Connections from './Connections.svelte';
  import KeyField from './KeyField.svelte';
  import Profile from './Profile.svelte';
  import Servers from './Servers.svelte';

  const tabs = [
    { id: 'appearance', title: 'Appearance', glyph: Palette },
    { id: 'profile', title: 'Profile', glyph: CircleUserRound },
    { id: 'models', title: 'Connections', glyph: Plug },
    { id: 'instructions', title: 'Instructions', glyph: ListChecks },
    { id: 'permissions', title: 'Permissions', glyph: ShieldCheck },
    { id: 'mcp', title: 'MCP servers', glyph: RadioTower },
    { id: 'web', title: 'Web search', glyph: Globe },
    { id: 'limits', title: 'Limits', glyph: Gauge },
    { id: 'backup', title: 'Backups', glyph: DatabaseBackup },
  ];
  let agents = $state(''), loadingAgents = $state(false), agentError = $state(false);
  let rules = $state.raw<[string, string, string][]>([]), readFolders = $state<string[]>([]);
  const s = $derived(app.settings);
  const reviewers = $derived(s.models.filter(m => enabled(m) && s.providers.some(p => p.id === m.provider)));
  const reviewer = $derived(reviewers.find(m => m.id === s.reviewer_model));
  const sameReviewer = $derived(!!reviewer && !!app.model && remote(reviewer).toLowerCase() === remote(app.model).toLowerCase());
  async function selectReviewer(id: string) {
    const model = reviewers.find(m => m.id === id);
    await app.save({ reviewer_model: model?.id ?? null, reviewer_effort: effortFor(model, 'low') });
  }
  const title = $derived(tabs.find(t => t.id === app.section)?.title);
  let request = 0;
  async function load() {
    const n = ++request, chat = app.chatId;
    const [always, grants] = await Promise.all([app.do<typeof rules>('allows'), chat ? app.do<string[]>('read_folders', { chat }) : []]);
    if (n === request) { rules = always ?? []; readFolders = grants ?? []; }
  }
  async function instructions(folder: string) {
    loadingAgents = true;
    const t = await app.do<string | null>('agents_get', { folder });
    if (app.folder === folder) { agents = t ?? ''; agentError = t === undefined; loadingAgents = false; }
  }
  $effect(() => {
    if (app.section === 'instructions' && app.folder) void instructions(app.folder);
    if (app.section === 'permissions') void load();
  });
  async function write() {
    if (await app.do('agents_set', { folder: app.folder, text: agents }) !== undefined) {
      app.say('Saved AGENTS.md'); void app.refresh();
    }
  }
  const focus = (el: HTMLElement) => el.focus({ preventScroll: true });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (outside click supplements Escape and the close button) -->
<div class="veil" onclick={e => { if (e.target === e.currentTarget) app.closeOverlay(); }}>
  <div class="sheet sheet-glass" role="dialog" aria-modal="true" aria-label="Settings">
    <div class="tabs">
      <h2>Settings</h2>
      {#each tabs as t}
        <button class:on={app.section === t.id} aria-label={t.title} title={t.title} aria-current={app.section === t.id} onclick={() => (app.section = t.id)}>
          <t.glyph size={16} /><span>{t.title}</span>
        </button>
      {/each}
      <span class="grow"></span>
      <div class="faint ver" title={'Alloy ' + app.version}>
        <img alt="" src={logo} width="26" height="26" />
        <img class="brand" alt="Alloy" src={wordmark} width="76" height="9" />
        <span>{app.version}</span>
      </div>
    </div>
    <div class="page">
      <header class="row"><h2 class="grow">{title}</h2><button class="quiet icon" aria-label="Close settings" {@attach focus} onclick={() => app.closeOverlay()}><X size={17} /></button></header>
      {#key app.section}
      <section>
        {#if app.section === 'appearance'}<Appearance />
        {:else if app.section === 'profile'}<Profile />
        {:else if app.section === 'models'}<Connections />
        {:else if app.section === 'instructions'}
          <div>
            <h3>For every project</h3>
            <textarea class="field" rows="5" value={s.instructions} onchange={e => app.save({ instructions: e.currentTarget.value })} aria-label="Global instructions" placeholder="How should Alloy work with you?"></textarea>
          </div>
          {#if app.folder}
            <div class="block">
              <h3>For {base(app.folder)}</h3>
              <p>Alloy reads AGENTS.md from the project folder. Save to update that file.</p>
              <textarea class="field mono" rows="10" bind:value={agents} disabled={loadingAgents || agentError} aria-label="AGENTS.md"></textarea>
              <div class="row end"><button class="btn primary" disabled={loadingAgents || agentError} onclick={write}>Save AGENTS.md</button></div>
            </div>
          {/if}
        {:else if app.section === 'permissions'}
          <div>
            <h3>Default permissions</h3>
            <select class="field" aria-label="Default permissions" value={app.defaultMode} onchange={e => app.setDefaultMode(e.currentTarget.value)}>
              <option value="smart">Smart Auto</option>
              <option value="ai_review">AI Review</option>
              <option value="ask">Ask</option>
            </select>
            <p>Applies to new chats and chats reopened after quitting. Use the menu next to Plan to override it for one chat. Plan is always read-only.</p>
            <dl>
              <dt>Ask</dt><dd>Review file edits and actions without a saved rule.</dd>
              <dt>Smart Auto</dt><dd>Allow routine project reads, Git checks and source file additions. Removing or replacing content, installs, builds, tests, other shell commands and external tools still need approval. Saved rules are ignored.</dd>
              <dt>AI Review</dt><dd>Use Smart Auto and send eligible approval requests to your chosen reviewer. Sensitive actions and uncertain decisions still come to you.</dd>
              <dt>Auto edits</dt><dd>Allow file edits, including rewrites. Other actions follow your saved rules.</dd>
              <dt>Full Access</dt><dd>Allow commands, installations, deletions and connected tools without prompts, including outside the project. Runs with your Windows permissions. Available per chat until you quit.</dd>
            </dl>
          </div>
          <div class="block">
            <h3>AI Review</h3>
            <label class="lbl" for="reviewer-model">Reviewer model</label>
            <select id="reviewer-model" class="field" value={reviewer?.id ?? ''} onchange={e => selectReviewer(e.currentTarget.value)}>
              <option value="">Ask me directly</option>
              {#each reviewers as m (m.id)}
                <option value={m.id}>{m.label} · {providerLabel(s.providers.find(p => p.id === m.provider))}</option>
              {/each}
            </select>
            {#if reviewer && reviewer.reasoning !== 'none' && reviewer.efforts.length}
              <label class="lbl" for="reviewer-effort">Reviewer reasoning effort</label>
              <select id="reviewer-effort" class="field" value={effortFor(reviewer, s.reviewer_effort)} onchange={e => app.save({ reviewer_effort: e.currentTarget.value })}>
                {#each reviewer.efforts as effort}<option value={effort}>{effort}</option>{/each}
              </select>
            {/if}
            {#if s.reviewer_model && !reviewer}
              <p role="status">The saved reviewer is unavailable. Alloy will ask you until you choose another model.</p>
            {:else if sameReviewer}
              <p role="status">This is also your working model. Choose a different reviewer or Alloy will ask you directly.</p>
            {/if}
            <p>AI Review sends your current task text, recent tool names and outcomes, and the proposed action or file diff to this connection. API charges or subscription limits may apply.</p>
            <p>The reviewer has no tools and can approve only one action at a time. Alloy asks you if the reviewer is unavailable, times out or returns an unclear answer. Review decisions appear in chat activity.</p>
            <p>Project scripts, installs, destructive commands, external tools and access outside the project still require your approval.</p>
          </div>
          <div class="block">
            <h3>Read-only folders for this chat session</h3>
            <p>Smart Auto and AI Review can ask for one read or access to a folder and its subfolders until you quit or change permission mode.</p>
            {#if readFolders.length}
              <div class="cards">
                {#each readFolders as folder}
                  <div><bdi class="mono grow selectable">{folder}</bdi>
                    <button class="btn" onclick={async () => { await app.do('revoke_read', { chat: app.chatId, folder }); await load(); }}>Revoke</button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
          <div class="block">
            <h3>Always allowed</h3>
            {#if !rules.length}<p>No saved rules. Choose “Always allow” when approving a command, site or tool to save one.</p>{/if}
            <div class="cards">
              {#each rules as [folder, kind, value]}
                <div>
                  <span class="grow"><span class="mono selectable">{kind === 'search' ? 'Web search' : value}</span>
                    <span class="faint clip">{kind === 'command' ? 'Command in ' + folder : kind === 'site' ? 'Site' : kind === 'mcp' ? 'MCP tool' : 'Every search'}</span>
                  </span>
                  <button class="btn" onclick={async () => { await app.do('disallow', { folder, kind, value }); await load(); }}>Remove</button>
                </div>
              {/each}
            </div>
          </div>
        {:else if app.section === 'mcp'}
          <div class="server-page"><Servers /></div>
        {:else if app.section === 'web'}
          <p>Search uses a separate API key. Each search requires approval unless you have an applicable saved rule.</p>
          <div><label class="lbl" for="search">Search provider</label>
            <select id="search" class="field" value={s.search_provider} onchange={e => app.save({ search_provider: e.currentTarget.value })}>
              <option value="brave">Brave Search</option><option value="tavily">Tavily</option>
            </select>
          </div>
          {#key s.search_provider}<KeyField name={'search-' + s.search_provider} />{/key}
        {:else if app.section === 'limits'}
          <div class="setting-row"><div><label for="lim">Spending limit per task</label><p>Estimated API cost in USD. Leave blank for no limit.</p></div>
            <input id="lim" class="field narrow" type="number" min="0.01" step="0.01" placeholder="No limit" value={s.task_limit ?? ''} onchange={e => app.save({ task_limit: e.currentTarget.value ? Math.max(.01, e.currentTarget.valueAsNumber || 0) : null })} />
          </div>
          <div class="setting-row block"><div><label for="cmp">Summarise earlier messages</label><p>Token threshold for long conversations.</p></div>
            <input id="cmp" class="field narrow" type="number" min="10000" step="10000" value={s.compact_at} onchange={e => app.save({ compact_at: Math.max(10000, Math.round(e.currentTarget.valueAsNumber) || 200000) })} />
          </div>
          <div class="setting-row block"><div><label for="cto">Command timeout</label><p>Stop commands after this many seconds.</p></div>
            <input id="cto" class="field narrow" type="number" min="5" max="600" value={s.command_timeout} onchange={e => app.save({ command_timeout: Math.min(600, Math.max(5, Math.round(e.currentTarget.valueAsNumber) || 120)) })} />
          </div>
        {:else}
          <div><h3>Local backup</h3><p>Save your projects, conversations, drafts, images, approvals and settings in one database. Project files, API keys and session-only grants stay out of the backup.</p></div>
          <div class="row">
            <button class="btn primary" onclick={() => app.exportBackup()}>Export backup</button>
            <button class="btn" onclick={() => app.importBackup()}><ArchiveRestore size={15} />Restore backup</button>
          </div>
        {/if}
      </section>
      {/key}
    </div>
  </div>
</div>

<style>
  .sheet { display: flex; width: min(840px,calc(100vw - 42px)); height: min(648px,calc(100vh - 44px)); border-radius: 21px; overflow: hidden; background: linear-gradient(127deg,#2530405e,transparent 58%),#191d22ee; animation: rise var(--slow) var(--ease); }
  .tabs { display: flex; flex-direction: column; flex: none; width: 194px; padding: 21px 12px 15px; background: #070d132b; border-right: 1px solid var(--line); overflow-y: auto; gap: 3px; }
  .tabs h2 { padding: 0 11px 15px; font-size: 18px; letter-spacing: -.45px; }
  .tabs button { display: flex; align-items: center; flex-shrink: 0; gap: 11px; height: 36px; border-radius: 9px; color: var(--muted); padding: 0 12px; }
  .tabs button:hover { color: var(--text); background: var(--hover); }
  .tabs .on, .tabs .on:hover { color: var(--accent); background: var(--accent-soft); font-weight: 540; }
  .tabs .ver { display:flex; gap:7px; align-items:center; padding: 14px 5px 0; font-size: var(--t-small); }
  .ver .brand { opacity:.9; width:min(72px,40%); height:auto; }
  .page { display: flex; flex-direction: column; min-width: 0; flex: 1; }
  header { padding: 17px 18px 16px 27px; flex: none; }
  header h2 { font-size: 19px; font-weight: 560; letter-spacing: -.55px; }
  section { min-height: 0; flex: 1; display: flex; flex-direction: column; gap: 22px; overflow-y: auto; padding: 3px 25px 26px 27px; scrollbar-gutter: stable; animation: fade var(--fast); }
  section > :global(*) { flex-shrink: 0; }
  section :global(h3), label { font-size: calc(var(--t-ui) + 1px); font-weight: 540; }
  section :global(p) { color: var(--muted); font-size: var(--t-ui); line-height: 1.58; overflow-wrap: anywhere; }
  section :global(p.good) { color: var(--good); } section :global(p.bad) { color: var(--bad); }
  section :global(strong + p), section :global(label + p), h3 + p { margin-top: 4px; font-size: var(--t-small); color: var(--faint); }
  section :global(.block) { padding-top: 18px; border-top: 1px solid var(--line); }
  section :global(.setting-row) { display: flex; align-items: center; gap: 14px; justify-content: space-between; }
  section :global(.toggle) { display: flex; width: 35px; height: 20px; border-radius: 999px; padding: 3px; background: var(--line-strong); flex-shrink: 0; }
  section :global(.toggle)::after { content: ''; width: 14px; height: 14px; background: var(--text); border-radius: 50%; transition: transform var(--fast); }
  section :global(.toggle[aria-checked=true]) { background: var(--accent); }
  section :global(.toggle[aria-checked=true])::after { background: var(--ink); transform: translateX(15px); }
  .server-page { display: flex; flex-direction: column; gap: 12px; }
  textarea, .end, .cards:not(:empty) { margin-top: 10px; }
  .end { justify-content: flex-end; }
  #reviewer-model, #reviewer-effort { margin-bottom: 10px; }
  label[for='reviewer-model'] { display: block; margin-top: 12px; }
  .narrow { flex: none; width: 110px; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 12px 20px; margin: 15px 0 0; }
  dt { font-weight: 520; } dd { margin: 0; color: var(--muted); }
  .cards > div { display: flex; gap: 10px; align-items: center; padding: 10px 0; overflow-wrap: anywhere; }
  .cards > div + div { border-top: 1px solid var(--line); }
  .cards .faint { display: block; font-size: var(--t-small); }
  @media (max-width: 790px) {
    .sheet { width: calc(100vw - 22px); } .tabs { width: 160px; padding-inline: 8px; }
    section { padding-inline: 18px 13px; } header { padding-inline: 18px 10px; }
  }
  @media (max-height: 585px) {
    .sheet { height: calc(100vh - 24px); } .tabs button { height: 31px; } .tabs { padding-block: 14px; } header { padding-block: 11px; }
  }
  @media (max-width: 650px) {
    .tabs { width: 52px; padding: 8px; scrollbar-width: none; }
    .tabs h2, .tabs button span, .tabs .ver span, .tabs .brand { display: none; }
    .tabs button { padding: 0; justify-content: center; }
    .tabs .ver { padding: 8px 0 0; justify-content: center; }
    section { padding: 1px 12px 14px 14px; gap: 16px; }
    section :global(.setting-row) { gap: 8px; }
    header { padding: 8px 10px 8px 14px; }
    header h2 { font-size: 16px; }
  }
</style>
