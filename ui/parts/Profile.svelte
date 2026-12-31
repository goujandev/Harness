<script lang="ts">
  import { app } from '../lib/app.svelte';
  import Avatar from './Avatar.svelte';
  let picker: HTMLInputElement;
  async function upload() {
    const file = picker.files?.[0];
    if (!file) return;
    picker.value = '';
    if (file.size > 24_000_000) return app.say('Choose a picture smaller than 24 MB.', true);
    try {
      const image = await createImageBitmap(file);
      const canvas = document.createElement('canvas'), edge = Math.min(image.width, image.height);
      canvas.width = canvas.height = 192;
      canvas.getContext('2d')!.drawImage(image, (image.width - edge) / 2, (image.height - edge) / 2, edge, edge, 0, 0, 192, 192);
      image.close();
      await app.customize({ avatar: canvas.toDataURL('image/webp', .92) });
    } catch { app.say('Choose a readable PNG, JPEG or WebP picture.', true); }
  }
</script>
<div class="row profile">
  <Avatar size={78} />
  <div>
    <h3>Profile picture</h3>
    <input type="file" accept="image/png,image/jpeg,image/webp" hidden bind:this={picker} onchange={upload} />
    <div class="row change">
      <button class="btn" onclick={() => picker.click()}>Choose picture</button>
      {#if app.appearance.avatar}<button class="quiet" onclick={() => app.customize({ avatar: '' })}>Remove</button>{/if}
    </div>
  </div>
</div>
<div>
  <label for="profile" class="lbl">Display name</label>
  <input id="profile" class="field" placeholder="Your name" maxlength="60" value={app.appearance.name} onchange={e => app.customize({ name: e.currentTarget.value.trim() })} />
</div>
<p>Your name and picture stay in your local Alloy profile and its backups. Models never receive them.</p>
<style>.profile { gap: 20px; } .change { margin-top: 10px; }</style>
