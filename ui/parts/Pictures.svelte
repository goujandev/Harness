<script lang="ts">
  import { Download, FolderOpen, Maximize2 } from '@lucide/svelte';
  import { app, base, img } from '../lib/app.svelte';
  import { pictures } from '../lib/markdown';
  import { pictureUrl, projectPath } from '../lib/media';
  import type { Media } from '../lib/types';

  let { text, paths, images }: { text: string; paths?: string[]; images?: string[] } = $props();
  // The thread rebuilds its presentation rows during tool activity. Only
  // reload the files when this message's candidates actually change.
  const key = $derived(JSON.stringify(pictures(text, app.folder ?? '', paths)));
  const candidates = $derived(JSON.parse(key) as string[]);
  let loaded = $state<Record<string,string>>({});
  let broken = $state<Record<string,boolean>>({});
  const visible = $derived(candidates.filter(path => loaded[path] && !broken[path]));
  const count = $derived(visible.length + (images?.length ?? 0));

  // Thread virtualizes old rows. Release object URLs when a message scrolls
  // out of that window. Never reopen an image via the user's shell.
  $effect(() => {
    const folder = app.folder, list = candidates;
    loaded = {};
    broken = {};
    if (!folder || !list.length) return;
    let active = true;
    const urls: string[] = [];
    void (async () => {
      for (const path of list) {
        try {
          const url = await pictureUrl(folder, path);
          if (!active) { URL.revokeObjectURL(url); return; }
          urls.push(url);
          loaded[path] = url;
        } catch { if (!active) break; }
      }
    })();
    return () => { active = false; urls.forEach(url => URL.revokeObjectURL(url)); };
  });
</script>

{#snippet picture(item: Extract<Media, {kind:'image'}>, url: string)}
  {const path = $derived(item.path)}
  {const location = $derived(path && app.folder ? projectPath(app.folder, path) : item.id && app.savedImages[item.id] || '')}
  <figure>
    <button class="preview" title="Open alongside chat" aria-label={'Preview ' + (path ? base(path) : 'generated image')} onclick={() => app.panel = item}>
      <img src={url} alt={path ? base(path) : 'Generated image'} loading="lazy" onerror={() => { if (path) broken[path] = true; }} />
      <span class="expand"><Maximize2 size={14} /></span>
    </button>
    <figcaption class="row">
      {#if location}
        <span class="location mono" title={location} dir="ltr">{location}</span>
        <button class="quiet" title="Show in File Explorer" aria-label={'Show ' + base(location) + ' in File Explorer'}
          onclick={() => path ? app.do('reveal_image', {folder:app.folder, path}) : app.do('reveal_saved_image', {id:item.id})}><FolderOpen size={15}/></button>
      {:else}
        <button class="save quiet" onclick={() => app.saveImage(item.id)}><Download size={14}/> Save image</button>
      {/if}
    </figcaption>
  </figure>
{/snippet}
{#if count}
  <div class="gallery" class:multi={count > 1}>
    {#each visible as path (path)}{@render picture({kind:'image',path},loaded[path])}{/each}
    {#each images ?? [] as id (id)}{@render picture({kind:'image',id},img(id))}{/each}
  </div>
{/if}

<style>
  .gallery { margin-block: 13px 0; display: grid; width: min(100%, 510px); gap: 12px; }
  .gallery:not(.multi) .preview { width: fit-content; max-width: 100%; }
  .gallery:not(.multi) img { width: auto; height: auto; max-width: 100%; }
  .multi { width: 100%; grid-template-columns: repeat(auto-fit,minmax(min(204px,100%),1fr)); }
  figure { margin: 0; min-width: 0; }
  .preview { position: relative; display: grid; place-items: center; overflow: hidden; width: 100%; border: 1px solid var(--line); cursor: zoom-in; background: #13171c87; border-radius: 15px; }
  .preview:hover { border-color: var(--line-strong); }
  img { display: block; width: 100%; max-height: min(420px, 52vh); object-fit: contain; }
  .multi img { height: min(260px, 34vh); }
  .expand { position: absolute; top: 10px; right: 10px; width: 28px; height: 28px; display:grid; place-items: center; border-radius: 50%; color: white; background: #11161ac2; opacity: 0; transition: opacity var(--fast); }
  .preview:is(:hover, :focus-visible) .expand { opacity: 1; }
  figcaption { margin-top: 3px; gap: 6px; justify-content: space-between; font-size: var(--t-small); color: var(--muted); }
  .location { padding-left: 2px; overflow-wrap: anywhere; user-select: text; }
  .save { gap: 6px; }
</style>
