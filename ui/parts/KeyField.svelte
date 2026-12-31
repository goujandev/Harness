<script lang="ts">
  import { Check } from '@lucide/svelte';
  import { app } from '../lib/app.svelte';

  let { name, label = 'API key' }: { name: string; label?: string } = $props();
  let secret = $state(''), busy = $state(false);
  async function save(remove: boolean) {
    if (remove && !await app.confirm('Remove this key?', 'The saved key will be deleted from Windows Credential Manager.', 'Remove', true)) return;
    busy = true;
    const k = await app.do<Record<string, boolean>>('set_key', { name, value: remove ? '' : secret.trim() });
    if (k) { app.keys = k; secret = ''; app.say(remove ? 'Key removed' : 'Saved in Credential Manager'); }
    busy = false;
  }
</script>
<div>
  <div class="row"><label class="lbl" for={name}>{label}</label>{#if app.keys[name]}<span class="good"><Check size={12} /> Saved</span>{/if}</div>
  <div class="row">
    <input id={name} class="field" type="password" aria-label={label} autocomplete="off" spellcheck="false"
      placeholder={app.keys[name] ? 'Paste a new key to replace the saved one' : 'Paste API key'} bind:value={secret}
      onkeydown={e => { if (e.key === 'Enter' && secret.trim() && !busy) void save(false); }} />
    <button class="btn" disabled={!secret.trim() || busy} onclick={() => save(false)}>Save key</button>
    {#if app.keys[name]}<button class="quiet" disabled={busy} onclick={() => save(true)}>Remove</button>{/if}
  </div>
</div>
<style>.good { margin-bottom: 5px; font-size: var(--t-small); }</style>
