<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { ArrowLeft, Cable, LoaderCircle, Plus, RefreshCw, Search, SlidersHorizontal } from '@lucide/svelte';
  import { app } from '../lib/app.svelte';
  import { effortFor, keyFor, manualModel, remote } from '../lib/models';
  import type { Discovery, Model, Provider } from '../lib/types';
  import KeyField from './KeyField.svelte';
  import ModelEditor from './ModelEditor.svelte';
  import ModelLogo from './ModelLogo.svelte';

  const s = $derived(app.settings);
  let selected = $state(untrack(() => app.provider?.id ?? app.settings.providers[0]?.id ?? ''));
  let name = $state(''), endpoint = $state(''), adding = $state(false);
  let problem = $state(''), busy = $state(''), query = $state('');
  let catalog = $state.raw<Record<string, Discovery>>({});
  let edit = $state.raw<{ initial: Model; fresh: boolean } | null>(null);
  const p = $derived(s.providers.find(p => p.id === selected));
  const result = $derived(catalog[selected]);
  const configured = $derived(s.models.filter(m => m.provider === selected));
  const candidates = $derived([...configured, ...(result?.models ?? []).filter(m => !configured.some(x => remote(x) === remote(m)))]);
  const filtered = $derived(candidates.filter(m => (m.label + ' ' + remote(m)).toLowerCase().includes(query.trim().toLowerCase())));
  const vision = $derived(app.models.filter(m => m.images && s.providers.find(p => p.id === m.provider)?.kind === 'api'));
  const label = (m: Model) => m.label + ' · ' + (s.providers.find(p => p.id === m.provider)?.name ?? '');
  let top: HTMLElement;

  function select(id: string) {
    selected = id; adding = false; name = ''; endpoint = ''; query = ''; edit = null; problem = '';
  }
  async function add(e: SubmitEvent) {
    e.preventDefault();
    let url: URL;
    try { url = new URL(endpoint.trim()); } catch { problem = 'Enter a valid API address.'; return; }
    if (url.username || url.password || url.search || url.hash) {
      problem = 'Use the base address only. Save the API key separately.'; return;
    }
    const p: Provider = {
      id: 'api-' + crypto.randomUUID(), name: name.trim(), base: endpoint.trim().replace(/\/+$/, ''), kind: 'api',
    };
    if (await app.save({ providers: [...s.providers, p] })) select(p.id);
  }
  async function discover(connection: Provider) {
    const provider = connection.id;
    busy = provider; problem = '';
    try {
      const current = await invoke<Discovery>('discover', { provider });
      catalog = { ...catalog, [provider]: current };
      app.recordLimits(provider, current.limits);
    } catch (e) { if (selected === provider) problem = String(e); }
    finally { busy = ''; }
  }
  async function toggle(m: Model) {
    const next = { ...m, enabled: !m.enabled };
    const models = s.models.some(x => x.id === m.id) ? s.models.map(x => x.id === m.id ? next : x) : [...s.models, next];
    await app.save({
      models,
      ...(!next.enabled && m.id === s.vision_model ? { vision_model: null } : {}),
    });
  }
  function changeDefault(id: string) {
    void app.save({ model: id, effort: effortFor(app.models.find(m => m.id === id), s.effort) });
  }
  function openEditor(m: Model, fresh = false) {
    const saved = configured.find(x => x.id === m.id);
    edit = { initial: saved ?? { ...m, enabled: true }, fresh };
    void tick().then(() => top?.scrollIntoView({ block: 'start' }));
  }
</script>

<div class="top" bind:this={top}>
{#if adding}
  <form onsubmit={add}>
    <div class="row"><button type="button" class="quiet icon" aria-label="Back to connections" onclick={() => select(selected)}><ArrowLeft size={16} /></button><h3>New API connection</h3></div>
    <div><label class="lbl" for="provider-name">Connection name</label>
      <input class="field" id="provider-name" placeholder="My compatible API" required bind:value={name} />
    </div>
    <div><label class="lbl" for="endpoint">Base URL</label>
      <input class="field mono" id="endpoint" type="url" required placeholder="https://example.com/v1" spellcheck="false" bind:value={endpoint} />
    </div>
    <p>Use an OpenAI-compatible chat completions endpoint. HTTPS is required except on this computer. You can save the API key on the next screen.</p>
    {#if problem}<p class="bad" role="alert">{problem}</p>{/if}
    <div class="row end"><button type="button" class="btn" onclick={() => select(selected)}>Cancel</button><button class="btn primary" disabled={!name.trim() || !endpoint.trim()}>Add connection</button></div>
  </form>
{:else if edit && p}
  <ModelEditor provider={p} initial={edit.initial} fresh={edit.fresh} close={() => edit = null} />
{:else}
  <div class="row select">
    <select class="field" aria-label="Connection" value={selected} onchange={e => select(e.currentTarget.value)}>
      {#each s.providers as provider}
        <option value={provider.id}>{provider.name} · {provider.kind === 'api' ? 'API' : 'Subscription'}</option>
      {/each}
    </select>
    <button class="btn" onclick={() => { adding = true; problem = ''; }}><Plus size={14} />Add API</button>
  </div>
  {#if p}
    <div class="connection">
      <div class="row summary">
        {#if p.kind === 'api'}<Cable size={17} color="var(--muted)" />
        {:else}<ModelLogo provider={p} size={19} />{/if}
        <span class="grow">
          {#if p.kind === 'api'}<span class="mono clip selectable" title={p.base}>{p.base}</span>
          {:else}<strong>{p.kind === 'codex' ? 'Codex CLI' : 'Claude Code CLI'}</strong>{/if}
        </span>
        <button class="btn" disabled={!!busy} onclick={() => discover(p!)}>
          {#if busy === p.id}<LoaderCircle class="spinner" size={14} />Checking…
          {:else}<RefreshCw size={13} />{result ? 'Refresh models' : p.kind === 'api' ? 'Fetch models' : 'Check sign-in'}{/if}
        </button>
      </div>
      {#if p.kind === 'api'}
        {#key selected}<KeyField name={keyFor(selected)} />{/key}
      {:else}
        <p>Use your signed-in {p.kind === 'codex' ? 'ChatGPT' : 'Claude'} subscription. Sign in with
          <code>{p.kind === 'codex' ? 'codex login' : 'claude auth login'}</code> from a terminal. Alloy never switches to API billing.</p>
      {/if}
      {#if problem}<p class="bad selectable" role="alert">{problem}</p>
      {:else if result}<p class="good" role="status">{result.status || 'Connected'}</p>{/if}
    </div>
    <div>
      <div class="row model-head">
        <h3 class="grow">Models in the picker</h3>
        <button class="quiet add" onclick={() => openEditor(manualModel(p!, '', s.models), true)}><Plus size={14} />Add exact ID</button>
      </div>
      <div class="catalog">
        <label class="row filter"><Search size={14} /><input type="search" bind:value={query} placeholder="Search models by name or ID" aria-label="Search models" /></label>
        <div class="models">
          {#each filtered as m (m.id)}
            <div class="line">
              <label class="check" title="Show in model picker">
                <input type="checkbox" checked={m.enabled} aria-label={'Enable ' + m.label} onchange={() => toggle(m)} />
              </label>
              <button class="row grow configure" aria-label={'Edit ' + m.label} onclick={() => openEditor(m)}>
                <ModelLogo model={m} size={18} />
                <span class="grow"><span class="clip">{m.label}</span>
                  {#if m.label !== remote(m)}<small class="mono clip" title={remote(m)}>{remote(m)}</small>{/if}
                </span>
                <SlidersHorizontal size={14} color="var(--faint)" />
              </button>
            </div>
          {:else}
            <p class="empty">{query ? 'No matching models' : result ? 'No models reported. Add an exact ID.' : 'Fetch available models or add a model by its exact ID.'}</p>
          {/each}
        </div>
      </div>
    </div>
    <div class="defaults">
      <div>
        <label class="lbl" for="default-model">Global fallback for new chats</label>
        <select id="default-model" class="field" value={s.model} onchange={e => changeDefault(e.currentTarget.value)}>
          {#if !app.models.some(m => m.id === s.model)}<option value={s.model} disabled>Choose an enabled model</option>{/if}
          {#each app.models as m}<option value={m.id}>{label(m)}</option>{/each}
        </select>
      </div>
      <div>
        <label class="lbl" for="vision">Vision model for API chats</label>
        <select id="vision" class="field" value={s.vision_model ?? ''} onchange={e => app.save({ vision_model: e.currentTarget.value || null })}>
          <option value="">None</option>
          {#each vision as m}<option value={m.id}>{label(m)}</option>{/each}
        </select>
      </div>
    </div>
    <p>Each project remembers its last model. Hiding a model keeps its existing chats available. Choose a replacement for new chats in the picker.</p>
    {#if s.vision_model}<p>When an API model cannot see images, the vision model will receive them and may charge for the description.</p>{/if}
  {/if}
{/if}
</div>
<style>
  .top, form { display: flex; flex-direction: column; min-width: 0; gap: 16px; }
  .connection { display: grid; grid-template-columns: minmax(0,1fr); gap: 12px; }
  .summary .clip { display: block; color: var(--muted); font-size: var(--t-small); }
  .summary .btn { font-size: var(--t-small); }
  code { user-select: text; color: var(--text); }
  .summary :global(.spinner) { animation: turn .9s linear infinite; }
  @keyframes turn { to { transform: rotate(1turn); } }
  .model-head { margin: 0 0 6px; }
  .add { color: var(--accent); margin-right: -6px; }
  .catalog { background: #070d122e; border-radius: 12px; border: 1px solid var(--line); overflow: hidden; }
  .filter { border-bottom: 1px solid var(--line); padding: 8px 12px; color: var(--faint); }
  input[type=search] { border: 0; outline: 0; padding: 0; background: none; flex: 1; color: var(--text); }
  .filter:focus-within { border-color: var(--accent); }
  .models { max-height: min(230px, 30vh); overflow: auto; overscroll-behavior: contain; }
  .line { display: flex; align-items: stretch; min-height: 45px; }
  .line + .line { border-top: 1px solid var(--line); }
  .check { display: grid; place-items: center; padding-inline: 12px; cursor: pointer; }
  .check input { width: 14px; height: 14px; }
  .configure { text-align: left; padding: 7px 12px 7px 2px; gap: 11px; }
  .configure .clip { display: block; }
  .configure small { color: var(--faint); font-size: 11px; margin-top: 1px; }
  .line:hover { background: var(--hover); }
  .empty { padding: 20px; text-align: center; }
  .defaults { display: grid; grid-template-columns: repeat(2,minmax(0,1fr)); gap: 12px; }
  .defaults .field { font-size: var(--t-small); }
  .end { justify-content: flex-end; }
  @media (max-width: 800px) { .defaults { grid-template-columns: 1fr; } }
</style>
