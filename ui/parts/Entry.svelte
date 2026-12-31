<script lang="ts">
  import {
    CircleAlert, Check, ClipboardList, Copy, FileText, GitBranch, Pencil,
    RotateCcw, OctagonPause, TriangleAlert, ChevronDown, ChevronUp,
  } from '@lucide/svelte';
  import { app, img } from '../lib/app.svelte';
  import type { Entry } from '../lib/entries';
  import type { Row } from '../lib/types';
  import Activity from './Activity.svelte';
  import Markdown from './Markdown.svelte';
  import Pictures from './Pictures.svelte';
  import Recording from './Recording.svelte';

  let { e }: { e: Entry } = $props();
  let more = $state(false);
  let fileIndex = $state(-1);
  let attachments = $state.raw<Promise<Row | undefined>>();
  let copied = $state(false);
  let reset: ReturnType<typeof setTimeout>;
  const long = $derived(e.type === 'user' && (e.row.text.length > 1500 || e.row.text.split('\n').length > 15));

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      clearTimeout(reset);
      reset = setTimeout(() => copied = false, 1500);
    } catch { app.say('Could not copy to the clipboard.', true); }
  }
  function preview(id: number, index: number) {
    if (fileIndex === index) { fileIndex = -1; return; }
    fileIndex = index;
    attachments ??= app.do<Row>('item', { id });
  }
</script>

{#snippet copyButton(text: string)}
  <button class="quiet" title={copied ? 'Copied' : 'Copy'} aria-label={copied ? 'Copied' : 'Copy message'} onclick={() => copy(text)}>
    {#if copied}<Check size={15} />{:else}<Copy size={15} />{/if}
  </button>
{/snippet}
{#snippet branchButton(id: number)}
  <button class="quiet" title="Branch into a new chat" aria-label="Branch into a new chat" onclick={() => app.branch(id)}>
    <GitBranch size={15} />
  </button>
{/snippet}

{#if e.type === 'user'}
  {const row = $derived(e.row)}
  <article class="user" aria-label="Your message">
    <div class="bubble">
      {#each row.videos ?? [] as clip (clip.id)}<Recording {clip}/>{/each}
      {#if row.images.length}
        <div class="pics">
          {#each row.images as i}
            <button onclick={() => app.panel = { kind: 'image', id: i }} aria-label="View attached image">
              <img src={img(i)} alt="Attached" loading="lazy" />
            </button>
          {/each}
        </div>
      {/if}
      {#if row.files.length}
        <div class="files">
          {#each row.files as f, i}
            <button class="chip" aria-expanded={fileIndex === i} title={f.name} onclick={() => preview(row.id, i)}>
              <FileText size={14} /><span class="clip">{f.name}</span>
            </button>
          {/each}
        </div>
        {#if fileIndex >= 0 && attachments}
          {#await attachments}
            <span class="muted" role="status">Loading attachment…</span>
          {:then full}
            {#if full?.kind === 'user' && full.files[fileIndex]?.text != null}
              <pre class="mono">{full.files[fileIndex].text}</pre>
            {:else}
              <span class="muted">Attachment unavailable</span>
            {/if}
          {/await}
        {/if}
      {/if}
      {#if row.text}<div class={['txt', { cut: long && !more }]} dir="auto">{row.text}</div>{/if}
      {#if long}
        <button class="quiet more" aria-expanded={more} onclick={() => more = !more}>
          {#if more}Show less <ChevronUp size={14} />{:else}Show more <ChevronDown size={14} />{/if}
        </button>
      {/if}
      {#if row.plan}<div class="plan-tag"><ClipboardList size={13} />Plan</div>{/if}
    </div>
    <div class="actions">
      {#if row.text}{@render copyButton(row.text)}{/if}
      {#if !app.running}<button class="quiet" title="Edit message" aria-label="Edit message" onclick={() => app.edit(row)}><Pencil size={14} /></button>{/if}
      {@render branchButton(row.id)}
    </div>
  </article>
{:else if e.type === 'text'}
  {const answer = $derived(e)}
  <article class="answer" aria-label="Assistant reply">
    {#if answer.text}<Markdown text={answer.text} />{/if}
    <Pictures text={answer.text} paths={answer.paths} images={answer.images}/>
    {#if answer.last && answer.plan && !app.running && app.draft.editing === null}
      <div class="row plan">
        <button class="btn primary" onclick={() => app.send({ text: 'Plan approved. Carry it out.', images: [], files: [], plan: false })}>
          <Check size={15} /> Approve plan
        </button>
        <span class="muted">or reply with changes</span>
      </div>
    {/if}
    <div class="actions">
      {#if answer.text}{@render copyButton(answer.text)}{/if}
      {#if answer.last && !app.running}
        <button class="quiet" title="Retry" aria-label="Retry" onclick={() => app.retry()}><RotateCcw size={15} /></button>
      {/if}
      {@render branchButton(answer.id)}
    </div>
  </article>
{:else if e.type === 'gallery'}
  <Pictures text="" paths={e.paths} images={e.images}/>
{:else if e.type === 'activity'}
  {#key e.active}<Activity work={e} />{/key}
{:else if e.type === 'notice'}
  <div class="notice {e.row.level}" role="status">
    {#if e.row.level === 'error'}<CircleAlert size={16} />
    {:else if e.row.level === 'warn'}<TriangleAlert size={16} />
    {:else if e.row.level === 'stopped'}<OctagonPause size={15} />{/if}
    <span class="grow">{e.row.text}</span>
    {#if e.last && !app.running && ['warn', 'error', 'stopped'].includes(e.row.level)}
      <button class="btn" onclick={() => app.retry()}>Try again</button>
    {/if}
  </div>
{/if}

<style>
  .user { display: flex; flex-direction: row-reverse; gap: 8px; align-items: flex-end; padding-block: 12px; }
  .bubble {
    display: flex; flex-direction: column; gap: 7px; width: fit-content; min-width: 0; max-width: 83%;
    padding: 8px 15px; border-radius: 14px;
    background: rgb(123 148 179 / .195); backdrop-filter: blur(7px);
    border: 1px solid rgb(180 210 244 / .23); box-shadow: inset 0 1px 0 rgb(255 255 255 / .025);
    font-size: var(--t-body); font-weight: 400; line-height: 1.55; color: var(--text);
  }
  .txt { white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  .cut { max-height: 210px; overflow: hidden; mask-image: linear-gradient(#000 75%, #0000); }
  .more { align-self: flex-start; margin-left: -6px; font-size: var(--t-ui); }
  .pics, .files { display: flex; flex-wrap: wrap; gap: 7px; }
  .pics button { max-width: 100%; padding: 0; border: 0; border-radius: 9px; background: none; cursor: zoom-in; }
  .pics img { display: block; height: auto; width: auto; max-width: min(250px, 100%); max-height: 150px; border-radius: 9px; }
  .chip {
    display: inline-flex; gap: 6px; align-items: center; padding: 4px 8px; max-width: min(300px, 100%);
    border: 1px solid var(--line); border-radius: 8px; background: #080f1626; cursor: pointer; font-size: var(--t-ui);
  }
  .chip :global(svg) { flex-shrink: 0; }
  .chip:hover, .chip[aria-expanded='true'] { background: #080f1645; border-color: var(--line-strong); }
  .bubble pre { overflow: auto; margin: 0; padding: 10px; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 240px; border-radius: 9px; background: #080f164d; }
  .plan-tag { display: flex; gap: 5px; align-items: center; font-size: var(--t-small); color: var(--muted); }
  .actions { display: flex; gap: 1px; align-items: center; height: 28px; opacity: 0; transition: opacity var(--slow) var(--ease); }
  .user .actions { flex-shrink: 0; margin-bottom: 6px; }
  .answer .actions { margin: 4px 0 -12px -6px; }
  article:hover .actions, .actions:focus-within { opacity: 1; }
  .actions .quiet { padding: 0; justify-content: center; color: var(--faint); width: 27px; height: 27px; border-radius: 7px; cursor: pointer; }
  .actions .quiet:hover { color: var(--text); background: var(--hover); }
  .actions :global(svg) { stroke-width: 1.7; }
  .answer { padding-top: 4px; }
  .plan { gap: 12px; margin-top: 16px; flex-wrap: wrap; }
  .notice { display: flex; align-items: center; gap: 9px; padding: 8px 0; color: var(--muted); overflow-wrap: anywhere; }
  .notice.error :global(svg) { color: var(--bad); }
  .notice.warn :global(svg) { color: var(--warn); }
  .notice.error, .notice.warn { color: var(--text); }
  @media (hover: none) { .actions { opacity: 1; } }
</style>
