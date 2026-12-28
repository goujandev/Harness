<script lang="ts">
  import { app, img } from '../lib/app.svelte';
  import type { Diff as D, Proc } from '../lib/types';
  import Diff from './Diff.svelte';
  import Icon from './Icon.svelte';
  const p = $derived(app.panel!);
  let width = $state(480), zoom = $state(false), diff = $state.raw<D | null>(null), path = $state(''), off = $state<Record<string, boolean>>({}), msg = $state(''), busy = $state(''), out = $state(''), pid = $state(0), pre = $state<HTMLElement>();
  const heading = $derived({ changes: 'Changes', diff: 'Diff', procs: 'Processes', image: 'Image' }[p.kind]);
  function drag(e: PointerEvent) { const x = e.clientX, w = width, t = e.currentTarget as HTMLElement; t.setPointerCapture(e.pointerId); t.onpointermove = (m) => (width = Math.min(Math.max(320, w + x - m.clientX), innerWidth - 480)); t.onpointerup = () => (t.onpointermove = null); }
  async function open(f: string) { if (path === f) { path = ''; diff = null; return; } path = f; diff = (await app.do<D>('git_diff', { folder: app.folder, path: f })) ?? null; }
  const picked = $derived(app.git.files.filter((f) => !off[f.path]).map((f) => f.path));
  async function commit() { busy = 'commit'; const h = await app.do<string>('git_commit', { folder: app.folder, paths: picked, message: msg }); busy = ''; if (h) { msg = ''; path = ''; diff = null; app.say(`Committed ${h}`); void app.refresh(); } }
  async function suggest() { busy = 'suggest'; const m = await app.do<string>('suggest_commit', { folder: app.folder }); busy = ''; if (m) msg = m; }
  const proc = $derived(app.procs.find((x) => x.id === pid) ?? app.procs.at(-1));
  $effect(() => { if (p.kind === 'procs' && p.id) pid = p.id; });
  $effect(() => {
    if (p.kind !== 'procs' || !proc) return;
    const { id, state } = proc;
    const load = async () => { const near = !pre || pre.scrollHeight - pre.scrollTop - pre.clientHeight < 60; const t = await app.do<string>('proc_output', { id }); if (t !== undefined && t !== out) { out = t; if (near) requestAnimationFrame(() => pre && (pre.scrollTop = pre.scrollHeight)); } };
    void load();
    if (state !== 'running') return;
    const t = setInterval(load, 500);
    return () => clearInterval(t);
  });
  const stateName = (x: Proc) => (x.state === 'running' ? 'Running' : x.state === 'exited' ? (x.code ? `Exited with code ${x.code}` : 'Finished') : 'Stopped');
</script>
<aside style:width="{width}px" aria-label={heading}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="grip" onpointerdown={drag}></div>
  <header class="row"><strong class="grow clip">{p.kind === 'diff' ? p.diff.path : heading}</strong>
    {#if p.kind === 'procs' && app.procs.some((x) => x.state !== 'running')}<button class="quiet" onclick={() => app.do('procs_clear')}>Clear finished</button>{/if}
    <button class="quiet icon" aria-label="Close panel" title="Close (Esc)" onclick={() => (app.panel = null)}><Icon name="x" /></button></header>
  {#if p.kind === 'image'}<button class="image" class:zoom onclick={() => (zoom = !zoom)} title={zoom ? 'Fit to panel' : 'Actual size'}><img src={img(p.id)} alt="Full size" /></button>
  {:else if p.kind === 'diff'}<div class="scroll"><Diff diff={p.diff} /></div>
  {:else if p.kind === 'procs'}
    {#if !proc}<p class="empty faint">Nothing is running. Servers, games and watchers started in the background appear here.</p>
    {:else}
      <div class="plist">{#each app.procs as x (x.id)}<div class="prow" class:on={x.id === proc.id}><button class="grow" onclick={() => (pid = x.id)}><span class="clip mono">{x.command}</span><span class={x.state === 'running' ? 'good' : x.code ? 'bad' : 'faint'}>{stateName(x)}</span></button>{#if x.state === 'running'}<button class="btn" onclick={() => app.do('proc_stop', { id: x.id })}>Stop</button>{/if}</div>{/each}</div>
      <pre class="mono scroll log" bind:this={pre}>{out || 'No output yet.'}</pre>
    {/if}
  {:else if !app.git.repo}<p class="empty faint">This folder doesn’t use git. Undo task still works for file edits.</p>
  {:else if !app.git.files.length}<p class="empty faint">No uncommitted changes on {app.git.branch}.</p>
  {:else}
    <div class="scroll">
      {#each app.git.files as f (f.path)}
        <div class="frow" class:on={path === f.path}><input type="checkbox" checked={!off[f.path]} onchange={() => (off[f.path] = !off[f.path])} aria-label="Include {f.path}" /><button class="grow" aria-expanded={path === f.path} onclick={() => open(f.path)}><span class="clip mono">{f.path}</span><span class="faint">{f.code === '??' ? 'New' : f.code.includes('D') ? 'Deleted' : f.code.includes('R') ? 'Renamed' : f.code.includes('A') ? 'Added' : 'Modified'}</span></button></div>
        {#if path === f.path && diff}<div class="inline"><Diff {diff} max={400} /></div>{/if}
      {/each}
    </div>
    <form class="commit" onsubmit={(e) => { e.preventDefault(); void commit(); }}>
      <div class="row"><input class="field" bind:value={msg} placeholder="Commit message" aria-label="Commit message" /><button type="button" class="btn" disabled={!!busy} onclick={suggest}>{busy === 'suggest' ? 'Writing' : 'Suggest'}</button></div>
      <button class="btn primary" disabled={!msg.trim() || !picked.length || !!busy}>Commit {picked.length} {picked.length === 1 ? 'file' : 'files'} to {app.git.branch}</button>
    </form>
  {/if}
</aside>
<style>
  aside { position: relative; display: flex; flex-direction: column; flex: none; max-width: 60vw; border-radius: var(--r3); background: var(--surface); overflow: hidden; } .grip { position: absolute; z-index: 5; left: 0; top: 0; bottom: 0; width: 6px; cursor: ew-resize; }
  header { height: 48px; padding: 0 var(--s2) 0 var(--s4); border-bottom: 1px solid var(--line); flex: none; } strong { font: 700 16px var(--display); } .scroll { flex: 1; min-height: 0; overflow: auto; } .empty { padding: var(--s6) var(--s5); text-align: center; }
  .image { flex: 1; min-height: 0; padding: var(--s3); border: 0; background: var(--bg); overflow: auto; cursor: zoom-in; display: grid; place-items: center; } .image img { max-width: 100%; max-height: 100%; } .zoom { cursor: zoom-out; place-items: start; } .zoom img { max-width: none; max-height: none; }
  .plist { max-height: 40%; padding: var(--s2); overflow: auto; flex: none; } .prow, .frow { display: flex; align-items: center; gap: var(--s2); padding: 0 var(--s2); border-radius: var(--r2); } .prow:hover, .frow:hover { background: var(--hover); } .prow.on { background: var(--raised); } .prow button.grow, .frow button { display: flex; flex: 1; min-width: 0; justify-content: space-between; align-items: center; gap: var(--s3); min-height: 36px; padding: 0; border: 0; background: none; text-align: left; } .frow { margin: 0 var(--s2); } .frow button { min-height: 32px; } .frow span:last-child, .prow span:last-child { flex: none; font-size: var(--t-small); }
  .log { margin: 0; padding: var(--s3) var(--s4); border-top: 1px solid var(--line); background: var(--bg); color: var(--muted); white-space: pre-wrap; overflow-wrap: anywhere; } input[type='checkbox'] { accent-color: var(--accent); } .inline { border-block: 1px solid var(--line); background: var(--bg); }
  .commit { display: flex; flex-direction: column; gap: var(--s2); padding: var(--s3); border-top: 1px solid var(--line); }
</style>
