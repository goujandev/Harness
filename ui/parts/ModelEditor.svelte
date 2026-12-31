<script lang="ts">
  import { untrack } from 'svelte';
  import { ArrowLeft } from '@lucide/svelte';
  import { app, effortName } from '../lib/app.svelte';
  import { brands, effortFor, modelKey, priced, remote } from '../lib/models';
  import type { Model, Provider } from '../lib/types';
  import ModelLogo from './ModelLogo.svelte';

  let { provider, initial, fresh, close }: { provider: Provider; initial: Model; fresh: boolean; close: () => void } = $props();
  const copy = untrack(() => ({ ...initial, efforts: [...initial.efforts], priced: priced(initial) }));
  let m = $state(copy);
  let exact = $state(untrack(() => fresh ? initial.remote_id : remote(initial)));
  let custom = $state(''), busy = $state(false);
  const api = $derived(provider.kind === 'api');
  const label = $derived(m.label.trim() || exact.trim().split('/').pop() || 'Unnamed model');
  const existing = $derived(app.settings.models.find(x => x.provider === provider.id && remote(x) === exact.trim()));
  const conflict = $derived(fresh && !!existing);
  const levels = $derived([...new Set(['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max', ...initial.efforts, ...m.efforts])].filter(e => e !== 'on' && e !== 'off'));
  const history = $derived(app.chats.some(c => c.model === initial.id));
  const removable = $derived(!fresh && !history && initial.id !== app.settings.model && initial.id !== app.settings.vision_model && existing !== undefined);
  const invalid = $derived(!exact.trim() || conflict || m.reasoning === 'effort' && !m.efforts.some(e => !['off', 'on'].includes(e)));
  let detected: Model = untrack(() => initial);
  let lookup: { id: string; done: Promise<boolean> } | undefined;
  function infer(id: string) {
    if (!fresh || !id.trim() || conflict) return;
    if (lookup?.id !== id) lookup = { id, done: inspect(id) };
    return lookup.done;
  }
  async function inspect(id: string) {
    const suggested = await app.do<Model>('manual_model', { provider: provider.id, exact: id.trim() });
    if (!suggested || exact !== id) {
      if (lookup?.id === id) lookup = undefined;
      return false;
    }
    if (!m.label || m.label === detected.label) m.label = suggested.label;
    if (m.context === detected.context) m.context = suggested.context;
    if (m.images === detected.images) m.images = suggested.images;
    if (m.reasoning === detected.reasoning && m.efforts.join() === detected.efforts.join()) {
      m.reasoning = suggested.reasoning;
      m.efforts = [...suggested.efforts];
    }
    detected = suggested;
    return true;
  }
  function addLevel() {
    const s = custom.trim();
    if (s && !m.efforts.includes(s)) m.efforts = [...m.efforts, s];
    custom = '';
  }
  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (busy || invalid) return;
    busy = true;
    // Enter submits without a blur, so await the same local ID check as the change handler.
    if (fresh && (!await infer(exact) || invalid)) { busy = false; return; }
    const s = app.settings, id = fresh ? modelKey(provider, exact.trim(), s.models) : m.id;
    const efforts = m.reasoning === 'thinking' ? ['off', 'on'] : m.reasoning === 'effort' ? levels.filter(level => m.efforts.includes(level)) : [];
    const model: Model = { ...$state.snapshot(m), id, label, remote_id: fresh ? exact.trim() : initial.remote_id,
      context: Math.floor(m.context || 0), price_in: m.price_in || 0, price_cached: m.price_cached || 0, price_out: m.price_out || 0, efforts };
    const models = s.models.some(x => x.id === id) ? s.models.map(x => x.id === id ? model : x) : [...s.models, model];
    const ok = await app.save({
      models, ...(s.model === id ? { effort: effortFor(model, s.effort) } : {}),
      ...(!model.images && s.vision_model === id ? { vision_model: null } : {}),
    });
    busy = false;
    if (ok) close();
  }
  async function remove() {
    if (!removable || !await app.confirm('Remove this model?', label + ' will be removed from this connection.', 'Remove', true)) return;
    if (await app.save({ models: app.settings.models.filter(x => x.id !== m.id) })) close();
  }
</script>

<form onsubmit={save}>
  <div class="row heading">
    <button class="quiet icon" type="button" aria-label="Back to models" onclick={close}><ArrowLeft size={16} /></button>
    <ModelLogo model={{ ...m, remote_id: exact }} {provider} size={22} />
    <h3 class="clip">{fresh ? 'Add model' : label}</h3>
    <span class="faint clip">{provider.name}</span>
  </div>
  <div>
    <label class="lbl" for="model-id">Exact model ID</label>
    <input class="field mono" id="model-id" required placeholder="organisation/model-name" spellcheck="false" bind:value={exact} readonly={!fresh} onchange={e => infer(e.currentTarget.value)} />
    {#if conflict}<p class="bad">Already configured. Edit the existing model instead.</p>{/if}
  </div>
  <div class="pair">
    <div><label class="lbl" for="model-name">Display name</label><input id="model-name" class="field" placeholder={label} bind:value={m.label} /></div>
    <div><label class="lbl" for="model-logo">Logo</label>
      <select id="model-logo" class="field" bind:value={m.logo}>
        <option value="">Automatic</option>
        {#each Object.entries(brands) as [id, name]}<option value={id}>{name}</option>{/each}
      </select>
    </div>
  </div>
  <div class="pair">
    <div>
      <label class="lbl" for="window-size">Context window in tokens</label>
      <input id="window-size" class="field" type="number" step="1" min="0" placeholder="Unknown" value={m.context || ''} oninput={e => m.context = e.currentTarget.valueAsNumber || 0} />
    </div>
    <div>
      <label class="lbl" for="reasoning">Reasoning control</label>
      <select id="reasoning" class="field" bind:value={m.reasoning}>
        <option value="none">Hidden</option><option value="effort">Effort levels</option>
        {#if api || initial.reasoning === 'thinking'}<option value="thinking">Thinking switch</option>{/if}
      </select>
    </div>
  </div>
  {#if m.reasoning === 'effort'}
    <fieldset>
      <legend>Supported effort levels</legend>
      <div class="row wrap">
        {#each levels as level}<label class="row"><input type="checkbox" value={level} bind:group={m.efforts} />{effortName(level)}</label>{/each}
      </div>
      {#if api}
        <div class="row custom"><input class="field" aria-label="Custom effort level" placeholder="Custom level" bind:value={custom}
          onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); addLevel(); } }} />
          <button type="button" class="btn" disabled={!custom.trim()} onclick={addLevel}>Add level</button>
        </div>
      {/if}
    </fieldset>
  {/if}
  <label class="row"><input type="checkbox" bind:checked={m.images} />Supports image input</label>
  {#if api}
    <label class="row"><input type="checkbox" bind:checked={m.priced} />Track estimated cost in USD per million tokens</label>
    {#if m.priced}
      <div class="prices">
        <div><label class="lbl" for="pi">Input</label><input class="field" id="pi" type="number" step="any" min="0" required bind:value={m.price_in} /></div>
        <div><label class="lbl" for="pc">Cached input</label><input class="field" id="pc" type="number" step="any" min="0" required bind:value={m.price_cached} /></div>
        <div><label class="lbl" for="po">Output</label><input class="field" id="po" type="number" step="any" min="0" required bind:value={m.price_out} /></div>
      </div>
    {/if}
  {/if}
  <div class="row foot">
    {#if removable}<button type="button" class="btn danger" onclick={remove}>Remove</button>{/if}
    <span class="grow"></span>
    <button type="button" class="btn" onclick={close}>Cancel</button>
    <button class="btn primary" disabled={busy || invalid}>Save model</button>
  </div>
</form>
<style>
  form { display: flex; flex-direction: column; gap: 16px; }
  .heading { margin-left: -6px; }
  .pair, .prices { display: grid; grid-template-columns: repeat(2, minmax(0,1fr)); gap: 12px; }
  .prices { grid-template-columns: repeat(3,minmax(0,1fr)); }
  .wrap { flex-wrap: wrap; gap: 10px 15px; }
  input[readonly] { color: var(--faint); }
  legend { color: var(--muted); font-size: var(--t-small); padding: 0 5px; }
  fieldset { border-radius: 10px; padding: 10px 12px; border: 1px solid var(--line); }
  .custom { margin-top: 12px; }
  .custom .field { width: 140px; min-height: 29px; padding-block: 4px; }
  .foot { margin-top: 6px; }
</style>
