<script lang="ts">
  import { app, img } from '../lib/app.svelte';
  import type { Entry } from '../lib/entries';
  import Activity from './Activity.svelte';
  import Icon from './Icon.svelte';
  import Markdown from './Markdown.svelte';
  import Mark from './Mark.svelte';
  let { e }: { e: Entry } = $props();
  let more = $state(false);
  const copy = (t: string) => { void navigator.clipboard.writeText(t); app.say('Copied'); };
  const long = $derived(e.type === 'user' && (e.row.text.length > 1600 || e.row.text.split('\n').length > 18));
</script>
{#if e.type === 'user'}
  <div class="user">
    <div class="bubble">
      {#if e.row.images.length}<div class="pics">{#each e.row.images as i}<button onclick={() => (app.panel = { kind: 'image', id: i })} aria-label="View image"><img src={img(i)} alt="Attached" loading="lazy" /></button>{/each}</div>{/if}
      {#if e.row.files.length}<div class="files">{#each e.row.files as f}<span class="chip"><Icon name="doc" size={14} /><span class="clip">{f.name}</span></span>{/each}</div>{/if}
      {#if e.row.text}<div class="txt" class:cut={long && !more}>{e.row.text}</div>{/if}
      {#if long}<button class="quiet" onclick={() => (more = !more)}>{more ? 'Show less' : 'Show more'}</button>{/if}
      {#if e.row.plan}<div class="faint tag">Plan mode</div>{/if}
    </div>
    <div class="tools">
      <button class="quiet" onclick={() => copy(e.row.text)}>Copy</button>
      {#if !app.running}<button class="quiet" onclick={() => app.edit(e.row)}>Edit</button>{/if}
      <button class="quiet" onclick={() => app.branch(e.row.id)}>Branch</button>
    </div>
  </div>
{:else if e.type === 'text'}
  <div class="answer">
    <Markdown text={e.row.text} />
    {#if e.last && e.row.plan && !app.running}<div class="row plan"><button class="btn primary" onclick={() => app.send({ text: 'Plan approved. Carry it out.', images: [], files: [], plan: false })}>Approve plan</button><span class="faint">or reply below to change it</span></div>{/if}
    <div class="tools" class:keep={e.last}>
      <button class="quiet" onclick={() => copy(e.row.text)}>Copy</button>
      {#if e.last && !app.running}<button class="quiet" onclick={() => app.retry()}>Retry</button>{/if}
      <button class="quiet" onclick={() => app.branch(e.row.id)}>Branch</button>
    </div>
  </div>
{:else if e.type === 'activity'}<Activity bits={e.bits} title={e.title} failed={e.failed} />
{:else if e.type === 'changes'}
  <div class="changes" class:undone={e.undone}>
    <div class="row"><span class="mk"><Mark size={15} /></span><strong class="grow">{e.undone ? 'Changes undone' : `Changed ${e.files.length} ${e.files.length === 1 ? 'file' : 'files'}`}</strong>
      {#if !e.undone}<button class="quiet" title="Puts files back as they were. Does not undo effects of commands or MCP tools." onclick={() => app.undo(e.task)}>Undo task</button>{/if}</div>
    {#each e.files as f}<button class="file" onclick={() => app.openFile(f.path)} title="Open in editor"><span class="clip mono">{f.path}</span><span class="num mono"><span class="good">+{f.added}</span> <span class="bad">−{f.removed}</span></span></button>{/each}
  </div>
{:else if e.type === 'notice'}
  <div class="notice {e.row.level}"><span class="grow">{e.row.text}</span>{#if e.row.level === 'error' && !app.running}<button class="btn" onclick={() => app.retry()}>Try again</button>{/if}</div>
{:else}<details class="sum"><summary>Earlier messages were summarised</summary><Markdown text={e.row.text} /></details>{/if}
<style>
  .user { position: relative; display: flex; flex-direction: column; align-items: flex-end; padding: var(--s5) 0 var(--s4); } .user .tools { position: absolute; top: -2px; right: 0; height: 26px; } .bubble .chip, .bubble .tag, .bubble .quiet { color: var(--ink); border-color: var(--thread); } .bubble .quiet:hover { background: var(--accent-hover); }
  .bubble { max-width: 86%; padding: 10px 15px; border-radius: 16px 16px 5px 16px; background: var(--accent); color: var(--ink); font-weight: 500; font-size: var(--t-body); line-height: 1.6; }
  .txt { white-space: pre-wrap; overflow-wrap: anywhere; } .cut { max-height: 210px; overflow: hidden; mask-image: linear-gradient(#000 75%, #0000); }
  .pics { display: flex; flex-wrap: wrap; gap: var(--s2); margin-bottom: var(--s2); } .pics button { padding: 0; border: 0; border-radius: var(--r2); background: none; cursor: zoom-in; } .pics img { display: block; height: 128px; max-width: 280px; object-fit: cover; border-radius: var(--r2); border: 1px solid var(--line); }
  .files { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: var(--s2); } .chip { display: flex; align-items: center; gap: 6px; max-width: 260px; height: 26px; padding: 0 var(--s2); border: 1px solid var(--line-strong); border-radius: var(--r2); color: var(--muted); font-size: var(--t-small); }
  .tag { margin-top: 2px; font-size: var(--t-small); }
  .tools { display: flex; height: 28px; margin-left: -8px; opacity: 0; transition: opacity var(--fast); } .user:hover .tools, .answer:hover .tools, .tools:focus-within, .keep { opacity: 1; } .tools .quiet { color: var(--faint); font-size: var(--t-small); } .tools .quiet:hover { color: var(--text); }
  .answer { padding: var(--s2) 0 0; } .plan { margin-top: var(--s4); }
  .changes { margin: var(--s2) 0 var(--s4); padding: 10px 8px 8px 10px; border-radius: var(--r3); background: var(--surface); } .changes strong { font: 700 15.5px var(--display); } .mk { display: grid; place-items: center; width: 26px; height: 26px; border-radius: 7px; background: var(--accent); color: var(--ink); } .undone .mk { background: var(--line-strong); } .undone .file { opacity: .5; text-decoration: line-through; }
  .file { display: flex; gap: var(--s3); justify-content: space-between; width: 100%; min-height: 26px; padding: 2px var(--s2) 2px 0; border: 0; border-radius: var(--r1); background: none; color: var(--muted); text-align: left; } .file:hover { color: var(--text); }
  .notice { display: flex; align-items: center; gap: var(--s3); margin: var(--s2) 0; color: var(--faint); } .notice.error, .notice.warn { padding: var(--s2) var(--s3); border: 1px solid var(--line); border-left: 2px solid var(--warn); border-radius: var(--r1); color: var(--text); } .notice.error { border-left-color: var(--bad); }
  .sum { margin: var(--s3) 0; color: var(--faint); } .sum[open] summary { margin-bottom: var(--s2); } .sum :global(.md) { font-size: var(--t-ui); color: var(--muted); }
</style>
