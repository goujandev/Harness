<script lang="ts">
  import { app, base, effortName } from '../lib/app.svelte';
  import type { Model } from '../lib/types';
  import Icon from './Icon.svelte';
  import Servers from './Servers.svelte';
  const tabs = [['models', 'Models'], ['instructions', 'Instructions'], ['permissions', 'Permissions'], ['mcp', 'MCP servers'], ['web', 'Web search'], ['limits', 'Limits'], ['backup', 'Backup']];
  let secret = $state<Record<string, string>>({}), agents = $state(''), rules = $state.raw<[string, string, string][]>([]), edit = $state<Model | null>(null), orig = $state(''), prov = $state({ name: '', base: '' }), adding = $state(false);
  const s = $derived(app.settings);
  const keyOf = (p: string) => (p === 'near' ? 'near-api-key' : `provider-${p}`);
  async function saveKey(name: string) { const k = await app.do<Record<string, boolean>>('set_key', { name, value: secret[name] ?? '' }); if (k) { app.keys = k; secret[name] = ''; app.say('Saved in Credential Manager'); } }
  async function dropKey(name: string) { if (await app.confirm('Remove this key?', 'It is deleted from Credential Manager.', 'Remove', true)) { const k = await app.do<Record<string, boolean>>('set_key', { name, value: '' }); if (k) app.keys = k; } }
  $effect(() => { if (app.section === 'instructions' && app.folder) void app.do<string | null>('agents_get', { folder: app.folder }).then((t) => (agents = t ?? '')); if (app.section === 'permissions') void load(); });
  const load = async () => { rules = (await app.do('allows')) ?? []; };
  function saveModel(e: Event) { e.preventDefault(); if (!edit) return; const m = $state.snapshot(edit) as Model; m.label ||= base(m.id); void app.save({ models: orig ? s.models.map((x) => (x.id === orig ? m : x)) : [...s.models, m] }); edit = null; }
  function addProvider(e: Event) { e.preventDefault(); const id = prov.name.toLowerCase().replace(/[^a-z0-9]+/g, '-') + '-' + Date.now().toString(36); void app.save({ providers: [...s.providers, { id, name: prov.name, base: prov.base.trim() }] }); prov = { name: '', base: '' }; adding = false; }
  const fresh = (): Model => ({ id: '', provider: s.providers[0].id, label: '', context: 128000, price_in: 0, price_out: 0, price_cached: 0, images: false, efforts: [] });
  async function restore() { if (!(await app.confirm('Replace everything with a backup?', 'All current chats and settings are replaced. API keys stay as they are.', 'Choose backup', true))) return; if (await app.do<boolean>('import_backup')) location.reload(); }
</script>
{#snippet key(name: string, label: string)}
  <div class="key"><label class="lbl" for={name}>{label}</label>
    <div class="row"><input id={name} class="field" type="password" autocomplete="off" placeholder={app.keys[name] ? 'Saved. Paste a new one to replace it.' : 'Paste key'} bind:value={secret[name]} onkeydown={(e) => e.key === 'Enter' && secret[name] && saveKey(name)} /><button class="btn" disabled={!secret[name]} onclick={() => saveKey(name)}>Save</button>{#if app.keys[name]}<button class="btn danger" onclick={() => dropKey(name)}>Remove</button>{/if}</div></div>
{/snippet}
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="veil" onclick={(e) => e.target === e.currentTarget && (app.overlay = null)}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label="Settings">
    <div class="tabs"><h2>Settings</h2>{#each tabs as [id, name]}<button class:on={app.section === id} onclick={() => { app.section = id; edit = null; }}>{name}</button>{/each}<span class="grow"></span><span class="faint ver">Harness {app.version}</span></div>
    <div class="page">
      <button class="quiet icon close" aria-label="Close settings" onclick={() => (app.overlay = null)}><Icon name="x" /></button>
      {#if app.section === 'models'}
        {#if edit}
          <h3>{orig ? 'Edit model' : 'Add model'}</h3>
          <form onsubmit={saveModel}>
            <div><label class="lbl" for="mid">Model ID</label><input id="mid" class="field mono" required bind:value={edit.id} placeholder="organisation/model-name" /></div>
            <div class="two"><div><label class="lbl" for="mlabel">Name shown</label><input id="mlabel" class="field" bind:value={edit.label} /></div><div><label class="lbl" for="mprov">Provider</label><select id="mprov" class="field" bind:value={edit.provider}>{#each s.providers as p}<option value={p.id}>{p.name}</option>{/each}</select></div></div>
            <div class="two"><div><label class="lbl" for="mctx">Context size (tokens)</label><input id="mctx" class="field" type="number" min="4000" bind:value={edit.context} /></div><div><label class="lbl" for="mpi">Input $ per 1M</label><input id="mpi" class="field" type="number" step="any" min="0" bind:value={edit.price_in} /></div><div><label class="lbl" for="mpc">Cached input $</label><input id="mpc" class="field" type="number" step="any" min="0" bind:value={edit.price_cached} /></div><div><label class="lbl" for="mpo">Output $</label><input id="mpo" class="field" type="number" step="any" min="0" bind:value={edit.price_out} /></div></div>
            <label class="row"><input type="checkbox" bind:checked={edit.images} />Can see images</label>
            <fieldset><legend class="lbl">Reasoning levels this API accepts</legend><div class="row wrap">{#each ['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max'] as e}<label class="row"><input type="checkbox" value={e} bind:group={edit.efforts} />{effortName(e)}</label>{/each}</div></fieldset>
            <div class="row end">{#if orig && s.models.length > 1}<button type="button" class="btn danger" onclick={() => { void app.save({ models: s.models.filter((x) => x.id !== orig), model: s.model === orig ? s.models.find((x) => x.id !== orig)!.id : s.model }); edit = null; }}>Remove</button>{/if}<span class="grow"></span><button type="button" class="btn" onclick={() => (edit = null)}>Cancel</button><button class="btn primary">Save model</button></div>
          </form>
        {:else}
          <h3>API keys</h3>{#each s.providers as p}{@render key(keyOf(p.id), p.name)}{/each}
          {#if adding}<form onsubmit={addProvider}><div class="two"><div><label class="lbl" for="pn">Name</label><input id="pn" class="field" required bind:value={prov.name} /></div><div><label class="lbl" for="pb">Base URL</label><input id="pb" class="field" required type="url" bind:value={prov.base} placeholder="https://…/v1" /></div></div><div class="row end"><button type="button" class="btn" onclick={() => (adding = false)}>Cancel</button><button class="btn primary">Add provider</button></div></form>{:else}<button class="btn" onclick={() => (adding = true)}>Add provider</button>{/if}
          <h3>Models</h3><div class="cards">{#each s.models as m}<button onclick={() => { edit = { ...m, efforts: [...m.efforts] }; orig = m.id; }}><span class="grow"><strong>{m.label}</strong><span class="faint mono clip">{m.id}</span></span><span class="faint">{m.images ? 'Images' : 'Text only'}</span></button>{/each}</div><button class="btn" onclick={() => { edit = fresh(); orig = ''; }}>Add model</button>
          <h3>Vision model</h3><p class="muted">Describes images for models that can’t see them.</p><select class="field" value={s.vision_model ?? ''} onchange={(e) => app.save({ vision_model: e.currentTarget.value || null })} aria-label="Vision model"><option value="">None</option>{#each s.models.filter((m) => m.images) as m}<option value={m.id}>{m.label}</option>{/each}</select>
        {/if}
      {:else if app.section === 'instructions'}
        <h3>For every folder</h3><textarea class="field" rows="7" value={s.instructions} onchange={(e) => app.save({ instructions: e.currentTarget.value })} aria-label="Global instructions" placeholder="For example: use British English. Run the tests after each change."></textarea>
        {#if app.folder}<h3>For {base(app.folder)}</h3><p class="muted">Stored as AGENTS.md in the folder.</p><textarea class="field mono" rows="12" bind:value={agents} aria-label="AGENTS.md"></textarea><div class="row end"><button class="btn primary" onclick={async () => { if ((await app.do('agents_set', { folder: app.folder, text: agents })) !== undefined) { app.say('Saved AGENTS.md'); void app.refresh(); } }}>Save AGENTS.md</button></div>{/if}
      {:else if app.section === 'permissions'}
        <h3>Always allowed</h3>{#if !rules.length}<p class="muted">Nothing yet. Tick “Always allow” when approving a command, site or tool.</p>{/if}
        <div class="cards">{#each rules as [f, k, v]}<div><span class="grow"><span class="mono">{k === 'search' ? 'Web search' : v}</span><span class="faint clip">{k === 'command' ? `Command in ${f}` : k === 'site' ? 'Site' : k === 'mcp' ? 'MCP tool' : 'Every search'}</span></span><button class="btn" onclick={async () => { await app.do('disallow', { folder: f, kind: k, value: v }); void load(); }}>Remove</button></div>{/each}</div>
      {:else if app.section === 'mcp'}<Servers />
      {:else if app.section === 'web'}
        <h3>Web search</h3><p class="muted">The agent can search only when a key is set. Each search asks first.</p><select class="field" value={s.search_provider} onchange={(e) => app.save({ search_provider: e.currentTarget.value })} aria-label="Search provider"><option value="brave">Brave Search</option><option value="tavily">Tavily</option></select>{@render key(`search-${s.search_provider}`, 'API key')}
      {:else if app.section === 'limits'}
        <h3>Limits</h3>
        <div><label class="lbl" for="lim">Spending limit per task ($)</label><input id="lim" class="field" type="number" min="0.01" step="0.01" placeholder="No limit" value={s.task_limit} onchange={(e) => app.save({ task_limit: e.currentTarget.valueAsNumber || null })} /></div>
        <div><label class="lbl" for="cmp">Summarise older messages above (tokens)</label><input id="cmp" class="field" type="number" min="10000" step="10000" value={s.compact_at} onchange={(e) => app.save({ compact_at: Math.max(10000, e.currentTarget.valueAsNumber || 200000) })} /></div>
        <div><label class="lbl" for="cto">Stop commands after (seconds)</label><input id="cto" class="field" type="number" min="5" max="600" value={s.command_timeout} onchange={(e) => app.save({ command_timeout: Math.min(600, Math.max(5, e.currentTarget.valueAsNumber || 120)) })} /></div>
      {:else}
        <h3>Backup</h3><p class="muted">Chats, images and settings in one file. API keys are never included.</p><div class="row"><button class="btn primary" onclick={async () => { const f = await app.do<string | null>('export_backup'); if (f) app.say(`Saved ${base(f)}`); }}>Export backup</button><button class="btn" onclick={restore}>Restore backup</button></div>
      {/if}
    </div>
  </div>
</div>
<style>
  .sheet { display: flex; width: min(820px, calc(100vw - 48px)); height: min(640px, calc(100vh - 48px)); border: 1px solid var(--line); border-radius: var(--r3); background: var(--surface); overflow: hidden; }
  .tabs { display: flex; flex-direction: column; width: 184px; flex: none; padding: var(--s4) var(--s2); border-right: 1px solid var(--line); } h2 { padding: 0 var(--s2) var(--s3); font: 750 22px var(--display); } .tabs button { height: 32px; padding: 0 var(--s2); border: 0; border-radius: var(--r2); background: none; color: var(--muted); text-align: left; } .tabs button:hover { color: var(--text); } .tabs .on { background: var(--accent); color: var(--ink); font-weight: 600; } .ver { padding: 0 var(--s2); font-size: var(--t-small); }
  .page { position: relative; display: flex; flex: 1; flex-direction: column; align-items: stretch; gap: var(--s3); min-width: 0; padding: var(--s5); overflow: auto; } .page > :global(.btn) { align-self: flex-start; } .close { position: absolute; top: var(--s3); right: var(--s3); } h3 { margin-top: var(--s4); font: 700 17px var(--display); } h3:first-of-type { margin-top: 0; }
  form { display: flex; flex-direction: column; gap: var(--s3); } .two { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s3); } .end { justify-content: flex-end; } .wrap { flex-wrap: wrap; gap: var(--s3); } fieldset { margin: 0; padding: 0; border: 0; } input[type='checkbox'] { accent-color: var(--accent); }
  .cards { display: flex; flex-direction: column; gap: 6px; } .cards > * { display: flex; align-items: center; gap: var(--s3); padding: var(--s2) var(--s3); border: 1px solid var(--line); border-radius: var(--r2); background: none; text-align: left; } .cards button:not(.btn):hover { border-color: var(--line-strong); } .cards strong, .cards .grow > span { display: block; font-weight: 500; }
</style>
