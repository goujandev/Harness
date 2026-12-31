<script lang="ts">
  import { Ban, Check, Pipette } from '@lucide/svelte';
  import { app } from '../lib/app.svelte';
  import { defaultLook, isHex, palette } from '../lib/models';
  import Artwork from './Artwork.svelte';

  const choices = [
    { key: 'none', name: 'None' }, { key: 'maria', name: 'Lady Maria' }, { key: 'owl', name: 'Woman & Owl' },
  ] as const;
  const a = $derived(app.appearance);
  const channel = $derived(a.artwork === 'maria' ? 'maria' : 'owl');
  function setColor(field: 'maria' | 'owl' | 'accent', raw: string) {
    const hex = raw.startsWith('#') ? raw : '#' + raw;
    if (isHex(hex)) void app.customize({ [field]: hex.toLowerCase() });
    else app.say('Enter a six-digit hex colour.', true);
  }
  function preview(value: number) {
    document.documentElement.style.setProperty('--opacity', String(1 - value / 100));
  }
</script>

{#snippet colours(key: 'maria' | 'owl' | 'accent', title: string)}
  <div class="colours">
    <strong>{title}</strong>
    <div class="row-picker">
      {#each palette as hex}
        <button class="swatch" style:background={hex} aria-label={title + ' ' + hex} title={hex} aria-pressed={a[key] === hex} onclick={() => setColor(key, hex)}>
          {#if a[key] === hex}<Check size={12} />{/if}
        </button>
      {/each}
      <label class="pipette" title="Custom colour"><Pipette size={14} /><input type="color" aria-label={'Custom ' + title.toLowerCase()} value={a[key]} onchange={e => setColor(key, e.currentTarget.value)} /></label>
      <input class="field mono hex" aria-label={title + ' hex'} maxlength="7" value={a[key]}
        onchange={e => { setColor(key, e.currentTarget.value.trim()); e.currentTarget.value = a[key]; }}
        onkeydown={e => { if (e.key === 'Enter') e.currentTarget.blur(); }} />
    </div>
  </div>
{/snippet}
<div>
  <h3>Artwork</h3>
  <div class="choices">
    {#each choices as c}
      <button class="card" aria-pressed={a.artwork === c.key} onclick={() => app.customize({ artwork: c.key })}>
        <span class="sample">
          {#if c.key === 'none'}<Ban size={21} color="var(--faint)" />
          {:else}<Artwork picture={c.key} tint={a[c.key]} thumbnail />{/if}
        </span>
        <span class="label">{c.name}{#if a.artwork === c.key}<Check size={14} color="var(--accent)" />{/if}</span>
      </button>
    {/each}
  </div>
</div>
{#if a.artwork !== 'none'}
  {@render colours(channel, 'Artwork colour')}
  <div class="setting-row">
    <div><strong>Match accent to artwork</strong><p>Use this colour for buttons, selections and progress.</p></div>
    <button class="toggle" role="switch" aria-label="Match accent to artwork" aria-checked={!a.independent}
      onclick={() => app.customize({ independent: !a.independent, accent: a.independent ? a.accent : app.tint })}></button>
  </div>
{/if}
{#if a.independent || a.artwork === 'none'}{@render colours('accent', 'Accent colour')}{/if}
<div class="block">
  <div class="setting-row">
    <div><strong>Window transparency</strong><p>{app.glass ? 'Adjust how much of the desktop shows through.' : 'Windows blur is unavailable. Alloy is using an opaque background.'}</p></div>
    <output for="opacity" class="num">{app.glass ? a.transparency : 0}%</output>
  </div>
  <input id="opacity" type="range" min="0" max="60" step="1" value={a.transparency} disabled={!app.glass} aria-label="Window transparency"
    oninput={e => { preview(e.currentTarget.valueAsNumber); const output = document.querySelector('output[for=opacity]'); if (output) output.textContent = e.currentTarget.value + '%'; }}
    onchange={e => app.customize({ transparency: e.currentTarget.valueAsNumber })} />
</div>
<button class="quiet reset" onclick={() => app.customize({ ...defaultLook, name: a.name, avatar: a.avatar })}>Restore appearance defaults</button>
<style>
  .choices { display: grid; grid-template-columns: repeat(3,minmax(0,1fr)); gap: 12px; margin-top: 12px; }
  .card { position: relative; overflow: hidden; border: 1px solid var(--line); background: #070a0d40; border-radius: 12px; }
  .card:hover { border-color: var(--line-strong); }
  .card[aria-pressed=true] { border-color: var(--accent); background: var(--accent-soft); }
  .sample { display: grid; place-items: center; position: relative; width: 100%; aspect-ratio: 1.6; overflow: hidden; background: linear-gradient(140deg,#25303b,#131516); }
  .label { display: flex; padding: 8px 10px; align-items: center; justify-content: space-between; font-size: var(--t-small); font-weight: 500; gap: 4px; white-space: nowrap; }
  .colours { display: flex; flex-wrap: wrap; gap: 12px; align-items: center; justify-content: space-between; }
  .row-picker { display: flex; align-items: center; gap: 10px; }
  .swatch, .pipette { width: 20px; height: 20px; border-radius: 50%; display: grid; place-items: center; color: #14171c; }
  .swatch[aria-pressed=true] { outline: 1px solid var(--text); outline-offset: 3px; }
  .pipette { color: var(--muted); position: relative; }
  input[type=color] { position: absolute; inset: 0; width: 100%; height: 100%; opacity: 0; cursor: pointer; }
  .pipette:focus-within { outline: 2px solid var(--accent); }
  .hex { width: 82px; height: 30px; min-height: 0; font-size: 12px; text-transform: uppercase; }
  #opacity { display: block; width: 100%; margin-top: 15px; }
  .reset { align-self: flex-start; margin-left: -8px; color: var(--faint); }
  @media (max-width: 795px) { .choices { gap: 7px; } .label { padding: 8px; font-size: 11px; } }
  @media (max-width: 540px) {
    .label { padding: 6px 5px; font-size: 10px; gap: 1px; }
    .row-picker { gap: 8px; }
    .colours { gap: 7px; }
  }
</style>
